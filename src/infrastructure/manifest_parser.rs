use std::collections::HashSet;

use jsonschema::validator_for;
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
        Self::validate_unique_targets(&manifest)?;
        Ok(manifest)
    }
    fn validate_unique_targets(manifest: &Manifest) -> Result<(), CoreError> {
        let mut tgts = HashSet::new();
        for entry in &manifest.contents {
            let tg = (entry.resource_type, entry.file.name.as_str());
            if !tgts.insert(tg) {
                return Err(CoreError::ManifestValidation(format!(
                    "Duplicate resource targets: {}/{}",
                    entry.resource_type.directory(),
                    entry.file.name
                )));
            }
        }
        Ok(())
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
        let schema: Value =
            from_str(include_str!("../../schemas/manifest.schema.json")).map_err(|e| {
                CoreError::ManifestValidation(format!("Invalid embedded manifest schema: {e}"))
            })?;
        let validator = validator_for(&schema).map_err(|e| {
            CoreError::ManifestValidation(format!("Failed to compile manifest schema: {e}"))
        })?;
        let errors: Vec<String> = validator
            .iter_errors(value)
            .map(|e| e.to_string())
            .collect();
        if !errors.is_empty() {
            return Err(CoreError::ManifestValidation(errors.join("; ")));
        }
        Ok(())
    }
}
