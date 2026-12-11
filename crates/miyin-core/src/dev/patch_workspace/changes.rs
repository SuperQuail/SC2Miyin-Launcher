//! Plan a publication from the source scan and the paths the author selected and edited.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    FORMAT, HashMode, PatchIndex, PatchManifest, PatchWrite, PathEdit, invalid, paths, scan,
    validate_manifest, validate_versions,
};
use crate::error::Result;
use crate::library::incremental_patch::validate_patch_target;

pub(super) fn plan(
    baseline: &PatchIndex,
    to_version: &str,
    mode: HashMode,
    selected_paths: Option<&[String]>,
    path_edits: &[PathEdit],
    require_known_selection: bool,
) -> Result<(PatchManifest, PatchIndex)> {
    validate_versions(&baseline.version, to_version)?;
    let current = scan(baseline, true, mode)?;
    let mut writes = current
        .iter()
        .filter(|(path, file)| {
            baseline.files.get(*path).is_none_or(|old| {
                old.size != file.size
                    || old.sha256 != file.sha256
                    || old.source_path != file.source_path
            })
        })
        .collect::<BTreeMap<_, _>>();
    let mut deletes = baseline
        .files
        .keys()
        .filter(|path| !current.contains_key(*path))
        .collect::<BTreeSet<_>>();

    let selected = selected_paths.map(|paths| paths.iter().collect::<BTreeSet<_>>());
    if require_known_selection
        && let Some(unknown) = selected
            .iter()
            .flatten()
            .find(|path| !writes.contains_key(**path) && !deletes.contains(**path))
    {
        return Err(invalid(format!(
            "当前补丁中没有此变更，请重新预览：{unknown}"
        )));
    }
    let is_selected = |path: &String| selected.as_ref().is_none_or(|set| set.contains(path));
    // Validate edit keys against the original diff, even when a write was unchecked.
    // Valid edits on unchecked writes are ignored and never reach the baseline.
    let mut edits = BTreeMap::new();
    for edit in path_edits {
        if deletes.contains(&edit.from) {
            return Err(invalid(format!(
                "不能更改待删除文件的补丁路径：{}",
                edit.from
            )));
        }
        if !writes.contains_key(&edit.from) {
            return Err(invalid(format!(
                "当前补丁中没有此写入，请重新预览：{}",
                edit.from
            )));
        }
        if edits.insert(&edit.from, &edit.to).is_some() {
            return Err(invalid(format!("重复的补丁路径编辑：{}", edit.from)));
        }
    }
    writes.retain(|path, _| is_selected(path));
    deletes.retain(|path| is_selected(path));

    let mut next = baseline.clone();
    next.version = to_version.to_owned();
    // Vacate original destinations together so simultaneous moves can exchange paths.
    deletes.extend(
        writes
            .keys()
            .copied()
            .filter(|path| baseline.files.contains_key(*path)),
    );
    for path in &deletes {
        next.files.remove(*path);
    }
    let mut final_writes = Vec::with_capacity(writes.len());
    let mut moved = BTreeMap::new();
    let mut destinations = BTreeMap::new();
    for (from, file) in &writes {
        let target = edits.get(from).copied().unwrap_or(from);
        if target != *from {
            validate_patch_target(target)?;
            if *target == paths::remap(&baseline.workspace, &file.source_path) {
                next.path_overrides.remove(&file.source_path);
            } else {
                next.path_overrides
                    .insert(file.source_path.clone(), target.clone());
            }
            moved.insert(*from, target);
        }
        destinations.insert(*from, target);
        // Reusing a vacated path is represented by a write alone.
        deletes.remove(target);
        final_writes.push(PatchWrite {
            path: target.clone(),
            size: file.size,
            sha256: file.sha256.clone(),
        });
    }
    paths::validate_file_paths(destinations.values().map(|path| path.as_str()))?;
    if let Some(target) = destinations
        .values()
        .find(|target| next.files.contains_key(**target))
    {
        return Err(invalid(format!("补丁路径冲突：{target}")));
    }
    for (from, file) in writes {
        let target = destinations[from];
        next.files.insert(target.clone(), file.clone());
    }
    paths::validate_file_paths(next.files.keys().map(String::as_str))?;
    if !moved.is_empty() {
        // A skipped new write is absent from the published tree but still needs its path
        // on the next scan. Detect that conflict before persisting the move.
        paths::validate_file_paths(
            current
                .keys()
                .map(|path| moved.get(path).copied().unwrap_or(path).as_str()),
        )?;
    }
    final_writes.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    let manifest = PatchManifest {
        format: FORMAT,
        mod_name: baseline.workspace.mod_name.clone(),
        from_version: baseline.version.clone(),
        to_version: to_version.to_owned(),
        writes: final_writes,
        deletes: deletes.into_iter().cloned().collect(),
    };
    validate_manifest(&manifest)?;
    Ok((manifest, next))
}
