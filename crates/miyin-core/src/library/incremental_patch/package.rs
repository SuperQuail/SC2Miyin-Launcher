//! Parse, validate, and stage single or aggregate incremental ZIPs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use super::{PatchPackage, invalid, paths};
use crate::archive::{self, TempDir, zip_magic};
use crate::dev::patch_workspace::{
    AGGREGATE_MANIFEST, AggregateManifest, PATCH_MANIFEST, PatchManifest, PatchWrite,
};
use crate::error::Result;
use crate::update::version::{self, Version};

const MAX_MANIFEST_BYTES: u64 = 32 * 1024 * 1024;

pub(super) struct Package {
    pub name: String,
    pub latest: String,
    edges: Vec<Edge>,
    routes: BTreeMap<Version, (&'static str, Vec<usize>)>,
    labels: BTreeMap<Version, String>,
    _temp: TempDir,
    _volumes: Vec<File>,
}

struct Edge {
    manifest: PatchManifest,
    zip: PathBuf,
}

pub(super) struct Change {
    pub path: String,
    // None denotes a deletion.
    pub write: Option<PatchWrite>,
}

impl Package {
    pub(super) fn summary(&self) -> PatchPackage {
        PatchPackage {
            mod_name: self.name.clone(),
            available_from_versions: self.routes.keys().map(|v| self.labels[v].clone()).collect(),
            latest_version: self.latest.clone(),
        }
    }

    pub(super) fn route(&self, baseline: &str) -> Result<&[usize]> {
        let baseline = parse_version(baseline)?;
        self.routes
            .get(&baseline)
            .map(|(_, route)| route.as_slice())
            .ok_or_else(|| invalid("当前版本不在此增量补丁包的适用范围内"))
    }

    pub(super) fn targets(&self, route: &[usize]) -> Vec<String> {
        route
            .iter()
            .map(|&i| self.edges[i].manifest.to_version.clone())
            .collect()
    }

    pub(super) fn changes(&self, route: &[usize]) -> Result<Vec<Change>> {
        let mut changes = BTreeMap::new();
        for &i in route {
            let manifest = &self.edges[i].manifest;
            for path in &manifest.deletes {
                changes.insert(path.clone(), None);
            }
            for write in &manifest.writes {
                changes.insert(write.path.clone(), Some(write.clone()));
            }
        }
        let mut seen = paths::PathSet::default();
        for path in changes.keys() {
            paths::patch_target(path)?;
            seen.add(path, false)?;
        }
        Ok(changes
            .into_iter()
            .map(|(path, write)| Change { path, write })
            .collect())
    }

    /// Verify every selected edge, including intermediate writes superseded by later edges.
    pub(super) fn stage(&self, route: &[usize], destination: &Path) -> Result<()> {
        let total: u64 = route
            .iter()
            .map(|&i| self.edges[i].manifest.writes.len() as u64)
            .sum();
        let mut copied = 0u64;
        for (step, &i) in route.iter().enumerate() {
            let edge = &self.edges[i];
            let staging = self._temp.path().join(format!("step-{step}"));
            archive::extract(&edge.zip, &staging, None)?;
            validate_extracted_tree(&staging)?;
            for path in &edge.manifest.deletes {
                let target = destination.join(path);
                match crate::platform::remove_file_retry(&target) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.into()),
                }
            }
            for write in &edge.manifest.writes {
                let relative = format!("payload/{}", write.path);
                let path = staging.join(&relative);
                if paths::lookup(&staging, &relative, false)?.is_none_or(|m| m.len() != write.size)
                    || hash(&path)? != write.sha256
                {
                    return Err(invalid(format!(
                        "补丁文件的大小或 SHA-256 校验失败：{}",
                        write.path
                    )));
                }
                paths::create_parents(destination, &write.path, &mut Vec::new())?;
                crate::platform::copy_file_retry(&path, &destination.join(&write.path))?;
                copied += 1;
                crate::progress::report(crate::progress::Snapshot {
                    percent: None,
                    files: copied,
                    total_files: total,
                    bytes: 0,
                    stage: crate::progress::Stage::Install,
                });
            }
        }
        Ok(())
    }
}

pub(super) fn open(source: &Path) -> Result<Option<Package>> {
    if !zip_listing(source)?.is_some_and(|entries| has_marker(&entries)) {
        return Ok(None);
    }
    // Single ZIPs use a private snapshot. Keep split originals read-locked across passes.
    let temp = TempDir::new("incremental-patch")?;
    let volumes = archive::volumes::lock(source)?;
    let zip = if volumes.is_empty() {
        let zip = temp.path().join("source.zip");
        crate::platform::copy_file_retry(source, &zip)?;
        zip
    } else {
        source.to_owned()
    };
    let mut files = listing(&zip)?;
    let single = files.contains_key(PATCH_MANIFEST);
    let aggregate = files.contains_key(AGGREGATE_MANIFEST);
    match (single, aggregate) {
        (true, false) => {
            let manifest = single_manifest(&zip, &mut files)?;
            let from = parse_version(&manifest.from_version)?;
            Ok(Some(Package {
                name: manifest.mod_name.clone(),
                latest: manifest.to_version.clone(),
                labels: BTreeMap::from([(from.clone(), manifest.from_version.clone())]),
                routes: BTreeMap::from([(from, ("", vec![0]))]),
                edges: vec![Edge { manifest, zip }],
                _temp: temp,
                _volumes: volumes,
            }))
        }
        (false, true) => Ok(Some(aggregate_package(temp, &zip, &mut files)?)),
        _ => Err(invalid("增量补丁必须具有唯一的根清单")),
    }
}

pub(super) fn zip_listing(source: &Path) -> Result<Option<Vec<archive::RawEntry>>> {
    if !source.is_file() || !zip_magic(source)? && !archive::volumes::split_zip(source) {
        return Ok(None);
    }
    // 读不到文件名时交回普通预检，保留损坏包和密码错误的提示。
    Ok(archive::list_unverified(source, None).ok())
}

pub(super) fn has_marker(entries: &[archive::RawEntry]) -> bool {
    entries.iter().any(|entry| is_marker(&entry.name))
}

fn is_marker(name: &str) -> bool {
    name.eq_ignore_ascii_case(PATCH_MANIFEST) || name.eq_ignore_ascii_case(AGGREGATE_MANIFEST)
}

type Files = BTreeMap<String, u64>;

fn listing(zip: &Path) -> Result<Files> {
    if !zip_magic(zip)? && !archive::volumes::split_zip(zip) {
        return Err(invalid("增量补丁必须使用 ZIP 格式"));
    }
    let entries = archive::list(zip, None)?;
    let mut seen = paths::PathSet::default();
    let mut files = BTreeMap::new();
    for entry in &entries {
        seen.add(&entry.name, entry.is_dir)?;
        if entry.special {
            return Err(invalid(format!("补丁包包含链接或特殊文件：{}", entry.name)));
        }
        if !entry.is_dir {
            files.insert(entry.name.clone(), entry.size);
        }
    }
    for entry in &entries {
        if entry.is_dir
            && !files
                .range(format!("{}/", entry.name)..)
                .next()
                .is_some_and(|(name, _)| name.starts_with(&format!("{}/", entry.name)))
        {
            return Err(invalid(format!("补丁包包含多余目录：{}", entry.name)));
        }
    }
    Ok(files)
}

fn read_manifest<T: DeserializeOwned>(zip: &Path, files: &mut Files, name: &str) -> Result<T> {
    if files
        .remove(name)
        .is_none_or(|size| size > MAX_MANIFEST_BYTES)
    {
        return Err(invalid("增量补丁清单缺失或超出大小限制"));
    }
    Ok(serde_json::from_slice(&archive::read_entry(
        zip, name, None,
    )?)?)
}

fn single_manifest(zip: &Path, files: &mut Files) -> Result<PatchManifest> {
    let manifest: PatchManifest = read_manifest(zip, files, PATCH_MANIFEST)?;
    validate_header(manifest.format, &manifest.mod_name)?;
    if parse_version(&manifest.from_version)? >= parse_version(&manifest.to_version)? {
        return Err(invalid("补丁目标版本必须高于起始版本"));
    }
    let mut seen = paths::PathSet::default();
    for path in &manifest.deletes {
        seen.add(path, false)?;
    }
    for write in &manifest.writes {
        seen.add(&write.path, false)?;
        if write.sha256.len() != 64
            || !write
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            || files.remove(&format!("payload/{}", write.path)) != Some(write.size)
        {
            return Err(invalid(format!("补丁载荷缺失或清单无效：{}", write.path)));
        }
    }
    if !files.is_empty() {
        return Err(invalid("补丁包包含清单之外的文件"));
    }
    Ok(manifest)
}

fn aggregate_package(temp: TempDir, zip: &Path, files: &mut Files) -> Result<Package> {
    let manifest: AggregateManifest = read_manifest(zip, files, AGGREGATE_MANIFEST)?;
    validate_header(manifest.format, &manifest.mod_name)?;
    let latest = parse_version(&manifest.to_version)?;
    if manifest.patches.is_empty() || manifest.plans.is_empty() {
        return Err(invalid("聚合补丁缺少子补丁或版本路线"));
    }
    let mut indices = BTreeMap::new();
    let mut transitions = BTreeSet::new();
    for (i, edge) in manifest.patches.iter().enumerate() {
        if files.remove(&edge.path).is_none() || indices.insert(edge.path.as_str(), i).is_some() {
            return Err(invalid(format!("聚合补丁的子包缺失或重复：{}", edge.path)));
        }
        let from = parse_version(&edge.from_version)?;
        let to = parse_version(&edge.to_version)?;
        if from >= to || to > latest || !transitions.insert((from, to)) {
            return Err(invalid("聚合补丁存在无效或重复的版本转换"));
        }
    }
    if !files.is_empty() {
        return Err(invalid("聚合补丁包含清单之外的文件"));
    }

    let mut routes = BTreeMap::new();
    let mut labels = BTreeMap::new();
    let mut used = BTreeSet::new();
    for plan in &manifest.plans {
        let baseline = parse_version(&plan.from_version)?;
        let mut current = plan.from_version.as_str();
        let mut route = Vec::new();
        for path in &plan.patches {
            let &index = indices
                .get(path.as_str())
                .ok_or_else(|| invalid("聚合路线引用了未知子补丁"))?;
            let edge = &manifest.patches[index];
            if edge.from_version != current {
                return Err(invalid(format!(
                    "聚合补丁版本断链：{current} → {}",
                    edge.from_version
                )));
            }
            current = &edge.to_version;
            route.push(index);
            used.insert(index);
        }
        if route.is_empty()
            || current != manifest.to_version
            || routes.insert(baseline.clone(), ("", route)).is_some()
        {
            return Err(invalid("聚合补丁的路线重复、为空或未到达声明的目标版本"));
        }
        labels.insert(baseline, plan.from_version.clone());
    }
    if used.len() != manifest.patches.len() {
        return Err(invalid("聚合补丁包含路线之外的子补丁"));
    }

    let nested = temp.path().join("nested");
    archive::extract(zip, &nested, None)?;
    validate_extracted_tree(&nested)?;
    let mut edges = Vec::new();
    for edge in &manifest.patches {
        let nested_zip = nested.join(&edge.path);
        if paths::lookup(&nested, &edge.path, false)?.is_none() {
            return Err(invalid(format!("无法读取聚合补丁中的子包：{}", edge.path)));
        }
        let patch = single_manifest(&nested_zip, &mut listing(&nested_zip)?)?;
        if patch.mod_name != manifest.mod_name
            || patch.from_version != edge.from_version
            || patch.to_version != edge.to_version
        {
            return Err(invalid(format!("子补丁与聚合清单不匹配：{}", edge.path)));
        }
        edges.push(Edge {
            manifest: patch,
            zip: nested_zip,
        });
    }
    Ok(Package {
        name: manifest.mod_name,
        latest: manifest.to_version,
        edges,
        routes,
        labels,
        _temp: temp,
        _volumes: vec![],
    })
}

fn validate_extracted_tree(root: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.map_err(io::Error::other)?;
        paths::metadata(entry.path())?;
    }
    Ok(())
}

fn hash(path: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    io::copy(&mut File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

fn validate_header(format: u32, name: &str) -> Result<()> {
    if format != 1 || name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
        return Err(invalid("增量补丁格式或模组名称无效"));
    }
    Ok(())
}

pub(super) fn parse_version(raw: &str) -> Result<Version> {
    let error = || invalid(format!("补丁版本号无效：{raw}"));
    let text = raw.strip_prefix(['v', 'V']).unwrap_or(raw);
    let (text, build) = text.split_once('+').unwrap_or((text, ""));
    let (core, pre) = text.split_once('-').unwrap_or((text, ""));
    let identifiers = |value: &str| {
        value
            .split('.')
            .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    };
    if (raw.contains('+') && !identifiers(build)) || (text.contains('-') && !identifiers(pre)) {
        return Err(error());
    }
    let parts: Vec<_> = core.split('.').collect();
    if parts.len() > 3 {
        return Err(error());
    }
    for (i, part) in parts.iter().enumerate() {
        let end = part.bytes().take_while(u8::is_ascii_digit).count();
        let (number, suffix) = part.split_at(end);
        if number.parse::<u64>().is_err() || (number.len() > 1 && number.starts_with('0')) {
            return Err(error());
        }
        if !suffix.is_empty()
            && (i != 2
                || !pre.is_empty()
                || !["rc", "a", "b"].iter().any(|prefix| {
                    suffix.strip_prefix(prefix).is_some_and(|n| {
                        !n.is_empty()
                            && n.bytes().all(|b| b.is_ascii_digit())
                            && n.parse::<u64>().is_ok()
                    })
                }))
        {
            return Err(error());
        }
    }
    if pre.split('.').any(|id| {
        !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
            && (id.parse::<u64>().is_err() || (id.len() > 1 && id.starts_with('0')))
    }) {
        return Err(error());
    }
    version::parse(raw).ok_or_else(error)
}
