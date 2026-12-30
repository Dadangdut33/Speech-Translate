use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::AppState;
use gpui::*;
use std::sync::Arc;

const REFRESH_OPTIONS: &[(u32, &str)] = &[
    (0, "Off (manual / on-inference only)"),
    (1, "Every 1 second"),
    (2, "Every 2 seconds"),
    (5, "Every 5 seconds (Default)"),
    (10, "Every 10 seconds"),
    (30, "Every 30 seconds"),
    (60, "Every 60 seconds"),
];

const FORMAT_PRESETS: &[(&str, &str)] = &[
    ("Default", ""),
    ("Compact GPU", "{gpu} · {vram} · {util}"),
    ("GPU + RAM", "{gpu} · VRAM {vram} · RAM {ram} · {util}"),
    ("Minimal", "{accel} · {util} · {status}"),
];

fn refresh_interval_label(secs: u32) -> String {
    REFRESH_OPTIONS
        .iter()
        .find(|&&(s, _)| s == secs)
        .map(|&(_, lbl)| lbl.to_string())
        .unwrap_or_else(|| format!("Every {secs} seconds"))
}

pub(super) fn render_status_bar_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (sb_cfg, preview_text) = {
        let s = app.state.lock();
        let active_asr = s
            .profiles
            .active_asr()
            .map(|a| a.dropdown_label())
            .unwrap_or_else(|| "No ASR profile".into());
        let active_tts = s
            .profiles
            .active_tts()
            .map(|p| p.dropdown_label())
            .unwrap_or_else(|| "No TTS profile".into());
        let preview = s.telemetry_snapshot.format_status_text(
            &s.config.status_bar.custom_format,
            &active_asr,
            &active_tts,
            s.is_recording,
        );
        (s.config.status_bar.clone(), preview)
    };

    let cur_secs = sb_cfg.refresh_interval_secs;
    let interval_opts: Vec<DropdownOption> = REFRESH_OPTIONS
        .iter()
        .map(|&(secs, lbl)| DropdownOption::simple(secs.to_string(), lbl, secs == cur_secs))
        .collect();

    let mut preset_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for &(label, tpl) in FORMAT_PRESETS {
        let is_active = sb_cfg.custom_format.trim() == tpl;
        let tpl_owned = tpl.to_string();
        preset_row = preset_row.child(
            fluent_btn(t, is_active)
                .id(SharedString::from(format!("sb-preset-{label}")))
                .h(px(24.0))
                .px(px(8.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.status_bar_format_input
                        .update(cx, |inp, cx| inp.set_value(tpl_owned.clone(), cx));
                    {
                        let mut s = this.state.lock();
                        s.config.status_bar.custom_format = tpl_owned.clone();
                        s.save_all();
                    }
                    cx.notify();
                }))
                .child(label),
        );
    }

    group_box(t)
        .locate(app, t, "status-bar-telemetry")
        .debug_selector(|| "status-bar-settings-card".into())
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Status Bar & Hardware Telemetry"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("sb-refresh-now")
                        .h(px(24.0))
                        .px(px(8.0))
                        .on_click(cx.listener(|this, _, _, _| {
                            AppState::refresh_hardware(&this.state);
                        }))
                        .child(fluent_icon("refresh", 11.0, t.text_primary))
                        .child("Refresh now"),
                ),
        )
        .child(setting_card(
            t,
            "layout",
            "Show bottom status bar",
            "Display hardware telemetry and active profile summary along the bottom edge of the window.",
            div()
                .id("sb-show-sw")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.status_bar.show_status_bar = !s.config.status_bar.show_status_bar;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, sb_cfg.show_status_bar)),
        ))
        .child(setting_card(
            t,
            "terminal",
            "Automatically show Setup log",
            "Open the status bar console for model downloads and runtime setup, then close it when finished.",
            div()
                .id("sb-auto-setup-log")
                .debug_selector(|| "sb-auto-setup-log".into())
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        let cfg = &mut s.config.status_bar;
                        cfg.auto_show_setup_log = !cfg.auto_show_setup_log;
                        s.save_all();
                    }
                    cx.notify();
                }))
                .child(fluent_switch(t, sb_cfg.auto_show_setup_log)),
        ))
        .child(setting_card(
            t,
            "waveform",
            "Show active speech profile",
            "Display the active STT/ASR profile name on the right side of the status bar.",
            div()
                .id("sb-show-profile-sw")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.status_bar.show_active_profile =
                        !s.config.status_bar.show_active_profile;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, sb_cfg.show_active_profile)),
        ))
        .child(setting_card(
            t,
            "refresh",
            "Hardware telemetry update interval",
            "How often GPU VRAM, compute utilization, and RAM usage refresh in the status bar.",
            combo_trigger(t, refresh_interval_label(cur_secs), false)
                .id("sb-interval-cb")
                .debug_selector(|| "sb-interval-cb".into())
                .w(px(230.0))
                .h(px(28.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let st = this.state.clone();
                        let st_cb = st.clone();
                        DropdownPopupWindow::open(
                            st,
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                                width: 240.0,
                                max_height: 260.0,
                                searchable: false,
                                options: interval_opts.clone(),
                                on_select: Arc::new(move |val| {
                                    if let Ok(secs) = val.parse::<u32>() {
                                        let mut s = st_cb.lock();
                                        s.config.status_bar.refresh_interval_secs = secs;
                                        s.save_all();
                                        s.notify_ui();
                                    }
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_primary)
                                .child("Custom status bar text"),
                        )
                        .child(preset_row),
                )
                .child(
                    div()
                        .debug_selector(|| "sb-format-input".into())
                        .child(app.status_bar_format_input.clone()),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_muted)
                                .child("Preview:"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(preview_text),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(
                            "Leave empty for default. Placeholders: {accel}, {gpu}, {cpu}, {cores}, {vram}, {vram_used}, {vram_total}, {util}, {ram}, {ram_used}, {ram_total}, {rtf}, {model}, {asr}, {tts}, {status}",
                        ),
                ),
        )
}
