//! 面板健康检查：有界 HTTP 轮询，正文只做 JSON 对象子集匹配。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::companion::CompanionPlan;
use crate::{Error, Result};

/// 两次健康检查之间的间隔。
pub const HEALTH_POLL_INTERVAL: Duration = Duration::from_millis(200);
/// 单次连接上限。
const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
/// 单次探测的硬上限。
const PROBE_DEADLINE: Duration = Duration::from_secs(2);
/// 健康响应最多读取 1 MiB。
const MAX_RESPONSE: usize = 1024 * 1024;

pub(crate) fn wait_ready_with(
    plan: &CompanionPlan,
    log_path: &Path,
    command_line: &str,
    cancel: &AtomicBool,
    mut exited: impl FnMut() -> Option<std::process::ExitStatus>,
) -> Result<()> {
    let deadline = Instant::now() + plan.timeout;
    loop {
        check_cancel(cancel)?;
        let probe_deadline = deadline.min(Instant::now() + PROBE_DEADLINE);
        let ready = probe_until(&plan.health_url, &plan.expect, probe_deadline, cancel)?;
        if ready {
            return Ok(());
        }
        if let Some(status) = exited() {
            return Err(Error::Companion(format!(
                "面板启动后立即退出（{status}）。命令：{command_line}\n日志末尾：\n{}",
                tail(log_path)
            )));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(Error::Companion(format!(
                "面板在 {:.1} 秒内没有通过健康检查（{}）。命令：{command_line}\n日志末尾：\n{}",
                plan.timeout.as_secs_f32(),
                plan.health_url,
                tail(log_path)
            )));
        }
        std::thread::sleep(HEALTH_POLL_INTERVAL.min(deadline.saturating_duration_since(now)));
    }
}

/// 读取日志末尾若干行；读不到时给一句说明。
pub(crate) fn tail(path: &Path) -> String {
    std::fs::read_to_string(path)
        .map(|text| {
            let lines: Vec<&str> = text.lines().rev().take(20).collect();
            lines.into_iter().rev().collect::<Vec<_>>().join("\n")
        })
        .unwrap_or_else(|_| "（没有日志）".to_string())
}

pub(crate) fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Companion("面板启动已取消".into()))
    } else {
        Ok(())
    }
}

/// 极简 HTTP GET；截止时间、1 MiB 上限和取消每轮生效。
fn probe_until(url: &str, expect: &Value, deadline: Instant, cancel: &AtomicBool) -> Result<bool> {
    let parsed = url.parse::<reqwest::Url>().ok();
    let Some(parsed) = parsed else {
        return Ok(false);
    };
    if parsed.scheme() != "http"
        || parsed.host_str() != Some("127.0.0.1")
        || parsed.username() != ""
        || parsed.password().is_some()
    {
        return Ok(false);
    }
    let Some(port) = parsed.port_or_known_default() else {
        return Ok(false);
    };
    let budget = |fallback: Duration| {
        deadline
            .saturating_duration_since(Instant::now())
            .min(fallback)
    };
    if deadline.saturating_duration_since(Instant::now()).is_zero() {
        return Ok(false);
    }
    let mut stream = match TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        budget(CONNECT_TIMEOUT),
    ) {
        Ok(stream) => stream,
        Err(_) => return Ok(false),
    };
    let _ = stream.set_read_timeout(Some(budget(Duration::from_secs(1))));
    let _ = stream.set_write_timeout(Some(budget(Duration::from_secs(1))));
    let mut target = parsed.path().to_string();
    if let Some(query) = parsed.query() {
        target.push('?');
        target.push_str(query);
    }
    let request = format!(
        "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return Ok(false);
    }
    let mut response = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        check_cancel(cancel)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || response.len() >= MAX_RESPONSE {
            return Ok(false);
        }
        if let Some((split, length)) = response_header(&response) {
            if response.len() - split - 4 >= length || length > MAX_RESPONSE {
                break;
            }
        }
        let _ = stream.set_read_timeout(Some(remaining));
        let wanted = chunk.len().min(MAX_RESPONSE - response.len());
        match stream.read(&mut chunk[..wanted]) {
            Ok(0) => break,
            Ok(read) => response.extend_from_slice(&chunk[..read]),
            Err(_) => return Ok(false),
        }
    }
    check_cancel(cancel)?;
    Ok(matches_body(&response, expect))
}

fn matches_body(response: &[u8], expect: &Value) -> bool {
    let Some(split) = response.windows(4).position(|bytes| bytes == b"\r\n\r\n") else {
        return false;
    };
    let header = String::from_utf8_lossy(&response[..split]);
    if !header.lines().next().is_some_and(|line| {
        line.strip_prefix("HTTP/1.1 ")
            .or_else(|| line.strip_prefix("HTTP/1.0 "))
            .is_some_and(|status| status.split_whitespace().next() == Some("200"))
    }) {
        return false;
    }
    let lower = header.to_ascii_lowercase();
    if lower.contains("transfer-encoding:") || lower.contains("content-encoding:") {
        return false;
    }
    let body = &response[split + 4..];
    if body.len() > MAX_RESPONSE {
        return false;
    }
    if let Some(length) = content_length(&header) {
        if length > MAX_RESPONSE || body.len() < length {
            return false;
        }
        return parse_json_body(&body[..length], expect);
    }
    parse_json_body(body, expect)
}

fn response_header(response: &[u8]) -> Option<(usize, usize)> {
    let split = response.windows(4).position(|bytes| bytes == b"\r\n\r\n")?;
    let header = String::from_utf8_lossy(&response[..split]);
    content_length(&header).map(|length| (split, length))
}

fn content_length(header: &str) -> Option<usize> {
    header.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}

fn parse_json_body(body: &[u8], expect: &Value) -> bool {
    serde_json::from_slice::<Value>(body).is_ok_and(|body| json_subset(expect, &body))
}

/// 对象递归匹配子集，数组要求长度与各项相同，标量精确相等。
pub(crate) fn json_subset(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => expected.iter().all(|(key, value)| {
            actual
                .get(key)
                .is_some_and(|actual| json_subset(value, actual))
        }),
        (Value::Array(expected), Value::Array(actual)) => {
            expected.len() == actual.len()
                && expected
                    .iter()
                    .zip(actual)
                    .all(|(left, right)| json_subset(left, right))
        }
        _ => expected == actual,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::net::TcpListener;

    fn plan(url: String, expect: Value) -> CompanionPlan {
        CompanionPlan {
            program: "unused".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            health_url: url.clone(),
            url,
            expect,
            timeout: Duration::from_millis(300),
        }
    }

    #[test]
    fn json_subset_accepts_extra_fields_but_not_mismatches() {
        assert!(json_subset(
            &json!({"ok":true,"nested":{"a":1}}),
            &json!({"ok":true,"extra":0,"nested":{"a":1,"b":2}})
        ));
        assert!(!json_subset(&json!({"ok":true}), &json!({"ok":false})));
        assert!(!json_subset(&json!({"items":[1,2]}), &json!({"items":[1]})));
    }

    #[test]
    fn body_matching_uses_json_only_and_caps_size() {
        assert!(matches_body(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ok\":true}",
            &json!({"ok":true})
        ));
        assert!(!matches_body(
            b"HTTP/1.1 200 OK\r\n\r\n{\"ok\":true}",
            &Value::Null
        ));
        let mut oversized = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
        oversized.extend(std::iter::repeat_n(b' ', MAX_RESPONSE));
        oversized.extend_from_slice(b"{}");
        assert!(!matches_body(&oversized, &json!({})));
    }

    #[test]
    fn slow_probe_stops_at_absolute_deadline() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 1024];
            let _ = socket.read(&mut buffer[..]);
            std::thread::sleep(Duration::from_millis(400));
            let _ = socket.write_all(b"HTTP/1.1 200 OK\r\n\r\n{}");
        });
        let cancel = AtomicBool::new(false);
        let start = Instant::now();
        let ready = probe_until(
            &format!("http://127.0.0.1:{}/", address.port()),
            &json!({}),
            start + Duration::from_millis(80),
            &cancel,
        )
        .unwrap();
        let elapsed = start.elapsed();
        server.join().unwrap();
        assert!(!ready);
        assert!(elapsed < Duration::from_millis(300));
    }

    #[test]
    fn cancellation_stops_wait_even_when_probe_would_fail() {
        let cancel = AtomicBool::new(true);
        let value = plan("http://127.0.0.1:1/".into(), json!({}));
        let error =
            wait_ready_with(&value, Path::new("missing"), "unused", &cancel, || None).unwrap_err();
        assert!(error.to_string().contains("取消"));
        assert!(cancel.load(Ordering::Relaxed));
    }
}
