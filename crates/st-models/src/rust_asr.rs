//! External Rust recognizers use a fixed executable per runtime. Downloaded model metadata
//! cannot select a program or supply arbitrary process arguments.
use st_core::{
    ComputeDevice, ModelKind, ModelRuntime, ModelSource, ModelSpec, Quantization,
    RuntimeResolutionMode, RustEngine,
};
use std::path::{Path, PathBuf};

pub fn binary_name(engine: RustEngine) -> String {
    format!("{}{}", engine.binary(), std::env::consts::EXE_SUFFIX)
}

pub fn locate(engine: RustEngine, root: &Path, mode: RuntimeResolutionMode) -> Option<PathBuf> {
    let exe = binary_name(engine);
    if mode != RuntimeResolutionMode::System {
        let path = root.join("rust-asr").join(engine.binary()).join(&exe);
        if executable(&path) {
            return Some(path);
        }
    }
    if mode != RuntimeResolutionMode::AppOnly {
        return std::env::split_paths(&std::env::var_os("PATH")?)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(&exe))
            .find(|file| executable(file));
    }
    None
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

pub fn import(engine: RustEngine, root: &Path, source: &Path) -> std::io::Result<()> {
    let name = binary_name(engine);
    if source.file_name() != Some(std::ffi::OsStr::new(&name)) || !executable(source) {
        return Err(std::io::Error::other(format!(
            "Select an executable named {name}"
        )));
    }
    let folder = root.join("rust-asr").join(engine.binary());
    std::fs::create_dir_all(&folder)?;
    let dest = folder.join(name);
    if dest.exists() && source.canonicalize()? == dest.canonicalize()? {
        return Ok(());
    }
    if dest.exists() {
        return Err(std::io::Error::other(
            "A runtime is already installed. Move it out of the runtime folder first.",
        ));
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)?;
    let result = (|| {
        std::io::copy(&mut std::fs::File::open(source)?, &mut file)?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    })();
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

pub fn catalog() -> Vec<ModelSpec> {
    use RustEngine::*;
    let mut list = Vec::new();
    let mut add = |engine: RustEngine,
                   id: &str,
                   name: &str,
                   repo: &str,
                   files: &str,
                   size_mb: u32,
                   langs: &str| {
        let params = st_core::ModelInferenceParams {
            device: ComputeDevice::Cpu,
            ..Default::default()
        };
        list.push(ModelSpec {
            id: id.into(),
            display_name: name.into(),
            description: format!(
                "{} · External runtime · Segment recognition",
                engine.label()
            ),
            kind: ModelKind::Asr,
            runtime: ModelRuntime::RustAsr(engine),
            quantization: Quantization::Custom("Safetensors".into()),
            source: ModelSource::HuggingFace {
                repo_id: repo.into(),
                revision: "main".into(),
                files: files.split_whitespace().map(String::from).collect(),
            },
            original_url: None,
            sha256: None,
            size_mb,
            vram_mb: 0,
            languages: langs.split_whitespace().map(String::from).collect(),
            supports_translate_to_en: false,
            supports_word_timestamps: false,
            supports_streaming: false,
            params,
            is_user_defined: false,
            is_modified: false,
            tags: vec!["rust".into(), engine.binary().into()],
        });
    };
    let common = "config.json tokenizer.json model.safetensors";
    let whisper = format!("{common} generation_config.json");
    let qwen = "config.json tokenizer_config.json merges.txt vocab.json preprocessor_config.json generation_config.json";
    let languages = "zh en yue ar de fr es pt id it ko ru th vi ja tr hi ms nl sv da fi pl cs fil fa el ro hu mk";
    for (engine, prefix) in [
        (Qwen, "qwen"),
        (QwenCandle, "candle-qwen"),
        (Trit, "trit-qwen"),
    ] {
        add(
            engine,
            &format!("{prefix}-06"),
            &format!("{} · Qwen3-ASR 0.6B", engine.label()),
            "Qwen/Qwen3-ASR-0.6B",
            &format!("{qwen} model.safetensors"),
            1750,
            languages,
        );
        if engine != Trit {
            add(
                engine,
                &format!("{prefix}-17"),
                &format!("{} · Qwen3-ASR 1.7B", engine.label()),
                "Qwen/Qwen3-ASR-1.7B",
                &format!(
                    "{qwen} model.safetensors.index.json model-00001-of-00002.safetensors model-00002-of-00002.safetensors"
                ),
                4500,
                languages,
            );
        }
    }
    add(
        Trit,
        "trit-parakeet",
        "Trit · Parakeet Redux",
        "moondream/parakeet-redux",
        common,
        1200,
        "en",
    );
    add(
        Trit,
        "trit-moonshine",
        "Trit · Moonshine Tiny",
        "UsefulSensors/moonshine-tiny",
        common,
        108,
        "en",
    );
    add(
        Trit,
        "trit-canary",
        "Trit · Canary 1B v2",
        "nvidia/canary-1b-v2",
        &format!("{common} generation_config.json tokenizer_config.json"),
        3916,
        "bg hr cs da nl en et fi fr de el hu it lv lt mt pl pt ro sk sl es sv ru uk",
    );
    add(
        Trit,
        "trit-whisper",
        "Trit · Whisper Tiny",
        "openai/whisper-tiny",
        &whisper,
        151,
        "multilingual",
    );
    add(
        CandleWhisper,
        "candle-whisper",
        "Candle · Whisper Tiny",
        "openai/whisper-tiny",
        &whisper,
        151,
        "multilingual",
    );
    add(
        Kyutai,
        "kyutai-1b",
        "Kyutai STT 1B · English and French",
        "kyutai/stt-1b-en_fr-candle",
        "config.json tokenizer_en_fr_audio_8000.model mimi-pytorch-e351c8d8@125.safetensors model.safetensors",
        2365,
        "en fr",
    );
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_covers_all_runtimes_and_missing_binaries_are_not_ready() {
        let models = catalog();
        let root = std::env::temp_dir().join(format!("rust-asr-{}", uuid::Uuid::new_v4()));
        let mut ids = std::collections::HashSet::new();
        for spec in &models {
            assert!(ids.insert(&spec.id));
            assert!(spec.is_local());
            assert!(
                matches!(&spec.source,ModelSource::HuggingFace{files,..} if files.iter().any(|name|name.ends_with(".safetensors")))
            );
        }
        for engine in RustEngine::ALL {
            assert!(
                models
                    .iter()
                    .any(|m| m.runtime == ModelRuntime::RustAsr(engine))
            );
            assert_eq!(locate(engine, &root, RuntimeResolutionMode::AppOnly), None);
        }
    }
}
