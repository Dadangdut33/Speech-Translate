use super::mutate_selected_tts;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{ModelKind, ModelRuntime};
use st_models::ModelRegistry;
use std::sync::Arc;

pub(super) fn pocket_controls(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    tts: &st_core::TtsStudioSettings,
    has_tab_profile: bool,
    bound_model_id: &str,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Div, Div) {
    use st_tts::pocket::{UNGATED_CLONE_VOICE_URLS, VOICES, default_voice, voice_display_label};

    let (active_item, repo_voices, model_dir) = {
        let s = app.state.lock();
        let active = if has_tab_profile {
            let direct = (!bound_model_id.is_empty())
                .then(|| s.registry.get(bound_model_id))
                .flatten()
                .filter(|m| {
                    m.spec.kind == ModelKind::Tts && m.spec.runtime == ModelRuntime::PocketTts
                });
            direct.or_else(|| {
                let by_lang = format!("pocket-{}", tts.pocket_model);
                s.registry.get(&by_lang).filter(|m| {
                    m.spec.kind == ModelKind::Tts && m.spec.runtime == ModelRuntime::PocketTts
                })
            })
        } else {
            None
        };
        let discovered = active
            .as_ref()
            .and_then(|m| s.registry.discovered_tts_voices(&m.spec))
            .map(|v| v.to_vec())
            .unwrap_or_default();
        (
            active,
            discovered,
            s.paths.models_dir.join("tts").join("pocket-tts"),
        )
    };

    let label = active_item
        .as_ref()
        .map(|m| m.spec.display_name.clone())
        .unwrap_or_else(|| {
            if !has_tab_profile {
                "No Pocket TTS profile selected".to_string()
            } else if !bound_model_id.is_empty() {
                bound_model_id.to_string()
            } else {
                "Select a model in Models & Weights above".to_string()
            }
        });
    let active_ready = active_item.as_ref().is_some_and(|m| m.state.is_ready());
    let is_official_lang = active_item
        .as_ref()
        .is_none_or(|m| ModelRegistry::pocket_lang_key(&m.spec).is_some());
    let active_lang_key = active_item
        .as_ref()
        .and_then(|m| ModelRegistry::pocket_lang_key(&m.spec))
        .unwrap_or(&tts.pocket_model)
        .to_string();

    let voice_options: Vec<DropdownOption> = if is_official_lang {
        let recommended = default_voice(&active_lang_key);
        VOICES
            .iter()
            .map(|&id| {
                DropdownOption::simple(
                    id,
                    if id == recommended {
                        format!("{id} (default)")
                    } else {
                        id.into()
                    },
                    tts.pocket_voice == id,
                )
            })
            .collect()
    } else {
        let mut opts = Vec::new();
        for rv in &repo_voices {
            opts.push(DropdownOption::with_sub(
                rv.clone(),
                voice_display_label(rv),
                "Model repo voice",
                tts.pocket_voice == *rv,
            ));
        }
        opts.push(DropdownOption::with_sub(
            "default",
            "Default voice (alba)",
            "Ungated reference WAV",
            tts.pocket_voice.trim().is_empty() || tts.pocket_voice.eq_ignore_ascii_case("default"),
        ));
        for &(id, _) in UNGATED_CLONE_VOICE_URLS {
            opts.push(DropdownOption::with_sub(
                id,
                id,
                "Kyutai clone reference",
                tts.pocket_voice.eq_ignore_ascii_case(id),
            ));
        }
        opts
    };
    let voice_trigger_label = if is_official_lang {
        tts.pocket_voice.clone()
    } else {
        voice_display_label(&tts.pocket_voice)
    };

    let model = div()
        .id("pocket-model")
        .debug_selector(|| "pocket-model".into())
        .w_full()
        .h(px(30.0))
        .px(px(10.0))
        .rounded(px(5.0))
        .bg(t.bg_input)
        .border_1()
        .border_color(t.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .text_color(if active_item.is_some() {
                    t.text_primary
                } else {
                    t.text_muted
                })
                .child(label),
        )
        .child(if active_item.is_none() {
            badge(t.bg_control, t.text_muted, "Follows profile")
        } else if active_ready {
            badge(t.success_bg, t.success, "Installed")
        } else {
            badge(rgba(0xf59e0b24), t.warning, "Not downloaded")
        });
    let voice = combo_trigger(t, voice_trigger_label, false)
        .id("pocket-voice")
        .debug_selector(|| "pocket-voice".into())
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 260.0),
                        width: 260.0,
                        max_height: 320.0,
                        searchable: voice_options.len() > 5,
                        options: voice_options.clone(),
                        on_select: Arc::new(move |value| {
                            let mut s = state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                tts.pocket_voice = value;
                            });
                            s.save_all();
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        );
    let link = |label: &'static str, url: &'static str| {
        fluent_btn(t, false)
            .id(label)
            .child(label)
            .on_click(move |_, _, _| {
                let _ = open::that(url);
            })
    };
    let rt_div = crate::pages::runtimes_ui::render_runtime_packs_section(
        app,
        t,
        Some("pocket-tts"),
        "pocket",
        false,
        cx,
    );
    let voice_div = group_box(t)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(field(t, "Selected model").child(model))
                .child(field(t, "Voice").child(voice))
                .when(st_tts::pocket::supports_int8(&active_lang_key), |row| {
                    row.child(
                        field(t, "Reduce memory use").child(
                            div()
                                .id("pocket-quantize")
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .h(px(30.0))
                                .child(fluent_switch(t, tts.pocket_quantize))
                                .child("INT8")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.pocket_quantize = !tts.pocket_quantize;
                                    });
                                    s.save_all();
                                    drop(s);
                                    cx.notify();
                                })),
                        ),
                    )
                }),
        )
        .child(generation_controls(t, tts, cx))
        .child(
            div().text_xs().text_color(t.text_secondary).child(
                "Pocket TTS runs on CPU. More decode steps take longer. If words end too early, try adding frames after the end of speech.",
            ),
        )
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    fluent_btn(t, false)
                        .id("pocket-open-models")
                        .child(fluent_icon("folder", 12.0, t.text_primary))
                        .child("Model folder")
                        .on_click(cx.listener(move |this, _, _, _| {
                            let path = model_dir.clone();
                            let state = this.state.clone();
                            std::thread::spawn(move || {
                                if let Err(err) =
                                    std::fs::create_dir_all(&path).and_then(|_| open::that(&path))
                                {
                                    let mut s = state.lock();
                                    s.set_notice(
                                        InfoSeverity::Error,
                                        format!("Cannot open Pocket TTS models. {err}"),
                                    );
                                    s.notify_ui();
                                }
                            });
                        })),
                )
                .child(link("Model details", "https://huggingface.co/kyutai/pocket-tts"))
                .child(link("Voice licenses", "https://huggingface.co/kyutai/tts-voices")),
        );
    (rt_div, voice_div)
}

fn generation_controls(
    t: FluentTheme,
    tts: &st_core::TtsStudioSettings,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    div()
        .pt(px(4.0))
        .border_t_1()
        .border_color(t.border_subtle)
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
                        .child("Generation Quality"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("pocket-reset-gen")
                        .h(px(24.0))
                        .px(px(8.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                tts.pocket_temperature = 0.3;
                                tts.pocket_decode_steps = 1;
                                tts.pocket_eos_threshold = -4.0;
                                tts.pocket_frames_after_eos = 0;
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
                        .child("Temperature:"),
                )
                .child(fluent_slider(
                    "pocket-temp-sl",
                    t,
                    (tts.pocket_temperature / 1.0).clamp(0.0, 1.0),
                    cx.listener(|this, v: &f32, _, cx| {
                        let mut s = this.state.lock();
                        let val = (*v * 20.0).round() / 20.0;
                        mutate_selected_tts(&mut s, |tts| {
                            tts.pocket_temperature = val;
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
                        .child(format!("{:.2}", tts.pocket_temperature)),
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
                        .child("EOS threshold:"),
                )
                .child(fluent_slider(
                    "pocket-eos-sl",
                    t,
                    ((tts.pocket_eos_threshold + 8.0) / 7.0).clamp(0.0, 1.0),
                    cx.listener(|this, v: &f32, _, cx| {
                        let mut s = this.state.lock();
                        let val = ((-8.0 + *v * 7.0) * 10.0).round() / 10.0;
                        mutate_selected_tts(&mut s, |tts| {
                            tts.pocket_eos_threshold = val;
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
                        .child(format!("{:.1}", tts.pocket_eos_threshold)),
                ),
        )
        .child({
            let cur_steps = tts.pocket_decode_steps.clamp(1, 16);
            let steps_lbl = if cur_steps == 1 {
                "1 step (default · fastest)".to_string()
            } else {
                format!("{cur_steps} steps")
            };
            let step_opts: Vec<DropdownOption> = [
                (1u32, "1 step (default · fastest)"),
                (2, "2 steps"),
                (4, "4 steps"),
                (8, "8 steps"),
            ]
            .into_iter()
            .map(|(n, lbl)| DropdownOption::simple(n.to_string(), lbl, cur_steps == n))
            .collect();

            let cur_frames = tts.pocket_frames_after_eos;
            let frames_lbl = if cur_frames == 0 {
                "Auto (model default)".to_string()
            } else {
                format!("+{cur_frames} frames")
            };
            let frame_opts: Vec<DropdownOption> = [0u32, 1, 2, 4, 6]
                .into_iter()
                .map(|n| {
                    DropdownOption::simple(
                        n.to_string(),
                        if n == 0 {
                            "Auto (model default)".into()
                        } else {
                            format!("+{n} frames after EOS")
                        },
                        cur_frames == n,
                    )
                })
                .collect();

            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    field(t, "Decode steps").child(
                        combo_trigger(t, steps_lbl, false)
                            .id("pocket-steps-cb")
                            .debug_selector(|| "pocket-steps-cb".into())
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
                                                220.0,
                                            ),
                                            width: 220.0,
                                            max_height: 180.0,
                                            searchable: false,
                                            options: step_opts.clone(),
                                            on_select: Arc::new(move |val| {
                                                if let Ok(n) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.pocket_decode_steps = n;
                                                    });
                                                    s.save_all();
                                                    s.notify_ui();
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    ),
                )
                .child(
                    field(t, "Frames after EOS").child(
                        combo_trigger(t, frames_lbl, false)
                            .id("pocket-frames-cb")
                            .debug_selector(|| "pocket-frames-cb".into())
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
                                                220.0,
                                            ),
                                            width: 220.0,
                                            max_height: 200.0,
                                            searchable: false,
                                            options: frame_opts.clone(),
                                            on_select: Arc::new(move |val| {
                                                if let Ok(n) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.pocket_frames_after_eos = n;
                                                    });
                                                    s.save_all();
                                                    s.notify_ui();
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    ),
                )
        })
}

fn field(t: FluentTheme, name: &'static str) -> Div {
    div()
        .flex_1()
        .min_w(px(130.))
        .flex()
        .flex_col()
        .gap_1()
        .text_xs()
        .text_color(t.text_secondary)
        .child(name)
}
