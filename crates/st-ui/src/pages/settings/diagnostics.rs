use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::*;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// HARDWARE & AUDIO DEBUG (Image #16 + Issue #81)
// ---------------------------------------------------------------------------
pub(super) fn render_hardware_debug(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (snap, devs, dev_page, devices_sort) = {
        let s = app.state.lock();
        (
            s.telemetry_snapshot.clone(),
            s.audio_devices.clone(),
            s.audio_dev_page,
            s.table_sorts.get("devices").copied(),
        )
    };

    let mut indexed_devs: Vec<(usize, &_)> = devs.iter().enumerate().collect();
    if let Some((col, asc)) = devices_sort {
        indexed_devs.sort_by(|(ia, a), (ib, b)| {
            let ord = match col {
                0 => ia.cmp(ib),
                1 => crate::columns::cmp_ci(&a.name, &b.name),
                2 => crate::columns::cmp_ci(&format!("{:?}", a.kind), &format!("{:?}", b.kind)),
                3 => a.sample_rate.unwrap_or(0).cmp(&b.sample_rate.unwrap_or(0)),
                4 => a.channels.unwrap_or(0).cmp(&b.channels.unwrap_or(0)),
                5 => b.is_default.cmp(&a.is_default),
                _ => std::cmp::Ordering::Equal,
            };
            crate::columns::apply_sort_dir(ord, asc).then_with(|| ia.cmp(ib))
        });
    }

    let per_page = 12usize;
    let total_devs = indexed_devs.len();
    let total_pages = total_devs.div_ceil(per_page).max(1);
    let safe_page = dev_page.min(total_pages - 1);
    let start = safe_page * per_page;
    let end = (start + per_page).min(total_devs);

    let devices_cols = app.columns.table(
        "devices",
        1,
        [
            (30., 20.),
            (0., 150.),
            (120., 60.),
            (80., 55.),
            (60., 30.),
            (60., 40.),
        ],
    );
    let mut dev_rows = div().flex().flex_col();
    for &(orig_i, d) in &indexed_devs[start..end] {
        let i = orig_i;
        dev_rows = dev_rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .text_xs()
                .child(
                    div()
                        .w(devices_cols.width(0))
                        .flex_shrink_0()
                        .text_color(t.text_muted)
                        .child(format!("{}", i + 1)),
                )
                .child(
                    devices_cols
                        .cell(1)
                        .text_color(t.text_primary)
                        .child(d.name.clone()),
                )
                .child(
                    div()
                        .w(devices_cols.width(2))
                        .flex_shrink_0()
                        .text_color(t.accent)
                        .child(format!("{:?}", d.kind)),
                )
                .child(
                    div()
                        .w(devices_cols.width(3))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(
                            d.sample_rate
                                .map(|r| format!("{r} Hz"))
                                .unwrap_or_else(|| "—".into()),
                        ),
                )
                .child(
                    div()
                        .w(devices_cols.width(4))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(
                            d.channels
                                .map(|c| format!("{c} ch"))
                                .unwrap_or_else(|| "—".into()),
                        ),
                )
                .child(
                    div()
                        .w(devices_cols.width(5))
                        .flex_shrink_0()
                        .text_color(if d.is_default {
                            t.success
                        } else {
                            t.text_muted
                        })
                        .child(if d.is_default { "Yes" } else { "No" }),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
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
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("GPU & Compute Verification"))
                        .child(
                            fluent_btn(t, false)
                                .id("hw-refresh")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::AppState::refresh_hardware(&this.state);
                                    cx.notify();
                                }))
                                .child(fluent_icon("refresh", 12.0, t.text_primary))
                                .child("Refresh"),
                        ),
                )
                .child(div().text_xs().text_color(t.accent).child(snap.status_pill_text()))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!(
                            "CPU: {} ({} threads) • RAM: {:.1}/{:.1} GB • Note: Windows Task Manager's default 3D graph often shows ~2% when CUDA/Compute is active.",
                            snap.cpu_brand,
                            snap.cpu_cores,
                            snap.ram_used_mb as f32 / 1024.0,
                            snap.ram_total_mb as f32 / 1024.0
                        )),
                ),
        )
        .child(
            group_box(t).locate(app,t,"audio-hardware")
                .p(px(0.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .children(crate::columns::sortable_header(
                            &devices_cols,
                            "devices",
                            t,
                            devices_sort,
                            [
                                ("#", true),
                                ("Connected Audio Device", true),
                                ("Mode", true),
                                ("Rate", true),
                                ("Ch", true),
                                ("Default", true),
                            ],
                            |s| s.audio_dev_page = 0,
                            cx,
                        )),
                )
                .child(dev_rows)
                .child(fluent_pagination_bar(
                    t,
                    "hw-dev",
                    safe_page,
                    per_page,
                    total_devs,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().audio_dev_page = 0;
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.audio_dev_page = s.audio_dev_page.saturating_sub(1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.audio_dev_page = (s.audio_dev_page + 1).min(total_pages - 1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().audio_dev_page = total_pages - 1;
                        cx.notify();
                    }),
                )),
        )
}

pub(super) fn render_logging(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, paths) = {
        let s = app.state.lock();
        (s.config.clone(), s.paths.clone())
    };
    let section = div().flex().flex_col().gap(px(8.0)).child(
        div()
            .text_lg()
            .font_weight(FontWeight::BOLD)
            .child("Logging"),
    );
    #[cfg(windows)]
    let section = section.child(setting_card(
        t,
        "terminal",
        "Show Windows console",
        "Open a separate console for diagnostic output on the next launch. In-app logs remain available either way.",
        div()
            .id("gen-log-console")
            .debug_selector(|| "gen-log-console".into())
            .on_click(cx.listener(|this, _, _, cx| {
                {
                    let mut s = this.state.lock();
                    s.config.logging.show_console = !s.config.logging.show_console;
                    s.save_all();
                }
                cx.notify();
            }))
            .child(fluent_switch(t, cfg.logging.show_console)),
    ).locate(app, t, "show-windows-console"));
    section
        .child(setting_card(
            t,
            "terminal",
            "Write log file to disk",
            "Store daily runtime logs on disk so bugs and audio/runtime errors can be inspected later (applies on restart).",
            div()
                .id("gen-log-disk")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.logging.write_to_disk = !s.config.logging.write_to_disk;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.logging.write_to_disk)),
        ).locate(app,t,"write-log-file-to-disk"))
        .child(setting_card(
            t,
            "folder",
            "Log directory",
            format!("Current: {}", paths.logs_dir.display()),
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-browse")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, _| {
                            let st = this.state.clone();
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title("Choose Log Directory")
                                    .pick_folder()
                                {
                                    let mut s = st.lock();
                                    s.set_dir_override("logs", Some(dir));
                                    s.notify_ui();
                                }
                            });
                        }))
                        .child("Browse..."),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-open")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, _| {
                            let d = this.state.lock().paths.logs_dir.clone();
                            let _ = open::that(d);
                        }))
                        .child("Open"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-reset")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().request_confirm(
                                "Reset Log Directory?",
                                "Reset the log directory back to the default subdirectory under your base storage location?",
                                "Reset Path",
                                false,
                                |s| {
                                    s.set_dir_override("logs", None);
                                    s.set_notice(InfoSeverity::Info, "Reset log directory back to default.");
                                },
                            );
                            cx.notify();
                        }))
                        .child("Reset"),
                ),
        ).locate(app,t,"log-directory"))
        .child(setting_card(
            t,
            "shield",
            "Suppress third-party loggers",
            "Reduce verbose log output from external libraries and HTTP dependencies.",
            div()
                .id("gen-log-suppress")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.logging.suppress_third_party = !s.config.logging.suppress_third_party;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.logging.suppress_third_party)),
        ).locate(app,t,"suppress-third-party-loggers"))
        .child(setting_card(
            t,
            "sliders",
            "Log level",
            "Choose how verbose the application log should be (takes effect on next launch).",
            combo_trigger(t, cfg.logging.log_level.clone(), false)
                .id("gen-log-level-cb")
                .w(px(120.0))
                .h(px(28.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let cur = this.state.lock().config.logging.log_level.clone();
                        let opts = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"]
                            .into_iter()
                            .map(|l| DropdownOption::simple(l, l, cur.eq_ignore_ascii_case(l)))
                            .collect();
                        let st = this.state.clone();
                        let st_cb = st.clone();
                        DropdownPopupWindow::open(
                            st,
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 140.0),
                                width: 140.0,
                                max_height: 200.0,
                                searchable: false,
                                options: opts,
                                on_select: Arc::new(move |val| {
                                    let mut s = st_cb.lock();
                                    s.config.logging.log_level = val;
                                    s.save_all();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        ).locate(app,t,"log-level"))
        .child(setting_card(
            t,
            "history",
            "Log rotation days",
            "Automatically delete log files older than this many days on launch.",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-rot-dn")
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.logging.rotation_days =
                                s.config.logging.rotation_days.saturating_sub(1).max(1);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("-"),
                )
                .child(
                    div()
                        .w(px(46.0))
                        .text_center()
                        .text_xs()
                        .text_color(t.text_primary)
                        .child(format!("{} d", cfg.logging.rotation_days)),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-rot-up")
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.logging.rotation_days =
                                (s.config.logging.rotation_days + 1).min(90);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("+"),
                ),
        ).locate(app,t,"log-rotation-days"))
}
