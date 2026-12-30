use super::*;

pub(super) struct StepWelcomeCtx<'a> {
    pub base_dir: &'a std::path::Path,
    pub theme_mode: ThemeMode,
}

impl OnboardingWindow {
    pub(super) fn render_step_welcome(
        &mut self,
        t: FluentTheme,
        ctx: StepWelcomeCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        let base_dir = ctx.base_dir.to_path_buf();
        let base_dir_open = base_dir.clone();
        let base_dir_str = base_dir.display().to_string();
        let theme_mode = ctx.theme_mode;

        let feature_card = |icon: &'static str, title: &'static str, desc: &'static str| {
            div()
                .flex_1()
                .min_w(px(260.0))
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_icon(icon, 15.0, t.accent))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .line_height(px(16.0))
                        .text_color(t.text_secondary)
                        .child(desc),
                )
        };

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.0))
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Welcome to Speech Translate"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("First, confirm where settings, models, runtimes, and exports are stored before setting up engines below."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                fluent_btn(t, theme_mode == ThemeMode::Dark)
                                    .id("ob-theme-dark")
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.theme = ThemeMode::Dark;
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child("Dark"),
                            )
                            .child(
                                fluent_btn(t, theme_mode == ThemeMode::Light)
                                    .id("ob-theme-light")
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.theme = ThemeMode::Light;
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child("Light"),
                            )
                            .child(
                                fluent_btn(t, theme_mode == ThemeMode::System)
                                    .id("ob-theme-system")
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.theme = ThemeMode::System;
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child("System"),
                            ),
                    ),
            )
            // First setting: Settings & App Data Directory Location
            .child(
                group_box(t)
                    .debug_selector(|| "ob-base-dir-card".into())
                    .border_color(t.accent)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(fluent_icon("storage", 15.0, t.accent))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(t.text_primary)
                                                    .child("Settings & Data Directory"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(t.text_muted)
                                                    .child("Stores config, SQLite database, downloaded models, runtimes, exports, cache, and logs."),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        fluent_btn(t, false)
                                            .id("ob-open-base-dir")
                                            .h(px(28.0))
                                            .px(px(10.0))
                                            .on_click(move |_, _, _| {
                                                let _ = open::that(&base_dir_open);
                                            })
                                            .child("Open"),
                                    )
                                    .child(
                                        fluent_btn(t, true)
                                            .id("ob-choose-base-dir")
                                            .debug_selector(|| "ob-choose-base-dir".into())
                                            .h(px(28.0))
                                            .px(px(12.0))
                                            .on_click(cx.listener(|this, _, _, _| {
                                                let st = this.state.clone();
                                                std::thread::spawn(move || {
                                                    if let Some(dir) = rfd::FileDialog::new()
                                                        .set_title("Choose Speech Translate Settings & Data Directory")
                                                        .pick_folder()
                                                    {
                                                        let mut s = st.lock();
                                                        if let Err(e) = s.relocate_base_dir(dir) {
                                                            s.set_notice(
                                                                InfoSeverity::Error,
                                                                format!("Failed to relocate base dir: {e}"),
                                                            );
                                                        }
                                                        s.notify_ui();
                                                    }
                                                });
                                            }))
                                            .child("Choose Folder..."),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(5.0))
                            .bg(t.bg_input)
                            .border_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_primary)
                                    .child(base_dir_str),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child("Subfolders created automatically: models/ · runtimes/ · hallucinations/ · exports/ · cache/ · logs/"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(feature_card(
                        "mic",
                        "Live Mic & System Audio",
                        "Capture microphone input, system audio loopback, or both with persistent model warming to cut startup delay.",
                    ))
                    .child(feature_card(
                        "overlay",
                        "Floating Subtitle Overlays",
                        "Use a single Combined window or Separate Source/Translated windows with borderless caption styles and click-through.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(feature_card(
                        "library",
                        "Media Hub & Subtitle Editor",
                        "Drop files for batch transcription or translation, lock edited cues, and export SRT, VTT, ASS, LRC, or JSON.",
                    ))
                    .child(feature_card(
                        "headphones",
                        "Hotkeys, Dictation & Speech-to-Speech",
                        "Global hotkeys stay off until you opt in. Configure floating overlays and Text-to-Speech in their own steps below.",
                    )),
            )
            .child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Platform notes"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child(if cfg!(target_os = "windows") {
                                "Windows: Native WASAPI loopback, multi-monitor overlays, and global hotkeys work directly. Install a runtime and model on the next step for offline transcription."
                            } else if cfg!(target_os = "macos") {
                                "macOS: Grant Microphone access for capture, Accessibility for global hotkeys/dictation, and a loopback device (e.g., BlackHole) for system audio."
                            } else {
                                "Linux: PipeWire/PulseAudio `.monitor` sources handle system audio. On Wayland, trigger actions via `stctl --action <name>` if global hotkeys are restricted."
                            }),
                    ),
            )
    }
}
