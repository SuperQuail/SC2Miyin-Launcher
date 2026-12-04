//! 面板窗口 label 与导航校验。

use tauri::Url;

/// 面板窗口 label 的前缀；后面接启动代次，不用进程号标识窗口。
pub(crate) const WINDOW_LABEL_PREFIX: &str = "companion-";

/// 面板窗口的 label（带启动代次）。
pub(crate) fn label_of(generation: u64) -> String {
    format!("{WINDOW_LABEL_PREFIX}{generation}")
}

/// 从面板窗口 label 里取启动代次。
pub(crate) fn generation_of_label(label: &str) -> Option<u64> {
    label.strip_prefix(WINDOW_LABEL_PREFIX)?.parse().ok()
}

/// Wry 的 NavigationStarting 也会看到 iframe；后端 Origin 放行供 iframe 与同源重定向。
/// 顶层逃壳由 panel.html 的 iframe sandbox（无 allow-top-navigation）阻断。
pub(crate) fn allowed_navigation(url: &Url, shell: &Url, backend: &Url) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let same_origin = |origin: &Url| {
        url.scheme() == origin.scheme()
            && url.host_str() == origin.host_str()
            && url.port_or_known_default() == origin.port_or_known_default()
    };
    (url.path() == "/panel.html" && same_origin(shell)) || same_origin(backend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_labels_identify_generation_not_process() {
        for generation in [1, 42, u64::MAX] {
            assert_eq!(generation_of_label(&label_of(generation)), Some(generation));
        }
        assert_eq!(generation_of_label("companion-not-a-number"), None);
        assert_eq!(generation_of_label("main"), None);
    }

    #[test]
    fn navigation_allows_shell_page_and_validated_backend_origin_only() {
        let shell = Url::parse("http://localhost:5183/").unwrap();
        let backend = Url::parse("http://127.0.0.1:39123/").unwrap();
        for allowed in [
            "http://localhost:5183/panel.html",
            "http://localhost:5183/panel.html?mode=test#top",
            "http://127.0.0.1:39123/",
            "http://127.0.0.1:39123/settings?tab=ui",
        ] {
            assert!(
                allowed_navigation(&Url::parse(allowed).unwrap(), &shell, &backend),
                "{allowed}"
            );
        }
        for rejected in [
            "https://example.com/panel.html",
            "http://localhost:5173/panel.html",
            "http://127.0.0.1:5183/panel.html",
            "http://localhost:5183/other.html",
            "http://localhost:5183/panel.html/extra",
            "http://user@localhost:5183/panel.html",
            "http://127.0.0.1:39124/",
            "file:///panel.html",
        ] {
            assert!(
                !allowed_navigation(&Url::parse(rejected).unwrap(), &shell, &backend),
                "{rejected}"
            );
        }

        let packaged = Url::parse("tauri://localhost/").unwrap();
        assert!(allowed_navigation(
            &Url::parse("tauri://localhost/panel.html?mode=test").unwrap(),
            &packaged,
            &backend
        ));
    }
}
