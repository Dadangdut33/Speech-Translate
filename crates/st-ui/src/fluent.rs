use gpui::prelude::FluentBuilder;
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
    pub fn new(
        theme: FluentTheme,
        text: impl Into<SharedString>,
        is_disabled_reason: bool,
    ) -> Self {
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
            .font_family(interface_font(_cx))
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

/// Exact PyQt-Fluent-Widgets ComboBox trigger with optional leading icon/flag & right chevron.
/// Automatically tracks its painted `Bounds<Pixels>` so `DropdownPopupWindow` matches its exact
/// width and anchors cleanly below or above it on any monitor.
pub fn combo_trigger_with_leading(
    t: FluentTheme,
    leading: Option<AnyElement>,
    label: impl Into<SharedString>,
    is_open: bool,
) -> Div {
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
        .gap(px(6.0))
        .overflow_hidden()
        .cursor_pointer()
        .hover(move |s| s.bg(t.bg_control_hover))
        .child(crate::dropdown_window::trigger_bounds_tracker())
        .when_some(leading, |d, el| d.child(div().flex_shrink_0().child(el)))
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

pub fn combo_trigger(t: FluentTheme, label: impl Into<SharedString>, is_open: bool) -> Div {
    combo_trigger_with_leading(t, None, label, is_open)
}

pub fn combo_trigger_with_flag(
    t: FluentTheme,
    flag_code: Option<&str>,
    label: impl Into<SharedString>,
    is_open: bool,
) -> Div {
    let leading = flag_code.map(|c| language_flag_badge(c, t).into_any_element());
    combo_trigger_with_leading(t, leading, label, is_open)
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
                    d.bg(t.bg_input).border_1().border_color(t.border_control)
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
                    d.bg(t.accent).justify_end().child(
                        div()
                            .w(px(13.0))
                            .h(px(13.0))
                            .rounded(px(999.0))
                            .bg(t.accent_text),
                    )
                })
                .when(!on, |d| {
                    d.bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_control)
                        .justify_start()
                        .child(
                            div()
                                .w(px(11.0))
                                .h(px(11.0))
                                .rounded(px(999.0))
                                .bg(t.text_muted),
                        )
                }),
        )
}

thread_local! {
    static CURRENT_TAB_ANIM: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// Sets the active-indicator progress (0.0 -> 1.0) for all `pivot_tab` controls rendered this frame.
pub fn set_current_tab_anim_progress(p: f32) {
    CURRENT_TAB_ANIM.with(|c| c.set(p.clamp(0.0, 1.0)));
}

/// Exact horizontal provider pivot tab with animated cyan active underline & smooth pill highlight.
pub fn pivot_tab(t: FluentTheme, label: impl Into<SharedString>, active: bool) -> Div {
    let p = CURRENT_TAB_ANIM.with(|c| c.get());
    let bar_w = if active { 8.0 + 28.0 * p } else { 0.0 };
    let bar_alpha = if active { 0.35 + 0.65 * p } else { 0.0 };
    let bg_alpha = if active { 0.45 + 0.55 * p } else { 0.0 };
    let active_bg = Rgba {
        a: t.bg_control.a * bg_alpha,
        ..t.bg_control
    };
    let bar_col = Rgba {
        a: t.accent.a * bar_alpha,
        ..t.accent
    };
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
        .when(active, |d| d.bg(active_bg))
        .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff08))))
        .child(div().h(px(2.0)))
        .child(
            div()
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .child(label.into()),
        )
        .child(div().w(px(bar_w)).h(px(2.5)).rounded(px(999.0)).bg(bar_col))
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

#[derive(Clone)]
struct ActiveScrollDrag {
    handle: ScrollHandle,
    vertical: bool,
    grab_offset: f32,
}

thread_local! {
    static ACTIVE_SCROLL_DRAG: std::cell::RefCell<Option<ActiveScrollDrag>> =
        const { std::cell::RefCell::new(None) };
}

// Popup entrance animation can temporarily make the track smaller than the
// normal thumb minimum. Leave some travel even on these short tracks.
fn scroll_thumb(track: f32, fraction: f32, minimum: f32) -> f32 {
    let track = track.max(0.);
    (track * fraction).max(minimum.min(track * 0.8)).min(track)
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn scroll_thumb_fits_short_popup_tracks() {
    for minimum in [24., 28.] {
        for track in [0., 1., 20., 24., 28., 100.] {
            let thumb = scroll_thumb(track, 0.1, minimum);
            assert!((0.0..=track).contains(&thumb));
            if track > 0. {
                assert!(thumb < track);
            }
        }
        assert_eq!(scroll_thumb(100., 0.1, minimum), minimum);
    }
}

fn apply_v_scroll_at(h: &ScrollHandle, ev_y: f32, grab_offset: Option<f32>) {
    let max_y = f32::from(h.max_offset().y);
    if max_y <= 1.0 {
        return;
    }
    let b = h.bounds();
    let view_h = f32::from(b.size.height).max(1.0);
    let track_h = (view_h - 16.0).max(20.0);
    let frac = (view_h / (view_h + max_y)).clamp(0.08, 1.0);
    let thumb_h = scroll_thumb(track_h, frac, 24.0);
    let usable = (track_h - thumb_h).max(1.0);
    let top_y = f32::from(b.origin.y) + 4.0;
    let target_thumb_y = if let Some(grab) = grab_offset {
        (ev_y - top_y - grab).clamp(0.0, usable)
    } else {
        (ev_y - top_y - thumb_h * 0.5).clamp(0.0, usable)
    };
    let next_y = (target_thumb_y / usable) * max_y;
    let cur = h.offset();
    h.set_offset(point(cur.x, px(-next_y)));
}

fn apply_h_scroll_at(h: &ScrollHandle, ev_x: f32, grab_offset: Option<f32>) {
    let max_x = f32::from(h.max_offset().x);
    if max_x <= 1.0 {
        return;
    }
    let b = h.bounds();
    let view_w = f32::from(b.size.width).max(1.0);
    let track_w = (view_w - 16.0).max(20.0);
    let frac = (view_w / (view_w + max_x)).clamp(0.08, 1.0);
    let thumb_w = scroll_thumb(track_w, frac, 28.0);
    let usable = (track_w - thumb_w).max(1.0);
    let left_x = f32::from(b.origin.x) + 4.0;
    let target_thumb_x = if let Some(grab) = grab_offset {
        (ev_x - left_x - grab).clamp(0.0, usable)
    } else {
        (ev_x - left_x - thumb_w * 0.5).clamp(0.0, usable)
    };
    let next_x = (target_thumb_x / usable) * max_x;
    let cur = h.offset();
    h.set_offset(point(px(-next_x), cur.y));
}

/// Called from the root window's `on_mouse_move` so dragging any Fluent scrollbar stays smooth
/// even when the cursor drifts outside the narrow scrollbar track.
pub fn handle_scrollbar_drag_move(ev: &MouseMoveEvent, window: &mut Window) -> bool {
    let active = ACTIVE_SCROLL_DRAG.with(|c| c.borrow().clone());
    let Some(drag) = active else {
        return false;
    };
    if ev.pressed_button != Some(MouseButton::Left) {
        ACTIVE_SCROLL_DRAG.with(|c| *c.borrow_mut() = None);
        return false;
    }
    if drag.vertical {
        apply_v_scroll_at(
            &drag.handle,
            f32::from(ev.position.y),
            Some(drag.grab_offset),
        );
    } else {
        apply_h_scroll_at(
            &drag.handle,
            f32::from(ev.position.x),
            Some(drag.grab_offset),
        );
    }
    window.refresh();
    true
}

/// Ends any active Fluent scrollbar thumb drag on mouse release.
pub fn end_scrollbar_drag() -> bool {
    ACTIVE_SCROLL_DRAG.with(|c| c.borrow_mut().take().is_some())
}

/// Visible Fluent vertical scrollbar overlay paired with a GPUI `ScrollHandle`.
/// Auto-hides when content fits vertically and supports both click-to-jump and thumb dragging.
pub fn fluent_v_scrollbar(t: FluentTheme, handle: &ScrollHandle) -> Div {
    let h_paint = handle.clone();
    let h_down = handle.clone();
    let thumb_col = if t.is_dark {
        rgba(0xffffff64)
    } else {
        rgba(0x00000050)
    };
    let track_col = if t.is_dark {
        rgba(0xffffff14)
    } else {
        rgba(0x00000014)
    };

    div()
        .absolute()
        .top(px(4.0))
        .bottom(px(12.0))
        .right(px(1.0))
        .w(px(12.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            let max_y = f32::from(h_down.max_offset().y);
            if max_y <= 1.0 {
                return;
            }
            cx.stop_propagation();
            let b = h_down.bounds();
            let view_h = f32::from(b.size.height).max(1.0);
            let track_h = (view_h - 16.0).max(20.0);
            let frac = (view_h / (view_h + max_y)).clamp(0.08, 1.0);
            let thumb_h = scroll_thumb(track_h, frac, 24.0);
            let cur_y = (-f32::from(h_down.offset().y)).clamp(0.0, max_y);
            let usable = (track_h - thumb_h).max(1.0);
            let top_y = f32::from(b.origin.y) + 4.0;
            let thumb_top = top_y + (cur_y / max_y) * usable;
            let my = f32::from(ev.position.y);

            let grab = if my >= thumb_top && my <= thumb_top + thumb_h {
                my - thumb_top
            } else {
                apply_v_scroll_at(&h_down, my, None);
                thumb_h * 0.5
            };
            ACTIVE_SCROLL_DRAG.with(|c| {
                *c.borrow_mut() = Some(ActiveScrollDrag {
                    handle: h_down.clone(),
                    vertical: true,
                    grab_offset: grab,
                });
            });
            window.refresh();
        })
        .on_mouse_up(MouseButton::Left, |_, _, _| {
            end_scrollbar_drag();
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
                    let thumb_h = scroll_thumb(track_h, frac, 24.0);
                    let thumb_y = (cur_y / max_y) * (track_h - thumb_h);

                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(3.0), bounds.origin.y),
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
                            point(bounds.origin.x + px(3.0), bounds.origin.y + px(thumb_y)),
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
/// Auto-hides when content fits horizontally and supports both click-to-jump and thumb dragging.
pub fn fluent_h_scrollbar(t: FluentTheme, handle: &ScrollHandle) -> Div {
    let h_paint = handle.clone();
    let h_down = handle.clone();
    let thumb_col = if t.is_dark {
        rgba(0xffffff64)
    } else {
        rgba(0x00000050)
    };
    let track_col = if t.is_dark {
        rgba(0xffffff14)
    } else {
        rgba(0x00000014)
    };

    div()
        .absolute()
        .left(px(4.0))
        .right(px(12.0))
        .bottom(px(1.0))
        .h(px(12.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            let max_x = f32::from(h_down.max_offset().x);
            if max_x <= 1.0 {
                return;
            }
            cx.stop_propagation();
            let b = h_down.bounds();
            let view_w = f32::from(b.size.width).max(1.0);
            let track_w = (view_w - 16.0).max(20.0);
            let frac = (view_w / (view_w + max_x)).clamp(0.08, 1.0);
            let thumb_w = scroll_thumb(track_w, frac, 28.0);
            let cur_x = (-f32::from(h_down.offset().x)).clamp(0.0, max_x);
            let usable = (track_w - thumb_w).max(1.0);
            let left_x = f32::from(b.origin.x) + 4.0;
            let thumb_left = left_x + (cur_x / max_x) * usable;
            let mx = f32::from(ev.position.x);

            let grab = if mx >= thumb_left && mx <= thumb_left + thumb_w {
                mx - thumb_left
            } else {
                apply_h_scroll_at(&h_down, mx, None);
                thumb_w * 0.5
            };
            ACTIVE_SCROLL_DRAG.with(|c| {
                *c.borrow_mut() = Some(ActiveScrollDrag {
                    handle: h_down.clone(),
                    vertical: false,
                    grab_offset: grab,
                });
            });
            window.refresh();
        })
        .on_mouse_up(MouseButton::Left, |_, _, _| {
            end_scrollbar_drag();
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
                    let thumb_w = scroll_thumb(track_w, frac, 28.0);
                    let thumb_x = (cur_x / max_x) * (track_w - thumb_w);

                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x, bounds.origin.y + px(3.0)),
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
                            point(bounds.origin.x + px(thumb_x), bounds.origin.y + px(3.0)),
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

/// Crisp 18x12 miniature vector language flag rendered natively in GPUI (zero emojis, crisp on
/// Windows, Linux, and macOS in both Dark and Light themes).
pub fn language_flag_badge(code: &str, t: FluentTheme) -> Div {
    let raw = code.trim().to_lowercase();
    let base = raw.split(['-', '_']).next().unwrap_or(&raw);

    if raw.is_empty() || base == "auto" {
        return div()
            .w(px(18.0))
            .h(px(12.0))
            .flex()
            .items_center()
            .justify_center()
            .child(fluent_icon("globe", 13.0, t.accent));
    }

    let frame = || {
        div()
            .relative()
            .w(px(18.0))
            .h(px(12.0))
            .rounded(px(2.0))
            .overflow_hidden()
            .border_1()
            .border_color(rgba(0xffffff28))
            .flex()
            .flex_shrink_0()
    };
    let h3 = |c1: u32, c2: u32, c3: u32| {
        frame()
            .flex_col()
            .child(div().flex_1().w_full().bg(rgb(c1)))
            .child(div().flex_1().w_full().bg(rgb(c2)))
            .child(div().flex_1().w_full().bg(rgb(c3)))
    };
    let h2 = |c1: u32, c2: u32| {
        frame()
            .flex_col()
            .child(div().flex_1().w_full().bg(rgb(c1)))
            .child(div().flex_1().w_full().bg(rgb(c2)))
    };
    let v3 = |c1: u32, c2: u32, c3: u32| {
        frame()
            .flex_row()
            .child(div().flex_1().h_full().bg(rgb(c1)))
            .child(div().flex_1().h_full().bg(rgb(c2)))
            .child(div().flex_1().h_full().bg(rgb(c3)))
    };
    let nordic = |bg_c: u32, cross_c: u32| {
        frame()
            .bg(rgb(bg_c))
            .child(
                div()
                    .absolute()
                    .top(px(4.5))
                    .left_0()
                    .right_0()
                    .h(px(2.5))
                    .bg(rgb(cross_c)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(5.0))
                    .top_0()
                    .bottom_0()
                    .w(px(2.5))
                    .bg(rgb(cross_c)),
            )
    };

    match raw.as_str() {
        "en-gb" | "en_gb" => frame()
            .bg(rgb(0x012169))
            .child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .left_0()
                    .right_0()
                    .h(px(4.0))
                    .bg(rgb(0xffffff)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(7.0))
                    .top_0()
                    .bottom_0()
                    .w(px(4.0))
                    .bg(rgb(0xffffff)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(4.8))
                    .left_0()
                    .right_0()
                    .h(px(2.4))
                    .bg(rgb(0xc8102e)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(7.8))
                    .top_0()
                    .bottom_0()
                    .w(px(2.4))
                    .bg(rgb(0xc8102e)),
            ),
        "zh-tw" | "zh-hant" => frame().bg(rgb(0xfe0000)).child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(9.0))
                .h(px(6.0))
                .bg(rgb(0x000095))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(3.5))
                        .h(px(3.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffffff)),
                ),
        ),
        "pt-br" => frame()
            .bg(rgb(0x009c3b))
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(10.0))
                    .h(px(7.0))
                    .rounded(px(2.0))
                    .bg(rgb(0xffdf00))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(4.5))
                            .h(px(4.5))
                            .rounded(px(999.0))
                            .bg(rgb(0x002776)),
                    ),
            ),
        _ => match base {
            // US English
            "en" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xb22234)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xb22234)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xb22234)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(8.0))
                        .h(px(6.0))
                        .bg(rgb(0x3c3b6e)),
                ),
            // Japan
            "ja" | "jp" => frame()
                .bg(rgb(0xffffff))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(999.0))
                        .bg(rgb(0xbc002d)),
                ),
            // China
            "zh" | "cn" => frame()
                .bg(rgb(0xde2910))
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(2.5))
                        .w(px(3.5))
                        .h(px(3.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffde00)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(7.0))
                        .w(px(1.5))
                        .h(px(1.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffde00)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(4.5))
                        .left(px(7.0))
                        .w(px(1.5))
                        .h(px(1.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffde00)),
                ),
            // South Korea
            "ko" | "kr" => frame()
                .bg(rgb(0xffffff))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(999.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(div().flex_1().bg(rgb(0xcd2e3a)))
                        .child(div().flex_1().bg(rgb(0x0047a0))),
                ),
            // Indonesia
            "id" => h2(0xce1126, 0xffffff),
            // Germany
            "de" => h3(0x111111, 0xdd0000, 0xffce00),
            // France
            "fr" => v3(0x0055a4, 0xffffff, 0xef4135),
            // Spain
            "es" => frame()
                .flex_col()
                .child(div().h(px(3.0)).w_full().bg(rgb(0xaa151b)))
                .child(div().flex_1().w_full().bg(rgb(0xf1bf00)))
                .child(div().h(px(3.0)).w_full().bg(rgb(0xaa151b))),
            // Italy
            "it" => v3(0x009246, 0xffffff, 0xce2b37),
            // Russia
            "ru" => h3(0xffffff, 0x0039a6, 0xd52b1e),
            // Portugal
            "pt" => frame()
                .flex_row()
                .child(div().w(px(7.0)).h_full().bg(rgb(0x006600)))
                .child(div().flex_1().h_full().bg(rgb(0xff0000)))
                .child(
                    div()
                        .absolute()
                        .left(px(5.5))
                        .top(px(4.0))
                        .w(px(3.5))
                        .h(px(3.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffcc00)),
                ),
            // Netherlands
            "nl" => h3(0xae1c28, 0xffffff, 0x21468b),
            // Poland
            "pl" => h2(0xffffff, 0xdc143c),
            // Turkey
            "tr" => frame()
                .bg(rgb(0xe30a17))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded(px(999.0))
                        .bg(rgb(0xffffff)),
                ),
            // Vietnam
            "vi" => frame()
                .bg(rgb(0xda251d))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded(px(1.0))
                        .bg(rgb(0xffff00)),
                ),
            // Thailand
            "th" => frame()
                .flex_col()
                .child(div().h(px(2.0)).w_full().bg(rgb(0xa51931)))
                .child(div().h(px(2.0)).w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0x2d2a4a)))
                .child(div().h(px(2.0)).w_full().bg(rgb(0xffffff)))
                .child(div().h(px(2.0)).w_full().bg(rgb(0xa51931))),
            // Arabic
            "ar" => frame()
                .bg(rgb(0x006c35))
                .items_center()
                .justify_center()
                .child(div().w(px(10.0)).h(px(2.0)).bg(rgb(0xffffff))),
            // Hindi / India
            "hi" | "bn" | "ta" | "te" | "mr" => h3(0xff9933, 0xffffff, 0x138808),
            // Ukraine
            "uk" => h2(0x0057b7, 0xffd700),
            // Nordic
            "sv" => nordic(0x006aa7, 0xfecc00),
            "no" | "nb" | "nn" => nordic(0xba0c2f, 0x00205b),
            "da" => nordic(0xc60c30, 0xffffff),
            "fi" => nordic(0xffffff, 0x003580),
            // Czech / Slovak
            "cs" | "sk" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xd7141a)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bottom_0()
                        .w(px(7.0))
                        .bg(rgb(0x11457e)),
                ),
            // Greece
            "el" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0x0d5eaf)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0x0d5eaf)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(7.0))
                        .h(px(6.0))
                        .bg(rgb(0x0d5eaf)),
                ),
            // Hebrew
            "he" | "iw" => frame()
                .bg(rgb(0xffffff))
                .child(
                    div()
                        .absolute()
                        .top(px(1.5))
                        .left_0()
                        .right_0()
                        .h(px(2.0))
                        .bg(rgb(0x0038b8)),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(1.5))
                        .left_0()
                        .right_0()
                        .h(px(2.0))
                        .bg(rgb(0x0038b8)),
                ),
            // Malay / Filipino
            "ms" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xcc0001)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xcc0001)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(8.0))
                        .h(px(6.0))
                        .bg(rgb(0x010066)),
                ),
            "tl" | "fil" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0x0038a8)))
                .child(div().flex_1().w_full().bg(rgb(0xce1126)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bottom_0()
                        .w(px(6.0))
                        .bg(rgb(0xffffff)),
                ),
            // Central/Eastern Europe
            "ro" => v3(0x002b7f, 0xfcd116, 0xce1126),
            "hu" => h3(0xcd2a3e, 0xffffff, 0x436f4d),
            "bg" => h3(0xffffff, 0x00966e, 0xd62612),
            "fa" => h3(0x239f40, 0xffffff, 0xda0000),
            "ur" => frame()
                .flex_row()
                .child(div().w(px(5.0)).h_full().bg(rgb(0xffffff)))
                .child(div().flex_1().h_full().bg(rgb(0x01411c))),
            "ca" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xfcdd09)))
                .child(div().flex_1().w_full().bg(rgb(0xda121a)))
                .child(div().flex_1().w_full().bg(rgb(0xfcdd09)))
                .child(div().flex_1().w_full().bg(rgb(0xda121a))),
            // Clean neutral ISO pill fallback for uncommon languages
            other => {
                let short: String = other.chars().take(2).collect::<String>().to_uppercase();
                frame()
                    .bg(t.bg_control_hover)
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(7.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_secondary)
                            .child(short),
                    )
            }
        },
    }
}

#[derive(Clone)]
struct ActiveSliderDrag {
    window: AnyWindowHandle,
    bounds: std::sync::Arc<parking_lot::Mutex<Option<Bounds<Pixels>>>>,
    on_change: std::sync::Arc<dyn Fn(&f32, &mut Window, &mut App) + 'static>,
}

thread_local! {
    static ACTIVE_SLIDER_DRAG: std::cell::RefCell<Option<ActiveSliderDrag>> = const { std::cell::RefCell::new(None) };
}

fn slider_value_at(b: Option<Bounds<Pixels>>, x: Pixels) -> Option<f32> {
    let b = b?;
    let pad = 8.0_f32;
    let usable = (f32::from(b.size.width) - pad * 2.0).max(1.0);
    let rel = (f32::from(x - b.origin.x) - pad) / usable;
    Some(rel.clamp(0.0, 1.0))
}

/// Called from the root window's `on_mouse_move` so dragging any Fluent slider stays smooth
/// even when the cursor drifts vertically outside the 24px rail.
pub fn handle_slider_drag_move(ev: &MouseMoveEvent, window: &mut Window, cx: &mut App) -> bool {
    let active = ACTIVE_SLIDER_DRAG.with(|c| c.borrow().clone());
    let Some(drag) = active else {
        return false;
    };
    if drag.window.window_id() != window.window_handle().window_id() {
        return false;
    }
    if ev.pressed_button != Some(MouseButton::Left) {
        ACTIVE_SLIDER_DRAG.with(|c| *c.borrow_mut() = None);
        return false;
    }
    let value = slider_value_at(*drag.bounds.lock(), ev.position.x);
    if let Some(v) = value {
        // The root mouse listener may already hold the entity that owns on_change.
        // Release that lease before dispatching another GPUI listener.
        window.defer(cx, move |window, cx| {
            (drag.on_change)(&v, window, cx);
            window.refresh();
        });
    }
    true
}

/// Ends any active Fluent slider drag on mouse release. Returns `true` if a drag ended.
pub fn end_slider_drag() -> bool {
    ACTIVE_SLIDER_DRAG.with(|c| c.borrow_mut().take().is_some())
}

/// Interactive Fluent horizontal slider supporting click-anywhere AND smooth root-captured dragging
/// along the track with a recessed rail, cyan active fill, and circular Fluent thumb knob.
pub fn fluent_slider(
    id: impl Into<ElementId>,
    t: FluentTheme,
    value_0_1: f32,
    on_change: impl Fn(&f32, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let clamped = value_0_1.clamp(0.0, 1.0);
    let bounds_slot: std::sync::Arc<parking_lot::Mutex<Option<Bounds<Pixels>>>> =
        std::sync::Arc::new(parking_lot::Mutex::new(None));
    let b_paint = std::sync::Arc::clone(&bounds_slot);
    let b_down = std::sync::Arc::clone(&bounds_slot);
    let b_drag = std::sync::Arc::clone(&bounds_slot);
    let cb: std::sync::Arc<dyn Fn(&f32, &mut Window, &mut App) + 'static> =
        std::sync::Arc::new(on_change);
    let cb_drag = std::sync::Arc::clone(&cb);

    let rail_bg = if t.is_dark {
        rgba(0xffffff26)
    } else {
        rgba(0x00000026)
    };
    let thumb_outer = if t.is_dark {
        rgb(0x3a3a3d)
    } else {
        rgb(0xffffff)
    };
    let thumb_border = if t.is_dark {
        rgba(0xffffff38)
    } else {
        rgba(0x00000028)
    };

    div()
        .id(id)
        .relative()
        .flex_1()
        .min_w(px(120.0))
        .h(px(24.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, win, cx| {
            cx.stop_propagation();
            ACTIVE_SLIDER_DRAG.with(|c| {
                *c.borrow_mut() = Some(ActiveSliderDrag {
                    window: win.window_handle(),
                    bounds: std::sync::Arc::clone(&b_drag),
                    on_change: std::sync::Arc::clone(&cb_drag),
                });
            });
            if let Some(v) = slider_value_at(*b_down.lock(), ev.position.x) {
                cb(&v, win, cx);
            }
        })
        .child(
            canvas(
                move |bounds, _win, _cx| {
                    *b_paint.lock() = Some(bounds);
                    bounds
                },
                move |bounds, _, window, _cx| {
                    let pad = 8.0_f32;
                    let w = f32::from(bounds.size.width);
                    let usable = (w - pad * 2.0).max(1.0);
                    let cy = bounds.origin.y + bounds.size.height * 0.5;
                    let track_h = 4.0_f32;
                    let fill_w = usable * clamped;

                    // Full background rail
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(pad), cy - px(track_h * 0.5)),
                            size(px(usable), px(track_h)),
                        ),
                        corner_radii: Corners::all(px(2.0)),
                        background: rail_bg.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });

                    // Active cyan fill
                    if fill_w > 0.5 {
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(
                                point(bounds.origin.x + px(pad), cy - px(track_h * 0.5)),
                                size(px(fill_w), px(track_h)),
                            ),
                            corner_radii: Corners::all(px(2.0)),
                            background: t.accent.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Fluent circular thumb outer ring + cyan inner core
                    let thumb_cx = bounds.origin.x + px(pad + fill_w);
                    let outer_d = 16.0_f32;
                    let inner_d = 8.0_f32;
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(thumb_cx - px(outer_d * 0.5), cy - px(outer_d * 0.5)),
                            size(px(outer_d), px(outer_d)),
                        ),
                        corner_radii: Corners::all(px(outer_d * 0.5)),
                        background: thumb_outer.into(),
                        border_widths: Edges::all(px(1.0)),
                        border_color: thumb_border.into(),
                        border_style: BorderStyle::Solid,
                    });
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(thumb_cx - px(inner_d * 0.5), cy - px(inner_d * 0.5)),
                            size(px(inner_d), px(inner_d)),
                        ),
                        corner_radii: Corners::all(px(inner_d * 0.5)),
                        background: t.accent.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}

/// Shared audio status classification for dB meters (Transcribe bottom bar & Quick Control window).
pub fn audio_signal_status(
    rms_db: f32,
    noise_floor_db: f32,
    is_speech: bool,
    is_paused: bool,
    is_active: bool,
    t: FluentTheme,
) -> (&'static str, Rgba) {
    if !is_active {
        ("Idle", t.text_muted)
    } else if is_paused {
        ("Paused", t.warning)
    } else if is_speech {
        ("Speech", t.success)
    } else if rms_db > (noise_floor_db + 5.0).max(-52.0) {
        ("Noise", t.warning)
    } else {
        ("Quiet", t.text_secondary)
    }
}

/// Crisp horizontal dB meter canvas (`-70 dB` to `0 dB`) with noise-floor region,
/// level bar (muted -> green -> amber -> red), peak-hold tick, and vertical voice threshold marker.
#[allow(clippy::too_many_arguments)]
pub fn audio_db_meter_canvas(
    t: FluentTheme,
    rms_db: f32,
    peak_hold_db: f32,
    noise_floor_db: f32,
    threshold_db: f32,
    is_speech: bool,
    is_paused: bool,
    is_active: bool,
    height_px: f32,
) -> Div {
    let to_norm = |db: f32| ((db + 70.0) / 70.0).clamp(0.0, 1.0);
    let rms_f = if is_active { to_norm(rms_db) } else { 0.0 };
    let peak_f = if is_active {
        to_norm(peak_hold_db)
    } else {
        0.0
    };
    let floor_f = if is_active {
        to_norm(noise_floor_db)
    } else {
        0.0
    };
    let gate_f = to_norm(threshold_db);

    let bar_col = if !is_active || is_paused {
        rgba(0x9ca3af55)
    } else if rms_db >= -6.0 {
        t.danger
    } else if rms_db >= -18.0 {
        t.warning
    } else if is_speech {
        t.success
    } else {
        rgba(0x22d3ee88)
    };
    let track_bg = t.bg_input;
    let border_col = t.border_subtle;
    let floor_col = if t.is_dark {
        rgba(0xffffff1a)
    } else {
        rgba(0x00000014)
    };
    let tick_col = if t.is_dark {
        rgba(0xffffff24)
    } else {
        rgba(0x0000001c)
    };

    div()
        .w_full()
        .h(px(height_px))
        .rounded(px(4.0))
        .bg(track_bg)
        .border_1()
        .border_color(border_col)
        .overflow_hidden()
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width).max(1.0);
                    let h = f32::from(bounds.size.height).max(1.0);
                    let ox = bounds.origin.x;
                    let oy = bounds.origin.y;

                    // Subtle noise-floor band
                    if floor_f > 0.01 {
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(ox, oy), size(px(w * floor_f), px(h))),
                            corner_radii: Corners::default(),
                            background: floor_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Active RMS fill
                    if rms_f > 0.005 {
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(
                                point(ox, oy + px(1.0)),
                                size(px(w * rms_f), px((h - 2.0).max(1.0))),
                            ),
                            corner_radii: Corners::all(px(2.0)),
                            background: bar_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Reference grid ticks (-60, -40, -20, -10 dB)
                    for db in [-60.0_f32, -40.0, -20.0, -10.0] {
                        let tx = ox + px(w * ((db + 70.0) / 70.0));
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(tx, oy), size(px(1.0), px(h))),
                            corner_radii: Corners::default(),
                            background: tick_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Peak-hold tick
                    if peak_f > 0.02 {
                        let pk_x = ox + px((w * peak_f - 1.0).max(0.0));
                        let pk_col = if peak_hold_db >= -6.0 {
                            t.danger
                        } else {
                            t.text_primary
                        };
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(pk_x, oy), size(px(2.0), px(h))),
                            corner_radii: Corners::default(),
                            background: pk_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Vertical cyan voice threshold marker (active ASR profile's gate)
                    let gx = ox + px((w * gate_f - 1.0).clamp(0.0, (w - 2.0).max(0.0)));
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(point(gx, oy), size(px(2.0), px(h))),
                        corner_radii: Corners::default(),
                        background: t.accent.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}

/// Visual state for a single step in `setup_flow_banner` (modeled after Screen Translate's `OCRSetupFlowBanner`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStepStatus {
    Done,
    Warning,
    Active,
    Pending,
}

#[derive(Debug, Clone)]
pub struct SetupFlowStep {
    pub number: usize,
    pub title: SharedString,
    pub subtitle: SharedString,
    pub status: SetupStepStatus,
}

/// Horizontal 3-step readiness banner (`Step 1 · Runtime` -> `Step 2 · Models` -> `Ready`).
pub fn setup_flow_banner(t: FluentTheme, steps: Vec<SetupFlowStep>) -> Div {
    let mut row = div()
        .w_full()
        .rounded(px(6.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .px(px(12.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .gap(px(10.0));

    let total = steps.len();
    for (idx, step) in steps.into_iter().enumerate() {
        let (badge_bg, badge_fg, badge_txt): (Rgba, Rgba, SharedString) = match step.status {
            SetupStepStatus::Done => (t.success_bg, t.success, "✓".into()),
            SetupStepStatus::Warning => (rgba(0xf59e0b24), t.warning, "!".into()),
            SetupStepStatus::Active => (rgba(0x22d3ee24), t.accent, step.number.to_string().into()),
            SetupStepStatus::Pending => {
                (t.bg_control, t.text_muted, step.number.to_string().into())
            }
        };
        let title_col = match step.status {
            SetupStepStatus::Pending => t.text_secondary,
            _ => t.text_primary,
        };

        row = row.child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(22.0))
                        .h(px(22.0))
                        .flex_shrink_0()
                        .rounded(px(999.0))
                        .bg(badge_bg)
                        .border_1()
                        .border_color(badge_fg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(badge_fg)
                        .child(if step.status == SetupStepStatus::Done {
                            fluent_icon("check", 11.0, badge_fg).into_any_element()
                        } else {
                            div().child(badge_txt).into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(title_col)
                                .child(step.title),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(step.subtitle),
                        ),
                ),
        );

        if idx + 1 < total {
            row = row.child(div().flex_shrink_0().child(fluent_icon(
                "chevrons-right",
                13.0,
                t.text_muted,
            )));
        }
    }
    row
}

/// Independent input levels before preprocessing and attenuation in Both mode.
pub(crate) fn dual_input_meter(
    t: FluentTheme,
    levels: [f32; 2],
    gate: f32,
    paused: bool,
    active: bool,
    expanded: bool,
) -> Div {
    div().flex().items_center().gap(px(12.)).w_full().children(
        [("mic", "Mic"), ("speaker", "Speaker")]
            .into_iter()
            .zip(levels)
            .map(|((icon, label), db)| {
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(11.))
                    .text_color(t.text_secondary)
                    .child(fluent_icon(icon, 13., t.text_secondary))
                    .child(label)
                    .child(div().flex_1().min_w(px(0.)).child(audio_db_meter_canvas(
                        t,
                        db,
                        db,
                        -90.,
                        gate,
                        db >= gate,
                        paused,
                        active,
                        if expanded { 14. } else { 8. },
                    )))
                    .child(div().w(px(46.)).text_right().child(if active {
                        format!("{db:.0} dB")
                    } else {
                        "— dB".into()
                    }))
            }),
    )
}

/// Zero preserves manual line breaks without imposing an additional limit.
pub(crate) fn word_limit(
    t: FluentTheme,
    id: &'static str,
    words: usize,
    change: impl Fn(&usize, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .text_xs()
        .child(
            div()
                .w(px(160.))
                .text_color(t.text_secondary)
                .child("Max words per line"),
        )
        .child(fluent_slider(id, t, words as f32 / 30., move |v, w, cx| {
            change(&((*v * 30.).round() as usize), w, cx)
        }))
        .child(div().w(px(58.)).text_right().child(if words == 0 {
            "No limit".into()
        } else {
            words.to_string()
        }))
}
