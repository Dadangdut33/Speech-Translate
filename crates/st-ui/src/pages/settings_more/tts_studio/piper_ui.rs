use super::mutate_selected_tts;
use super::phonemizer_ui::render_phonemizer_controls;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::*;
use st_core::{ModelKind, ModelRuntime};
use std::sync::Arc;

pub(super) fn piper_controls(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    ctx: &super::engines::EngineContext<'_>,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Option<Div>, Div) {
    let super::engines::EngineContext {
        tts,
        has_tab_profile,
        bound_model_id,
        onnx_ready,
        piper_ready,
        ..
    } = *ctx;
    let (active_spec, speakers, sample_rate, voice_meta_defaults) = {
        let s = app.state.lock();
        let active = if has_tab_profile && !bound_model_id.is_empty() {
            s.registry.get(bound_model_id).filter(|m| {
                m.spec.kind == ModelKind::Tts && m.spec.runtime == ModelRuntime::OnnxPiperTts
            })
        } else {
            None
        };
        let (spks, sr, defs) = if let Some(ref item) = active {
            if let Some(m) = &s.local_voice_info.piper {
                let defs = (m.length_scale, m.noise_scale, m.noise_w);
                (m.speaker_names(), Some(m.sample_rate), Some(defs))
            } else if let Some(disc) = s.registry.discovered_tts_voices(&item.spec) {
                (disc.to_vec(), None, None)
            } else {
                (Vec::new(), None, None)
            }
        } else {
            (Vec::new(), None, None)
        };
        (active, spks, sr, defs)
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
        ))
        .child(crate::pages::runtimes_ui::render_runtime_packs_section(
            app,
            t,
            Some("espeak"),
            "tts-piper-espeak",
            false,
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

    let (def_len, def_noise, def_w) = voice_meta_defaults.unwrap_or((1.0, 0.667, 0.8));
    let defs_lbl = if let Some((dl, dn, dw)) = voice_meta_defaults {
        format!("Model defaults: length {dl:.2} · noise {dn:.2} · noise_w {dw:.2}")
    } else {
        "Follow each voice’s .onnx.json inference scales".into()
    };
    let disp_len = if tts.piper_use_model_defaults {
        voice_meta_defaults.map_or(tts.piper_length_scale, |d| d.0)
    } else {
        tts.piper_length_scale
    };
    let disp_noise = if tts.piper_use_model_defaults {
        voice_meta_defaults.map_or(tts.piper_noise_scale, |d| d.1)
    } else {
        tts.piper_noise_scale
    };
    let disp_w = if tts.piper_use_model_defaults {
        voice_meta_defaults.map_or(tts.piper_noise_w, |d| d.2)
    } else {
        tts.piper_noise_w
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
                .justify_between()
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .id("tts-piper-use-defaults")
                        .debug_selector(|| "tts-piper-use-defaults".into())
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                tts.piper_use_model_defaults = !tts.piper_use_model_defaults;
                                if !tts.piper_use_model_defaults {
                                    tts.piper_length_scale = def_len;
                                    tts.piper_noise_scale = def_noise;
                                    tts.piper_noise_w = def_w;
                                }
                            });
                            s.save_all();
                            drop(s);
                            cx.notify();
                        }))
                        .child(fluent_switch(t, tts.piper_use_model_defaults))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_primary)
                                        .child("Use voice model defaults"),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(defs_lbl),
                                ),
                        ),
                )
                .child(
                    fluent_btn(t, false)
                        .id("tts-piper-reset-defaults")
                        .h(px(26.0))
                        .px(px(9.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                tts.piper_use_model_defaults = true;
                                tts.piper_length_scale = def_len;
                                tts.piper_noise_scale = def_noise;
                                tts.piper_noise_w = def_w;
                                tts.piper_sentence_silence_ms = 140;
                            });
                            s.save_all();
                            drop(s);
                            cx.notify();
                        }))
                        .child("Reset defaults"),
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
                        .child("Length scale (pace):"),
                )
                .child(fluent_slider(
                    "tts-piper-len-sl",
                    t,
                    ((disp_len - 0.5) / 1.5).clamp(0.0, 1.0),
                    cx.listener(move |this, v: &f32, _, cx| {
                        let mut s = this.state.lock();
                        let l = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                        mutate_selected_tts(&mut s, |tts| {
                            if tts.piper_use_model_defaults {
                                tts.piper_length_scale = def_len;
                                tts.piper_noise_scale = def_noise;
                                tts.piper_noise_w = def_w;
                            }
                            tts.piper_use_model_defaults = false;
                            tts.piper_length_scale = l;
                        });
                        s.mark_save_dirty();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .w(px(48.0))
                        .text_xs()
                        .text_color(t.text_primary)
                        .child(format!("{disp_len:.2}")),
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
                    disp_noise.clamp(0.0, 1.0),
                    cx.listener(move |this, v: &f32, _, cx| {
                        let mut s = this.state.lock();
                        let n = (*v * 100.0).round() / 100.0;
                        mutate_selected_tts(&mut s, |tts| {
                            if tts.piper_use_model_defaults {
                                tts.piper_length_scale = def_len;
                                tts.piper_noise_scale = def_noise;
                                tts.piper_noise_w = def_w;
                            }
                            tts.piper_use_model_defaults = false;
                            tts.piper_noise_scale = n;
                        });
                        s.mark_save_dirty();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .w(px(48.0))
                        .text_xs()
                        .text_color(t.text_primary)
                        .child(format!("{disp_noise:.2}")),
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
                        .child("Noise W (rhythm):"),
                )
                .child(fluent_slider(
                    "tts-piper-noisew-sl",
                    t,
                    (disp_w / 1.2).clamp(0.0, 1.0),
                    cx.listener(move |this, v: &f32, _, cx| {
                        let mut s = this.state.lock();
                        let nw = (*v * 1.2 * 100.0).round() / 100.0;
                        mutate_selected_tts(&mut s, |tts| {
                            if tts.piper_use_model_defaults {
                                tts.piper_length_scale = def_len;
                                tts.piper_noise_scale = def_noise;
                                tts.piper_noise_w = def_w;
                            }
                            tts.piper_use_model_defaults = false;
                            tts.piper_noise_w = nw;
                        });
                        s.mark_save_dirty();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .w(px(48.0))
                        .text_xs()
                        .text_color(t.text_primary)
                        .child(format!("{disp_w:.2}")),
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
                        .child("Sentence pause:"),
                )
                .child(fluent_slider(
                    "tts-piper-pause-sl",
                    t,
                    (tts.piper_sentence_silence_ms as f32 / 600.0).clamp(0.0, 1.0),
                    cx.listener(|this, v: &f32, _, cx| {
                        let mut s = this.state.lock();
                        let ms = ((*v * 600.0) / 20.0).round() as u32 * 20;
                        mutate_selected_tts(&mut s, |tts| {
                            tts.piper_sentence_silence_ms = ms;
                        });
                        s.mark_save_dirty();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .w(px(48.0))
                        .text_xs()
                        .text_color(t.text_primary)
                        .child(format!("{} ms", tts.piper_sentence_silence_ms)),
                ),
        )
        .child(render_phonemizer_controls(app, t, tts, "piper", cx));
    (Some(rt_sec), voice_sec)
}
