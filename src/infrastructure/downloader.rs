use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use blake3::{Hasher, hash};
use futures_util::StreamExt;
use reqwest::Client;
use tokio::{
    fs::{OpenOptions, create_dir_all, remove_file, rename},
    io::AsyncWriteExt,
};
use url::Url;

use crate::domain::{
    error::CoreError,
    plan::{ActionType, UpdateAction},
};

pub struct DownloadedFile {
    pub resource_id: String,
    pub staging_path: PathBuf,
    pub blake3: String,
    pub size: u64,
}

pub struct Downloader;

// TODO 断点续传、自动并发/失败重试
impl Downloader {
    pub async fn download(
        action: &UpdateAction,
        staging_dir: &Path,
    ) -> Result<DownloadedFile, CoreError> {
        if !matches!(action.action_type, ActionType::Add | ActionType::Update) {
            return Err(CoreError::InvalidState(format!(
                "Cannot download action: {:?}",
                action.action_type
            )));
        }

        let url = action.download_url.as_deref().ok_or_else(|| {
            CoreError::InvalidState(format!("Missing download URL for {}", action.resource_id))
        })?;
        let expected_hash = action.expected_blake3.as_deref().ok_or_else(|| {
            CoreError::InvalidState(format!(
                "Missing expected blake3 for {}",
                action.resource_id
            ))
        })?;
        let expected_size = action.expected_size.ok_or_else(|| {
            CoreError::InvalidState(format!("Missing expected size for {}", action.resource_id))
        })?;
        let parsed_url = Url::parse(url)
            .map_err(|e| CoreError::InvalidResource(format!("Invalid download URL: {e}")))?;
        if !matches!(parsed_url.scheme(), "http" | "https") {
            return Err(CoreError::InvalidResource(format!(
                "Unsupported download URL schema: {}",
                parsed_url.scheme()
            )));
        }

        create_dir_all(staging_dir).await?;
        let id_hash = hash(action.resource_id.as_bytes()).to_hex().to_string();
        let part_path = staging_dir.join(format!("{id_hash}.part"));
        let staging_path = staging_dir.join(format!("{id_hash}.stage"));

        let res = Self::download_inner(
            action,
            parsed_url,
            expected_hash,
            expected_size,
            &part_path,
            &staging_path,
        )
        .await;
        if res.is_err() {
            let _ = remove_file(&part_path).await;
        }
        res
    }

    async fn download_inner(
        action: &UpdateAction,
        url: Url,
        expected_hash: &str,
        expected_size: u64,
        part_path: &Path,
        staging_path: &Path,
    ) -> Result<DownloadedFile, CoreError> {
        match remove_file(part_path).await {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let client = Client::new();
        let response = client.get(url).send().await?.error_for_status()?;
        let mut stream = response.bytes_stream();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part_path)
            .await?;
        let mut hasher = Hasher::new();
        let mut size = 0u64;

        // 流式
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            size = size
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| CoreError::InvalidState("Download file size overflow".into()))?;
            if size > expected_size {
                return Err(CoreError::SizeMismatch {
                    expected: expected_size,
                    actual: size,
                });
            }
            hasher.update(&chunk);
            file.write_all(&chunk).await?;
        }

        file.flush().await?;
        file.sync_all().await?;
        drop(file);

        if size != expected_size {
            return Err(CoreError::SizeMismatch {
                expected: expected_size,
                actual: size,
            });
        }
        let actual_hash = hasher.finalize().to_hex().to_string();
        if actual_hash != expected_hash {
            return Err(CoreError::HashMismatch(format!(
                "Resource {}: expected {}, got {}",
                action.resource_id, expected_hash, actual_hash
            )));
        }
        match remove_file(staging_path).await {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        rename(part_path, staging_path).await?;

        Ok(DownloadedFile {
            resource_id: action.resource_id.to_string(),
            staging_path: staging_path.to_path_buf(),
            blake3: actual_hash,
            size,
        })
    }
}
