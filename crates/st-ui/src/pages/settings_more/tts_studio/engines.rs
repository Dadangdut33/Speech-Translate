use super::mutate_selected_tts;
use super::pocket::pocket_controls;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::*;
use std::path::PathBuf;
use std::sync::Arc;

pub(super) struct EngineContext<'a> {
    pub engine: &'a str,
    pub tts: &'a st_core::TtsStudioSettings,
    pub onnx_ready: bool,
    pub kokoro_ready: bool,
    pub piper_ready: bool,
    pub has_el_key: bool,
    pub has_oai_key: bool,
    pub rt_dir: PathBuf,
    pub mdl_dir: PathBuf,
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
        onnx_ready,
        kokoro_ready,
        piper_ready,
        has_el_key,
        has_oai_key,
        rt_dir,
        mdl_dir,
    } = ctx;
    let rt_dir_open = rt_dir.clone();
    let mdl_dir_open = mdl_dir.clone();
    let mdl_dir_piper = mdl_dir.clone();
    let (runtime_body, voice_body): (Option<Div>, Div) = match engine {
        "pocket" => {
            let (rt, vc) = pocket_controls(app, t, &tts, cx);
            (Some(rt), vc)
        }
        "system" => {
            const SYS_VOICES: &[&str] = &[
                "OS Default Speech Voice",
                #[cfg(target_os = "windows")]
                "Microsoft David Desktop (EN-US)",
                #[cfg(target_os = "windows")]
                "Microsoft Zira Desktop (EN-US)",
                #[cfg(target_os = "windows")]
                "Microsoft Haruka Desktop (JA-JP)",
                #[cfg(target_os = "macos")]
                "macOS Samantha / Siri",
                #[cfg(target_os = "linux")]
                "Linux speech-dispatcher / espeak-ng",
            ];
            let sys_opts: Vec<DropdownOption> = SYS_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.system_voice == *v))
                .collect();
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
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("System voice:"))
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
                                                        screen_origin: popup_anchor_below_click(win, ev.position, 320.0),
                                                        width: 320.0,
                                                        max_height: 240.0,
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
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Speaking rate:"))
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
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", tts.system_rate))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Voice pitch:"))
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
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", tts.system_pitch))),
                        ),
                );
            (None, voice_sec)
        }
        "piper" => {
            const PIPER_VOICES: &[&str] = &[
                "en_US-lessac-medium",
                "en_US-amy-medium",
                "en_GB-alan-medium",
                "de_DE-thorsten-medium",
                "fr_FR-siwis-medium",
                "es_ES-davefx-medium",
                "ru_RU-dmitri-medium",
                "zh_CN-huayan-medium",
            ];
            let piper_opts: Vec<DropdownOption> = PIPER_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.piper_voice_model == *v))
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
                                "Not downloaded".into()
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
                            title: "Model setup".into(),
                            subtitle: if onnx_ready && piper_ready {
                                "Installed. Preview unavailable in this build.".into()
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
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "cpu",
                    "Piper-TTS Local Neural Voices (ONNX)",
                    format!(
                        "Lightweight offline VITS neural voices stored in {}. Each voice needs an `.onnx` + `.onnx.json` pair.",
                        mdl_dir.display()
                    ),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(badge(
                            if piper_ready { t.success_bg } else { t.bg_control },
                            if piper_ready { t.success } else { t.text_muted },
                            if piper_ready { "Installed" } else { "Not downloaded" },
                        ))
                        .child(
                            fluent_btn(t, false)
                                .id("tts-piper-open-dir")
                                .h(px(26.0))
                                .on_click(move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&mdl_dir_piper);
                                    let _ = open::that(&mdl_dir_piper);
                                })
                                .child("Open folder"),
                        ),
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
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Piper voice model:"))
                                .child(
                                    combo_trigger(t, tts.piper_voice_model.clone(), false)
                                        .id("tts-piper-voice-cb")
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
                                                        screen_origin: popup_anchor_below_click(win, ev.position, 300.0),
                                                        width: 300.0,
                                                        max_height: 260.0,
                                                        searchable: true,
                                                        options: piper_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            mutate_selected_tts(&mut s, |tts| {
                                                                tts.piper_voice_model = val;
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
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Length scale (pace):"))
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
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", tts.piper_length_scale))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Noise scale (prosody):"))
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
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", tts.piper_noise_scale))),
                        ),
                );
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
        // Default: Kokoro-ONNX (Local)
        _ => {
            const KOKORO_VOICES: &[&str] = &[
                "af_heart (English US Female)",
                "af_bella (English US Female)",
                "am_michael (English US Male)",
                "bf_emma (English UK Female)",
                "jf_alpha (Japanese Female)",
                "jf_gongitsune (Japanese Female)",
                "jm_kumo (Japanese Male)",
                "zf_xiaobei (Chinese Female)",
                "ef_dora (Spanish Female)",
                "ff_siwis (French Female)",
            ];
            let voice_opts: Vec<DropdownOption> = KOKORO_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.default_voice == *v))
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
                            title: "Kokoro Weights".into(),
                            subtitle: if kokoro_ready {
                                "Weights ready".into()
                            } else {
                                "Not downloaded".into()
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
                            title: "Model setup".into(),
                            subtitle: if onnx_ready && kokoro_ready {
                                "Installed. Preview unavailable in this build.".into()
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
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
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
                                        .text_color(t.text_primary)
                                        .child("Local ONNX Runtime & Kokoro Weights"),
                                )
                                .child(badge(
                                    if kokoro_ready && onnx_ready {
                                        t.success_bg
                                    } else {
                                        t.bg_control
                                    },
                                    if kokoro_ready && onnx_ready {
                                        t.success
                                    } else {
                                        t.text_muted
                                    },
                                    if kokoro_ready {
                                        "Weights Ready"
                                    } else {
                                        "Not Downloaded"
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(t.text_secondary)
                                        .child(format!("Runtime folder: {}", rt_dir.display())),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("tts-open-rt")
                                        .h(px(26.0))
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&rt_dir_open);
                                        })
                                        .child("Open folder"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(t.text_secondary)
                                        .child(format!("Model folder: {}", mdl_dir.display())),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("tts-open-mdl")
                                        .h(px(26.0))
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&mdl_dir_open);
                                        })
                                        .child("Open folder"),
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
                                        .child("Kokoro model variant:"),
                                )
                                .child(
                                    combo_trigger(t, tts.kokoro_variant.clone(), false)
                                        .id("tts-variant-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let cur = this
                                                        .state
                                                        .lock()
                                                        .config
                                                        .tts_studio
                                                        .kokoro_variant
                                                        .clone();
                                                    let opts = [
                                                    "Kokoro v1.0 (FP32 · Full Quality) (~310 MB)",
                                                    "Kokoro v1.0 (FP16 · Balanced) (~169 MB)",
                                                    "Kokoro v1.0 (INT8 · Compact) (~88 MB)",
                                                ]
                                                .into_iter()
                                                .map(|v| DropdownOption::simple(v, v, cur == v))
                                                .collect();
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
                                                            max_height: 160.0,
                                                            searchable: false,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.kokoro_variant = val;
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
                        ),
                )
                .child(
                    group_box(t)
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
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Kokoro voice:"),
                                )
                                .child(
                                    combo_trigger(t, tts.default_voice.clone(), false)
                                        .id("tts-voice-cb")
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
                                                                300.0,
                                                            ),
                                                            width: 300.0,
                                                            max_height: 280.0,
                                                            searchable: true,
                                                            options: voice_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.default_voice = val;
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
                                        .child("Phonemizer language:"),
                                )
                                .child(
                                    combo_trigger(t, tts.phonemizer_lang.clone(), false)
                                        .id("tts-phon-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let cur = this
                                                        .state
                                                        .lock()
                                                        .config
                                                        .tts_studio
                                                        .phonemizer_lang
                                                        .clone();
                                                    let opts = [
                                                        "Automatic (match text and voice)",
                                                        "English (US)",
                                                        "English (UK)",
                                                        "Japanese",
                                                        "Chinese (Mandarin)",
                                                        "Spanish",
                                                        "French",
                                                    ]
                                                    .into_iter()
                                                    .map(|v| DropdownOption::simple(v, v, cur == v))
                                                    .collect();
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
                                                            searchable: false,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.phonemizer_lang = val;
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
                        ),
                );
            (Some(rt_sec), voice_sec)
        }
    };
    (runtime_body, voice_body)
}
