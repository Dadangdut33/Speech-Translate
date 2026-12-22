use crate::{
    app_view::SpeechTranslateApp,
    fluent::*,
    state::{AppState, InfoSeverity},
};
use gpui::*;
use st_core::{ModelRuntime, ModelSpec, RuntimeResolutionMode, RustEngine};
use st_models::rust_asr::{binary_name, import};

pub(super) fn panel(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    selected: Option<&ModelSpec>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (locations, dir, system) = {
        let s = app.state.lock();
        (
            s.rust_runtimes.clone(),
            s.paths.runtimes_dir.clone(),
            s.config.runtime_resolution_mode == RuntimeResolutionMode::System,
        )
    };
    let mut card = group_box(t)
        .flex()
        .flex_col()
        .gap(px(8.))
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(fluent_icon("cpu", 16., t.accent))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Rust runtimes"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("refresh-rust")
                        .child("Check again")
                        .on_click(cx.listener(|this, _, _, _| {
                            AppState::refresh_rust_runtimes(this.state.clone())
                        })),
                ),
        )
        .child(div().text_color(t.text_secondary).child(if system {
            "System mode uses executables on PATH. Switch to Auto or App only to import."
        } else {
            "Import trusted executables only. Keep required shared libraries beside the executable."
        }));
    for engine in RustEngine::ALL {
        let path = locations.get(&engine).cloned();
        let current = selected.is_some_and(|m| m.runtime == ModelRuntime::RustAsr(engine));
        let bin = binary_name(engine);
        let label = match engine {
            RustEngine::Qwen => "Qwen3-ASR 0.6B / 1.7B · CPU",
            RustEngine::QwenCandle => "Qwen3-ASR 0.6B / 1.7B · CPU, CUDA or Metal",
            RustEngine::Trit => "Parakeet, Moonshine, Canary, Whisper and Qwen · CPU",
            RustEngine::CandleWhisper => "Whisper Tiny · CPU, CUDA or Metal",
            RustEngine::Kyutai => "English and French · CPU, CUDA or Metal",
        };
        let target = dir.clone();
        let hint = path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| format!("Choose {bin}"));
        card = card.child(fluent_divider(t)).child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().size(px(7.)).rounded_full().bg(if path.is_some() {
                    t.success
                } else {
                    t.text_muted
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if current { t.accent } else { t.text_primary })
                                .child(format!(
                                    "{}{}",
                                    engine.label(),
                                    if current { " · Selected" } else { "" }
                                )),
                        )
                        .child(div().text_color(t.text_secondary).child(label)),
                )
                .child(
                    guarded_btn(
                        t,
                        engine.binary(),
                        false,
                        ActionGuard::check(
                            path.is_some() || !system,
                            hint,
                            "System mode searches PATH only",
                        ),
                        cx.listener(move |this, _, _, _| {
                            let state = this.state.clone();
                            let dest = target.clone();
                            let existing = path.clone();
                            let filename = bin.clone();
                            std::thread::spawn(move || {
                                if let Some(existing) = existing {
                                    if let Some(parent) = existing.parent() {
                                        let _ = open::that(parent);
                                    }
                                    return;
                                }
                                let Some(source) = rfd::FileDialog::new()
                                    .set_title(format!("Choose {filename}"))
                                    .pick_file()
                                else {
                                    return;
                                };
                                let result = import(engine, &dest, &source);
                                {
                                    let mut s = state.lock();
                                    match result {
                                        Ok(()) => s.set_notice(
                                            InfoSeverity::Success,
                                            format!("Imported {filename}."),
                                        ),
                                        Err(e) => s.set_notice(
                                            InfoSeverity::Error,
                                            format!("Could not import {filename}. {e}"),
                                        ),
                                    }
                                    s.notify_ui();
                                }
                                AppState::refresh_rust_runtimes(state);
                            });
                        }),
                    )
                    .child(if locations.contains_key(&engine) {
                        "Show folder"
                    } else {
                        "Import…"
                    }),
                ),
        );
    }
    card
}
