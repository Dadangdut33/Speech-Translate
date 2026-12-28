use super::languages::effective_languages_for_tts_profile;
use super::mutate_selected_tts;
use super::pocket::pocket_controls;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{ModelKind, ModelRuntime, TtsBackendTab, TtsProfile};
use std::sync::Arc;

pub(super) struct EngineContext<'a> {
    pub engine: &'a str,
    pub tts: &'a st_core::TtsStudioSettings,
    pub selected_prof: Option<&'a TtsProfile>,
    pub has_tab_profile: bool,
    pub bound_model_id: &'a str,
    pub onnx_ready: bool,
    pub kokoro_ready: bool,
    pub piper_ready: bool,
    pub has_el_key: bool,
    pub has_oai_key: bool,
}

pub(super) fn render_engine_body(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    ctx: EngineContext<'_>,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Option<Div>, Div) {
    let EngineContext {
        engine,
        tts,
        selected_prof,
        has_tab_profile,
        bound_model_id,
        onnx_ready,
        kokoro_ready,
        piper_ready,
        has_el_key,
        has_oai_key,
    } = ctx;

    let (runtime_body, voice_body): (Option<Div>, Div) = match engine {
        "pocket" => {
            let (rt, vc) = pocket_controls(app, t, tts, has_tab_profile, bound_model_id, cx);
            (Some(rt), vc)
        }
        "system" => {
            let sys_voices = {
                let s = app.state.lock();
                if s.system_tts_voices.is_empty() {
                    vec!["OS Default Speech Voice".to_string()]
                } else {
                    s.system_tts_voices.clone()
                }
            };
            let mut sys_opts: Vec<DropdownOption> = sys_voices
                .iter()
                .map(|v| DropdownOption::simple(v.clone(), v.clone(), tts.system_voice == *v))
                .collect();
            if !sys_voices.iter().any(|v| v == &tts.system_voice)
                && !tts.system_voice.trim().is_empty()
            {
                sys_opts.push(DropdownOption::simple(
                    tts.system_voice.clone(),
                    tts.system_voice.clone(),
                    true,
                ));
            }
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "speaker",
                    "Operating System Speech Engine",
                    "Uses built-in OS speech synthesis (Windows SAPI / macOS AVSpeech / Linux speech-dispatcher). Zero model downloads or API keys required.",
                    badge(t.success_bg, t.success, "Built-in · Ready"),
                ))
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
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("System voice:"),
                                )
                                .child(
                                    combo_trigger(t, tts.system_voice.clone(), false)
                                        .id("tts-sys-voice-cb")
                                        .flex_1()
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
                                                        max_height: 260.0,
                                                        searchable: true,
                                                        options: sys_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            mutate_selected_tts(&mut s, |tts| {
                                                                tts.system_voice = val;
                                                            });
                                                            s.save_all();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Speaking rate:"),
                                )
                                .child(fluent_slider(
                                    "tts-sys-rate-sl",
                                    t,
                                    ((tts.system_rate - 0.5) / 1.5).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let r = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.system_rate = r;
                                        });
                                        s.config.s2s.speed = r;
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .w(px(44.0))
                                        .text_xs()
                                        .text_color(t.text_primary)
                                        .child(format!("{:.2}x", tts.system_rate)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Voice pitch:"),
                                )
                                .child(fluent_slider(
                                    "tts-sys-pitch-sl",
                                    t,
                                    ((tts.system_pitch - 0.5) / 1.0).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let p = ((0.5 + *v * 1.0) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.system_pitch = p;
                                        });
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .w(px(44.0))
                                        .text_xs()
                                        .text_color(t.text_primary)
                                        .child(format!("{:.2}x", tts.system_pitch)),
                                ),
                        ),
                );
            (None, voice_sec)
        }
        "piper" => {
            let (active_spec, speakers, sample_rate) = {
                let s = app.state.lock();
                let active = if has_tab_profile && !bound_model_id.is_empty() {
                    s.registry.get(bound_model_id).filter(|m| {
                        m.spec.kind == ModelKind::Tts
                            && m.spec.runtime == ModelRuntime::OnnxPiperTts
                    })
                } else {
                    None
                };
                let (spks, sr) = if let Some(ref item) = active {
                    let meta = s
                        .registry
                        .primary_file_for(&item.spec)
                        .and_then(|p| st_tts::piper::PiperVoiceMeta::load_for_onnx(&p));
                    if let Some(m) = meta {
                        (m.speaker_names(), Some(m.sample_rate))
                    } else if let Some(disc) = s.registry.discovered_tts_voices(&item.spec) {
                        (disc.to_vec(), None)
                    } else {
                        (Vec::new(), None)
                    }
                } else {
                    (Vec::new(), None)
                };
                (active, spks, sr)
            };
            let active_model_label = active_spec
                .as_ref()
                .map(|m| m.spec.display_name.clone())
                .unwrap_or_else(|| {
                    if !has_tab_profile {
                        "No Piper profile selected — add one above".to_string()
                    } else if !bound_model_id.is_empty() {
                        bound_model_id.to_string()
                    } else {
                        "No model selected — choose one in Models & Weights above".to_string()
                    }
                });
            let active_model_ready = active_spec.as_ref().is_some_and(|m| m.state.is_ready());

            let cur_speaker = if speakers.iter().any(|s| s == &tts.piper_speaker) {
                tts.piper_speaker.clone()
            } else {
                speakers.first().cloned().unwrap_or_default()
            };
            let speaker_opts: Vec<DropdownOption> = speakers
                .iter()
                .map(|sp| DropdownOption::simple(sp.clone(), sp.clone(), *sp == cur_speaker))
                .collect();

            let rt_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setup_flow_banner(
                    t,
                    vec![
                        SetupFlowStep {
                            number: 1,
                            title: "ONNX Runtime".into(),
                            subtitle: if onnx_ready {
                                "Runtime ready".into()
                            } else {
                                "Install below".into()
                            },
                            status: if onnx_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Active
                            },
                        },
                        SetupFlowStep {
                            number: 2,
                            title: "Voice Model".into(),
                            subtitle: if piper_ready {
                                "Piper weights ready".into()
                            } else {
                                "Download below".into()
                            },
                            status: if piper_ready {
                                SetupStepStatus::Done
                            } else if onnx_ready {
                                SetupStepStatus::Active
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                        SetupFlowStep {
                            number: 3,
                            title: "Ready to speak".into(),
                            subtitle: if onnx_ready && piper_ready {
                                "Test voice below or enable Live S2S".into()
                            } else {
                                "Complete steps 1 & 2".into()
                            },
                            status: if onnx_ready && piper_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                    ],
                ))
                .child(crate::pages::runtimes_ui::render_runtime_packs_section(
                    app,
                    t,
                    Some("onnx"),
                    "tts-piper-rt",
                    true,
                    cx,
                ));

            let speaker_row = if !speakers.is_empty() {
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(140.0))
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child("Model speaker:"),
                    )
                    .child(
                        combo_trigger(t, cur_speaker, false)
                            .id("tts-piper-speaker-cb")
                            .debug_selector(|| "tts-piper-speaker-cb".into())
                            .flex_1()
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
                                                300.0,
                                            ),
                                            width: 300.0,
                                            max_height: 280.0,
                                            searchable: true,
                                            options: speaker_opts.clone(),
                                            on_select: Arc::new(move |val| {
                                                let mut s = st_cb.lock();
                                                mutate_selected_tts(&mut s, |tts| {
                                                    tts.piper_speaker = val;
                                                });
                                                s.save_all();
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    )
            } else {
                let info = match sample_rate {
                    Some(sr) => format!("Single-speaker voice · {sr} Hz"),
                    None => "Single-speaker voice".to_string(),
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(140.0))
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child("Model speaker:"),
                    )
                    .child(badge(t.bg_control, t.text_secondary, info))
            };

            let voice_sec = group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Piper Voice & Synthesis"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Selected model:"),
                        )
                        .child(
                            div()
                                .id("tts-piper-voice-cb")
                                .flex_1()
                                .min_w(px(160.0))
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(5.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(t.border_subtle)
                                .text_xs()
                                .text_color(if active_spec.is_some() {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .child(active_model_label),
                        )
                        .child(if active_spec.is_none() {
                            badge(t.bg_control, t.text_muted, "Follows profile")
                        } else if active_model_ready {
                            badge(t.success_bg, t.success, "Installed")
                        } else {
                            badge(rgba(0xf59e0b24), t.warning, "Not downloaded")
                        }),
                )
                .child(speaker_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Length scale (pace):"),
                        )
                        .child(fluent_slider(
                            "tts-piper-len-sl",
                            t,
                            ((tts.piper_length_scale - 0.5) / 1.5).clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                let l = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                mutate_selected_tts(&mut s, |tts| {
                                    tts.piper_length_scale = l;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(format!("{:.2}", tts.piper_length_scale)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Noise scale (prosody):"),
                        )
                        .child(fluent_slider(
                            "tts-piper-noise-sl",
                            t,
                            tts.piper_noise_scale.clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                let n = (*v * 100.0).round() / 100.0;
                                mutate_selected_tts(&mut s, |tts| {
                                    tts.piper_noise_scale = n;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(format!("{:.2}", tts.piper_noise_scale)),
                        ),
                )
                .when(!st_tts::phonemizer::espeak_ng_available(), |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child("Using built-in offline phonemizer. Install eSpeak NG for broader dictionary pronunciation on rare words."),
                    )
                });
            (Some(rt_sec), voice_sec)
        }
        "cloud" => {
            let is_el = tts.cloud_provider == "elevenlabs";
            let prov_lbl = if is_el {
                "ElevenLabs API"
            } else {
                "OpenAI / Compatible TTS API"
            };
            let model_opts: Vec<DropdownOption> = if is_el {
                [
                    "eleven_multilingual_v2",
                    "eleven_flash_v2_5",
                    "eleven_turbo_v2_5",
                ]
                .into_iter()
                .map(|m| DropdownOption::simple(m, m, tts.cloud_model == m))
                .collect()
            } else {
                ["gpt-4o-mini-tts", "tts-1", "tts-1-hd"]
                    .into_iter()
                    .map(|m| DropdownOption::simple(m, m, tts.cloud_model == m))
                    .collect()
            };
            let voice_opts: Vec<DropdownOption> = if is_el {
                [
                    "Rachel (21m00Tcm4TlvDq8ikWAM)",
                    "Domi (AZnzlk1XvdvUeBnXmlld)",
                    "Bella (EXAVITQu4vr4xnSDxMaL)",
                    "Antoni (ErXwobaYiN019PkySvjV)",
                    "Josh (TxGEqnHWrfWFTfGW9XjX)",
                ]
                .into_iter()
                .map(|v| DropdownOption::simple(v, v, tts.cloud_voice == v))
                .collect()
            } else {
                [
                    "alloy", "ash", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer",
                ]
                .into_iter()
                .map(|v| DropdownOption::simple(v, v, tts.cloud_voice == v))
                .collect()
            };

            let mut card = group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Cloud provider:"),
                        )
                        .child(
                            combo_trigger(t, prov_lbl, false)
                                .id("tts-cloud-prov-cb")
                                .flex_1()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this
                                            .state
                                            .lock()
                                            .config
                                            .tts_studio
                                            .cloud_provider
                                            .clone();
                                        let opts = vec![
                                            DropdownOption::simple(
                                                "elevenlabs",
                                                "ElevenLabs API",
                                                cur == "elevenlabs",
                                            ),
                                            DropdownOption::simple(
                                                "openai_tts",
                                                "OpenAI / Compatible TTS API",
                                                cur != "elevenlabs",
                                            ),
                                        ];
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 140.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_provider = val.clone();
                                                        if val == "elevenlabs" {
                                                            tts.cloud_model =
                                                                "eleven_multilingual_v2".into();
                                                            tts.cloud_voice =
                                                                "Rachel (21m00Tcm4TlvDq8ikWAM)"
                                                                    .into();
                                                        } else {
                                                            tts.cloud_model =
                                                                "gpt-4o-mini-tts".into();
                                                            tts.cloud_voice = "alloy".into();
                                                        }
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Model:"),
                        )
                        .child(
                            combo_trigger(t, tts.cloud_model.clone(), false)
                                .id("tts-cloud-model-cb")
                                .flex_1()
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
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 180.0,
                                                searchable: false,
                                                options: model_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_model = val;
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Voice:"),
                        )
                        .child(
                            combo_trigger(t, tts.cloud_voice.clone(), false)
                                .id("tts-cloud-voice-cb")
                                .flex_1()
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
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 240.0,
                                                searchable: true,
                                                options: voice_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_voice = val;
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                );

            if is_el {
                card = card
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(140.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Voice stability:"),
                            )
                            .child(fluent_slider(
                                "tts-cloud-stab-sl",
                                t,
                                tts.cloud_stability.clamp(0.0, 1.0),
                                cx.listener(|this, v: &f32, _, cx| {
                                    let mut s = this.state.lock();
                                    let val = (*v * 100.0).round() / 100.0;
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.cloud_stability = val;
                                    });
                                    s.mark_save_dirty();
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .child(format!("{:.0}%", tts.cloud_stability * 100.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(140.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Similarity boost:"),
                            )
                            .child(fluent_slider(
                                "tts-cloud-sim-sl",
                                t,
                                tts.cloud_similarity.clamp(0.0, 1.0),
                                cx.listener(|this, v: &f32, _, cx| {
                                    let mut s = this.state.lock();
                                    let val = (*v * 100.0).round() / 100.0;
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.cloud_similarity = val;
                                    });
                                    s.mark_save_dirty();
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .child(format!("{:.0}%", tts.cloud_similarity * 100.0)),
                            ),
                    );
            } else {
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Speaking speed:"),
                        )
                        .child(fluent_slider(
                            "tts-cloud-spd-sl",
                            t,
                            ((tts.speaking_speed - 0.5) / 1.5).clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                let spd = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                mutate_selected_tts(&mut s, |tts| {
                                    tts.speaking_speed = spd;
                                });
                                s.config.s2s.speed = spd;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(format!("{:.2}x", tts.speaking_speed)),
                        ),
                );
            }

            let key_ok = if is_el { has_el_key } else { has_oai_key };
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "globe",
                    "Cloud TTS API Credentials",
                    if is_el {
                        "Uses this profile's API key override, or falls back to `elevenlabs_api_key` in global cloud keys."
                    } else {
                        "Uses this profile's API key override, or falls back to `openai_api_key` for `/audio/speech` synthesis."
                    },
                    badge(
                        if key_ok { t.success_bg } else { rgba(0xf59e0b22) },
                        if key_ok { t.success } else { t.warning },
                        if key_ok { "API Key Set" } else { "API Key Required" },
                    ),
                ))
                .child(card);
            (None, voice_sec)
        }
        // Default: Kokoro-ONNX (Local) — strictly follows the selected profile model & languages
        _ => {
            let (active_spec, voice_ids, phon_langs) = {
                let s = app.state.lock();
                let active = if has_tab_profile && !bound_model_id.is_empty() {
                    s.registry.get(bound_model_id).filter(|m| {
                        m.spec.kind == ModelKind::Tts
                            && m.spec.runtime == ModelRuntime::OnnxKokoroTts
                    })
                } else {
                    None
                };
                let voices = if let Some(ref item) = active {
                    let local_dir = s
                        .registry
                        .primary_file_for(&item.spec)
                        .and_then(|p| p.parent().map(|d| d.join("voices")));
                    let disc = s.registry.discovered_tts_voices(&item.spec);
                    st_tts::kokoro::voices_for_kokoro_model(
                        disc,
                        &item.spec.languages,
                        local_dir.as_deref(),
                    )
                } else {
                    st_tts::kokoro::voices_for_kokoro_model(None, &[], None)
                };
                let mut langs = vec!["Automatic (match text and voice)".to_string()];
                let (profile_langs, _) =
                    effective_languages_for_tts_profile(&s, TtsBackendTab::Kokoro, selected_prof);
                for entry in profile_langs {
                    if entry.code != "auto" && !langs.iter().any(|l| l == &entry.name) {
                        langs.push(entry.name);
                    }
                }
                if langs.len() == 1 {
                    for fallback in ["English", "Japanese", "Chinese", "Spanish", "French"] {
                        langs.push(fallback.to_string());
                    }
                }
                (active, voices, langs)
            };

            let active_model_label = active_spec
                .as_ref()
                .map(|m| m.spec.display_name.clone())
                .unwrap_or_else(|| {
                    if !has_tab_profile {
                        "No Kokoro profile selected — add one above".to_string()
                    } else if !bound_model_id.is_empty() {
                        bound_model_id.to_string()
                    } else {
                        "No model selected — choose one in Models & Weights above".to_string()
                    }
                });
            let active_model_ready = active_spec.as_ref().is_some_and(|m| m.state.is_ready());

            let cur_voice_id = st_tts::kokoro::kokoro_voice_id(&tts.default_voice);
            let effective_voice_id = if voice_ids.iter().any(|v| v == cur_voice_id) {
                cur_voice_id.to_string()
            } else {
                voice_ids
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "af_heart".into())
            };
            let effective_voice_label = st_tts::kokoro::kokoro_voice_label(&effective_voice_id);
            let voice_opts: Vec<DropdownOption> = voice_ids
                .iter()
                .map(|v| {
                    let lbl = st_tts::kokoro::kokoro_voice_label(v);
                    DropdownOption::simple(lbl.clone(), lbl, v == &effective_voice_id)
                })
                .collect();

            let phon_opts: Vec<DropdownOption> = phon_langs
                .iter()
                .map(|l| DropdownOption::simple(l.clone(), l.clone(), tts.phonemizer_lang == *l))
                .collect();
            let cur_phon = if phon_langs.iter().any(|l| l == &tts.phonemizer_lang) {
                tts.phonemizer_lang.clone()
            } else {
                phon_langs[0].clone()
            };

            let rt_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setup_flow_banner(
                    t,
                    vec![
                        SetupFlowStep {
                            number: 1,
                            title: "ONNX Runtime".into(),
                            subtitle: if onnx_ready {
                                "Runtime ready".into()
                            } else {
                                "Install below".into()
                            },
                            status: if onnx_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Active
                            },
                        },
                        SetupFlowStep {
                            number: 2,
                            title: "Kokoro Weights".into(),
                            subtitle: if kokoro_ready {
                                "Weights ready".into()
                            } else {
                                "Download below".into()
                            },
                            status: if kokoro_ready {
                                SetupStepStatus::Done
                            } else if onnx_ready {
                                SetupStepStatus::Active
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                        SetupFlowStep {
                            number: 3,
                            title: "Ready to speak".into(),
                            subtitle: if onnx_ready && kokoro_ready {
                                "Test voice below or enable Live S2S".into()
                            } else {
                                "Complete steps 1 & 2".into()
                            },
                            status: if onnx_ready && kokoro_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                    ],
                ))
                .child(crate::pages::runtimes_ui::render_runtime_packs_section(
                    app,
                    t,
                    Some("onnx"),
                    "tts-kokoro-rt",
                    true,
                    cx,
                ));

            let voice_sec = group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Kokoro Voice & Synthesis"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Selected model:"),
                        )
                        .child(
                            div()
                                .id("tts-variant-cb")
                                .flex_1()
                                .min_w(px(160.0))
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(5.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(t.border_subtle)
                                .text_xs()
                                .text_color(if active_spec.is_some() {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .child(active_model_label),
                        )
                        .child(if active_spec.is_none() {
                            badge(t.bg_control, t.text_muted, "Follows profile")
                        } else if active_model_ready {
                            badge(t.success_bg, t.success, "Installed")
                        } else {
                            badge(rgba(0xf59e0b24), t.warning, "Not downloaded")
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Kokoro voice:"),
                        )
                        .child(
                            combo_trigger(t, effective_voice_label, false)
                                .id("tts-voice-cb")
                                .flex_1()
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
                                                max_height: 300.0,
                                                searchable: true,
                                                options: voice_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.default_voice = val;
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Phonemizer language:"),
                        )
                        .child(
                            combo_trigger(t, cur_phon, false)
                                .id("tts-phon-cb")
                                .flex_1()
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
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 260.0,
                                                searchable: phon_opts.len() > 8,
                                                options: phon_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.phonemizer_lang = val;
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Speaking speed:"),
                        )
                        .child(fluent_slider(
                            "tts-kokoro-spd-sl",
                            t,
                            ((tts.speaking_speed - 0.5) / 1.5).clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                let spd = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                mutate_selected_tts(&mut s, |tts| {
                                    tts.speaking_speed = spd;
                                });
                                s.config.s2s.speed = spd;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(format!("{:.2}x", tts.speaking_speed)),
                        ),
                )
                .when(!st_tts::phonemizer::espeak_ng_available(), |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child("Using built-in offline Misaki phonemizer. Match the Kokoro voice accent to the spoken language; install eSpeak NG for broader dictionary coverage."),
                    )
                });
            (Some(rt_sec), voice_sec)
        }
    };
    (runtime_body, voice_body)
}
