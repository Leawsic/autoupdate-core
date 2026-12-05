#[cfg(test)]
mod tests {
    use autoupdate_core::{
        application::{planner_service::PlannerService, scanner_service::ScannerService},
        domain::{
            diff::ManifestDiffService,
            instance::InstanceContext,
            manifest::{
                ContentEntry, Environment, EnvironmentSide, FileInfo, Manifest, PackInfo,
                SourceInfo,
            },
            plan::ActionType,
            resource::ResourceType,
        },
    };
    use tokio::fs;
    #[tokio::test]
    async fn plan_add_all_new() {
        let new_manif = Manifest {
            schema_version: 1,
            pack: PackInfo {
                id: "test".into(),
                name: "Test".into(),
                version: "0.1".into(),
            },
            environment: Environment {
                game_version: "1.20.1".into(),
                loader: "fabric".into(),
                loader_version: "0.16.1".into(),
            },
            contents: vec![ContentEntry {
                id: "".into(),
                resource_type: ResourceType::Mod,
                version: "0.1.0".into(),
                file: FileInfo {
                    name: "test.jar".into(),
                    size: 114514,
                    blake3: "1919810".into(),
                    url: "https://cdn.leawsic.ltd/test.jar".into(),
                },
                source: Some(SourceInfo {
                    platform: "Modrinth".into(),
                    project_id: None,
                    version_id: None,
                }),
                required: true,
                side: Some(EnvironmentSide::Client),
                dependencies: Vec::new(),
                order: None,
                shader_loader: None,
                matching_version: None,
            }],
        };
        let diff = ManifestDiffService::compare(None, &new_manif);
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let md = root.join(ResourceType::Mod.directory());
        fs::create_dir_all(&md).await.unwrap();
        let scan = ScannerService::scan(&InstanceContext {
            game_directory: root.to_path_buf(),
            game_version: "1.20.1".into(),
            loader: "fabric".into(),
            loader_version: "0.16.1".into(),
        })
        .await
        .unwrap();

        let plan = PlannerService::create_plan(None, &new_manif, &diff, &scan).unwrap();
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(plan.actions.first().unwrap().action_type, ActionType::Add)
    }
}
