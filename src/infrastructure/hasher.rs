use std::path::Path;

use tokio::{fs::File, io::AsyncReadExt};

use crate::domain::error::CoreError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashResult {
    pub size: u64,
    pub blake3: String,
}

pub struct Hasher;

impl Hasher {
    pub async fn blake3_file(path: &Path) -> Result<HashResult, CoreError> {
        let mut file = File::open(path).await?;
        let mut hasher = blake3::Hasher::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut size = 0u64;

        loop {
            let bytes_read = file.read(&mut buffer).await?;

            if bytes_read == 0 {
                break;
            }

            hasher.update(&buffer[..bytes_read]);
            size += bytes_read as u64;
        }
        Ok(HashResult {
            size,
            blake3: hasher.finalize().to_hex().to_string(),
        })
    }
}
