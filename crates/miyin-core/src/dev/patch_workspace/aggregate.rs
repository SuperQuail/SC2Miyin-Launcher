//! Plan forward-only version chains and bundle their original patch ZIPs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    FORMAT, PATCH_MANIFEST, PatchManifest, PendingFile, changed, invalid, parse_version, paths,
    resolve_output_directory, validate_manifest,
};
use crate::archive::{self, Staging};
use crate::error::Result;
use crate::update::version::Version;

pub const AGGREGATE_MANIFEST: &str = "miyin-patch-aggregate.json";
const MAX_MANIFEST_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AggregateManifest {
    pub format: u32,
    pub mod_name: String,
    pub to_version: String,
    pub patches: Vec<AggregatePatch>,
    pub plans: Vec<AggregatePlan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AggregatePatch {
    /// Path of the original patch ZIP inside the aggregate.
    pub path: String,
    pub from_version: String,
    pub to_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AggregatePlan {
    pub from_version: String,
    /// Nested ZIP paths, in application order.
    pub patches: Vec<String>,
}

/// Metadata for a single incremental ZIP available for aggregation.
#[derive(Debug, Serialize)]
pub struct PatchAsset {
    pub path: PathBuf,
    pub mod_name: String,
    pub from_version: String,
    pub to_version: String,
}

/// Find valid single incremental ZIPs among the chosen directory's immediate files.
/// Only the archive listing and incremental manifest are read.
pub fn scan_output_directory(directory: &Path) -> Result<Vec<PatchAsset>> {
    let directory = resolve_output_directory(directory)?;
    let mut assets = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let Ok(manifest) = paths::output_path(&path).and_then(|path| read_patch(&path)) else {
            continue;
        };
        assets.push(PatchAsset {
            path,
            mod_name: manifest.mod_name,
            from_version: manifest.from_version,
            to_version: manifest.to_version,
        });
    }
    assets.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    Ok(assets)
}

/// Find routes to the highest target across the inputs. An empty start list infers every
/// reachable baseline. Explicit starts must each reach the target by exactly one chain.
pub fn plan_aggregate(inputs: &[PathBuf], starts: &[String]) -> Result<AggregateManifest> {
    let manifests = inputs
        .iter()
        .map(|path| read_patch(&paths::output_path(path)?))
        .collect::<Result<Vec<_>>>()?;
    Ok(plan(&manifests, starts)?.0)
}

/// Bundle the original ZIP bytes for all and only the patches referenced by the plans.
pub fn export_aggregate(
    inputs: &[PathBuf],
    starts: &[String],
    dest: &Path,
) -> Result<AggregateManifest> {
    let dest = paths::output_path(dest)?;
    let staging = Staging::new()?;
    let mut manifests = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        let input = paths::output_path(input)?;
        if paths::same_location(&input, &dest) {
            return Err(invalid("聚合包不能覆盖输入补丁"));
        }
        let nested = patch_path(i);
        staging.add_path(&input, &nested)?;
        // Plan using the staged bytes so we publish exactly the files we inspected.
        manifests.push(read_patch(&staging.path().join(nested))?);
    }
    let (manifest, used) = plan(&manifests, starts)?;
    for i in 0..inputs.len() {
        if !used.contains(&i) {
            std::fs::remove_file(staging.path().join(patch_path(i)))?;
        }
    }
    staging.write_text(
        AGGREGATE_MANIFEST,
        &serde_json::to_string_pretty(&manifest)?,
    )?;
    PendingFile::pack(staging, &dest)?.publish(&dest)?;
    Ok(manifest)
}

fn patch_path(i: usize) -> String {
    format!("patches/{:04}.zip", i + 1)
}

fn read_patch(path: &Path) -> Result<PatchManifest> {
    let mut file = File::open(path)?;
    let before = file.metadata()?;
    if !before.is_file() {
        return Err(invalid(format!("不是普通补丁文件：{}", path.display())));
    }
    let mut magic = [0; 4];
    file.read_exact(&mut magic)?;
    if magic != *b"PK\x03\x04" {
        return Err(invalid(format!("补丁不是 ZIP：{}", path.display())));
    }
    let listing = archive::list(path, None)?;
    let mut files = BTreeMap::new();
    let mut directories = BTreeSet::new();
    for entry in &listing {
        paths::validate_relative(&entry.name, false)?;
        if entry.special {
            return Err(invalid(format!("补丁包包含链接或特殊条目：{}", entry.name)));
        }
        let inserted = if entry.is_dir {
            directories.insert(entry.name.as_str())
        } else {
            files.insert(entry.name.as_str(), entry.size).is_none()
        };
        if !inserted {
            return Err(invalid(format!("补丁包包含重复条目：{}", entry.name)));
        }
    }
    paths::validate_file_paths(files.keys().copied())?;
    if files
        .get(PATCH_MANIFEST)
        .is_none_or(|size| *size > MAX_MANIFEST_BYTES)
    {
        return Err(invalid("补丁包缺少根目录清单或清单过大"));
    }
    let bytes = archive::read_entry(path, PATCH_MANIFEST, None)?;
    let manifest: PatchManifest = serde_json::from_slice(&bytes)?;
    validate_manifest(&manifest)?;
    files.remove(PATCH_MANIFEST);
    for write in &manifest.writes {
        if files.remove(format!("payload/{}", write.path).as_str()) != Some(write.size) {
            return Err(invalid(format!("补丁载荷缺失或大小不符：{}", write.path)));
        }
    }
    let mut payload_directories = BTreeSet::new();
    if !manifest.writes.is_empty() {
        payload_directories.insert("payload".to_owned());
    }
    for write in &manifest.writes {
        for (separator, _) in write.path.match_indices('/') {
            payload_directories.insert(format!("payload/{}", &write.path[..separator]));
        }
    }
    if !files.is_empty()
        || directories
            .iter()
            .any(|name| !payload_directories.contains(*name))
    {
        return Err(invalid("补丁包包含清单之外的条目"));
    }
    let after = std::fs::metadata(path)?;
    if after.len() != before.len() || after.modified().ok() != before.modified().ok() {
        return Err(changed(path));
    }
    Ok(manifest)
}

fn plan(
    manifests: &[PatchManifest],
    starts: &[String],
) -> Result<(AggregateManifest, BTreeSet<usize>)> {
    let Some(first) = manifests.first() else {
        return Err(invalid("聚合至少需要一个补丁"));
    };
    let mut labels = BTreeMap::new();
    let mut edges = BTreeMap::<Version, Vec<(Version, usize)>>::new();
    for (i, patch) in manifests.iter().enumerate() {
        if patch.mod_name != first.mod_name {
            return Err(invalid("不能聚合不同模组的补丁"));
        }
        let from = register_version(&mut labels, &patch.from_version)?;
        let to = register_version(&mut labels, &patch.to_version)?;
        let outgoing = edges.entry(from).or_default();
        if outgoing.iter().any(|(existing, _)| *existing == to) {
            return Err(invalid(format!(
                "重复补丁版本路径：{} → {}",
                patch.from_version, patch.to_version
            )));
        }
        outgoing.push((to, i));
    }
    let mut requested = BTreeSet::new();
    for start in starts {
        let version = register_version(&mut labels, start)?;
        if !requested.insert(version) {
            return Err(invalid(format!("重复的起始版本：{start}")));
        }
    }

    let endpoint = edges
        .values()
        .flatten()
        .map(|(to, _)| to)
        .max()
        .ok_or_else(|| invalid("找不到可达的补丁目标版本"))?
        .clone();

    // Count paths to the chosen endpoint, saturating at two. Save the unique first edge
    // so reconstructing plans does not enumerate every possible chain.
    let mut steps = BTreeMap::new();
    let mut counts = BTreeMap::from([(endpoint.clone(), 1u8)]);
    for (version, outgoing) in edges.range(..&endpoint).rev() {
        let mut count = 0u8;
        for (to, i) in outgoing {
            if let Some(&paths) = counts.get(to).filter(|&&paths| paths > 0) {
                count = (count + paths).min(2);
                steps.insert(version, (to, *i));
            }
        }
        counts.insert(version.clone(), count);
    }
    if starts.is_empty() {
        requested.extend(counts.iter().filter_map(|(version, count)| {
            (*count > 0 && version != &endpoint).then_some(version.clone())
        }));
    }
    let mut used = BTreeSet::new();
    let mut plans = Vec::new();
    for start in &requested {
        let from_version = labels[start];
        let to_version = labels[&endpoint];
        match counts.get(start) {
            Some(1) => {}
            Some(2) => {
                return Err(invalid(format!(
                    "补丁路径不唯一：{from_version} → {to_version}"
                )));
            }
            _ => {
                return Err(invalid(format!(
                    "补丁版本断链：{from_version} → {to_version}"
                )));
            }
        }
        let mut version = start;
        let mut patches = Vec::new();
        while version != &endpoint {
            let (to, i) = steps[version];
            used.insert(i);
            patches.push(patch_path(i));
            version = to;
        }
        plans.push(AggregatePlan {
            from_version: from_version.to_owned(),
            patches,
        });
    }
    let patches = used
        .iter()
        .map(|&i| AggregatePatch {
            path: patch_path(i),
            from_version: manifests[i].from_version.clone(),
            to_version: manifests[i].to_version.clone(),
        })
        .collect();
    Ok((
        AggregateManifest {
            format: FORMAT,
            mod_name: first.mod_name.clone(),
            to_version: labels[&endpoint].to_owned(),
            patches,
            plans,
        },
        used,
    ))
}

fn register_version<'a>(
    labels: &mut BTreeMap<Version, &'a str>,
    label: &'a str,
) -> Result<Version> {
    let version = parse_version(label)?;
    if labels
        .insert(version.clone(), label)
        .is_some_and(|old| old != label)
    {
        return Err(invalid(format!("补丁版本号存在不同写法：{label}")));
    }
    Ok(version)
}
