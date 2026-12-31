//! 战役自带控制面板：启动 / 结束面板后端。
//!
//! 清单解析、校验与进程树都在 `miyin_core::companion`；这一层只负责「同一个版本只留一个
//! 后端」以及把启动结果交给界面 —— 窗口由前端用 Tauri 的 `WebviewWindow` 打开。
//!
//! 后端与窗口**互不绑定**：关掉窗口只是关掉视图，进程照旧跑（下次点卡片直接复用同一个
//! 地址与进程）。只有「结束」、切版本、停用、删除、退出启动器才收进程树。
//! 面板自己退出时：关掉它的窗口、把主界面提回前面，再说明原因。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use miyin_core::companion::{self, CompanionProcess};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder};

use crate::AppState;

mod window;
pub(crate) use window::{allowed_navigation, generation_of_label, label_of};

/// 面板后端集合发生变化时发给界面的通知。
pub(crate) const COMPANION_CHANGED_EVENT: &str = "companion://changed";

/// 面板进程自己退出时发给界面的通知。
pub(crate) const COMPANION_EXITED_EVENT: &str = "companion://exited";

/// 还有面板后端在跑时，用户点了退出 —— 由界面弹确认框裁决。
pub(crate) const QUIT_BLOCKED_EVENT: &str = "companion://quit-blocked";

/// 盯进程的间隔。面板崩溃到窗口消失之间的空白，最长就是这么久。
const WATCH_INTERVAL: Duration = Duration::from_millis(500);

/// 窗口 label 与面板启动记录共用的代次；进程号只用于显示。
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// 面板启动结果。
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CompanionLaunch {
    /// 面板地址（回环）。
    pub url: String,
    /// 面板进程号。
    pub pid: u32,
    /// 复用了已经在跑的后端（没有重新启动进程）。
    pub reused: bool,
}

/// 一个正在跑的面板后端（界面拿它画「后端运行中」那一行）。
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CompanionRunning {
    /// 哪个战役。
    pub campaign_id: String,
    /// 哪个版本。
    pub variant_id: String,
    /// 面板地址（回环）。
    pub url: String,
    /// 面板进程号。
    pub pid: u32,
    /// 版本显示名（退出确认框里给人看）。
    pub name: String,
}

/// 面板进程自己退出时的通知。
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CompanionExit {
    /// 退出的是哪个面板进程。
    pub pid: u32,
    /// 退出码；被系统结束 / 拿不到退出码时为 null。
    pub code: Option<i32>,
    /// 面板日志路径（提示里给用户）。
    pub log: String,
    /// 哪个战役。
    pub campaign_id: String,
    /// 哪个版本。
    pub variant_id: String,
}

/// 一个已经就绪的面板后端。
struct Running {
    process: Arc<Mutex<CompanionProcess>>,
    generation: u64,
    url: String,
    campaign_id: String,
    variant_id: String,
    name: String,
    log: PathBuf,
}

impl Running {
    fn process(&self) -> MutexGuard<'_, CompanionProcess> {
        lock(&self.process)
    }

    fn describe(&self) -> CompanionRunning {
        CompanionRunning {
            campaign_id: self.campaign_id.clone(),
            variant_id: self.variant_id.clone(),
            url: self.url.clone(),
            pid: self.process().pid(),
            name: self.name.clone(),
        }
    }
}

/// 面板后端：一个版本一个，键是 `<槽位>/<版本目录>`。
///
/// 关窗**不**收进程；退出启动器时由 Job Object 兜底，正常路径会先走 `stop_all`。
#[derive(Default)]
pub(crate) struct CompanionPanel {
    running: Mutex<HashMap<String, Running>>,
    starting: Mutex<HashMap<String, Arc<AtomicBool>>>,
    start_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// 正在退出启动器：收窗口时不要再把主界面提出来。
    exiting: AtomicBool,
}

/// 面板在表里的键。
fn panel_key(campaign_id: &str, variant_id: &str) -> String {
    format!("{campaign_id}/{variant_id}")
}

fn key_in_slot(key: &str, campaign_id: &str) -> bool {
    key.strip_prefix(campaign_id)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn next_generation() -> u64 {
    NEXT_GENERATION.fetch_add(1, Ordering::Relaxed)
}

impl CompanionPanel {
    fn lock_running(&self) -> MutexGuard<'_, HashMap<String, Running>> {
        lock(&self.running)
    }

    fn lock_starting(&self) -> MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        lock(&self.starting)
    }

    fn start_lock(&self, key: &str) -> Arc<Mutex<()>> {
        let mut guards = lock(&self.start_locks);
        guards.entry(key.to_string()).or_default().clone()
    }

    fn release_start_lock(&self, key: &str, entry: &Arc<Mutex<()>>) {
        let mut guards = lock(&self.start_locks);
        if guards
            .get(key)
            .is_some_and(|current| Arc::ptr_eq(current, entry))
            && Arc::strong_count(entry) <= 2
        {
            guards.remove(key);
        }
    }

    fn begin_start(&self, key: &str) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.lock_starting()
            .insert(key.to_string(), Arc::clone(&cancel));
        cancel
    }

    fn finish_start(&self, key: &str, cancel: &Arc<AtomicBool>) {
        let mut starting = self.lock_starting();
        if starting
            .get(key)
            .is_some_and(|current| Arc::ptr_eq(current, cancel))
        {
            starting.remove(key);
        }
    }

    fn cancel_starting_where(&self, matches: impl Fn(&str) -> bool) -> bool {
        let mut starting = self.lock_starting();
        let keys: Vec<String> = starting
            .keys()
            .filter(|key| matches(key))
            .cloned()
            .collect();
        let mut cancelled = false;
        for key in keys {
            if let Some(cancel) = starting.remove(&key) {
                cancel.store(true, Ordering::Relaxed);
                cancelled = true;
            }
        }
        cancelled
    }

    /// 这个版本已经有后端在跑就返回它的地址、进程号与代次；死项留给 watcher 清理。
    fn reuse(&self, campaign_id: &str, variant_id: &str) -> Option<(String, u32)> {
        let guard = self.lock_running();
        let running = guard.get(&panel_key(campaign_id, variant_id))?;
        let mut process = running.process();
        if !process.exited().is_ok_and(|status| status.is_none()) {
            return None;
        }
        let pid = process.pid();
        Some((running.url.clone(), pid))
    }

    /// 这个版本正在跑的后端（不开窗，只读）。
    fn get(&self, campaign_id: &str, variant_id: &str) -> Option<(u64, String, Url)> {
        let guard = self.lock_running();
        let running = guard.get(&panel_key(campaign_id, variant_id))?;
        let backend = Url::parse(&running.url).ok()?;
        Some((running.generation, running.name.clone(), backend))
    }

    /// 按窗口代次找面板：面板窗口里的自绘顶栏要读它（地址 + 版本名）。
    fn describe_generation(&self, generation: u64) -> Option<CompanionPanelInfo> {
        let guard = self.lock_running();
        let running = guard
            .values()
            .find(|running| running.generation == generation)?;
        Some(CompanionPanelInfo {
            url: running.url.clone(),
            name: running.name.clone(),
        })
    }

    /// 按窗口代次结束面板（面板窗口菜单里的「结束控制面板」）。
    fn stop_generation(&self, app: &AppHandle, generation: u64) {
        let running = {
            let mut starting = self.lock_starting();
            let mut guard = self.lock_running();
            let key = guard
                .iter()
                .find(|(_, running)| running.generation == generation)
                .map(|(key, _)| key.clone());
            let running = key.as_deref().and_then(|key| guard.remove(key));
            if let Some(cancel) = key.and_then(|key| starting.remove(&key)) {
                cancel.store(true, Ordering::Relaxed);
            }
            running
        };
        self.finish_stops(app, running.into_iter().collect());
    }

    /// 按表键结束面板（面板窗口菜单里的「结束控制面板」）。
    fn stop_key(&self, app: &AppHandle, key: &str) {
        self.cancel_starting_where(|candidate| candidate == key);
        let running = self.lock_running().remove(key);
        self.finish_stops(app, running.into_iter().collect());
    }

    fn finish_stops(&self, app: &AppHandle, victims: Vec<Running>) {
        for running in &victims {
            close_window(app, running.generation);
        }
        emit_changed(app);
        for running in victims {
            running.process().terminate();
        }
    }

    /// 结束某个版本的面板（进程 + 窗口）。
    pub(crate) fn stop(&self, app: &AppHandle, campaign_id: &str, variant_id: &str) {
        self.stop_key(app, &panel_key(campaign_id, variant_id));
    }

    /// 结束某个战役下所有版本的面板（切版本 / 停用时用）。
    pub(crate) fn stop_slot(&self, app: &AppHandle, campaign_id: &str) {
        self.cancel_starting_where(|key| key_in_slot(key, campaign_id));
        let victims: Vec<Running> = {
            let mut guard = self.lock_running();
            let keys: Vec<String> = guard
                .iter()
                .filter(|(key, running)| {
                    key_in_slot(key, campaign_id) || running.campaign_id == campaign_id
                })
                .map(|(key, _)| key.clone())
                .collect();
            keys.into_iter()
                .filter_map(|key| guard.remove(&key))
                .collect()
        };
        self.finish_stops(app, victims);
    }

    /// 结束所有面板（退出启动器 / 停用全部战役）。
    pub(crate) fn stop_all(&self, app: &AppHandle) {
        self.cancel_starting_where(|_| true);
        let all: Vec<Running> = {
            let mut guard = self.lock_running();
            guard.drain().map(|(_, running)| running).collect()
        };
        self.finish_stops(app, all);
    }

    /// 当前在跑的面板；只读，不清理已经自己退出的项。
    pub(crate) fn snapshot(&self) -> Vec<CompanionRunning> {
        let guard = self.lock_running();
        let mut list: Vec<CompanionRunning> = guard.values().map(Running::describe).collect();
        list.sort_by(|a, b| {
            a.campaign_id
                .cmp(&b.campaign_id)
                .then_with(|| a.variant_id.cmp(&b.variant_id))
        });
        list
    }

    /// 退出启动器之前调用：之后的窗口销毁不再把主界面提出来。
    pub(crate) fn begin_exit(&self) {
        self.exiting.store(true, Ordering::Relaxed);
    }

    /// 面板窗口被关掉：只关视图，进程照旧跑；把主界面提回前面即可。
    pub(crate) fn window_closed(&self, app: &AppHandle, label: &str) {
        if self.exiting.load(Ordering::Relaxed) {
            return;
        }
        if generation_of_label(label).is_some() {
            crate::show_main_window(app);
        }
    }
}

/// 判断版本是否已启用：按安装清单判定（自制战役可同时启用多个版本，`slot.active` 仅记录最后选中的版本）。
fn variant_is_active(state: &AppState, campaign_id: &str, variant_id: &str) -> bool {
    let installation = state
        .installation
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    miyin_core::library::activation::variant_enabled(
        &state.library,
        installation.as_ref(),
        campaign_id,
        variant_id,
    )
}

/// 启动某个战役版本自带的控制面板；已经在跑就复用，返回窗口应加载的地址与进程号。
#[tauri::command(async)]
pub(crate) fn companion_open(
    campaign_id: String,
    variant_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CompanionLaunch, String> {
    let index = state.library.index();
    let slot = index
        .slots
        .get(&campaign_id)
        .ok_or_else(|| "未找到此战役".to_string())?;
    let variant = slot
        .variants
        .iter()
        .find(|variant| variant.id == variant_id)
        .ok_or_else(|| "未找到此版本".to_string())?;
    if !variant_is_active(&state, &campaign_id, &variant_id) {
        return Err("请先启用该版本后再打开控制面板".to_string());
    }

    let key = panel_key(&campaign_id, &variant_id);
    let start_lock = state.companion.start_lock(&key);
    let start_guard = lock(&start_lock);
    let result = (|| {
        // 单飞内先复用：不重新分配端口、不重启，面板里的状态还在。
        if let Some((url, pid)) = state.companion.reuse(&campaign_id, &variant_id) {
            return Ok(CompanionLaunch {
                url,
                pid,
                reused: true,
            });
        }

        let cancel = state.companion.begin_start(&key);
        let name = variant.name.clone();
        let prepared = (|| {
            let root = state.library.slot_dir(&campaign_id).join(&variant_id);
            let extension = companion::read_extension(&root)
                .map_err(|error| error.to_string())?
                .or_else(|| variant.companion.clone())
                .ok_or_else(|| "该版本没有自带控制面板".to_string())?;
            if let Some(error) = extension.error.as_deref() {
                return Err(format!("「{name}」控制面板不可用：{error}"));
            }
            if !extension.supported_version() {
                return Err(format!(
                    "「{name}」的面板契约版本 {} 不受支持（当前支持 v{}）",
                    extension.version,
                    companion::MIYIN_COMPANION_VERSION
                ));
            }
            let manifest = companion::load_manifest(&root, &extension)
                .map_err(|error| format!("「{name}」{error}"))?;
            let installation = crate::require_installation(&state)?;
            companion::validate_game_version(
                manifest
                    .requirements
                    .as_ref()
                    .and_then(|requirements| requirements.sc2_min_version.as_deref()),
                installation.version.as_deref(),
            )
            .map_err(|error| format!("「{name}」{error}"))?;
            let port = companion::free_port().map_err(|error| error.to_string())?;
            let plan = companion::plan(&manifest, &root, port)
                .map_err(|error| format!("「{name}」{error}"))?;
            // 面板由启动器拉起：把启动器已解析的游戏安装目录注入子进程环境，
            // 面板据此使用同一份安装，不必自己再猜一遍。
            let sc2_root = installation.root.display().to_string();
            let env = vec![("SC2PATH", sc2_root.clone()), ("SLAY_SC2_ROOT", sc2_root)];
            Ok::<_, String>((plan, root.join(".miyin-companion.log"), env))
        })();
        let (plan, log_path, env) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                state.companion.finish_start(&key, &cancel);
                return Err(error);
            }
        };
        if cancel.load(Ordering::Relaxed) {
            state.companion.finish_start(&key, &cancel);
            return Err("控制面板启动已取消".into());
        }

        let process = match CompanionProcess::start(&plan, &log_path, &cancel, &env) {
            Ok(process) => process,
            Err(error) => {
                state.companion.finish_start(&key, &cancel);
                return Err(format!("「{name}」{error}"));
            }
        };
        let pid = process.pid();
        let generation = next_generation();
        let process = Arc::new(Mutex::new(process));
        let running = Running {
            process: Arc::clone(&process),
            generation,
            url: plan.url.clone(),
            campaign_id: campaign_id.clone(),
            variant_id: variant_id.clone(),
            name,
            log: log_path,
        };

        // 与 stop 使用同一锁序：token 仍登记且版本仍启用，才允许启动结果落地。
        let previous = (|| {
            let mut starting = state.companion.lock_starting();
            let token_active = starting
                .get(&key)
                .is_some_and(|current| Arc::ptr_eq(current, &cancel))
                && !cancel.load(Ordering::Relaxed);
            if !token_active {
                return None;
            }
            let mut running_guard = state.companion.lock_running();
            if !variant_is_active(&state, &campaign_id, &variant_id) {
                return None;
            }
            let previous = running_guard.insert(key.clone(), running);
            starting.remove(&key);
            Some(previous)
        })();
        let Some(previous) = previous else {
            state.companion.finish_start(&key, &cancel);
            lock(&process).terminate();
            return Err("控制面板启动已取消".into());
        };

        if let Some(previous) = previous {
            close_window(&app, previous.generation);
            previous.process().terminate();
        }
        watch(app.clone(), key.clone(), generation);
        emit_changed(&app);
        Ok(CompanionLaunch {
            url: plan.url,
            pid,
            reused: false,
        })
    })();
    drop(start_guard);
    state.companion.release_start_lock(&key, &start_lock);
    result
}

/// 在启动器里打开（或唤回）某个版本的面板窗口。
///
/// 窗口必须在**主线程**上创建：命令带 (async) 会跑到工作线程，那里建出来的窗口
/// WebView2 起不来，Tauri 读窗口状态直接报 "failed to receive message from webview"。
/// 所以这里把建窗动作丢回主线程，再用通道把结果带回来。
#[tauri::command(async)]
pub(crate) fn companion_show(
    campaign_id: String,
    variant_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (generation, name, backend) = state
        .companion
        .get(&campaign_id, &variant_id)
        .ok_or_else(|| "控制面板尚未启动".to_string())?;

    let (sender, receiver) = std::sync::mpsc::channel();
    let main_app = app.clone();
    app.run_on_main_thread(move || {
        let _ = sender.send(ensure_window(&main_app, generation, &name, &backend));
    })
    .map_err(|error| format!("无法调度面板窗口创建：{error}"))?;
    match receiver.recv_timeout(Duration::from_secs(30)) {
        Ok(result) => result,
        Err(_) => Err("面板窗口创建超时".to_string()),
    }
}

/// 面板窗口的自绘顶栏要的数据：面板地址与版本名。
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CompanionPanelInfo {
    /// 面板地址（回环）。
    pub url: String,
    /// 版本显示名。
    pub name: String,
}

/// 面板窗口启动时取自己的目标地址（窗口 label 里带启动代次）。
#[tauri::command(async)]
pub(crate) fn companion_panel_info(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<CompanionPanelInfo, String> {
    let generation =
        generation_of_label(window.label()).ok_or_else(|| "不是面板窗口".to_string())?;
    state
        .companion
        .describe_generation(generation)
        .ok_or_else(|| "控制面板已停止".to_string())
}

/// 面板窗口顶栏上的按钮：返回启动器 / 收起 / 最小化 / 最大化 / 结束面板。
#[tauri::command(async)]
pub(crate) fn companion_panel_action(
    action: String,
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    match action.as_str() {
        "back" | "hide" => {
            let _ = window.hide();
            crate::show_main_window(&app);
        }
        "minimize" => {
            let _ = window.minimize();
        }
        "toggle-maximize" => {
            if window.is_maximized().unwrap_or(false) {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        }
        "stop" => {
            if let Some(generation) = generation_of_label(window.label()) {
                state.companion.stop_generation(&app, generation);
            }
            let _ = window.destroy();
        }
        other => return Err(format!("未知的面板动作：{other}")),
    }
    Ok(())
}

/// 结束某个版本的面板后端（卡片上的「结束」）。
#[tauri::command(async)]
pub(crate) fn companion_stop(
    campaign_id: String,
    variant_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) {
    state.companion.stop(&app, &campaign_id, &variant_id);
}

/// 当前在跑的面板；界面用它画每个版本的状态。
#[tauri::command(async)]
pub(crate) fn companion_running(state: State<'_, AppState>) -> Vec<CompanionRunning> {
    state.companion.snapshot()
}

/// 退出启动器（确认框里选了「退出并结束面板」）：先收掉所有面板，再退出。
#[tauri::command(async)]
pub(crate) fn quit_launcher(app: AppHandle, state: State<'_, AppState>) {
    state.companion.begin_exit();
    state.companion.stop_all(&app);
    app.exit(0);
}

/// 最小化到托盘（确认框里的「最小化到托盘」）：面板继续在后台运行。
#[tauri::command(async)]
pub(crate) fn hide_launcher(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

/// 盯住面板进程：它自己退出（崩溃 / 被结束）时收掉窗口、把启动器提回前面，再说明原因。
fn watch(app: AppHandle, key: String, generation: u64) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(WATCH_INTERVAL);
            let Some(state) = app.try_state::<AppState>() else {
                return;
            };
            let process = {
                let guard = state.companion.lock_running();
                let Some(running) = guard.get(&key) else {
                    return;
                };
                if running.generation != generation {
                    return;
                }
                Arc::clone(&running.process)
            };
            let code = match lock(&process).exited() {
                Ok(None) => continue,
                Ok(Some(status)) => status.code(),
                Err(_) => None,
            };
            let exited = {
                let mut guard = state.companion.lock_running();
                let Some(running) = guard.get(&key) else {
                    return;
                };
                if running.generation != generation {
                    return;
                }
                guard.remove(&key)
            };
            let Some(exited) = exited else {
                return;
            };
            close_window(&app, generation);
            if !state.companion.exiting.load(Ordering::Relaxed) {
                crate::show_main_window(&app);
            }
            emit_changed(&app);
            let pid = exited.process().pid();
            let _ = app.emit(
                COMPANION_EXITED_EVENT,
                CompanionExit {
                    pid,
                    code,
                    log: exited.log.to_string_lossy().into_owned(),
                    campaign_id: exited.campaign_id,
                    variant_id: exited.variant_id,
                },
            );
            return;
        }
    });
}

fn emit_changed(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let _ = app.emit(COMPANION_CHANGED_EVENT, state.companion.snapshot());
}

/// 把面板窗口要用的地址与版本名塞进查询串（纯 ASCII 百分号编码）。
fn encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// 打开（或唤回）面板窗口：窗口里是启动器自己的顶栏，下面才是面板页面。
///
/// 重写原因：旧版「点一下、窗口闪一下就没了」。旧实现压着关闭事件（prevent_close + hide），
/// 又依赖窗口启动时的 IPC 才能拿到地址；任一步出问题，窗口就会被自己藏起来或留白。
/// 现在：地址直接写进查询串（不依赖 IPC），关闭事件不再拦截（点 X 就是关掉，后端继续跑，
/// 再点卡片会重建窗口），并且建完就 show、再用 is_visible 复核，不可见就把原因报给界面。
fn ensure_window(
    app: &AppHandle,
    generation: u64,
    name: &str,
    backend: &Url,
) -> Result<(), String> {
    let label = label_of(generation);
    if let Some(window) = app.get_webview_window(&label) {
        window
            .show()
            .map_err(|error| format!("面板窗口唤回失败：{error}"))?;
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }

    let shell = app
        .get_webview_window("main")
        .ok_or_else(|| "无法确定面板外壳地址".to_string())?
        .url()
        .map_err(|error| format!("无法确定面板外壳地址：{error}"))?;
    let backend_url = backend.clone();
    let target = WebviewUrl::App(
        format!(
            "panel.html?url={}&name={}",
            encode_query(backend.as_str()),
            encode_query(name)
        )
        .into(),
    );
    let mut builder = WebviewWindowBuilder::new(app, &label, target)
        .title(format!("{name} · 控制面板"))
        .inner_size(1200.0, 800.0)
        .min_inner_size(720.0, 480.0)
        .center()
        .decorations(false)
        .on_navigation(move |url| allowed_navigation(url, &shell, &backend_url))
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
    if let Some(args) = window::panel_browser_args(&app.config().app.windows) {
        builder = builder.additional_browser_args(&args);
    }
    let window = builder
        .build()
        .map_err(|error| format!("无法创建面板窗口：{error}"))?;

    window
        .show()
        .map_err(|error| format!("面板窗口显示失败：{error}"))?;
    let _ = window.set_focus();
    match window.is_visible() {
        Ok(true) => Ok(()),
        Ok(false) => Err("面板窗口创建后不可见".to_string()),
        Err(error) => Err(format!("面板窗口状态读取失败：{error}")),
    }
}

/// 关掉某个面板启动代次的窗口；窗口已经不在了就什么也不做。
fn close_window(app: &AppHandle, generation: u64) {
    if let Some(window) = app.get_webview_window(&label_of(generation)) {
        let _ = window.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_keys_do_not_match_sibling_slugs() {
        assert!(key_in_slot("custom/a", "custom"));
        assert!(!key_in_slot("customized/a", "custom"));
        assert!(!key_in_slot("custom", "custom"));
    }

    #[test]
    fn stale_start_cleanup_keeps_the_new_token_and_lock() {
        let panel = CompanionPanel::default();
        let old_token = panel.begin_start("custom/a");
        panel.finish_start("custom/a", &old_token);
        let new_token = panel.begin_start("custom/a");
        panel.finish_start("custom/a", &old_token);
        assert!(
            panel
                .lock_starting()
                .get("custom/a")
                .is_some_and(|current| Arc::ptr_eq(current, &new_token))
        );

        let old_lock = panel.start_lock("custom/b");
        let new_lock = panel.start_lock("custom/b");
        panel.release_start_lock("custom/b", &old_lock);
        assert!(
            panel
                .start_locks
                .lock()
                .unwrap()
                .get("custom/b")
                .is_some_and(|lock| Arc::ptr_eq(lock, &new_lock))
        );
        drop(old_lock);
        panel.release_start_lock("custom/b", &new_lock);
        assert!(!panel.start_locks.lock().unwrap().contains_key("custom/b"));
    }

    #[test]
    fn cancelling_a_start_removes_and_signals_its_token() {
        let panel = CompanionPanel::default();
        let cancel = panel.begin_start("custom/a");
        assert!(panel.cancel_starting_where(|key| key == "custom/a"));
        assert!(cancel.load(Ordering::Relaxed));
        assert!(!panel.cancel_starting_where(|key| key == "custom/a"));
    }
}
