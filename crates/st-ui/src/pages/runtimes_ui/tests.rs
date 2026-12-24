use super::actions::has_runtime_files;
    use super::*;

    #[tokio::test]
    async fn only_existing_files_in_the_selected_pack_need_confirmation() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("st-install-{}", uuid::Uuid::new_v4()));
        let gpu = RuntimePackId::OnnxGpu;
        let cpu_dir = pack_dir(&root, RuntimePackId::OnnxCpu);
        std::fs::create_dir_all(&cpu_dir)?;
        std::fs::write(cpu_dir.join("onnxruntime.dll"), b"cpu")?;
        assert!(!has_runtime_files(&root, gpu).await?);
        let gpu_dir = pack_dir(&root, gpu);
        std::fs::create_dir_all(&gpu_dir)?;
        assert!(!has_runtime_files(&root, gpu).await?);
        std::fs::write(gpu_dir.join("partial.dll"), b"incomplete")?;
        assert!(has_runtime_files(&root, gpu).await?);
        std::fs::remove_dir_all(root)
    }
