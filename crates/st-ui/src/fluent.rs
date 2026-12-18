use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::ThemeMode;

/// WinUI 3 / PyQt-Fluent-Widgets inspired semantic design tokens.
#[derive(Debug, Clone, Copy)]
pub struct FluentTheme {
    pub is_dark: bool,
    pub bg_base: Rgba,
    pub bg_layer: Rgba,
    pub bg_card: Rgba,
    pub bg_card_hover: Rgba,
    pub bg_input: Rgba,
    pub bg_nav: Rgba,
    pub border_subtle: Rgba,
    pub border_strong: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_text: Rgba,
    pub success: Rgba,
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
            bg_base: rgb(0x202020),
            bg_layer: rgb(0x272727),
            bg_card: rgb(0x2d2d2d),
            bg_card_hover: rgb(0x343434),
            bg_input: rgb(0x1b1b1b),
            bg_nav: rgb(0x1c1c1c),
            border_subtle: rgba(0xffffff14),
            border_strong: rgba(0xffffff26),
            text_primary: rgb(0xf5f5f5),
            text_secondary: rgb(0xc8c8c8),
            text_muted: rgb(0x949494),
            accent: rgb(0x4cc2ff),
            accent_hover: rgb(0x6cd0ff),
            accent_text: rgb(0x0b0b0b),
            success: rgb(0x6ccb5f),
            warning: rgb(0xfce100),
            danger: rgb(0xff6b7a),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_base: rgb(0xf3f3f3),
            bg_layer: rgb(0xf9f9f9),
            bg_card: rgb(0xffffff),
            bg_card_hover: rgb(0xf6f6f6),
            bg_input: rgb(0xffffff),
            bg_nav: rgb(0xededed),
            border_subtle: rgba(0x00000012),
            border_strong: rgba(0x00000024),
            text_primary: rgb(0x1a1a1a),
            text_secondary: rgb(0x4d4d4d),
            text_muted: rgb(0x767676),
            accent: rgb(0x0067c0),
            accent_hover: rgb(0x1975c5),
            accent_text: rgb(0xffffff),
            success: rgb(0x0f7b0f),
            warning: rgb(0x9d5d00),
            danger: rgb(0xc42b1c),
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

/// Signature PyQt-Fluent-Widgets elevated rounded card.
pub fn fluent_card(t: FluentTheme) -> Div {
    div()
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .rounded(px(8.0))
        .p(px(14.0))
}

/// Signature PyQt-Fluent-Widgets `SettingCard`: left title/subtitle + right control slot.
pub fn setting_card(
    t: FluentTheme,
    icon: &str,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    div()
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .rounded(px(8.0))
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded(px(6.0))
                        .bg(t.bg_layer)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .child(icon.to_string()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title.into()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(subtitle.into()),
                        ),
                ),
        )
        .child(control)
}

pub fn section_header(t: FluentTheme, title: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
        .mt(px(8.0))
        .mb(px(4.0))
        .child(title.into())
}

pub fn badge(bg_color: Rgba, fg_color: Rgba, label: impl Into<SharedString>) -> Div {
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(bg_color)
        .text_color(fg_color)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .child(label.into())
}

pub fn fluent_button_base(t: FluentTheme, primary: bool) -> Div {
    if primary {
        div()
            .px(px(14.0))
            .py(px(7.0))
            .rounded(px(6.0))
            .bg(t.accent)
            .text_color(t.accent_text)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(move |s| s.bg(t.accent_hover))
    } else {
        div()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .bg(t.bg_layer)
            .border_1()
            .border_color(t.border_strong)
            .text_color(t.text_primary)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(move |s| s.bg(t.bg_card_hover))
    }
}

pub fn fluent_switch_visual(t: FluentTheme, on: bool) -> Div {
    div()
        .w(px(40.0))
        .h(px(20.0))
        .rounded(px(999.0))
        .px(px(3.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .when(on, |d| {
            d.bg(t.accent)
                .justify_end()
                .child(div().w(px(14.0)).h(px(14.0)).rounded(px(999.0)).bg(t.accent_text))
        })
        .when(!on, |d| {
            d.bg(t.bg_input)
                .border_1()
                .border_color(t.border_strong)
                .justify_start()
                .child(div().w(px(12.0)).h(px(12.0)).rounded(px(999.0)).bg(t.text_muted))
        })
}
