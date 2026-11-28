use std::path::{Path, PathBuf};

use crate::{
    domain::{
        error::CoreError,
        instance::InstanceContext,
        resource::{InstalledResource, ResourceType},
    },
    infrastructure::hasher::Hasher,
};

pub struct ScannerService;

impl ScannerService {
    pub async fn scan(context: &InstanceContext) -> Result<ScanResult, CoreError> {
        let mut resources = Vec::new();

        let targets = [
            ResourceType::Mod,
            ResourceType::ResourcePack,
            ResourceType::ShaderPack,
        ];

        for res_type in targets {
            let dir = context.game_directory.join(res_type.directory());
            Self::scan_dir(&context.game_directory, &dir, res_type, &mut resources).await?;
        }
        resources.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
        Ok(ScanResult { resources })
    }

    async fn scan_dir(
        instance_root: &Path,
        dir: &Path,
        res_type: ResourceType,
        res: &mut Vec<InstalledResource>,
    ) -> Result<(), CoreError> {
        let mut entries = match tokio::fs::read_dir(dir).await {
            Ok(e) => e,
            Err(er) if er.kind() == std::io::ErrorKind::NotFound => {
                return Ok(());
            }
            Err(err) => return Err(err.into()),
        };

        while let Some(e) = entries.next_entry().await? {
            if !e.file_type().await?.is_file() {
                continue;
            }
            let path = e.path();
            if !Self::is_supported_f(&path, res_type) {
                continue;
            }
            let file_name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) => n.to_owned(),
                None => {
                    return Err(CoreError::InvalidResource(format!(
                        "Invalid UTF-8 filename: {}",
                        path.display()
                    )));
                }
            };
            let hash_res = Hasher::blake3_file(&path).await?;
            let relative_path = path
                .strip_prefix(instance_root)
                .map_err(|er| CoreError::InvalidResource(er.to_string()))?
                .to_path_buf();
            res.push(InstalledResource {
                resource_type: res_type,
                relative_path,
                file_name,
                size: hash_res.size,
                blake3: hash_res.blake3,
            });
        }
        Ok(())
    }

    fn is_supported_f(path: &PathBuf, res_t: ResourceType) -> bool {
        let ext = match path.extension().and_then(|e| e.to_str()) {
            Some(e) => e,
            None => return false,
        };
        match res_t {
            ResourceType::Mod => ext.eq_ignore_ascii_case(ResourceType::Mod.extension()),
            ResourceType::ResourcePack | ResourceType::ShaderPack => {
                ext.eq_ignore_ascii_case(ResourceType::ShaderPack.extension())
            }
        }
    }
}

pub struct ScanResult {
    pub resources: Vec<InstalledResource>,
}
