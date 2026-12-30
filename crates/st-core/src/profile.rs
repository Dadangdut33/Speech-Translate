mod asr;
mod translator;
mod tts;

pub use asr::*;
pub use translator::*;
pub use tts::*;

use crate::config::TranslatorKind;
use crate::model_spec::ComputeDevice;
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
pub(super) fn default_true() -> bool {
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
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
                nmt: None,
                timeout_secs: 30,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            },
            TranslatorProfile {
                id: "argos-local".into(),
                name: "Argos Translate".into(),
                tab: TranslatorTab::Argos,
                kind: TranslatorKind::Argos,
                base_url: String::new(),
                api_key: String::new(),
                model: String::new(),
                nmt: None,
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
                    for profile in Self::default().translator_profiles {
                        if matches!(
                            profile.tab,
                            TranslatorTab::Argos | TranslatorTab::OfflineOnnxNmt
                        ) && !store
                            .translator_profiles
                            .iter()
                            .any(|p| p.tab == profile.tab || p.id == profile.id)
                        {
                            store.translator_profiles.push(profile);
                        }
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
        copy.id = format!("tl-{}", uuid::Uuid::new_v4());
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
    use crate::model_spec::ModelInferenceParams;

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
            helpers: Default::default(),
            enable_forced_alignment: false,
            enable_diarization: false,
            diarization: crate::config::DiarizationConfig::default(),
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
    fn existing_profiles_gain_local_translators_once() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = root.join("profiles.json");
        let mut store = ProfileStore::default();
        let active = store.active_translator_profile_id.clone();
        store
            .translator_profiles
            .retain(|p| !matches!(p.tab, TranslatorTab::Argos | TranslatorTab::OfflineOnnxNmt));
        store.save(&path).unwrap();
        for _ in 0..2 {
            let store = ProfileStore::load_or_create(&path);
            for tab in [TranslatorTab::Argos, TranslatorTab::OfflineOnnxNmt] {
                assert_eq!(
                    store
                        .translator_profiles
                        .iter()
                        .filter(|p| p.tab == tab)
                        .count(),
                    1
                );
            }
            assert_eq!(store.active_translator_profile_id, active);
            store.save(&path).unwrap();
        }
        let _ = std::fs::remove_dir_all(root);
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
