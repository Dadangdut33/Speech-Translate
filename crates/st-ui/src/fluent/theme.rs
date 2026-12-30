use gpui::{Pixels, SharedString, Size, TitlebarOptions, Window, WindowBounds, WindowOptions};
pub use gpui_fluent_widgets::{
    AnimationPreset as FwAnimationPreset, FluentMotion, FluentScrollConfig, FluentSkin,
    FluentSkinSet, FluentTheme, FluentTitleBarConfig, MaxFps, SmoothMode, ThemeColor,
    ThemeMode as FwThemeMode, WindowBackdrop as FwWindowBackdrop, apply_window_backdrop,
    detect_monitor_refresh_hz, fluent_frameless_title_bar, fluent_frameless_window,
    fluent_frameless_window_options_with_backdrop, interface_font, parse_hex_color,
    resolve_theme_mode, sync_interface_font, system_theme_mode, theme_for_window,
};
use st_core::{
    AnimationConfig, AnimationPreset, AppConfig, MaxFpsPolicy, SmoothScrollCurve, ThemeMode,
    WindowBackdrop,
};

/// Built-in skin palette family descriptors shown in Settings -> Appearance.
pub const SKIN_FAMILIES: &[(&str, &str)] = &[
    ("default", "Default"),
    ("nord", "Nord"),
    ("solarized", "Solarized"),
    ("ocean", "Ocean / Celadon"),
    ("gold", "Gold / Paper"),
    ("catppuccin", "Catppuccin"),
    ("dracula", "Dracula"),
    ("gruvbox", "Gruvbox"),
    ("monochrome", "Monochrome"),
];

/// Curated accent swatches offered in Settings -> Appearance when custom accent is enabled.
pub const ACCENT_SWATCHES: &[(&str, &str)] = &[
    ("#22D3EE", "Cyan"),
    ("#0078D4", "Fluent Blue"),
    ("#6366F1", "Indigo"),
    ("#A855F7", "Purple"),
    ("#F43F5E", "Rose"),
    ("#F97316", "Orange"),
    ("#FACC15", "Amber"),
    ("#10B981", "Emerald"),
];

/// Converts `st_core::ThemeMode` into `gpui_fluent_widgets::ThemeMode`.
#[inline]
pub fn to_fw_theme_mode(mode: ThemeMode) -> FwThemeMode {
    match mode {
        ThemeMode::Dark => FwThemeMode::Dark,
        ThemeMode::Light => FwThemeMode::Light,
        ThemeMode::System => FwThemeMode::System,
    }
}

/// Converts `st_core::WindowBackdrop` into `gpui_fluent_widgets::WindowBackdrop`.
#[inline]
pub fn to_fw_backdrop(backdrop: WindowBackdrop) -> FwWindowBackdrop {
    match backdrop {
        WindowBackdrop::Opaque => FwWindowBackdrop::Opaque,
        WindowBackdrop::Mica => FwWindowBackdrop::Mica,
        WindowBackdrop::MicaAlt => FwWindowBackdrop::MicaAlt,
        WindowBackdrop::Acrylic => FwWindowBackdrop::Acrylic,
        WindowBackdrop::Transparent => FwWindowBackdrop::Transparent,
    }
}

/// Converts `st_core::MaxFpsPolicy` into `gpui_fluent_widgets::MaxFps`.
#[inline]
pub fn to_fw_max_fps(policy: MaxFpsPolicy) -> MaxFps {
    match policy {
        MaxFpsPolicy::FollowMonitor => MaxFps::FollowMonitor,
        MaxFpsPolicy::Custom(fps) => MaxFps::Custom(fps),
        MaxFpsPolicy::Uncapped => MaxFps::Uncapped,
    }
}

/// Converts `st_core::SmoothScrollCurve` into `gpui_fluent_widgets::SmoothMode`.
#[inline]
pub fn to_fw_smooth_mode(curve: SmoothScrollCurve) -> SmoothMode {
    match curve {
        SmoothScrollCurve::Quadratic => SmoothMode::Quadratic,
        SmoothScrollCurve::Cosine => SmoothMode::Cosine,
        SmoothScrollCurve::Linear => SmoothMode::Linear,
        SmoothScrollCurve::Constant => SmoothMode::Constant,
        SmoothScrollCurve::NoSmooth => SmoothMode::NoSmooth,
    }
}

/// Converts `st_core::AnimationConfig` into integrated `gpui_fluent_widgets::FluentMotion`.
#[inline]
pub fn to_fw_motion(cfg: &AnimationConfig) -> FluentMotion {
    let preset = if !cfg.enabled || cfg.reduce_motion {
        FwAnimationPreset::Off
    } else {
        match cfg.preset {
            AnimationPreset::Off => FwAnimationPreset::Off,
            AnimationPreset::Snappy => FwAnimationPreset::Snappy,
            AnimationPreset::Standard => FwAnimationPreset::Standard,
            AnimationPreset::Smooth => FwAnimationPreset::Smooth,
        }
    };
    FluentMotion {
        enabled: cfg.enabled && !cfg.reduce_motion && cfg.preset != AnimationPreset::Off,
        preset,
        reduce_motion: cfg.reduce_motion || !cfg.enabled,
        max_fps: to_fw_max_fps(cfg.max_fps),
    }
}

/// Converts `st_core::AnimationConfig` scroll fields into `gpui_fluent_widgets::FluentScrollConfig`.
#[inline]
pub fn to_fw_scroll(cfg: &AnimationConfig) -> FluentScrollConfig {
    FluentScrollConfig {
        smooth: cfg.smooth_scrolling,
        mode: to_fw_smooth_mode(cfg.smooth_scroll_mode),
    }
}

/// Normalizes a persisted skin key (`theme_skin`) to one of the UI family keys.
pub fn skin_family_key(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "nord" | "nord-dark" | "nord-light" => "nord",
        "solarized" | "solarized-dark" | "solarized-light" => "solarized",
        "ocean" | "deep-ocean" | "celadon" => "ocean",
        "gold" | "dark-gold" | "paper-ink" => "gold",
        "catppuccin" | "catppuccin-mocha" | "catppuccin-latte" => "catppuccin",
        "dracula" | "dracula-dark" => "dracula",
        "gruvbox" | "gruvbox-dark" => "gruvbox",
        "monochrome" | "mono-dark" | "mono-light" => "monochrome",
        _ => "default",
    }
}

/// Resolves the concrete `FluentSkinSet` for a skin key and effective dark/light polarity.
pub fn resolve_skin_set(raw_skin: &str, is_dark: bool) -> FluentSkinSet {
    let key = raw_skin.trim().to_lowercase();
    for set in FluentSkinSet::ALL {
        if set.skin().id == key {
            // Pair dark/light counterparts cleanly when polarity flips.
            return pair_skin_for_polarity(*set, is_dark);
        }
    }
    match (skin_family_key(&key), is_dark) {
        ("nord", true) => FluentSkinSet::NordDark,
        ("nord", false) => FluentSkinSet::NordLight,
        ("solarized", true) => FluentSkinSet::SolarizedDark,
        ("solarized", false) => FluentSkinSet::SolarizedLight,
        ("ocean", true) => FluentSkinSet::DeepOcean,
        ("ocean", false) => FluentSkinSet::Celadon,
        ("gold", true) => FluentSkinSet::DarkGold,
        ("gold", false) => FluentSkinSet::PaperInk,
        ("catppuccin", true) => FluentSkinSet::CatppuccinMocha,
        ("catppuccin", false) => FluentSkinSet::CatppuccinLatte,
        ("dracula", true) => FluentSkinSet::DraculaDark,
        ("dracula", false) => FluentSkinSet::CatppuccinLatte,
        ("gruvbox", true) => FluentSkinSet::GruvboxDark,
        ("gruvbox", false) => FluentSkinSet::PaperInk,
        ("monochrome", true) => FluentSkinSet::MonochromeDark,
        ("monochrome", false) => FluentSkinSet::MonochromeLight,
        (_, true) => FluentSkinSet::DefaultDark,
        (_, false) => FluentSkinSet::DefaultLight,
    }
}

fn pair_skin_for_polarity(set: FluentSkinSet, is_dark: bool) -> FluentSkinSet {
    match (set, is_dark) {
        (FluentSkinSet::NordDark | FluentSkinSet::NordLight, true) => FluentSkinSet::NordDark,
        (FluentSkinSet::NordDark | FluentSkinSet::NordLight, false) => FluentSkinSet::NordLight,
        (FluentSkinSet::SolarizedDark | FluentSkinSet::SolarizedLight, true) => {
            FluentSkinSet::SolarizedDark
        }
        (FluentSkinSet::SolarizedDark | FluentSkinSet::SolarizedLight, false) => {
            FluentSkinSet::SolarizedLight
        }
        (FluentSkinSet::DeepOcean | FluentSkinSet::Celadon, true) => FluentSkinSet::DeepOcean,
        (FluentSkinSet::DeepOcean | FluentSkinSet::Celadon, false) => FluentSkinSet::Celadon,
        (FluentSkinSet::DarkGold | FluentSkinSet::PaperInk, true) => FluentSkinSet::DarkGold,
        (FluentSkinSet::DarkGold | FluentSkinSet::PaperInk, false) => FluentSkinSet::PaperInk,
        (FluentSkinSet::CatppuccinMocha | FluentSkinSet::CatppuccinLatte, true) => {
            FluentSkinSet::CatppuccinMocha
        }
        (FluentSkinSet::CatppuccinMocha | FluentSkinSet::CatppuccinLatte, false) => {
            FluentSkinSet::CatppuccinLatte
        }
        (FluentSkinSet::MonochromeDark | FluentSkinSet::MonochromeLight, true) => {
            FluentSkinSet::MonochromeDark
        }
        (FluentSkinSet::MonochromeDark | FluentSkinSet::MonochromeLight, false) => {
            FluentSkinSet::MonochromeLight
        }
        (FluentSkinSet::DraculaDark, true) => FluentSkinSet::DraculaDark,
        (FluentSkinSet::DraculaDark, false) => FluentSkinSet::CatppuccinLatte,
        (FluentSkinSet::GruvboxDark, true) => FluentSkinSet::GruvboxDark,
        (FluentSkinSet::GruvboxDark, false) => FluentSkinSet::PaperInk,
        (_, true) => FluentSkinSet::DefaultDark,
        (_, false) => FluentSkinSet::DefaultLight,
    }
}

/// Resolves the complete `FluentTheme` (skin, Follow System polarity, custom accent, backdrop,
/// motion + MaxFps, and smooth scroll config) for an active GPUI window.
pub fn resolve_app_theme(cfg: &AppConfig, window: &Window) -> FluentTheme {
    let resolved_mode = resolve_theme_mode(to_fw_theme_mode(cfg.theme), window);
    resolve_app_theme_for_polarity(cfg, resolved_mode != FwThemeMode::Light)
}

/// Resolves the complete `FluentTheme` without a `Window` handle (`ThemeMode::System` defaults to Dark).
pub fn resolve_app_theme_headless(cfg: &AppConfig) -> FluentTheme {
    resolve_app_theme_for_polarity(cfg, cfg.theme != ThemeMode::Light)
}

fn resolve_app_theme_for_polarity(cfg: &AppConfig, is_dark: bool) -> FluentTheme {
    let skin = resolve_skin_set(&cfg.theme_skin, is_dark).skin();
    let mut t = FluentTheme::from_skin(skin)
        .with_backdrop(to_fw_backdrop(cfg.window_backdrop))
        .with_motion(to_fw_motion(&cfg.animations))
        .with_scroll(to_fw_scroll(&cfg.animations));
    if cfg.use_custom_accent {
        let custom = parse_hex_color(&cfg.accent_color_hex, t.accent);
        t = t.with_accent(custom);
    }
    t
}

/// Comparable key used to detect real theme/motion/scroll changes so text inputs only receive
/// `set_theme(t, cx)` when values actually change (avoiding per-frame re-render loops).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeSyncKey {
    pub is_dark: bool,
    pub skin: String,
    pub use_custom_accent: bool,
    pub accent_hex: String,
    pub backdrop: WindowBackdrop,
    pub motion_enabled: bool,
    pub motion_preset: AnimationPreset,
    pub reduce_motion: bool,
    pub max_fps: MaxFpsPolicy,
    pub smooth_scrolling: bool,
    pub smooth_scroll_mode: SmoothScrollCurve,
}

impl ThemeSyncKey {
    pub fn from_config(cfg: &AppConfig, is_dark: bool) -> Self {
        Self {
            is_dark,
            skin: cfg.theme_skin.clone(),
            use_custom_accent: cfg.use_custom_accent,
            accent_hex: cfg.accent_color_hex.clone(),
            backdrop: cfg.window_backdrop,
            motion_enabled: cfg.animations.enabled,
            motion_preset: cfg.animations.preset,
            reduce_motion: cfg.animations.reduce_motion,
            max_fps: cfg.animations.max_fps,
            smooth_scrolling: cfg.animations.smooth_scrolling,
            smooth_scroll_mode: cfg.animations.smooth_scroll_mode,
        }
    }
}

/// Builds GPUI `WindowOptions` honoring `cfg.custom_window_frame` and `cfg.window_backdrop`.
pub fn app_window_options(
    cfg: &AppConfig,
    title: impl Into<SharedString>,
    window_bounds: WindowBounds,
    min_size: Option<Size<Pixels>>,
    show: bool,
    focus: bool,
) -> WindowOptions {
    let backdrop = to_fw_backdrop(cfg.window_backdrop);
    if cfg.custom_window_frame {
        let mut opts =
            fluent_frameless_window_options_with_backdrop(title, window_bounds, min_size, backdrop);
        opts.show = show;
        opts.focus = focus;
        opts
    } else {
        WindowOptions {
            window_bounds: Some(window_bounds),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            window_background: backdrop.to_gpui_appearance(),
            window_min_size: min_size,
            show,
            focus,
            ..Default::default()
        }
    }
}

/// Background color for secondary window bodies wrapped in [`wrap_secondary_window`].
///
/// When the frameless Fluent shell is active, `fluent_frameless_window` already paints
/// `t.canvas_bg()` behind the content pane, so returning transparent avoids double-compositing
/// semi-transparent Mica/Acrylic/Transparent backdrops.
#[inline]
pub fn secondary_body_bg(t: FluentTheme, frameless: bool, window: &Window) -> gpui::Rgba {
    if frameless && !window.is_fullscreen() {
        gpui::rgba(0x00000000)
    } else {
        t.chrome_bg()
    }
}

/// Wraps a secondary desktop window's content in `fluent_frameless_window` + `fluent_frameless_title_bar`
/// when `frameless` is `true` and the window is not fullscreen.
pub fn wrap_secondary_window(
    t: FluentTheme,
    window: &Window,
    frameless: bool,
    icon: &'static str,
    title: impl Into<SharedString>,
    body: impl gpui::IntoElement,
) -> gpui::AnyElement {
    use gpui::IntoElement;
    if frameless && !window.is_fullscreen() {
        let is_max = window.is_maximized();
        let tb = fluent_frameless_title_bar(
            t,
            is_max,
            FluentTitleBarConfig::new(title)
                .with_icon(icon)
                .with_height(32.0),
            None,
            None,
        );
        fluent_frameless_window(t, is_max, tb, None, body, None).into_any_element()
    } else {
        body.into_any_element()
    }
}
