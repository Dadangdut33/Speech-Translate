use crate::{SpeechTranslateApp, fluent::*, state::AppState};
use gpui::{prelude::FluentBuilder, *};
use st_core::{AsrBackendTab, AudioCaptureMode as Mode};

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

impl SpeechTranslateApp {
    fn confirm_capture(&mut self, cx: &mut Context<Self>) {
        let Some(mode) = self.pending_capture else {
            return;
        };
        {
            let mut s = self.state.lock();
            if s.is_recording || s.capture_readiness_reason(mode).is_some() {
                return;
            }
            s.config.capture_mode = mode;
            if self.skip_capture_review {
                s.config.confirm_transcription = false;
            }
            s.mark_save_dirty();
        }
        self.toggle_live_recording(cx);
    }

    pub(crate) fn capture_review(
        &self,
        t: FluentTheme,
        mode: Mode,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
        let h = f32::from(window.viewport_size().height);
        div()
            .id("capture-review")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000088))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .track_focus(&self.capture_focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                cx.stop_propagation();
                if e.keystroke.key.eq_ignore_ascii_case("escape") {
                    this.pending_capture = None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .w(px(554.))
                    .max_w(relative(0.94))
                    .rounded(px(12.))
                    .shadow_lg()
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
                            .max_h(px((h - 200.).max(100.)))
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
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pending_capture = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "capture-start",
                                    true,
                                    guard,
                                    cx.listener(|this, _, _, cx| this.confirm_capture(cx)),
                                )
                                .child(fluent_icon("play", 14., t.accent_text))
                                .child("Start transcription"),
                            ),
                    ),
            )
    }
}
