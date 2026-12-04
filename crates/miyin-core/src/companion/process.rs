//! 面板进程：启动、健康检查与整棵进程树收尾。

use std::path::Path;
use std::process::ExitStatus;
#[cfg(not(windows))]
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::companion::CompanionPlan;
use crate::companion::health::wait_ready_with;
use crate::{Error, Result};

/// 一个已经通过健康检查的面板进程。
pub struct CompanionProcess {
    #[cfg(windows)]
    process: crate::companion::windows_process::Process,
    #[cfg(not(windows))]
    process: Child,
    #[cfg(windows)]
    job: crate::companion::windows_process::JobHandle,
}

impl CompanionProcess {
    /// 启动面板并等它通过健康检查；`cancel == true` 时停止启动且不留下进程。
    pub fn start(
        plan: &CompanionPlan,
        log_path: &Path,
        cancel: &AtomicBool,
        env: &[(&str, String)],
    ) -> Result<Self> {
        check_cancel(cancel)?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .map_err(|error| {
                Error::Companion(format!(
                    "无法创建面板日志（{}）：{error}",
                    log_path.display()
                ))
            })?;
        let stderr = log.try_clone().map_err(|error| {
            Error::Companion(format!(
                "无法创建面板日志（{}）：{error}",
                log_path.display()
            ))
        })?;

        #[cfg(windows)]
        let (process, job) = crate::companion::windows_process::spawn(plan, log, stderr, env)?;
        #[cfg(not(windows))]
        let process = {
            let mut command = Command::new(&plan.program);
            command.envs(env.iter().map(|(key, value)| (*key, value.as_str())));
            command
                .args(&plan.args)
                .current_dir(&plan.cwd)
                .stdin(Stdio::null())
                .stdout(Stdio::from(log))
                .stderr(Stdio::from(stderr));
            command.spawn().map_err(|error| {
                Error::Companion(format!("启动面板失败（{}）：{error}", plan.program))
            })?
        };

        let mut process = Self {
            process,
            #[cfg(windows)]
            job,
        };
        let command_line = std::iter::once(plan.program.as_str())
            .chain(plan.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        if let Err(error) = wait_ready_with(plan, log_path, &command_line, cancel, || {
            process.exited().ok().flatten()
        }) {
            process.terminate();
            return Err(error);
        }
        check_cancel(cancel)?;
        verify_port_owner(plan, process.pid())?;
        Ok(process)
    }

    /// 进程号。
    pub fn pid(&self) -> u32 {
        #[cfg(windows)]
        {
            self.process.pid()
        }
        #[cfg(not(windows))]
        {
            self.process.id()
        }
    }

    /// 进程是否已经自己退出（不阻塞、顺带收尸）。
    pub fn exited(&mut self) -> Result<Option<ExitStatus>> {
        #[cfg(windows)]
        {
            self.process.try_wait()
        }
        #[cfg(not(windows))]
        {
            self.process
                .try_wait()
                .map_err(|error| Error::Companion(format!("读取面板进程状态失败：{error}")))
        }
    }

    /// 终止整棵进程树；可以重复调用。
    pub fn terminate(&mut self) {
        #[cfg(windows)]
        {
            self.job.terminate();
            self.process.kill();
            self.process.wait();
        }
        // Linux 分支是 std::process::Child，kill/wait 返回 Result，进程可能已经退出，忽略。
        #[cfg(not(windows))]
        {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }
}

impl Drop for CompanionProcess {
    fn drop(&mut self) {
        self.terminate();
    }
}

fn verify_port_owner(plan: &CompanionPlan, pid: u32) -> Result<()> {
    let port = reqwest::Url::parse(&plan.url)
        .ok()
        .and_then(|url| url.port())
        .ok_or_else(|| Error::Companion("面板地址缺少端口，无法核验监听进程".into()))?;
    match crate::companion::ensure_port_owner(port, pid) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::Companion(format!(
            "端口 {port} 不是由面板进程 {pid} 监听，已停止启动"
        ))),
        Err(error) => Err(Error::Companion(format!(
            "无法核验面板端口 {port} 的监听进程 {pid}，已停止启动：{error}"
        ))),
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Companion("面板启动已取消".into()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    #[test]
    #[ignore = "由父测试进程按 --ignored --exact 启动"]
    fn fixture_server() {
        let port = std::fs::read_to_string(".port")
            .expect("port file")
            .trim()
            .parse::<u16>()
            .expect("port");
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind fixture");
        loop {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).expect("read request") == 0 {
                    break;
                }
                request.push(byte[0]);
            }
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
            );
        }
    }

    #[test]
    fn starts_a_real_loopback_process_and_terminates_it() {
        let root = tempfile::tempdir().expect("tempdir");
        let port = crate::companion::free_port().expect("port");
        std::fs::write(root.path().join(".port"), port.to_string()).expect("port file");
        let executable = std::env::current_exe().expect("test executable");
        let plan = CompanionPlan {
            program: executable.to_string_lossy().into_owned(),
            args: vec![
                "--ignored".into(),
                "--exact".into(),
                "companion::process::tests::fixture_server".into(),
                "--nocapture".into(),
            ],
            cwd: root.path().to_path_buf(),
            url: format!("http://127.0.0.1:{port}/"),
            health_url: format!("http://127.0.0.1:{port}/health"),
            expect: serde_json::json!({"ok": true}),
            timeout: Duration::from_secs(15),
        };
        let cancel = AtomicBool::new(false);
        let mut process =
            CompanionProcess::start(&plan, &root.path().join("fixture.log"), &cancel, &[])
                .expect("real companion process should become ready");
        assert!(process.exited().expect("status").is_none());
        process.terminate();
        assert!(process.exited().expect("status after terminate").is_some());
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    }
}
