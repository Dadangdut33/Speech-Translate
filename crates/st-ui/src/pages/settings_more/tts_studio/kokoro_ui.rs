use super::languages::effective_languages_for_tts_profile;
use super::mutate_selected_tts;
use super::phonemizer_ui::render_phonemizer_controls;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{ModelKind, ModelRuntime, TtsBackendTab};
use std::sync::Arc;

pub(super) fn kokoro_controls(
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
        kokoro_ready,
        selected_prof,
        ..
    } = *ctx;
    let (active_spec, voice_ids, phon_langs) = {
        let s = app.state.lock();
        let active = if has_tab_profile && !bound_model_id.is_empty() {
            s.registry.get(bound_model_id).filter(|m| {
                m.spec.kind == ModelKind::Tts && m.spec.runtime == ModelRuntime::OnnxKokoroTts
            })
        } else {
            None
        };
        let voices = if let Some(ref item) = active {
            let mut voices = s.local_voice_info.speakers.clone();
            if let Some(disc) = s.registry.discovered_tts_voices(&item.spec) {
                voices.extend_from_slice(disc);
            }
            st_tts::kokoro::voices_for_kokoro_model(Some(&voices), &item.spec.languages, None)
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
            for fallback in [
                "English",
                "Japanese",
                "Chinese",
                "Spanish",
                "French",
                "Italian",
                "Portuguese",
                "Hindi",
            ] {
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
        ))
        .child(crate::pages::runtimes_ui::render_runtime_packs_section(
            app,
            t,
            Some("espeak"),
            "tts-kokoro-espeak",
            false,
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
        .child(
            div()
                .id("tts-kokoro-auto-voice")
                .debug_selector(|| "tts-kokoro-auto-voice".into())
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(8.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    mutate_selected_tts(&mut s, |tts| {
                        tts.kokoro_auto_match_voice = !tts.kokoro_auto_match_voice;
                    });
                    s.save_all();
                    drop(s);
                    cx.notify();
                }))
                .child(fluent_switch(t, tts.kokoro_auto_match_voice))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_primary)
                                .child("Auto-match Kokoro speaker to spoken language"),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child("Automatically picks a native Kokoro voice when previewing or speaking another supported language (EN/JA/ZH/ES/FR/IT/PT/HI)."),
                        ),
                ),
        )
        .when(
            active_spec
                .as_ref()
                .is_some_and(|m| m.spec.quantization == st_core::Quantization::Int8),
            |d| {
                d.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("If you hear distortion with INT8, compare the same voice with FP16 or FP32 in Models & Weights."),
                )
            },
        )
        .child(render_phonemizer_controls(app, t, tts, "kokoro", cx));
    (Some(rt_sec), voice_sec)
}
