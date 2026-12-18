use crate::config::{AudioCaptureMode, OverlayMode, TranslatorKind};
use crate::model_spec::ModelInferenceParams;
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

/// A named, quick-switchable preset bundling ASR model, inference overrides, translation, audio,
/// diarization/alignment, TTS/S2S, and subtitle overlay preferences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Selected ASR model ID from the transparent Model Registry.
    pub asr_model_id: String,
    /// Optional per-profile inference parameter overrides (merged over the model's defaults).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asr_params_override: Option<ModelInferenceParams>,
    /// Source language (`"auto"`, `"en"`, `"ja"`, etc.).
    pub source_language: String,
    /// Target translation language (`"en"`, `"id"`, `"ja"`, etc.).
    pub target_language: String,
    pub enable_transcribe: bool,
    pub enable_translate: bool,
    pub translator: TranslatorKind,
    /// Optional local NMT model ID when `translator == TranslatorKind::LocalOnnxNmt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_nmt_model_id: Option<String>,
    /// Optional custom LLM system prompt for subtitle-context translation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llm_prompt: Option<String>,
    pub capture_mode: AudioCaptureMode,
    pub enable_vad: bool,
    pub vad_model_id: String,
    pub vad_threshold: f32,
    pub enable_forced_alignment: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment_model_id: Option<String>,
    pub enable_diarization: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diarization_model_id: Option<String>,
    pub enable_s2s_tts: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tts_model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tts_voice: Option<String>,
    pub overlay_mode: OverlayMode,
}

impl Profile {
    pub fn default_profiles() -> Vec<Profile> {
        vec![
            Profile {
                id: "balanced-local".into(),
                name: "Balanced Local (Low VRAM)".into(),
                description: "Quantized Whisper Small Q5_1 + Google Translate. Fast on 2-4GB VRAM or modern CPUs.".into(),
                asr_model_id: "whisper-small-q5_1".into(),
                asr_params_override: None,
                source_language: "auto".into(),
                target_language: "en".into(),
                enable_transcribe: true,
                enable_translate: true,
                translator: TranslatorKind::Google,
                local_nmt_model_id: None,
                llm_prompt: None,
                capture_mode: AudioCaptureMode::Microphone,
                enable_vad: true,
                vad_model_id: "silero-vad-v5".into(),
                vad_threshold: 0.55,
                enable_forced_alignment: false,
                alignment_model_id: Some("wav2vec2-align-en".into()),
                enable_diarization: false,
                diarization_model_id: Some("pyannote-diarize-v3".into()),
                enable_s2s_tts: false,
                tts_model_id: Some("kokoro-82m-onnx".into()),
                tts_voice: Some("af_heart".into()),
                overlay_mode: OverlayMode::Bilingual,
            },
            Profile {
                id: "fast-cpu-edge".into(),
                name: "Ultra-Fast CPU (Moonshine / Tiny)".into(),
                description: "Built for CPU-only laptops & low-end hardware (#43, #76).".into(),
                asr_model_id: "whisper-tiny-q5_1".into(),
                asr_params_override: None,
                source_language: "en".into(),
                target_language: "id".into(),
                enable_transcribe: true,
                enable_translate: true,
                translator: TranslatorKind::Google,
                local_nmt_model_id: None,
                llm_prompt: None,
                capture_mode: AudioCaptureMode::Microphone,
                enable_vad: true,
                vad_model_id: "silero-vad-v5".into(),
                vad_threshold: 0.6,
                enable_forced_alignment: false,
                alignment_model_id: None,
                enable_diarization: false,
                diarization_model_id: None,
                enable_s2s_tts: false,
                tts_model_id: Some("piper-en-amy".into()),
                tts_voice: None,
                overlay_mode: OverlayMode::Bilingual,
            },
            Profile {
                id: "meeting-diarization".into(),
                name: "Meeting & Podcast (WhisperX + Speakers)".into(),
                description: "Large-v3-Turbo Q5_0 + Forced Alignment + Speaker Diarization + DeepL (#38, #72, #86, #94).".into(),
                asr_model_id: "whisper-large-v3-turbo-q5_0".into(),
                asr_params_override: None,
                source_language: "auto".into(),
                target_language: "en".into(),
                enable_transcribe: true,
                enable_translate: true,
                translator: TranslatorKind::DeepL,
                local_nmt_model_id: None,
                llm_prompt: None,
                capture_mode: AudioCaptureMode::SystemLoopback,
                enable_vad: true,
                vad_model_id: "silero-vad-v5".into(),
                vad_threshold: 0.5,
                enable_forced_alignment: true,
                alignment_model_id: Some("wav2vec2-align-en".into()),
                enable_diarization: true,
                diarization_model_id: Some("pyannote-diarize-v3".into()),
                enable_s2s_tts: false,
                tts_model_id: Some("kokoro-82m-onnx".into()),
                tts_voice: Some("af_heart".into()),
                overlay_mode: OverlayMode::Separate,
            },
            Profile {
                id: "cloud-groq-s2s".into(),
                name: "Cloud Ultra-Fast + Speech-to-Speech".into(),
                description: "Zero local VRAM: Groq Whisper Large-v3-Turbo + OpenAI/LLM Translate + Kokoro/Edge TTS (#65, #79).".into(),
                asr_model_id: "cloud-groq-whisper-large-v3-turbo".into(),
                asr_params_override: None,
                source_language: "auto".into(),
                target_language: "en".into(),
                enable_transcribe: true,
                enable_translate: true,
                translator: TranslatorKind::LlmOpenAiCompat,
                local_nmt_model_id: None,
                llm_prompt: Some("Translate spoken subtitles naturally and concisely. Return only the translation.".into()),
                capture_mode: AudioCaptureMode::SystemLoopback,
                enable_vad: true,
                vad_model_id: "silero-vad-v5".into(),
                vad_threshold: 0.5,
                enable_forced_alignment: false,
                alignment_model_id: None,
                enable_diarization: false,
                diarization_model_id: None,
                enable_s2s_tts: true,
                tts_model_id: Some("kokoro-82m-onnx".into()),
                tts_voice: Some("af_heart".into()),
                overlay_mode: OverlayMode::Bilingual,
            },
        ]
    }
}

/// Persistent collection of user profiles stored transparently in `profiles.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileStore {
    pub active_profile_id: String,
    pub profiles: Vec<Profile>,
}

impl Default for ProfileStore {
    fn default() -> Self {
        let profiles = Profile::default_profiles();
        let active_profile_id = profiles[0].id.clone();
        Self {
            active_profile_id,
            profiles,
        }
    }
}

impl ProfileStore {
    pub fn load_or_create(path: &Path) -> Self {
        if path.exists() {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(mut store) = serde_json::from_str::<ProfileStore>(&raw) {
                    if store.profiles.is_empty() {
                        store = Self::default();
                    }
                    if !store.profiles.iter().any(|p| p.id == store.active_profile_id) {
                        store.active_profile_id = store.profiles[0].id.clone();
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

    pub fn active(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_mut(&mut self) -> &mut Profile {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == self.active_profile_id)
            .unwrap_or(0);
        &mut self.profiles[idx]
    }

    pub fn set_active(&mut self, id: &str) -> Result<&Profile, ProfileError> {
        if !self.profiles.iter().any(|p| p.id == id) {
            return Err(ProfileError::NotFound(id.to_string()));
        }
        self.active_profile_id = id.to_string();
        Ok(self.active())
    }

    pub fn upsert(&mut self, profile: Profile) {
        if let Some(existing) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile;
        } else {
            self.profiles.push(profile);
        }
    }

    pub fn duplicate(&mut self, source_id: &str, new_id: String, new_name: String) -> Result<Profile, ProfileError> {
        if self.profiles.iter().any(|p| p.id == new_id) {
            return Err(ProfileError::AlreadyExists(new_id));
        }
        let mut copy = self
            .profiles
            .iter()
            .find(|p| p.id == source_id)
            .ok_or_else(|| ProfileError::NotFound(source_id.to_string()))?
            .clone();
        copy.id = new_id;
        copy.name = new_name;
        self.profiles.push(copy.clone());
        Ok(copy)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), ProfileError> {
        if self.profiles.len() <= 1 {
            return Err(ProfileError::CannotDeleteLast);
        }
        let pos = self
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| ProfileError::NotFound(id.to_string()))?;
        self.profiles.remove(pos);
        if self.active_profile_id == id {
            self.active_profile_id = self.profiles[0].id.clone();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_crud_works() {
        let mut store = ProfileStore::default();
        let dup = store
            .duplicate("balanced-local", "anime-jp".into(), "Anime JP→EN".into())
            .unwrap();
        assert_eq!(dup.id, "anime-jp");
        store.set_active("anime-jp").unwrap();
        assert_eq!(store.active().name, "Anime JP→EN");
        store.delete("anime-jp").unwrap();
        assert_eq!(store.active().id, "balanced-local");
    }
}
