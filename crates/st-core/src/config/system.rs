use super::default_true_cfg;
use super::network::WebTranslatorsParams;
use crate::model_spec::ModelKind;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
    30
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
            idle_timeout_mins: 30,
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
    Argos,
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
            Self::Argos => "Argos Translate".into(),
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
            Self::Argos,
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
    /// Resolved at dispatch, never persisted in profiles or backups.
    #[serde(skip)]
    pub offline: Option<(
        AppPaths,
        super::NmtOfflineSettings,
        super::RuntimeResolutionMode,
    )>,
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
            offline: None,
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
    /// Open a separate Windows console for the desktop application at startup.
    #[serde(default)]
    pub show_console: bool,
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
            show_console: false,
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
