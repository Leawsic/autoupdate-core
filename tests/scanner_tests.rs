#[cfg(test)]
mod tests {
    use autoupdate_core::{
        application::scanner_service::ScannerService,
        domain::{instance::InstanceContext, resource::ResourceType},
    };
    use std::path::Path;
    use tokio::fs;

    const MOD_DIR: &'static str = ResourceType::Mod.directory();
    const SH_DIR: &'static str = ResourceType::ShaderPack.directory();
    const RE_DIR: &'static str = ResourceType::ResourcePack.directory();

    fn create_context(root: &Path) -> InstanceContext {
        InstanceContext {
            game_directory: root.to_path_buf(),
            game_version: "1.20.1".to_string(),
            loader: "fabric".to_string(),
            loader_version: "0.16.0".to_string(),
        }
    }

    #[tokio::test]
    async fn scan_supported_res() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let mp = root.join(MOD_DIR);
        let rep = root.join(RE_DIR);
        let shp = root.join(SH_DIR);

        fs::create_dir_all(&mp).await.unwrap();
        fs::create_dir_all(&rep).await.unwrap();
        fs::create_dir_all(&shp).await.unwrap();
        fs::write(&mp.join("tes.jar"), "mod content").await.unwrap();
        fs::write(&rep.join("exam.zip"), "resource pack content")
            .await
            .unwrap();
        fs::write(&shp.join("exam.zip"), "shader pack content")
            .await
            .unwrap();

        fs::write(&mp.join("readme.md"), "damnit").await.unwrap();

        let cont = create_context(root);
        let result = ScannerService::scan(&cont).await.unwrap();

        println!("{:?}", result.resources);
        assert_eq!(result.resources.len(), 3);
        assert!(
            result
                .resources
                .iter()
                .any(|re| re.relative_path == Path::new(RE_DIR).join("exam.zip"))
        );
        assert!(
            result
                .resources
                .iter()
                .any(|sh| sh.relative_path == Path::new(SH_DIR).join("exam.zip"))
        );

        let mod_ = result
            .resources
            .iter()
            .find(|m| m.file_name == "tes.jar")
            .unwrap();
        let exptd = blake3::hash("mod content".as_bytes()).to_hex().to_string();
        assert_eq!(mod_.blake3, exptd);
        assert_eq!(mod_.size, 11);
    }

    #[tokio::test]
    async fn scan_missing_dirs() {
        let t = tempfile::tempdir().unwrap();
        let ctxt = create_context(t.path());

        let res = ScannerService::scan(&ctxt).await.unwrap();
        assert!(res.resources.is_empty());
    }

    #[tokio::test]
    async fn scan_ignores_subdirs() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();

        let nested = root.join(Path::new(MOD_DIR).join("nested"));
        fs::create_dir_all(&nested).await.unwrap();

        fs::write(nested.join("hidden.jar"), "not scan")
            .await
            .unwrap();
        let context = create_context(root);
        let res = ScannerService::scan(&context).await.unwrap();
        assert!(res.resources.is_empty());
    }

    #[tokio::test]
    async fn scan_extension_is_case_insensitive() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();

        fs::create_dir_all(root.join(MOD_DIR)).await.unwrap();

        fs::write(root.join(Path::new(MOD_DIR).join("EXAMPLE.JAR")), "mod")
            .await
            .unwrap();

        let context = create_context(root);
        let result = ScannerService::scan(&context).await.unwrap();
        assert_eq!(result.resources.len(), 1);
    }

    #[tokio::test]
    async fn scan_empty_file_hash() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        fs::create_dir_all(root.join(MOD_DIR)).await.unwrap();

        fs::write(root.join(Path::new(MOD_DIR).join("test.jar")), "")
            .await
            .unwrap();

        let ct = create_context(root);
        let res = ScannerService::scan(&ct).await.unwrap();
        assert_eq!(
            res.resources.first().unwrap().blake3,
            blake3::hash("".as_bytes()).to_hex().to_string()
        );
    }
}
