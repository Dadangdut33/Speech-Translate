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
    if engine == RustEngine::Kyutai {
        let path = std::env::current_exe().ok()?.with_file_name(exe);
        return executable(&path).then_some(path);
    }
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
        let recommended = matches!(
            id,
            "qwen-06"
                | "qwen-17"
                | "kyutai-1b"
                | "kyutai-26b"
                | "trit-parakeet"
                | "trit-parakeet-tdt-0.6b-v3"
                | "trit-parakeet-tdt-0.6b-v3-q8_0"
                | "trit-parakeet-tdt-0.6b-v2-q8_0"
                | "trit-canary"
                | "trit-canary-180m-flash-q8_0"
                | "trit-moonshine"
                | "trit-moonshine-base"
                | "trit-whisper"
                | "trit-whisper-large-v3-turbo-q8_0"
                | "trit-qwen-06"
                | "trit-qwen3-asr-0.6b-q8_0"
                | "trit-sensevoice-small-q8_0"
                | "trit-cohere-transcribe-2.0-q8_0"
        );
        let mut tags = vec!["rust".into(), engine.binary().into()];
        if recommended {
            tags.push("recommended".into());
        }
        let params = st_core::ModelInferenceParams {
            device: ComputeDevice::Cpu,
            ..Default::default()
        };
        list.push(ModelSpec {
            id: id.into(),
            display_name: name.into(),
            description: match engine {
                RustEngine::Qwen => format!(
                    "30 listed languages · {} checkpoint",
                    if id.ends_with("-06") { "0.6B" } else { "1.7B" }
                ),
                RustEngine::Kyutai => format!(
                    "Kyutai STT · {}",
                    if langs == "en" {
                        "English"
                    } else {
                        "English and French"
                    }
                ),
                RustEngine::Trit => {
                    format!("Trit adapter · {}", name.trim_start_matches("Trit · "))
                }
            },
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
            supports_word_timestamps: engine == Kyutai,
            supports_streaming: false,
            params,
            is_user_defined: false,
            is_modified: false,
            tags,
        });
    };
    let qwen = "config.json tokenizer_config.json merges.txt vocab.json preprocessor_config.json generation_config.json";
    let languages = "zh en yue ar de fr es pt id it ko ru th vi ja tr hi ms nl sv da fi pl cs fil fa el ro hu mk";
    let (engine, prefix) = (Qwen, "qwen");
    for (suffix, size, shards) in [
        ("06", 1880, ""),
        (
            "17",
            4703,
            " model.safetensors.index.json model-00001-of-00002.safetensors model-00002-of-00002.safetensors",
        ),
    ] {
        add(
            engine,
            &format!("{prefix}-{suffix}"),
            &format!(
                "{} · {}",
                engine.label(),
                if suffix == "06" { "0.6B" } else { "1.7B" }
            ),
            if suffix == "06" {
                "Qwen/Qwen3-ASR-0.6B"
            } else {
                "Qwen/Qwen3-ASR-1.7B"
            },
            &format!(
                "{qwen}{}{}",
                if suffix == "06" {
                    " model.safetensors"
                } else {
                    ""
                },
                shards
            ),
            size,
            languages,
        );
    }
    add(
        Kyutai,
        "kyutai-1b",
        "Kyutai · 1B English / French",
        "kyutai/stt-1b-en_fr-candle",
        "config.json tokenizer_en_fr_audio_8000.model mimi-pytorch-e351c8d8@125.safetensors model.safetensors",
        2364,
        "en fr",
    );
    add(
        Kyutai,
        "kyutai-26b",
        "Kyutai · 2.6B English",
        "kyutai/stt-2.6b-en-candle",
        "config.json tokenizer_en_audio_4000.model mimi-pytorch-e351c8d8@125.safetensors model.safetensors",
        5620,
        "en",
    );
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
            (RustEngine::Qwen, 2),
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
