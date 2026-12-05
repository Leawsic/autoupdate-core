use std::path::{Path, PathBuf};

use crate::domain::{error::CoreError, plan::UpdateAction};

pub struct DownloadedFile {
    pub resource_id: String,
    pub staging_path: PathBuf,
    pub blake3: String,
    pub size: u64,
}

pub struct Downloader;

impl Downloader {
    pub async fn download(
        action: &UpdateAction,
        staging_dir: &Path,
    ) -> Result<DownloadedFile, CoreError> {
        todo!()
    }
}
