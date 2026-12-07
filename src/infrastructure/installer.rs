use std::{
    collections::{HashMap, HashSet},
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

use tokio::fs::{canonicalize, create_dir_all, rename, symlink_metadata};

use crate::{
    domain::{
        error::CoreError,
        plan::{ActionType, UpdateAction, UpdatePlan},
    },
    infrastructure::downloader::DownloadedFile,
};

enum Rollback {
    MoveBack { from: PathBuf, to: PathBuf },
    Restore { backup: PathBuf, target: PathBuf },
}

pub async fn install(
    plan: &UpdatePlan,
    download: &[DownloadedFile],
    instance_root: &Path,
) -> Result<(), CoreError> {
    let root = canonicalize(instance_root).await?;
    if let Some(action) = plan
        .actions
        .iter()
        .find(|a| a.action_type == ActionType::Conflict)
    {
        return Err(CoreError::Conflict(format!(
            "Resource {} has a file conflict",
            action.resource_id
        )));
    }
    let mut download_map = HashMap::new();
    for file in download {
        if download_map
            .insert(file.resource_id.as_str(), file)
            .is_some()
        {
            return Err(CoreError::InvalidState(format!(
                "Duplicate downloaded resource: {}",
                file.resource_id
            )));
        }
    }

    // 检查计划和下载结果是否对应
    let mut required_downloads = HashSet::new();
    for action in &plan.actions {
        validate_relative_path(&action.target_path)?;
        if let Some(old_p) = &action.old_path {
            validate_relative_path(old_p)?;
        }

        match action.action_type {
            ActionType::Add | ActionType::Update => {
                if !required_downloads.insert(action.resource_id.as_str()) {
                    return Err(CoreError::InvalidState(format!(
                        "Duplicate install action: {}",
                        action.resource_id
                    )));
                }

                if action.action_type == ActionType::Update && action.old_path.is_none() {
                    return Err(CoreError::InvalidState(format!(
                        "Missing old path for {}",
                        action.resource_id
                    )));
                }

                let file = download_map
                    .get(action.resource_id.as_str())
                    .ok_or_else(|| {
                        CoreError::InvalidState(format!(
                            "Missing downloaded file: {}",
                            action.resource_id
                        ))
                    })?;
                if Some(file.blake3.as_str()) != action.expected_blake3.as_deref()
                    || Some(file.size) != action.expected_size
                {
                    return Err(CoreError::InvalidState(format!(
                        "Download file metadata mismatch: {}",
                        action.resource_id
                    )));
                }
            }
            ActionType::Remove | ActionType::Keep => {}
            ActionType::Conflict => unreachable!(),
        }
    }
    if required_downloads.len() != download_map.len() {
        return Err(CoreError::InvalidState(
            "Download files don't match the update plan!".into(),
        ));
    }

    let staging_dir = download
        .first()
        .and_then(|f| f.staging_path.parent())
        .ok_or_else(|| CoreError::InvalidState("Missing staging dir".into()))?;
    let staging_root = root.join(".autoupdate").join("staging");
    let staging_dir = canonicalize(staging_dir).await?;
    let staging_root = canonicalize(staging_root).await?;

    if !staging_dir.starts_with(&staging_root) {
        return Err(CoreError::InvalidState(
            "Staging dir is outside specific dir".into(),
        ));
    }

    for file in download {
        if file.staging_path.parent() != Some(staging_dir.as_path()) {
            return Err(CoreError::InvalidState(
                "Download must share one staging dir".into(),
            ));
        }
        let canonical = canonicalize(&file.staging_path).await?;
        if !canonical.starts_with(&staging_dir) {
            return Err(CoreError::InvalidState(
                "Staging file is outside dir".into(),
            ));
        }
    }

    let transaction_id = staging_dir
        .file_name()
        .ok_or_else(|| CoreError::InvalidState("Invalid staging transaction dir".into()))?;
    let backup_dir = root.join(".autoupdate").join("backup").join(transaction_id);
    create_dir_all(&backup_dir).await?;
    let mut rollback = Vec::new();

    let res = apply_actions(
        &plan.actions,
        &download_map,
        &root,
        &backup_dir,
        &mut rollback,
    )
    .await;
    if let Err(e) = res {
        if let Err(re) = rollback_all(rollback).await {
            return Err(CoreError::Transaction(format!(
                "Install failed: {e}; rollback also failed: {re}"
            )));
        }
        return Err(e);
    }

    Ok(())
}

async fn apply_actions(
    actions: &[UpdateAction],
    downloads: &HashMap<&str, &DownloadedFile>,
    root: &Path,
    backup_dir: &Path,
    rollback: &mut Vec<Rollback>,
) -> Result<(), CoreError> {
    for action in actions {
        let target = root.join(&action.target_path);
        let backup = backup_dir.join(&action.target_path);
        match action.action_type {
            ActionType::Keep => {}
            ActionType::Add => {
                let downloaded = downloads[action.resource_id.as_str()];
                ensure_parent_inside_root(root, &target).await?;
                if path_exists(&target).await? {
                    return Err(CoreError::Conflict(format!(
                        "Add target already exists: {}",
                        target.display()
                    )));
                }
                rename(&downloaded.staging_path, &target).await?;
                rollback.push(Rollback::MoveBack {
                    from: target,
                    to: downloaded.staging_path.clone(),
                });
            }

            ActionType::Update => {
                let downloaded = downloads[action.resource_id.as_str()];
                let old_p = action.old_path.as_ref().ok_or_else(|| {
                    CoreError::InvalidState(format!("Missing old path: {}", action.resource_id))
                })?;
                let old_t = root.join(old_p);
                let old_backup = backup_dir.join(old_p);

                ensure_parent_inside_root(root, &old_t).await?;
                ensure_parent_inside_root(root, &target).await?;
                ensure_parent_inside_root(root, &old_backup).await?;

                if !path_exists(&old_t).await? {
                    return Err(CoreError::Conflict(format!(
                        "Update target disappeared: {}",
                        old_t.display()
                    )));
                }
                if old_t != target {
                    return Err(CoreError::InvalidState(
                        "Update cannot change target path".into(),
                    ));
                }

                rename(&old_t, &old_backup).await?;
                rollback.push(Rollback::Restore {
                    backup: old_backup.clone(),
                    target: old_t.clone(),
                });
                if let Err(e) = rename(&downloaded.staging_path, &target).await {
                    return Err(e.into());
                }
                rollback.push(Rollback::MoveBack {
                    from: target,
                    to: downloaded.staging_path.clone(),
                });
            }

            ActionType::Remove => {
                ensure_parent_inside_root(root, &target).await?;
                ensure_parent_inside_root(root, &backup).await?;

                if !path_exists(&target).await? {
                    return Err(CoreError::Conflict(format!(
                        "Remove target disappeared: {}",
                        target.display()
                    )));
                }

                rename(&target, &backup).await?;
                rollback.push(Rollback::Restore { backup, target });
            }

            ActionType::Conflict => {
                return Err(CoreError::Conflict(format!(
                    "Resource {} has a file conflict",
                    action.resource_id
                )));
            }
        }
    }
    Ok(())
}

async fn rollback_all(mut actions: Vec<Rollback>) -> Result<(), CoreError> {
    while let Some(a) = actions.pop() {
        match a {
            Rollback::MoveBack { from, to } => {
                if path_exists(&from).await? {
                    if let Some(parent) = to.parent() {
                        create_dir_all(parent).await?;
                    }
                    rename(from, to).await?;
                }
            }
            Rollback::Restore { backup, target } => {
                if path_exists(&backup).await? {
                    if let Some(parent) = target.parent() {
                        create_dir_all(parent).await?;
                    }
                    rename(backup, target).await?;
                }
            }
        }
    }
    Ok(())
}

async fn ensure_parent_inside_root(root: &Path, target: &Path) -> Result<(), CoreError> {
    let parent = target.parent().ok_or_else(|| {
        CoreError::InvalidResource(format!("Target has no parent: {}", target.display()))
    })?;
    create_dir_all(parent).await?;
    let canonical_parent = canonicalize(parent).await?;
    if !canonical_parent.starts_with(root) {
        return Err(CoreError::InvalidResource(format!(
            "Target escapes instance dir: {}",
            target.display()
        )));
    }
    Ok(())
}

async fn path_exists(path: &Path) -> Result<bool, CoreError> {
    match symlink_metadata(path).await {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn validate_relative_path(path: &Path) -> Result<(), CoreError> {
    let safe = !path.as_os_str().is_empty()
        && path.components().all(|c| matches!(c, Component::Normal(_)));
    if !safe {
        return Err(CoreError::InvalidResource(format!(
            "Unsafe relative path: {}",
            path.display()
        )));
    }
    Ok(())
}
