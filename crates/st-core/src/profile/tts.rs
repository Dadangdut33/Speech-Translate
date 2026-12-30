use crate::config::TtsStudioSettings;
use crate::model_spec::ComputeDevice;
use serde::{Deserialize, Serialize};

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
            Self::Pocket => "pocket-english",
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
