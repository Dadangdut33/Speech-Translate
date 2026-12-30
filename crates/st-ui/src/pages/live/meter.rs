use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::AudioCaptureMode;
use std::sync::Arc;

pub(super) struct MeterCtx<'a> {
    pub is_recording: bool,
    pub is_paused: bool,
    pub is_monitoring: bool,
    pub meter_active: bool,
    pub meter_expanded: bool,
    pub meter_mode: AudioCaptureMode,
    pub meter_source_name: &'a str,
    pub meter_src_opts: &'a [DropdownOption],
    pub meter_status_lbl: &'a str,
    pub meter_status_col: Rgba,
    pub metrics: st_audio::AudioCaptureMetrics,
    pub pp_cfg: &'a st_core::VoicePreprocessingConfig,
}

pub(super) fn render_audio_meter(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    ctx: MeterCtx<'_>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let MeterCtx {
        is_recording,
        is_paused,
        is_monitoring,
        meter_active,
        meter_expanded,
        meter_mode,
        meter_source_name,
        meter_src_opts,
        meter_status_lbl,
        meter_status_col,
        metrics,
        pp_cfg,
    } = ctx;
    let meter_source_name = meter_source_name.to_string();
    let meter_src_opts = meter_src_opts.to_vec();
    let meter_status_lbl = meter_status_lbl.to_string();
    div()
        .flex_shrink_0()
        .w_full()
        // Bottom Collapsible Audio Source dB Meter & Noise Indicator
        .child(
            div()
                .flex_shrink_0()
                .w_full()
                .rounded(px(6.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .px(px(10.0))
                .py(px(if meter_expanded { 7.0 } else { 5.0 }))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .child(
                                    div()
                                        .id("live-meter-toggle")
                                        .debug_selector(|| "live-meter-toggle".into())
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .px(px(2.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(t.bg_control_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.audio_meter_expanded = !s.config.audio_meter_expanded;
                                            s.save_all();
                                            drop(s);
                                            cx.notify();
                                        }))
                                        .child(fluent_icon(
                                            if meter_expanded { "chevron-down" } else { "chevron-right" },
                                            12.0,
                                            t.text_muted,
                                        ))
                                        .child(fluent_icon(
                                            match meter_mode {
                                                AudioCaptureMode::Both => "mic-speaker",
                                                AudioCaptureMode::SystemLoopback => "speaker",
                                                AudioCaptureMode::Microphone => "mic",
                                            },
                                            12.0,
                                            if meter_active { t.accent } else { t.text_secondary },
                                        )),
                                )
                                .when(is_recording, |r| {
                                    r.child(
                                        div()
                                            .max_w(px(260.0))
                                            .truncate()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(meter_source_name.clone()),
                                    )
                                })
                                .when(!is_recording, |r| {
                                    r.child(
                                        combo_trigger(t, meter_source_name.clone(), false)
                                            .id("live-meter-src-cb")
                                            .max_w(px(260.0))
                                            .h(px(24.0))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    let opts = meter_src_opts.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                300.0,
                                                            ),
                                                            width: 300.0,
                                                            max_height: 280.0,
                                                            searchable: true,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                if val == "__follow__" {
                                                                    s.meter_source_override = None;
                                                                } else if let Some((tag, name)) = val.split_once("::") {
                                                                    let mode = if tag == "Speaker" {
                                                                        AudioCaptureMode::SystemLoopback
                                                                    } else {
                                                                        AudioCaptureMode::Microphone
                                                                    };
                                                                    s.meter_source_override = Some((mode, name.to_string()));
                                                                }
                                                                let was_mon = s.is_monitoring && !s.is_recording;
                                                                if was_mon {
                                                                    let _ = s.ui_tx.send(crate::state::UiEvent::ToggleMonitor);
                                                                    let _ = s.ui_tx.send(crate::state::UiEvent::ToggleMonitor);
                                                                }
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    )
                                })
                                .child(badge(
                                    Rgba { a: 0.16, ..meter_status_col },
                                    meter_status_col,
                                    meter_status_lbl,
                                ))
                                .when(!meter_expanded && metrics.input_db.is_none(), |r| {
                                    r.child(
                                        div()
                                            .flex_1()
                                            .min_w(px(90.0))
                                            .max_w(px(220.0))
                                            .child(audio_db_meter_canvas(
                                                t,
                                                metrics.rms_db,
                                                metrics.peak_hold_db,
                                                metrics.noise_floor_db,
                                                pp_cfg.voice_threshold_db,
                                                metrics.is_speech,
                                                is_paused,
                                                meter_active,
                                                8.0,
                                            )),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(if let Some([mic, speaker]) = metrics.input_db && !meter_expanded {
                                            if meter_active {
                                                format!("Mic {mic:.0} dB  ·  Speaker {speaker:.0} dB")
                                            } else {
                                                "Mic — dB  ·  Speaker — dB".into()
                                            }
                                        } else if metrics.input_db.is_some() {
                                            if app.state.lock().config.merge_both_inputs { "Merged inputs".to_owned() } else { "Separate inputs".to_owned() }
                                        } else if meter_active {
                                            format!(
                                                "{:.0} dB · Floor {:.0} dB",
                                                metrics.rms_db, metrics.noise_floor_db
                                            )
                                        } else {
                                            format!("Gate {:.0} dB", pp_cfg.voice_threshold_db)
                                        }),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "live-meter-monitor",
                                        is_monitoring,
                                        ActionGuard::check(
                                            !is_recording,
                                            if is_monitoring {
                                                "Stop live dB level monitor"
                                            } else {
                                                "Monitor audio dB & noise floor without running ASR"
                                            },
                                            "Meter is already live during active capture",
                                        ),
                                        cx.listener(|this, _, _, cx| {
                                            this.toggle_audio_monitor(cx);
                                        }),
                                    )
                                    .h(px(22.0))
                                    .px(px(8.0))
                                    .child(if is_monitoring { "Stop Meter" } else { "Test Level" }),
                                ),
                        ),
                )
                .when_some(metrics.input_db.filter(|_| meter_expanded), |d, levels| d.child(
                    dual_input_meter(t, levels, pp_cfg.voice_threshold_db, is_paused, meter_active, true)
                        .debug_selector(|| "live-dual-meter".into())))
                .when(meter_expanded && metrics.input_db.is_none(), |d| {
                    d.child(audio_db_meter_canvas(
                        t,
                        metrics.rms_db,
                        metrics.peak_hold_db,
                        metrics.noise_floor_db,
                        pp_cfg.voice_threshold_db,
                        metrics.is_speech,
                        is_paused,
                        meter_active,
                        14.0,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child("-70 dB        -60        -40        -20        -10        0 dB")
                            .child(format!(
                                "Gate: {:.0} dB  ·  Peak: {}  ·  AGC: {}  ·  NS: {}",
                                pp_cfg.voice_threshold_db,
                                if meter_active {
                                    format!("{:.0} dB", metrics.peak_hold_db)
                                } else {
                                    "--".into()
                                },
                                if pp_cfg.enabled && pp_cfg.auto_gain_enabled {
                                    format!("{:+.1} dB", metrics.gain_applied_db)
                                } else {
                                    "Off".into()
                                },
                                if pp_cfg.enabled && pp_cfg.noise_suppression_enabled {
                                    format!("{:.0}%", pp_cfg.noise_suppression_strength * 100.0)
                                } else {
                                    "Off".into()
                                },
                            )),
                    )
                }),
        )
}
