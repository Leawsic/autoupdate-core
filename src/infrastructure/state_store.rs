use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde_json::{from_str, to_vec_pretty};
use tokio::{
    fs::{OpenOptions, create_dir_all, read_to_string, remove_file, rename},
    io::AsyncWriteExt,
};

use crate::domain::{error::CoreError, state::LocalState};

pub struct StateStore {
    state_path: PathBuf,
}

impl StateStore {
    pub fn new(instance_root: &Path) -> Self {
        Self {
            state_path: instance_root.join(".autoupdate").join("state.json"),
        }
    }

    pub async fn load(&self) -> Result<Option<LocalState>, CoreError> {
        let content = match read_to_string(&self.state_path).await {
            Ok(c) => c,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let state: LocalState = from_str(&content)
            .map_err(|e| CoreError::InvalidState(format!("Failed to parse local state: {e}")))?;

        if state.state_version != LocalState::CURRENT_VERSION {
            return Err(CoreError::InvalidState(format!(
                "Unsupported state version: {}",
                state.state_version
            )));
        }
        Ok(Some(state))
    }

    pub async fn save(&self, state: &LocalState) -> Result<(), CoreError> {
        let parent = self
            .state_path
            .parent()
            .ok_or_else(|| CoreError::InvalidState("Invalid state file path".into()))?;
        create_dir_all(parent).await?;

        let t_path = parent.join("state.json.tmp");
        let content = to_vec_pretty(state).map_err(|e| CoreError::InvalidState(e.to_string()))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&t_path)
            .await?;

        file.write_all(&content).await?;
        file.flush().await?;
        file.sync_all().await?;
        drop(file);
        rename(&t_path, &self.state_path).await?;

        Ok(())
    }

    pub async fn clear(&self) -> Result<(), CoreError> {
        match remove_file(&self.state_path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}
