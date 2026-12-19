use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::{InfoSeverity, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_audio::AudioDeviceKind;
use st_core::S2sSpeakSource;
use std::sync::Arc;

/// Speech-to-Speech & Text-to-Speech studio with explicit signal flow so it is always clear
/// what text is spoken, which voice/engine runs, and where audio is routed.
pub fn render_s2s_studio(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        s2s_cfg,
        tts_studio,
        active_tts,
        outputs,
        enable_translate,
        tgt_lang,
        is_recording,
        last_spoken,
        last_status,
        tts_ready,
    ) = {
        let s = app.state.lock();
        let outs: Vec<String> = s
            .audio_devices
            .iter()
            .filter(|d| d.kind == AudioDeviceKind::Output)
            .map(|d| d.name.clone())
            .collect();
        let tts = s.profiles.active_tts().clone();
        let spec_ready = s.registry.get(&tts.model_id).is_some();
        (
            s.config.s2s.clone(),
            s.config.tts_studio.clone(),
            tts,
            outs,
            s.config.enable_translate,
            s.config.target_language.to_uppercase(),
            s.is_recording,
            s.last_s2s_spoken.clone(),
            s.last_s2s_status.clone(),
            spec_ready,
        )
    };

    let phrase_empty = app.s2s_test_input.read(cx).value().trim().is_empty();
    let speak_guard = ActionGuard::check(
        !phrase_empty && tts_ready,
        "Synthesize and play text on the selected output device",
        if !tts_ready {
            "Configure a ready TTS profile in Settings -> TTS / S2S first"
        } else {
            "Enter some text above before clicking Speak"
        },
    );

    let dest_label = s2s_cfg
        .output_device
        .clone()
        .unwrap_or_else(|| "System Default Output".into());

    let mut out_opts = vec![DropdownOption::with_icon(
        "__default__",
        "System Default Output",
        "speaker",
        s2s_cfg.output_device.is_none(),
    )];
    for dev in &outputs {
        out_opts.push(DropdownOption::with_icon(
            dev.clone(),
            dev.clone(),
            "speaker",
            s2s_cfg.output_device.as_deref() == Some(dev.as_str()),
        ));
    }

    let text_step_label = match s2s_cfg.speak_source {
        S2sSpeakSource::Original => "Original transcript".to_string(),
        S2sSpeakSource::Translated => {
            if enable_translate {
                format!("Translated -> {tgt_lang}")
            } else {
                "Original (Translate is OFF)".to_string()
            }
        }
    };

    let flow_step = |num: &'static str, title: &'static str, value: String, active: bool| {
        div()
            .flex_1()
            .min_w(px(150.0))
            .p(px(10.0))
            .rounded(px(6.0))
            .bg(if active { rgba(0x22d3ee14) } else { t.bg_input })
            .border_1()
            .border_color(if active { rgba(0x22d3ee55) } else { t.border_subtle })
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if active { t.accent } else { t.text_muted })
                    .child(format!("{num}  {title}")),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .child(value),
            )
    };

    let src_btn = |target: S2sSpeakSource, label: &'static str, cx: &mut Context<SpeechTranslateApp>| {
        let active = s2s_cfg.speak_source == target;
        fluent_btn(t, active)
            .id(SharedString::from(format!("s2s-src-{target:?}")))
            .h(px(28.0))
            .px(px(12.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut s = this.state.lock();
                s.config.s2s.speak_source = target;
                s.save_all();
                cx.notify();
            }))
            .child(label)
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Speech-to-Speech & TTS"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Automatically read completed live utterances aloud to your speakers, headphones, or a virtual microphone (does not affect Batch Process)."),
                        ),
                )
                .child(
                    guarded_btn(
                        t,
                        "s2s-go-settings",
                        false,
                        ActionGuard::ready("Configure TTS engines (System, Kokoro, Piper, Edge, Cloud) and voices"),
                        cx.listener(|this, _, _, cx| {
                            this.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
                        }),
                    )
                    .child(fluent_icon("settings", 13.0, t.text_primary))
                    .child("TTS Engine Settings"),
                ),
        )
        // Explicit 3-Step Signal Flow Card
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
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
                                .child("Live Signal Flow (What Happens When Enabled)"),
                        )
                        .child(badge(
                            if s2s_cfg.enabled {
                                rgba(0x22d3ee22)
                            } else {
                                t.bg_control
                            },
                            if s2s_cfg.enabled {
                                t.accent
                            } else {
                                t.text_muted
                            },
                            if s2s_cfg.enabled {
                                if is_recording {
                                    "ACTIVE · Speaking Live"
                                } else {
                                    "ARMED · Waiting for Live Capture"
                                }
                            } else {
                                "OFF · Silent"
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(flow_step(
                            "1.",
                            "TRIGGER",
                            if is_recording {
                                "Live capture is running".into()
                            } else {
                                "Start Mic or System Audio".into()
                            },
                            s2s_cfg.enabled && is_recording,
                        ))
                        .child(fluent_icon("chevron-right", 14.0, t.text_muted))
                        .child(flow_step("2.", "TEXT SPOKEN", text_step_label, s2s_cfg.enabled))
                        .child(fluent_icon("chevron-right", 14.0, t.text_muted))
                        .child(flow_step(
                            "3.",
                            "VOICE & OUTPUT",
                            format!("{} ({}) -> {dest_label}", active_tts.voice, tts_studio.active_engine.to_uppercase()),
                            s2s_cfg.enabled,
                        )),
                )
                .when_some(last_spoken, |d, phrase| {
                    d.child(
                        div()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(5.0))
                            .bg(t.bg_input)
                            .border_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(format!("Last spoken: \"{phrase}\"")),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(last_status.clone()),
                            ),
                    )
                }),
        )
        // Master Toggle & What to Speak
        .child(setting_card(
            t,
            "headphones",
            "Enable Live Speech-to-Speech Dubbing",
            "When turned ON, each finalized live utterance is automatically converted to speech and played to the selected output device below.",
            div()
                .id("s2s-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.s2s.enabled = !s.config.s2s.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, s2s_cfg.enabled)),
        ))
        .child(setting_card(
            t,
            "translate",
            "What to Speak",
            "Choose whether live TTS reads the translated line (falls back to original if Translation is off) or always reads the original transcript.",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(src_btn(S2sSpeakSource::Translated, "Translated Text", cx))
                .child(src_btn(S2sSpeakSource::Original, "Original Transcript", cx)),
        ))
        // Output Device ComboBox + Speed / Interrupt
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(180.0)).text_xs().text_color(t.text_secondary).child("Output / Virtual Mic:"))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(
                                    combo_trigger_with_leading(
                                        t,
                                        Some(fluent_icon("speaker", 13.0, t.accent).into_any_element()),
                                        dest_label.clone(),
                                        false,
                                    )
                                    .id("s2s-out-cb")
                                    .w_full()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                            cx.stop_propagation();
                                            let st = this.state.clone();
                                            let st_cb = st.clone();
                                            DropdownPopupWindow::open(
                                                st,
                                                DropdownRequest {
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        320.0,
                                                    ),
                                                    width: 320.0,
                                                    max_height: 280.0,
                                                    searchable: true,
                                                    options: out_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.s2s.output_device =
                                                            if val == "__default__" {
                                                                None
                                                            } else {
                                                                Some(val)
                                                            };
                                                        s.save_all();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(180.0)).text_xs().text_color(t.text_secondary).child("Speaking speed:"))
                        .child(fluent_slider(
                            "s2s-speed-sl",
                            t,
                            ((s2s_cfg.speed - 0.5) / 1.5).clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.s2s.speed = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", s2s_cfg.speed))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id("s2s-interrupt-cb")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.s2s.interrupt_previous =
                                        !s.config.s2s.interrupt_previous;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(
                                    t,
                                    s2s_cfg.interrupt_previous,
                                    "Interrupt previous utterance when a new line arrives",
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!("{} output device(s) detected", outputs.len())),
                        ),
                ),
        )
        // Test Synthesis Card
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
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "Test Voice Output · Profile: {} ({})",
                                    active_tts.name, active_tts.voice
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(if tts_ready { t.success } else { t.warning })
                                .child(if tts_ready {
                                    format!("Status: {last_status}")
                                } else {
                                    "No TTS model selected".into()
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.s2s_test_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "s2s-speak-now",
                                true,
                                speak_guard,
                                cx.listener(|this, _, _, cx| {
                                    let phrase = this.s2s_test_input.read(cx).value().to_string();
                                    let (spec_opt, api_key, voice, speed, out_dev, rt) = {
                                        let s = this.state.lock();
                                        let tts = s.profiles.active_tts();
                                        let spec = s.registry.get(&tts.model_id).map(|m| m.spec);
                                        let key = if !tts.api_key.is_empty() {
                                            Some(tts.api_key.clone())
                                        } else {
                                            s.config
                                                .translator
                                                .cloud_api_keys
                                                .get("openai_api_key")
                                                .cloned()
                                        };
                                        (
                                            spec,
                                            key,
                                            Some(tts.voice.clone()),
                                            s.config.s2s.speed,
                                            s.config.s2s.output_device.clone(),
                                            s.tokio_rt.clone(),
                                        )
                                    };
                                    if let Some(spec) = spec_opt {
                                        let st = this.state.clone();
                                        {
                                            let mut s = st.lock();
                                            s.last_s2s_spoken = Some(phrase.clone());
                                            s.last_s2s_status = "Synthesizing test phrase...".into();
                                            s.set_notice(InfoSeverity::Info, "Synthesizing speech...");
                                        }
                                        rt.spawn(async move {
                                            match st_tts::speak_to_device(
                                                &spec,
                                                api_key.as_deref(),
                                                &phrase,
                                                voice.as_deref(),
                                                speed,
                                                out_dev,
                                            )
                                            .await
                                            {
                                                Ok(_) => {
                                                    let mut s = st.lock();
                                                    s.last_s2s_status = "Finished test playback".into();
                                                    s.set_notice(InfoSeverity::Success, "Finished speaking.");
                                                }
                                                Err(e) => {
                                                    let mut s = st.lock();
                                                    s.last_s2s_status = format!("TTS error: {e}");
                                                    s.set_notice(InfoSeverity::Error, format!("TTS error: {e}"));
                                                }
                                            }
                                        });
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("speaker", 13.0, t.accent_text))
                            .child("Speak Test"),
                        ),
                ),
        )
}
