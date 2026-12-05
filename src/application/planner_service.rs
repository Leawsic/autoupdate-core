use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

use crate::{
    application::scanner_service::ScanResult,
    domain::{
        diff::{ChangeKind, ManifestDiff},
        error::CoreError,
        manifest::{ContentEntry, Manifest},
        plan::{ActionType, UpdateAction, UpdatePlan},
        resource::InstalledResource,
    },
};

pub struct PlannerService;

impl PlannerService {
    pub fn create_plan(
        old_manifest: Option<&Manifest>,
        new_manifest: &Manifest,
        diff: &ManifestDiff,
        scan: &ScanResult,
    ) -> Result<UpdatePlan, CoreError> {
        validate_target(new_manifest)?;

        if let Some(old) = old_manifest {
            if old.pack.id != new_manifest.pack.id {
                return Err(CoreError::InvalidState(
                    "Cannot compare manifests from different packs".into(),
                ));
            }
        }
        let old_map: HashMap<&str, &ContentEntry> = old_manifest
            .into_iter()
            .flat_map(|m| m.contents.iter())
            .map(|e| (e.id.as_str(), e))
            .collect();
        let new_map: HashMap<&str, &ContentEntry> = new_manifest
            .contents
            .iter()
            .map(|e| (e.id.as_str(), e))
            .collect();
        let installed_map: HashMap<&Path, &InstalledResource> = scan
            .resources
            .iter()
            .map(|r| (r.relative_path.as_path(), r))
            .collect();
        let mut actions = Vec::new();
        for change in &diff.changes {
            let old = old_map.get(change.resource_id.as_str()).copied();
            let new = new_map.get(change.resource_id.as_str()).copied();
            match change.kind {
                ChangeKind::Added => {
                    let entry =
                        new.ok_or_else(|| CoreError::InvalidState("Missing new entry".into()))?;
                    let target = target_path(entry)?;
                    match installed_map.get(target.as_path()) {
                        None => actions.push(make_add(entry, target)),
                        Some(ins) if ins.blake3 == entry.file.blake3 => {
                            actions.push(make_keep(entry, target))
                        }
                        Some(_) => actions.push(make_conflict(entry, target)),
                    }
                }
                ChangeKind::Removed => {
                    let entry =
                        old.ok_or_else(|| CoreError::InvalidState("Missing old entry".into()))?;
                    let target = target_path(entry)?;
                    if installed_map.contains_key(target.as_path()) {
                        actions.push(make_remove(entry, target));
                    }
                }
                ChangeKind::ContentChanged => {
                    let old_e =
                        old.ok_or_else(|| CoreError::InvalidState("Missing old entry".into()))?;
                    let new_e =
                        new.ok_or_else(|| CoreError::InvalidState("Missing new entry".into()))?;
                    let op = target_path(old_e)?;
                    let np = target_path(new_e)?;
                    if let Some(ins) = installed_map.get(np.as_path()) {
                        if ins.blake3 == new_e.file.blake3 {
                            actions.push(make_keep(new_e, np));
                        } else if op == np {
                            actions.push(make_update(new_e, np, op));
                        } else {
                            // if 新目标路径已被占用
                            actions.push(make_conflict(new_e, np));
                        }
                    } else if installed_map.contains_key(op.as_path()) {
                        actions.push(make_update(new_e, np, op));
                    } else {
                        actions.push(make_add(new_e, np));
                    }
                }
                ChangeKind::Unchanged => {
                    let en =
                        new.ok_or_else(|| CoreError::InvalidState("Missing new entry".into()))?;
                    let tgt = target_path(en)?;
                    match installed_map.get(tgt.as_path()) {
                        None => actions.push(make_add(en, tgt)),
                        Some(ins) if ins.blake3 == en.file.blake3 => {
                            actions.push(make_keep(en, tgt))
                        }
                        Some(_) => actions.push(make_update(en, tgt.to_path_buf(), tgt)),
                    }
                }
            }
        }

        actions.sort_by_key(|a| a.resource_id.to_string());
        Ok(UpdatePlan {
            pack_id: new_manifest.pack.id.clone(),
            from_version: old_manifest.map(|m| m.pack.version.clone()),
            to_version: new_manifest.pack.version.clone(),
            actions,
        })
    }
}

fn validate_target(t: &Manifest) -> Result<(), CoreError> {
    let mut ts = HashSet::new();
    for e in &t.contents {
        let p = target_path(e)?;
        if !ts.insert(p.clone()) {
            return Err(CoreError::Conflict(format!(
                "Duplicate path: {}",
                p.display()
            )));
        }
    }
    Ok(())
}

fn target_path(entry: &ContentEntry) -> Result<PathBuf, CoreError> {
    validate_file_name(&entry.file.name)?;
    Ok(PathBuf::from(entry.resource_type.directory()).join(&entry.file.name))
}

fn validate_file_name(name: &str) -> Result<(), CoreError> {
    let path = Path::new(name);
    let is_safe = !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && path.components().count() == 1
        && matches!(path.components().next(), Some(Component::Normal(_)));
    if !is_safe {
        return Err(CoreError::InvalidResource(format!(
            "Invalid resource filename: {name}"
        )));
    }
    Ok(())
}

fn make_keep(entry: &ContentEntry, target: PathBuf) -> UpdateAction {
    return UpdateAction {
        resource_id: entry.id.to_string(),
        action_type: ActionType::Keep,
        resource_type: entry.resource_type,
        target_path: target,
        download_url: None,
        expected_blake3: None,
        expected_size: None,
        old_path: None,
    };
}
fn make_conflict(entry: &ContentEntry, target: PathBuf) -> UpdateAction {
    return UpdateAction {
        resource_id: entry.id.to_string(),
        action_type: ActionType::Conflict,
        resource_type: entry.resource_type,
        target_path: target,
        download_url: None,
        expected_blake3: None,
        expected_size: None,
        old_path: None,
    };
}
fn make_update(entry: &ContentEntry, np: PathBuf, op: PathBuf) -> UpdateAction {
    return UpdateAction {
        resource_id: entry.id.to_string(),
        action_type: ActionType::Update,
        resource_type: entry.resource_type,
        target_path: np,
        download_url: Some(entry.file.url.to_string()),
        expected_blake3: Some(entry.file.blake3.to_string()),
        expected_size: Some(entry.file.size),
        old_path: Some(op),
    };
}
fn make_add(entry: &ContentEntry, target: PathBuf) -> UpdateAction {
    return UpdateAction {
        resource_id: entry.id.to_string(),
        action_type: ActionType::Add,
        resource_type: entry.resource_type,
        target_path: target.to_path_buf(),
        download_url: Some(entry.file.url.to_string()),
        expected_blake3: Some(entry.file.blake3.to_string()),
        expected_size: Some(entry.file.size),
        old_path: None,
    };
}
fn make_remove(entry: &ContentEntry, tgt: PathBuf) -> UpdateAction {
    return UpdateAction {
        resource_id: entry.id.to_string(),
        action_type: ActionType::Remove,
        resource_type: entry.resource_type,
        target_path: tgt,
        download_url: None,
        expected_blake3: None,
        expected_size: None,
        old_path: None,
    };
}
