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

/// Which ASR backend family an ASR profile belongs to (maps to Settings -> Speech & ASR tabs).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AsrBackendTab {
    WhisperCpp,
    OnnxLocal,
    CloudOpenAi,
}

impl AsrBackendTab {
    pub fn label(&self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper.cpp",
            Self::OnnxLocal => "ONNX (Parakeet / SenseVoice / Moonshine)",
            Self::CloudOpenAi => "Cloud / OpenAI-Compatible",
        }
    }

    pub fn short_tag(&self) -> &'static str {
        match self {
            Self::WhisperCpp => "whisper.cpp",
            Self::OnnxLocal => "ONNX",
            Self::CloudOpenAi => "Cloud",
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
            ComputeDevice::Auto | ComputeDevice::Vulkan | ComputeDevice::Cuda { .. } | ComputeDevice::Metal | ComputeDevice::DirectMl { .. } | ComputeDevice::CoreMl => {
                if self.backend == AsrBackendTab::CloudOpenAi {
                    "API"
                } else {
                    "GPU"
                }
            }
        };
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
                params: ModelInferenceParams::default(),
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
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
                params: ModelInferenceParams::default(),
                enable_vad: true,
                enable_forced_alignment: true,
                enable_diarization: false,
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
                params: ModelInferenceParams::default(),
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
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
                kind: TranslatorKind::WebFree { provider: "google".into() },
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
                kind: TranslatorKind::WebFree { provider: "bing".into() },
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
                kind: TranslatorKind::WebFree { provider: "deepl_web".into() },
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
                kind: TranslatorKind::WebFree { provider: "lingva".into() },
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
                kind: TranslatorKind::WebFree { provider: "yandex_web".into() },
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
                kind: TranslatorKind::WebFree { provider: "mymemory".into() },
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
                    if !store.asr_profiles.iter().any(|p| p.id == store.active_asr_profile_id) {
                        store.active_asr_profile_id = store.asr_profiles[0].id.clone();
                    }
                    if !store
                        .translator_profiles
                        .iter()
                        .any(|p| p.id == store.active_translator_profile_id)
                    {
                        store.active_translator_profile_id = store.translator_profiles[0].id.clone();
                    }
                    if store.tts_profiles.is_empty() {
                        store.tts_profiles = Self::default().tts_profiles;
                        store.active_tts_profile_id = store.tts_profiles[0].id.clone();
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

    pub fn duplicate_asr_profile(&mut self, source_id: &str) -> Result<AsrEngineProfile, ProfileError> {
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
    fn per_engine_profiles_populate_dropdowns() {
        let mut store = ProfileStore::default();
        let dup = store.duplicate_asr_profile("whisper-small-gpu").unwrap();
        assert!(dup.dropdown_label().contains("[whisper.cpp"));
        store.set_active_asr(&dup.id).unwrap();
        assert_eq!(store.active_asr().id, dup.id);

        let tdup = store.duplicate_translator_profile("openrouter-free").unwrap();
        assert!(tdup.dropdown_label().starts_with("OpenRouter · "));
        store.set_active_translator(&tdup.id).unwrap();
        store.delete_translator_profile(&tdup.id).unwrap();
    }
}
