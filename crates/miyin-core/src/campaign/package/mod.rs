//! 战役包预检。
//!
//! 在真正解压之前，先把压缩包"读一遍"，回答三个问题：
//!
//! 1. **这是什么格式**（CCM `metadata.txt` / 弥音标准 `metadata.json` / 无元数据）
//! 2. **里面写了什么**（名称、作者、版本、归属资料片、地图数量）
//! 3. **能不能装**（条目名是否越界、是否超过体积与条目数上限、是否根本没有地图）
//!
//! # 相比参考实现修正了什么
//!
//! - **补上了 zip-slip 校验**。参考实现完全依赖第三方库的路径处理行为，
//!   一旦换库或升级就可能把文件写到游戏目录之外。
//! - **解压前先算总字节数与条目数**，挡掉 zip bomb。
//! - **识别元数据所在的内容根**（`MyCampaign/metadata.txt` 这种最常见布局），
//!   解压时剥离该前缀 —— 参考实现处理这种包时必然报 `EPERM/ENOTEMPTY`。
//! - **zip 内文件名编码异常时给出提示**，而不是让用户面对乱码文件夹。
//!
//! # 拆分
//!
//! - types：结果与载荷的形状、体积上限（对外的类型都在这里）
//! - layout：**包内布局**（内容根、包根是不是游戏目录镜像）—— 只分析一次
//! - paths：包内路径 -> 游戏目录落点的纯函数（判定表）
//! - payloads：从条目清单里认出地图与模组
//! - extract：解压到目标目录
//!
//! inspect 本身只做编排：安全闸门 -> 元数据 -> 布局 -> 载荷 -> 归属 -> 命名。
//! 各步之间**顺序不能换**（后一步依赖前一步的结论，问题清单也按这个顺序出）。

mod companion;
mod companion_extract;
mod declared;
mod extract;
mod layout;
mod paths;
mod payloads;
mod types;

#[cfg(test)]
mod tests;

pub use companion_extract::{
    extract_to as extract_companion_to, normalize_manifest as normalize_companion_manifest,
};
pub use extract::{ExtractStats, extract_to, extract_to_with_password};
pub(crate) use paths::payload_target;
pub use paths::{known_campaign_prefix, safe_entry_path};
pub(crate) use payloads::payload_root;
pub use payloads::{count_payloads, is_our_metadata_dir};
pub use types::{
    MAX_ENTRIES, MIYIN_FORMAT_VERSION, PackageInspection, Payload, PayloadTarget, UNKNOWN_AUTHOR,
};

use std::path::{Path, PathBuf};

use crate::campaign::contents;
use crate::campaign::identify::{self, Identification, MAX_SCANNED_MAPS};
use crate::campaign::metadata::{CampaignType, PackageKind};
use crate::campaign::sanitize::sanitize_dir_name;
use crate::campaign::{CampaignFormat, HealthIssue};
use crate::error::{Error, Result};

use self::declared::read_declarations;
use self::extract::read_entry;
use self::layout::Layout;
use self::payloads::collect_payloads;
use self::types::{Entry, unusable};

/// 读取并检查一个战役包。
pub fn inspect(path: &Path) -> Result<PackageInspection> {
    inspect_with_password(path, None)
}

/// 读取并检查一个战役包，带密码。
///
/// 加密的包**不当作错误**：返回 `installable = false` + `needs_password = true`
/// 和一条稳定的 issue（`PASSWORD_REQUIRED` / `PASSWORD_WRONG`），界面据此弹密码框，
/// 用户填完带着密码再预检一次。
pub fn inspect_with_password(path: &Path, password: Option<&str>) -> Result<PackageInspection> {
    let inspection = inspect_source(path, password)?;
    let inspection = fallback_single_subdir(path, inspection)?;
    fallback_single_top_dir(path, password, inspection)
}

/// 真正的预检（不带「唯一子文件夹 / 唯一顶层目录」兜底，兜底那边要复用这一份）。
fn inspect_source(path: &Path, password: Option<&str>) -> Result<PackageInspection> {
    inspect_source_with(path, password, "")
}

/// 同 [`inspect_source`]，但先剥掉压缩包里的一层前缀（`strip` 是顶层目录名）。
fn inspect_source_with(
    path: &Path,
    password: Option<&str>,
    strip: &str,
) -> Result<PackageInspection> {
    let opened = match crate::library::incremental_patch::full_import_listing(path)? {
        Some(entries) => Ok(contents::Contents::from_listing(path, password, entries)),
        None => contents::Contents::open_source(path, password),
    };
    let mut archive = match opened {
        Ok(archive) => archive,
        Err(error @ (Error::PasswordRequired(_) | Error::WrongPassword)) => {
            return Ok(password_needed(path, &error));
        }
        Err(error) => {
            return Ok(unusable(
                path,
                "NOT_AN_ARCHIVE",
                format!("无法读取该压缩包：{error}"),
                "请确认文件完整；若仍无法读取，请解压后重新打包为 zip",
            ));
        }
    };

    // ---- 安全闸门 ----
    let (entries, unpacked_bytes, mut issues) = scan_entries(&archive);
    // 兜底路径：所有路径都相对剥掉的那一层
    let entries = rebase_entries(entries, strip);

    // ---- 元数据 ----
    let (mut declared, mut campaign_type) = read_declarations(&mut archive, &entries, &mut issues);

    // companion 的内容根是安装契约，优先于历史布局推断；面板清单本身有问题时
    // 仍按旧布局安装战役，只把面板标为不可用。
    let companion_layout = companion::inspect(
        &mut archive,
        &entries,
        &declared.content_root,
        declared.companion.clone(),
        &mut issues,
    );
    declared.companion = companion_layout.extension;
    let companion_issue = companion_layout.issue;
    let has_companion_content = companion_layout.content_root.is_some();
    let companion_root = companion_layout.content_root;

    // ---- 布局（内容根 + 包根是不是游戏目录镜像）----
    let metadata_dir =
        (declared.format != CampaignFormat::Plain).then_some(declared.content_root.as_str());
    let mut layout = layout::analyze(&entries, metadata_dir);
    if let Some(root) = companion_root {
        let version_root = declared.content_root.clone();
        companion::normalize_metadata_paths(&mut declared, &version_root, &root);
        layout.content_root = root;
        let companion_root = layout.content_root.clone();
        layout.game_root_mirror = entries.iter().any(|entry| {
            paths::strip_prefix(&entry.relative, &companion_root)
                .and_then(|relative| {
                    relative
                        .components()
                        .next()
                        .map(|first| first.as_os_str().to_owned())
                })
                .and_then(|first| first.to_str().map(str::to_owned))
                .is_some_and(|first| first.eq_ignore_ascii_case("Mods"))
        });
    }
    issues.extend(layout.issues.clone());
    let content_root = layout.content_root.clone();

    // ---- 载荷 ----
    let mut kind = declared.kind;
    let payloads = build_payloads(&entries, &layout, &mut kind, &mut issues);
    let file_overlay = (declared.format == CampaignFormat::Plain || kind == PackageKind::Patch)
        && payloads::is_file_overlay(
            path,
            &entries,
            &content_root,
            &payloads,
            declared.kind == PackageKind::Patch,
        );
    if file_overlay {
        kind = PackageKind::Patch;
        issues.push(HealthIssue::warning(
            "FILE_OVERLAY",
            "逐文件覆盖补丁，请选择含对应展开地图或模组的目标 Mod。未涉及的文件将保留。",
        ));
    }
    check_duplicate_targets(&payloads, &mut issues);

    // ---- 归属 ----
    let identification = resolve_identification(
        &mut archive,
        &entries,
        &content_root,
        &payloads,
        kind,
        &mut campaign_type,
        &mut issues,
    );

    // 按**载荷**数（单文件和目录树都算一个），模组再按文件夹去重
    let (map_count, mod_count) = count_payloads(&payloads);

    // 空包直接判为不可安装，而不是"可安装但没有内容" ——
    // 现实里这多半意味着包是坏的或下载不完整
    if payloads.is_empty() {
        issues.push(
            HealthIssue::broken("NO_CONTENT", "包内没有找到 .SC2Map 地图或 .SC2Mod 模组")
                .with_hint("包可能是坏的、下载不完整，或者根本不是战役包"),
        );
    }

    // 最小地图包：没有任何元数据时，名字取压缩包名、作者记为未知
    let mut author = declared.author;
    if declared.format == CampaignFormat::Plain && author.is_none() {
        author = Some(UNKNOWN_AUTHOR.to_string());
    }

    let declared_mods = resolve_declared_mods(&declared.mods_raw, &payloads, &mut issues);

    if kind == PackageKind::Patch && declared.requires.is_empty() {
        issues.push(
            HealthIssue::warning(
                "PATCH_UNBOUND",
                "这是一个没有声明依赖的补丁，只能手动指定要打给哪个战役",
            )
            .with_hint("包作者可以在元数据里写 requires 来让启动器自动匹配"),
        );
    }

    // ---- 命名 ----
    let suggested_dir_name = resolve_dir_name(path, declared.name.as_deref(), &mut issues);

    // 先算出来：campaign_type 马上要被移进结构体
    let suggested_slot = campaign_type.main_slot().map(str::to_string);

    Ok(PackageInspection {
        path: path.to_path_buf(),
        installable: !issues
            .iter()
            .any(|issue| issue.level == crate::campaign::HealthLevel::Broken),
        needs_password: false,
        format: declared.format,
        name: declared.name,
        author,
        version: declared.version,
        description: declared.description,
        campaign_type,
        cover: declared.cover,
        tags: declared.tags,
        kind,
        file_overlay,
        id: declared.id,
        requires: declared.requires,
        priority: declared.priority,
        payloads,
        overrides: declared.overrides,
        companion: declared.companion,
        main_map: declared.main_map,
        doc: declared.doc,
        declared_mods,
        modid: declared.modid,
        identification,
        suggested_slot,
        content_root: content_root.clone(),
        version_root: if has_companion_content {
            declared.content_root.clone()
        } else {
            content_root
        },
        companion_issue,
        suggested_dir_name,
        map_count,
        mod_count,
        entry_count: entries.len(),
        unpacked_bytes,
        issues,
    })
}

/// 「缺密码 / 密码不对」那一份结果。
///
/// **不是错误** —— 加密包本来就该先问密码，把它报成「读不了」会让用户以为文件坏了。
fn password_needed(path: &Path, error: &Error) -> PackageInspection {
    let mut result = match error {
        Error::PasswordRequired(message) => unusable(
            path,
            "PASSWORD_REQUIRED",
            message.clone(),
            "请输入包作者提供的密码；密码遗失需由包作者重新打包",
        ),
        _ => unusable(
            path,
            "PASSWORD_WRONG",
            "压缩包密码不正确，请重新输入".to_string(),
            "请确认密码是否输入有误（注意大小写）；多次失败也可能是包已损坏",
        ),
    };
    result.needs_password = true;
    result
}

/// 唯一子文件夹兜底：用户「从文件夹导入」时常常选的是**包外面那一层**。
///
/// 只在来源是文件夹、预检说不清归属、且顶层恰好只有一个子目录时，拿那个子目录
/// 当根再读一次（**最多一层**）。读到东西就换成它的结果，并把那一层补进内容根 ——
/// 之后 `extract_to(原路径, 这个内容根)` 仍然自洽，剥离出来的就是真正的包内容。
fn fallback_single_subdir(path: &Path, inspection: PackageInspection) -> Result<PackageInspection> {
    if !path.is_dir()
        || inspection.file_overlay
        || inspection.suggested_slot.is_some()
        || path
            .file_name()
            .is_some_and(|name| payload_root(Path::new(name)).is_some())
    {
        return Ok(inspection);
    }

    let Some(child) = single_subdir(path) else {
        return Ok(inspection);
    };
    let Some(prefix) = child
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
    else {
        return Ok(inspection);
    };

    if payload_root(Path::new(&prefix)).is_some() {
        return Ok(inspection);
    }

    let nested = inspect_source(&child, None)?;
    if nested.has_blocking_issue() || nested.payloads.is_empty() {
        return Ok(inspection);
    }

    Ok(PackageInspection {
        path: path.to_path_buf(),
        content_root: if nested.content_root.is_empty() {
            prefix.clone()
        } else {
            format!("{prefix}/{}", nested.content_root)
        },
        version_root: if nested.version_root.is_empty() {
            prefix
        } else {
            format!("{prefix}/{}", nested.version_root)
        },
        ..nested
    })
}

/// 压缩包里**多套了一层目录**时的兜底：顶层恰好只有一个目录、而第一遍读不出可安装的包时，
/// 把这一层剥掉当包根再读一次（最多一层）。
///
/// 只在**已经读不通**（有阻断级问题，比如找不到地图）时才兜底 —— 正常包（包括顶层只有
/// `Maps/` 或一个战役目录的那种）一个字节都不动。
fn fallback_single_top_dir(
    path: &Path,
    password: Option<&str>,
    inspection: PackageInspection,
) -> Result<PackageInspection> {
    if path.is_dir() || !inspection.has_blocking_issue() {
        return Ok(inspection);
    }
    let Ok(archive) = contents::Contents::open_source(path, password) else {
        return Ok(inspection);
    };
    let Some(prefix) = single_top_dir(&archive) else {
        return Ok(inspection);
    };
    drop(archive);

    let nested = inspect_source_with(path, password, &prefix)?;
    if nested.has_blocking_issue() {
        return Ok(inspection);
    }
    Ok(PackageInspection {
        path: path.to_path_buf(),
        content_root: companion::join_prefix(&prefix, &nested.content_root),
        version_root: companion::join_prefix(&prefix, &nested.version_root),
        ..nested
    })
}

/// 压缩包顶层唯一的目录名；根上有散文件、或有多棵顶层目录时返回 `None`。
fn single_top_dir(archive: &contents::Contents) -> Option<String> {
    let mut found: Option<String> = None;
    for item in archive.entries() {
        let normalized = item.name.replace('\\', "/");
        let parts: Vec<&str> = normalized
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        let first = *parts.first()?;
        // 根上的散文件说明这一层不是唯一的包装目录
        if parts.len() == 1 && !item.is_dir {
            return None;
        }
        match &found {
            Some(existing) if existing != first => return None,
            Some(_) => {}
            None => found = Some(first.to_string()),
        }
    }
    found
}

/// 把条目路径里的 `strip` 这一层剥掉（空串表示不动）。
fn rebase_entries(entries: Vec<Entry>, strip: &str) -> Vec<Entry> {
    if strip.is_empty() {
        return entries;
    }
    let mut out = Vec::with_capacity(entries.len());
    for mut entry in entries {
        let Ok(rest) = entry.relative.strip_prefix(strip) else {
            continue;
        };
        if rest.as_os_str().is_empty() {
            continue;
        }
        entry.relative = rest.to_path_buf();
        out.push(entry);
    }
    out
}

/// 顶层唯一的子目录（散文件不算 —— 用户选的那层常带一个说明.txt）。
fn single_subdir(dir: &Path) -> Option<PathBuf> {
    let mut found: Option<PathBuf> = None;

    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(entry.path());
    }

    found
}

/// 阶段 1：安全闸门。
///
/// 把条目清单清出来，同时挡掉越界路径、超量条目、超大体量与非 UTF-8 文件名。
fn scan_entries(archive: &contents::Contents) -> (Vec<Entry>, u64, Vec<HealthIssue>) {
    let mut issues: Vec<HealthIssue> = Vec::new();
    let mut unpacked_bytes: u64 = 0;
    let mut unsafe_name: Option<String> = None;

    // 先把清单拷出来，后面读内容还要可变借用 archive
    let listing: Vec<(String, u64, bool)> = archive
        .entries()
        .iter()
        .map(|item| (item.name.clone(), item.size, item.is_dir))
        .collect();

    let mut entries: Vec<Entry> = Vec::with_capacity(listing.len());

    for (index, (raw, size, is_dir)) in listing.into_iter().enumerate() {
        let Some(relative) = safe_entry_path(&raw) else {
            unsafe_name.get_or_insert(raw);
            continue;
        };

        if !is_dir {
            unpacked_bytes = unpacked_bytes.saturating_add(size);
        }
        entries.push(Entry {
            index,
            relative,
            size,
        });
    }

    if let Some(name) = unsafe_name {
        issues.push(
            HealthIssue::broken(
                "UNSAFE_ENTRY",
                format!("压缩包内存在越界路径条目，已拒绝安装：{name}"),
            )
            .with_hint("该包含有指向压缩包之外的路径（zip-slip），可能来自恶意文件"),
        );
    }

    // 条目过多只提示、不拦截：启动器不该成为安装的阻碍（大整合包是常态）
    if entries.len() > MAX_ENTRIES {
        issues.push(
            HealthIssue::warning(
                "TOO_MANY_ENTRIES",
                format!("压缩包条目很多（{} 个），仍会照常安装", entries.len()),
            )
            .with_hint("导入与启用会较慢；若并非有意整包导入，请检查包内是否混入缓存或临时文件"),
        );
    }

    (entries, unpacked_bytes, issues)
}

/// 单张地图最多读多少字节（畸形包防线）。
const MAX_MAP_BYTES: u64 = 64 * 1024 * 1024;

/// 条目路径统一成正斜杠。
fn entry_path(entry: &Entry) -> String {
    entry.relative.to_string_lossy().replace('\\', "/")
}

/// 从地图内部读取依赖声明。
///
/// - **展开形态**（`xxx.SC2Map/DocumentHeader`）：那个小文件就在包里，直接读
/// - **单文件 MPQ**：扫里面的 zlib 流再解压（见 [`identify::inflate_streams`]）
///
/// 只扫前 [`MAX_SCANNED_MAPS`] 张地图 —— 同一个包里的地图几乎不会有不同归属，
/// 扫太多张既慢又没用。
fn collect_map_declarations(
    archive: &contents::Contents,
    entries: &[Entry],
    content_root: &str,
    payloads: &[Payload],
) -> Vec<String> {
    let mut maps = Vec::new();
    for payload in payloads.iter().filter(|p| !p.is_mod).take(MAX_SCANNED_MAPS) {
        let relative = if content_root.is_empty() {
            payload.source.clone()
        } else {
            format!("{content_root}/{}", payload.source)
        };
        let wanted = if payload.expanded {
            format!("{relative}/DocumentHeader")
        } else {
            relative
        };

        let Some(entry) = entries.iter().find(|entry| entry_path(entry) == wanted) else {
            continue;
        };
        if entry.size <= MAX_MAP_BYTES {
            maps.push((entry.index, payload.expanded));
        }
    }

    let scan = |items: &[(usize, bool)]| {
        let mut declarations = Vec::new();
        for &(index, expanded) in items {
            let Some(blob) = archive.read_at(index) else {
                continue;
            };
            if expanded {
                declarations.extend(identify::extract_campaign_declarations(&blob));
            } else {
                for stream in identify::inflate_streams(&blob) {
                    declarations.extend(identify::extract_campaign_declarations(&stream));
                }
            }
        }
        declarations
    };
    if !archive.independent_maps
        || maps.len() < 2
        || std::thread::available_parallelism().map_or(1, usize::from) < 2
    {
        return scan(&maps);
    }

    // 一次至多两张，并按包内原顺序归并，避免同票时改变归属。
    let (first, second) = maps.split_at(maps.len().div_ceil(2));
    std::thread::scope(|scope| {
        let Ok(other) = std::thread::Builder::new().spawn_scoped(scope, || scan(second)) else {
            return scan(&maps);
        };
        let mut result = scan(first);
        result.extend(other.join().unwrap_or_else(|_| scan(second)));
        result
    })
}

/// 阶段 4：载荷（地图与模组，单文件或解开的目录树）。
///
/// 顺带判补丁：**只有模组、一张地图都没有** 且元数据没表态时，按补丁处理。
fn build_payloads(
    entries: &[Entry],
    layout: &Layout,
    kind: &mut PackageKind,
    issues: &mut Vec<HealthIssue>,
) -> Vec<Payload> {
    let payloads = collect_payloads(entries, &layout.content_root, layout.game_root_mirror);

    // 启发式：**只有模组、一张地图都没有** 且元数据没表态 -> 判定为补丁。
    // 现实里的补丁（幼儿园补丁、优化覆盖补丁……）正是这个样子：一堆 .SC2Mod，没有 metadata。
    //
    // **必须排在归属判定之前**：补丁本来就没有"归属"这回事（目标由挂到谁身上决定），
    // 先判补丁就不会去猜它是哪部战役的，也不会刷无意义的 CAMPAIGN_UNKNOWN。
    if *kind == PackageKind::Campaign
        && !payloads.is_empty()
        && payloads.iter().all(|payload| payload.is_mod)
    {
        *kind = PackageKind::Patch;
        issues.push(HealthIssue::warning(
            "PATCH_INFERRED",
            "包内只有模组、没有地图，已按补丁处理",
        ));
    }

    payloads
}

/// 两个载荷算出来会落到同一个位置 —— **后落盘的静默盖掉先落盘的**。
///
/// 这几乎总是包内文件名撞了（两个分类目录里各有一个同名地图，拍平后同一个落点），
/// 或者作者的覆盖规则写重了。落盘不会报错、游戏里只会少东西，所以必须提前说一声。
///
/// Windows 路径不区分大小写，所以比较时按小写。
fn check_duplicate_targets(payloads: &[Payload], issues: &mut Vec<HealthIssue>) {
    let mut seen: std::collections::BTreeMap<String, &str> = std::collections::BTreeMap::new();

    for payload in payloads {
        let key = payload.target_path().to_lowercase();
        match seen.get(&key) {
            Some(first) => issues.push(
                HealthIssue::warning(
                    "DUPLICATE_TARGET",
                    format!(
                        "包内两个载荷会落到同一个位置（{} 与 {}），安装后只会留下一个",
                        first, payload.source
                    ),
                )
                .with_hint("请由包作者确认这两个文件是否重名，或手动删除其中一个后重新导入"),
            ),
            None => {
                seen.insert(key, payload.source.as_str());
            }
        }
    }
}

/// 阶段 5：归属判定。
///
/// 按可靠度从高到低：包内镜像路径 -> 地图内的依赖声明 -> 地图文件名前缀。
/// 元数据已经声明归属、是补丁、或者包是空的时候都不进来。
fn resolve_identification(
    archive: &mut contents::Contents,
    entries: &[Entry],
    content_root: &str,
    payloads: &[Payload],
    kind: PackageKind,
    campaign_type: &mut CampaignType,
    issues: &mut Vec<HealthIssue>,
) -> Option<Identification> {
    // 包是空的就没什么可判的 —— 已经报过 NO_CONTENT，不必再刷一条；
    // 补丁也不参与：它的目标战役由"挂到谁身上"决定，不由包里声明。
    if kind != PackageKind::Campaign || campaign_type.is_actionable() || payloads.is_empty() {
        return None;
    }

    let mirror_paths: Vec<String> = payloads
        .iter()
        .map(|payload| payload.target_path())
        .collect();
    let map_names: Vec<String> = payloads
        .iter()
        .filter(|payload| !payload.is_mod)
        .map(|payload| payload.target_name())
        .collect();
    let identification = identify::from_mirror_paths(&mirror_paths)
        .or_else(|| {
            let declarations = collect_map_declarations(archive, entries, content_root, payloads);
            identify::from_dependencies(&declarations)
        })
        .or_else(|| identify::from_map_names(&map_names));

    match &identification {
        Some(found) => {
            issues.push(HealthIssue::warning(
                "CAMPAIGN_IDENTIFIED",
                format!(
                    "包内没有声明归属，已按{}判定为「{}」（依据：{}）",
                    found.evidence.label(),
                    found.campaign_type.display_name(),
                    found.detail,
                ),
            ));
            *campaign_type = found.campaign_type.clone();
        }
        None => issues.push(
            // 补丁本来就没有"归属"这回事 —— 它的目标由挂到谁身上决定，
            // 所以这里只对战役包报错，免得刷无意义的告警。
            HealthIssue::warning("CAMPAIGN_UNKNOWN", "无法判断这个包属于哪部战役")
                .with_hint("导入时请手动选择目标战役"),
        ),
    }

    identification
}

/// 依赖模组：归一化成键（作者写不写 Mods/ 前缀都认），
/// 再核对包里是不是真有 —— 声明了却没有，几乎总是写错了名字。
fn resolve_declared_mods(
    declared: &[String],
    payloads: &[Payload],
    issues: &mut Vec<HealthIssue>,
) -> Vec<String> {
    let mut keys: Vec<String> = declared
        .iter()
        .map(|raw| crate::library::normalize_mod_key(raw))
        .filter(|key| !key.is_empty())
        .collect();
    keys.dedup();

    for key in &keys {
        if !declared_mod_present(payloads, key) {
            issues.push(
                HealthIssue::warning(
                    "MOD_MISSING",
                    format!("元数据声明依赖模组「{key}」，但包里没有它"),
                )
                .with_hint("请确认模组已包含在包内，或修改元数据中的 mods"),
            );
        }
    }

    keys
}

/// 包里有没有这个模组。
///
/// **两边都要归一化**：声明侧已经过 `normalize_mod_key`（去掉 `.SC2Mod`），
/// 而 `mod_identity` 的 key 是目录里的真名（可能带后缀）。直接 `==` 会误报
/// 「元数据声明依赖模组 X，但包里没有它」—— issue #36。
fn declared_mod_present(payloads: &[Payload], key: &str) -> bool {
    // 传进来的 key 可能已经是归一化的（正常调用路径），也可能是作者手写的原始名字（测试/诊断用）——
    // 两边都过一遍，这个函数才对调用方无害。
    let wanted = crate::library::normalize_mod_key(key);
    payloads.iter().any(|payload| {
        crate::library::mod_identity(payload)
            .is_some_and(|found| crate::library::normalize_mod_key(&found.key) == wanted)
    })
}

/// 来源的名字：文件取文件名（去掉后缀），**目录取目录名**。
///
/// 目录不能走 `file_stem`：`StarCraft v1.2` 那种会被截成 `StarCraft v1`。
pub fn source_stem(path: &Path) -> Option<String> {
    let name = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    };
    name.map(|value| value.to_string_lossy().into_owned())
}

/// 阶段 6：安装目录名。
///
/// 元数据里的名字不可用时（空、纯点、保留名、全是非法字符）退回压缩包文件名，
/// 而不是像参考实现那样硬着头皮拿去拼路径。
fn resolve_dir_name(
    path: &Path,
    name: Option<&str>,
    issues: &mut Vec<HealthIssue>,
) -> Option<String> {
    let zip_stem = source_stem(path).unwrap_or_default();

    if let Some(raw_name) = name
        && sanitize_dir_name(raw_name).is_none()
    {
        issues.push(
            HealthIssue::warning(
                "UNUSABLE_TITLE",
                format!("元数据中的名称无法用作目录名（{raw_name}），已改用压缩包文件名"),
            )
            .with_hint("请确认该包是否损坏或被恶意构造"),
        );
    }

    let suggested_dir_name =
        sanitize_dir_name(name.unwrap_or_default()).or_else(|| sanitize_dir_name(&zip_stem));

    if suggested_dir_name.is_none() {
        issues.push(HealthIssue::broken(
            "UNUSABLE_NAME",
            "从包中无法推导出可用的安装目录名",
        ));
    }

    suggested_dir_name
}
