//! 面板进程：启动、健康检查与整棵进程树收尾。

use std::path::Path;
use std::process::ExitStatus;
#[cfg(not(windows))]
use std::process::{Child, Command, Stdio};
// macOS：process_group(0) 让面板自成进程组，terminate 时整组回收。
#[cfg(target_os = "macos")]
use std::os::unix::process::CommandExt;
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
    /// 非 Windows：子进程是否独占一个进程组（macOS 分支为真）。
    ///
    /// 面板运行时会拉自己的子进程（比如 python），只 kill 主进程会留下孤儿树；
    /// Windows 靠 Job 对象收整棵树，Unix 对应物是进程组 + `kill(-pgid)`。
    #[cfg(not(windows))]
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    own_group: bool,
    /// 非 Windows：`exited()` 是否已经收尸（waitpid 取走退出状态）。
    ///
    /// 收尸之后 pid 立刻可能被系统复用，再向 `-(pid)` 发信号就可能命中
    /// 无关进程组；terminate/Drop 必须跳过进程组信号（见 terminate 的
    /// SAFETY 注释与 `terminates_without_signaling_reaped_pgid` 测试）。
    #[cfg(not(windows))]
    reaped: bool,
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
            // macOS：新进程组，terminate 时整组回收（docs/macos-port.md §2.4）
            #[cfg(target_os = "macos")]
            command.process_group(0);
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
            #[cfg(not(windows))]
            own_group: cfg!(target_os = "macos"),
            #[cfg(not(windows))]
            reaped: false,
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
            let status = self
                .process
                .try_wait()
                .map_err(|error| Error::Companion(format!("读取面板进程状态失败：{error}")))?;
            if status.is_some() {
                // 已收尸：pid 从此刻起可能被复用，terminate 不得再发组信号。
                self.reaped = true;
            }
            Ok(status)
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
        // 其余平台分支是 std::process::Child，kill/wait 返回 Result，进程可能已经退出，忽略。
        #[cfg(not(windows))]
        {
            // macOS：整组 SIGKILL（面板运行时会再拉子进程，只 kill 主进程会留孤儿）。
            #[cfg(target_os = "macos")]
            if self.own_group && !self.reaped {
                // SAFETY: 仅传入自身尚未收尸的子进程 pid 派生的负数组 id；
                // 不变式：`reaped == true` 时绝不进入本分支——收尸后 pid 可能
                // 被系统复用，`kill(-pgid)` 会命中无关进程组（由
                // `terminates_without_signaling_reaped_pgid` 测试守护）。
                // libc::kill 是异步信号安全调用；进程可能恰在此刻退出，
                // 错误按「已经退出」忽略。
                unsafe {
                    libc::kill(-(self.process.id() as libc::pid_t), libc::SIGKILL);
                }
            }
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

    /// macOS：面板进程必须在自己的进程组里，terminate 才能整组回收。
    #[cfg(target_os = "macos")]
    #[test]
    fn panel_process_leads_its_own_process_group() {
        let root = tempfile::tempdir().expect("tempdir");
        let executable = std::env::current_exe().expect("test executable");
        // 空闲端口是「先探测再释放」拿到的，同一测试二进制里别的测试也可能恰好拿到同一个端口
        // （fixture 子进程绑定时报 AddrInUse、立即退出）。换一个端口重试几次即可。
        let mut process = None;
        for attempt in 0..3 {
            let port = crate::companion::free_port().expect("port");
            std::fs::write(root.path().join(".port"), port.to_string()).expect("port file");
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
            match CompanionProcess::start(&plan, &root.path().join("fixture.log"), &cancel, &[]) {
                Ok(started) => {
                    process = Some(started);
                    break;
                }
                Err(error) if attempt < 2 && error.to_string().contains("AddrInUse") => {
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(error) => panic!("面板进程应能就绪: {error}"),
            }
        }
        let mut process = process.expect("面板进程应能就绪");

        // SAFETY: 只读取自身刚拉起的子进程的进程组，不产生副作用。
        let pgid = unsafe { libc::getpgid(process.pid() as libc::pid_t) };
        assert_eq!(pgid, process.pid() as libc::pid_t, "面板必须自成一组");

        process.terminate();
    }

    /// macOS：面板拉起的子进程（孙进程）也必须被 terminate 回收。
    ///
    /// 用 `/bin/sh -c 'sleep … & exec 测试进程'` 造一棵「面板 + 孙进程」树，
    /// 独特的睡眠时长做标记，terminate 后按命令行确认标记进程已消失。
    #[cfg(target_os = "macos")]
    #[test]
    fn terminate_kills_grandchildren_spawned_by_the_panel() {
        const SLEEP_MARK: &str = "sleep 97579";

        let root = tempfile::tempdir().expect("tempdir");
        let port = crate::companion::free_port().expect("port");
        std::fs::write(root.path().join(".port"), port.to_string()).expect("port file");
        let executable = std::env::current_exe().expect("test executable");
        let script = format!(
            "{SLEEP_MARK} & exec \"$0\" --ignored --exact \
             companion::process::tests::fixture_server --nocapture \"$@\""
        );
        let plan = CompanionPlan {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                script,
                executable.to_string_lossy().into_owned(),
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
                .expect("面板进程应能就绪");

        assert!(
            pgrep_finds(SLEEP_MARK),
            "前提：孙进程（{SLEEP_MARK}）应该还活着"
        );
        process.terminate();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while pgrep_finds(SLEEP_MARK) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!pgrep_finds(SLEEP_MARK), "孙进程必须随面板一起被回收");
    }

    /// macOS：子进程自己退出并已被 `exited()` 收尸后，terminate() 不得再向
    /// 已失效的 pgid 发信号（pid 可能已被系统复用，kill(-pgid) 会误伤）。
    #[cfg(target_os = "macos")]
    #[test]
    fn terminates_without_signaling_reaped_pgid() {
        let child = Command::new("/bin/sleep")
            .arg("0")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn self-exiting child");
        let mut process = CompanionProcess {
            process: child,
            own_group: true,
            reaped: false,
        };

        // 自退 → exited() 收尸。
        let mut status = None;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while status.is_none() {
            assert!(std::time::Instant::now() < deadline, "子进程应自行退出");
            status = process.exited().expect("poll status");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(status.is_some());
        assert!(process.reaped, "exited() 必须记录「已收尸」状态");

        // 收尸后 terminate：不得向可能被复用的 pid 派生的 -pgid 发信号。
        process.terminate();
        process.terminate(); // 幂等
    }

    /// 用 `pgrep -f` 找命令行匹配的进程（仅测试用）。
    #[cfg(target_os = "macos")]
    fn pgrep_finds(pattern: &str) -> bool {
        std::process::Command::new("/usr/bin/pgrep")
            .arg("-f")
            .arg(pattern)
            .output()
            .map(|output| output.status.success() && !output.stdout.is_empty())
            .unwrap_or(false)
    }
}
