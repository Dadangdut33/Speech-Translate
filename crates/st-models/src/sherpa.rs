//! Model layouts and execution providers for the upstream sherpa-onnx-offline CLI.
use crate::RuntimePackId;
use st_core::{
    ComputeDevice, ModelInferenceParams, ModelKind, ModelRuntime, ModelSource, ModelSpec,
    Quantization,
};
use std::path::Path;

pub(crate) fn models() -> impl Iterator<Item = ModelSpec> {
    use ModelRuntime::*;
    let entries = [
        (
            OnnxParakeet,
            "parakeet-tdt-0.6b-v2-int8",
            "Parakeet TDT 0.6B v2",
            "nemo-parakeet-tdt-0.6b-v2-int8",
            662,
            "en",
            "encoder.int8.onnx decoder.int8.onnx joiner.int8.onnx",
        ),
        (
            OnnxParakeet,
            "parakeet-tdt-0.6b-v3-int8",
            "Parakeet TDT 0.6B v3",
            "nemo-parakeet-tdt-0.6b-v3-int8",
            672,
            "bg hr cs da nl en et fi fr de el hu it lv lt mt pl pt ro sk sl es sv ru uk",
            "encoder.int8.onnx decoder.int8.onnx joiner.int8.onnx",
        ),
        (
            OnnxCanary,
            "canary-180m-flash-int8",
            "Canary 180M Flash",
            "nemo-canary-180m-flash-en-es-de-fr-int8",
            208,
            "en es de fr",
            "encoder.int8.onnx decoder.int8.onnx",
        ),
        (
            OnnxSenseVoice,
            "sensevoice-small-int8",
            "SenseVoice Small",
            "sense-voice-zh-en-ja-ko-yue-2024-07-17",
            240,
            "zh en ja ko yue",
            "model.int8.onnx",
        ),
        (
            OnnxMoonshine,
            "moonshine-tiny-en-int8",
            "Moonshine Tiny",
            "moonshine-tiny-en-int8",
            124,
            "en",
            "preprocess.onnx encode.int8.onnx uncached_decode.int8.onnx cached_decode.int8.onnx",
        ),
        (
            OnnxZipformer,
            "zipformer-small-en-int8",
            "Zipformer Small",
            "zipformer-small-en-2023-06-26",
            28,
            "en",
            "encoder-epoch-99-avg-1.int8.onnx decoder-epoch-99-avg-1.int8.onnx joiner-epoch-99-avg-1.int8.onnx",
        ),
        (
            OnnxNemoCtc,
            "nemo-ctc-conformer-small-en-int8",
            "NeMo CTC Conformer Small",
            "nemo-ctc-en-conformer-small",
            47,
            "en",
            "model.int8.onnx",
        ),
        (
            OnnxParaformer,
            "paraformer-zh-en-int8",
            "Paraformer Bilingual",
            "paraformer-bilingual-zh-en",
            224,
            "zh en",
            "model.int8.onnx",
        ),
    ];
    entries.into_iter().map(
        |(runtime, id, name, repo, size_mb, languages, graphs)| ModelSpec {
            id: format!("onnx-{id}"),
            display_name: format!("{name} (INT8)"),
            description: format!("Sherpa ONNX · {}", languages.to_uppercase()),
            kind: ModelKind::Asr,
            quantization: Quantization::Int8,
            source: ModelSource::HuggingFace {
                repo_id: format!("csukuangfj/sherpa-onnx-{repo}"),
                revision: "main".into(),
                files: graphs
                    .split_whitespace()
                    .chain(["tokens.txt"])
                    .map(str::to_owned)
                    .collect(),
            },
            languages: languages.split_whitespace().map(str::to_owned).collect(),
            original_url: None,
            sha256: None,
            size_mb,
            vram_mb: 0,
            supports_translate_to_en: runtime == OnnxCanary,
            supports_word_timestamps: false,
            supports_streaming: false,
            params: ModelInferenceParams {
                device: ComputeDevice::Cpu,
                ..Default::default()
            },
            runtime,
            is_user_defined: false,
            is_modified: false,
            tags: vec!["sherpa-onnx".into(), "recommended".into()],
        },
    )
}

type Graphs = Vec<(&'static str, String)>;

/// The downloader stores each remote file by basename. Map filenames to a fixed
/// set of switches so a custom repository can never supply command options.
pub fn graphs(runtime: &ModelRuntime, files: &[String]) -> Result<Graphs, String> {
    use ModelRuntime::*;
    let roles: &[(&str, &str)] = match runtime {
        OnnxParakeet | OnnxZipformer => &[
            ("encoder", "encoder"),
            ("decoder", "decoder"),
            ("joiner", "joiner"),
        ],
        OnnxCanary => &[("canary-encoder", "encoder"), ("canary-decoder", "decoder")],
        OnnxMoonshine => &[
            ("moonshine-preprocessor", "preprocess"),
            ("moonshine-encoder", "encode"),
            ("moonshine-uncached-decoder", "uncached_decode"),
            ("moonshine-cached-decoder", "cached_decode"),
        ],
        OnnxSenseVoice => &[("sense-voice-model", "model")],
        OnnxNemoCtc => &[("nemo-ctc-model", "model")],
        OnnxParaformer => &[("paraformer", "model")],
        _ => return Err("Choose a Sherpa ONNX speech model template.".into()),
    };
    let names = files
        .iter()
        .filter_map(|file| Path::new(file).file_name()?.to_str());
    if !names.clone().any(|name| name == "tokens.txt") {
        return Err("Include tokens.txt from the same Sherpa ONNX model.".into());
    }
    let mut result = vec![("tokens", "tokens.txt".into())];
    for &(flag, prefix) in roles {
        let mut matches = names
            .clone()
            .filter(|name| name.starts_with(prefix) && name.ends_with(".onnx"));
        let Some(file) = matches.next() else {
            return Err(format!("Missing {prefix}*.onnx for {}.", runtime.label()));
        };
        if matches.next().is_some() {
            return Err(format!(
                "Choose just one {prefix}*.onnx file for {}.",
                runtime.label()
            ));
        }
        result.push((flag, file.to_owned()));
    }
    Ok(result)
}

/// Prefer the exact template (including quantization) when the repository
/// also offers alternate precisions. Otherwise require one unambiguous export.
pub fn repository_files(spec: &ModelSpec, available: &[String]) -> Result<Vec<String>, String> {
    if let ModelSource::HuggingFace { files, .. } = &spec.source
        && files.iter().all(|f| available.contains(f))
    {
        return Ok(files.clone());
    }
    graphs(&spec.runtime, available)?
        .into_iter()
        .map(|(_, leaf)| {
            let mut matches = available
                .iter()
                .filter(|f| f.rsplit('/').next() == Some(leaf.as_str()));
            match (matches.next(), matches.next()) {
                (Some(path), None) => Ok(path.clone()),
                _ => Err(format!("Select one {leaf} file from the repository.")),
            }
        })
        .collect()
}

pub fn local_graphs(runtime: &ModelRuntime, dir: &Path) -> Result<Graphs, String> {
    let files = std::fs::read_dir(dir)
        .map_err(|_| "Choose the folder containing the model graphs and tokens.txt.")?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect::<Vec<_>>();
    graphs(runtime, &files)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Cpu,
    Cuda12,
    Cuda13,
    CoreMl,
    DirectMl,
    OpenVino,
    SharedCpu,
    SharedGpu,
}

/// The Microsoft libraries run graphs. The Sherpa executable supplies feature
/// extraction and model-specific decoding even when its bundled ORT is unused.
pub const DECODERS: &[RuntimePackId] = &[
    RuntimePackId::SherpaCpu,
    RuntimePackId::SherpaCuda12,
    RuntimePackId::SherpaCuda13,
];

impl Provider {
    pub fn available() -> &'static [Self] {
        &[
            Self::Cpu,
            #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
            Self::Cuda12,
            #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
            Self::Cuda13,
            #[cfg(target_os = "macos")]
            Self::CoreMl,
            #[cfg(windows)]
            Self::DirectMl,
            #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
            Self::OpenVino,
            Self::SharedCpu,
            #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
            Self::SharedGpu,
        ]
    }

    pub fn pack(self) -> RuntimePackId {
        match self {
            Self::Cpu | Self::CoreMl => RuntimePackId::SherpaCpu,
            Self::Cuda12 => RuntimePackId::SherpaCuda12,
            Self::Cuda13 => RuntimePackId::SherpaCuda13,
            Self::DirectMl => RuntimePackId::SherpaDirectMl,
            Self::OpenVino => RuntimePackId::SherpaOpenVino,
            Self::SharedCpu => RuntimePackId::OnnxCpu,
            Self::SharedGpu => RuntimePackId::OnnxGpu,
        }
    }
    pub fn shared(self) -> bool {
        matches!(self, Self::SharedCpu | Self::SharedGpu)
    }

    pub fn cpu(self) -> bool {
        matches!(self, Self::Cpu | Self::SharedCpu)
    }

    pub fn label(self) -> &'static str {
        if self.shared() {
            self.pack().display_name()
        } else if self == Self::CoreMl {
            "Core ML"
        } else {
            self.pack().device_label()
        }
    }
    pub fn selected(params: &ModelInferenceParams) -> Self {
        if params
            .extra_args
            .get("onnx_runtime")
            .is_some_and(|v| v == "shared")
        {
            return match params.device {
                ComputeDevice::Cpu | ComputeDevice::Auto => Self::SharedCpu,
                _ => Self::SharedGpu,
            };
        }
        match params.device {
            ComputeDevice::CoreMl => Self::CoreMl,
            ComputeDevice::DirectMl { .. } => Self::DirectMl,
            ComputeDevice::Cuda { .. }
                if params
                    .extra_args
                    .get("cuda_major")
                    .is_some_and(|major| major == "13") =>
            {
                Self::Cuda13
            }
            ComputeDevice::Cuda { .. } => Self::Cuda12,
            ComputeDevice::Gpu if params.extra_args.contains_key("openvino") => Self::OpenVino,
            ComputeDevice::Gpu if cfg!(target_os = "macos") => Self::CoreMl,
            ComputeDevice::Gpu => Self::Cuda12,
            _ => Self::Cpu,
        }
    }
    pub fn select(self, params: &mut ModelInferenceParams) {
        params.extra_args.remove("cuda_major");
        params.extra_args.remove("openvino");
        params.extra_args.remove("onnx_runtime");
        if self.shared() {
            params
                .extra_args
                .insert("onnx_runtime".into(), "shared".into());
        }
        params.device = match self {
            Self::Cpu | Self::SharedCpu => ComputeDevice::Cpu,
            Self::SharedGpu => ComputeDevice::Gpu,
            Self::Cuda12 | Self::Cuda13 => {
                if self == Self::Cuda13 {
                    params.extra_args.insert("cuda_major".into(), "13".into());
                }
                ComputeDevice::Cuda { device_index: 0 }
            }
            Self::CoreMl => ComputeDevice::CoreMl,
            Self::DirectMl => ComputeDevice::DirectMl { device_index: 0 },
            Self::OpenVino => {
                params.extra_args.insert("openvino".into(), "GPU".into());
                ComputeDevice::Gpu
            }
        }
    }
}

/// Pick a compatible Sherpa ONNX offline ASR architecture and one graph file per role
/// from a Hugging Face repository listing (preferring INT8 when multiple precisions exist).
pub fn infer_template_and_files(
    repo_id: &str,
    available: &[String],
) -> Option<(ModelRuntime, Vec<String>)> {
    use ModelRuntime::*;
    let lower = repo_id.to_ascii_lowercase();
    if [
        "streaming",
        "kws",
        "tts",
        "punct",
        "vad",
        "diar",
        "apk",
        "libs",
        "wheels",
        "cmake",
        "speaker",
        "audio-tag",
        "funasr-nano",
        "source-models",
    ]
    .iter()
    .any(|skip| lower.contains(skip))
    {
        return None;
    }
    let runtime = if lower.contains("parakeet") && !lower.contains("ctc") {
        OnnxParakeet
    } else if lower.contains("canary") {
        OnnxCanary
    } else if lower.contains("sense-voice") {
        OnnxSenseVoice
    } else if lower.contains("moonshine") {
        OnnxMoonshine
    } else if lower.contains("zipformer") && !lower.contains("-ctc-") {
        OnnxZipformer
    } else if lower.contains("nemo-ctc") {
        OnnxNemoCtc
    } else if lower.contains("paraformer") {
        OnnxParaformer
    } else {
        return None;
    };
    let roles: &[&str] = match runtime {
        OnnxParakeet | OnnxZipformer => &["encoder", "decoder", "joiner"],
        OnnxCanary => &["encoder", "decoder"],
        OnnxMoonshine => &["preprocess", "encode", "uncached_decode", "cached_decode"],
        OnnxSenseVoice | OnnxNemoCtc | OnnxParaformer => &["model"],
        _ => return None,
    };
    let tokens = available
        .iter()
        .find(|f| !f.contains('/') && f.as_str() == "tokens.txt")?;
    let mut chosen = Vec::with_capacity(roles.len() + 1);
    for prefix in roles {
        let mut candidates: Vec<&String> = available
            .iter()
            .filter(|f| !f.contains('/') && f.starts_with(prefix) && f.ends_with(".onnx"))
            .collect();
        if candidates.is_empty() {
            return None;
        }
        candidates.sort_by_key(|name| {
            let n = name.to_ascii_lowercase();
            let tier = if n.contains(".int8.") {
                0
            } else if n.contains(".fp16.") {
                2
            } else {
                1
            };
            (tier, n)
        });
        chosen.push(candidates[0].clone());
    }
    chosen.push(tokens.clone());
    graphs(&runtime, &chosen).ok()?;
    Some((runtime, chosen))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn templates_match_decoder_inputs() {
        assert_eq!(models().count(), 8);
        for spec in models() {
            let ModelSource::HuggingFace { mut files, .. } = spec.source else {
                panic!()
            };
            assert_eq!(graphs(&spec.runtime, &files).unwrap().len(), files.len());
            files.remove(0);
            assert!(graphs(&spec.runtime, &files).is_err());
        }
    }
    #[test]
    fn metadata_picks_one_precision_and_keeps_tokens() {
        let spec = models()
            .find(|s| s.runtime == ModelRuntime::OnnxSenseVoice)
            .unwrap();
        let files = [
            "model.onnx".into(),
            "tokens.txt".into(),
            "model.int8.onnx".into(),
        ];
        assert_eq!(
            repository_files(&spec, &files).unwrap(),
            ["model.int8.onnx", "tokens.txt"]
        );
        assert_eq!(
            repository_files(&spec, &files[..2]).unwrap(),
            ["tokens.txt", "model.onnx"]
        );
        assert!(repository_files(&spec, &files[..1]).is_err());
    }
    #[test]
    fn changing_providers_resets_previous_options() {
        let mut params = ModelInferenceParams::default();
        for &provider in Provider::available().iter().rev() {
            provider.select(&mut params);
            assert_eq!(Provider::selected(&params), provider);
            assert!(RuntimePackId::all().contains(&provider.pack()));
        }
    }
}
