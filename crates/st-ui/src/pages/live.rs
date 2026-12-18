use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_audio::AudioDeviceKind;
use st_core::{AudioCaptureMode, TranslatorKind};

pub fn render_live_studio(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        is_recording,
        active_profile,
        all_profiles,
        model_label,
        model_ready,
        devices,
        metrics,
        segments,
        speakers,
    ) = {
        let s = app.state.lock();
        let prof = s.profiles.active().clone();
        let all_p: Vec<(String, String)> = s
            .profiles
            .profiles
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        let m_info = s.registry.get(&prof.asr_model_id);
        let m_label = m_info
            .as_ref()
            .map(|m| format!("{} [{}]", m.spec.display_name, m.spec.quantization.label()))
            .unwrap_or_else(|| prof.asr_model_id.clone());
        let m_ready = m_info.as_ref().is_some_and(|m| m.state.is_ready());
        let devs = s.audio_devices.clone();
        let met = s
            .capture_handle
            .as_ref()
            .map(|h| *h.metrics.lock())
            .unwrap_or_default();
        (
            s.is_recording,
            prof,
            all_p,
            m_label,
            m_ready,
            devs,
            met,
            s.live_transcript.segments.clone(),
            s.live_transcript.speakers.clone(),
        )
    };

    let filtered_devices: Vec<String> = devices
        .iter()
        .filter(|d| match active_profile.capture_mode {
            AudioCaptureMode::Microphone => d.kind == AudioDeviceKind::Microphone,
            AudioCaptureMode::SystemLoopback => d.kind == AudioDeviceKind::SystemLoopback,
        })
        .map(|d| d.name.clone())
        .collect();

    let current_device_label = filtered_devices
        .first()
        .cloned()
        .unwrap_or_else(|| "System Default Audio Device".into());

    // Normalized 0..1 audio meter bar width
    let meter_pct = ((metrics.rms_db + 70.0) / 70.0).clamp(0.0, 1.0);
    let meter_color = if metrics.is_speech {
        t.success
    } else {
        t.accent
    };

    // Quick Profile pills
    let mut profile_strip = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for (pid, pname) in all_profiles {
        let is_active = pid == active_profile.id;
        let pid_clone = pid.clone();
        profile_strip = profile_strip.child(
            div()
                .id(SharedString::from(format!("live-prof-{pid}")))
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(999.0))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .when(is_active, |d| d.bg(t.accent).text_color(t.accent_text))
                .when(!is_active, |d| {
                    d.bg(t.bg_layer)
                        .border_1()
                        .border_color(t.border_subtle)
                        .text_color(t.text_secondary)
                        .hover(move |s| s.bg(t.bg_card_hover))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut st = this.state.lock();
                    if st.profiles.set_active(&pid_clone).is_ok() {
                        st.save_all();
                        let active_name = st.profiles.active().name.clone();
                        st.set_notice(InfoSeverity::Info, format!("Switched profile → {active_name}"));
                    }
                    cx.notify();
                }))
                .child(pname),
        );
    }

    // Transcribed & Translated panels
    let mut tc_list = div().flex().flex_col().gap(px(8.0)).flex_1();
    let mut tl_list = div().flex().flex_col().gap(px(8.0)).flex_1();

    if segments.is_empty() {
        tc_list = tc_list.child(
            div()
                .text_sm()
                .text_color(t.text_muted)
                .child("Press \"Start Live Session\" to transcribe from your microphone or system audio loopback."),
        );
        tl_list = tl_list.child(
            div()
                .text_sm()
                .text_color(t.text_muted)
                .child("Live translations appear here and stream to floating Subtitle Overlays & OBS Bridge."),
        );
    } else {
        for seg in &segments {
            let sp_name = seg.speaker_id.as_deref().map(|sid| {
                speakers
                    .iter()
                    .find(|x| x.id == sid)
                    .map(|x| x.display_name.clone())
                    .unwrap_or_else(|| sid.to_string())
            });
            let mut tc_row = div()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(t.bg_layer)
                .flex()
                .flex_col()
                .gap(px(3.0));
            if let Some(sp) = sp_name.clone() {
                tc_row = tc_row.child(badge(rgba(0x4cc2ff28), t.accent, sp));
            }
            tc_row = tc_row.child(div().text_sm().text_color(t.text_primary).child(seg.text.clone()));
            tc_list = tc_list.child(tc_row);

            let tl_text = seg
                .translated_text
                .clone()
                .unwrap_or_else(|| "…".into());
            let mut tl_row = div()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(t.bg_layer)
                .flex()
                .flex_col()
                .gap(px(3.0));
            if let Some(sp) = sp_name {
                tl_row = tl_row.child(badge(rgba(0x6ccb5f28), t.success, sp));
            }
            tl_row = tl_row.child(div().text_sm().text_color(t.accent).child(tl_text));
            tl_list = tl_list.child(tl_row);
        }
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .size_full()
        // Page Header + Quick Profile Switcher
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Live Studio"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Real-time Mic & System Loopback Transcription, Translation, Diarization & Floating Overlays"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            fluent_button_base(t, false)
                                .id("live-open-overlay")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mode = this.state.lock().profiles.active().overlay_mode;
                                    SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                                }))
                                .child("🪟 Subtitle Overlay"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("live-clear-text")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().clear_live_subtitles();
                                    cx.notify();
                                }))
                                .child("🧹 Clear Text"),
                        )
                        .child(
                            div()
                                .id("live-record-toggle")
                                .px(px(16.0))
                                .py(px(7.0))
                                .rounded(px(6.0))
                                .bg(if is_recording { t.danger } else { t.accent })
                                .text_color(if is_recording { rgb(0xffffff) } else { t.accent_text })
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_live_recording(cx);
                                }))
                                .child(if is_recording {
                                    "⏹ Stop Recording"
                                } else {
                                    "🎙 Start Live Session"
                                }),
                        ),
                ),
        )
        // Profile Quick Bar
        .child(
            fluent_card(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child("ACTIVE PROFILE (Quick Switch)"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(badge(
                                    if model_ready {
                                        rgba(0x6ccb5f28)
                                    } else {
                                        rgba(0xfce10028)
                                    },
                                    if model_ready { t.success } else { t.warning },
                                    format!(
                                        "ASR: {model_label}{}",
                                        if model_ready { "" } else { " (Download in Model Hub)" }
                                    ),
                                ))
                                .child(badge(
                                    rgba(0x4cc2ff22),
                                    t.accent,
                                    format!(
                                        "{} → {} • {}",
                                        active_profile.source_language.to_uppercase(),
                                        active_profile.target_language.to_uppercase(),
                                        active_profile.translator.label()
                                    ),
                                )),
                        ),
                )
                .child(profile_strip),
        )
        // Live Controls & Audio Meter Card
        .child(
            fluent_card(t)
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
                                .gap(px(8.0))
                                .child(
                                    fluent_button_base(
                                        t,
                                        active_profile.capture_mode == AudioCaptureMode::Microphone,
                                    )
                                    .id("live-mode-mic")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.profiles.active_mut().capture_mode = AudioCaptureMode::Microphone;
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child("🎙 Microphone"),
                                )
                                .child(
                                    fluent_button_base(
                                        t,
                                        active_profile.capture_mode == AudioCaptureMode::SystemLoopback,
                                    )
                                    .id("live-mode-speaker")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.profiles.active_mut().capture_mode = AudioCaptureMode::SystemLoopback;
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child("🔊 System Audio (Loopback)"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(format!("Device: {current_device_label}")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    fluent_button_base(t, false)
                                        .id("live-cycle-translator")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            let all = TranslatorKind::all();
                                            let cur = s.profiles.active().translator.clone();
                                            let idx = all.iter().position(|x| x == &cur).unwrap_or(0);
                                            s.profiles.active_mut().translator = all[(idx + 1) % all.len()].clone();
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(format!("🌐 {}", active_profile.translator.label())),
                                )
                                .child(
                                    fluent_button_base(t, active_profile.enable_diarization)
                                        .id("live-toggle-diarize")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            let next = !s.profiles.active().enable_diarization;
                                            s.profiles.active_mut().enable_diarization = next;
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(if active_profile.enable_diarization {
                                            "👥 Diarization: ON"
                                        } else {
                                            "👥 Diarization: OFF"
                                        }),
                                ),
                        ),
                )
                // Audio Level & VAD Meter
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .w(px(110.0))
                                .child(format!(
                                    "VAD {:.0} dB {}",
                                    metrics.rms_db,
                                    if metrics.is_speech { "• VOICE" } else { "" }
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(8.0))
                                .rounded(px(999.0))
                                .bg(t.bg_input)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(meter_pct))
                                        .rounded(px(999.0))
                                        .bg(meter_color),
                                ),
                        ),
                ),
        )
        // Split Transcript / Translation Output Cards
        .child(
            div()
                .flex()
                .gap(px(12.0))
                .flex_1()
                .min_h(px(220.0))
                .child(
                    fluent_card(t)
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.text_secondary)
                                        .child("TRANSCRIBED SPEECH"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(format!("{} segments", segments.len())),
                                ),
                        )
                        .child(tc_list),
                )
                .child(
                    fluent_card(t)
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.text_secondary)
                                        .child("TRANSLATED SPEECH"),
                                )
                                .child(
                                    fluent_button_base(t, false)
                                        .id("live-send-to-editor")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            {
                                                let mut s = this.state.lock();
                                                if !s.live_transcript.segments.is_empty() {
                                                    s.editor.transcript = s.live_transcript.clone();
                                                    s.editor.selected_index = Some(0);
                                                    s.set_notice(
                                                        InfoSeverity::Success,
                                                        "Loaded live transcript into Subtitle Editor",
                                                    );
                                                }
                                            }
                                            this.active_page = crate::state::NavPage::SubtitleEditor;
                                            cx.notify();
                                        }))
                                        .child("🎬 Open in Editor"),
                                ),
                        )
                        .child(tl_list),
                ),
        )
}
