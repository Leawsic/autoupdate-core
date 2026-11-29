use std::collections::HashMap;

use crate::domain::manifest::{ContentEntry, Manifest};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    ContentChanged,
    // TODO 仅文件名、元数据变化，哈希不变的情况交由 Planner 处理
    Unchanged,
}

#[derive(Debug, Clone)]
// 资源变化记录
pub struct ManifestChange {
    pub kind: ChangeKind,
    pub resource_id: String,
}

#[derive(Debug, Clone)]
pub struct ManifestDiff {
    pub changes: Vec<ManifestChange>,
}

pub struct ManifestDiffService;

impl ManifestDiffService {
    pub fn compare(old: Option<&Manifest>, new: &Manifest) -> ManifestDiff {
        let mut changes = Vec::new();

        let old_map: HashMap<&str, &ContentEntry> = old
            .into_iter()
            .flat_map(|m| &m.contents)
            .map(|en| (en.id.as_str(), en))
            .collect();
        let new_map: HashMap<&str, &ContentEntry> =
            new.contents.iter().map(|e| (e.id.as_str(), e)).collect();
        for (id, old_entry) in &old_map {
            let kind = match new_map.get(id) {
                None => ChangeKind::Removed,
                Some(new) => {
                    if old_entry.file.blake3 != new.file.blake3 {
                        ChangeKind::ContentChanged
                    } else {
                        ChangeKind::Unchanged
                    }
                }
            };
            changes.push(ManifestChange {
                kind,
                resource_id: (*id).to_string(),
            });
        }
        for id in new_map.keys() {
            if !old_map.contains_key(id) {
                changes.push(ManifestChange {
                    kind: ChangeKind::Added,
                    resource_id: (*id).to_string(),
                });
            }
        }

        ManifestDiff { changes }
    }
}
