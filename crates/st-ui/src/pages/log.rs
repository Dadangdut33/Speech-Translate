use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::*;

/// Monospace Terminal Log Viewer matching Screen Translate v3.8.0 (Image #5).
pub fn render_log_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (logs, level_filter, auto_scroll, wrap_text) = {
        let s = app.state.lock();
        (
            s.logs.clone(),
            s.log_level_filter.clone(),
            s.log_auto_scroll,
            s.log_wrap_text,
        )
    };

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
                .child(div().text_color(t.text_muted).child(entry.timestamp.clone()))
                .child(div().text_color(lvl_color).child(format!("[{:5}]", entry.level)))
                .child(div().text_color(rgb(0x60a5fa)).child(format!("{}:", entry.target)))
                .child(div().text_color(t.text_primary).child(entry.message.clone())),
        );
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        // Top toolbar matching Image #5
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
                            combo_trigger(t, level_filter.clone(), false)
                                .id("log-cycle-lvl")
                                .w(px(100.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.log_level_filter = match s.log_level_filter.as_str() {
                                        "DEBUG" => "INFO".into(),
                                        "INFO" => "WARN".into(),
                                        "WARN" => "ERROR".into(),
                                        _ => "DEBUG".into(),
                                    };
                                    cx.notify();
                                })),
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
                            fluent_btn(t, false)
                                .id("log-copy")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let dump: String = this
                                        .state
                                        .lock()
                                        .logs
                                        .iter()
                                        .map(|l| format!("{} [{}] {}: {}", l.timestamp, l.level, l.target, l.message))
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    cx.write_to_clipboard(ClipboardItem::new_string(dump));
                                }))
                                .child(fluent_icon("copy", 13.0, t.text_primary))
                                .child("Copy"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("log-clear")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().logs.clear();
                                    cx.notify();
                                }))
                                .child(fluent_icon("trash", 13.0, t.text_primary))
                                .child("Clear"),
                        ),
                ),
        )
        // Dark Terminal Output Box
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
