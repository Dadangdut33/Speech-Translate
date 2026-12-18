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

/// Strongly typed translation engines (fixes #96 where Whisper model names leaked into translators).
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
}

impl TranslatorKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Google => "Google Translate",
            Self::DeepL => "DeepL (Free / Pro API)",
            Self::Yandex => "Yandex Translate",
            Self::LibreTranslate => "LibreTranslate",
            Self::MyMemory => "MyMemory",
            Self::MicrosoftBing => "Microsoft / Bing",
            Self::WhisperNativeToEnglish => "Whisper Direct (→ English)",
            Self::LlmOpenAiCompat => "AI / LLM (OpenAI / Gemini / Ollama)",
            Self::LocalOnnxNmt => "Offline ONNX NMT (NLLB / Opus-MT)",
        }
    }

    pub fn all() -> &'static [TranslatorKind] {
        &[
            Self::Google,
            Self::DeepL,
            Self::Yandex,
            Self::LibreTranslate,
            Self::MyMemory,
            Self::MicrosoftBing,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayConfig {
    pub always_on_top: bool,
    pub click_through: bool,
    pub opacity: f32,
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
            opacity: 0.88,
            font_family: "Segoe UI".into(),
            font_size: 20.0,
            text_color_hex: "#FFFFFF".into(),
            translated_color_hex: "#4CC2FF".into(),
            background_hex: "#141414".into(),
            show_speaker_badges: true,
            colorize_confidence: false,
            max_visible_lines: 4,
            width: 820.0,
            height: 170.0,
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

/// Resolved filesystem paths for config, models (customizable, fixes #80), exports, and logs.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
    pub exports_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve(custom_models_dir: Option<&str>, custom_exports_dir: Option<&str>) -> Self {
        let proj = ProjectDirs::from("com", "Dadangdut33", "SpeechTranslate");
        let (config_dir, data_dir) = if let Some(p) = proj {
            (p.config_dir().to_path_buf(), p.data_local_dir().to_path_buf())
        } else {
            let base = PathBuf::from(".speech-translate");
            (base.join("config"), base.join("data"))
        };

        let models_dir = custom_models_dir
            .filter(|s| !s.trim().is_empty() && *s != "auto")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("models"));
        let exports_dir = custom_exports_dir
            .filter(|s| !s.trim().is_empty() && *s != "auto")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("exports"));
        let logs_dir = data_dir.join("logs");

        Self {
            config_dir,
            data_dir,
            models_dir,
            exports_dir,
            logs_dir,
        }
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

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.config_dir)?;
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(&self.models_dir)?;
        std::fs::create_dir_all(&self.exports_dir)?;
        std::fs::create_dir_all(&self.logs_dir)?;
        Ok(())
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub config_version: u32,
    pub theme: ThemeMode,
    pub accent_color_hex: String,
    pub enable_mica_backdrop: bool,
    pub check_updates_on_start: bool,
    pub minimize_to_tray: bool,
    /// Custom models directory (`"auto"` uses XDG/AppData). Fixes #80 cleanly with `PathBuf`.
    pub models_dir: String,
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
            accent_color_hex: "#4CC2FF".into(),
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
