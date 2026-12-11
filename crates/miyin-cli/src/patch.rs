//! Command-line entrypoints for the shared incremental patch workspace.

use std::path::Path;

use miyin_core::dev::patch_workspace::{
    HashMode, PrefixRemap, TrackedPath, WorkspaceSpec, export_patch_to_directory, initialize,
    preview,
};
use serde::Serialize;

use super::{CliError, CliResult, EXIT_OK, emit};

pub(super) const USAGE: &str = "\
增量补丁制作

用法：
  miyin-cli patch init --source <源目录> --index <索引文件> --mod-name <名称> --version <基线版本>
                       [--file <源相对路径>]... [--dir <源相对路径>]...
                       [--remap <源前缀=目标前缀>]...
  miyin-cli patch preview --index <索引文件> --to <目标版本> [--fast]
  miyin-cli patch export --index <索引文件> --to <目标版本> --output-dir <已有目录> [--fast]

不指定 --file 或 --dir 时跟踪整个源目录。清单路径使用 /，映射两侧均可为空。
默认按 SHA-256 严格扫描；--fast 对大小、修改时间一致的文件复用原哈希。
preview 不写盘；export 写出 ZIP 并推进索引。--pretty 缩进输出 JSON。
";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Init,
    Preview,
    Export,
}

#[derive(Default)]
struct Options<'a> {
    index: Option<&'a str>,
    source: Option<&'a str>,
    mod_name: Option<&'a str>,
    version: Option<&'a str>,
    to: Option<&'a str>,
    output_dir: Option<&'a str>,
    selections: Vec<TrackedPath>,
    remaps: Vec<PrefixRemap>,
    fast: bool,
    pretty: bool,
}

pub(super) fn run(args: &[String], pretty: bool) -> CliResult<u8> {
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        print!("{USAGE}");
        return Ok(EXIT_OK);
    }
    let action = match args.first().map(String::as_str) {
        Some("init") => Action::Init,
        Some("preview") => Action::Preview,
        Some("export") => Action::Export,
        Some(other) => return Err(CliError(format!("未知补丁命令：{other}"))),
        None => {
            return Err(CliError(
                "patch 需要子命令（init / preview / export）".into(),
            ));
        }
    };
    let options = parse_options(action, &args[1..], pretty)?;
    let index = Path::new(required(options.index, "--index")?);
    let mode = if options.fast {
        HashMode::Fast
    } else {
        HashMode::Strict
    };
    match action {
        Action::Init => {
            let spec = WorkspaceSpec {
                source_root: required(options.source, "--source")?.into(),
                mod_name: required(options.mod_name, "--mod-name")?.into(),
                selections: if options.selections.is_empty() {
                    vec![TrackedPath {
                        path: String::new(),
                        is_dir: true,
                    }]
                } else {
                    options.selections
                },
                remaps: options.remaps,
            };
            let version = required(options.version, "--version")?;
            let baseline = initialize(index, &spec, version).map_err(|error| {
                CliError(format!("创建基线索引失败（{}）：{error}", index.display()))
            })?;
            #[derive(Serialize)]
            struct Report<'a> {
                index: &'a Path,
                version: &'a str,
                files: usize,
            }
            emit(
                &Report {
                    index,
                    version: &baseline.version,
                    files: baseline.files.len(),
                },
                options.pretty,
            )?;
        }
        Action::Preview => {
            let to = required(options.to, "--to")?;
            let manifest = preview(index, to, mode).map_err(|error| {
                CliError(format!("预览补丁失败（{}）：{error}", index.display()))
            })?;
            emit(&manifest, options.pretty)?;
        }
        Action::Export => {
            let to = required(options.to, "--to")?;
            let directory = std::path::absolute(required(options.output_dir, "--output-dir")?)
                .map_err(|error| CliError(format!("解析补丁输出目录失败：{error}")))?;
            let (manifest, path) = export_patch_to_directory(index, to, mode, &directory, None)
                .map_err(|error| {
                    CliError(format!("导出补丁失败（{}）：{error}", directory.display()))
                })?;
            #[derive(Serialize)]
            struct Report {
                path: std::path::PathBuf,
                manifest: miyin_core::dev::patch_workspace::PatchManifest,
            }
            emit(&Report { path, manifest }, options.pretty)?;
        }
    }
    Ok(EXIT_OK)
}

fn parse_options(action: Action, args: &[String], pretty: bool) -> CliResult<Options<'_>> {
    let mut options = Options {
        pretty,
        ..Options::default()
    };
    let mut args = args.iter().map(String::as_str);
    while let Some(flag) = args.next() {
        match flag {
            "--pretty" => options.pretty = true,
            "--fast" if action != Action::Init => options.fast = true,
            "--index" => set(&mut options.index, flag, args.next())?,
            "--source" if action == Action::Init => set(&mut options.source, flag, args.next())?,
            "--mod-name" if action == Action::Init => {
                set(&mut options.mod_name, flag, args.next())?
            }
            "--version" if action == Action::Init => set(&mut options.version, flag, args.next())?,
            "--to" if action != Action::Init => set(&mut options.to, flag, args.next())?,
            "--output-dir" if action == Action::Export => {
                set(&mut options.output_dir, flag, args.next())?
            }
            "--file" | "--dir" if action == Action::Init => options.selections.push(TrackedPath {
                path: flag_value(flag, args.next())?.into(),
                is_dir: flag == "--dir",
            }),
            "--remap" if action == Action::Init => {
                let value = flag_value(flag, args.next())?;
                let (from, to) = value
                    .split_once('=')
                    .ok_or_else(|| CliError("--remap 的值必须为 源前缀=目标前缀".into()))?;
                options.remaps.push(PrefixRemap {
                    from: from.into(),
                    to: to.into(),
                });
            }
            _ => return Err(CliError(format!("此补丁子命令不接受：{flag}"))),
        }
    }
    Ok(options)
}

fn required<'a>(value: Option<&'a str>, flag: &str) -> CliResult<&'a str> {
    value.ok_or_else(|| CliError(format!("缺少必需选项：{flag}")))
}

fn flag_value<'a>(flag: &str, value: Option<&'a str>) -> CliResult<&'a str> {
    value
        .filter(|value| !value.is_empty() && !value.starts_with('-'))
        .ok_or_else(|| CliError(format!("{flag} 需要一个值")))
}

fn set<'a>(slot: &mut Option<&'a str>, flag: &str, value: Option<&'a str>) -> CliResult<()> {
    if slot.is_some() {
        return Err(CliError(format!("选项不能重复：{flag}")));
    }
    *slot = Some(flag_value(flag, value)?);
    Ok(())
}
