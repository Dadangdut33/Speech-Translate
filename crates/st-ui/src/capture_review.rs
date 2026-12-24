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

fn planned_runtime(
    p: &st_core::AsrEngineProfile,
    rust: Option<st_core::RustEngine>,
    dir: &std::path::Path,
    resolution: st_core::RuntimeResolutionMode,
) -> String {
    match p.backend {
        AsrBackendTab::Qwen | AsrBackendTab::Trit | AsrBackendTab::Kyutai => {
            let Some(engine) = rust else {
                return "Choose a speech model in Settings".into();
            };
            let device = if matches!(engine, st_core::RustEngine::Qwen)
                || matches!(
                    p.params.device,
                    st_core::ComputeDevice::Cpu | st_core::ComputeDevice::Auto
                ) {
                "CPU"
            } else {
                "GPU requested"
            };
            format!("{} · {device} · Per segment", engine.label())
        }
        AsrBackendTab::CloudOpenAi => format!("Remote API · {}", p.remote_model),
        AsrBackendTab::OnnxLocal => format!(
            "Sherpa ONNX · {} · Per segment",
            st_models::sherpa::Provider::selected(&p.params).label()
        ),
        AsrBackendTab::WhisperCpp => {
            let prefer_gpu = !matches!(p.params.device, st_core::ComputeDevice::Cpu);
            let policy = if !prefer_gpu {
                "CPU forced"
            } else {
                "GPU preferred"
            };
            if st_asr::WHISPER_CPP_ENABLED {
                return format!("Built-in whisper.cpp · {policy}");
            }
            let selected = st_models::find_managed_whisper_server(dir, resolution, prefer_gpu)
                .map(|(_, d)| ("whisper-server", d))
                .or_else(|| {
                    st_models::find_managed_whisper_cli(dir, resolution, prefer_gpu)
                        .map(|(_, d)| ("whisper-cli", d))
                });
            match selected {
                Some((engine, _)) if !prefer_gpu => format!("{engine} · CPU forced"),
                Some((engine, device)) if matches!(device.as_str(), "System" | "Local") => {
                    format!("{engine} · {device} · Device selected at startup")
                }
                Some((engine, device)) => format!("{engine} · {device} runtime · {policy}"),
                None => "No whisper.cpp runtime found · Install one in Settings".into(),
            }
        }
    }
}

fn details(s: &AppState, t: FluentTheme, mode: Mode, plan: &str) -> Div {
    let cfg = &s.config;
    let Some(p) = s.profiles.active_asr() else {
        return div()
            .text_xs()
            .text_color(t.text_muted)
            .child("No ASR profile configured. Add one in Settings → STT / ASR.");
    };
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
    let model = s
        .registry
        .get(&p.model_id)
        .map(|m| m.spec.display_name)
        .filter(|_| p.backend != AsrBackendTab::CloudOpenAi)
        .unwrap_or_else(|| format!("{} · {}", p.backend.short_tag(), p.name));
    let hw = &s.telemetry_snapshot;
    let mut hardware = hw
        .primary_gpu()
        .map(|gpu| {
            let mem = gpu
                .vram_total_mb
                .map(|v| format!(" · {:.1} GB VRAM", v as f64 / 1024.))
                .unwrap_or_default();
            format!("{}{} · {}", gpu.name, mem, hw.cpu_brand)
        })
        .unwrap_or_else(|| format!("{} · No GPU reported", hw.cpu_brand));
    if hw.active_model_label.as_deref() == Some(model.as_str())
        && let Some(ms) = hw.last_inference_ms
        && p.backend != AsrBackendTab::CloudOpenAi
    {
        hardware.push_str(&format!(
            " · Last run reported {} ({ms} ms)",
            hw.active_accelerator.label()
        ));
    }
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
            "Preview interval · {} ms",
            cfg.streaming_interval_ms.clamp(400, 2500)
        )
    } else {
        "Completed segments".into()
    };
    for (index, (icon, label, value)) in [
        ("cpu", "Speech model", model),
        ("gauge", "Planned run", plan.to_string()),
        ("info", "Detected locally", hardware),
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
            "Dictate · {} after each final result",
            s.dictation.summary()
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
    plan: String,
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
            let bounds = Bounds::centered(None, size(px(636.), px(660.)), cx);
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
                        crate::platform::set_window_topmost(win, true);
                    }
                    cx.new(|cx| {
                        crate::platform::guard_window_input(win, cx);
                        let cleanup = st.clone();
                        cx.on_release(move |_: &mut CaptureReviewWindow, _| {
                            let mut s = cleanup.lock();
                            if s.capture_review_win == Some(handle) {
                                s.capture_review_win = None;
                            }
                        })
                        .detach();
                        let plan_inputs = {
                            let s = st.lock();
                            s.profiles.active_asr().map(|p| {
                                (
                                    p.clone(),
                                    s.registry.get(&p.model_id).and_then(|m| {
                                        match m.spec.runtime {
                                            st_core::ModelRuntime::RustAsr(engine) => Some(engine),
                                            _ => None,
                                        }
                                    }),
                                    s.paths.runtimes_dir.clone(),
                                    s.config.runtime_resolution_mode,
                                )
                            })
                        };
                        let initial_plan = if plan_inputs.is_some() {
                            "Checking installed runtimes…".into()
                        } else {
                            "No ASR profile configured yet".into()
                        };
                        if let Some((profile, rust, dir, resolution)) = plan_inputs {
                            cx.spawn(async move |weak, cx| {
                                let plan = cx
                                    .background_executor()
                                    .spawn(async move {
                                        planned_runtime(&profile, rust, &dir, resolution)
                                    })
                                    .await;
                                let _ = weak.update(cx, |this, cx| {
                                    this.plan = plan;
                                    cx.notify();
                                });
                            })
                            .detach();
                        }
                        let capture_focus = cx.focus_handle();
                        win.focus(&capture_focus, cx);
                        Self {
                            state: st,
                            mode,
                            capture_focus,
                            capture_scroll: ScrollHandle::new(),
                            plan: initial_plan,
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::fluent::theme_from_mode(self.state.lock().config.theme);
        let mica = self.state.lock().config.enable_mica_backdrop;
        crate::platform::apply_fluent_window_backdrop(window, t.is_dark, mica);
        let mode = self.mode;
        let (body, reason) = {
            let s = self.state.lock();
            (
                details(&s, t, mode, &self.plan),
                s.capture_readiness_reason(mode),
            )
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
            .font_family(crate::fluent::interface_font(cx))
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
