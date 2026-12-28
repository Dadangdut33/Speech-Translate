use super::default_true_cfg;
use serde::{Deserialize, Serialize};

fn default_status_refresh_secs() -> u32 {
    5
}

/// Configuration for the bottom hardware telemetry & active profile status bar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct StatusBarConfig {
    /// Show the bottom status bar inside the main window.
    #[serde(default = "default_true_cfg")]
    pub show_status_bar: bool,
    /// Open Setup log for model downloads and runtime changes, then close it when idle.
    #[serde(default = "default_true_cfg")]
    pub auto_show_setup_log: bool,
    /// Periodic hardware telemetry refresh interval in seconds (`0` = manual / on-inference only).
    #[serde(default = "default_status_refresh_secs")]
    pub refresh_interval_secs: u32,
    /// Optional custom status bar text template. Empty uses the built-in hardware readout.
    /// Placeholders: `{accel}`, `{gpu}`, `{cpu}`, `{cores}`, `{vram}`, `{vram_used}`, `{vram_total}`,
    /// `{util}`, `{ram}`, `{ram_used}`, `{ram_total}`, `{rtf}`, `{model}`, `{asr}`, `{tts}`, `{status}`.
    #[serde(default)]
    pub custom_format: String,
    /// Show the active ASR profile name on the right side of the status bar.
    #[serde(default = "default_true_cfg")]
    pub show_active_profile: bool,
}

impl Default for StatusBarConfig {
    fn default() -> Self {
        Self {
            show_status_bar: true,
            auto_show_setup_log: true,
            refresh_interval_secs: default_status_refresh_secs(),
            custom_format: String::new(),
            show_active_profile: true,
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

/// Cross-platform OS window backdrop material.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum WindowBackdrop {
    Opaque,
    #[default]
    Mica,
    MicaAlt,
    Acrylic,
    Transparent,
}

impl WindowBackdrop {
    pub const ALL: [Self; 5] = [
        Self::Opaque,
        Self::Mica,
        Self::MicaAlt,
        Self::Acrylic,
        Self::Transparent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Opaque => "Opaque",
            Self::Mica => "Mica",
            Self::MicaAlt => "Mica Alt",
            Self::Acrylic => "Acrylic",
            Self::Transparent => "Transparent",
        }
    }

    pub fn platform_note(self) -> &'static str {
        match self {
            Self::Opaque => "Solid Fluent surface across Windows, macOS, and Linux.",
            Self::Mica => {
                "Windows 11 native DWM Mica (maps to AppKit Vibrancy on macOS & compositor blur on Linux)."
            }
            Self::MicaAlt => {
                "Windows 11 native DWM Mica Alt / Tabbed (maps to Vibrancy on macOS & blur on Linux)."
            }
            Self::Acrylic => {
                "Frosted translucent Acrylic blur on Windows, Vibrancy on macOS, and compositor blur on Linux."
            }
            Self::Transparent => {
                "Per-pixel alpha transparent surface across Windows DirectComposition, macOS, and Linux."
            }
        }
    }
}

/// Frame-rate pacing policy for smooth scrolling and driven UI motion.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MaxFpsPolicy {
    #[default]
    FollowMonitor,
    Custom(u32),
    Uncapped,
}

/// Smooth mouse-wheel scroll easing curve.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SmoothScrollCurve {
    #[default]
    Quadratic,
    Cosine,
    Linear,
    Constant,
    NoSmooth,
}

impl SmoothScrollCurve {
    pub const ALL: [Self; 4] = [Self::Quadratic, Self::Cosine, Self::Linear, Self::Constant];

    pub fn label(self) -> &'static str {
        match self {
            Self::Quadratic => "Quadratic",
            Self::Cosine => "Cosine",
            Self::Linear => "Linear",
            Self::Constant => "Constant",
            Self::NoSmooth => "Instant",
        }
    }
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
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default)]
    pub max_fps: MaxFpsPolicy,
    #[serde(default = "default_true_cfg")]
    pub smooth_scrolling: bool,
    #[serde(default)]
    pub smooth_scroll_mode: SmoothScrollCurve,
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
            reduce_motion: false,
            max_fps: MaxFpsPolicy::FollowMonitor,
            smooth_scrolling: true,
            smooth_scroll_mode: SmoothScrollCurve::Quadratic,
        }
    }
}

impl AnimationConfig {
    pub fn duration_ms(&self, base_ms: f32) -> f32 {
        if !self.enabled || self.reduce_motion || self.preset == AnimationPreset::Off {
            0.0
        } else {
            (base_ms * self.preset.speed_multiplier()).max(16.0)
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
fn default_overlay_words_per_line() -> usize {
    10
}
fn default_overlay_visible_lines() -> usize {
    3
}

/// Horizontal text alignment for subtitle lines in floating overlay windows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleTextAlign {
    #[default]
    Left,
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
    #[serde(default)]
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
    #[serde(default = "default_overlay_words_per_line")]
    pub max_words_per_line: usize,
    #[serde(default = "default_overlay_visible_lines")]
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
            subtitle_center_align: false,
            subtitle_text_align: SubtitleTextAlign::default(),
            subtitle_font_scale: default_sub_font_scale(),
            subtitle_hide_border_idle: true,
            font_family: "Segoe UI".into(),
            font_size: 20.0,
            text_color_hex: "#FFFFFF".into(),
            translated_color_hex: "#22D3EE".into(),
            background_hex: "#141414".into(),
            show_speaker_badges: true,
            colorize_confidence: false,
            max_words_per_line: default_overlay_words_per_line(),
            max_visible_lines: default_overlay_visible_lines(),
            width: 840.0,
            height: 210.0,
        }
    }

    pub fn default_separate_source() -> Self {
        Self {
            border_color_hex: "#94A3B8".into(),
            translated_color_hex: "#94A3B8".into(),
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
    #[serde(default)]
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
    #[serde(default = "default_overlay_words_per_line")]
    pub max_words_per_line: usize,
    #[serde(default = "default_overlay_visible_lines")]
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
