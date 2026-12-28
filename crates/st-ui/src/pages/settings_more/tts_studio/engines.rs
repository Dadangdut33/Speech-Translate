use super::kokoro_ui::kokoro_controls;
use super::mutate_selected_tts;
use super::piper_ui::piper_controls;
use super::pocket::pocket_controls;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::*;
use st_core::TtsProfile;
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
        has_tab_profile,
        bound_model_id,
        has_el_key,
        has_oai_key,
        ..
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
                    "Uses Windows SAPI, macOS say, or eSpeak NG / eSpeak on Linux.",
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
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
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
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.system_voice = val;
                                                                    },
                                                                );
                                                                s.save_all();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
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
        "piper" => piper_controls(app, t, &ctx, cx),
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
        _ => kokoro_controls(app, t, &ctx, cx),
    };
    (runtime_body, voice_body)
}
