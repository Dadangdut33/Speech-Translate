use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;

pub(super) fn render_ipc(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (ipc, dbg) = {
        let s = app.state.lock();
        let snap = s
            .ipc_debug
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        (s.config.ipc.clone(), snap)
    };
    let obs_url = format!("http://127.0.0.1:{}/", ipc.obs_bridge_port);
    let obs_url_copy = obs_url.clone();
    let obs_css = "body { background-color: rgba(0, 0, 0, 0); margin: 0 auto; overflow: hidden; }"
        .to_string();
    let log_text: String = dbg
        .recent_events
        .iter()
        .map(|ev| format!("[{}] [{}] {}", ev.source, ev.level, ev.message))
        .collect::<Vec<_>>()
        .join("\n");
    let has_logs = !dbg.recent_events.is_empty();

    let stat_tile = |label: &str, value: String, accent_col: Rgba| {
        div()
            .flex_1()
            .min_w(px(130.0))
            .p(px(10.0))
            .rounded(px(6.0))
            .bg(t.bg_card)
            .border_1()
            .border_color(t.border_subtle)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(label.to_string()),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::BOLD)
                    .text_color(accent_col)
                    .child(value),
            )
    };

    let mut log_rows = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .font_family("Consolas")
        .text_size(px(11.0));
    if dbg.recent_events.is_empty() {
        log_rows = log_rows.child(
            div()
                .text_color(t.text_muted)
                .child("No IPC or OBS events recorded yet. Connect with `stctl status` or open the OBS Browser Source URL to inspect live activity."),
        );
    } else {
        for (idx, ev) in dbg.recent_events.iter().enumerate() {
            let line_col = match ev.level.as_str() {
                "ERROR" => t.danger,
                "WARN" => t.warning,
                "OK" | "TX" => t.success,
                _ => match ev.source.as_str() {
                    "OBS" => t.accent,
                    _ => t.text_secondary,
                },
            };
            let full_line = format!("[{}] [{}] {}", ev.source, ev.level, ev.message);
            let copy_line = full_line.clone();
            log_rows = log_rows.child(
                div()
                    .id(SharedString::from(format!("ipc-log-{idx}")))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgba(0xffffff0a)))
                    .text_color(line_col)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_line.clone()));
                        this.state
                            .lock()
                            .set_notice(InfoSeverity::Success, "Copied log line to clipboard.");
                    }))
                    .child(full_line),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(settings_page_header(
            t,
            "IPC & OBS Bridge",
            "Inspect local automation socket status, monitor live OBS Browser Source connections, send test captions, and review connection logs.",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("ipc-test-caption")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let s = this.state.lock();
                            let payload = serde_json::json!({
                                "text": "Test caption from Speech Translate v2",
                                "translated": "OBS Browser Source connection check",
                                "speaker": "System"
                            })
                            .to_string();
                            let _ = s.subtitle_broadcast.send(payload.clone());
                            if let Ok(mut d) = s.ipc_debug.lock() {
                                d.obs_broadcasts_total += 1;
                                d.obs_last_payload = payload;
                                d.push_event(
                                    "OBS",
                                    "TX",
                                    "Sent test caption broadcast to SSE clients.",
                                );
                            }
                            drop(s);
                            this.state.lock().set_notice(
                                InfoSeverity::Success,
                                "Sent test caption to OBS Browser Source.",
                            );
                            cx.notify();
                        }))
                        .child(fluent_icon("play", 12.0, t.accent))
                        .child("Send Test Caption"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("ipc-refresh-dbg")
                        .h(px(28.0))
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.notify();
                        }))
                        .child(fluent_icon("refresh", 12.0, t.text_primary))
                        .child("Refresh"),
                ),
        ))
        // Live Server Controls
        .child(setting_card(
            t,
            "terminal",
            "Local IPC Server (stctl CLI)",
            format!(
                "Socket: {} · Restart app after changing toggle or socket name.",
                ipc.socket_name
            ),
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(badge(
                    if dbg.ipc_listening { t.success_bg } else { t.bg_control },
                    if dbg.ipc_listening { t.success } else { t.text_muted },
                    if dbg.ipc_listening { "Listening" } else { "Stopped" },
                ))
                .child(
                    div()
                        .id("ipc-en")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.ipc.enabled = !s.config.ipc.enabled;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, ipc.enabled)),
                ),
        ).locate(app,t,"local-ipc-server-stctl-cli"))
        .child(setting_card(
            t,
            "overlay",
            "OBS Browser Source SSE Caption Bridge",
            format!("URL: {obs_url} · Restart app after changing toggle or port."),
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(badge(
                    if dbg.obs_listening { t.success_bg } else { t.bg_control },
                    if dbg.obs_listening { t.success } else { t.text_muted },
                    if dbg.obs_listening { "Active" } else { "Stopped" },
                ))
                .child(
                    fluent_btn(t, false)
                        .id("obs-copy-url")
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(obs_url_copy.clone()));
                            this.state
                                .lock()
                                .set_notice(InfoSeverity::Success, "Copied OBS Browser Source URL.");
                        }))
                        .child(fluent_icon("copy", 11.0, t.text_primary))
                        .child("Copy URL"),
                )
                .child(
                    div()
                        .id("obs-en")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.ipc.enable_obs_http_bridge = !s.config.ipc.enable_obs_http_bridge;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, ipc.enable_obs_http_bridge)),
                ),
        ).locate(app,t,"obs-browser-source-sse-caption-bridge"))
        // Live Counters
        .child(
            div()
                .flex()
                .items_stretch()
                .gap(px(8.0))
                .flex_wrap()
                .child(stat_tile(
                    "ACTIVE OBS CLIENTS",
                    dbg.obs_active_clients.to_string(),
                    if dbg.obs_active_clients > 0 { t.success } else { t.text_primary },
                ))
                .child(stat_tile(
                    "TOTAL OBS CONNECTIONS",
                    dbg.obs_total_connections.to_string(),
                    t.text_primary,
                ))
                .child(stat_tile(
                    "CAPTIONS BROADCAST",
                    dbg.obs_broadcasts_total.to_string(),
                    t.accent,
                ))
                .child(stat_tile(
                    "IPC REQUESTS",
                    dbg.ipc_requests_total.to_string(),
                    t.text_primary,
                )),
        )
        .when(dbg.ipc_last_error.is_some() || dbg.obs_last_error.is_some(), |d| {
            let err_msg = dbg
                .obs_last_error
                .clone()
                .or(dbg.ipc_last_error.clone())
                .unwrap_or_default();
            d.child(
                div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(rgba(0xef444418))
                    .border_1()
                    .border_color(t.danger)
                    .text_xs()
                    .text_color(t.danger)
                    .child(format!("Last server error: {err_msg}")),
            )
        })
        // Scrollable Copyable Connection & Debug Log Console
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("terminal", 14.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Connection & Debug Log"),
                                )
                                .child(badge(
                                    t.bg_control,
                                    t.text_secondary,
                                    format!("{} events", dbg.recent_events.len()),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    guarded_btn(
                                        t,
                                        "ipc-log-copy",
                                        false,
                                        ActionGuard::check(
                                            has_logs,
                                            "Copy all IPC & OBS debug log lines",
                                            "No log events recorded yet",
                                        ),
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                log_text.clone(),
                                            ));
                                            this.state.lock().set_notice(
                                                InfoSeverity::Success,
                                                "Copied IPC & OBS debug log.",
                                            );
                                        }),
                                    )
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .child(fluent_icon("copy", 11.0, t.text_primary))
                                    .child("Copy All"),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "ipc-log-clear",
                                        false,
                                        ActionGuard::check(
                                            has_logs,
                                            "Clear the in-memory IPC & OBS debug log",
                                            "Log is already empty",
                                        ),
                                        cx.listener(|this, _, _, cx| {
                                            if let Ok(mut d) = this.state.lock().ipc_debug.lock() {
                                                d.recent_events.clear();
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .child("Clear"),
                                ),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .h(px(196.0))
                        .rounded(px(5.0))
                        .bg(if t.is_dark { rgb(0x141414) } else { t.bg_input })
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(8.0))
                        .pr(px(14.0))
                        .child(
                            div()
                                .id("ipc-log-scroll")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&app.ipc_log_scroll_handle)
                                .child(log_rows),
                        )
                        .child(fluent_v_scrollbar(t, &app.ipc_log_scroll_handle)),
                )
                .when(!dbg.obs_last_payload.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .font_family("Consolas")
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(format!("Last broadcast payload: {}", dbg.obs_last_payload)),
                    )
                }),
        )
        // How to Use in OBS Studio
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_icon("help", 14.0, t.accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("How to Use in OBS Studio"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("1. Enable 'OBS Browser Source SSE Caption Bridge' above (and restart Speech Translate if you just toggled it or changed the port).")
                        .child(format!("2. In OBS Studio, add a new Source -> Browser, and paste URL: {obs_url}"))
                        .child("3. Set Width to 1920 and Height to 200 (or match your scene width). Keep 'Shutdown source when not visible' unchecked if you want instant reconnection.")
                        .child("4. Click 'Send Test Caption' above to verify Active OBS Clients increments to 1 and the test line renders transparently over your scene.")
                        .child("5. Tip: For CLI automation or Stream Deck triggers, call `stctl status` or `stctl record toggle` via the Local IPC Server."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .p(px(8.0))
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .child(obs_css.clone()),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("obs-copy-css")
                                .h(px(24.0))
                                .px(px(8.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(obs_css.clone()));
                                    this.state
                                        .lock()
                                        .set_notice(InfoSeverity::Success, "Copied OBS transparent CSS snippet.");
                                }))
                                .child(fluent_icon("copy", 11.0, t.text_primary))
                                .child("Copy CSS"),
                        ),
                ),
        )
}
