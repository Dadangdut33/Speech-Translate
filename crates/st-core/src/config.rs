mod appearance;
mod media;
mod network;
mod system;

pub use appearance::*;
pub use media::*;
pub use network::*;
pub use system::*;

use crate::subtitle::ExportFormat;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Embedded `.github/FUNDING.yml` so the About page's Support This Project button links directly to your funding platforms.
pub const FUNDING_YML: &str = include_str!("../../../.github/FUNDING.yml");

pub const MIN_STREAM_INTERVAL_MS: u32 = 100;
pub const MAX_STREAM_INTERVAL_MS: u32 = 2500;

pub fn stream_interval_ms(value: u32) -> u32 {
    value.clamp(MIN_STREAM_INTERVAL_MS, MAX_STREAM_INTERVAL_MS)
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

fn default_lang_auto() -> String {
    "auto".into()
}
fn default_lang_en() -> String {
    "en".into()
}
pub(super) fn default_true_cfg() -> bool {
    true
}

fn default_split_ratio() -> f32 {
    0.50
}
fn default_auto_dir() -> String {
    "auto".into()
}
fn default_theme_skin() -> String {
    "default".into()
}
fn default_win_width() -> f32 {
    1240.0
}
fn default_win_height() -> f32 {
    760.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewCaptionSource {
    /// Show both subtitle and translation tracks in separate non-merged layers.
    #[default]
    Both,
    /// Show original subtitle track(s) only.
    SubtitleOnly,
    /// Show translation track(s) only.
    TranslationOnly,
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
    pub caption_source: PreviewCaptionSource,
    pub show_other_tracks: bool,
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
            caption_source: PreviewCaptionSource::Both,
            show_other_tracks: true,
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
    /// Built-in Fluent skin palette family (`"default"`, `"nord"`, `"solarized"`, `"ocean"`,
    /// `"gold"`, `"catppuccin"`, `"dracula"`, `"gruvbox"`, `"monochrome"`, or explicit skin id).
    #[serde(default = "default_theme_skin")]
    pub theme_skin: String,
    /// Empty follows the platform UI font.
    #[serde(default)]
    pub ui_font_family: String,
    pub accent_color_hex: String,
    /// When `true`, overrides the active skin's default accent color with `accent_color_hex`.
    #[serde(default)]
    pub use_custom_accent: bool,
    /// Cross-platform OS window backdrop material (`Opaque`, `Mica`, `MicaAlt`, `Acrylic`, `Transparent`).
    #[serde(default)]
    pub window_backdrop: WindowBackdrop,
    /// Use the client-drawn frameless Fluent window shell (title bar + caption controls).
    #[serde(default = "default_true_cfg")]
    pub custom_window_frame: bool,
    #[serde(default = "default_true_cfg")]
    pub check_updates_on_start: bool,
    #[serde(default = "default_true_cfg")]
    pub show_changelog_after_update: bool,
    /// Highest installed version acknowledged on this installation. Excluded from backups.
    #[serde(default)]
    pub last_changelog_version: Option<String>,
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
    #[serde(default = "default_true_cfg")]
    pub merge_both_inputs: bool,
    #[serde(default)]
    pub overlay_mode: OverlayMode,
    #[serde(default)]
    pub open_subtitles_on_capture: bool,
    #[serde(default)]
    pub open_subtitles_on_launch: bool,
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
    pub status_bar: StatusBarConfig,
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
    /// Empty selects the latest stable Argos release at install time.
    #[serde(default)]
    pub argos_version: String,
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
    /// Send provisional text to the active translator in addition to finalized speech.
    #[serde(default)]
    pub translate_predictions: bool,
    #[serde(default = "default_true_cfg")]
    pub enable_model_warming: bool,
    #[serde(default = "default_true_cfg")]
    pub warm_local_translation: bool,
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
            theme_skin: "default".into(),
            ui_font_family: String::new(),
            accent_color_hex: "#22D3EE".into(),
            use_custom_accent: false,
            window_backdrop: WindowBackdrop::Mica,
            custom_window_frame: true,
            check_updates_on_start: true,
            show_changelog_after_update: true,
            last_changelog_version: None,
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
            open_subtitles_on_capture: false,
            open_subtitles_on_launch: false,
            enable_transcribe: true,
            enable_translate: true,
            transcribe_split_ratio: 0.50,
            animations: AnimationConfig::default(),
            status_bar: StatusBarConfig::default(),
            performance: PerformancePolicy::default(),
            proxy: ProxySettings::default(),
            sound: SoundFeedbackConfig::default(),
            tts_studio: TtsStudioSettings::default(),
            nmt_offline: NmtOfflineSettings::default(),
            argos_version: String::new(),
            language_key_overrides: BTreeMap::new(),
            audio: AudioConfig::default(),
            translator: TranslatorConfig::default(),
            overlay: OverlayConfig::default(),
            shortcuts: ShortcutConfig::default(),
            ipc: IpcConfig::default(),
            s2s: S2sConfig::default(),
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
            translate_predictions: false,
            enable_model_warming: true,
            warm_local_translation: true,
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

    pub fn translation_settings(&self, paths: &AppPaths) -> TranslatorConfig {
        let mut cfg = self.translator.clone();
        cfg.offline = Some((
            paths.clone(),
            self.nmt_offline.clone(),
            self.runtime_resolution_mode,
        ));
        cfg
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
