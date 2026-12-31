//! exe 式自定义启动器：直接以独立进程启动，弥音只提供启动参数（清单声明的环境变量
//! 与配置文件），不托管它的窗口，也不接管它的进程生命周期。
//!
//! 以前这里把启动器窗口收进弥音的托管窗口（`SetParent` + 顶栏外壳）。托管会打断顶层
//! 窗口的激活语义 —— 按焦点开关音频的启动器会一直静音 —— 也让启动器没法自己改几何进
//! 全屏；所以不要再走那条路。窗口、焦点、全屏、退出都归它自己。
//!
//! 启动参数是通用机制：包在清单里声明 `launcher.env` / `launcher.config`，值里用
//! `{sc2}` 表示识别到的游戏安装目录。启动器自己怎么找游戏（ini 键名、注册表、命令行）
//! 不进入我们的代码 —— 作者自己写。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tauri::State;

use crate::AppState;

/// 从索引里找出这个版本声明的 exe 式启动器（路径已按版本目录解析过）。
fn launcher_of(
    state: &AppState,
    campaign_id: &str,
    variant_id: &str,
) -> Result<(PathBuf, PathBuf, miyin_core::companion::CompanionExtension), String> {
    let index = state.library.index();
    let slot = index
        .slots
        .get(campaign_id)
        .ok_or_else(|| "未找到此战役".to_string())?;
    let variant = slot
        .variants
        .iter()
        .find(|variant| variant.id == variant_id)
        .ok_or_else(|| "未找到此版本".to_string())?;
    let installation = state
        .installation
        .lock()
        .map_err(crate::lock_error)?
        .clone();
    // 「启用没」按安装清单算：自制战役可同时启用多部，slot.active 只记最后选中的那个
    if !miyin_core::library::activation::variant_enabled(
        &state.library,
        installation.as_ref(),
        campaign_id,
        variant_id,
    ) {
        return Err("请先启用该版本后再启动自定义启动器".to_string());
    }
    let root = state.library.slot_dir(campaign_id).join(variant_id);
    // 版本目录里的 metadata.json 只有指针（version / manifest），exe 是**导入时**
    // 从 package.json 回填进索引的 —— 两处都要看，缺一个就会「按钮在、点了说没有」。
    let mut extension = miyin_core::companion::read_extension(&root)
        .map_err(|error| error.to_string())?
        .or_else(|| variant.companion.clone())
        .ok_or_else(|| "该版本没有自带自定义启动器".to_string())?;
    if let Some(indexed) = &variant.companion {
        if extension.exe.is_none() {
            extension.exe = indexed.exe.clone();
        }
        if extension.title.is_none() {
            extension.title = indexed.title.clone();
        }
        if extension.launch.is_none() {
            extension.launch = indexed.launch.clone();
        }
    }
    let relative = extension
        .exe
        .as_deref()
        .ok_or_else(|| "该版本没有自带 exe 式自定义启动器".to_string())?;
    let path = miyin_core::safety::ensure_within(&root, &root.join(relative))
        .map_err(|error| format!("启动器路径无效：{error}"))?;
    if !path.is_file() {
        return Err(format!("未找到启动器：{}", path.display()));
    }
    if let Some(installation) = installation.as_ref() {
        miyin_core::library::activation::switch_saves(
            &state.library,
            installation,
            campaign_id,
            Some(variant_id),
        )
        .map_err(|e| e.to_string())?;
        miyin_core::library::activation::prepare_variant_hotkeys(
            &state.library,
            installation,
            campaign_id,
            Some(variant_id),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok((path, root, extension))
}

/// 独立进程启动：注入清单声明的环境变量与配置文件，启动后不再管理这个进程。
#[tauri::command(async)]
pub(crate) fn native_launcher_spawn(
    state: State<'_, AppState>,
    campaign_id: String,
    variant_id: String,
) -> Result<(), String> {
    let (exe, root, extension) = launcher_of(&state, &campaign_id, &variant_id)?;
    let game = crate::require_installation(&state).ok().map(|it| it.root);
    let envs = prepare_launch(&root, &extension, game.as_deref());
    let mut command = Command::new(&exe);
    command.current_dir(exe.parent().unwrap_or(Path::new(".")));
    for (key, value) in &envs {
        command.env(key, value);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    miyin_core::platform::hide_console(&mut command);
    command
        .spawn()
        .map_err(|error| format!("启动自定义启动器失败：{error}"))?;
    Ok(())
}

/// 按清单准备好环境变量与配置文件，返回要注入给子进程的环境变量。
fn prepare_launch(
    root: &Path,
    extension: &miyin_core::companion::CompanionExtension,
    game: Option<&Path>,
) -> Vec<(String, String)> {
    let Ok(manifest) = miyin_core::companion::load_manifest(root, extension) else {
        return Vec::new();
    };
    let sc2 = game.map(|path| path.to_string_lossy().into_owned());
    let render = |value: &str| match &sc2 {
        Some(root) => value.replace("{sc2}", root),
        None => value.to_string(),
    };

    let mut envs = Vec::new();
    if let Some(env) = &manifest.launcher.env {
        for (key, value) in env {
            if value.contains("{sc2}") && sc2.is_none() {
                continue;
            }
            envs.push((key.clone(), render(value)));
        }
    }
    for config in &manifest.launcher.config {
        let set: Vec<(String, String)> = config
            .set
            .iter()
            .filter(|(_, value)| !(value.contains("{sc2}") && sc2.is_none()))
            .map(|(key, value)| (key.clone(), render(value)))
            .collect();
        if set.is_empty() {
            continue;
        }
        let path = root.join(&config.file);
        match miyin_core::safety::ensure_within(root, &path) {
            Ok(path) => write_ini_keys(&path, &set),
            Err(error) => eprintln!("[miyin] 清单中的配置文件路径无效：{error}"),
        }
    }
    envs
}

/// 把声明的键写进 INI 风格的文件：只改这几行，其它行原样保留；文件不在就新建。
fn write_ini_keys(path: &Path, set: &[(String, String)]) {
    let existing = match std::fs::read(path) {
        Ok(bytes) => match String::from_utf8(bytes.clone()) {
            Ok(text) => text,
            Err(_) => {
                // 不认识的编码（可能是 UTF-16）：先备份再重写，不吞用户配置
                let _ = std::fs::write(path.with_extension("bak"), &bytes);
                String::new()
            }
        },
        Err(_) => String::new(),
    };
    let mut lines: Vec<String> = Vec::new();
    let mut used = vec![false; set.len()];
    for line in existing.lines() {
        let mut replaced = false;
        for (index, (key, value)) in set.iter().enumerate() {
            if line.trim_start().starts_with(&format!("{key}=")) {
                lines.push(format!("{key}={value}"));
                used[index] = true;
                replaced = true;
                break;
            }
        }
        if !replaced {
            lines.push(line.to_string());
        }
    }
    for (index, (key, value)) in set.iter().enumerate() {
        if !used[index] {
            lines.push(format!("{key}={value}"));
        }
    }
    let body = format!("{}\r\n", lines.join("\r\n"));
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 只改声明的键，其余行（模式 / 速度 / 语言）原样保留。
    #[test]
    fn writes_declared_keys_and_keeps_the_rest() {
        let dir = tempfile::tempdir().expect("临时目录");
        let ini = dir.path().join("launcher.ini");
        std::fs::write(
            &ini,
            "DisplayMode=1\r\nGameRoot=Z:\\old\\place\r\nGameSpeed=2\r\n",
        )
        .expect("旧配置");

        write_ini_keys(
            &ini,
            &[("GameRoot".to_string(), "D:\\Game\\SC2".to_string())],
        );

        let text = std::fs::read_to_string(&ini).expect("写回");
        assert!(text.contains("GameRoot=D:\\Game\\SC2"));
        assert!(!text.contains("Z:\\old"));
        assert!(text.contains("DisplayMode=1"));
        assert!(text.contains("GameSpeed=2"));
    }

    /// 文件不存在：新建，只带声明的键。
    #[test]
    fn creates_the_config_when_missing() {
        let dir = tempfile::tempdir().expect("临时目录");
        let ini = dir.path().join("launcher.ini");
        write_ini_keys(
            &ini,
            &[("GameRoot".to_string(), "D:\\Game\\SC2".to_string())],
        );
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap().trim(),
            "GameRoot=D:\\Game\\SC2"
        );
    }

    /// {sc2} 换成游戏目录；没有安装目录时，带 {sc2} 的项整条跳过。
    #[test]
    fn contract_renders_the_game_root_placeholder() {
        let dir = tempfile::tempdir().expect("临时目录");
        let manifest = serde_json::json!({
            "content": {"root": "."},
            "launcher": {
                "dir": ".",
                "exe": "a.exe",
                "env": {"SC2PATH": "{sc2}", "MIYIN_TEST": "1"},
                "config": [{"file": "launcher.ini", "set": {"GameRoot": "{sc2}"}}]
            }
        });
        std::fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
        let extension = miyin_core::companion::CompanionExtension {
            version: 1,
            manifest: None,
            error: None,
            exe: None,
            title: None,
            launch: None,
            panel: None,
        };

        let envs = prepare_launch(dir.path(), &extension, Some(Path::new("D:\\Game\\SC2")));
        assert!(envs.contains(&("SC2PATH".to_string(), "D:\\Game\\SC2".to_string())));
        assert!(envs.contains(&("MIYIN_TEST".to_string(), "1".to_string())));
        let ini = std::fs::read_to_string(dir.path().join("launcher.ini")).unwrap();
        assert!(ini.contains("GameRoot=D:\\Game\\SC2"));

        let none = prepare_launch(dir.path(), &extension, None);
        assert_eq!(none, vec![("MIYIN_TEST".to_string(), "1".to_string())]);
    }
}
