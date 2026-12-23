use crate::model_spec::{ComputeDevice, ModelKind};
use crate::subtitle::ExportFormat;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Embedded `.github/FUNDING.yml` so the About page's Support This Project button links directly to your funding platforms.
pub const FUNDING_YML: &str = include_str!("../../../.github/FUNDING.yml");

/// Parameters matching `uliontse/translators` for the built-in free web translators.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WebTranslatorsParams {
    #[serde(default = "default_wt_timeout")]
    pub timeout_secs: f32,
    #[serde(default)]
    pub sleep_seconds: f32,
    #[serde(default = "default_wt_limit")]
    pub limit_of_length: usize,
    #[serde(default)]
    pub if_use_preacceleration: bool,
    #[serde(default)]
    pub if_ignore_limit_of_length: bool,
    #[serde(default = "default_true_cfg")]
    pub if_ignore_empty_query: bool,
    #[serde(default = "default_wt_freq")]
    pub update_session_after_freq: u32,
    #[serde(default = "default_wt_secs")]
    pub update_session_after_seconds: u32,
    #[serde(default)]
    pub is_detail_result: bool,
}

fn default_wt_timeout() -> f32 {
    15.0
}
fn default_wt_limit() -> usize {
    20_000
}
fn default_wt_freq() -> u32 {
    1000
}
fn default_wt_secs() -> u32 {
    1500
}

impl Default for WebTranslatorsParams {
    fn default() -> Self {
        Self {
            timeout_secs: 15.0,
            sleep_seconds: 0.0,
            limit_of_length: 20_000,
            if_use_preacceleration: false,
            if_ignore_limit_of_length: false,
            if_ignore_empty_query: true,
            update_session_after_freq: 1000,
            update_session_after_seconds: 1500,
            is_detail_result: false,
        }
    }
}

/// Named proxy collection with multi-line HTTP/HTTPS proxy pools & NO_PROXY exclusions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProxyCollection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub http_proxies: String,
    #[serde(default)]
    pub https_proxies: String,
    #[serde(default = "default_no_proxy")]
    pub no_proxy: String,
}

fn default_no_proxy() -> String {
    "localhost\n127.0.0.1".into()
}

impl Default for ProxyCollection {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Default".into(),
            http_proxies: String::new(),
            https_proxies: String::new(),
            no_proxy: default_no_proxy(),
        }
    }
}

/// Full proxy routing configuration (collections + per-method routing for Translation & ASR).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProxySettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_proxy_col_id")]
    pub active_collection_id: String,
    #[serde(default = "default_proxy_collections")]
    pub collections: Vec<ProxyCollection>,
    // Per-method routing ("default", "direct", or a collection id)
    #[serde(default = "default_proxy_col_id")]
    pub tl_default: String,
    #[serde(default = "default_use_tl")]
    pub tl_web_translators: String,
    #[serde(default = "default_use_tl")]
    pub tl_deepl: String,
    #[serde(default = "default_use_tl")]
    pub tl_libre: String,
    #[serde(default = "default_use_tl")]
    pub tl_openrouter: String,
    #[serde(default = "default_use_tl")]
    pub tl_openai_compat: String,
    #[serde(default = "default_proxy_col_id")]
    pub asr_default: String,
    #[serde(default = "default_use_asr")]
    pub asr_cloud: String,
    #[serde(default = "default_use_asr")]
    pub asr_downloads: String,
}

fn default_proxy_col_id() -> String {
    "default".into()
}
fn default_use_tl() -> String {
    "use_tl_default".into()
}
fn default_use_asr() -> String {
    "use_asr_default".into()
}
fn default_proxy_collections() -> Vec<ProxyCollection> {
    vec![ProxyCollection::default()]
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            active_collection_id: "default".into(),
            collections: default_proxy_collections(),
            tl_default: "default".into(),
            tl_web_translators: "use_tl_default".into(),
            tl_deepl: "use_tl_default".into(),
            tl_libre: "use_tl_default".into(),
            tl_openrouter: "use_tl_default".into(),
            tl_openai_compat: "use_tl_default".into(),
            asr_default: "default".into(),
            asr_cloud: "use_asr_default".into(),
            asr_downloads: "use_asr_default".into(),
        }
    }
}

impl ProxySettings {
    pub fn first_proxy_url(&self, collection_id: &str) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let resolved_id = match collection_id {
            "use_tl_default" => self.tl_default.as_str(),
            "use_asr_default" => self.asr_default.as_str(),
            other => other,
        };
        if resolved_id == "direct" || resolved_id.is_empty() {
            return None;
        }
        let col = self
            .collections
            .iter()
            .find(|c| c.id == resolved_id)
            .or_else(|| self.collections.first())?;
        col.https_proxies
            .lines()
            .chain(col.http_proxies.lines())
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(ToString::to_string)
    }
}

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
            enabled: true,
            sound_id: "soft_chime".into(),
            custom_path: String::new(),
        },
        SoundActionConfig {
            id: "translation_complete".into(),
            label: "Translation Complete".into(),
            enabled: true,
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
    #[serde(default)]
    pub compute_device: ComputeDevice,
    // Kokoro-ONNX
    #[serde(default = "default_kokoro_variant")]
    pub kokoro_variant: String,
    #[serde(default = "default_kokoro_voice")]
    pub default_voice: String,
    #[serde(default = "default_phonemizer")]
    pub phonemizer_lang: String,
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
    #[serde(default = "default_tts_speed")]
    pub piper_length_scale: f32,
    #[serde(default = "default_piper_noise")]
    pub piper_noise_scale: f32,
    // Edge TTS (Free Online Neural)
    #[serde(default = "default_edge_voice")]
    pub edge_voice: String,
    #[serde(default)]
    pub edge_rate_pct: i32,
    #[serde(default)]
    pub edge_pitch_hz: i32,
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
fn default_edge_voice() -> String {
    "en-US-AriaNeural".into()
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
            compute_device: ComputeDevice::Auto,
            kokoro_variant: default_kokoro_variant(),
            default_voice: default_kokoro_voice(),
            phonemizer_lang: default_phonemizer(),
            preview_lang: default_preview_lang(),
            speaking_speed: 1.0,
            system_voice: default_sys_voice(),
            system_rate: 1.0,
            system_pitch: 1.0,
            piper_voice_model: default_piper_voice(),
            piper_length_scale: 1.0,
            piper_noise_scale: default_piper_noise(),
            edge_voice: default_edge_voice(),
            edge_rate_pct: 0,
            edge_pitch_hz: 0,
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
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioCaptureMode {
    #[default]
    Microphone,
    SystemLoopback,
    Both,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OverlayMode {
    #[default]
    Bilingual,
    Separate,
    TranscribeOnly,
    TranslateOnly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnimationPreset {
    Off,
    Snappy,
    #[default]
    Standard,
    Smooth,
}

impl AnimationPreset {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Snappy => "Snappy (0.6x)",
            Self::Standard => "Standard (1.0x)",
            Self::Smooth => "Smooth (1.4x)",
        }
    }

    pub fn speed_multiplier(&self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Snappy => 0.6,
            Self::Standard => 1.0,
            Self::Smooth => 1.4,
        }
    }
}

/// Fine-grained UI motion configuration editable in Settings -> Animations.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AnimationConfig {
    #[serde(default = "default_true_cfg")]
    pub enabled: bool,
    #[serde(default)]
    pub preset: AnimationPreset,
    #[serde(default = "default_true_cfg")]
    pub page_transitions: bool,
    #[serde(default = "default_true_cfg")]
    pub nav_indicator_slide: bool,
    #[serde(default = "default_true_cfg")]
    pub sidebar_motion: bool,
    #[serde(default = "default_true_cfg")]
    pub popup_motion: bool,
    #[serde(default = "default_true_cfg")]
    pub micro_interactions: bool,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            preset: AnimationPreset::Standard,
            page_transitions: true,
            nav_indicator_slide: true,
            sidebar_motion: true,
            popup_motion: true,
            micro_interactions: true,
        }
    }
}

impl AnimationConfig {
    pub fn duration_ms(&self, base_ms: f32) -> f32 {
        if !self.enabled || self.preset == AnimationPreset::Off {
            0.0
        } else {
            (base_ms * self.preset.speed_multiplier()).max(16.0)
        }
    }
}

/// Auto-unload and memory management policy displayed in Settings -> Performance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerformancePolicy {
    #[serde(default = "default_true_cfg")]
    pub auto_unload_idle: bool,
    #[serde(default = "default_idle_mins")]
    pub idle_timeout_mins: u32,
    #[serde(default = "default_true_cfg")]
    pub auto_unload_asr: bool,
    #[serde(default = "default_true_cfg")]
    pub auto_unload_translation: bool,
    #[serde(default = "default_true_cfg")]
    pub auto_unload_tts: bool,
    #[serde(default)]
    pub preload_on_startup: bool,
    #[serde(default)]
    pub trim_memory_after_unload: bool,
}

/// Controls where managed local model runtimes (whisper.cpp CLI, ONNX Runtime shared library) are resolved from.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeResolutionMode {
    /// Use only runtimes installed in the app-managed `{runtimes_dir}`.
    #[default]
    AppOnly,
    /// Prefer app-managed `{runtimes_dir}`, then fall back to system PATH / standard OS locations.
    Auto,
    /// Use system-installed runtimes from PATH / standard OS locations only.
    System,
}

impl RuntimeResolutionMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AppOnly => "App-managed only",
            Self::Auto => "Auto (App then System)",
            Self::System => "System PATH only",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::AppOnly => {
                "Strictly load isolated runtime packs from your configured Runtimes folder."
            }
            Self::Auto => {
                "Check your configured Runtimes folder first, then fall back to system-installed binaries or libraries."
            }
            Self::System => {
                "Use whisper-cli or onnxruntime installed on the system PATH instead of downloading packs."
            }
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AppOnly => "app_only",
            Self::Auto => "auto",
            Self::System => "system",
        }
    }

    pub fn from_str_id(s: &str) -> Self {
        match s {
            "auto" => Self::Auto,
            "system" => Self::System,
            _ => Self::AppOnly,
        }
    }
}

fn default_idle_mins() -> u32 {
    10
}

impl PerformancePolicy {
    pub fn asr_idle_timeout(&self) -> Option<std::time::Duration> {
        (self.auto_unload_idle && self.auto_unload_asr && self.idle_timeout_mins > 0)
            .then(|| std::time::Duration::from_secs(u64::from(self.idle_timeout_mins) * 60))
    }
}

impl Default for PerformancePolicy {
    fn default() -> Self {
        Self {
            auto_unload_idle: true,
            idle_timeout_mins: 10,
            auto_unload_asr: true,
            auto_unload_translation: true,
            auto_unload_tts: true,
            preload_on_startup: false,
            trim_memory_after_unload: false,
        }
    }
}

/// Strongly typed translation engines including the 39-engine zero-key Free Web Translator pool.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum TranslatorKind {
    #[default]
    Google,
    DeepL,
    Yandex,
    LibreTranslate,
    MyMemory,
    MicrosoftBing,
    WhisperNativeToEnglish,
    LlmOpenAiCompat,
    LocalOnnxNmt,
    /// Any of the 39 zero-API-key free web translation providers (ported from `uliontse/translators`).
    WebFree {
        provider: String,
    },
}

impl TranslatorKind {
    pub fn label(&self) -> String {
        match self {
            Self::Google => "Google Translate (Free)".into(),
            Self::DeepL => "DeepL (API)".into(),
            Self::Yandex => "Yandex Translate".into(),
            Self::LibreTranslate => "LibreTranslate".into(),
            Self::MyMemory => "MyMemory (Free)".into(),
            Self::MicrosoftBing => "Microsoft / Bing (Free)".into(),
            Self::WhisperNativeToEnglish => "Whisper Direct (to English)".into(),
            Self::LlmOpenAiCompat => "AI / LLM (OpenAI / OpenRouter / Ollama)".into(),
            Self::LocalOnnxNmt => "Offline ONNX NMT (NLLB / Opus-MT)".into(),
            Self::WebFree { provider } => format!("Free Web · {provider}"),
        }
    }

    pub fn all() -> Vec<TranslatorKind> {
        vec![
            Self::Google,
            Self::MicrosoftBing,
            Self::MyMemory,
            Self::DeepL,
            Self::Yandex,
            Self::LibreTranslate,
            Self::WhisperNativeToEnglish,
            Self::LlmOpenAiCompat,
            Self::LocalOnnxNmt,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmProviderConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub system_prompt: String,
    pub context_window_cues: usize,
}

impl Default for LlmProviderConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.openai.com/v1".into(),
            api_key: String::new(),
            model: "gpt-4o-mini".into(),
            system_prompt: "Translate the following spoken subtitle lines accurately and naturally. Preserve tone and speaker names. Return only the translated lines.".into(),
            context_window_cues: 4,
        }
    }
}

fn default_fallback_chain() -> Vec<String> {
    vec![
        "google".into(),
        "bing".into(),
        "lingva".into(),
        "mymemory".into(),
        "deepl_web".into(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslatorConfig {
    pub deepl_api_key: String,
    pub deepl_use_pro: bool,
    pub yandex_api_key: String,
    pub yandex_folder_id: String,
    pub libre_url: String,
    pub libre_api_key: String,
    pub llm: LlmProviderConfig,
    pub http_proxy: String,
    pub enable_proxy: bool,
    /// Cloud ASR API keys keyed by setting name (e.g. "openai_api_key", "groq_api_key", "deepgram_api_key").
    #[serde(default)]
    pub cloud_api_keys: BTreeMap<String, String>,
    /// Automatic fallback sequence when a free web translator hits a rate limit.
    #[serde(default = "default_fallback_chain")]
    pub free_fallback_chain: Vec<String>,
    #[serde(default = "default_true_cfg")]
    pub enable_free_fallback: bool,
    /// Tunable parameters matching `uliontse/translators` for built-in free web translators.
    #[serde(default)]
    pub web_params: WebTranslatorsParams,
}

impl Default for TranslatorConfig {
    fn default() -> Self {
        let mut cloud_api_keys = BTreeMap::new();
        cloud_api_keys.insert("openai_api_key".into(), String::new());
        cloud_api_keys.insert("groq_api_key".into(), String::new());
        cloud_api_keys.insert("deepgram_api_key".into(), String::new());
        cloud_api_keys.insert("assemblyai_api_key".into(), String::new());
        cloud_api_keys.insert("elevenlabs_api_key".into(), String::new());
        cloud_api_keys.insert("custom_asr_api_key".into(), String::new());
        Self {
            deepl_api_key: String::new(),
            deepl_use_pro: false,
            yandex_api_key: String::new(),
            yandex_folder_id: String::new(),
            libre_url: "http://localhost:5000".into(),
            libre_api_key: String::new(),
            llm: LlmProviderConfig::default(),
            http_proxy: String::new(),
            enable_proxy: false,
            cloud_api_keys,
            free_fallback_chain: default_fallback_chain(),
            enable_free_fallback: true,
            web_params: WebTranslatorsParams::default(),
        }
    }
}

fn default_stream_interval_ms() -> u32 {
    850
}

fn default_main_max_segments() -> usize {
    50
}

fn default_main_max_words_per_line() -> usize {
    0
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

fn default_hover_opacity() -> f32 {
    0.85
}
fn default_border_opacity() -> f32 {
    0.45
}
fn default_border_hex() -> String {
    "#22D3EE".into()
}
fn default_sub_pill_bg() -> String {
    "#080808".into()
}
fn default_sub_pill_opacity() -> f32 {
    0.78
}
fn default_sub_pill_radius() -> f32 {
    6.0
}
fn default_sub_font_scale() -> f32 {
    1.15
}

/// Horizontal text alignment for subtitle lines in floating overlay windows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleTextAlign {
    Left,
    #[default]
    Center,
    Right,
}

impl SubtitleTextAlign {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
        }
    }
}

/// Speech/subtitle text post-processing applied before translation and display.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TextProcessingConfig {
    #[serde(default = "default_true_cfg")]
    pub enable_newline_replacement: bool,
    #[serde(default = "default_single_space")]
    pub newline_replacement: String,
    #[serde(default = "default_true_cfg")]
    pub collapse_whitespace: bool,
    #[serde(default = "default_true_cfg")]
    pub strip_bracket_tags: bool,
    #[serde(default)]
    pub auto_capitalize: bool,
    #[serde(default = "default_true_cfg")]
    pub normalize_punctuation: bool,
}

fn default_single_space() -> String {
    " ".into()
}

impl Default for TextProcessingConfig {
    fn default() -> Self {
        Self {
            enable_newline_replacement: true,
            newline_replacement: " ".into(),
            collapse_whitespace: true,
            strip_bracket_tags: true,
            auto_capitalize: false,
            normalize_punctuation: true,
        }
    }
}

/// Applies configured speech/subtitle cleanup transformations cleanly.
pub fn apply_text_processing(raw: &str, cfg: &TextProcessingConfig) -> String {
    let mut s = raw.to_string();
    if cfg.strip_bracket_tags {
        let mut out = String::with_capacity(s.len());
        let mut depth_sq = 0usize;
        let mut depth_paren = 0usize;
        for ch in s.chars() {
            match ch {
                '[' => depth_sq += 1,
                ']' if depth_sq > 0 => depth_sq -= 1,
                '(' if ch == '(' && depth_sq == 0 => {
                    // Only strip parenthetical stage notes like (music) or (laughter) below
                    depth_paren += 1;
                    out.push(ch);
                }
                ')' if depth_paren > 0 => {
                    depth_paren -= 1;
                    out.push(ch);
                }
                '♪' | '♫' | '♬' | '♩' => {}
                _ if depth_sq == 0 => out.push(ch),
                _ => {}
            }
        }
        // Remove common parenthetical sound cues while keeping real parenthetical speech
        for cue in [
            "(music)",
            "(Music)",
            "(MUSIC)",
            "(laughter)",
            "(Laughter)",
            "(applause)",
            "(Applause)",
            "(silence)",
            "(Silence)",
            "(sigh)",
            "(Sigh)",
            "(blank_audio)",
            "(BLANK_AUDIO)",
        ] {
            out = out.replace(cue, "");
        }
        s = out;
    }
    if cfg.enable_newline_replacement {
        s = s
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', &cfg.newline_replacement);
    }
    if cfg.collapse_whitespace {
        let mut collapsed = String::with_capacity(s.len());
        let mut prev_space = false;
        for ch in s.chars() {
            if ch == ' ' || ch == '\t' {
                if !prev_space {
                    collapsed.push(' ');
                }
                prev_space = true;
            } else {
                collapsed.push(ch);
                prev_space = false;
            }
        }
        s = collapsed;
    }
    if cfg.normalize_punctuation {
        for pat in [" .", " ,", " !", " ?", " ;", " :"] {
            let clean = pat.trim_start();
            while s.contains(pat) {
                s = s.replace(pat, clean);
            }
        }
    }
    s = s.trim().to_string();
    if cfg.auto_capitalize {
        let mut chars = s.chars();
        if let Some(first) = chars.next() {
            let up: String = first.to_uppercase().collect();
            s = format!("{up}{}", chars.as_str());
        }
    }
    s
}

/// Application file logging & rotation settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoggingConfig {
    #[serde(default = "default_true_cfg")]
    pub write_to_disk: bool,
    #[serde(default = "default_true_cfg")]
    pub suppress_third_party: bool,
    #[serde(default = "default_log_level")]
    pub log_level: String,
    #[serde(default = "default_rotation_days")]
    pub rotation_days: u32,
}

fn default_log_level() -> String {
    "INFO".into()
}
fn default_rotation_days() -> u32 {
    5
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            write_to_disk: true,
            suppress_third_party: true,
            log_level: default_log_level(),
            rotation_days: default_rotation_days(),
        }
    }
}

/// Windows elevation / hotkey compatibility preferences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct AdminConfig {
    #[serde(default)]
    pub always_request_admin: bool,
    #[serde(default)]
    pub warn_elevated_app: bool,
}

/// OS login autostart & background launch preferences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SystemIntegrationConfig {
    #[serde(default)]
    pub run_at_startup: bool,
    #[serde(default)]
    pub start_in_background: bool,
    #[serde(default)]
    pub run_admin_at_startup: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OverlayStyleKey {
    #[default]
    Combined,
    SeparateSource,
    SeparateTranslated,
}

impl OverlayStyleKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Combined => "Combined",
            Self::SeparateSource => "Separate: Captured",
            Self::SeparateTranslated => "Separate: Translated",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Combined => "Single window showing original and/or translated lines together.",
            Self::SeparateSource => "Dedicated window showing captured original speech only.",
            Self::SeparateTranslated => "Dedicated window showing translated subtitles only.",
        }
    }
}

/// Per-mode visual and interaction settings for a floating subtitle overlay window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OverlayAppearance {
    pub always_on_top: bool,
    pub click_through: bool,
    pub opacity: f32,
    #[serde(default = "default_hover_opacity")]
    pub hover_opacity: f32,
    #[serde(default = "default_border_opacity")]
    pub border_opacity: f32,
    #[serde(default = "default_border_hex")]
    pub border_color_hex: String,
    #[serde(default = "default_true_cfg")]
    pub show_controls_on_hover: bool,
    #[serde(default)]
    pub lock_position: bool,
    #[serde(default = "default_true_cfg")]
    pub show_toolbar: bool,
    #[serde(default)]
    pub subtitle_style_enabled: bool,
    #[serde(default = "default_sub_pill_bg")]
    pub subtitle_pill_bg_hex: String,
    #[serde(default = "default_sub_pill_opacity")]
    pub subtitle_pill_opacity: f32,
    #[serde(default = "default_sub_pill_radius")]
    pub subtitle_pill_radius: f32,
    #[serde(default = "default_true_cfg")]
    pub subtitle_center_align: bool,
    #[serde(default)]
    pub subtitle_text_align: SubtitleTextAlign,
    #[serde(default = "default_sub_font_scale")]
    pub subtitle_font_scale: f32,
    #[serde(default = "default_true_cfg")]
    pub subtitle_hide_border_idle: bool,
    pub font_family: String,
    pub font_size: f32,
    pub text_color_hex: String,
    pub translated_color_hex: String,
    pub background_hex: String,
    pub show_speaker_badges: bool,
    pub colorize_confidence: bool,
    #[serde(default)]
    pub max_words_per_line: usize,
    pub max_visible_lines: usize,
    pub width: f32,
    pub height: f32,
}

impl OverlayAppearance {
    pub fn default_combined() -> Self {
        Self {
            always_on_top: true,
            click_through: false,
            opacity: 0.78,
            hover_opacity: 0.90,
            border_opacity: 0.45,
            border_color_hex: "#22D3EE".into(),
            show_controls_on_hover: true,
            lock_position: false,
            show_toolbar: true,
            subtitle_style_enabled: false,
            subtitle_pill_bg_hex: default_sub_pill_bg(),
            subtitle_pill_opacity: default_sub_pill_opacity(),
            subtitle_pill_radius: default_sub_pill_radius(),
            subtitle_center_align: true,
            subtitle_text_align: SubtitleTextAlign::Center,
            subtitle_font_scale: default_sub_font_scale(),
            subtitle_hide_border_idle: true,
            font_family: "Segoe UI".into(),
            font_size: 20.0,
            text_color_hex: "#FFFFFF".into(),
            translated_color_hex: "#22D3EE".into(),
            background_hex: "#141414".into(),
            show_speaker_badges: true,
            colorize_confidence: false,
            max_words_per_line: 0,
            max_visible_lines: 4,
            width: 840.0,
            height: 210.0,
        }
    }

    pub fn default_separate_source() -> Self {
        Self {
            border_color_hex: "#94A3B8".into(),
            translated_color_hex: "#94A3B8".into(),
            max_visible_lines: 2,
            width: 720.0,
            height: 145.0,
            ..Self::default_combined()
        }
    }

    pub fn default_separate_translated() -> Self {
        Self {
            border_color_hex: "#22D3EE".into(),
            text_color_hex: "#22D3EE".into(),
            translated_color_hex: "#22D3EE".into(),
            max_visible_lines: 2,
            width: 720.0,
            height: 145.0,
            ..Self::default_combined()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayConfig {
    pub always_on_top: bool,
    pub click_through: bool,
    pub opacity: f32,
    #[serde(default = "default_hover_opacity")]
    pub hover_opacity: f32,
    #[serde(default = "default_border_opacity")]
    pub border_opacity: f32,
    #[serde(default = "default_border_hex")]
    pub border_color_hex: String,
    #[serde(default = "default_true_cfg")]
    pub show_controls_on_hover: bool,
    #[serde(default)]
    pub lock_position: bool,
    #[serde(default = "default_true_cfg")]
    pub pinned_frameless: bool,
    #[serde(default = "default_true_cfg")]
    pub show_toolbar: bool,
    /// Legacy persisted field retained for backward compatibility; toolbar compactness is now automatic by width.
    #[serde(default = "default_true_cfg")]
    pub compact_toolbar: bool,
    /// Quick YouTube-style caption mode: frameless transparent canvas with dark rounded caption pills hugging each line.
    #[serde(default)]
    pub subtitle_style_enabled: bool,
    #[serde(default = "default_sub_pill_bg")]
    pub subtitle_pill_bg_hex: String,
    #[serde(default = "default_sub_pill_opacity")]
    pub subtitle_pill_opacity: f32,
    #[serde(default = "default_sub_pill_radius")]
    pub subtitle_pill_radius: f32,
    #[serde(default = "default_true_cfg")]
    pub subtitle_center_align: bool,
    #[serde(default)]
    pub subtitle_text_align: SubtitleTextAlign,
    #[serde(default = "default_sub_font_scale")]
    pub subtitle_font_scale: f32,
    #[serde(default = "default_true_cfg")]
    pub subtitle_hide_border_idle: bool,
    pub font_family: String,
    pub font_size: f32,
    pub text_color_hex: String,
    pub translated_color_hex: String,
    pub background_hex: String,
    pub show_speaker_badges: bool,
    pub colorize_confidence: bool,
    #[serde(default)]
    pub max_words_per_line: usize,
    pub max_visible_lines: usize,
    pub width: f32,
    pub height: f32,
    /// Independent settings for the Separate mode's Captured (Source) window.
    #[serde(default)]
    pub separate_source: Option<OverlayAppearance>,
    /// Independent settings for the Separate mode's Translated window.
    #[serde(default)]
    pub separate_translated: Option<OverlayAppearance>,
}

impl OverlayConfig {
    pub fn combined_appearance(&self) -> OverlayAppearance {
        OverlayAppearance {
            always_on_top: self.always_on_top,
            click_through: self.click_through,
            opacity: self.opacity,
            hover_opacity: self.hover_opacity,
            border_opacity: self.border_opacity,
            border_color_hex: self.border_color_hex.clone(),
            show_controls_on_hover: self.show_controls_on_hover,
            lock_position: self.lock_position,
            show_toolbar: self.show_toolbar,
            subtitle_style_enabled: self.subtitle_style_enabled,
            subtitle_pill_bg_hex: self.subtitle_pill_bg_hex.clone(),
            subtitle_pill_opacity: self.subtitle_pill_opacity,
            subtitle_pill_radius: self.subtitle_pill_radius,
            subtitle_center_align: self.subtitle_center_align,
            subtitle_text_align: self.subtitle_text_align,
            subtitle_font_scale: self.subtitle_font_scale,
            subtitle_hide_border_idle: self.subtitle_hide_border_idle,
            font_family: self.font_family.clone(),
            font_size: self.font_size,
            text_color_hex: self.text_color_hex.clone(),
            translated_color_hex: self.translated_color_hex.clone(),
            background_hex: self.background_hex.clone(),
            show_speaker_badges: self.show_speaker_badges,
            colorize_confidence: self.colorize_confidence,
            max_words_per_line: self.max_words_per_line,
            max_visible_lines: self.max_visible_lines,
            width: self.width,
            height: self.height,
        }
    }

    pub fn set_combined_appearance(&mut self, a: OverlayAppearance) {
        self.always_on_top = a.always_on_top;
        self.click_through = a.click_through;
        self.opacity = a.opacity;
        self.hover_opacity = a.hover_opacity;
        self.border_opacity = a.border_opacity;
        self.border_color_hex = a.border_color_hex;
        self.show_controls_on_hover = a.show_controls_on_hover;
        self.lock_position = a.lock_position;
        self.show_toolbar = a.show_toolbar;
        self.subtitle_style_enabled = a.subtitle_style_enabled;
        self.subtitle_pill_bg_hex = a.subtitle_pill_bg_hex;
        self.subtitle_pill_opacity = a.subtitle_pill_opacity;
        self.subtitle_pill_radius = a.subtitle_pill_radius;
        self.subtitle_center_align = a.subtitle_text_align == SubtitleTextAlign::Center;
        self.subtitle_text_align = a.subtitle_text_align;
        self.subtitle_font_scale = a.subtitle_font_scale;
        self.subtitle_hide_border_idle = a.subtitle_hide_border_idle;
        self.font_family = a.font_family;
        self.font_size = a.font_size;
        self.text_color_hex = a.text_color_hex;
        self.translated_color_hex = a.translated_color_hex;
        self.background_hex = a.background_hex;
        self.show_speaker_badges = a.show_speaker_badges;
        self.colorize_confidence = a.colorize_confidence;
        self.max_visible_lines = a.max_visible_lines;
        self.max_words_per_line = a.max_words_per_line;
        self.width = a.width;
        self.height = a.height;
    }

    pub fn appearance_for(&self, key: OverlayStyleKey) -> OverlayAppearance {
        match key {
            OverlayStyleKey::Combined => self.combined_appearance(),
            OverlayStyleKey::SeparateSource => self
                .separate_source
                .clone()
                .unwrap_or_else(OverlayAppearance::default_separate_source),
            OverlayStyleKey::SeparateTranslated => self
                .separate_translated
                .clone()
                .unwrap_or_else(OverlayAppearance::default_separate_translated),
        }
    }

    pub fn update_appearance<F: FnOnce(&mut OverlayAppearance)>(
        &mut self,
        key: OverlayStyleKey,
        f: F,
    ) {
        let mut a = self.appearance_for(key);
        f(&mut a);
        match key {
            OverlayStyleKey::Combined => self.set_combined_appearance(a),
            OverlayStyleKey::SeparateSource => self.separate_source = Some(a),
            OverlayStyleKey::SeparateTranslated => self.separate_translated = Some(a),
        }
    }

    pub fn reset_appearance(&mut self, key: OverlayStyleKey) {
        match key {
            OverlayStyleKey::Combined => {
                self.set_combined_appearance(OverlayAppearance::default_combined())
            }
            OverlayStyleKey::SeparateSource => {
                self.separate_source = Some(OverlayAppearance::default_separate_source())
            }
            OverlayStyleKey::SeparateTranslated => {
                self.separate_translated = Some(OverlayAppearance::default_separate_translated())
            }
        }
    }

    pub fn copy_appearance_to_all(&mut self, from: OverlayStyleKey) {
        let src = self.appearance_for(from);
        self.set_combined_appearance(src.clone());
        self.separate_source = Some(src.clone());
        self.separate_translated = Some(src);
    }
}

impl Default for OverlayConfig {
    fn default() -> Self {
        let c = OverlayAppearance::default_combined();
        Self {
            always_on_top: c.always_on_top,
            click_through: c.click_through,
            opacity: c.opacity,
            hover_opacity: c.hover_opacity,
            border_opacity: c.border_opacity,
            border_color_hex: c.border_color_hex,
            show_controls_on_hover: c.show_controls_on_hover,
            lock_position: c.lock_position,
            pinned_frameless: true,
            show_toolbar: c.show_toolbar,
            compact_toolbar: true,
            subtitle_style_enabled: c.subtitle_style_enabled,
            subtitle_pill_bg_hex: c.subtitle_pill_bg_hex,
            subtitle_pill_opacity: c.subtitle_pill_opacity,
            subtitle_pill_radius: c.subtitle_pill_radius,
            subtitle_center_align: c.subtitle_center_align,
            subtitle_text_align: c.subtitle_text_align,
            subtitle_font_scale: c.subtitle_font_scale,
            subtitle_hide_border_idle: c.subtitle_hide_border_idle,
            font_family: c.font_family,
            font_size: c.font_size,
            text_color_hex: c.text_color_hex,
            translated_color_hex: c.translated_color_hex,
            background_hex: c.background_hex,
            show_speaker_badges: c.show_speaker_badges,
            colorize_confidence: c.colorize_confidence,
            max_words_per_line: c.max_words_per_line,
            max_visible_lines: c.max_visible_lines,
            width: c.width,
            height: c.height,
            separate_source: Some(OverlayAppearance::default_separate_source()),
            separate_translated: Some(OverlayAppearance::default_separate_translated()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShortcutConfig {
    pub enabled: bool,
    pub toggle_record: String,
    pub toggle_overlay: String,
    #[serde(default = "default_hk_qc")]
    pub toggle_quick_control: String,
    pub toggle_click_through: String,
    pub clear_subtitles: String,
    pub switch_input_mode: String,
    pub toggle_s2s_mute: String,
    #[serde(default = "default_hotkey_entries")]
    pub entries: Vec<crate::custom_tasks::HotkeyTaskEntry>,
    #[serde(default = "default_true_sc")]
    pub notify_when_not_ready: bool,
}

fn default_hotkey_entries() -> Vec<crate::custom_tasks::HotkeyTaskEntry> {
    crate::custom_tasks::HotkeyTaskEntry::default_entries()
}

fn default_hk_qc() -> String {
    "Alt+Shift+Q".into()
}

fn default_true_sc() -> bool {
    true
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            toggle_record: "Alt+Shift+R".into(),
            toggle_overlay: "Alt+Shift+O".into(),
            toggle_quick_control: default_hk_qc(),
            toggle_click_through: "Alt+Shift+S".into(),
            clear_subtitles: "Alt+Shift+X".into(),
            switch_input_mode: "Alt+Shift+M".into(),
            toggle_s2s_mute: "Alt+Shift+T".into(),
            entries: default_hotkey_entries(),
            notify_when_not_ready: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcConfig {
    pub enabled: bool,
    pub socket_name: String,
    pub enable_obs_http_bridge: bool,
    pub obs_bridge_port: u16,
}

impl Default for IpcConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            socket_name: "speech-translate-v2".into(),
            enable_obs_http_bridge: false,
            obs_bridge_port: 17865,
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

/// Speaker diarization tuning shared by Live Capture and Batch Process.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiarizationConfig {
    #[serde(default = "default_diar_max_speakers")]
    pub max_speakers: usize,
    #[serde(default = "default_diar_threshold")]
    pub similarity_threshold: f32,
    #[serde(default = "default_true_cfg")]
    pub include_labels_in_export: bool,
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
            max_speakers: default_diar_max_speakers(),
            similarity_threshold: default_diar_threshold(),
            include_labels_in_export: true,
        }
    }
}

/// Tiny bootstrap pointer stored in the OS default config folder so the user can move the entire
/// application base directory (`{base_dir}`) anywhere (including portable folders or secondary drives).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapConfig {
    pub base_dir: String,
    #[serde(default)]
    pub portable: bool,
}

impl BootstrapConfig {
    pub fn bootstrap_file() -> PathBuf {
        if let Some(proj) = ProjectDirs::from("com", "Dadangdut33", "SpeechTranslate") {
            proj.config_dir().join("bootstrap.json")
        } else {
            PathBuf::from(".speech-translate").join("bootstrap.json")
        }
    }

    pub fn default_base_dir() -> PathBuf {
        if let Some(proj) = ProjectDirs::from("com", "Dadangdut33", "SpeechTranslate") {
            proj.data_local_dir().to_path_buf()
        } else {
            PathBuf::from(".speech-translate")
        }
    }

    pub fn load_or_default() -> Self {
        let file = Self::bootstrap_file();
        if file.exists() {
            if let Ok(raw) = std::fs::read_to_string(&file) {
                if let Ok(cfg) = serde_json::from_str::<BootstrapConfig>(&raw) {
                    if !cfg.base_dir.trim().is_empty() {
                        return cfg;
                    }
                }
            }
        }
        Self {
            base_dir: Self::default_base_dir().display().to_string(),
            portable: false,
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let file = Self::bootstrap_file();
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(file, json)
    }
}

/// Unified directory hierarchy following `{base_dir}/{feature}/{sub}` by default,
/// with optional per-directory overrides.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub base_dir: PathBuf,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub runtimes_dir: PathBuf,
    pub models_dir: PathBuf,
    pub hallucinations_dir: PathBuf,
    pub exports_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve(custom_models_dir: Option<&str>, custom_exports_dir: Option<&str>) -> Self {
        let boot = BootstrapConfig::load_or_default();
        Self::resolve_from_base(
            PathBuf::from(boot.base_dir),
            custom_models_dir,
            custom_exports_dir,
        )
    }

    pub fn resolve_from_base(
        base_dir: PathBuf,
        custom_models_dir: Option<&str>,
        custom_exports_dir: Option<&str>,
    ) -> Self {
        Self::resolve_from_base_with_overrides(
            base_dir,
            custom_models_dir,
            custom_exports_dir,
            None,
            None,
            None,
            None,
        )
    }

    pub fn resolve_from_base_with_overrides(
        base_dir: PathBuf,
        custom_models_dir: Option<&str>,
        custom_exports_dir: Option<&str>,
        custom_runtimes_dir: Option<&str>,
        custom_hallucinations_dir: Option<&str>,
        custom_cache_dir: Option<&str>,
        custom_logs_dir: Option<&str>,
    ) -> Self {
        let pick = |ov: Option<&str>, default_sub: &str| {
            ov.filter(|s| !s.trim().is_empty() && *s != "auto")
                .map(PathBuf::from)
                .unwrap_or_else(|| base_dir.join(default_sub))
        };
        let config_dir = base_dir.join("config");
        let runtimes_dir = pick(custom_runtimes_dir, "runtimes");
        let models_dir = pick(custom_models_dir, "models");
        let hallucinations_dir = pick(custom_hallucinations_dir, "hallucinations");
        let exports_dir = pick(custom_exports_dir, "exports");
        let logs_dir = pick(custom_logs_dir, "logs");
        let cache_dir = pick(custom_cache_dir, "cache");

        Self {
            data_dir: base_dir.clone(),
            base_dir,
            config_dir,
            runtimes_dir,
            models_dir,
            hallucinations_dir,
            exports_dir,
            logs_dir,
            cache_dir,
        }
    }

    pub fn db_file(&self) -> PathBuf {
        self.base_dir.join("speech_translate.db")
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn user_models_file(&self) -> PathBuf {
        self.config_dir.join("user_models.json")
    }

    pub fn profiles_file(&self) -> PathBuf {
        self.config_dir.join("profiles.json")
    }

    pub fn runtime_subdir(&self, runtime_name: &str) -> PathBuf {
        self.runtimes_dir.join(runtime_name)
    }

    pub fn model_subdir(&self, kind: ModelKind) -> PathBuf {
        let sub = match kind {
            ModelKind::Asr => "asr",
            ModelKind::Vad => "vad",
            ModelKind::Alignment => "alignment",
            ModelKind::Diarization => "diarization",
            ModelKind::TranslationNmt => "nmt",
            ModelKind::Tts => "tts",
        };
        self.models_dir.join(sub)
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for d in [
            &self.base_dir,
            &self.config_dir,
            &self.runtimes_dir,
            &self.models_dir,
            &self.hallucinations_dir,
            &self.exports_dir,
            &self.logs_dir,
            &self.cache_dir,
        ] {
            std::fs::create_dir_all(d)?;
        }
        for sub in ["asr", "vad", "alignment", "diarization", "nmt", "tts"] {
            let _ = std::fs::create_dir_all(self.models_dir.join(sub));
        }
        for rt in ["whisper", "onnx"] {
            let _ = std::fs::create_dir_all(self.runtimes_dir.join(rt));
        }
        for ex in ["subtitles", "audio"] {
            let _ = std::fs::create_dir_all(self.exports_dir.join(ex));
        }
        Ok(())
    }

    /// Updates `bootstrap.json` to point at `new_base` and ensures the directory hierarchy exists.
    pub fn set_base_dir(new_base: &Path) -> std::io::Result<Self> {
        let boot = BootstrapConfig {
            base_dir: new_base.display().to_string(),
            portable: false,
        };
        boot.save()?;
        let paths = Self::resolve_from_base(new_base.to_path_buf(), None, None);
        paths.ensure_dirs()?;
        Ok(paths)
    }
}

fn default_lang_auto() -> String {
    "auto".into()
}
fn default_lang_en() -> String {
    "en".into()
}
fn default_true_cfg() -> bool {
    true
}
fn default_split_ratio() -> f32 {
    0.50
}
fn default_auto_dir() -> String {
    "auto".into()
}
fn default_win_width() -> f32 {
    1240.0
}
fn default_win_height() -> f32 {
    760.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoPreviewConfig {
    pub quality: PreviewQuality,
    pub rate: PreviewRate,
    pub hide_captions: bool,
    pub hide_video: bool,
    pub dimming: u8,
    pub caption_backdrop: bool,
    pub show_stats: bool,
}

impl Default for VideoPreviewConfig {
    fn default() -> Self {
        Self {
            quality: PreviewQuality::default(),
            rate: PreviewRate::default(),
            hide_captions: false,
            hide_video: false,
            dimming: 0,
            caption_backdrop: true,
            show_stats: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewQuality {
    Original,
    Draft,
    #[default]
    Balanced,
    High,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewRate {
    Original,
    Five,
    Ten,
    #[default]
    Twenty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub video_preview: VideoPreviewConfig,
    #[serde(default = "default_true_cfg")]
    pub confirm_transcription: bool,
    pub config_version: u32,
    pub theme: ThemeMode,
    /// Empty follows the platform UI font.
    #[serde(default)]
    pub ui_font_family: String,
    pub accent_color_hex: String,
    pub enable_mica_backdrop: bool,
    #[serde(default = "default_true_cfg")]
    pub check_updates_on_start: bool,
    #[serde(default = "default_true_cfg")]
    pub close_to_tray: bool,
    pub minimize_to_tray: bool,
    /// Display vector country/language flags in language dropdowns & triggers.
    #[serde(default = "default_true_cfg")]
    pub show_language_flags: bool,
    /// Display ISO language codes (e.g. `[EN]`, `[JA]`) next to language names.
    #[serde(default = "default_true_cfg")]
    pub show_language_codes: bool,
    /// Default initial window width when `remember_window_size` is off or no saved size exists.
    #[serde(default = "default_win_width")]
    pub initial_window_width: f32,
    /// Default initial window height when `remember_window_size` is off or no saved size exists.
    #[serde(default = "default_win_height")]
    pub initial_window_height: f32,
    /// Remember previous main window size, position, maximized, and fullscreen state across restarts.
    #[serde(default = "default_true_cfg")]
    pub remember_window_size: bool,
    #[serde(default)]
    pub last_window_width: Option<f32>,
    #[serde(default)]
    pub last_window_height: Option<f32>,
    #[serde(default)]
    pub last_window_x: Option<f32>,
    #[serde(default)]
    pub last_window_y: Option<f32>,
    #[serde(default)]
    pub last_window_maximized: bool,
    #[serde(default)]
    pub last_window_fullscreen: bool,
    /// Optional override for models dir (`"auto"` follows `{base_dir}/models`).
    pub models_dir: String,
    /// Optional override for exports dir (`"auto"` follows `{base_dir}/exports`).
    pub exports_dir: String,
    /// Optional override for runtimes dir (`"auto"` follows `{base_dir}/runtimes`).
    #[serde(default = "default_auto_dir")]
    pub runtimes_dir: String,
    /// Controls whether model runtimes resolve from `{runtimes_dir}`, system PATH, or both.
    #[serde(default)]
    pub runtime_resolution_mode: RuntimeResolutionMode,
    /// Optional override for hallucination filter packs dir (`"auto"` follows `{base_dir}/hallucinations`).
    #[serde(default = "default_auto_dir")]
    pub hallucinations_dir: String,
    /// Optional override for cache dir (`"auto"` follows `{base_dir}/cache`).
    #[serde(default = "default_auto_dir")]
    pub cache_dir: String,
    /// Optional override for logs dir (`"auto"` follows `{base_dir}/logs`).
    #[serde(default = "default_auto_dir")]
    pub logs_dir: String,
    pub huggingface_mirror: String,
    pub export_formats: Vec<ExportFormat>,
    pub enable_hallucination_filter: bool,
    pub enable_repetition_removal: bool,
    #[serde(default = "default_lang_auto")]
    pub source_language: String,
    #[serde(default = "default_lang_en")]
    pub target_language: String,
    #[serde(default)]
    pub capture_mode: AudioCaptureMode,
    #[serde(default = "default_true_sc")]
    pub merge_both_inputs: bool,
    #[serde(default)]
    pub overlay_mode: OverlayMode,
    #[serde(default = "default_true_cfg")]
    pub enable_transcribe: bool,
    #[serde(default = "default_true_cfg")]
    pub enable_translate: bool,
    /// Vertical split ratio (`0.2..=0.8`) between the Transcribed and Translated panes.
    #[serde(default = "default_split_ratio")]
    pub transcribe_split_ratio: f32,
    #[serde(default)]
    pub animations: AnimationConfig,
    #[serde(default)]
    pub performance: PerformancePolicy,
    #[serde(default)]
    pub proxy: ProxySettings,
    #[serde(default)]
    pub sound: SoundFeedbackConfig,
    #[serde(default)]
    pub tts_studio: TtsStudioSettings,
    #[serde(default)]
    pub nmt_offline: NmtOfflineSettings,
    /// Per-ASR-engine to translation-provider language key overrides (`"{asr}:{tl}:{code}" -> "{override}"`).
    #[serde(default)]
    pub language_key_overrides: BTreeMap<String, String>,
    pub audio: AudioConfig,
    pub translator: TranslatorConfig,
    pub overlay: OverlayConfig,
    pub shortcuts: ShortcutConfig,
    pub ipc: IpcConfig,
    pub s2s: S2sConfig,
    #[serde(default)]
    pub diarization: DiarizationConfig,
    #[serde(default)]
    pub text_processing: TextProcessingConfig,
    #[serde(default)]
    pub logging: LoggingConfig,
    #[serde(default)]
    pub admin: AdminConfig,
    #[serde(default)]
    pub system_integration: SystemIntegrationConfig,
    #[serde(default)]
    pub notify_on_minimize_to_tray: bool,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default = "default_true_cfg")]
    pub audio_meter_expanded: bool,
    #[serde(default = "default_true_cfg")]
    pub quick_control_always_on_top: bool,
    #[serde(default = "default_true_cfg")]
    pub auto_pip_quick_control: bool,
    #[serde(default = "default_true_cfg")]
    pub true_live_streaming: bool,
    #[serde(default = "default_stream_interval_ms")]
    pub streaming_interval_ms: u32,
    #[serde(default = "default_main_max_segments")]
    pub main_max_visible_segments: usize,
    #[serde(default = "default_main_max_words_per_line")]
    pub main_max_words_per_line: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: 2,
            video_preview: Default::default(),
            confirm_transcription: true,
            theme: ThemeMode::Dark,
            ui_font_family: String::new(),
            accent_color_hex: "#22D3EE".into(),
            enable_mica_backdrop: true,
            check_updates_on_start: true,
            close_to_tray: true,
            minimize_to_tray: false,
            show_language_flags: true,
            show_language_codes: true,
            initial_window_width: default_win_width(),
            initial_window_height: default_win_height(),
            remember_window_size: true,
            last_window_width: None,
            last_window_height: None,
            last_window_x: None,
            last_window_y: None,
            last_window_maximized: false,
            last_window_fullscreen: false,
            models_dir: "auto".into(),
            exports_dir: "auto".into(),
            runtimes_dir: "auto".into(),
            runtime_resolution_mode: RuntimeResolutionMode::AppOnly,
            hallucinations_dir: "auto".into(),
            cache_dir: "auto".into(),
            logs_dir: "auto".into(),
            huggingface_mirror: "https://huggingface.co".into(),
            export_formats: vec![
                ExportFormat::Srt,
                ExportFormat::Vtt,
                ExportFormat::Txt,
                ExportFormat::Json,
            ],
            enable_hallucination_filter: true,
            enable_repetition_removal: true,
            source_language: "auto".into(),
            target_language: "en".into(),
            capture_mode: AudioCaptureMode::Microphone,
            merge_both_inputs: true,
            overlay_mode: OverlayMode::Bilingual,
            enable_transcribe: true,
            enable_translate: true,
            transcribe_split_ratio: 0.50,
            animations: AnimationConfig::default(),
            performance: PerformancePolicy::default(),
            proxy: ProxySettings::default(),
            sound: SoundFeedbackConfig::default(),
            tts_studio: TtsStudioSettings::default(),
            nmt_offline: NmtOfflineSettings::default(),
            language_key_overrides: BTreeMap::new(),
            audio: AudioConfig::default(),
            translator: TranslatorConfig::default(),
            overlay: OverlayConfig::default(),
            shortcuts: ShortcutConfig::default(),
            ipc: IpcConfig::default(),
            s2s: S2sConfig::default(),
            diarization: DiarizationConfig::default(),
            text_processing: TextProcessingConfig::default(),
            logging: LoggingConfig::default(),
            admin: AdminConfig::default(),
            system_integration: SystemIntegrationConfig::default(),
            notify_on_minimize_to_tray: false,
            onboarding_completed: false,
            audio_meter_expanded: true,
            quick_control_always_on_top: true,
            auto_pip_quick_control: true,
            true_live_streaming: true,
            streaming_interval_ms: default_stream_interval_ms(),
            main_max_visible_segments: default_main_max_segments(),
            main_max_words_per_line: default_main_max_words_per_line(),
        }
    }
}

impl AppConfig {
    pub fn load_or_create(path: &Path) -> Self {
        if path.exists() {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                    return cfg;
                }
            }
        }
        let cfg = Self::default();
        let _ = cfg.save(path);
        cfg
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    pub fn paths(&self) -> AppPaths {
        let boot = BootstrapConfig::load_or_default();
        AppPaths::resolve_from_base_with_overrides(
            PathBuf::from(boot.base_dir),
            Some(&self.models_dir),
            Some(&self.exports_dir),
            Some(&self.runtimes_dir),
            Some(&self.hallucinations_dir),
            Some(&self.cache_dir),
            Some(&self.logs_dir),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_processing_cleans_tags_newlines_whitespace_and_punctuation() {
        let cfg = TextProcessingConfig {
            auto_capitalize: true,
            ..Default::default()
        };
        let cleaned = apply_text_processing(
            "  [Music]  hello\n  world ,  how are you ? (laughter) ",
            &cfg,
        );
        assert_eq!(cleaned, "Hello world, how are you?");
    }
}
