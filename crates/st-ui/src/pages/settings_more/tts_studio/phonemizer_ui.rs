use super::mutate_selected_tts;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;

/// Reusable Phonemizer controls shared by Kokoro-ONNX and Piper-TTS cards:
/// lets users switch between `Automatic`, `eSpeak NG only`, and
/// `Built-in Offline`, inspect live eSpeak NG readiness, or point to a custom `espeak-ng` binary.
pub(super) fn render_phonemizer_controls(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    tts: &st_core::TtsStudioSettings,
    id_prefix: &'static str,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let phon_opts_resolved = {
        let s = app.state.lock();
        crate::pages::s2s::phonemizer_options_for(&s, tts)
    };
    let espeak_ready = phon_opts_resolved.espeak_bin.is_some();
    let backend = st_tts::phonemizer::PhonemizerBackend::from_str_id(&tts.phonemizer_backend);
    let backend_label = match backend {
        st_tts::phonemizer::PhonemizerBackend::Auto => "Automatic",
        st_tts::phonemizer::PhonemizerBackend::EspeakNg => "eSpeak NG only",
        st_tts::phonemizer::PhonemizerBackend::Builtin => "Built-in rules",
    };
    let backend_opts = vec![
        DropdownOption::with_sub(
            "auto",
            "Automatic",
            "Uses eSpeak NG when installed, falls back to built-in rules",
            backend == st_tts::phonemizer::PhonemizerBackend::Auto,
        ),
        DropdownOption::with_sub(
            "espeak",
            "eSpeak NG only",
            "Require eSpeak NG for phonetic transcription",
            backend == st_tts::phonemizer::PhonemizerBackend::EspeakNg,
        ),
        DropdownOption::with_sub(
            "builtin",
            "Built-in rules",
            "Approximate pronunciation with limited language coverage",
            backend == st_tts::phonemizer::PhonemizerBackend::Builtin,
        ),
    ];

    let custom_path = tts.espeak_custom_path.trim().to_string();
    let has_custom = !custom_path.is_empty();
    let status_badge = if backend == st_tts::phonemizer::PhonemizerBackend::Builtin {
        badge(t.bg_control, t.text_secondary, "Built-in rules")
    } else if has_custom {
        badge(t.bg_control, t.text_secondary, "Custom path")
    } else if espeak_ready {
        badge(t.success_bg, t.success, "eSpeak NG detected")
    } else if backend == st_tts::phonemizer::PhonemizerBackend::EspeakNg {
        badge(t.bg_control, t.danger, "eSpeak NG required")
    } else {
        badge(t.bg_control, t.warning, "Built-in rules · limited accuracy")
    };

    let cb_id = format!("{id_prefix}-phon-backend-cb");
    let browse_id = format!("{id_prefix}-espeak-browse");
    let clear_id = format!("{id_prefix}-espeak-clear");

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
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .w(px(140.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("Phonemizer engine:"),
                )
                .child(
                    combo_trigger(t, backend_label, false)
                        .id(SharedString::from(cb_id.clone()))
                        .debug_selector(move || cb_id.clone())
                        .flex_1()
                        .min_w(px(180.0))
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
                                        max_height: 220.0,
                                        searchable: false,
                                        options: backend_opts.clone(),
                                        on_select: Arc::new(move |val| {
                                            let mut s = st_cb.lock();
                                            mutate_selected_tts(&mut s, |tts| {
                                                tts.phonemizer_backend = val;
                                            });
                                            s.save_all();
                                            s.notify_ui();
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(status_badge),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .w(px(140.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("eSpeak NG binary:"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.0))
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .text_size(px(11.0))
                        .text_color(if has_custom || espeak_ready {
                            t.text_primary
                        } else {
                            t.text_muted
                        })
                        .truncate()
                        .child(if has_custom {
                            custom_path
                        } else if let Some(ref bin) = phon_opts_resolved.espeak_bin {
                            format!("Auto: {}", bin.display())
                        } else {
                            "Not detected — install eSpeak NG pack above or browse…".into()
                        }),
                )
                .child(
                    fluent_btn(t, false)
                        .id(SharedString::from(browse_id))
                        .h(px(26.0))
                        .px(px(9.0))
                        .on_click(cx.listener(|this, _, _, _| {
                            let st = this.state.clone();
                            std::thread::spawn(move || {
                                let dlg =
                                    rfd::FileDialog::new().set_title("Select espeak-ng executable");
                                #[cfg(windows)]
                                let dlg = dlg.add_filter("Executable", &["exe"]);
                                if let Some(path) = dlg.pick_file() {
                                    let mut s = st.lock();
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.espeak_custom_path = path.display().to_string();
                                    });
                                    s.save_all();
                                    s.notify_ui();
                                }
                            });
                        }))
                        .child("Browse…"),
                )
                .when(has_custom, |row| {
                    row.child(
                        fluent_btn(t, false)
                            .id(SharedString::from(clear_id))
                            .h(px(26.0))
                            .px(px(8.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                mutate_selected_tts(&mut s, |tts| {
                                    tts.espeak_custom_path.clear();
                                });
                                s.save_all();
                                drop(s);
                                cx.notify();
                            }))
                            .child("Auto"),
                    )
                }),
        )
}
