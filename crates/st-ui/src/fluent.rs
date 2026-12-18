use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::ThemeMode;

/// Exact PyQt-Fluent-Widgets / Screen Translate v3.8.0 semantic palette & tokens.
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

    /// Exact dark charcoal + electric cyan Fluent palette matching Screen Translate v3.8.0.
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

/// Crisp monochrome Fluent SVG icon helper (14–16px standard).
pub fn fluent_icon(name: &str, size_px: f32, color: Rgba) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size_px))
        .text_color(color)
        .flex_shrink_0()
}

/// Group container card matching Screen Translate's subtle rounded dark panels.
pub fn group_box(t: FluentTheme) -> Div {
    div()
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .rounded(px(6.0))
        .p(px(14.0))
}

/// PyQt-Fluent-Widgets SettingCard (monochrome icon + title + subtitle + right control).
pub fn setting_card(
    t: FluentTheme,
    icon_name: &str,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    div()
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .rounded(px(6.0))
        .px(px(14.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(fluent_icon(icon_name, 16.0, t.text_secondary))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title.into()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(subtitle.into()),
                        ),
                ),
        )
        .child(control)
}

/// Compact `32x32` monochrome icon toolbar button (exact match to Screen Translate Image #1).
pub fn toolbar_icon_btn(t: FluentTheme, icon_name: &str, active: bool) -> Div {
    div()
        .w(px(32.0))
        .h(px(32.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |d| {
            d.bg(t.accent)
                .child(fluent_icon(icon_name, 15.0, t.accent_text))
        })
        .when(!active, |d| {
            d.bg(t.bg_control)
                .border_1()
                .border_color(t.border_control)
                .hover(move |s| s.bg(t.bg_control_hover))
                .child(fluent_icon(icon_name, 15.0, t.text_primary))
        })
}

/// Standard Fluent button (subtle dark `#323232` or electric cyan primary CTA).
pub fn fluent_btn(t: FluentTheme, primary: bool) -> Div {
    if primary {
        div()
            .h(px(30.0))
            .px(px(14.0))
            .rounded(px(5.0))
            .bg(t.accent)
            .text_color(t.accent_text)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |s| s.bg(t.accent_hover))
    } else {
        div()
            .h(px(30.0))
            .px(px(12.0))
            .rounded(px(5.0))
            .bg(t.bg_control)
            .border_1()
            .border_color(t.border_control)
            .text_color(t.text_primary)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |s| s.bg(t.bg_control_hover))
    }
}

/// Exact PyQt-Fluent-Widgets ComboBox trigger with right chevron & cyan bottom focus bar.
pub fn combo_trigger(t: FluentTheme, label: impl Into<SharedString>, is_open: bool) -> Div {
    div()
        .h(px(32.0))
        .px(px(10.0))
        .rounded(px(5.0))
        .bg(t.bg_control)
        .border_1()
        .border_color(if is_open { t.accent } else { t.border_control })
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .cursor_pointer()
        .hover(move |s| s.bg(t.bg_control_hover))
        .child(
            div()
                .text_xs()
                .text_color(t.text_primary)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(label.into()),
        )
        .child(fluent_icon("chevron-down", 13.0, t.text_secondary))
}

/// Exact PyQt-Fluent-Widgets Checkbox (`16x16` cyan box with dark check + label).
pub fn fluent_checkbox(t: FluentTheme, checked: bool, label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .child(
            div()
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .when(checked, |d| {
                    d.bg(t.accent)
                        .child(fluent_icon("check", 11.0, t.accent_text))
                })
                .when(!checked, |d| {
                    d.bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_control)
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(t.text_primary)
                .child(label.into()),
        )
}

/// Exact PyQt-Fluent-Widgets Toggle Switch (`On` / `Off` with cyan active pill).
pub fn fluent_switch(t: FluentTheme, on: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .child(
            div()
                .w(px(38.0))
                .h(px(19.0))
                .rounded(px(999.0))
                .px(px(3.0))
                .flex()
                .items_center()
                .when(on, |d| {
                    d.bg(t.accent)
                        .justify_end()
                        .child(div().w(px(13.0)).h(px(13.0)).rounded(px(999.0)).bg(t.accent_text))
                })
                .when(!on, |d| {
                    d.bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_control)
                        .justify_start()
                        .child(div().w(px(11.0)).h(px(11.0)).rounded(px(999.0)).bg(t.text_muted))
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(t.text_secondary)
                .child(if on { "On" } else { "Off" }),
        )
}

/// Exact horizontal provider pivot tab with cyan active underline (Images #3, #8, #9, #10, #11).
pub fn pivot_tab(t: FluentTheme, label: impl Into<SharedString>, active: bool) -> Div {
    div()
        .flex_1()
        .h(px(32.0))
        .px(px(12.0))
        .rounded_t(px(5.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        .cursor_pointer()
        .when(active, |d| d.bg(t.bg_control))
        .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff08))))
        .child(div().h(px(2.0)))
        .child(
            div()
                .text_xs()
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .text_color(if active { t.text_primary } else { t.text_secondary })
                .child(label.into()),
        )
        .child(
            div()
                .w(px(28.0))
                .h(px(2.5))
                .rounded(px(999.0))
                .bg(if active { t.accent } else { rgba(0x00000000) }),
        )
}

/// 3-Step Readiness Stepper card (Images #11 & #12: `Step 1 · Runtime → Step 2 · Models → Ready`).
pub fn stepper_step(
    t: FluentTheme,
    step_num: &str,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    done: bool,
    active: bool,
) -> Div {
    let (bg, border, circle_bg, circle_fg) = if done {
        (t.success_bg, t.success_border, t.success, rgb(0x071318))
    } else if active {
        (rgba(0x22d3ee14), rgba(0x22d3ee66), t.accent, t.accent_text)
    } else {
        (t.bg_input, t.border_subtle, t.bg_control, t.text_muted)
    };
    div()
        .flex_1()
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .w(px(20.0))
                .h(px(20.0))
                .rounded(px(999.0))
                .bg(circle_bg)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(circle_fg)
                .when(done, |d| d.child(fluent_icon("check", 11.0, circle_fg)))
                .when(!done, |d| d.child(step_num.to_string())),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(if done { t.success } else { t.text_muted })
                        .child(subtitle.into()),
                ),
        )
}

pub fn badge(bg_color: Rgba, fg_color: Rgba, label: impl Into<SharedString>) -> Div {
    div()
        .px(px(7.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .bg(bg_color)
        .text_color(fg_color)
        .text_size(px(11.0))
        .font_weight(FontWeight::MEDIUM)
        .child(label.into())
}

pub fn section_label(t: FluentTheme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_muted)
        .px(px(10.0))
        .pt(px(10.0))
        .pb(px(4.0))
        .child(text.into())
}
