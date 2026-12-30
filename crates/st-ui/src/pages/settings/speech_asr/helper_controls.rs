//! Profile-level choices, separate from the primary transcription model.
use super::{ModelAction, confirm_model_action};
use crate::{app_view::SpeechTranslateApp, fluent::*};
use gpui::*;
use st_asr::helpers::{MMS, PYANNOTE, SILERO, WAV2VEC};
use st_core::{AsrEngineProfile, RuntimeResolutionMode};
use st_models::ModelWithStatus;

fn selection<'a>(p: &'a mut AsrEngineProfile, id: &str) -> (&'a mut bool, &'a mut bool) {
    match id {
        SILERO => (&mut p.helpers.silero, &mut p.enable_vad),
        WAV2VEC => (&mut p.helpers.wav2vec2, &mut p.enable_forced_alignment),
        MMS => (&mut p.helpers.mms, &mut p.enable_forced_alignment),
        PYANNOTE => (&mut p.helpers.pyannote, &mut p.enable_diarization),
        _ => unreachable!("only built-in helpers have controls"),
    }
}

fn toggle(app: &mut SpeechTranslateApp, selected: &str, id: &str) {
    let mut s = app.state.lock();
    if let Some(p) = s
        .profiles
        .asr_profiles
        .iter_mut()
        .find(|p| p.id == selected)
    {
        let (enabled, stage) = selection(p, id);
        *enabled = !*enabled;
        if *enabled {
            *stage = true;
            if id == PYANNOTE && p.diarization.method == st_core::DiarizationMethod::Voiceprint {
                p.diarization.method = st_core::DiarizationMethod::Auto;
            }
        }
        s.save_all();
    }
}

pub(super) fn render(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    profile: &AsrEngineProfile,
    models: &[ModelWithStatus],
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (ready, system_only, installing, downloads) = {
        let s = app.state.lock();
        (
            s.onnx_runtime_ready(),
            s.config.runtime_resolution_mode == RuntimeResolutionMode::System,
            s.runtime_cancels.contains_key("onnx-cpu"),
            s.download_cancels.clone(),
        )
    };

    let explanation = "Built-in processing needs no extra models. Helpers use more CPU and memory but might provide more effective results. Turning one on enables its profile option. Changes apply to the next recording or batch job.";
    let mut card = div()
        .debug_selector(|| "asr-helpers".into())
        .flex()
        .flex_col()
        .gap(px(6.))
        .text_xs()
        .p(px(10.))
        .bg(t.bg_input)
        .rounded(px(6.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Optional speech helpers"),
        )
        .child(div().text_color(t.text_secondary).child(explanation));
    if !ready {
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_color(t.warning);
        if system_only {
            row = row.child(
                "ONNX Runtime missing. Add it to PATH or enable managed runtimes in Settings.",
            );
        } else {
            row = row
                .child("Helpers need ONNX Runtime. Built-in processing stays available.")
                .child(
                    guarded_btn(
                        t,
                        "helper-install-ort",
                        false,
                        ActionGuard::check(
                            !installing,
                            "Install ONNX Runtime (CPU)",
                            "Installation in progress",
                        ),
                        cx.listener(|this, _, _, cx| {
                            crate::pages::runtimes_ui::install_helper_runtime(this);
                            cx.notify();
                        }),
                    )
                    .child(if installing {
                        "Installing…"
                    } else {
                        "Install runtime"
                    }),
                );
        }
        card = card.child(row);
    }
    for (id, label, stage) in [
        (SILERO, "Silero VAD", "voice detection"),
        (WAV2VEC, "Wav2Vec2 · English", "word timestamps"),
        (MMS, "MMS · Multilingual", "word timestamps"),
        (PYANNOTE, "Pyannote", "speaker diarization"),
    ] {
        let Some(model) = models.iter().find(|m| m.spec.id == id) else {
            continue;
        };
        let downloaded = model.state.is_ready();
        let (on, stage_on) = match id {
            SILERO => (profile.helpers.silero, profile.enable_vad),
            WAV2VEC => (profile.helpers.wav2vec2, profile.enable_forced_alignment),
            MMS => (profile.helpers.mms, profile.enable_forced_alignment),
            _ => (profile.helpers.pyannote, profile.enable_diarization),
        };
        let mut description = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
            .child(
                div()
                    .text_color(t.text_secondary)
                    .child(model.spec.description.clone()),
            );
        if id == MMS {
            let mut languages =
                st_core::languages_for_asr_model(&model.spec, &app.state.lock().lang_cache);
            languages.retain(|language| language.code != "auto");
            let title = model.spec.display_name.clone();
            description = description.child(
                div()
                    .id("helper-mms-languages")
                    .debug_selector(|| "helper-mms-languages".into())
                    .cursor_pointer()
                    .text_color(t.accent)
                    .hover(move |style| style.text_color(t.accent_hover))
                    .child(format!("View {} languages", languages.len()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::app_view::open_model_languages_modal(
                            this,
                            title.clone(),
                            "Word timing depends on the script and the recording.".into(),
                            languages.clone(),
                            cx,
                        );
                    })),
            );
        }
        if on && (!ready || !downloaded || !stage_on) {
            description = description.child(div().text_color(t.warning).child(if !stage_on {
                format!("Paused. Enable {stage} above to use this helper.")
            } else {
                "Using built-in processing until setup is complete.".to_string()
            }));
        }
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .pt(px(6.))
            .border_t_1()
            .border_color(t.border_subtle)
            .child(description);
        if let Some(token) = downloads.get(id).cloned() {
            row = row.child(
                fluent_btn(t, false)
                    .id(SharedString::from(format!("helper-cancel-{id}")))
                    .on_click(move |_, _, _| token.cancel())
                    .child("Cancel"),
            );
        } else if !downloaded {
            row = row.child(
                fluent_btn(t, false)
                    .id(SharedString::from(format!("helper-get-{id}")))
                    .debug_selector(move || format!("helper-get-{id}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        confirm_model_action(this, id, ModelAction::Download);
                        cx.notify();
                    }))
                    .child(format!("Get · {} MB", model.spec.size_mb)),
            );
        }
        let selected = profile.id.clone();
        let can_toggle = on || (ready && downloaded);
        let control = div()
            .id(SharedString::from(format!("helper-use-{id}")))
            .debug_selector(move || format!("helper-use-{id}"))
            .child(fluent_switch(t, on));
        row = row.child(if can_toggle {
            control
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(this, &selected, id);
                    cx.notify();
                }))
                .into_any_element()
        } else {
            with_fluent_tooltip(
                control.opacity(0.5),
                t,
                "Install ONNX Runtime and download this helper first.",
                false,
            )
            .into_any_element()
        });
        card = card.child(row);
    }
    div().child(card)
}
