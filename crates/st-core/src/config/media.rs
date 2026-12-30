use super::default_true_cfg;
use crate::model_spec::ComputeDevice;
use serde::{Deserialize, Serialize};

/// Sound feedback mapping for a single app event.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SoundActionConfig {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub sound_id: String,
    #[serde(default)]
    pub custom_path: String,
}

/// Full sound feedback configuration matching Screen Translate's Sound page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SoundFeedbackConfig {
    #[serde(default = "default_true_cfg")]
    pub enabled: bool,
    #[serde(default = "default_sound_vol")]
    pub volume: f32,
    #[serde(
        default = "default_sound_actions",
        deserialize_with = "read_sound_actions"
    )]
    pub actions: Vec<SoundActionConfig>,
}

fn read_sound_actions<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Vec<SoundActionConfig>, D::Error> {
    let mut actions = Vec::<SoundActionConfig>::deserialize(de)?;
    for action in default_sound_actions() {
        if !actions.iter().any(|saved| saved.id == action.id) {
            actions.push(action);
        }
    }
    Ok(actions)
}

fn default_sound_vol() -> f32 {
    0.80
}

pub fn default_sound_actions() -> Vec<SoundActionConfig> {
    vec![
        SoundActionConfig {
            id: "capture_start".into(),
            label: "Capture Start / Stop".into(),
            enabled: true,
            sound_id: "classic_beep".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "transcription_complete".into(),
            label: "Transcription Complete".into(),
            enabled: false,
            sound_id: "soft_chime".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "translation_complete".into(),
            label: "Translation Complete".into(),
            enabled: false,
            sound_id: "success_chord".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "overlay_ready".into(),
            label: "Subtitle Overlay Ready".into(),
            enabled: true,
            sound_id: "success_chord".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "copy_text".into(),
            label: "Copy Text".into(),
            enabled: true,
            sound_id: "subtle_tick".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "export_saved".into(),
            label: "Export / Save Subtitles".into(),
            enabled: true,
            sound_id: "crystal_ping".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "window_toggle".into(),
            label: "Window & Live Mode Toggle".into(),
            enabled: true,
            sound_id: "crisp_pop".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "custom_task_complete".into(),
            label: "Custom Task Complete".into(),
            enabled: true,
            sound_id: "crystal_ping".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "batch_start".into(),
            label: "Batch Process Started".into(),
            enabled: true,
            sound_id: "crisp_pop".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "batch_complete".into(),
            label: "Batch Process Complete".into(),
            enabled: true,
            sound_id: "success_chord".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "batch_error".into(),
            label: "Batch Process Error".into(),
            enabled: true,
            sound_id: "gentle_error".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "error_alert".into(),
            label: "Errors & Alerts".into(),
            enabled: true,
            sound_id: "gentle_error".into(),
            custom_path: String::new(),
        },
    ]
}

impl Default for SoundFeedbackConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 0.80,
            actions: default_sound_actions(),
        }
    }
}

/// Offline ONNX Neural Machine Translation settings (local weights — no Base URL or API key).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NmtOfflineSettings {
    #[serde(default)]
    pub compute_device: ComputeDevice,
    #[serde(default = "default_nmt_model")]
    pub model_id: String,
    #[serde(default = "default_nmt_beam")]
    pub beam_size: u32,
    #[serde(default = "default_nmt_maxlen")]
    pub max_output_length: u32,
}

fn default_nmt_model() -> String {
    "onnx-nllb-200-distilled-600m".into()
}
fn default_nmt_beam() -> u32 {
    2
}
fn default_nmt_maxlen() -> u32 {
    256
}

impl Default for NmtOfflineSettings {
    fn default() -> Self {
        Self {
            compute_device: ComputeDevice::Auto,
            model_id: default_nmt_model(),
            beam_size: default_nmt_beam(),
            max_output_length: default_nmt_maxlen(),
        }
    }
}

/// Customizable Text-to-Speech studio settings (System OS / Kokoro-ONNX / Piper-TTS / Edge TTS / Cloud).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TtsStudioSettings {
    #[serde(default = "default_tts_engine")]
    pub active_engine: String,
    #[serde(default = "default_pocket_model")]
    pub pocket_model: String,
    #[serde(default = "default_pocket_voice")]
    pub pocket_voice: String,
    #[serde(default)]
    pub pocket_quantize: bool,
    #[serde(default = "default_pocket_temperature")]
    pub pocket_temperature: f32,
    #[serde(default = "default_pocket_decode_steps")]
    pub pocket_decode_steps: u32,
    #[serde(default = "default_pocket_eos_threshold")]
    pub pocket_eos_threshold: f32,
    #[serde(default)]
    pub pocket_frames_after_eos: u32,
    #[serde(default)]
    pub compute_device: ComputeDevice,
    // Phonemizer (shared by Kokoro-ONNX & Piper-TTS)
    #[serde(default = "default_phonemizer_backend")]
    pub phonemizer_backend: String,
    #[serde(default)]
    pub espeak_custom_path: String,
    // Kokoro-ONNX
    #[serde(default = "default_kokoro_variant")]
    pub kokoro_variant: String,
    #[serde(default = "default_kokoro_voice")]
    pub default_voice: String,
    #[serde(default = "default_phonemizer")]
    pub phonemizer_lang: String,
    #[serde(default = "default_true_cfg")]
    pub kokoro_auto_match_voice: bool,
    #[serde(default = "default_preview_lang")]
    pub preview_lang: String,
    #[serde(default = "default_tts_speed")]
    pub speaking_speed: f32,
    // System OS Speech
    #[serde(default = "default_sys_voice")]
    pub system_voice: String,
    #[serde(default = "default_tts_speed")]
    pub system_rate: f32,
    #[serde(default = "default_tts_speed")]
    pub system_pitch: f32,
    // Piper-TTS (Local ONNX)
    #[serde(default = "default_piper_voice")]
    pub piper_voice_model: String,
    #[serde(default)]
    pub piper_speaker: String,
    #[serde(default = "default_true_cfg")]
    pub piper_use_model_defaults: bool,
    #[serde(default = "default_tts_speed")]
    pub piper_length_scale: f32,
    #[serde(default = "default_piper_noise")]
    pub piper_noise_scale: f32,
    #[serde(default = "default_piper_noise_w")]
    pub piper_noise_w: f32,
    #[serde(default = "default_piper_sentence_silence_ms")]
    pub piper_sentence_silence_ms: u32,
    // Cloud TTS (ElevenLabs / OpenAI-compatible)
    #[serde(default = "default_cloud_tts_provider")]
    pub cloud_provider: String,
    #[serde(default = "default_cloud_tts_url")]
    pub cloud_base_url: String,
    #[serde(default = "default_cloud_tts_model")]
    pub cloud_model: String,
    #[serde(default = "default_cloud_tts_voice")]
    pub cloud_voice: String,
    #[serde(default = "default_cloud_stability")]
    pub cloud_stability: f32,
    #[serde(default = "default_cloud_similarity")]
    pub cloud_similarity: f32,
}

fn default_pocket_model() -> String {
    "english".into()
}
fn default_pocket_voice() -> String {
    "alba".into()
}
fn default_pocket_temperature() -> f32 {
    0.3
}
fn default_pocket_decode_steps() -> u32 {
    1
}
fn default_pocket_eos_threshold() -> f32 {
    -4.0
}
fn default_phonemizer_backend() -> String {
    "auto".into()
}
fn default_tts_engine() -> String {
    "kokoro".into()
}
fn default_kokoro_variant() -> String {
    "Kokoro v1.0 (FP32 · Full Quality) (~310 MB)".into()
}
fn default_kokoro_voice() -> String {
    "af_heart (English US Female)".into()
}
fn default_phonemizer() -> String {
    "Automatic (match text and voice)".into()
}
fn default_preview_lang() -> String {
    "English (US)".into()
}
fn default_tts_speed() -> f32 {
    1.0
}
fn default_sys_voice() -> String {
    "OS Default Speech Voice".into()
}
fn default_piper_voice() -> String {
    "en_US-lessac-medium".into()
}
fn default_piper_noise() -> f32 {
    0.667
}
fn default_piper_noise_w() -> f32 {
    0.8
}
fn default_piper_sentence_silence_ms() -> u32 {
    140
}
fn default_cloud_tts_provider() -> String {
    "elevenlabs".into()
}
fn default_cloud_tts_url() -> String {
    "https://api.openai.com/v1".into()
}
fn default_cloud_tts_model() -> String {
    "eleven_multilingual_v2".into()
}
fn default_cloud_tts_voice() -> String {
    "Rachel (21m00Tcm4TlvDq8ikWAM)".into()
}
fn default_cloud_stability() -> f32 {
    0.50
}
fn default_cloud_similarity() -> f32 {
    0.75
}

impl Default for TtsStudioSettings {
    fn default() -> Self {
        Self {
            active_engine: default_tts_engine(),
            pocket_model: default_pocket_model(),
            pocket_voice: default_pocket_voice(),
            pocket_quantize: false,
            pocket_temperature: default_pocket_temperature(),
            pocket_decode_steps: default_pocket_decode_steps(),
            pocket_eos_threshold: default_pocket_eos_threshold(),
            pocket_frames_after_eos: 0,
            compute_device: ComputeDevice::Cpu,
            phonemizer_backend: default_phonemizer_backend(),
            espeak_custom_path: String::new(),
            kokoro_variant: default_kokoro_variant(),
            default_voice: default_kokoro_voice(),
            phonemizer_lang: default_phonemizer(),
            kokoro_auto_match_voice: true,
            preview_lang: default_preview_lang(),
            speaking_speed: 1.0,
            system_voice: default_sys_voice(),
            system_rate: 1.0,
            system_pitch: 1.0,
            piper_voice_model: default_piper_voice(),
            piper_speaker: String::new(),
            piper_use_model_defaults: true,
            piper_length_scale: 1.0,
            piper_noise_scale: default_piper_noise(),
            piper_noise_w: default_piper_noise_w(),
            piper_sentence_silence_ms: default_piper_sentence_silence_ms(),
            cloud_provider: default_cloud_tts_provider(),
            cloud_base_url: default_cloud_tts_url(),
            cloud_model: default_cloud_tts_model(),
            cloud_voice: default_cloud_tts_voice(),
            cloud_stability: default_cloud_stability(),
            cloud_similarity: default_cloud_similarity(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioCaptureMode {
    #[default]
    Microphone,
    SystemLoopback,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VadConfig {
    pub enabled: bool,
    pub threshold: f32,
    pub min_speech_ms: u32,
    pub min_silence_ms: u32,
    pub max_segment_secs: u32,
    pub energy_gate_db: f32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold: 0.55,
            min_speech_ms: 300,
            min_silence_ms: 450,
            max_segment_secs: 12,
            energy_gate_db: -42.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub preferred_mic_device: Option<String>,
    pub preferred_loopback_device: Option<String>,
    pub preferred_output_device: Option<String>,
    pub transcribe_interval_ms: u32,
    pub vad: VadConfig,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            preferred_mic_device: None,
            preferred_loopback_device: None,
            preferred_output_device: None,
            transcribe_interval_ms: 400,
            vad: VadConfig::default(),
        }
    }
}

/// Which text stream live Speech-to-Speech TTS reads aloud.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum S2sSpeakSource {
    /// Speak translated text when translation is enabled (falls back to original if none).
    #[default]
    Translated,
    /// Always speak the original transcribed speech.
    Original,
}

impl S2sSpeakSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Translated => "Translated text (fallback: Original)",
            Self::Original => "Original transcript",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Translated => "Translated",
            Self::Original => "Original",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S2sConfig {
    pub enabled: bool,
    pub output_device: Option<String>,
    pub speed: f32,
    pub volume: f32,
    pub interrupt_previous: bool,
    #[serde(default)]
    pub speak_source: S2sSpeakSource,
}

impl Default for S2sConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            output_device: None,
            speed: 1.0,
            volume: 0.9,
            interrupt_previous: true,
            speak_source: S2sSpeakSource::Translated,
        }
    }
}

/// Speaker diarization method used to separate and group speakers in Live Capture and Batch Process.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum DiarizationMethod {
    /// Best available: Pyannote neural turn segmentation (when installed) paired with the
    /// voiced-frame Formant & Pitch voiceprint (per-cue in Batch). Falls back cleanly to
    /// Formant & Pitch voiceprint when Pyannote is not installed.
    #[default]
    Auto,
    /// Pure-Rust voiced-frame 8-band spectral formants + F0 pitch voiceprint (per-cue in Batch,
    /// volume-invariant, no extra neural model required).
    Voiceprint,
    /// Previous lightweight ZCR / RMS / high-frequency ratio acoustic matcher (per-chunk in Batch).
    Classic,
}

impl DiarizationMethod {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Voiceprint, Self::Classic];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Best)",
            Self::Voiceprint => "Voiceprint",
            Self::Classic => "Classic",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Voiceprint => "Voiceprint",
            Self::Classic => "Classic",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Auto => {
                "Uses Pyannote neural turn detection when installed, paired with the Formant & Pitch voiceprint."
            }
            Self::Voiceprint => {
                "Pure-Rust voiced-frame formant & pitch voiceprint (volume-invariant, per-cue in Batch, no extra model)."
            }
            Self::Classic => {
                "Lightweight acoustic matcher (ZCR / RMS / high-frequency ratio, per-chunk in Batch)."
            }
        }
    }
}

/// Per-ASR-profile speaker diarization tuning shared by Live Capture and Batch Process.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiarizationConfig {
    #[serde(default)]
    pub method: DiarizationMethod,
    #[serde(default = "default_diar_max_speakers")]
    pub max_speakers: usize,
    #[serde(default = "default_diar_threshold")]
    pub similarity_threshold: f32,
    #[serde(default = "default_true_cfg")]
    pub include_labels_in_export: bool,
}

impl DiarizationConfig {
    pub const MIN_MAX_SPEAKERS: usize = 1;
    pub const MAX_MAX_SPEAKERS: usize = 64;
    pub const MIN_SENSITIVITY: f32 = 0.10;
    pub const MAX_SENSITIVITY: f32 = 0.99;
}

fn default_diar_max_speakers() -> usize {
    6
}
fn default_diar_threshold() -> f32 {
    0.82
}

impl Default for DiarizationConfig {
    fn default() -> Self {
        Self {
            method: DiarizationMethod::default(),
            max_speakers: default_diar_max_speakers(),
            similarity_threshold: default_diar_threshold(),
            include_labels_in_export: true,
        }
    }
}
