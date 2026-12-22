use crate::{
    fluent::*,
    state::{AppState, InfoSeverity, UiEvent},
};
use gpui::{prelude::FluentBuilder, *};
use parking_lot::Mutex;
use st_core::{AsrBackendTab, AudioCaptureMode as Mode};
use std::sync::Arc;

fn row(t: FluentTheme, icon: &'static str, title: &'static str, value: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .py(px(9.))
        .px(px(12.))
        .child(fluent_icon(icon, 15., t.text_secondary))
        .child(
            div()
                .w(px(104.))
                .flex_shrink_0()
                .text_color(t.text_secondary)
                .child(title),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_color(t.text_primary)
                .child(value),
        )
}

fn details(s: &AppState, t: FluentTheme, mode: Mode) -> Div {
    let cfg = &s.config;
    let p = s.profiles.active_asr();
    let vad = s.live_vad_config();
    let device = |kind, preferred: &Option<String>, fallback: &str| {
        preferred
            .clone()
            .or_else(|| {
                s.audio_devices
                    .iter()
                    .find(|d| d.kind == kind && d.is_default)
                    .map(|d| d.name.clone())
            })
            .unwrap_or_else(|| fallback.into())
            .trim_end_matches(" (WASAPI Loopback)")
            .to_owned()
    };
    let mut inputs = group_box(t).p(px(3.)).flex().flex_col();
    if mode != Mode::SystemLoopback {
        inputs = inputs.child(row(
            t,
            "mic",
            "Microphone",
            device(
                st_audio::AudioDeviceKind::Microphone,
                &cfg.audio.preferred_mic_device,
                "Default microphone",
            ),
        ));
    }
    if mode == Mode::Both {
        inputs = inputs.child(div().mx(px(12.)).h(px(1.)).bg(t.border_subtle));
    }
    if mode != Mode::Microphone {
        inputs = inputs.child(row(
            t,
            "speaker",
            "System audio",
            device(
                st_audio::AudioDeviceKind::SystemLoopback,
                &cfg.audio.preferred_loopback_device,
                "Default loopback",
            ),
        ));
    }
    let mut language = if cfg.source_language == "auto" {
        "Auto detect".to_owned()
    } else {
        s.language_display(&cfg.source_language)
    };
    if cfg.enable_translate {
        language.push_str(&format!(
            " → {} · {}",
            s.language_display(&cfg.target_language),
            s.active_translator_display()
        ));
    } else {
        language.push_str(" · Translation off");
    }
    let model = if p.backend == AsrBackendTab::CloudOpenAi {
        format!("{} · Cloud", p.dropdown_label())
    } else {
        format!("{} · {}", p.dropdown_label(), p.params.device.label())
    };
    let voice = if s.effective_vad() {
        format!(
            "{:.0} dB gate · {} ms silence · {} s maximum",
            vad.energy_gate_db, vad.min_silence_ms, vad.max_segment_secs
        )
    } else {
        "Off".to_owned()
    };
    let filters = s
        .hallucination_packs
        .iter()
        .filter(|pk| {
            cfg.enable_hallucination_filter
                && pk.enabled
                && p.hallucination_pack_ids.contains(&pk.id)
        })
        .map(|pk| pk.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut processing = group_box(t).p(px(3.)).flex().flex_col();
    let stream = if cfg.true_live_streaming {
        format!(
            "Live updates every {} ms",
            cfg.streaming_interval_ms.clamp(400, 2500)
        )
    } else {
        "Completed segments".into()
    };
    for (index, (icon, label, value)) in [
        ("cpu", "Speech model", model),
        ("translate", "Languages", language),
        ("waveform", "Voice detection", voice),
        ("gauge", "Output", stream),
        (
            "shield",
            "Filters",
            if filters.is_empty() {
                "Off".into()
            } else {
                filters
            },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if index > 0 {
            processing = processing.child(div().mx(px(12.)).h(px(1.)).bg(t.border_subtle));
        }
        processing = processing.child(row(t, icon, label, value));
    }
    let mut features = div().flex().flex_wrap().gap(px(7.));
    for (label, on) in [
        ("Speaker labels", s.effective_diarization()),
        ("Word alignment", s.effective_word_alignment()),
        ("Speech output", cfg.s2s.enabled),
    ] {
        features = features.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(5.))
                .px(px(9.))
                .py(px(5.))
                .bg(t.bg_control)
                .text_color(if on { t.text_primary } else { t.text_secondary })
                .child(div().size(px(6.)).rounded_full().bg(if on {
                    t.success
                } else {
                    t.text_muted
                }))
                .child(format!("{label} {}", if on { "on" } else { "off" })),
        );
    }
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(inputs)
        .child(processing)
        .child(features);
    if s.dictation.armed {
        body = body.child(div().text_color(t.accent).child(format!(
            "Dictate · {} after each final result", s.dictation.summary()
        )));
    }
    if mode != Mode::Microphone && cfg.s2s.enabled {
        body = body.child(div().text_color(t.warning).child("Speech output can be captured again. Use a different playback device to avoid feedback."));
    }
    if !s.live_transcript.segments.is_empty() || s.live_partial_text.is_some() {
        body = body.child(
            div()
                .text_color(t.warning)
                .child("Starting clears the current live captions."),
        );
    }
    body
}

pub(crate) struct CaptureReviewWindow {
    state: Arc<Mutex<AppState>>,
    mode: Mode,
    capture_focus: FocusHandle,
    capture_scroll: ScrollHandle,
    skip_capture_review: bool,
}

impl CaptureReviewWindow {
    pub(crate) fn open(state: Arc<Mutex<AppState>>, mode: Mode, cx: &mut App) {
        cx.defer(move |cx| {
            let existing = state.lock().capture_review_win;
            if let Some(handle) = existing {
                if handle
                    .update(cx, |_, win, _| {
                        win.activate_window();
                        crate::platform::focus_window_async(win);
                    })
                    .is_ok()
                {
                    return;
                }
                state.lock().capture_review_win = None;
            }
            {
                let mut s = state.lock();
                if s.opening_capture_review || s.is_recording {
                    return;
                }
                s.opening_capture_review = true;
            }
            let st = state.clone();
            let bounds = Bounds::centered(None, size(px(584.), px(572.)), cx);
            let result = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(520.), px(300.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Review transcription".into()),
                        ..Default::default()
                    }),
                    show: true,
                    focus: true,
                    ..Default::default()
                },
                move |win, cx| {
                    let handle = win.window_handle();
                    let floating = {
                        let mut s = st.lock();
                        s.capture_review_win = Some(handle);
                        s.quick_control_win.is_some() || s.any_toolbar_open()
                    };
                    if floating {
                        crate::platform::apply_overlay_window_flags(win, true, false);
                    }
                    cx.new(|cx| {
                        crate::platform::guard_window_input(win, cx);
                        let cleanup = st.clone();
                        cx.on_release(move |_, _| {
                            let mut s = cleanup.lock();
                            if s.capture_review_win == Some(handle) {
                                s.capture_review_win = None;
                            }
                        })
                        .detach();
                        let capture_focus = cx.focus_handle();
                        win.focus(&capture_focus, cx);
                        Self {
                            state: st,
                            mode,
                            capture_focus,
                            capture_scroll: ScrollHandle::new(),
                            skip_capture_review: false,
                        }
                    })
                },
            );
            cx.spawn(async move |_| {
                let opened = result.await;
                let mut s = state.lock();
                s.opening_capture_review = false;
                if let Err(err) = opened {
                    s.set_notice(
                        InfoSeverity::Error,
                        format!("Could not open transcription review · {err}"),
                    );
                    s.notify_ui();
                }
            })
            .detach();
        });
    }

    fn confirm_capture(&self, win: &mut Window, cx: &mut Context<Self>) {
        {
            let s = self.state.lock();
            if s.is_recording || s.capture_readiness_reason(self.mode).is_some() {
                drop(s);
                cx.notify();
                return;
            }
            let _ = s.ui_tx.send(UiEvent::CaptureConfirmed(
                self.mode,
                self.skip_capture_review,
            ));
        }
        win.remove_window();
    }
}

impl Render for CaptureReviewWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = FluentTheme::from_mode(self.state.lock().config.theme);
        let mode = self.mode;
        let (body, reason) = {
            let s = self.state.lock();
            (details(&s, t, mode), s.capture_readiness_reason(mode))
        };
        let guard = match &reason {
            Some(reason) => ActionGuard::disabled(reason.clone()),
            None => ActionGuard::ready("Start transcription"),
        };
        let (icon, hint) = match mode {
            Mode::Microphone => ("mic", "Record your microphone."),
            Mode::SystemLoopback => ("speaker", "Capture audio playing on your computer."),
            Mode::Both => (
                "mic-speaker",
                if self.state.lock().config.merge_both_inputs {
                    "Mix microphone and system audio into one transcript."
                } else {
                    "Transcribe separately with Mic and Speaker labels."
                },
            ),
        };
        div()
            .id("capture-review")
            .size_full()
            .bg(t.bg_popup)
            .text_color(t.text_primary)
            .on_mouse_move(|ev, win, _| {
                handle_scrollbar_drag_move(ev, win);
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_scrollbar_drag();
            })
            .text_xs()
            .track_focus(&self.capture_focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, win, cx| {
                match e.keystroke.key.as_str() {
                    "escape" => win.remove_window(),
                    "enter" => this.confirm_capture(win, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .size_full()
                    .bg(t.bg_popup)
                    .border_1()
                    .border_color(t.border_control)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(20.))
                            .pt(px(18.))
                            .pb(px(14.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .size(px(38.))
                                    .rounded(px(9.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(t.accent)
                                    .child(fluent_icon(icon, 21., t.accent_text)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("Start transcription?"),
                                    )
                                    .child(div().text_color(t.text_secondary).child(hint)),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("capture-review-body")
                                    .overflow_y_scroll()
                                    .track_scroll(&self.capture_scroll)
                                    .px(px(20.))
                                    .pb(px(16.))
                                    .child(body)
                                    .when_some(reason, |d, r| {
                                        d.child(div().mt(px(10.)).text_color(t.warning).child(r))
                                    }),
                            )
                            .child(fluent_v_scrollbar(t, &self.capture_scroll)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .flex_wrap()
                            .px(px(20.))
                            .py(px(14.))
                            .bg(t.bg_canvas)
                            .border_t_1()
                            .border_color(t.border_subtle)
                            .child(
                                div()
                                    .id("capture-skip")
                                    .flex_1()
                                    .min_w(px(145.))
                                    .child(fluent_checkbox(
                                        t,
                                        self.skip_capture_review,
                                        "Don’t ask again",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.skip_capture_review = !this.skip_capture_review;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("capture-cancel")
                                    .child("Cancel")
                                    .on_click(|_, win, _| win.remove_window()),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "capture-start",
                                    true,
                                    guard,
                                    cx.listener(|this, _, win, cx| this.confirm_capture(win, cx)),
                                )
                                .child(fluent_icon("play", 14., t.accent_text))
                                .child("Start transcription"),
                            ),
                    ),
            )
    }
}
