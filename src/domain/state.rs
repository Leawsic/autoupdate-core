use std::time::{SystemTime, UNIX_EPOCH};

use blake3::hash;
use serde::{Deserialize, Serialize};

use crate::domain::manifest::Manifest;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalState {
    // state schema 版本
    pub state_version: u32,
    pub pack_id: String,
    // 对应此 state 时 pack 的 manifest version
    pub pack_version: String,
    pub release_id: Option<String>,
    pub manifest_hash: String,
    // 应用 pack 的时间戳
    pub applied_at: String,
}

impl LocalState {
    pub const CURRENT_VERSION: u32 = 1;

    pub fn from_manifest(
        manifest: &Manifest,
        manifest_json: &str,
        release_id: Option<String>,
    ) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Self {
            state_version: Self::CURRENT_VERSION,
            pack_id: manifest.pack.id.clone(),
            pack_version: manifest.pack.version.clone(),
            release_id,
            manifest_hash: hash(manifest_json.as_bytes()).to_hex().to_string(),
            applied_at: timestamp.to_string(),
        }
    }
}
