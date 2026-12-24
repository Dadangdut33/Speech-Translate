use crate::config::{TranslatorKind, TtsStudioSettings};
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
    Qwen,
    Trit,
    Kyutai,
    CloudOpenAi,
}

impl AsrBackendTab {
    #[cfg(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64")
    ))]
    pub const SPEECH_ENGINES: [Self; 3] = [Self::Trit, Self::Kyutai, Self::Qwen];
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64")
    )))]
    pub const SPEECH_ENGINES: [Self; 2] = [Self::Trit, Self::Kyutai];

    pub fn engine(self) -> Option<crate::RustEngine> {
        use crate::RustEngine::*;
        match self {
            Self::Qwen => Some(Qwen),
            Self::Trit => Some(Trit),
            Self::Kyutai => Some(Kyutai),
            _ => None,
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper-small-q5_1",
            Self::OnnxLocal => "onnx-parakeet-tdt-0.6b-v2-int8",
            Self::CloudOpenAi => "cloud-custom-openai",
            Self::Qwen => "qwen-06",
            Self::Trit => "trit-moonshine",
            Self::Kyutai => "kyutai-1b",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper.cpp",
            Self::Qwen => "Qwen3-ASR",
            Self::Trit => "Trit",
            Self::Kyutai => "Kyutai",
            Self::OnnxLocal => "ONNX (Sherpa ONNX)",
            Self::CloudOpenAi => "Cloud / OpenAI-Compatible",
        }
    }

    pub fn short_tag(&self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper.cpp",
            Self::Qwen => "Qwen3-ASR",
            Self::Trit => "Trit",
            Self::Kyutai => "Kyutai",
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
    /// Explicitly chosen runtime pack ID (required before a profile is usable).
    #[serde(default)]
    pub runtime_pack_id: String,
}

fn default_hallucination_pack_ids() -> Vec<String> {
    vec!["base-filter".into()]
}

impl AsrEngineProfile {
    pub fn inferred_runtime_pack_id(backend: AsrBackendTab, device: &ComputeDevice) -> String {
        let is_gpu = !matches!(device, ComputeDevice::Cpu);
        match backend {
            AsrBackendTab::WhisperCpp => {
                if is_gpu {
                    if cfg!(target_os = "macos") {
                        "whisper-metal"
                    } else {
                        "whisper-cuda"
                    }
                } else {
                    "whisper-cpu"
                }
            }
            AsrBackendTab::OnnxLocal => match device {
                ComputeDevice::Cuda { .. } | ComputeDevice::Gpu => "sherpa-cuda12",
                ComputeDevice::DirectMl { .. } => "sherpa-directml",
                _ => "sherpa-cpu",
            },
            AsrBackendTab::Trit => "trit",
            AsrBackendTab::Kyutai => {
                if is_gpu {
                    "kyutai-cuda"
                } else {
                    "kyutai-cpu"
                }
            }
            AsrBackendTab::Qwen => "qwen-asr",
            AsrBackendTab::CloudOpenAi => "cloud-api",
        }
        .to_string()
    }

    /// Formatted label shown in the main window's ASR ComboBox (matching `[PaddleOCR · GPU] PP-OCRv6`).
    pub fn dropdown_label(&self) -> String {
        if self.runtime_pack_id.trim().is_empty() && self.backend != AsrBackendTab::CloudOpenAi {
            return format!("[{} · No runtime] {}", self.backend.short_tag(), self.name);
        }
        let dev = match self.params.device {
            ComputeDevice::Cpu => "CPU",
            ComputeDevice::Auto if self.backend == AsrBackendTab::WhisperCpp => "GPU",
            ComputeDevice::Auto if self.backend != AsrBackendTab::CloudOpenAi => "CPU",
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
                "qwen-06" => "CLI 0.6B",
                "qwen-17" => "CLI 1.7B",
                "trit-whisper" => "Whisper Tiny",
                "trit-moonshine" => "Moonshine Tiny",
                "trit-canary" => "Canary 1B v2",
                "trit-parakeet" => "Parakeet Redux",
                "trit-qwen-06" => "Qwen3-ASR 0.6B",
                id => id.strip_prefix("trit-").unwrap_or(id),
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

/// Which TTS / Speech-to-Speech backend tab owns a TTS profile.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum TtsBackendTab {
    #[default]
    System,
    Pocket,
    Kokoro,
    Piper,
    Cloud,
}

impl TtsBackendTab {
    pub const ALL: [Self; 5] = [
        Self::System,
        Self::Pocket,
        Self::Kokoro,
        Self::Piper,
        Self::Cloud,
    ];

    pub fn engine_id(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Pocket => "pocket",
            Self::Kokoro => "kokoro",
            Self::Piper => "piper",
            Self::Cloud => "cloud",
        }
    }

    pub fn from_engine_id(id: &str) -> Self {
        match id {
            "pocket" => Self::Pocket,
            "kokoro" => Self::Kokoro,
            "piper" => Self::Piper,
            "cloud" => Self::Cloud,
            _ => Self::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Pocket => "Pocket TTS",
            Self::Kokoro => "Kokoro-ONNX",
            Self::Piper => "Piper-TTS",
            Self::Cloud => "Cloud TTS",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Pocket => "Pocket",
            Self::Kokoro => "Kokoro",
            Self::Piper => "Piper",
            Self::Cloud => "Cloud",
        }
    }

    pub fn default_model_id(self) -> &'static str {
        match self {
            Self::System => "system-os-tts",
            Self::Pocket => "pocket-tts",
            Self::Kokoro => "kokoro-82m-onnx",
            Self::Piper => "piper-en-us-lessac",
            Self::Cloud => "cloud-openai-tts",
        }
    }

    pub fn supports_gpu(self) -> bool {
        matches!(self, Self::Kokoro | Self::Piper)
    }
}

/// A user-configurable TTS / Speech-to-Speech profile (#65).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TtsProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub engine: TtsBackendTab,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub voice: String,
    #[serde(default = "default_tts_profile_speed")]
    pub speed: f32,
    #[serde(default)]
    pub compute_device: ComputeDevice,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub settings: TtsStudioSettings,
    /// Explicitly chosen runtime pack ID (required before a TTS profile is usable).
    #[serde(default)]
    pub runtime_pack_id: String,
}

fn default_tts_profile_speed() -> f32 {
    1.0
}

impl TtsProfile {
    pub fn inferred_runtime_pack_id(engine: TtsBackendTab, device: &ComputeDevice) -> String {
        match engine {
            TtsBackendTab::System => "system-os",
            TtsBackendTab::Pocket => "pocket-tts",
            TtsBackendTab::Kokoro | TtsBackendTab::Piper => {
                if matches!(device, ComputeDevice::Cpu) {
                    "onnx-cpu"
                } else {
                    "onnx-gpu"
                }
            }
            TtsBackendTab::Cloud => "cloud-api",
        }
        .to_string()
    }

    pub fn from_engine(id: String, name: String, engine: TtsBackendTab) -> Self {
        let mut settings = TtsStudioSettings::default();
        settings.active_engine = engine.engine_id().into();
        let compute_device = ComputeDevice::Cpu;
        settings.compute_device = compute_device.clone();
        let voice = match engine {
            TtsBackendTab::System => settings.system_voice.clone(),
            TtsBackendTab::Pocket => settings.pocket_voice.clone(),
            TtsBackendTab::Kokoro => settings.default_voice.clone(),
            TtsBackendTab::Piper => settings.piper_voice_model.clone(),
            TtsBackendTab::Cloud => settings.cloud_voice.clone(),
        };
        let base_url = if engine == TtsBackendTab::Cloud {
            settings.cloud_base_url.clone()
        } else {
            String::new()
        };
        let runtime_pack_id = Self::inferred_runtime_pack_id(engine, &compute_device);
        Self {
            id,
            name,
            engine,
            model_id: engine.default_model_id().into(),
            voice,
            speed: 1.0,
            compute_device,
            api_key: String::new(),
            base_url,
            settings,
            runtime_pack_id,
        }
    }

    pub fn active_voice(&self) -> &str {
        match self.engine {
            TtsBackendTab::System => &self.settings.system_voice,
            TtsBackendTab::Pocket => &self.settings.pocket_voice,
            TtsBackendTab::Kokoro => &self.settings.default_voice,
            TtsBackendTab::Piper => &self.settings.piper_voice_model,
            TtsBackendTab::Cloud => &self.settings.cloud_voice,
        }
    }

    pub fn effective_speed(&self) -> f32 {
        match self.engine {
            TtsBackendTab::System => self.settings.system_rate,
            TtsBackendTab::Kokoro | TtsBackendTab::Cloud => self.settings.speaking_speed,
            _ => self.speed,
        }
    }

    pub fn sync_from_settings(&mut self, s: &TtsStudioSettings) {
        self.settings = s.clone();
        self.settings.active_engine = self.engine.engine_id().into();
        self.compute_device = if self.engine.supports_gpu() {
            s.compute_device.clone()
        } else {
            ComputeDevice::Cpu
        };
        self.settings.compute_device = self.compute_device.clone();
        self.voice = self.active_voice().to_string();
        self.speed = self.effective_speed();
        if self.engine == TtsBackendTab::Cloud {
            self.base_url = s.cloud_base_url.clone();
        }
    }

    pub fn to_studio_settings(&self) -> TtsStudioSettings {
        let mut s = self.settings.clone();
        s.active_engine = self.engine.engine_id().into();
        s.compute_device = if self.engine.supports_gpu() {
            self.compute_device.clone()
        } else {
            ComputeDevice::Cpu
        };
        if self.engine == TtsBackendTab::Cloud && !self.base_url.trim().is_empty() {
            s.cloud_base_url = self.base_url.clone();
        }
        s
    }

    pub fn dropdown_label(&self) -> String {
        if self.runtime_pack_id.trim().is_empty() && self.engine != TtsBackendTab::Cloud {
            return format!("[{} · No runtime] {}", self.engine.short_tag(), self.name);
        }
        let dev = match self.engine {
            TtsBackendTab::Cloud => "API",
            TtsBackendTab::Kokoro | TtsBackendTab::Piper => {
                if matches!(self.compute_device, ComputeDevice::Cpu) {
                    "CPU"
                } else {
                    "GPU"
                }
            }
            TtsBackendTab::System | TtsBackendTab::Pocket => "CPU",
        };
        format!("[{} · {dev}] {}", self.engine.short_tag(), self.name)
    }

    pub fn normalize_legacy(&mut self) {
        if self.settings.active_engine == "edge" {
            self.settings.active_engine = "system".into();
        }
        if self.engine == TtsBackendTab::System && self.settings.active_engine != "system" {
            // Migrate legacy profile where `engine` was defaulted on deserialize
            self.engine = if self.id == "tts-kokoro" || self.model_id.contains("kokoro") {
                TtsBackendTab::Kokoro
            } else if self.id == "tts-openai" || self.model_id.contains("openai") {
                TtsBackendTab::Cloud
            } else if self.model_id.contains("piper") {
                TtsBackendTab::Piper
            } else if self.model_id.contains("pocket") {
                TtsBackendTab::Pocket
            } else {
                TtsBackendTab::System
            };
        }
        if self.engine == TtsBackendTab::Cloud
            && self.id == "tts-openai"
            && self.settings.cloud_provider == "elevenlabs"
            && !self.voice.contains('(')
        {
            self.settings.cloud_provider = "openai_tts".into();
            self.settings.cloud_model = "gpt-4o-mini-tts".into();
            self.settings.cloud_voice = if self.voice.trim().is_empty() {
                "alloy".into()
            } else {
                self.voice.clone()
            };
        }
        if !self.engine.supports_gpu() || matches!(self.compute_device, ComputeDevice::Auto) {
            self.compute_device = ComputeDevice::Cpu;
        }
        self.settings.active_engine = self.engine.engine_id().into();
        self.settings.compute_device = self.compute_device.clone();
        self.voice = self.active_voice().to_string();
        if self.runtime_pack_id.trim().is_empty() {
            self.runtime_pack_id =
                Self::inferred_runtime_pack_id(self.engine, &self.compute_device);
        }
    }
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
        let asr_profiles = Vec::new();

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

        let mut sys_prof = TtsProfile::from_engine(
            "tts-system".into(),
            "System OS Voice".into(),
            TtsBackendTab::System,
        );
        sys_prof.settings.system_voice = "OS Default Speech Voice".into();
        sys_prof.voice = sys_prof.settings.system_voice.clone();

        let mut kokoro_prof = TtsProfile::from_engine(
            "tts-kokoro".into(),
            "Kokoro-82M".into(),
            TtsBackendTab::Kokoro,
        );
        kokoro_prof.settings.default_voice = "af_heart (English US Female)".into();
        kokoro_prof.voice = kokoro_prof.settings.default_voice.clone();

        let mut openai_prof = TtsProfile::from_engine(
            "tts-openai".into(),
            "OpenAI gpt-4o-mini-tts".into(),
            TtsBackendTab::Cloud,
        );
        openai_prof.settings.cloud_provider = "openai_tts".into();
        openai_prof.settings.cloud_model = "gpt-4o-mini-tts".into();
        openai_prof.settings.cloud_voice = "alloy".into();
        openai_prof.voice = "alloy".into();

        let tts_profiles = vec![sys_prof, kokoro_prof, openai_prof];

        Self {
            active_asr_profile_id: String::new(),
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
                    if store.translator_profiles.is_empty() {
                        let def = Self::default();
                        store.translator_profiles = def.translator_profiles;
                        store.active_translator_profile_id = def.active_translator_profile_id;
                    }
                    if store.asr_profiles.is_empty() {
                        store.active_asr_profile_id.clear();
                    } else if !store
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
                        store.active_tts_profile_id.clear();
                    } else if !store
                        .tts_profiles
                        .iter()
                        .any(|p| p.id == store.active_tts_profile_id)
                    {
                        store.active_tts_profile_id = store.tts_profiles[0].id.clone();
                    }
                    for tp in &mut store.tts_profiles {
                        tp.normalize_legacy();
                    }

                    for p in &mut store.asr_profiles {
                        if p.backend == AsrBackendTab::WhisperCpp
                            && matches!(p.params.device, ComputeDevice::Auto)
                        {
                            p.params.device = ComputeDevice::Gpu;
                        }
                        if matches!(
                            p.backend,
                            AsrBackendTab::Qwen | AsrBackendTab::Kyutai | AsrBackendTab::Trit
                        ) && matches!(p.params.device, ComputeDevice::Auto)
                        {
                            p.params.device = ComputeDevice::Cpu;
                        }
                        if p.runtime_pack_id.trim().is_empty() {
                            p.runtime_pack_id = AsrEngineProfile::inferred_runtime_pack_id(
                                p.backend,
                                &p.params.device,
                            );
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

    pub fn active_asr(&self) -> Option<&AsrEngineProfile> {
        self.asr_profiles
            .iter()
            .find(|p| p.id == self.active_asr_profile_id)
            .or_else(|| self.asr_profiles.first())
    }

    pub fn active_asr_mut(&mut self) -> Option<&mut AsrEngineProfile> {
        if self.asr_profiles.is_empty() {
            return None;
        }
        let idx = self
            .asr_profiles
            .iter()
            .position(|p| p.id == self.active_asr_profile_id)
            .unwrap_or(0);
        self.asr_profiles.get_mut(idx)
    }

    pub fn set_active_asr(&mut self, id: &str) -> Result<&AsrEngineProfile, ProfileError> {
        if !self.asr_profiles.iter().any(|p| p.id == id) {
            return Err(ProfileError::NotFound(id.to_string()));
        }
        self.active_asr_profile_id = id.to_string();
        self.active_asr()
            .ok_or_else(|| ProfileError::NotFound(id.to_string()))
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

    pub fn active_tts(&self) -> Option<&TtsProfile> {
        self.tts_profiles
            .iter()
            .find(|p| p.id == self.active_tts_profile_id)
            .or_else(|| self.tts_profiles.first())
    }

    pub fn active_tts_mut(&mut self) -> Option<&mut TtsProfile> {
        if self.tts_profiles.is_empty() {
            return None;
        }
        let idx = self
            .tts_profiles
            .iter()
            .position(|p| p.id == self.active_tts_profile_id)
            .unwrap_or(0);
        self.tts_profiles.get_mut(idx)
    }

    pub fn set_active_tts(&mut self, id: &str) -> Result<&TtsProfile, ProfileError> {
        if !self.tts_profiles.iter().any(|p| p.id == id) {
            return Err(ProfileError::NotFound(id.to_string()));
        }
        self.active_tts_profile_id = id.to_string();
        self.active_tts()
            .ok_or_else(|| ProfileError::NotFound(id.to_string()))
    }

    pub fn add_tts_profile(&mut self, profile: TtsProfile) {
        self.active_tts_profile_id = profile.id.clone();
        self.tts_profiles.push(profile);
    }

    pub fn duplicate_tts_profile(&mut self, source_id: &str) -> Result<TtsProfile, ProfileError> {
        let mut copy = self
            .tts_profiles
            .iter()
            .find(|p| p.id == source_id)
            .ok_or_else(|| ProfileError::NotFound(source_id.to_string()))?
            .clone();
        let n = self.tts_profiles.len() + 1;
        copy.id = format!("{}-copy-{n}", copy.id);
        copy.name = format!("{} (Copy)", copy.name);
        self.tts_profiles.push(copy.clone());
        Ok(copy)
    }

    pub fn delete_tts_profile(&mut self, id: &str) -> Result<(), ProfileError> {
        let pos = self
            .tts_profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| ProfileError::NotFound(id.to_string()))?;
        self.tts_profiles.remove(pos);
        if self.active_tts_profile_id == id {
            self.active_tts_profile_id = self
                .tts_profiles
                .first()
                .map(|p| p.id.clone())
                .unwrap_or_default();
        }
        Ok(())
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
        let pos = self
            .asr_profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| ProfileError::NotFound(id.to_string()))?;
        self.asr_profiles.remove(pos);
        if self.active_asr_profile_id == id {
            self.active_asr_profile_id = self
                .asr_profiles
                .first()
                .map(|p| p.id.clone())
                .unwrap_or_default();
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

    fn sample_profile(id: &str, backend: AsrBackendTab, device: ComputeDevice) -> AsrEngineProfile {
        let runtime_pack_id = AsrEngineProfile::inferred_runtime_pack_id(backend, &device);
        AsrEngineProfile {
            id: id.into(),
            name: id.into(),
            backend,
            model_id: backend.default_model().into(),
            base_url: String::new(),
            api_key: String::new(),
            remote_model: String::new(),
            params: ModelInferenceParams {
                device,
                ..Default::default()
            },
            enable_vad: true,
            enable_forced_alignment: false,
            enable_diarization: false,
            preprocessing: VoicePreprocessingConfig::default(),
            hallucination_pack_ids: default_hallucination_pack_ids(),
            verified: false,
            runtime_pack_id,
        }
    }

    #[test]
    fn default_store_has_no_asr_profiles() {
        let store = ProfileStore::default();
        assert!(store.asr_profiles.is_empty());
        assert!(store.active_asr_profile_id.is_empty());
        assert!(store.active_asr().is_none());
    }

    #[test]
    fn legacy_whisper_auto_prefers_gpu_and_explicit_cpu_survives_reload() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = root.join("profiles.json");
        let mut store = ProfileStore::default();
        store.add_asr_profile(sample_profile(
            "whisper-auto",
            AsrBackendTab::WhisperCpp,
            ComputeDevice::Auto,
        ));
        store.add_asr_profile(sample_profile(
            "whisper-cpu",
            AsrBackendTab::WhisperCpp,
            ComputeDevice::Cpu,
        ));
        store.add_asr_profile(sample_profile(
            "trit-auto",
            AsrBackendTab::Trit,
            ComputeDevice::Auto,
        ));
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
        let trit = loaded
            .asr_profiles
            .iter()
            .find(|p| p.backend == AsrBackendTab::Trit)
            .unwrap();
        assert!(matches!(trit.params.device, ComputeDevice::Cpu));
        assert!(trit.dropdown_label().contains("· CPU]"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn per_engine_profiles_populate_dropdowns() {
        let mut store = ProfileStore::default();
        store.add_asr_profile(sample_profile(
            "whisper-small-gpu",
            AsrBackendTab::WhisperCpp,
            ComputeDevice::Gpu,
        ));
        let dup = store.duplicate_asr_profile("whisper-small-gpu").unwrap();
        assert!(dup.dropdown_label().contains("[whisper.cpp"));
        store.set_active_asr(&dup.id).unwrap();
        assert_eq!(store.active_asr().unwrap().id, dup.id);
        store.delete_asr_profile(&dup.id).unwrap();
        store.delete_asr_profile("whisper-small-gpu").unwrap();
        assert!(store.asr_profiles.is_empty());

        let tdup = store
            .duplicate_translator_profile("openrouter-free")
            .unwrap();
        assert!(tdup.dropdown_label().starts_with("OpenRouter · "));
        store.set_active_translator(&tdup.id).unwrap();
        store.delete_translator_profile(&tdup.id).unwrap();
    }

    #[test]
    fn tts_profiles_crud_and_legacy_edge_migration() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = root.join("profiles.json");
        let mut store = ProfileStore::default();
        assert!(store.tts_profiles.len() >= 3);

        let mut kokoro =
            TtsProfile::from_engine("k-gpu".into(), "Studio JA".into(), TtsBackendTab::Kokoro);
        kokoro.compute_device = ComputeDevice::Gpu;
        store.add_tts_profile(kokoro);
        assert!(
            store
                .active_tts()
                .unwrap()
                .dropdown_label()
                .contains("[Kokoro · GPU]")
        );

        let dup = store.duplicate_tts_profile("k-gpu").unwrap();
        assert!(dup.name.contains("(Copy)"));
        store.delete_tts_profile(&dup.id).unwrap();

        // Simulate a legacy saved "edge" TTS profile and ensure it normalizes to System
        let mut legacy = TtsProfile::from_engine(
            "old-edge".into(),
            "Legacy Edge".into(),
            TtsBackendTab::System,
        );
        legacy.settings.active_engine = "edge".into();
        legacy.compute_device = ComputeDevice::Gpu; // System does not support GPU
        store.tts_profiles.push(legacy);
        std::fs::create_dir_all(&root).unwrap();
        store.save(&path).unwrap();

        let loaded = ProfileStore::load_or_create(&path);
        let mig = loaded
            .tts_profiles
            .iter()
            .find(|p| p.id == "old-edge")
            .unwrap();
        assert_eq!(mig.engine, TtsBackendTab::System);
        assert_eq!(mig.settings.active_engine, "system");
        assert_eq!(mig.compute_device, ComputeDevice::Cpu);
        assert_eq!(mig.runtime_pack_id, "system-os");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn empty_runtime_pack_id_shows_no_runtime_label_and_config_warms_by_default() {
        let mut p = sample_profile("w", AsrBackendTab::WhisperCpp, ComputeDevice::Cpu);
        p.runtime_pack_id.clear();
        assert!(p.dropdown_label().contains("No runtime"));

        let mut tp = TtsProfile::from_engine("k".into(), "K".into(), TtsBackendTab::Kokoro);
        tp.runtime_pack_id.clear();
        assert!(tp.dropdown_label().contains("No runtime"));

        assert!(crate::AppConfig::default().enable_model_warming);
    }
}
