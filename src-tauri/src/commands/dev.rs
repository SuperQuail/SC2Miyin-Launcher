//! 开发者页：扫描 / 导出 / 提交历史 / 文件预览。
//!
//! 命令名与参数名是 IPC 契约（前端 `ui/src/api/`），不要改。

use std::path::PathBuf;

use miyin_core::dev::patch_workspace::{
    self, AggregateManifest, HashMode, PatchManifest, PathEdit, WorkspaceSpec,
};
use tauri::{Emitter, State};

use crate::{AppState, lock_error};

/// 开发者页：扫游戏目录 + 用户自己加的目录。
///
/// 只读。越界（不在游戏目录里）不作拒绝，标成 `external` 交给界面提示。
#[tauri::command(async)]
pub(crate) fn dev_scan(
    extra: Vec<String>,
    state: State<'_, AppState>,
) -> Result<miyin_core::dev::DevScan, String> {
    let guard = state.installation.lock().map_err(lock_error)?;
    let installation = guard.as_ref().ok_or("尚未检测到星际争霸 II 安装目录")?;
    miyin_core::dev::scan(installation, &extra).map_err(|error| error.to_string())
}

/// 开发者页：选一个自定义目录（可以是游戏目录外面的）。
#[tauri::command(async)]
pub(crate) fn dev_pick_directory() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("选择要加入包的目录")
        .pick_folder()
        .map(|path| path.to_string_lossy().into_owned())
}

/// 游戏目录里已经装着的自制战役 —— 供「收编进库」用。只读。
#[tauri::command(async)]
pub(crate) fn list_installed_campaigns(
    state: State<'_, AppState>,
) -> Result<Vec<miyin_core::campaign::collect::InstalledCampaign>, String> {
    let guard = state.installation.lock().map_err(lock_error)?;
    let installation = guard.as_ref().ok_or("尚未检测到星际争霸 II 安装目录")?;
    miyin_core::campaign::collect::installed_campaigns(installation)
        .map_err(|error| error.to_string())
}

/// 开发者页：选一个导出路径。
#[tauri::command(async)]
pub(crate) fn dev_pick_export_path(default_name: String) -> Option<String> {
    rfd::FileDialog::new()
        .set_title("导出到哪里")
        .set_file_name(&default_name)
        .add_filter("压缩包", &["zip"])
        .save_file()
        .map(|path| path.to_string_lossy().into_owned())
}

/// 开发者页：选一个要带进包的文件（封面图 / 说明书 PDF）。
#[tauri::command(async)]
pub(crate) fn dev_pick_doc(kind: String) -> Option<String> {
    let (title, extensions): (&str, &[&str]) = match kind.as_str() {
        "cover" => ("选一张封面图", &["png", "jpg", "jpeg", "webp", "gif"]),
        _ => ("选一份说明书（PDF）", &["pdf"]),
    };
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("文件", extensions)
        .pick_file()
        .map(|path| path.to_string_lossy().into_owned())
}

/// 开发者页：把勾选的文件打成一个包（附元数据）。
#[tauri::command(async)]
pub(crate) fn dev_export(
    dest: String,
    meta: miyin_core::dev::export::PackageMeta,
    files: Vec<miyin_core::dev::export::ExportFile>,
    window: tauri::Window,
) -> Result<miyin_core::dev::export::ExportReport, String> {
    // 打包大包要几十秒，界面得看得见进度 —— 每写完一个文件报一次
    miyin_core::dev::export::export(std::path::Path::new(&dest), &meta, &files, |done, total| {
        let _ = window.emit("dev://export", ExportProgress { done, total });
    })
    .map_err(|error| error.to_string())
}

/// 导出进度（发给界面画进度条）。
#[derive(Clone, serde::Serialize)]
pub(crate) struct ExportProgress {
    done: usize,
    total: usize,
}

/// 开发者页：这个包的提交历史。
#[tauri::command(async)]
pub(crate) fn dev_history(
    pkg: String,
    state: State<'_, AppState>,
) -> Result<Vec<miyin_core::dev::history::Commit>, String> {
    miyin_core::dev::history::log(state.library.root(), &pkg).map_err(|error| error.to_string())
}

/// 开发者页：删掉一条提交记录（只删记录，不动文件）。
#[tauri::command(async)]
pub(crate) fn dev_forget_commit(
    pkg: String,
    id: u32,
    state: State<'_, AppState>,
) -> Result<Vec<miyin_core::dev::history::Commit>, String> {
    miyin_core::dev::history::forget(state.library.root(), &pkg, id)
        .map_err(|error| error.to_string())
}

/// 开发者页：一次提交里要记的文件。
#[derive(serde::Deserialize)]
pub(crate) struct CommitFile {
    /// 给用户看的路径
    path: String,
    /// 绝对路径
    abs: String,
}

/// 开发者页：提交一次 —— 把当前这批文件记成一个版本。
#[tauri::command(async)]
pub(crate) fn dev_commit(
    pkg: String,
    message: String,
    label: Option<String>,
    files: Vec<CommitFile>,
    meta: Option<miyin_core::dev::export::PackageMeta>,
    state: State<'_, AppState>,
) -> Result<miyin_core::dev::history::Commit, String> {
    let pairs: Vec<(String, std::path::PathBuf)> = files
        .into_iter()
        .map(|file| (file.path, std::path::PathBuf::from(file.abs)))
        .collect();
    miyin_core::dev::history::commit(
        state.library.root(),
        &pkg,
        &message,
        label.as_deref(),
        &pairs,
        meta,
    )
    .map_err(|error| error.to_string())
}

/// 开发者页：比两版差在哪。
#[tauri::command(async)]
pub(crate) fn dev_diff(
    pkg: String,
    from: u32,
    to: u32,
    state: State<'_, AppState>,
) -> Result<miyin_core::dev::history::Diff, String> {
    let history =
        miyin_core::dev::history::log(state.library.root(), &pkg).map_err(|e| e.to_string())?;
    let find = |id: u32| history.iter().find(|item| item.id == id).cloned();
    match (find(from), find(to)) {
        (Some(old), Some(new)) => Ok(miyin_core::dev::history::diff(&old, &new)),
        _ => Err("未找到这两个版本".to_string()),
    }
}

/// 开发者页：只读预览一个文件（文本 / 图片 / 二进制）。
#[tauri::command(async)]
pub(crate) fn dev_read_file(path: String) -> Result<miyin_core::dev::FilePreview, String> {
    miyin_core::dev::read_preview(std::path::Path::new(&path)).map_err(|error| error.to_string())
}

/// 开发者页：取消正在进行的导出（导出会尽早停下）。
#[tauri::command(async)]
pub(crate) fn dev_cancel_export(state: State<'_, AppState>) {
    state
        .dev_cancel
        .store(true, std::sync::atomic::Ordering::SeqCst);
}

/// 工作区摘要。完整索引仅在核心层读写，不传输所有文件指纹。
#[derive(serde::Serialize)]
pub(crate) struct PatchWorkspaceSummary {
    workspace: WorkspaceSpec,
    version: String,
    file_count: usize,
}

impl From<patch_workspace::PatchIndex> for PatchWorkspaceSummary {
    fn from(index: patch_workspace::PatchIndex) -> Self {
        Self {
            workspace: index.workspace,
            version: index.version,
            file_count: index.files.len(),
        }
    }
}

/// 新建或打开作者索引。
#[tauri::command(async)]
pub(crate) fn dev_patch_pick_index(create: bool) -> Option<String> {
    let dialog = rfd::FileDialog::new().add_filter("工作区索引", &["json"]);
    let path = if create {
        dialog
            .set_title("保存补丁工作区索引")
            .set_file_name("patch-workspace.json")
            .save_file()
    } else {
        dialog.set_title("打开补丁工作区索引").pick_file()
    };
    path.map(|path| path.to_string_lossy().into_owned())
}

/// 选择源目录或源目录内的跟踪项。
#[tauri::command(async)]
pub(crate) fn dev_patch_pick_source(
    root: Option<PathBuf>,
    directory: bool,
) -> Result<Option<String>, String> {
    let dialog = rfd::FileDialog::new();
    let dialog = match &root {
        Some(root) => dialog.set_directory(root).set_title("选择跟踪路径"),
        None => dialog.set_title("选择工作区源目录"),
    };
    let picked = if directory {
        dialog.pick_folder()
    } else {
        dialog.pick_file()
    };
    picked
        .map(|picked| match &root {
            Some(root) => picked
                .strip_prefix(root)
                .map(|relative| relative.to_string_lossy().replace('\\', "/"))
                .map_err(|_| "跟踪路径必须位于源目录内".to_owned()),
            None => Ok(picked.to_string_lossy().into_owned()),
        })
        .transpose()
}

/// 查询源目录树的一层直属条目。
#[tauri::command(async)]
pub(crate) fn dev_patch_list_source_children(
    root: PathBuf,
    relative: String,
) -> Result<Vec<patch_workspace::TrackedPath>, String> {
    patch_workspace::list_source_children(&root, &relative).map_err(|error| error.to_string())
}

/// 读取项目源目录的忽略规则。
#[tauri::command(async)]
pub(crate) fn dev_patch_read_ignore(root: PathBuf) -> Result<String, String> {
    patch_workspace::read_ignore(&root).map_err(|error| error.to_string())
}

/// 保存项目源目录的忽略规则。
#[tauri::command(async)]
pub(crate) fn dev_patch_write_ignore(root: PathBuf, contents: String) -> Result<(), String> {
    patch_workspace::write_ignore(&root, &contents).map_err(|error| error.to_string())
}

/// 选择要聚合的增量补丁 ZIP。
#[tauri::command(async)]
pub(crate) fn dev_patch_pick_inputs() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_title("选择增量补丁 ZIP")
        .add_filter("补丁 ZIP", &["zip"])
        .pick_files()
        .unwrap_or_default()
}

/// 创建基线索引。
#[tauri::command(async)]
pub(crate) fn dev_patch_initialize(
    index_path: PathBuf,
    workspace: WorkspaceSpec,
    version: String,
) -> Result<PatchWorkspaceSummary, String> {
    patch_workspace::initialize(&index_path, &workspace, &version)
        .map(Into::into)
        .map_err(|error| error.to_string())
}

/// 读取已有基线索引的摘要。
#[tauri::command(async)]
pub(crate) fn dev_patch_load(index_path: PathBuf) -> Result<PatchWorkspaceSummary, String> {
    patch_workspace::load_index(&index_path)
        .map(Into::into)
        .map_err(|error| error.to_string())
}

/// 预览目标版本的文件变化。
#[tauri::command(async)]
pub(crate) fn dev_patch_preview(
    index_path: PathBuf,
    version: String,
    mode: HashMode,
    selected_paths: Option<Vec<String>>,
    path_edits: Option<Vec<PathEdit>>,
) -> Result<PatchManifest, String> {
    patch_workspace::preview_with_path_edits(
        &index_path,
        &version,
        mode,
        selected_paths.as_deref(),
        path_edits.as_deref().unwrap_or_default(),
    )
    .map_err(|error| error.to_string())
}

/// 导出增量补丁并推进基线索引。
#[tauri::command(async)]
pub(crate) fn dev_patch_export(
    index_path: PathBuf,
    version: String,
    mode: HashMode,
    dest: PathBuf,
    selected_paths: Option<Vec<String>>,
    path_edits: Option<Vec<PathEdit>>,
) -> Result<PatchManifest, String> {
    patch_workspace::export_patch_with_path_edits(
        &index_path,
        &version,
        mode,
        &dest,
        selected_paths.as_deref(),
        path_edits.as_deref().unwrap_or_default(),
    )
    .map_err(|error| error.to_string())
}

/// 检查输入补丁的可达版本与应用顺序。
#[tauri::command(async)]
pub(crate) fn dev_patch_plan_aggregate(
    inputs: Vec<PathBuf>,
    starts: Vec<String>,
) -> Result<AggregateManifest, String> {
    patch_workspace::plan_aggregate(&inputs, &starts).map_err(|error| error.to_string())
}

/// 按规划将原始补丁 ZIP 打入聚合包。
#[tauri::command(async)]
pub(crate) fn dev_patch_export_aggregate(
    inputs: Vec<PathBuf>,
    starts: Vec<String>,
    dest: PathBuf,
) -> Result<AggregateManifest, String> {
    patch_workspace::export_aggregate(&inputs, &starts, &dest).map_err(|error| error.to_string())
}

/// 选择项目的增量补丁输出目录。
#[tauri::command(async)]
pub(crate) fn dev_patch_pick_output_directory(directory: Option<PathBuf>) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new().set_title("选择增量补丁输出目录");
    let dialog = match directory {
        Some(directory) if directory.is_dir() => dialog.set_directory(directory),
        _ => dialog,
    };
    dialog.pick_folder()
}

/// 识别输出目录直属文件中的增量补丁元数据。
#[tauri::command(async)]
pub(crate) fn dev_patch_scan_output_directory(
    directory: PathBuf,
) -> Result<Vec<patch_workspace::PatchAsset>, String> {
    patch_workspace::scan_output_directory(&directory).map_err(|error| error.to_string())
}

/// 输出目录导出的补丁清单与实际 ZIP 路径。
#[derive(serde::Serialize)]
pub(crate) struct DirectoryPatchExport {
    manifest: PatchManifest,
    path: PathBuf,
}

/// 在项目输出目录中导出增量补丁，避免覆盖同名文件。
#[tauri::command(async)]
pub(crate) fn dev_patch_export_to_directory(
    index_path: PathBuf,
    version: String,
    mode: HashMode,
    directory: PathBuf,
    selected_paths: Option<Vec<String>>,
    path_edits: Option<Vec<PathEdit>>,
) -> Result<DirectoryPatchExport, String> {
    patch_workspace::export_patch_to_directory_with_path_edits(
        &index_path,
        &version,
        mode,
        &directory,
        selected_paths.as_deref(),
        path_edits.as_deref().unwrap_or_default(),
    )
    .map(|(manifest, path)| DirectoryPatchExport { manifest, path })
    .map_err(|error| error.to_string())
}
