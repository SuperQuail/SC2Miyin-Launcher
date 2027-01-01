//! 进度事件：把核心库的 [`miyin_core::progress::Snapshot`] 转成前端 `import://progress`。
//!
//! 事件只服务于界面进度条：发送失败不算操作失败。7-Zip 与逐文件搬运的刷新远快于
//! 界面，按 80ms 节流；阶段切换与 100% 直接放行，避免收尾事件被丢弃。

use std::time::{Duration, Instant};

use miyin_core::progress::{Snapshot, Stage};
use tauri::{AppHandle, Emitter};

fn emit(app: &AppHandle, snapshot: Snapshot) {
    let _ = app.emit(
        "import://progress",
        serde_json::json!({
            "stage": snapshot.stage.as_str(),
            "percent": snapshot.percent,
            "files": snapshot.files,
            "totalFiles": snapshot.total_files,
            "bytes": snapshot.bytes,
        }),
    );
}

/// 装到线程上的进度接收者；阶段切换、100% 与 finish 之外按 80ms 节流。
pub(crate) fn emitter(app: AppHandle) -> impl FnMut(Snapshot) + 'static {
    let mut last_sent: Option<Instant> = None;
    let mut last_stage: Option<Stage> = None;
    move |snapshot| {
        let stage_changed = last_stage != Some(snapshot.stage);
        if !stage_changed
            && snapshot.percent != Some(100)
            && last_sent.is_some_and(|at| at.elapsed() < Duration::from_millis(80))
        {
            return;
        }
        last_sent = Some(Instant::now());
        last_stage = Some(snapshot.stage);
        emit(&app, snapshot);
    }
}

/// 进度不确定的长操作先报一条起始状态，让进度条立刻出现（不编百分比）。
pub(crate) fn begin_indeterminate(app: &AppHandle) {
    emit(
        app,
        Snapshot {
            stage: Stage::InstallToGame,
            ..Default::default()
        },
    );
}

/// 操作成功结束：发唯一一次 100%。
pub(crate) fn finish(app: &AppHandle) {
    emit(
        app,
        Snapshot {
            percent: Some(100),
            stage: Stage::Finish,
            ..Default::default()
        },
    );
}
