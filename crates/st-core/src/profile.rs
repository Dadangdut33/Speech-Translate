use crate::config::TranslatorKind;
use crate::model_spec::{ComputeDevice, ModelInferenceParams};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("Profile '{0}' not found")]
    NotFound(String),
    #[error("Profile '{0}' already exists")]
    AlreadyExists(String),
    #[error("Cannot delete the last remaining profile")]
    CannotDeleteLast,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Which ASR backend family an ASR profile belongs to (maps to Settings -> STT / ASR tabs).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AsrBackendTab {
    WhisperCpp,
    OnnxLocal,
    #[serde(alias = "rust_local")]
    Qwen,
    Candle,
    Kyutai,
    Trit,
    CloudOpenAi,
}

impl AsrBackendTab {
    pub const SPEECH_ENGINES: [Self; 4] = [Self::Qwen, Self::Candle, Self::Kyutai, Self::Trit];

    pub fn engine(self) -> Option<crate::RustEngine> {
        use crate::RustEngine::*;
        match self {
            Self::Qwen => Some(QwenCandle),
            Self::Candle => Some(CandleWhisper),
            Self::Kyutai => Some(Kyutai),
            Self::Trit => Some(Trit),
            _ => None,
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper-small-q5_1",
            Self::OnnxLocal => "onnx-parakeet-tdt-0.6b-v2-int8",
            Self::CloudOpenAi => "cloud-custom-openai",
            Self::Qwen => "candle-qwen-06",
            Self::Candle => "candle-whisper",
            Self::Kyutai => "kyutai-1b",
            Self::Trit => "trit-moonshine",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper.cpp",
            Self::Qwen => "Qwen3-ASR",
            Self::Kyutai => "Kyutai",
            Self::Trit => "Trit",
            Self::Candle => "Candle",
            Self::OnnxLocal => "ONNX (Parakeet / SenseVoice / Moonshine)",
            Self::CloudOpenAi => "Cloud / OpenAI-Compatible",
        }
    }

    pub fn short_tag(&self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper.cpp",
            Self::Qwen => "Qwen3-ASR",
            Self::Kyutai => "Kyutai",
            Self::Trit => "Trit",
            Self::Candle => "Candle",
            Self::OnnxLocal => "ONNX",
            Self::CloudOpenAi => "Cloud",
        }
    }
}

/// Per-ASR-profile audio preprocessing & voice gating settings.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VoicePreprocessingPreset {
    Balanced,
    NoisyRoom,
    QuietStudio,
    MediaLoopback,
    Raw,
}

impl VoicePreprocessingPreset {
    pub fn all() -> &'static [Self] {
        &[
            Self::Balanced,
            Self::NoisyRoom,
            Self::QuietStudio,
            Self::MediaLoopback,
            Self::Raw,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::NoisyRoom => "Noisy Room",
            Self::QuietStudio => "Quiet Studio",
            Self::MediaLoopback => "Media / Calls",
            Self::Raw => "Raw (Off)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VoicePreprocessingConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub noise_suppression_enabled: bool,
    #[serde(default = "default_ns_strength")]
    pub noise_suppression_strength: f32,
    #[serde(default = "default_true")]
    pub high_pass_enabled: bool,
    #[serde(default = "default_hp_hz")]
    pub high_pass_hz: f32,
    #[serde(default = "default_voice_thresh_db")]
    pub voice_threshold_db: f32,
    #[serde(default = "default_vad_prob")]
    pub vad_threshold: f32,
    #[serde(default = "default_true")]
    pub auto_gain_enabled: bool,
    #[serde(default)]
    pub input_gain_db: f32,
    #[serde(default = "default_target_rms_db")]
    pub target_rms_db: f32,
    #[serde(default = "default_min_speech_ms")]
    pub min_speech_ms: u32,
    #[serde(default = "default_min_silence_ms")]
    pub min_silence_ms: u32,
    #[serde(default = "default_max_seg_secs")]
    pub max_segment_secs: u32,
}

fn default_ns_strength() -> f32 {
    0.45
}
fn default_hp_hz() -> f32 {
    85.0
}
fn default_voice_thresh_db() -> f32 {
    -42.0
}
fn default_vad_prob() -> f32 {
    0.55
}
fn default_target_rms_db() -> f32 {
    -20.0
}
fn default_min_speech_ms() -> u32 {
    250
}
fn default_min_silence_ms() -> u32 {
    380
}
fn default_max_seg_secs() -> u32 {
    6
}

impl Default for VoicePreprocessingConfig {
    fn default() -> Self {
        Self::from_preset(VoicePreprocessingPreset::Balanced)
    }
}

impl VoicePreprocessingConfig {
    pub fn from_preset(preset: VoicePreprocessingPreset) -> Self {
        match preset {
            VoicePreprocessingPreset::Balanced => Self {
                enabled: true,
                noise_suppression_enabled: true,
                noise_suppression_strength: 0.45,
                high_pass_enabled: true,
                high_pass_hz: 85.0,
                voice_threshold_db: -42.0,
                vad_threshold: 0.55,
                auto_gain_enabled: true,
                input_gain_db: 0.0,
                target_rms_db: -20.0,
                min_speech_ms: 250,
                min_silence_ms: 380,
                max_segment_secs: 6,
            },
            VoicePreprocessingPreset::NoisyRoom => Self {
                enabled: true,
                noise_suppression_enabled: true,
                noise_suppression_strength: 0.80,
                high_pass_enabled: true,
                high_pass_hz: 120.0,
                voice_threshold_db: -34.0,
                vad_threshold: 0.65,
                auto_gain_enabled: true,
                input_gain_db: 2.0,
                target_rms_db: -18.0,
                min_speech_ms: 280,
                min_silence_ms: 400,
                max_segment_secs: 5,
            },
            VoicePreprocessingPreset::QuietStudio => Self {
                enabled: true,
                noise_suppression_enabled: false,
                noise_suppression_strength: 0.20,
                high_pass_enabled: true,
                high_pass_hz: 70.0,
                voice_threshold_db: -48.0,
                vad_threshold: 0.45,
                auto_gain_enabled: true,
                input_gain_db: 0.0,
                target_rms_db: -20.0,
                min_speech_ms: 220,
                min_silence_ms: 360,
                max_segment_secs: 6,
            },
            VoicePreprocessingPreset::MediaLoopback => Self {
                enabled: true,
                noise_suppression_enabled: true,
                noise_suppression_strength: 0.25,
                high_pass_enabled: true,
                high_pass_hz: 60.0,
                voice_threshold_db: -45.0,
                vad_threshold: 0.50,
                auto_gain_enabled: true,
                input_gain_db: 0.0,
                target_rms_db: -19.0,
                min_speech_ms: 240,
                min_silence_ms: 340,
                max_segment_secs: 5,
            },
            VoicePreprocessingPreset::Raw => Self {
                enabled: false,
                noise_suppression_enabled: false,
                noise_suppression_strength: 0.0,
                high_pass_enabled: false,
                high_pass_hz: 80.0,
                voice_threshold_db: -46.0,
                vad_threshold: 0.50,
                auto_gain_enabled: false,
                input_gain_db: 0.0,
                target_rms_db: -20.0,
                min_speech_ms: 250,
                min_silence_ms: 400,
                max_segment_secs: 6,
            },
        }
    }

    pub fn to_live_vad_config(&self, enabled: bool) -> crate::config::VadConfig {
        crate::config::VadConfig {
            enabled,
            threshold: self.vad_threshold.clamp(0.15, 0.95),
            min_speech_ms: self.min_speech_ms.clamp(80, 1500),
            min_silence_ms: self.min_silence_ms.clamp(150, 1500),
            max_segment_secs: self.max_segment_secs.clamp(2, 30),
            energy_gate_db: self.voice_threshold_db.clamp(-70.0, -10.0),
        }
    }
}

/// A user-configurable ASR engine profile — each entry appears directly in the main window's
/// ASR Engine ComboBox (e.g. `[whisper.cpp · GPU] Large-v3-Turbo (Q5_0)`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AsrEngineProfile {
    pub id: String,
    pub name: String,
    pub backend: AsrBackendTab,
    /// Model ID in the transparent `ModelRegistry` (or custom local/HF/API model).
    pub model_id: String,
    /// Optional custom API base URL (for Cloud / Colab / self-hosted WhisperX servers #79).
    #[serde(default)]
    pub base_url: String,
    /// Optional API key (or references Settings key when empty).
    #[serde(default)]
    pub api_key: String,
    /// Remote model identifier for Cloud APIs (e.g. `whisper-large-v3-turbo`).
    #[serde(default)]
    pub remote_model: String,
    #[serde(default)]
    pub params: ModelInferenceParams,
    #[serde(default)]
    pub enable_vad: bool,
    #[serde(default)]
    pub enable_forced_alignment: bool,
    #[serde(default)]
    pub enable_diarization: bool,
    #[serde(default)]
    pub preprocessing: VoicePreprocessingConfig,
    /// Multi-select list of Hallucination Filter Pack IDs applied to this ASR profile.
    #[serde(default = "default_hallucination_pack_ids")]
    pub hallucination_pack_ids: Vec<String>,
    /// For Cloud / OpenAI-Compatible endpoints: true ONLY after "Test connection" succeeds.
    #[serde(default)]
    pub verified: bool,
}

fn default_hallucination_pack_ids() -> Vec<String> {
    vec!["base-filter".into()]
}

impl AsrEngineProfile {
    /// Formatted label shown in the main window's ASR ComboBox (matching `[PaddleOCR · GPU] PP-OCRv6`).
    pub fn dropdown_label(&self) -> String {
        let dev = match self.params.device {
            ComputeDevice::Cpu => "CPU",
            ComputeDevice::Auto if self.backend == AsrBackendTab::WhisperCpp => "GPU",
            ComputeDevice::Auto if self.backend != AsrBackendTab::CloudOpenAi => "Auto",
            ComputeDevice::Gpu
            | ComputeDevice::Auto
            | ComputeDevice::Vulkan
            | ComputeDevice::Cuda { .. }
            | ComputeDevice::Metal
            | ComputeDevice::DirectMl { .. }
            | ComputeDevice::CoreMl => {
                if self.backend == AsrBackendTab::CloudOpenAi {
                    "API"
                } else {
                    "GPU"
                }
            }
        };
        if self.backend.engine().is_some() {
            let model = match self.model_id.as_str() {
                "candle-qwen-06" => "0.6B",
                "candle-qwen-17" => "1.7B",
                "qwen-06" => "CLI 0.6B",
                "qwen-17" => "CLI 1.7B",
                "kyutai-1b" => "STT 1B",
                "kyutai-26b" => "STT 2.6B",
                "trit-whisper" | "candle-whisper" => "Whisper Tiny",
                "trit-moonshine" => "Moonshine Tiny",
                "trit-canary" => "Canary 1B v2",
                "trit-parakeet" => "Parakeet Redux",
                "trit-qwen-06" => "Qwen3-ASR 0.6B",
                id => id
                    .strip_prefix("trit-")
                    .or_else(|| id.strip_prefix("candle-"))
                    .unwrap_or(id),
            };
            if self.name == self.backend.label() {
                return format!("[{} · {dev}] {model}", self.name);
            }
            return format!(
                "[{} · {dev}] {} · {model}",
                self.backend.short_tag(),
                self.name
            );
        }
        format!("[{} · {}] {}", self.backend.short_tag(), dev, self.name)
    }
}

/// Which Translation tab owns a translator profile (mirrors Screen Translate's Translation tabs).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum TranslatorTab {
    WebTranslators,
    OfflineOnnxNmt,
    LibreTranslate,
    OpenRouter,
    OpenAiCompatible,
    DeepL,
}

impl TranslatorTab {
    pub fn label(&self) -> &'static str {
        match self {
            Self::WebTranslators => "Web Translators",
            Self::OfflineOnnxNmt => "Offline NMT",
            Self::LibreTranslate => "LibreTranslate",
            Self::OpenRouter => "OpenRouter",
            Self::OpenAiCompatible => "OpenAI-compatible",
            Self::DeepL => "DeepL",
        }
    }
}

/// A user-configurable Translator engine profile — every profile created under DeepL, OpenRouter,
/// OpenAI-compatible, LibreTranslate, Web Translators, or Offline NMT appears as its own entry
/// in the main window's Translator ComboBox!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TranslatorProfile {
    pub id: String,
    pub name: String,
    pub tab: TranslatorTab,
    pub kind: TranslatorKind,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u32,
    #[serde(default)]
    pub system_template: String,
    #[serde(default)]
    pub user_template: String,
    #[serde(default)]
    pub include_in_pool: bool,
    #[serde(default)]
    pub debug_logging: bool,
}

fn default_timeout() -> u32 {
    30
}

impl TranslatorProfile {
    pub fn dropdown_label(&self) -> String {
        match self.tab {
            TranslatorTab::WebTranslators => self.name.clone(),
            TranslatorTab::DeepL => format!("DeepL · {}", self.name),
            TranslatorTab::OpenRouter => format!("OpenRouter · {}", self.name),
            TranslatorTab::OpenAiCompatible => format!("OpenAI · {}", self.name),
            TranslatorTab::LibreTranslate => format!("LibreTranslate · {}", self.name),
            TranslatorTab::OfflineOnnxNmt => format!("Offline NMT · {}", self.name),
        }
    }
}

/// A user-configurable TTS / Speech-to-Speech profile (#65).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TtsProfile {
    pub id: String,
    pub name: String,
    pub model_id: String,
    pub voice: String,
    pub speed: f32,
    #[serde(default)]
    pub api_key: String,
}

/// Backward-compatible legacy alias kept for `st-core` exports while exposing full per-engine profiles.
pub type Profile = AsrEngineProfile;

/// Persistent store of per-engine ASR, Translator, and TTS profiles stored in `profiles.json`.
/// Every profile created in Settings automatically populates the main window's ComboBoxes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileStore {
    pub active_asr_profile_id: String,
    pub active_translator_profile_id: String,
    pub active_tts_profile_id: String,
    pub asr_profiles: Vec<AsrEngineProfile>,
    pub translator_profiles: Vec<TranslatorProfile>,
    pub tts_profiles: Vec<TtsProfile>,
    /// Multi-account DeepL pool mode (`"single"`, `"chain"`, `"random"`).
    #[serde(default = "default_pool_mode")]
    pub deepl_pool_mode: String,
    #[serde(default = "default_true")]
    pub deepl_auto_switch: bool,
}

fn default_pool_mode() -> String {
    "single".into()
}
fn default_true() -> bool {
    true
}

impl Default for ProfileStore {
    fn default() -> Self {
        let asr_profiles = vec![
            AsrEngineProfile {
                id: "whisper-small-gpu".into(),
                name: "Whisper Small (Q5_1)".into(),
                backend: AsrBackendTab::WhisperCpp,
                model_id: "whisper-small-q5_1".into(),
                base_url: String::new(),
                api_key: String::new(),
                remote_model: String::new(),
                params: ModelInferenceParams {
                    device: ComputeDevice::Gpu,
                    ..Default::default()
                },
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: default_hallucination_pack_ids(),
                verified: false,
            },
            AsrEngineProfile {
                id: "whisper-turbo-gpu".into(),
                name: "Whisper Large-v3-Turbo (Q5_0)".into(),
                backend: AsrBackendTab::WhisperCpp,
                model_id: "whisper-large-v3-turbo-q5_0".into(),
                base_url: String::new(),
                api_key: String::new(),
                remote_model: String::new(),
                params: ModelInferenceParams {
                    device: ComputeDevice::Gpu,
                    ..Default::default()
                },
                enable_vad: true,
                enable_forced_alignment: true,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: default_hallucination_pack_ids(),
                verified: false,
            },
            AsrEngineProfile {
                id: "whisper-distil-en".into(),
                name: "Distil-Whisper Large-v3 (Q5_0)".into(),
                backend: AsrBackendTab::WhisperCpp,
                model_id: "whisper-distil-large-v3-q5_0".into(),
                base_url: String::new(),
                api_key: String::new(),
                remote_model: String::new(),
                params: ModelInferenceParams {
                    device: ComputeDevice::Gpu,
                    ..Default::default()
                },
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: default_hallucination_pack_ids(),
                verified: false,
            },
            AsrEngineProfile {
                id: "onnx-parakeet-v2".into(),
                name: "NVIDIA Parakeet TDT 0.6B".into(),
                backend: AsrBackendTab::OnnxLocal,
                model_id: "onnx-parakeet-tdt-0.6b-v2-int8".into(),
                base_url: String::new(),
                api_key: String::new(),
                remote_model: String::new(),
                params: ModelInferenceParams::default(),
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: vec!["base-filter".into()],
                verified: false,
            },
            AsrEngineProfile {
                id: "onnx-sensevoice".into(),
                name: "SenseVoice Small (CJK+EN)".into(),
                backend: AsrBackendTab::OnnxLocal,
                model_id: "onnx-sensevoice-small-int8".into(),
                base_url: String::new(),
                api_key: String::new(),
                remote_model: String::new(),
                params: ModelInferenceParams::default(),
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: vec!["base-filter".into()],
                verified: false,
            },
            AsrEngineProfile {
                id: "cloud-openai-compat".into(),
                name: "OpenAI-Compatible Server (Local / Custom)".into(),
                backend: AsrBackendTab::CloudOpenAi,
                model_id: "cloud-custom-openai-whisper".into(),
                base_url: "http://127.0.0.1:8000/v1".into(),
                api_key: String::new(),
                remote_model: "whisper-1".into(),
                params: ModelInferenceParams::default(),
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: default_hallucination_pack_ids(),
                verified: false,
            },
        ];

        let default_sys = "You are a precise subtitle translation engine.\nTranslate from {{source_language}} to {{target_language}}.\nReturn only the translated text.";
        let translator_profiles = vec![
            TranslatorProfile {
                id: "web-google".into(),
                name: "Google Translate (Free)".into(),
                tab: TranslatorTab::WebTranslators,
                kind: TranslatorKind::WebFree {
                    provider: "google".into(),
                },
                base_url: "https://translate.googleapis.com".into(),
                api_key: String::new(),
                model: "google".into(),
                timeout_secs: 15,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "web-bing".into(),
                name: "Bing / Microsoft (Free)".into(),
                tab: TranslatorTab::WebTranslators,
                kind: TranslatorKind::WebFree {
                    provider: "bing".into(),
                },
                base_url: "https://www.bing.com/translator".into(),
                api_key: String::new(),
                model: "bing".into(),
                timeout_secs: 15,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "web-deepl-free".into(),
                name: "DeepL Web (Free · No Key)".into(),
                tab: TranslatorTab::WebTranslators,
                kind: TranslatorKind::WebFree {
                    provider: "deepl_web".into(),
                },
                base_url: "https://www2.deepl.com/jsonrpc".into(),
                api_key: String::new(),
                model: "deepl_web".into(),
                timeout_secs: 15,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "web-lingva".into(),
                name: "Lingva (Free · Privacy)".into(),
                tab: TranslatorTab::WebTranslators,
                kind: TranslatorKind::WebFree {
                    provider: "lingva".into(),
                },
                base_url: "https://lingva.ml".into(),
                api_key: String::new(),
                model: "lingva".into(),
                timeout_secs: 15,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "web-yandex".into(),
                name: "Yandex Translate (Free)".into(),
                tab: TranslatorTab::WebTranslators,
                kind: TranslatorKind::WebFree {
                    provider: "yandex_web".into(),
                },
                base_url: "https://translate.yandex.net".into(),
                api_key: String::new(),
                model: "yandex_web".into(),
                timeout_secs: 15,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "web-mymemory".into(),
                name: "MyMemory (Free)".into(),
                tab: TranslatorTab::WebTranslators,
                kind: TranslatorKind::WebFree {
                    provider: "mymemory".into(),
                },
                base_url: "https://api.mymemory.translated.net".into(),
                api_key: String::new(),
                model: "mymemory".into(),
                timeout_secs: 15,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "deepl-default".into(),
                name: "Official (Default)".into(),
                tab: TranslatorTab::DeepL,
                kind: TranslatorKind::DeepL,
                base_url: "https://api-free.deepl.com/v2/translate".into(),
                api_key: String::new(),
                model: String::new(),
                timeout_secs: 20,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: true,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "openrouter-free".into(),
                name: "openrouter/free".into(),
                tab: TranslatorTab::OpenRouter,
                kind: TranslatorKind::LlmOpenAiCompat,
                base_url: "https://openrouter.ai/api/v1".into(),
                api_key: String::new(),
                model: "openrouter/free".into(),
                timeout_secs: 60,
                system_template: default_sys.into(),
                user_template: "{{text}}".into(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "openai-gpt4o-mini".into(),
                name: "gpt-4o-mini / Ollama".into(),
                tab: TranslatorTab::OpenAiCompatible,
                kind: TranslatorKind::LlmOpenAiCompat,
                base_url: "https://api.openai.com/v1".into(),
                api_key: String::new(),
                model: "gpt-4o-mini".into(),
                timeout_secs: 45,
                system_template: default_sys.into(),
                user_template: "{{text}}".into(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "libre-local".into(),
                name: "Local Server".into(),
                tab: TranslatorTab::LibreTranslate,
                kind: TranslatorKind::LibreTranslate,
                base_url: "http://localhost:5000".into(),
                api_key: String::new(),
                model: String::new(),
                timeout_secs: 15,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "nmt-nllb-600m".into(),
                name: "NLLB-200 Distilled 600M".into(),
                tab: TranslatorTab::OfflineOnnxNmt,
                kind: TranslatorKind::LocalOnnxNmt,
                base_url: String::new(),
                api_key: String::new(),
                model: "onnx-nllb-200-distilled-600m".into(),
                timeout_secs: 30,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
        ];

        let tts_profiles = vec![
            TtsProfile {
                id: "tts-system".into(),
                name: "System OS Neural/SAPI Voice".into(),
                model_id: "kokoro-82m-onnx".into(),
                voice: "default".into(),
                speed: 1.0,
                api_key: String::new(),
            },
            TtsProfile {
                id: "tts-kokoro".into(),
                name: "Kokoro-82M (Local ONNX)".into(),
                model_id: "kokoro-82m-onnx".into(),
                voice: "af_heart".into(),
                speed: 1.0,
                api_key: String::new(),
            },
            TtsProfile {
                id: "tts-openai".into(),
                name: "OpenAI gpt-4o-mini-tts".into(),
                model_id: "cloud-openai-gpt4o-transcribe".into(),
                voice: "alloy".into(),
                speed: 1.0,
                api_key: String::new(),
            },
        ];

        let mut asr_profiles = asr_profiles;
        for tab in AsrBackendTab::SPEECH_ENGINES {
            let mut profile = asr_profiles[0].clone();
            profile.id = format!("local-{}", tab.short_tag().to_ascii_lowercase());
            profile.name = tab.label().into();
            profile.model_id = tab.default_model().into();
            profile.params.device = ComputeDevice::Cpu;
            profile.backend = tab;
            asr_profiles.push(profile);
        }
        Self {
            active_asr_profile_id: asr_profiles[0].id.clone(),
            active_translator_profile_id: translator_profiles[0].id.clone(),
            active_tts_profile_id: tts_profiles[0].id.clone(),
            asr_profiles,
            translator_profiles,
            tts_profiles,
            deepl_pool_mode: default_pool_mode(),
            deepl_auto_switch: true,
        }
    }
}

impl ProfileStore {
    pub fn load_or_create(path: &Path) -> Self {
        if path.exists() {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(mut store) = serde_json::from_str::<ProfileStore>(&raw) {
                    if store.asr_profiles.is_empty() || store.translator_profiles.is_empty() {
                        store = Self::default();
                    }
                    if !store
                        .asr_profiles
                        .iter()
                        .any(|p| p.id == store.active_asr_profile_id)
                    {
                        store.active_asr_profile_id = store.asr_profiles[0].id.clone();
                    }
                    if !store
                        .translator_profiles
                        .iter()
                        .any(|p| p.id == store.active_translator_profile_id)
                    {
                        store.active_translator_profile_id =
                            store.translator_profiles[0].id.clone();
                    }
                    if store.tts_profiles.is_empty() {
                        store.tts_profiles = Self::default().tts_profiles;
                        store.active_tts_profile_id = store.tts_profiles[0].id.clone();
                    }
                    // Older profiles shared one tab. Keep IDs, parameters and custom names.
                    for p in &mut store.asr_profiles {
                        if p.backend == AsrBackendTab::WhisperCpp
                            && matches!(p.params.device, ComputeDevice::Auto)
                        {
                            p.params.device = ComputeDevice::Gpu;
                        }
                        // Legacy automatic selection allowed CPU fallback on the standard packs.
                        if p.backend.engine().is_some()
                            && matches!(p.params.device, ComputeDevice::Auto)
                        {
                            p.params.device = ComputeDevice::Cpu;
                        }
                        if p.backend == AsrBackendTab::Qwen {
                            p.backend = match p.model_id.as_str() {
                                "candle-whisper" => AsrBackendTab::Candle,
                                "kyutai-1b" => AsrBackendTab::Kyutai,
                                id if id.starts_with("trit-") => AsrBackendTab::Trit,
                                _ => AsrBackendTab::Qwen,
                            };
                            if p.id == "rust-local" && p.name == "Rust ASR" {
                                p.name = p.backend.label().into();
                                #[cfg(windows)]
                                if p.model_id == "qwen-06" {
                                    p.model_id = p.backend.default_model().into();
                                }
                            }
                        }
                    }
                    for profile in Self::default().asr_profiles {
                        if profile.backend.engine().is_some()
                            && !store
                                .asr_profiles
                                .iter()
                                .any(|p| p.backend == profile.backend || p.id == profile.id)
                        {
                            store.asr_profiles.push(profile);
                        }
                    }
                    return store;
                }
            }
        }
        let store = Self::default();
        let _ = store.save(path);
        store
    }

    pub fn save(&self, path: &Path) -> Result<(), ProfileError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn active_asr(&self) -> &AsrEngineProfile {
        self.asr_profiles
            .iter()
            .find(|p| p.id == self.active_asr_profile_id)
            .unwrap_or(&self.asr_profiles[0])
    }

    pub fn active_asr_mut(&mut self) -> &mut AsrEngineProfile {
        let idx = self
            .asr_profiles
            .iter()
            .position(|p| p.id == self.active_asr_profile_id)
            .unwrap_or(0);
        &mut self.asr_profiles[idx]
    }

    pub fn set_active_asr(&mut self, id: &str) -> Result<&AsrEngineProfile, ProfileError> {
        if !self.asr_profiles.iter().any(|p| p.id == id) {
            return Err(ProfileError::NotFound(id.to_string()));
        }
        self.active_asr_profile_id = id.to_string();
        Ok(self.active_asr())
    }

    pub fn active_translator(&self) -> &TranslatorProfile {
        self.translator_profiles
            .iter()
            .find(|p| p.id == self.active_translator_profile_id)
            .unwrap_or(&self.translator_profiles[0])
    }

    pub fn active_translator_mut(&mut self) -> &mut TranslatorProfile {
        let idx = self
            .translator_profiles
            .iter()
            .position(|p| p.id == self.active_translator_profile_id)
            .unwrap_or(0);
        &mut self.translator_profiles[idx]
    }

    pub fn set_active_translator(&mut self, id: &str) -> Result<&TranslatorProfile, ProfileError> {
        if !self.translator_profiles.iter().any(|p| p.id == id) {
            return Err(ProfileError::NotFound(id.to_string()));
        }
        self.active_translator_profile_id = id.to_string();
        Ok(self.active_translator())
    }

    pub fn active_tts(&self) -> &TtsProfile {
        self.tts_profiles
            .iter()
            .find(|p| p.id == self.active_tts_profile_id)
            .unwrap_or(&self.tts_profiles[0])
    }

    pub fn add_asr_profile(&mut self, profile: AsrEngineProfile) {
        self.active_asr_profile_id = profile.id.clone();
        self.asr_profiles.push(profile);
    }

    pub fn duplicate_asr_profile(
        &mut self,
        source_id: &str,
    ) -> Result<AsrEngineProfile, ProfileError> {
        let mut copy = self
            .asr_profiles
            .iter()
            .find(|p| p.id == source_id)
            .ok_or_else(|| ProfileError::NotFound(source_id.to_string()))?
            .clone();
        let n = self.asr_profiles.len() + 1;
        copy.id = format!("{}-copy-{n}", copy.id);
        copy.name = format!("{} (Copy)", copy.name);
        self.asr_profiles.push(copy.clone());
        Ok(copy)
    }

    pub fn delete_asr_profile(&mut self, id: &str) -> Result<(), ProfileError> {
        if self.asr_profiles.len() <= 1 {
            return Err(ProfileError::CannotDeleteLast);
        }
        let pos = self
            .asr_profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| ProfileError::NotFound(id.to_string()))?;
        self.asr_profiles.remove(pos);
        if self.active_asr_profile_id == id {
            self.active_asr_profile_id = self.asr_profiles[0].id.clone();
        }
        Ok(())
    }

    pub fn add_translator_profile(&mut self, profile: TranslatorProfile) {
        self.active_translator_profile_id = profile.id.clone();
        self.translator_profiles.push(profile);
    }

    pub fn duplicate_translator_profile(
        &mut self,
        source_id: &str,
    ) -> Result<TranslatorProfile, ProfileError> {
        let mut copy = self
            .translator_profiles
            .iter()
            .find(|p| p.id == source_id)
            .ok_or_else(|| ProfileError::NotFound(source_id.to_string()))?
            .clone();
        let n = self.translator_profiles.len() + 1;
        copy.id = format!("{}-copy-{n}", copy.id);
        copy.name = format!("{} (Copy)", copy.name);
        self.translator_profiles.push(copy.clone());
        Ok(copy)
    }

    pub fn delete_translator_profile(&mut self, id: &str) -> Result<(), ProfileError> {
        if self.translator_profiles.len() <= 1 {
            return Err(ProfileError::CannotDeleteLast);
        }
        let pos = self
            .translator_profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| ProfileError::NotFound(id.to_string()))?;
        self.translator_profiles.remove(pos);
        if self.active_translator_profile_id == id {
            self.active_translator_profile_id = self.translator_profiles[0].id.clone();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_whisper_auto_prefers_gpu_and_explicit_cpu_survives_reload() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = root.join("profiles.json");
        let mut store = ProfileStore::default();
        let mut whisper = store
            .asr_profiles
            .iter_mut()
            .filter(|p| p.backend == AsrBackendTab::WhisperCpp);
        whisper.next().unwrap().params.device = ComputeDevice::Auto;
        whisper.next().unwrap().params.device = ComputeDevice::Cpu;
        std::fs::create_dir_all(&root).unwrap();
        store.save(&path).unwrap();
        let loaded = ProfileStore::load_or_create(&path);
        let mut whisper = loaded
            .asr_profiles
            .iter()
            .filter(|p| p.backend == AsrBackendTab::WhisperCpp);
        let first = whisper.next().unwrap();
        assert!(matches!(first.params.device, ComputeDevice::Gpu));
        assert!(first.dropdown_label().contains("· GPU]"));
        assert!(matches!(
            whisper.next().unwrap().params.device,
            ComputeDevice::Cpu
        ));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn per_engine_profiles_populate_dropdowns() {
        let mut store = ProfileStore::default();
        let dup = store.duplicate_asr_profile("whisper-small-gpu").unwrap();
        assert!(dup.dropdown_label().contains("[whisper.cpp"));
        store.set_active_asr(&dup.id).unwrap();
        assert_eq!(store.active_asr().id, dup.id);

        let tdup = store
            .duplicate_translator_profile("openrouter-free")
            .unwrap();
        assert!(tdup.dropdown_label().starts_with("OpenRouter · "));
        store.set_active_translator(&tdup.id).unwrap();
        store.delete_translator_profile(&tdup.id).unwrap();
    }
}
