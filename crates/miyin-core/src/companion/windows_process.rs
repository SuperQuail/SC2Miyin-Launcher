//! Windows：挂起创建，先纳入 Job，再恢复主线程；失败时收整棵进程树。

use std::ffi::OsStr;
use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::process::ExitStatus;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES,
    STARTUPINFOEXW, STARTUPINFOW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

use crate::companion::CompanionPlan;
use crate::{Error, Result};

pub(super) struct JobHandle(HANDLE);

// SAFETY: Job 内核句柄可跨线程共享；终止操作由 Windows 同步，句柄仅在 Drop 时关闭。
unsafe impl Send for JobHandle {}
unsafe impl Sync for JobHandle {}

impl JobHandle {
    pub(super) fn create() -> Result<Self> {
        // SAFETY: 匿名 Job，不带安全属性。
        let handle = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
            .map_err(|error| Error::Companion(format!("无法创建面板进程池：{error}")))?;
        let job = Self(handle);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: info 是有效扩展限额结构，句柄来自 CreateJobObjectW。
        unsafe {
            SetInformationJobObject(
                job.handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        }
        .map_err(|error| Error::Companion(format!("无法设置面板进程池：{error}")))?;
        Ok(job)
    }

    pub(super) fn handle(&self) -> HANDLE {
        self.0
    }

    pub(super) fn terminate(&self) {
        // SAFETY: 句柄由 create 得到，调用期间有效。
        let _ = unsafe { TerminateJobObject(self.handle(), 1) };
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        // SAFETY: 句柄只在这里关闭；KILL_ON_JOB_CLOSE 收掉剩余子进程。
        let _ = unsafe { CloseHandle(self.handle()) };
    }
}

pub(super) struct Process {
    handle: OwnedHandle,
    pid: u32,
}

impl Process {
    fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }

    pub(super) fn pid(&self) -> u32 {
        self.pid
    }

    pub(super) fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        let mut code = 0u32;
        // SAFETY: 句柄来自 CreateProcessW，由 OwnedHandle 独占。
        unsafe { GetExitCodeProcess(self.raw(), &mut code) }
            .map_err(|error| Error::Companion(format!("无法读取面板进程状态：{error}")))?;
        Ok((code != 259).then(|| ExitStatus::from_raw(code)))
    }

    pub(super) fn kill(&mut self) {
        // SAFETY: 句柄来自 CreateProcessW，由 OwnedHandle 独占。
        let _ = unsafe { TerminateProcess(self.raw(), 1) };
    }

    pub(super) fn wait(&mut self) {
        // SAFETY: 句柄来自 CreateProcessW，由 OwnedHandle 独占。
        let _ = unsafe { WaitForSingleObject(self.raw(), 2000) };
    }
}

/// 子进程环境：父进程全部变量 + 覆盖项；CreateProcessW 要 UTF-16 的 KEY=VALUE 块，逐项以 NUL 分隔。
fn environment_block(extra: &[(&str, String)]) -> Vec<u16> {
    let mut vars: Vec<(String, String)> = std::env::vars().collect();
    for (key, value) in extra {
        match vars
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
        {
            Some(slot) => slot.1 = value.clone(),
            None => vars.push(((*key).to_string(), value.clone())),
        }
    }
    // Windows 要求环境块按名字排序（不排序时部分程序读到空值）。
    vars.sort_by(|left, right| left.0.to_lowercase().cmp(&right.0.to_lowercase()));
    let mut block = Vec::new();
    for (key, value) in vars {
        block.extend(format!("{key}={value}").encode_utf16());
        block.push(0);
    }
    block.push(0);
    block
}

pub(super) fn spawn(
    plan: &CompanionPlan,
    log: File,
    stderr: File,
    env: &[(&str, String)],
) -> Result<(Process, JobHandle)> {
    use windows::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows::Win32::Security::SECURITY_ATTRIBUTES;
    use windows::Win32::System::JobObjects::AssignProcessToJobObject;

    let stdin = File::options()
        .read(true)
        .write(true)
        .open("NUL")
        .map_err(|error| Error::Companion(format!("无法打开 NUL：{error}")))?;
    let input = HANDLE(stdin.as_raw_handle());
    let output = HANDLE(log.as_raw_handle());
    let error_output = HANDLE(stderr.as_raw_handle());
    for handle in [input, output, error_output] {
        // SAFETY: 三个句柄都来自仍存活的 File。
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }
            .map_err(|error| Error::Companion(format!("无法继承面板标准句柄：{error}")))?;
    }
    let handles = [input, output, error_output];
    let job = JobHandle::create()?;
    let program = wide(OsStr::new(&plan.program));
    let cwd = wide(plan.cwd.as_os_str());
    let mut command_line = wide(OsStr::new(&command_line(plan)));
    let mut attribute_size = 0usize;
    // SAFETY: 第一次调用只查询属性表字节数；系统以 ERROR_INSUFFICIENT_BUFFER 报告所需大小。
    if let Err(error) =
        unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut attribute_size) }
    {
        if error.code() != windows::core::HRESULT::from_win32(122) || attribute_size == 0 {
            return Err(Error::Companion(format!("无法计算面板进程属性：{error}")));
        }
    }
    let words = attribute_size.div_ceil(std::mem::size_of::<usize>());
    let mut attribute_storage = vec![0usize; words];
    let attribute_list = windows::Win32::System::Threading::LPPROC_THREAD_ATTRIBUTE_LIST(
        attribute_storage.as_mut_ptr().cast(),
    );
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOEXW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: input,
            hStdOutput: output,
            hStdError: error_output,
            ..Default::default()
        },
        lpAttributeList: attribute_list,
    };
    // SAFETY: 属性表已按系统要求的大小与指针对齐分配。
    unsafe {
        InitializeProcThreadAttributeList(Some(attribute_list), 1, None, &mut attribute_size)
            .map_err(|error| Error::Companion(format!("无法创建面板进程属性表：{error}")))?;
    }
    // SAFETY: handles 数组在 CreateProcessW 返回前有效；只继承这三个句柄。
    unsafe {
        UpdateProcThreadAttribute(
            attribute_list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(handles.as_ptr().cast()),
            std::mem::size_of_val(&handles),
            None,
            None,
        )
        .map_err(|error| Error::Companion(format!("无法限制面板继承句柄：{error}")))?;
    }
    let environment = environment_block(env);
    let mut info = PROCESS_INFORMATION::default();
    // SAFETY: 命令行可写且以 NUL 结尾；startup 指向有效属性表；进程尚未运行。
    let injected = unsafe {
        CreateProcessW(
            PCWSTR(program.as_ptr()),
            Some(PWSTR(command_line.as_mut_ptr())),
            Some(&SECURITY_ATTRIBUTES::default()),
            None,
            true,
            CREATE_SUSPENDED
                | CREATE_NO_WINDOW
                | EXTENDED_STARTUPINFO_PRESENT
                | CREATE_UNICODE_ENVIRONMENT,
            Some(environment.as_ptr().cast()),
            PCWSTR(cwd.as_ptr()),
            &startup.StartupInfo,
            &mut info,
        )
    };
    // 注入的环境块出问题时退回「原样继承」，不能让启动器连面板都拉不起来。
    // SAFETY: 属性表仍然有效（下面才释放），参数与上面一致，只是不传环境块。
    let created: Result<()> = match injected {
        Ok(()) => Ok(()),
        Err(first) => unsafe {
            CreateProcessW(
                PCWSTR(program.as_ptr()),
                Some(PWSTR(command_line.as_mut_ptr())),
                Some(&SECURITY_ATTRIBUTES::default()),
                None,
                true,
                CREATE_SUSPENDED | CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
                None,
                PCWSTR(cwd.as_ptr()),
                &startup.StartupInfo,
                &mut info,
            )
        }
        .map_err(|second| {
            Error::Companion(format!(
                "启动面板失败（{}）：{second}（注入环境时：{first}）",
                plan.program
            ))
        }),
    };
    // SAFETY: 属性表只初始化一次，两次 CreateProcessW 都已返回，不再使用。
    unsafe { windows::Win32::System::Threading::DeleteProcThreadAttributeList(attribute_list) };
    created?;
    let result = (|| {
        // SAFETY: CreateProcessW 成功，hProcess 有效；Job 在恢复主线程前接管进程。
        unsafe { AssignProcessToJobObject(job.handle(), info.hProcess) }
            .map_err(|error| Error::Companion(format!("无法接管面板进程：{error}")))?;
        // SAFETY: hThread 有效，进程仍挂起。
        if unsafe { ResumeThread(info.hThread) } == u32::MAX {
            return Err(Error::Companion("无法恢复面板进程主线程".into()));
        }
        Ok(())
    })();
    // SAFETY: 不再需要主线程句柄；CreateProcessW 成功时它有效。
    let _ = unsafe { CloseHandle(info.hThread) };
    if let Err(error) = result {
        // SAFETY: hProcess 有效；Job 已兜底，失败时仍显式终止并等待。
        unsafe {
            let _ = TerminateProcess(info.hProcess, 1);
            let _ = WaitForSingleObject(info.hProcess, 2000);
            let _ = CloseHandle(info.hProcess);
        }
        return Err(error);
    }
    // SAFETY: hProcess 有效，所有权交给 OwnedHandle；PID 在关闭句柄前读取。
    let process = Process {
        handle: unsafe { OwnedHandle::from_raw_handle(info.hProcess.0) },
        pid: info.dwProcessId,
    };
    Ok((process, job))
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

fn command_line(plan: &CompanionPlan) -> String {
    std::iter::once(plan.program.as_str())
        .chain(plan.args.iter().map(String::as_str))
        .map(quote_arg)
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote_arg(value: &str) -> String {
    if !value.is_empty() && !value.chars().any(|ch| ch.is_whitespace() || ch == '"') {
        return value.to_string();
    }
    let mut quoted = String::from("\"");
    let mut slashes = 0usize;
    for ch in value.chars() {
        match ch {
            '\\' => slashes += 1,
            '"' => {
                quoted.push_str(&"\\".repeat(slashes * 2 + 1));
                quoted.push('"');
                slashes = 0;
            }
            _ => {
                quoted.push_str(&"\\".repeat(slashes));
                slashes = 0;
                quoted.push(ch);
            }
        }
    }
    quoted.push_str(&"\\".repeat(slashes * 2));
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod env_tests {
    use super::environment_block;

    #[test]
    fn environment_block_applies_overrides_and_terminates() {
        let block = environment_block(&[("SC2PATH", "D:/sc2-test".to_string())]);
        assert_eq!(*block.last().unwrap(), 0);
        let text = String::from_utf16_lossy(&block[..block.len() - 1]);
        let mut entries: Vec<&str> = text.split('\0').filter(|item| !item.is_empty()).collect();
        entries.sort_unstable();
        assert!(entries.contains(&"SC2PATH=D:/sc2-test"), "{entries:?}");
        // 父进程的变量仍在（Windows 上这条叫 Path，比较时忽略大小写）
        assert!(
            entries
                .iter()
                .any(|item| item.to_lowercase().starts_with("path=")),
            "缺少继承的 PATH"
        );
    }
}
