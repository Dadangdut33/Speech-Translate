use super::default_true;
use crate::model_spec::{ComputeDevice, ModelInferenceParams};
use serde::{Deserialize, Serialize};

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

/// Optional neural processing. Each selection is independent of the main ASR
/// model and is only used while the corresponding pipeline stage is enabled.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AsrHelpers {
    pub silero: bool,
    pub wav2vec2: bool,
    #[serde(default)]
    pub mms: bool,
    pub pyannote: bool,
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
    pub helpers: AsrHelpers,
    #[serde(default)]
    pub enable_forced_alignment: bool,
    #[serde(default)]
    pub enable_diarization: bool,
    #[serde(default)]
    pub diarization: crate::config::DiarizationConfig,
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

pub(super) fn default_hallucination_pack_ids() -> Vec<String> {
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
