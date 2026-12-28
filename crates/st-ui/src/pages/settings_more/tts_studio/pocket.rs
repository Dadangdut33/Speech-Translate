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
                .child(field("Selected model").child(model))
                .child(field("Voice").child(voice))
                .when(st_tts::pocket::supports_int8(&active_lang_key), |row| {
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
