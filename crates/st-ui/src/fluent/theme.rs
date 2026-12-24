pub use gpui_fluent_widgets::{
    FluentTheme, ThemeColor, ThemeMode as FwThemeMode, interface_font, parse_hex_color,
    sync_interface_font,
};
use st_core::ThemeMode;

/// Converts `st_core::ThemeMode` into `gpui_fluent_widgets::ThemeMode`.
#[inline]
pub fn to_fw_theme_mode(mode: ThemeMode) -> FwThemeMode {
    match mode {
        ThemeMode::Dark => FwThemeMode::Dark,
        ThemeMode::Light => FwThemeMode::Light,
        ThemeMode::System => FwThemeMode::System,
    }
}

/// Resolves a `FluentTheme` from `st_core::ThemeMode`.
#[inline]
pub fn theme_from_mode(mode: ThemeMode) -> FluentTheme {
    FluentTheme::from_mode(to_fw_theme_mode(mode))
}
