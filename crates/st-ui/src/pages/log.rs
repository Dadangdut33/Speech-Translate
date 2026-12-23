use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::OpenDropdown;
use gpui::prelude::FluentBuilder;
use gpui::*;

/// Monospace Terminal Log Viewer with true floating Level dropdown and guarded Copy/Clear buttons.
pub fn render_log_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (logs, level_filter, auto_scroll, wrap_text, open_dd) = {
        let s = app.state.lock();
        (
            s.logs.clone(),
            s.log_level_filter.clone(),
            s.log_auto_scroll,
            s.log_wrap_text,
            s.open_dropdown,
        )
    };

    let popup_p = app.animator.popup_enter.value();
    let lvl_dropdown = if open_dd == Some(OpenDropdown::LogLevel) {
        let items: Vec<AnyElement> = ["DEBUG", "INFO", "WARN", "ERROR"]
            .into_iter()
            .map(|lvl| {
                let is_sel = level_filter == lvl;
                div()
                    .id(SharedString::from(format!("dd-log-{lvl}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.log_level_filter = lvl.to_string();
                        s.open_dropdown = None;
                        cx.notify();
                    }))
                    .child(div().text_xs().text_color(t.text_primary).child(lvl))
                    .into_any_element()
            })
            .collect();
        Some(floating_dropdown(
            t,
            "dd-log-scroll",
            110.0,
            180.0,
            popup_p,
            items,
        ))
    } else {
        None
    };

    let has_logs = !logs.is_empty();
    let mut lines = div().flex().flex_col().gap(px(2.0));
    for entry in logs.iter() {
        if level_filter == "INFO" && entry.level == "DEBUG" {
            continue;
        }
        if level_filter == "WARN" && matches!(entry.level.as_str(), "DEBUG" | "INFO") {
            continue;
        }
        if level_filter == "ERROR" && entry.level != "ERROR" {
            continue;
        }
        let lvl_color = match entry.level.as_str() {
            "DEBUG" => rgb(0x4ade80),
            "INFO" => t.accent,
            "WARN" => t.warning,
            _ => t.danger,
        };
        lines = lines.child(
            div()
                .flex()
                .gap(px(6.0))
                .text_size(px(11.5))
                .font_family("Consolas")
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(entry.timestamp.clone()),
                )
                .child(
                    div()
                        .text_color(lvl_color)
                        .child(format!("[{:5}]", entry.level)),
                )
                .child(
                    div()
                        .text_color(rgb(0x60a5fa))
                        .child(format!("{}:", entry.target)),
                )
                .child(
                    div()
                        .text_color(t.text_primary)
                        .child(entry.message.clone()),
                ),
        );
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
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
                        .gap(px(12.0))
                        .child(div().text_xs().text_color(t.text_secondary).child("Level:"))
                        .child(
                            div()
                                .relative()
                                .w(px(110.0))
                                .child(
                                    combo_trigger(
                                        t,
                                        level_filter.clone(),
                                        open_dd == Some(OpenDropdown::LogLevel),
                                    )
                                    .id("log-lvl-trigger")
                                    .w_full()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.toggle_dropdown(OpenDropdown::LogLevel, cx);
                                        },
                                    )),
                                )
                                .when_some(lvl_dropdown, |d, pop| d.child(pop)),
                        )
                        .child(
                            div()
                                .id("log-autoscroll")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.log_auto_scroll = !s.log_auto_scroll;
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, auto_scroll, "Auto-scroll")),
                        )
                        .child(
                            div()
                                .id("log-wrap")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.log_wrap_text = !s.log_wrap_text;
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, wrap_text, "Wrap text")),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "log-copy",
                                false,
                                ActionGuard::check(
                                    has_logs,
                                    "Copy all log entries to clipboard",
                                    "No log lines available to copy",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let dump: String = this
                                        .state
                                        .lock()
                                        .logs
                                        .iter()
                                        .map(|l| {
                                            format!(
                                                "{} [{}] {}: {}",
                                                l.timestamp, l.level, l.target, l.message
                                            )
                                        })
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    cx.write_to_clipboard(ClipboardItem::new_string(dump));
                                }),
                            )
                            .child(fluent_icon("copy", 13.0, t.text_primary))
                            .child("Copy"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "log-clear",
                                false,
                                ActionGuard::check(
                                    has_logs,
                                    "Clear log buffer",
                                    "Log buffer is already empty",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    this.state.lock().logs.clear();
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("trash", 13.0, t.text_primary))
                            .child("Clear"),
                        ),
                ),
        )
        .child(
            div()
                .id("log-scroll")
                .flex_1()
                .rounded(px(6.0))
                .bg(rgb(0x16171a))
                .border_1()
                .border_color(t.border_subtle)
                .p(px(12.0))
                .overflow_y_scroll()
                .child(lines),
        )
}
