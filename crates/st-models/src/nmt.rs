//! Verified split encoder/decoder exports. Keep model IDs, downloads and the picker together.
use st_core::{
    ModelInferenceParams, ModelKind, ModelRuntime, ModelSource, ModelSpec, Quantization,
};

pub const NLLB: &str = "onnx-nllb-200-distilled-600m";
pub const M2M: &str = "onnx-m2m100-418m-int8";
pub const FILES: [&str; 4] = [
    "onnx/encoder_model_quantized.onnx",
    "onnx/decoder_model_quantized.onnx",
    "tokenizer.json",
    "config.json",
];

pub fn missing_file(dir: &std::path::Path) -> Option<&'static str> {
    FILES.into_iter().find(|name| {
        std::path::Path::new(name)
            .file_name()
            .is_none_or(|file| !dir.join(file).is_file())
    })
}

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub pair: Option<(&'static str, &'static str)>,
    repo: &'static str,
    pub mb: u32,
}

pub const MODELS: &[Model] = &[
    Model {
        id: NLLB,
        name: "NLLB-200 Distilled 600M",
        pair: None,
        repo: "nllb-200-distilled-600M",
        mb: 906,
    },
    Model {
        id: M2M,
        name: "M2M-100 418M",
        pair: None,
        repo: "m2m100_418M",
        mb: 635,
    },
    Model {
        id: "onnx-opus-mt-ja-en",
        name: "Opus-MT Japanese → English",
        pair: Some(("ja", "en")),
        repo: "opus-mt-ja-en",
        mb: 114,
    },
    Model {
        id: "onnx-opus-mt-en-id",
        name: "Opus-MT English → Indonesian",
        pair: Some(("en", "id")),
        repo: "opus-mt-en-id",
        mb: 107,
    },
    Model {
        id: "onnx-opus-mt-en-de",
        name: "Opus-MT English → German",
        pair: Some(("en", "de")),
        repo: "opus-mt-en-de",
        mb: 111,
    },
    Model {
        id: "onnx-opus-mt-en-fr",
        name: "Opus-MT English → French",
        pair: Some(("en", "fr")),
        repo: "opus-mt-en-fr",
        mb: 112,
    },
];

pub(crate) fn models() -> impl Iterator<Item = ModelSpec> {
    MODELS.iter().map(|m| ModelSpec {
        id: m.id.into(),
        display_name: format!("{} (ONNX INT8)", m.name),
        description: "Offline neural translation with ONNX Runtime.".into(),
        kind: ModelKind::TranslationNmt,
        runtime: ModelRuntime::OnnxNmt,
        quantization: Quantization::Int8,
        source: ModelSource::HuggingFace {
            repo_id: format!("Xenova/{}", m.repo),
            revision: "main".into(),
            files: FILES.iter().map(|f| f.to_string()).collect(),
        },
        sha256: None,
        original_url: None,
        size_mb: m.mb,
        vram_mb: 0,
        languages: m
            .pair
            .map(|(a, b)| vec![a.into(), b.into()])
            .unwrap_or_else(|| vec!["multilingual".into()]),
        supports_translate_to_en: m.pair.is_none_or(|(_, b)| b == "en"),
        supports_word_timestamps: false,
        supports_streaming: false,
        params: ModelInferenceParams::default(),
        is_user_defined: false,
        is_modified: false,
        tags: vec!["offline".into(), "translation".into()],
    })
}
