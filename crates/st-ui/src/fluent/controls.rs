use super::flags::language_flag_badge;
use super::slider::fluent_slider;
use super::theme::FluentTheme;
use super::tooltip::ActionGuard;
use gpui::prelude::FluentBuilder;
use gpui::*;

pub use gpui_fluent_widgets::{
    FluentSpinBox, SpinBoxEvent, SpinWheelMode, badge, fluent_btn, fluent_checkbox, fluent_divider,
    fluent_icon, group_box, guarded_btn, guarded_icon_btn, section_label, setting_card,
    settings_page_header, toolbar_icon_btn,
};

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
        .child(
            fluent_slider(id, t, words as f32 / 30., move |v, w, cx| {
                change(&((*v * 30.).round() as usize), w, cx)
            })
            .debug_selector(move || format!("slider-{id}")),
        )
        .child(div().w(px(58.)).text_right().child(if words == 0 {
            "No limit".into()
        } else {
            words.to_string()
        }))
}
