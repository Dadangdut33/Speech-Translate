use super::mutate_selected_tts;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;

pub(super) fn pocket_controls(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    tts: &st_core::TtsStudioSettings,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Div, Div) {
    use st_tts::pocket::{MODELS, VOICES, default_voice};

    let models: Vec<_> = MODELS
        .iter()
        .map(|&(id, name)| DropdownOption::simple(id, name, tts.pocket_model == id))
        .collect();
    let label = MODELS
        .iter()
        .find(|(id, _)| *id == tts.pocket_model)
        .map_or("Choose a model", |(_, name)| *name);
    let model_dir = app
        .state
        .lock()
        .paths
        .models_dir
        .join("tts")
        .join("pocket-tts");
    let recommended = default_voice(&tts.pocket_model);
    let voice_options: Vec<_> = VOICES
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
        .collect();

    let model = combo_trigger(t, label, false)
        .id("pocket-model")
        .debug_selector(|| "pocket-model".into())
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                        width: 240.0,
                        max_height: 320.0,
                        searchable: true,
                        options: models.clone(),
                        on_select: Arc::new(move |value| {
                            let mut s = state.lock();
                            let model_id = format!("pocket-{value}");
                            mutate_selected_tts(&mut s, |tts| {
                                if tts.pocket_voice == default_voice(&tts.pocket_model)
                                    || !VOICES.contains(&tts.pocket_voice.as_str())
                                {
                                    tts.pocket_voice = default_voice(&value).into();
                                }
                                tts.pocket_model = value;
                            });
                            let sel_id = s.settings_selected_tts_profile_id.clone();
                            if let Some(p) =
                                s.profiles.tts_profiles.iter_mut().find(|x| x.id == sel_id)
                            {
                                p.model_id = model_id;
                            }
                            s.save_all();
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        );
    let voice = combo_trigger(t, tts.pocket_voice.clone(), false)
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
                        screen_origin: popup_anchor_below_click(win, ev.position, 220.0),
                        width: 220.0,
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
    let field = |name: &'static str| {
        div()
            .flex_1()
            .min_w(px(130.))
            .flex()
            .flex_col()
            .gap_1()
            .text_xs()
            .text_color(t.text_secondary)
            .child(name)
    };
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
                        .child(field("Spoken language and model").child(model))
                        .child(field("Voice").child(voice))
                        .when(st_tts::pocket::supports_int8(&tts.pocket_model), |row| {
                            row.child(
                                field("Reduce memory use").child(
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
                .child(
                    div().text_xs().text_color(t.text_secondary).child(
                        "Pocket TTS runs strictly on CPU (upstream pocket-tts uses a SIMD CPU backend with no GPU mode). Download models in Models & Weights above, or let Pocket TTS fetch them automatically on first preview.",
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
