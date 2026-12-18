use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::ThemeMode;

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

/// Precondition guard attached to interactive buttons so unavailable actions render disabled
/// with a clear explanatory tooltip telling the user why the action cannot run yet.
#[derive(Debug, Clone)]
pub struct ActionGuard {
    pub enabled: bool,
    pub tooltip: SharedString,
}

impl ActionGuard {
    pub fn ready(tooltip: impl Into<SharedString>) -> Self {
        Self {
            enabled: true,
            tooltip: tooltip.into(),
        }
    }

    pub fn disabled(reason: impl Into<SharedString>) -> Self {
        Self {
            enabled: false,
            tooltip: reason.into(),
        }
    }

    pub fn check(
        cond: bool,
        ready_tip: impl Into<SharedString>,
        disabled_reason: impl Into<SharedString>,
    ) -> Self {
        if cond {
            Self::ready(ready_tip)
        } else {
            Self::disabled(disabled_reason)
        }
    }
}

/// Crisp floating Fluent tooltip view rendered by GPUI's native `.tooltip(...)` hook.
pub struct FluentTooltip {
    theme: FluentTheme,
    text: SharedString,
    is_disabled_reason: bool,
}

impl FluentTooltip {
    pub fn new(theme: FluentTheme, text: impl Into<SharedString>, is_disabled_reason: bool) -> Self {
        Self {
            theme,
            text: text.into(),
            is_disabled_reason,
        }
    }
}

impl Render for FluentTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .px(px(10.0))
            .py(px(6.0))
            .max_w(px(300.0))
            .rounded(px(6.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(if self.is_disabled_reason {
                t.warning
            } else {
                t.border_control
            })
            .shadow_md()
            .text_size(px(11.0))
            .text_color(t.text_primary)
            .child(self.text.clone())
    }
}

pub fn with_fluent_tooltip<E: StatefulInteractiveElement>(
    el: E,
    t: FluentTheme,
    text: impl Into<SharedString>,
    is_disabled_reason: bool,
) -> E {
    let tip: SharedString = text.into();
    el.tooltip(move |_window, cx| {
        let tip = tip.clone();
        cx.new(move |_| FluentTooltip::new(t, tip, is_disabled_reason))
            .into()
    })
}

/// Crisp monochrome Fluent SVG icon helper.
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
/// Properly constrains text column width (`min_w(0)` + `flex_1`) so right controls never clip off narrow windows.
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
        .w_full()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .child(fluent_icon(icon_name, 16.0, t.text_secondary))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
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
        .child(div().flex_shrink_0().child(control))
}

/// Compact `32x32` monochrome icon toolbar button.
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

/// Guarded `32x32` toolbar icon button: dims when disabled, ignores clicks, and always displays a tooltip.
pub fn guarded_icon_btn(
    t: FluentTheme,
    id: impl Into<ElementId>,
    icon_name: &str,
    active: bool,
    guard: ActionGuard,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let enabled = guard.enabled;
    let tip = guard.tooltip;
    let base = div()
        .id(id)
        .w(px(32.0))
        .h(px(32.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .when(!enabled, |d| {
            d.bg(t.bg_control)
                .border_1()
                .border_color(t.border_subtle)
                .opacity(0.42)
                .cursor_default()
                .child(fluent_icon(icon_name, 15.0, t.text_muted))
        })
        .when(enabled && active, |d| {
            d.bg(t.accent)
                .cursor_pointer()
                .hover(move |s| s.bg(t.accent_hover))
                .child(fluent_icon(icon_name, 15.0, t.accent_text))
        })
        .when(enabled && !active, |d| {
            d.bg(t.bg_control)
                .border_1()
                .border_color(t.border_control)
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg_control_hover))
                .child(fluent_icon(icon_name, 15.0, t.text_primary))
        })
        .when(enabled, |d| d.on_click(on_click));

    with_fluent_tooltip(base, t, tip, !enabled)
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

/// Guarded Fluent button: dims and blocks clicks when `!guard.enabled`, showing an explanatory tooltip on hover.
pub fn guarded_btn(
    t: FluentTheme,
    id: impl Into<ElementId>,
    primary: bool,
    guard: ActionGuard,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let enabled = guard.enabled;
    let tip = guard.tooltip;
    let base = if !enabled {
        div()
            .id(id)
            .h(px(30.0))
            .px(px(12.0))
            .rounded(px(5.0))
            .bg(t.bg_control)
            .border_1()
            .border_color(t.border_subtle)
            .text_color(t.text_muted)
            .opacity(0.45)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_default()
    } else {
        fluent_btn(t, primary).id(id).on_click(on_click)
    };
    with_fluent_tooltip(base, t, tip, !enabled)
}

/// Exact PyQt-Fluent-Widgets ComboBox trigger with right chevron & cyan active border.
/// Automatically tracks its painted `Bounds<Pixels>` so `DropdownPopupWindow` matches its exact
/// width and anchors cleanly below or above it on any monitor.
pub fn combo_trigger(t: FluentTheme, label: impl Into<SharedString>, is_open: bool) -> Div {
    div()
        .relative()
        .min_w(px(0.0))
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
        .overflow_hidden()
        .cursor_pointer()
        .hover(move |s| s.bg(t.bg_control_hover))
        .child(crate::dropdown_window::trigger_bounds_tracker())
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_xs()
                .text_color(t.text_primary)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(label.into()),
        )
        .child(fluent_icon("chevron-down", 13.0, t.text_secondary))
}

/// True floating searchable dropdown menu using GPUI `deferred(...).with_priority(15)`.
pub fn floating_dropdown(
    t: FluentTheme,
    scroll_id: impl Into<ElementId>,
    min_w_px: f32,
    max_h_px: f32,
    anim_progress: f32,
    items: Vec<AnyElement>,
) -> Deferred {
    searchable_floating_dropdown(t, scroll_id, min_w_px, max_h_px, anim_progress, None, items)
}

pub fn searchable_floating_dropdown(
    t: FluentTheme,
    scroll_id: impl Into<ElementId>,
    min_w_px: f32,
    max_h_px: f32,
    anim_progress: f32,
    search_header: Option<AnyElement>,
    items: Vec<AnyElement>,
) -> Deferred {
    let p = anim_progress.clamp(0.0, 1.0);
    let y_offset = 35.0 - ((1.0 - p) * 6.0);
    let mut list = div()
        .id(scroll_id)
        .max_h(px(max_h_px))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(2.0));
    if items.is_empty() {
        list = list.child(
            div()
                .px(px(10.0))
                .py(px(8.0))
                .text_xs()
                .text_color(t.text_muted)
                .child("No matching options"),
        );
    } else {
        for it in items {
            list = list.child(it);
        }
    }

    deferred(
        div()
            .absolute()
            .top(px(y_offset))
            .left_0()
            .min_w(px(min_w_px))
            .w_full()
            .opacity(0.25 + 0.75 * p)
            .rounded(px(6.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .shadow_lg()
            .p(px(5.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .when_some(search_header, |d, hdr| d.child(hdr))
            .child(list),
    )
    .with_priority(15)
}

/// Fluent Download / Setup Progress Card matching Screen Translate Images #11 & #12
/// (icon, title, pill status badge, elapsed + ETA readout, cyan bar turning green on completion).
pub fn fluent_download_progress_card(
    t: FluentTheme,
    title: impl Into<SharedString>,
    status_pill: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    fraction: f32,
    completed: bool,
) -> Div {
    let border_col = if completed {
        t.success_border
    } else {
        rgba(0x22d3ee66)
    };
    let pill_fg = if completed { t.success } else { t.accent };
    let bar_frac = fraction.clamp(0.02, 1.0);
    div()
        .w_full()
        .rounded(px(6.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(border_col)
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_icon(
                            if completed { "check" } else { "download" },
                            15.0,
                            pill_fg,
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title.into()),
                        ),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(2.0))
                        .rounded(px(999.0))
                        .border_1()
                        .border_color(pill_fg)
                        .text_size(px(11.0))
                        .text_color(pill_fg)
                        .child(status_pill.into()),
                ),
        )
        .child(
            div()
                .h(px(4.0))
                .w_full()
                .rounded(px(999.0))
                .bg(t.bg_input)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(bar_frac))
                        .rounded(px(999.0))
                        .bg(if completed { t.success } else { t.accent }),
                ),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(subtitle.into()),
        )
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
                .text_xs()
                .text_color(t.text_secondary)
                .child(if on { "On" } else { "Off" }),
        )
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
}

/// Exact horizontal provider pivot tab with cyan active underline.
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

/// 3-Step Readiness Stepper card (`Step 1 Runtime -> Step 2 Models -> Ready`).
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
        .flex_shrink_0()
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_muted)
        .px(px(10.0))
        .pt(px(10.0))
        .pb(px(4.0))
        .child(text.into())
}

/// Reusable Fluent Pagination Bar for all tables (Hallucinations, Key Overrides, Models, Languages, History, Audio Devices).
pub fn fluent_pagination_bar(
    t: FluentTheme,
    id_prefix: &str,
    page: usize,
    page_size: usize,
    total_items: usize,
    on_first: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_prev: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_next: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_last: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let total_pages = total_items.div_ceil(page_size.max(1)).max(1);
    let safe_page = page.min(total_pages - 1);
    let start = if total_items == 0 {
        0
    } else {
        safe_page * page_size + 1
    };
    let end = ((safe_page + 1) * page_size).min(total_items);
    let can_prev = safe_page > 0;
    let can_next = safe_page + 1 < total_pages;

    div()
        .px(px(10.0))
        .py(px(6.0))
        .bg(t.bg_control)
        .border_t_1()
        .border_color(t.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(format!(
                    "Showing {start}-{end} of {total_items}  ·  Page {} / {total_pages}",
                    safe_page + 1
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("{id_prefix}-pg-first")),
                        false,
                        ActionGuard::check(can_prev, "First page", "Already on first page"),
                        on_first,
                    )
                    .h(px(24.0))
                    .px(px(7.0))
                    .child("<<"),
                )
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("{id_prefix}-pg-prev")),
                        false,
                        ActionGuard::check(can_prev, "Previous page", "Already on first page"),
                        on_prev,
                    )
                    .h(px(24.0))
                    .px(px(8.0))
                    .child("Prev"),
                )
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("{id_prefix}-pg-next")),
                        false,
                        ActionGuard::check(can_next, "Next page", "Already on last page"),
                        on_next,
                    )
                    .h(px(24.0))
                    .px(px(8.0))
                    .child("Next"),
                )
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("{id_prefix}-pg-last")),
                        false,
                        ActionGuard::check(can_next, "Last page", "Already on last page"),
                        on_last,
                    )
                    .h(px(24.0))
                    .px(px(7.0))
                    .child(">>"),
                ),
        )
}

/// Crisp subtle horizontal divider line matching Fluent / Screen Translate row & section separators.
pub fn fluent_divider(t: FluentTheme) -> Div {
    div().w_full().h(px(1.0)).bg(t.border_subtle).my(px(2.0))
}

/// Standardized Settings page header that constrains title + subtitle width so long descriptions
/// wrap cleanly and NEVER collide with or push right-side action buttons off-screen.
pub fn settings_page_header(
    t: FluentTheme,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    actions: impl IntoElement,
) -> Div {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .items_start()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .max_w(px(560.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(subtitle.into()),
                ),
        )
        .child(div().flex_shrink_0().child(actions))
}

/// Visible Fluent vertical scrollbar overlay paired with a GPUI `ScrollHandle`.
/// Auto-hides when content fits vertically and supports click-to-jump scrolling.
pub fn fluent_v_scrollbar(t: FluentTheme, handle: &ScrollHandle) -> Div {
    let h_paint = handle.clone();
    let h_click = handle.clone();
    let thumb_col = if t.is_dark {
        rgba(0xffffff48)
    } else {
        rgba(0x0000003c)
    };
    let track_col = if t.is_dark {
        rgba(0xffffff0c)
    } else {
        rgba(0x0000000c)
    };

    div()
        .absolute()
        .top(px(4.0))
        .bottom(px(12.0))
        .right(px(2.0))
        .w(px(8.0))
        .on_mouse_down(MouseButton::Left, move |ev, _window, cx| {
            let max_y = f32::from(h_click.max_offset().y);
            if max_y <= 1.0 {
                return;
            }
            cx.stop_propagation();
            let b = h_click.bounds();
            let rel_y = (f32::from(ev.position.y - b.origin.y) / f32::from(b.size.height).max(1.0))
                .clamp(0.0, 1.0);
            let cur = h_click.offset();
            h_click.set_offset(point(cur.x, px(-(rel_y * max_y))));
        })
        .child(
            canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _, window, _cx| {
                    let max_y = f32::from(h_paint.max_offset().y);
                    if max_y <= 1.0 {
                        return;
                    }
                    let view_h = f32::from(h_paint.bounds().size.height).max(1.0);
                    let track_h = f32::from(bounds.size.height).max(20.0);
                    let cur_y = (-f32::from(h_paint.offset().y)).clamp(0.0, max_y);
                    let frac = (view_h / (view_h + max_y)).clamp(0.08, 1.0);
                    let thumb_h = (track_h * frac).clamp(24.0, track_h);
                    let thumb_y = (cur_y / max_y) * (track_h - thumb_h);

                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(1.0), bounds.origin.y),
                            size(px(6.0), bounds.size.height),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: track_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(1.0), bounds.origin.y + px(thumb_y)),
                            size(px(6.0), px(thumb_h)),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: thumb_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}

/// Visible Fluent horizontal scrollbar overlay paired with a GPUI `ScrollHandle`.
/// Auto-hides when content fits horizontally and supports click-to-jump scrolling.
pub fn fluent_h_scrollbar(t: FluentTheme, handle: &ScrollHandle) -> Div {
    let h_paint = handle.clone();
    let h_click = handle.clone();
    let thumb_col = if t.is_dark {
        rgba(0xffffff48)
    } else {
        rgba(0x0000003c)
    };
    let track_col = if t.is_dark {
        rgba(0xffffff0c)
    } else {
        rgba(0x0000000c)
    };

    div()
        .absolute()
        .left(px(4.0))
        .right(px(12.0))
        .bottom(px(2.0))
        .h(px(8.0))
        .on_mouse_down(MouseButton::Left, move |ev, _window, cx| {
            let max_x = f32::from(h_click.max_offset().x);
            if max_x <= 1.0 {
                return;
            }
            cx.stop_propagation();
            let b = h_click.bounds();
            let rel_x = (f32::from(ev.position.x - b.origin.x) / f32::from(b.size.width).max(1.0))
                .clamp(0.0, 1.0);
            let cur = h_click.offset();
            h_click.set_offset(point(px(-(rel_x * max_x)), cur.y));
        })
        .child(
            canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _, window, _cx| {
                    let max_x = f32::from(h_paint.max_offset().x);
                    if max_x <= 1.0 {
                        return;
                    }
                    let view_w = f32::from(h_paint.bounds().size.width).max(1.0);
                    let track_w = f32::from(bounds.size.width).max(20.0);
                    let cur_x = (-f32::from(h_paint.offset().x)).clamp(0.0, max_x);
                    let frac = (view_w / (view_w + max_x)).clamp(0.08, 1.0);
                    let thumb_w = (track_w * frac).clamp(28.0, track_w);
                    let thumb_x = (cur_x / max_x) * (track_w - thumb_w);

                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x, bounds.origin.y + px(1.0)),
                            size(bounds.size.width, px(6.0)),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: track_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(thumb_x), bounds.origin.y + px(1.0)),
                            size(px(thumb_w), px(6.0)),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: thumb_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}
