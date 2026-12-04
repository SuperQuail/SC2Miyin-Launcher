//! 面板端口：分配空闲回环端口，并尽力核验 Windows 监听者。

use std::net::TcpListener;

use crate::{Error, Result};

/// 绑定 `127.0.0.1:0` 取得空闲端口，然后释放，交给面板进程使用。
pub fn free_port() -> Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|error| Error::Companion(format!("无法分配面板端口：{error}")))?;
    let address = listener
        .local_addr()
        .map_err(|error| Error::Companion(format!("无法读取面板端口：{error}")))?;
    Ok(address.port())
}

/// 尽力核验端口是否由指定 PID 监听。
///
/// `Ok(true)` 确认匹配，`Ok(false)` 确认不匹配，`Err` 表示系统无法完成核验；
/// 调用方决定是否记录错误并继续启动。非 Windows 无法读取监听表，返回 `Ok(true)`。
pub fn ensure_port_owner(port: u16, pid: u32) -> Result<bool> {
    #[cfg(windows)]
    {
        windows::ensure_port_owner(port, pid)
    }
    #[cfg(not(windows))]
    {
        let _ = (port, pid);
        Ok(true)
    }
}

#[cfg(windows)]
mod windows {
    use super::*;

    const AF_INET: u32 = 2;
    const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
    const TCP_STATE_LISTEN: u32 = 2;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct TcpRow {
        state: u32,
        local_addr: u32,
        local_port: u32,
        remote_addr: u32,
        remote_port: u32,
        pid: u32,
    }

    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        unsafe fn GetExtendedTcpTable(
            table: *mut core::ffi::c_void,
            size: *mut u32,
            order: i32,
            family: u32,
            class: u32,
            reserved: u32,
        ) -> u32;
    }

    pub(super) fn ensure_port_owner(port: u16, pid: u32) -> Result<bool> {
        let mut size = 0u32;
        // SAFETY: 第一次调用只查询所需字节数，不写入表缓冲。
        let status = unsafe {
            GetExtendedTcpTable(
                core::ptr::null_mut(),
                &mut size,
                0,
                AF_INET,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if status != ERROR_INSUFFICIENT_BUFFER || size < 4 {
            return Err(Error::Companion(format!(
                "无法读取 Windows TCP 监听表（{status}）"
            )));
        }
        let mut buffer = vec![0u8; size as usize];
        // SAFETY: 缓冲长度就是系统报告的 size，family/class 固定为 IPv4 所有者表。
        let status = unsafe {
            GetExtendedTcpTable(
                buffer.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if status != 0 {
            return Err(Error::Companion(format!(
                "无法读取 Windows TCP 监听表（{status}）"
            )));
        }
        let used = (size as usize).min(buffer.len());
        if used < 4 {
            return Err(Error::Companion("Windows TCP 监听表不完整".into()));
        }
        let count = unsafe { core::ptr::read_unaligned(buffer.as_ptr().cast::<u32>()) } as usize;
        let available = (used - 4) / core::mem::size_of::<TcpRow>();
        let mut found = false;
        for index in 0..count.min(available) {
            // SAFETY: index 受表内实际字节数约束，read_unaligned 不要求对齐。
            let row = unsafe {
                core::ptr::read_unaligned(
                    buffer
                        .as_ptr()
                        .add(4 + index * core::mem::size_of::<TcpRow>())
                        .cast::<TcpRow>(),
                )
            };
            let row_port = u16::from_be(row.local_port as u16);
            let loopback = row.local_addr.to_ne_bytes() == [127, 0, 0, 1];
            if row.state == TCP_STATE_LISTEN && row_port == port && loopback && row.pid == pid {
                found = true;
                break;
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_a_usable_loopback_port() {
        let port = free_port().unwrap();
        assert_ne!(port, 0);
        assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
    }
}
