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
            quantization: if files.ends_with(".gguf") {
                Quantization::Q8_0
            } else if files.ends_with(".nemo") {
                Quantization::Custom("NeMo".into())
            } else {
                Quantization::Custom("Safetensors".into())
            },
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
            supports_word_timestamps: engine == RustEngine::Kyutai,
            supports_streaming: false,
            params,
            is_user_defined: false,
            is_modified: false,
            tags: vec!["rust".into(), engine.binary().into()],
        });
    };
    let common = "config.json tokenizer.json model.safetensors";
    let qwen = "config.json tokenizer_config.json merges.txt vocab.json preprocessor_config.json generation_config.json";
    let languages = "zh en yue ar de fr es pt id it ko ru th vi ja tr hi ms nl sv da fi pl cs fil fa el ro hu mk";
    for (engine, prefix) in [(Qwen, "qwen"), (QwenCandle, "candle-qwen")] {
        add(
            engine,
            &format!("{prefix}-06"),
            &format!("{} · 0.6B", engine.label()),
            "Qwen/Qwen3-ASR-0.6B",
            &format!("{qwen} model.safetensors"),
            1880,
            languages,
        );
        add(
            engine,
            &format!("{prefix}-17"),
            &format!("{} · 1.7B", engine.label()),
            "Qwen/Qwen3-ASR-1.7B",
            &format!(
                "{qwen} model.safetensors.index.json model-00001-of-00002.safetensors model-00002-of-00002.safetensors"
            ),
            4703,
            languages,
        );
    }
    for &(id, name, repo, files, mb, lang) in crate::checkpoints::TRIT {
        let langs = match lang {
            "european" => {
                "bg hr cs da nl en et fi fr de el hu it lv lt mt pl pt ro sk sl es sv ru uk"
            }
            "qwen" => languages,
            other => other,
        };
        add(Trit, id, &format!("Trit · {name}"), repo, files, mb, langs);
    }
    for &(model, repo, mb) in crate::checkpoints::CANDLE {
        let id = if model == "tiny" {
            "candle-whisper".into()
        } else {
            format!("candle-whisper-{model}")
        };
        add(
            CandleWhisper,
            &id,
            &format!("Candle · Whisper {model}"),
            repo,
            common,
            mb,
            if model.ends_with(".en") || model.starts_with("distil-") {
                "en"
            } else {
                "multilingual"
            },
        );
    }
    // Candle's Voxtral prompt explicitly encodes lang:en.
    add(
        CandleVoxtral,
        "candle-voxtral-mini",
        "Candle · Voxtral Mini 3B (2507)",
        "mistralai/Voxtral-Mini-3B-2507",
        "config.json tekken.json model-00001-of-00002.safetensors model-00002-of-00002.safetensors",
        9372,
        "en",
    );
    add(
        Kyutai,
        "kyutai-26b",
        "Kyutai STT 2.6B · English",
        "kyutai/stt-2.6b-en-candle",
        "config.json tokenizer_en_audio_4000.model mimi-pytorch-e351c8d8@125.safetensors model.safetensors",
        5620,
        "en",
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
                spec.source_web_url()
                    .is_some_and(|url| url.starts_with("https://huggingface.co/"))
            );
            assert!(
                matches!(&spec.source,ModelSource::HuggingFace{files,..} if files.iter().any(|name|name.ends_with(".safetensors") || name.ends_with(".gguf") || name.ends_with(".nemo")))
            );
        }
        for (engine, count) in [
            (RustEngine::Trit, 92),
            (RustEngine::CandleWhisper, 15),
            (RustEngine::CandleVoxtral, 1),
            (RustEngine::Kyutai, 2),
        ] {
            assert_eq!(
                models
                    .iter()
                    .filter(|m| m.runtime == ModelRuntime::RustAsr(engine))
                    .count(),
                count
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
