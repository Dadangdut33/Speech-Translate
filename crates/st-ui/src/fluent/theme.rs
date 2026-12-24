use gpui::*;
use st_core::ThemeMode;

struct InterfaceFont {
    requested: String,
    family: SharedString,
}

impl Global for InterfaceFont {}

pub(crate) fn interface_font(cx: &App) -> SharedString {
    cx.try_global::<InterfaceFont>()
        .map(|f| f.family.clone())
        .unwrap_or_else(|| ".SystemUIFont".into())
}

pub(crate) fn sync_interface_font(requested: String, window: &Window, cx: &mut App) {
    if cx
        .try_global::<InterfaceFont>()
        .is_some_and(|font| font.requested == requested)
    {
        return;
    }
    let family =
        if !requested.is_empty() && window.text_system().all_font_names().contains(&requested) {
            requested.clone().into()
        } else {
            ".SystemUIFont".into()
        };
    cx.set_global(InterfaceFont { requested, family });
    cx.refresh_windows();
}

/// Exact PyQt-Fluent-Widgets / Screen Translate semantic palette & design tokens.
#[derive(Debug, Clone, Copy)]
pub struct FluentTheme {
    pub is_dark: bool,
    pub bg_window: Rgba,
    pub bg_canvas: Rgba,
    pub bg_card: Rgba,
    pub bg_control: Rgba,
    pub bg_control_hover: Rgba,
    pub bg_input: Rgba,
    pub bg_popup: Rgba,
    pub border_subtle: Rgba,
    pub border_control: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_text: Rgba,
    pub success: Rgba,
    pub success_bg: Rgba,
    pub success_border: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
}

impl FluentTheme {
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark | ThemeMode::System => Self::dark(),
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_window: rgb(0x202020),
            bg_canvas: rgb(0x272727),
            bg_card: rgb(0x2b2b2b),
            bg_control: rgb(0x323232),
            bg_control_hover: rgb(0x3b3b3b),
            bg_input: rgb(0x242424),
            bg_popup: rgb(0x2c2c2c),
            border_subtle: rgb(0x333333),
            border_control: rgb(0x434343),
            text_primary: rgb(0xf2f2f2),
            text_secondary: rgb(0xc7c7c7),
            text_muted: rgb(0x8c8c8c),
            accent: rgb(0x22d3ee),
            accent_hover: rgb(0x38e2fa),
            accent_text: rgb(0x071318),
            success: rgb(0x4ade80),
            success_bg: rgba(0x22c55e1c),
            success_border: rgba(0x22c55e66),
            warning: rgb(0xfacc15),
            danger: rgb(0xf87171),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_window: rgb(0xf3f3f3),
            bg_canvas: rgb(0xfafafa),
            bg_card: rgb(0xffffff),
            bg_control: rgb(0xf4f4f4),
            bg_control_hover: rgb(0xeaeaea),
            bg_input: rgb(0xffffff),
            bg_popup: rgb(0xffffff),
            border_subtle: rgb(0xe2e2e2),
            border_control: rgb(0xd0d0d0),
            text_primary: rgb(0x181818),
            text_secondary: rgb(0x4a4a4a),
            text_muted: rgb(0x737373),
            accent: rgb(0x0078d4),
            accent_hover: rgb(0x106ebe),
            accent_text: rgb(0xffffff),
            success: rgb(0x15803d),
            success_bg: rgba(0x15803d16),
            success_border: rgba(0x15803d55),
            warning: rgb(0xb45309),
            danger: rgb(0xdc2626),
        }
    }
}

pub fn parse_hex_color(hex: &str, fallback: Rgba) -> Rgba {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let Ok(val) = u32::from_str_radix(clean, 16) {
            return rgb(val);
        }
    }
    fallback
}
