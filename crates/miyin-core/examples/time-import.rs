//! 在独立的临时游戏目录中计时。只准备文件，不启动战网或游戏。
//!
//! 在项目根目录运行
//!
//! ```powershell
//! $env:MIYIN_7Z = (Resolve-Path src-tauri/assets/7zip/7z.exe).Path
//! cargo run --release -p miyin-core --example time-import -- "D:\测试\战役包.zip"
//! ```

use std::path::PathBuf;
use std::time::Instant;

use miyin_core::campaign::package;
use miyin_core::library;
use miyin_core::sc2::{DiscoverySource, Installation};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let package = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("用法为 time-import <包路径>")?,
    );
    let scratch = tempfile::Builder::new()
        .prefix("miyin-time-import-")
        .tempdir()?;
    let work = scratch.path();
    let game = work.join("game");
    std::fs::create_dir_all(&game)?;
    std::fs::write(game.join("StarCraft II.exe"), b"stub")?;
    std::fs::write(
        game.join(".build.info"),
        "Branch!STRING:0|Active!DEC:1|Version!STRING:0\ncn|1|5.0.16.97579\n",
    )?;
    let mut installation = Installation::from_root(&game, DiscoverySource::Manual)?;
    let docs = work.join("documents");
    installation.user_maps_root = Some(docs.join("Maps"));
    installation.banks_root = Some(docs.join("Banks"));
    installation.arcade_banks_root = Some(docs.join("ArcadeBanks"));
    installation.documents_root = Some(docs);

    let library = library::Library::new(work.join("data"));
    let source = std::fs::metadata(&package)?;
    println!("样本 {}", package.display());
    if source.is_file() {
        println!("压缩包大小 {:.1} MiB", source.len() as f64 / 1048576.);
    }
    println!();

    // 1) 预检 —— 界面点「导入」之前就要跑一次
    let start = Instant::now();
    let inspection = package::inspect(&package)?;
    let inspect_ms = start.elapsed().as_millis();
    println!(
        "1) 预检 inspect          {:>7} ms   （{} 条记录 / {} 张地图 / {} 个模组）",
        inspect_ms, inspection.entry_count, inspection.map_count, inspection.mod_count
    );

    // 识别结果 —— 界面就是拿这个决定往哪个战役导的
    println!("   识别: campaign_type={:?}", inspection.campaign_type);
    println!(
        "         evidence={}",
        inspection
            .identification
            .as_ref()
            .map(|found| format!("{:?}", found.evidence))
            .unwrap_or_else(|| "无（包里没有线索）".to_string())
    );
    println!("         suggested_slot={:?}", inspection.suggested_slot);
    println!(
        "   载荷: {} 个（地图 {} / 模组 {}）",
        inspection.payloads.len(),
        inspection
            .payloads
            .iter()
            .filter(|item| !item.is_mod)
            .count(),
        inspection
            .payloads
            .iter()
            .filter(|item| item.is_mod)
            .count()
    );
    println!("   主地图 main_map = {:?}", inspection.main_map);
    println!("   声明依赖 declared_mods = {:?}", inspection.declared_mods);
    println!("   地图名样本（前 6）：");
    for payload in inspection
        .payloads
        .iter()
        .filter(|item| !item.is_mod)
        .take(6)
    {
        println!("      {}", payload.source);
    }
    println!();

    let slot = inspection
        .suggested_slot
        .clone()
        .unwrap_or_else(|| "wol".to_string());

    // 2) 导入 —— 解包进库
    let start = Instant::now();
    let variant = library::import(&library, &package, &slot, Default::default())?;
    println!(
        "2) 导入 import           {:>7} ms",
        start.elapsed().as_millis()
    );

    // 主地图认得对不对 —— 知名复刻走打表，其余走启发式
    let maps = library.variant_maps(&slot, &variant.id);
    let choice = miyin_core::library::resolve_main_map(&maps, variant.main_map.as_deref());
    println!();
    println!(
        "   主地图: {:?}  automatic={}  warning={:?}",
        choice.path, choice.automatic, choice.warning
    );
    println!("   地图总数: {}", maps.len());
    println!();

    let start = Instant::now();
    let plan = library::preview(&library, &installation, &slot, &variant.id)?;
    println!(
        "3) 安装预演 {:>7} ms，{} 项，共 {} 字节",
        start.elapsed().as_millis(),
        plan.touched(),
        plan.bytes
    );
    let start = Instant::now();
    let warnings = library::activate(&library, &installation, &slot, Some(&variant.id))?;
    println!(
        "4) 启用 activate         {:>7} ms",
        start.elapsed().as_millis()
    );
    if !warnings.is_empty() {
        return Err(warnings.join("\n").into());
    }

    // 启动战网前的共同步骤。只计时同步与完整性检查，清单核对放在计时之外。
    let manifest = library::Manifest::path(library.root());
    let before = std::fs::read(&manifest)?;
    let mut samples = Vec::new();
    for _ in 0..11 {
        let start = Instant::now();
        let mut errors = library::activation::sync_mods(&library, &installation)?;
        errors.extend(library::mods::sync(library.root(), &installation)?.warnings);
        errors.extend(library::activation::incomplete_installation(
            &library,
            &installation,
        ));
        let elapsed = start.elapsed().as_secs_f64() * 1000.;
        if !errors.is_empty() {
            return Err(errors.join("\n").into());
        }
        samples.push(elapsed);
    }
    if std::fs::read(manifest)? != before {
        return Err("重复检查改变了安装清单，请核对模组挂载状态".into());
    }
    let first = samples[0];
    samples[1..].sort_unstable_by(f64::total_cmp);
    println!(
        "5) 启动前检查首次 {first:.3} ms，后 10 次中位数 {:.3} ms",
        (samples[5] + samples[6]) / 2.
    );
    Ok(())
}
