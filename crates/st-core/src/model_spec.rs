use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Category of AI model managed transparently in the Model Hub.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Asr,
    Vad,
    Alignment,
    Diarization,
    TranslationNmt,
    Tts,
}

impl ModelKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Asr => "Speech-to-Text (ASR)",
            Self::Vad => "Voice Activity Detection (VAD)",
            Self::Alignment => "Forced Alignment (WhisperX)",
            Self::Diarization => "Speaker Diarization",
            Self::TranslationNmt => "Offline Translation (NMT)",
            Self::Tts => "Text-to-Speech (TTS)",
        }
    }
}

/// Concrete inference backend. Standardized around whisper.cpp + ONNX Runtime + Cloud APIs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ModelRuntime {
    // Local whisper.cpp (GGML)
    WhisperCpp,
    /// Isolated command-line recognizers. Model weights are managed separately.
    RustAsr(RustEngine),
    // Local ONNX Runtime / sherpa-onnx multi-model family
    OnnxParakeet,
    OnnxCanary,
    OnnxMoonshine,
    OnnxSenseVoice,
    OnnxZipformerStreaming,
    OnnxSileroVad,
    OnnxWav2Vec2Align,
    OnnxPyannoteDiarize,
    OnnxSpeakerEmbedding,
    OnnxNmt,
    OnnxKokoroTts,
    OnnxPiperTts,
    // Cloud / Remote APIs (including custom OpenAI-compatible Colab / self-hosted servers)
    CloudOpenAi,
    CloudGroq,
    CloudDeepgram,
    CloudAssemblyAi,
    CloudCustomOpenAi,
    CloudEdgeTts,
    CloudElevenLabs,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum RustEngine {
    Qwen,
    QwenCandle,
    Trit,
    CandleWhisper,
    CandleVoxtral,
    Kyutai,
}

impl RustEngine {
    pub const ALL: [Self; 6] = [
        Self::Qwen,
        Self::QwenCandle,
        Self::Trit,
        Self::CandleWhisper,
        Self::CandleVoxtral,
        Self::Kyutai,
    ];
    pub fn has_source_build(self) -> bool {
        matches!(
            self,
            Self::QwenCandle | Self::CandleWhisper | Self::CandleVoxtral | Self::Kyutai
        )
    }
    pub fn family(self) -> &'static str {
        match self {
            Self::Qwen | Self::QwenCandle => "qwen",
            Self::Trit => "trit",
            Self::Kyutai => "kyutai",
            Self::CandleWhisper | Self::CandleVoxtral => "candle",
        }
    }
    pub fn binary(self) -> &'static str {
        match self {
            Self::Qwen => "qwen-asr",
            Self::QwenCandle => "st-qwen3-asr",
            Self::Trit => "trit",
            Self::CandleWhisper => "st-candle-whisper",
            Self::CandleVoxtral => "st-candle-voxtral",
            Self::Kyutai => "st-kyutai",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Qwen => "Qwen ASR CLI",
            Self::QwenCandle => "Qwen3-ASR",
            Self::Trit => "Trit",
            Self::CandleWhisper => "Candle Whisper",
            Self::CandleVoxtral => "Candle Voxtral",
            Self::Kyutai => "Kyutai STT · Moshi",
        }
    }
}

impl ModelRuntime {
    pub fn is_local(&self) -> bool {
        !matches!(
            self,
            Self::CloudOpenAi
                | Self::CloudGroq
                | Self::CloudDeepgram
                | Self::CloudAssemblyAi
                | Self::CloudCustomOpenAi
                | Self::CloudEdgeTts
                | Self::CloudElevenLabs
        )
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper.cpp (GGML)",
            Self::RustAsr(engine) => engine.label(),
            Self::OnnxParakeet => "ONNX • NVIDIA Parakeet",
            Self::OnnxCanary => "ONNX • NVIDIA Canary",
            Self::OnnxMoonshine => "ONNX • Moonshine",
            Self::OnnxSenseVoice => "ONNX • SenseVoice",
            Self::OnnxZipformerStreaming => "ONNX • Zipformer Streaming",
            Self::OnnxSileroVad => "ONNX • Silero VAD",
            Self::OnnxWav2Vec2Align => "ONNX • Wav2Vec2 Aligner",
            Self::OnnxPyannoteDiarize => "ONNX • Pyannote Diarization",
            Self::OnnxSpeakerEmbedding => "ONNX • Speaker Embedding",
            Self::OnnxNmt => "ONNX • Local NMT",
            Self::OnnxKokoroTts => "ONNX • Kokoro-82M TTS",
            Self::OnnxPiperTts => "ONNX • Piper VITS TTS",
            Self::CloudOpenAi => "Cloud • OpenAI",
            Self::CloudGroq => "Cloud • Groq",
            Self::CloudDeepgram => "Cloud • Deepgram",
            Self::CloudAssemblyAi => "Cloud • AssemblyAI",
            Self::CloudCustomOpenAi => "Remote • Custom OpenAI-Compatible",
            Self::CloudEdgeTts => "Cloud • Edge TTS",
            Self::CloudElevenLabs => "Cloud • ElevenLabs",
        }
    }
}

/// Precision / quantization tag displayed transparently to users (#97).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Quantization {
    Fp32,
    Fp16,
    Int8,
    Q8_0,
    Q5_1,
    Q5_0,
    Q4_0,
    Cloud,
    Custom(String),
}

impl Quantization {
    pub fn label(&self) -> String {
        match self {
            Self::Fp32 => "FP32".into(),
            Self::Fp16 => "FP16".into(),
            Self::Int8 => "INT8".into(),
            Self::Q8_0 => "Q8_0".into(),
            Self::Q5_1 => "Q5_1".into(),
            Self::Q5_0 => "Q5_0".into(),
            Self::Q4_0 => "Q4_0".into(),
            Self::Cloud => "Cloud".into(),
            Self::Custom(s) => s.clone(),
        }
    }
}

/// Compute accelerator preference per model or global default (#81).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ComputeDevice {
    Gpu,
    #[default]
    Auto,
    Cpu,
    Vulkan,
    Cuda {
        device_index: u32,
    },
    Metal,
    DirectMl {
        device_index: u32,
    },
    CoreMl,
}

impl ComputeDevice {
    pub fn label(&self) -> String {
        match self {
            Self::Auto => "Auto (Best GPU → CPU)".into(),
            Self::Cpu => "CPU Only".into(),
            Self::Gpu => "GPU".into(),
            Self::Vulkan => "Vulkan GPU".into(),
            Self::Cuda { device_index } => format!("CUDA GPU #{device_index}"),
            Self::Metal => "Apple Metal".into(),
            Self::DirectMl { device_index } => format!("DirectML GPU #{device_index}"),
            Self::CoreMl => "Apple CoreML".into(),
        }
    }
}

/// Where a model's weights or remote API endpoint come from — fully editable by the user.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ModelSource {
    /// Download directly from Hugging Face Hub (supports mirrors!).
    HuggingFace {
        repo_id: String,
        revision: String,
        files: Vec<String>,
    },
    /// Download from any arbitrary direct HTTP/HTTPS URL.
    DirectUrl { url: String, filename: String },
    /// User-imported local weights file or folder on disk.
    LocalPath { path: String },
    /// Cloud / self-hosted API endpoint (supports custom Colab / vLLM / WhisperX servers).
    CloudApi {
        base_url: String,
        remote_model_name: String,
        /// Env var name or keychain/settings key reference (never forces plaintext in exports).
        api_key_setting: String,
    },
}

/// Transparent, user-modifiable inference parameters attached to every model (overridable per Profile).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelInferenceParams {
    #[serde(default)]
    pub device: ComputeDevice,
    /// `0` means auto-detect optimal thread count.
    #[serde(default)]
    pub cpu_threads: u32,
    #[serde(default = "default_beam_size")]
    pub beam_size: u32,
    #[serde(default = "default_best_of")]
    pub best_of: u32,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_no_speech_threshold")]
    pub no_speech_threshold: f32,
    #[serde(default = "default_compression_ratio")]
    pub compression_ratio_threshold: f32,
    #[serde(default = "default_logprob_threshold")]
    pub logprob_threshold: f32,
    #[serde(default)]
    pub initial_prompt: Option<String>,
    #[serde(default = "default_true")]
    pub condition_on_previous_text: bool,
    #[serde(default = "default_true")]
    pub suppress_blank: bool,
    #[serde(default = "default_true")]
    pub word_timestamps: bool,
    #[serde(default = "default_true")]
    pub fp16: bool,
    /// Open-ended key/value extra runtime arguments exposed transparently in the UI.
    #[serde(default)]
    pub extra_args: BTreeMap<String, String>,
}

fn default_beam_size() -> u32 {
    3
}
fn default_best_of() -> u32 {
    3
}
fn default_temperature() -> f32 {
    0.0
}
fn default_no_speech_threshold() -> f32 {
    0.65
}
fn default_compression_ratio() -> f32 {
    2.4
}
fn default_logprob_threshold() -> f32 {
    -1.0
}
fn default_true() -> bool {
    true
}

impl Default for ModelInferenceParams {
    fn default() -> Self {
        Self {
            device: ComputeDevice::Auto,
            cpu_threads: 0,
            beam_size: default_beam_size(),
            best_of: default_best_of(),
            temperature: default_temperature(),
            no_speech_threshold: default_no_speech_threshold(),
            compression_ratio_threshold: default_compression_ratio(),
            logprob_threshold: default_logprob_threshold(),
            initial_prompt: None,
            condition_on_previous_text: true,
            suppress_blank: true,
            word_timestamps: true,
            fp16: true,
            extra_args: BTreeMap::new(),
        }
    }
}

/// Complete, human-readable, user-modifiable model definition.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelSpec {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub kind: ModelKind,
    pub runtime: ModelRuntime,
    pub quantization: Quantization,
    pub source: ModelSource,
    /// Original user-provided URL (HuggingFace blob/repo URL, GitHub URL, or direct link).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_url: Option<String>,
    /// Optional SHA-256 checksum for download integrity verification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Approximate download footprint in MiB (`0` for Cloud APIs).
    #[serde(default)]
    pub size_mb: u32,
    /// Estimated VRAM/RAM footprint in MiB (`0` for Cloud APIs).
    #[serde(default)]
    pub vram_mb: u32,
    /// Supported language tags (e.g. `["multilingual"]` or `["en"]` or `["zh","en","ja","ko","yue"]`).
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub supports_translate_to_en: bool,
    #[serde(default)]
    pub supports_word_timestamps: bool,
    #[serde(default)]
    pub supports_streaming: bool,
    #[serde(default)]
    pub params: ModelInferenceParams,
    /// Marks models added by the user (vs curated built-ins).
    #[serde(default)]
    pub is_user_defined: bool,
    /// Marks built-in models whose settings/source were customized by the user.
    #[serde(default)]
    pub is_modified: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl ModelSpec {
    pub fn is_local(&self) -> bool {
        self.runtime.is_local()
    }

    /// Returns the human-navigable source URL for this model: prefers the saved `original_url`,
    /// otherwise derives a HuggingFace / direct / API URL directly from `self.source`.
    pub fn source_web_url(&self) -> Option<String> {
        if let Some(orig) = self
            .original_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(orig.to_string());
        }
        match &self.source {
            ModelSource::HuggingFace {
                repo_id,
                revision,
                files,
            } => {
                let repo = repo_id.trim().trim_matches('/');
                if repo.is_empty() {
                    return None;
                }
                let rev = if revision.trim().is_empty() {
                    "main"
                } else {
                    revision.trim()
                };
                if files.len() == 1 && !files[0].trim().is_empty() {
                    Some(format!(
                        "https://huggingface.co/{repo}/blob/{rev}/{}",
                        files[0].trim_start_matches('/')
                    ))
                } else {
                    Some(format!("https://huggingface.co/{repo}"))
                }
            }
            ModelSource::DirectUrl { url, .. } => {
                let u = url.trim();
                if u.is_empty() {
                    None
                } else {
                    Some(u.to_string())
                }
            }
            ModelSource::CloudApi { base_url, .. } => {
                let u = base_url.trim();
                if u.is_empty() {
                    None
                } else {
                    Some(u.to_string())
                }
            }
            ModelSource::LocalPath { .. } => None,
        }
    }

    /// Relative folder or filename under the configured `models_dir`.
    pub fn storage_subdir(&self) -> String {
        let kind_dir = match self.kind {
            ModelKind::Asr => "asr",
            ModelKind::Vad => "vad",
            ModelKind::Alignment => "alignment",
            ModelKind::Diarization => "diarization",
            ModelKind::TranslationNmt => "nmt",
            ModelKind::Tts => "tts",
        };
        format!("{kind_dir}/{}", sanitize_id(&self.id))
    }
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
