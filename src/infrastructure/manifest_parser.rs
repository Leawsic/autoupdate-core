use std::collections::HashSet;

use serde_json::{Value, from_str, from_value};

use crate::domain::{error::CoreError, manifest::Manifest};

pub struct ManifestParser;

impl ManifestParser {
    pub fn parse(json: &str) -> Result<Manifest, CoreError> {
        let value: Value = from_str(json).map_err(|e| CoreError::ManifestParse(e.to_string()))?;
        Self::validate_schema(&value)?;
        let manifest: Manifest =
            from_value(value).map_err(|e| CoreError::ManifestParse(e.to_string()))?;
        Self::validate_unique_ids(&manifest)?;
        Ok(manifest)
    }
    fn validate_unique_ids(manifest: &Manifest) -> Result<(), CoreError> {
        let mut ids = HashSet::new();
        for entry in &manifest.contents {
            if !ids.insert(entry.id.as_str()) {
                return Err(CoreError::ManifestValidation(format!(
                    "Duplicate resource id: {}",
                    entry.id
                )));
            }
        }
        Ok(())
    }
    fn validate_schema(value: &Value) -> Result<(), CoreError> {
        todo!()
    }
}
