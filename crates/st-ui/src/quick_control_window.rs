use crate::dropdown_window::{
    DropdownPopupWindow, DropdownRequest, popup_anchor_below_click, trigger_bounds_tracker,
};
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::platform::{apply_overlay_window_flags, begin_native_window_drag, focus_window_async};
use crate::state::{AppState, UiEvent};
use gpui::*;
use parking_lot::Mutex;
use st_core::AudioCaptureMode;
use std::sync::Arc;
use std::time::Duration;

/// Compact floating Quick Control window with a live dB/noise meter and quick action buttons.
/// Single-instance, draggable, always-on-top toggleable, and safe across Dark & Light themes.
pub struct QuickControlWindow {
    state: Arc<Mutex<AppState>>,
    last_topmost: Option<bool>,
}

impl QuickControlWindow {
    pub fn open(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, cx);
        });
    }

    pub fn close(state: &Arc<Mutex<AppState>>, cx: &mut App) {
        let handle = {
            let mut s = state.lock();
            let handle = s.quick_control_win.take();
            if handle.is_some() {
                s.notify_ui();
            }
            handle
        };
        if let Some(h) = handle {
            cx.defer(move |cx| {
                let _ = h.update(cx, |_, win, _| {
                    win.remove_window();
                });
            });
        }
    }

    pub fn toggle(state: Arc<Mutex<AppState>>, cx: &mut App) {
        let is_open = state.lock().quick_control_win.is_some();
        if is_open {
            {
                let mut s = state.lock();
                s.auto_pip_shown = false;
                s.auto_pip_dismissed_this_hide = true;
            }
            Self::close(&state, cx);
        } else {
            Self::open(state, cx);
        }
    }

    fn open_now(state: Arc<Mutex<AppState>>, cx: &mut App) {
        let existing = state.lock().quick_control_win;
        if let Some(existing) = existing {
            if existing
                .update(cx, |_, win, _| focus_window_async(win))
                .is_ok()
            {
                return;
            }
            state.lock().quick_control_win = None;
        }

        let topmost = state.lock().config.quick_control_always_on_top;
        let bounds = Bounds::centered(None, size(px(476.0), px(136.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: false,
            show: true,
            is_movable: true,
            is_resizable: false,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let handle = window.window_handle();
            {
                let mut s = st.lock();
                s.quick_control_win = Some(handle);
                s.notify_ui();
            }
            // Apply after the platform has shown the popup and finalized its z-order.
            window.on_next_frame(move |window, _| {
                apply_overlay_window_flags(window, topmost, false);
            });

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_: &mut QuickControlWindow, _| {
                    let mut s = st_drop.lock();
                    if s.quick_control_win == Some(handle) {
                        s.quick_control_win = None;
                        s.notify_ui();
                    }
                })
                .detach();

                // Fast local meter refresh (65ms) keeps the dB bar fluid even when main window is hidden.
                cx.spawn(async move |weak, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(65))
                            .await;
                        if weak.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    }
                })
                .detach();

                QuickControlWindow {
                    state: st,
                    last_topmost: Some(topmost),
                }
            })
        })
        .detach();
    }
}

impl Render for QuickControlWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            topmost,
            is_recording,
            is_paused,
            is_monitoring,
            capture_mode,
            enable_translate,
            indicator,
            threshold_db,
            mut metrics,
            live_stage,
            src_name,
        ) = {
            let s = self.state.lock();
            let active_handle = s.capture_handle.as_ref().or(s.monitor_handle.as_ref());
            let m = active_handle.map(|h| *h.metrics.lock()).unwrap_or_default();
            let src = active_handle
                .map(|h| h.device_name.clone())
                .unwrap_or_else(|| match s.config.capture_mode {
                    AudioCaptureMode::Both => "Mic + Speaker".into(),
                    AudioCaptureMode::Microphone => s
                        .config
                        .audio
                        .preferred_mic_device
                        .clone()
                        .unwrap_or_else(|| "Default Mic".into()),
                    AudioCaptureMode::SystemLoopback => s
                        .config
                        .audio
                        .preferred_loopback_device
                        .clone()
                        .unwrap_or_else(|| "System Audio".into()),
                });
            let indicator = crate::overlay::SubtitleIndicator::current(&s);
            (
                s.config.theme,
                s.config.quick_control_always_on_top,
                s.is_recording,
                s.is_paused,
                s.is_monitoring,
                s.config.capture_mode,
                s.config.enable_translate,
                indicator,
                s.profiles
                    .active_asr()
                    .map(|a| a.preprocessing.voice_threshold_db)
                    .unwrap_or(-42.0),
                m,
                s.live_stage.clone(),
                src,
            )
        };

        if self.last_topmost != Some(topmost) {
            apply_overlay_window_flags(window, topmost, false);
            self.last_topmost = Some(topmost);
        }

        let t = resolve_app_theme(&self.state.lock().config, window);
        let _ = theme_mode;
        let [mic_guard, spk_guard, both_guard] = self.state.lock().capture_guards();
        let is_active = is_recording || is_monitoring;
        if !is_active && capture_mode == AudioCaptureMode::Both {
            metrics.input_db = Some([-90.; 2]);
        }
        let (status_lbl, status_col) = audio_signal_status(
            metrics.rms_db,
            metrics.noise_floor_db,
            metrics.is_speech,
            is_paused,
            is_active,
            t,
        );
        let header_status = if is_recording && is_paused {
            "Paused".to_string()
        } else if is_recording {
            live_stage.unwrap_or_else(|| {
                if capture_mode == AudioCaptureMode::Both {
                    "Listening · Mic + Speaker".into()
                } else if capture_mode == AudioCaptureMode::Microphone {
                    "Listening · Mic".into()
                } else {
                    "Listening · Speaker".into()
                }
            })
        } else if is_monitoring {
            format!("Metering · {src_name}")
        } else {
            format!("Quick Control · {src_name}")
        };

        div()
            .id("qc-root")
            .size_full().font_family(crate::fluent::interface_font(cx))
            .rounded(px(9.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .shadow_lg()
            .p(px(10.0))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(8.0))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, win, cx| {
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    {
                        let mut s = this.state.lock();
                        s.quick_control_win = None;
                        s.auto_pip_shown = false;
                        s.auto_pip_dismissed_this_hide = true;
                    }
                    win.remove_window();
                } else if ev.keystroke.key == " " {
                    if this.state.lock().is_recording {
                        let _ = this.state.lock().ui_tx.send(UiEvent::RecordPauseToggle);
                        cx.notify();
                    }
                }
            }))
            // Draggable Header Strip (drag listener scoped strictly to left status area so buttons always receive clicks!)
            .child(
                div()
                    .id("qc-header-row")
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("qc-drag-handle")
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .cursor(CursorStyle::OpenHand)
                            .on_mouse_down(MouseButton::Left, |_, win, _| {
                                begin_native_window_drag(win);
                            })
                            .child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .flex_shrink_0()
                                    .rounded(px(999.0))
                                    .bg(status_col),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(header_status),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .child(
                                guarded_icon_btn(
                                    t,
                                    "qc-pin",
                                    "pin",
                                    topmost,
                                    ActionGuard::ready(if topmost {
                                        "Unpin Quick Control (allow behind windows)"
                                    } else {
                                        "Pin Quick Control (always on top)"
                                    }),
                                    cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.quick_control_always_on_top =
                                            !s.config.quick_control_always_on_top;
                                        s.save_all();
                                        cx.notify();
                                    }),
                                )
                                .w(px(24.0))
                                .h(px(24.0)),
                            )
                            .child(
                                guarded_icon_btn(
                                    t,
                                    "qc-close",
                                    "clear",
                                    false,
                                    ActionGuard::ready("Close Quick Control"),
                                    cx.listener(|this, _, win, _| {
                                        {
                                            let mut s = this.state.lock();
                                            s.quick_control_win = None;
                                            s.auto_pip_shown = false;
                                            s.auto_pip_dismissed_this_hide = true;
                                        }
                                        win.remove_window();
                                    }),
                                )
                                .w(px(24.0))
                                .h(px(24.0)),
                            ),
                    ),
            )
            // Live dB Meter + Noise Floor Strip
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(if let Some(levels) = metrics.input_db {
                        dual_input_meter(t, levels, threshold_db, is_paused, is_active, false)
                    } else { audio_db_meter_canvas(
                        t,
                        metrics.rms_db,
                        metrics.peak_hold_db,
                        metrics.noise_floor_db,
                        threshold_db,
                        metrics.is_speech,
                        is_paused,
                        is_active,
                        14.0,
                    ) })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(10.5))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(status_col)
                                            .child(status_lbl),
                                    )
                                    .child(
                                        div()
                                            .text_color(t.text_muted)
                                            .child(if metrics.input_db.is_some() {
                                                if self.state.lock().config.merge_both_inputs {
                                                    "Merged inputs".into()
                                                } else {
                                                    "Separate inputs".into()
                                                }
                                            } else if is_active {
                                                format!(
                                                    "RMS {:.0} dB · Floor {:.0} dB",
                                                    metrics.rms_db, metrics.noise_floor_db
                                                )
                                            } else {
                                                format!("Gate {:.0} dB · Choose Mic, Speaker, Both or Meter", threshold_db)
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_color(t.text_muted)
                                    .child(format!("Thr {:.0} dB", threshold_db)),
                            ),
                    ),
            )
            // Quick Action Buttons Row
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(guarded_icon_btn(
                                t, "qc-mic", "mic",
                                is_recording && capture_mode == AudioCaptureMode::Microphone,
                                mic_guard,
                                cx.listener(|this, _, _, _| {
                                    let _ = this.state.lock().ui_tx.send(UiEvent::CapturePressed(AudioCaptureMode::Microphone));
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t, "qc-spk", "speaker",
                                is_recording && capture_mode == AudioCaptureMode::SystemLoopback,
                                spk_guard,
                                cx.listener(|this, _, _, _| {
                                    let _ = this.state.lock().ui_tx.send(UiEvent::CapturePressed(AudioCaptureMode::SystemLoopback));
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t, "qc-both", "mic-speaker",
                                is_recording && capture_mode == AudioCaptureMode::Both,
                                both_guard,
                                cx.listener(|this, _, _, _| {
                                    let _ = this.state.lock().ui_tx.send(UiEvent::CapturePressed(AudioCaptureMode::Both));
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t,"qc-input","sliders",false,
                                ActionGuard::check(!is_recording && !is_monitoring,"Choose microphone and speaker devices","Stop capture or monitoring to change inputs"),
                                cx.listener(|this,ev:&ClickEvent,w,cx|{
                                    let st = this.state.clone();
                                    let (_, mut options) = st.lock().audio_device_dropdown(AudioCaptureMode::Both);
                                    for opt in &mut options {
                                        let kind = if opt.id.starts_with("mic:") { "Mic" } else { "Speaker" };
                                        opt.label = format!("{kind} · {}", opt.label);
                                    }
                                    let anchor = popup_anchor_below_click(w, ev.position(), 340.);
                                    DropdownPopupWindow::open(st.clone(), DropdownRequest {
                                        screen_origin: anchor,
                                        width: 340.,
                                        max_height: 380.,
                                        searchable: options.len() > 6,
                                        options,
                                        on_select: Arc::new(move |id| {
                                            let mut s = st.lock();
                                            if !s.is_recording && !s.is_monitoring {
                                                s.set_preferred_audio_device(AudioCaptureMode::Both, &id);
                                                s.notify_ui();
                                            }
                                        })
                                    }, cx);
                                }),
                            ).child(trigger_bounds_tracker()).debug_selector(|| "qc-input".into()))
                            .child(crate::dictation::controls(t,&self.state,true))
                            .child(guarded_icon_btn(
                                t,
                                "qc-pause",
                                if is_paused { "play" } else { "pause" },
                                is_paused,
                                ActionGuard::check(
                                    is_recording,
                                    if is_paused {
                                        "Resume live capture"
                                    } else {
                                        "Pause live capture"
                                    },
                                    "Start recording first to pause",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let _ = this.state.lock().ui_tx.send(UiEvent::RecordPauseToggle);
                                    cx.notify();
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t,
                                "qc-monitor",
                                "waveform",
                                is_monitoring,
                                ActionGuard::check(
                                    !is_recording,
                                    if is_monitoring {
                                        "Stop dB level monitor"
                                    } else {
                                        "Preview audio dB & noise floor (no ASR)"
                                    },
                                    "Already metering active recording",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let _ = this.state.lock().ui_tx.send(UiEvent::ToggleMonitor);
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(div().w(px(1.0)).h(px(18.0)).bg(t.border_subtle))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(guarded_icon_btn(
                                t,
                                "qc-tl",
                                "translate",
                                enable_translate,
                                ActionGuard::ready(if enable_translate {
                                    "Translation ON — click for ASR-only"
                                } else {
                                    "ASR-only — click to enable translation"
                                }),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.enable_translate = !s.config.enable_translate;
                                    s.save_all();
                                    cx.notify();
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t,
                                "qc-overlay",
                                "overlay",
                                indicator.open,
                                ActionGuard::ready(format!("{} floating subtitles · {}",if indicator.open {"Close"}else{"Open"},indicator.label)),
                                cx.listener(|this, _, _, cx| {
                                    let (any_open, mode) = {
                                        let s = this.state.lock();
                                        (
                                            s.combined_overlay_win.is_some()
                                                || s.source_overlay_win.is_some()
                                                || s.translated_overlay_win.is_some(),
                                            s.config.overlay_mode,
                                        )
                                    };
                                    if any_open {
                                        let st = this.state.clone();
                                        cx.defer(move |cx| {
                                            SubtitleOverlayWindow::close_all(&st, cx);
                                        });
                                    } else {
                                        SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                                    }
                                    cx.notify();
                                }),
                            ).relative().child(indicator.badge(t)))
                            .child(guarded_icon_btn(
                                t,
                                "qc-clear",
                                "clear",
                                false,
                                ActionGuard::ready("Clear live subtitles"),
                                cx.listener(|this, _, _, cx| {
                                    this.state.lock().clear_live_subtitles();
                                    cx.notify();
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t,
                                "qc-main",
                                "layout",
                                false,
                                ActionGuard::ready("Open Transcribe page in main window"),
                                cx.listener(|this, _, _, _| {
                                    let _ = this
                                        .state
                                        .lock()
                                        .ui_tx
                                        .send(UiEvent::ShowTranscribePage);
                                }),
                            )),
                    ),
            )
    }
}
