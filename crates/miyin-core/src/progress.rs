//! 导入进度：一次导入一个接收者，按线程隔离。
//!
//! 进度来自解压（7-Zip 的输出）与逐文件铺放；这两处埋在第 4、5 层调用下面，
//! 每层都加一个 `&mut dyn FnMut` 只会把签名变成噪声。导入是同步跑在一条线程上的
//! （命令层 `#[tauri::command(async)]` 把它丢进工作线程），所以「这一次导入的接收者」
//! 放线程本地就够了：谁装谁收，导出时不装就什么都不发。

use std::cell::RefCell;

/// 进度阶段：解压（有真实百分比）还是铺放（只有文件数）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    /// 7-Zip 解压到暂存目录。
    #[default]
    Extract,
    /// 把解出来的文件铺到目标目录。
    Install,
    /// 把版本铺进游戏目录（只在对**已启用**版本导入时才有这一步）。
    InstallToGame,
    /// 导入成功：整条流程唯一一次 100%。
    Finish,
}

impl Stage {
    /// 事件里的阶段名 —— 前端按它决定画「解压中」还是「安装文件 N / M」。
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Extract => "extract",
            Stage::Install => "install",
            Stage::InstallToGame => "install-to-game",
            Stage::Finish => "finish",
        }
    }
}

/// 一条进度快照。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// 7-Zip 报的解压百分比（0–100）；目录导入没有这一步。
    pub percent: Option<u8>,
    /// 已落盘文件数。
    pub files: u64,
    /// 清单里的文件总数；0 表示还不知道。
    pub total_files: u64,
    /// 已落盘字节。
    pub bytes: u64,
    /// 现在处在哪个阶段。
    pub stage: Stage,
}

/// 这次导入的接收者（每条线程一个）。
type Reporter = Box<dyn FnMut(Snapshot)>;

thread_local! {
    static REPORTER: RefCell<Option<Reporter>> = RefCell::new(None);
}

/// 在这条线程上装一个接收者跑完 `body`，结束后摘掉。
///
/// 嵌套调用会覆盖外层的接收者（导入不会嵌套，这样最简单）。
pub fn with_reporter<T>(reporter: impl FnMut(Snapshot) + 'static, body: impl FnOnce() -> T) -> T {
    struct Detach;

    impl Drop for Detach {
        fn drop(&mut self) {
            REPORTER.with(|slot| *slot.borrow_mut() = None);
        }
    }

    REPORTER.with(|slot| *slot.borrow_mut() = Some(Box::new(reporter)));
    let _detach = Detach;
    body()
}

/// 报最后一条：**真正可玩那一刻才发**（库里写完了、游戏目录也铺好了），
/// 在那之前谁都不许报 100%。所以它由最外层流程调，不在 `store::import` 里发 ——
/// 导入之后往往还要 activate 铺一次盘，那一段也是「还没好」。
pub(crate) fn finish() {
    report(Snapshot {
        percent: Some(100),
        stage: Stage::Finish,
        ..Default::default()
    });
}

/// 报一条进度；这条线程上没有接收者就什么都不做。
pub(crate) fn report(snapshot: Snapshot) {
    REPORTER.with(|slot| {
        if let Some(reporter) = slot.borrow_mut().as_mut() {
            reporter(snapshot);
        }
    });
}
