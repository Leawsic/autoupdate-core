use std::path::Path;

use crate::{
    domain::{error::CoreError, plan::UpdatePlan},
    infrastructure::downloader::DownloadedFile,
};

pub async fn install(
    plan: &UpdatePlan,
    download: &[DownloadedFile],
    instance_root: &Path,
) -> Result<(), CoreError> {
    todo!()
}
