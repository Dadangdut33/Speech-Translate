use crate::model_spec::ModelKind;
use crate::subtitle::ExportFormat;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

fn default_idle_mins() -> u32 {
    10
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
    WebFree { provider: String },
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
        }
    }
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
    pub font_family: String,
    pub font_size: f32,
    pub text_color_hex: String,
    pub translated_color_hex: String,
    pub background_hex: String,
    pub show_speaker_badges: bool,
    pub colorize_confidence: bool,
    pub max_visible_lines: usize,
    pub width: f32,
    pub height: f32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            always_on_top: true,
            click_through: false,
            opacity: 0.78,
            hover_opacity: 0.90,
            border_opacity: 0.45,
            border_color_hex: "#22D3EE".into(),
            show_controls_on_hover: true,
            lock_position: false,
            pinned_frameless: true,
            show_toolbar: true,
            font_family: "Segoe UI".into(),
            font_size: 20.0,
            text_color_hex: "#FFFFFF".into(),
            translated_color_hex: "#22D3EE".into(),
            background_hex: "#141414".into(),
            show_speaker_badges: true,
            colorize_confidence: false,
            max_visible_lines: 4,
            width: 840.0,
            height: 210.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutConfig {
    pub enabled: bool,
    pub toggle_record: String,
    pub toggle_overlay: String,
    pub toggle_click_through: String,
    pub clear_subtitles: String,
    pub switch_input_mode: String,
    pub toggle_s2s_mute: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            toggle_record: "Alt+Shift+R".into(),
            toggle_overlay: "Alt+Shift+O".into(),
            toggle_click_through: "Alt+Shift+S".into(),
            clear_subtitles: "Alt+Shift+X".into(),
            switch_input_mode: "Alt+Shift+M".into(),
            toggle_s2s_mute: "Alt+Shift+T".into(),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S2sConfig {
    pub enabled: bool,
    pub output_device: Option<String>,
    pub speed: f32,
    pub volume: f32,
    pub interrupt_previous: bool,
}

impl Default for S2sConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            output_device: None,
            speed: 1.0,
            volume: 0.9,
            interrupt_previous: true,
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
        Self::resolve_from_base(PathBuf::from(boot.base_dir), custom_models_dir, custom_exports_dir)
    }

    pub fn resolve_from_base(
        base_dir: PathBuf,
        custom_models_dir: Option<&str>,
        custom_exports_dir: Option<&str>,
    ) -> Self {
        let config_dir = base_dir.join("config");
        let runtimes_dir = base_dir.join("runtimes");
        let models_dir = custom_models_dir
            .filter(|s| !s.trim().is_empty() && *s != "auto")
            .map(PathBuf::from)
            .unwrap_or_else(|| base_dir.join("models"));
        let hallucinations_dir = base_dir.join("hallucinations");
        let exports_dir = custom_exports_dir
            .filter(|s| !s.trim().is_empty() && *s != "auto")
            .map(PathBuf::from)
            .unwrap_or_else(|| base_dir.join("exports"));
        let logs_dir = base_dir.join("logs");
        let cache_dir = base_dir.join("cache");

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub config_version: u32,
    pub theme: ThemeMode,
    pub accent_color_hex: String,
    pub enable_mica_backdrop: bool,
    pub check_updates_on_start: bool,
    pub minimize_to_tray: bool,
    /// Optional override for models dir (`"auto"` follows `{base_dir}/models`).
    pub models_dir: String,
    /// Optional override for exports dir (`"auto"` follows `{base_dir}/exports`).
    pub exports_dir: String,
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
    pub audio: AudioConfig,
    pub translator: TranslatorConfig,
    pub overlay: OverlayConfig,
    pub shortcuts: ShortcutConfig,
    pub ipc: IpcConfig,
    pub s2s: S2sConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: 2,
            theme: ThemeMode::Dark,
            accent_color_hex: "#22D3EE".into(),
            enable_mica_backdrop: true,
            check_updates_on_start: true,
            minimize_to_tray: false,
            models_dir: "auto".into(),
            exports_dir: "auto".into(),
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
            overlay_mode: OverlayMode::Bilingual,
            enable_transcribe: true,
            enable_translate: true,
            transcribe_split_ratio: 0.50,
            animations: AnimationConfig::default(),
            performance: PerformancePolicy::default(),
            audio: AudioConfig::default(),
            translator: TranslatorConfig::default(),
            overlay: OverlayConfig::default(),
            shortcuts: ShortcutConfig::default(),
            ipc: IpcConfig::default(),
            s2s: S2sConfig::default(),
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
        AppPaths::resolve(Some(&self.models_dir), Some(&self.exports_dir))
    }
}
