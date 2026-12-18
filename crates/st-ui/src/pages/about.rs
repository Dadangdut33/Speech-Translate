use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::*;

/// About page with Header card, unified Base Directory Environment card, and Open-Source Attributions.
pub fn render_about_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let paths = app.state.lock().paths.clone();
    let base_dir = paths.base_dir.clone();
    let db_path = paths.db_file();
    let mdl_dir = paths.models_dir.clone();
    let rt_dir = paths.runtimes_dir.clone();

    let libs = [
        ("gpui", "0.3.0", "https://www.gpui.rs"),
        ("rusqlite (bundled SQLite)", "0.37.0", "https://github.com/rusqlite/rusqlite"),
        ("whisper-rs (whisper.cpp)", "0.16.0", "https://github.com/tazz4843/whisper-rs"),
        ("ort (ONNX Runtime)", "2.0.0-rc.15", "https://ort.pyke.io"),
        ("cpal", "0.18.2", "https://github.com/RustAudio/cpal"),
        ("symphonia", "0.5.5", "https://github.com/pdeljanov/Symphonia"),
        ("interprocess", "2.4.11", "https://github.com/kotauskas/interprocess"),
        ("global-hotkey", "0.11.0", "https://github.com/tauri-apps/global-hotkey"),
    ];

    let mut lib_rows = div().flex().flex_col();
    for (name, ver, url) in libs {
        lib_rows = lib_rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .text_xs()
                .child(div().w(px(210.0)).text_color(t.text_primary).child(name))
                .child(div().w(px(110.0)).text_color(t.text_secondary).child(ver))
                .child(div().flex_1().text_color(t.accent).child(url)),
        );
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Speech Translate"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Version 2.0.0 (Rust · GPUI · SQLite · Managed Native Workers)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Cross-platform real-time speech transcription, translation, speaker diarization, Speech-to-Speech, and NLE subtitle alignment."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            fluent_btn(t, true)
                                .id("abt-repo")
                                .on_click(cx.listener(|_, _, _, _| {
                                    let _ = open::that("https://github.com/Dadangdut33/Speech-Translate");
                                }))
                                .child("Visit GitHub Repository"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("abt-stl")
                                .on_click(cx.listener(|_, _, _, _| {
                                    let _ = open::that("https://github.com/Dadangdut33/Screen-Translate");
                                }))
                                .child("Companion: Screen Translate"),
                        ),
                ),
        )
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Environment"),
                )
                .child(env_row(
                    t,
                    "Base directory:",
                    base_dir.display().to_string(),
                    "abt-open-base",
                    cx.listener(move |_, _, _, _| {
                        let _ = open::that(&base_dir);
                    }),
                ))
                .child(env_row(
                    t,
                    "SQLite database:",
                    db_path.display().to_string(),
                    "abt-open-db",
                    cx.listener(move |_, _, _, _| {
                        if let Some(p) = db_path.parent() {
                            let _ = open::that(p);
                        }
                    }),
                ))
                .child(env_row(
                    t,
                    "Managed runtimes:",
                    rt_dir.display().to_string(),
                    "abt-open-rt",
                    cx.listener(move |_, _, _, _| {
                        let _ = open::that(&rt_dir);
                    }),
                ))
                .child(env_row(
                    t,
                    "Models directory:",
                    mdl_dir.display().to_string(),
                    "abt-open-mdl",
                    cx.listener(move |_, _, _, _| {
                        let _ = open::that(&mdl_dir);
                    }),
                )),
        )
        .child(
            group_box(t)
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Attributions & Credits"),
                )
                .child(
                    div()
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .bg(t.bg_control)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(div().w(px(210.0)).child("Library"))
                                .child(div().w(px(110.0)).child("Version"))
                                .child(div().flex_1().child("URL")),
                        )
                        .child(lib_rows),
                ),
        )
}

fn env_row(
    t: FluentTheme,
    label: &str,
    value: String,
    btn_id: &'static str,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .child(div().w(px(130.0)).text_color(t.text_muted).child(label.to_string()))
                .child(div().text_color(t.text_primary).child(value)),
        )
        .child(
            fluent_btn(t, false)
                .id(btn_id)
                .h(px(26.0))
                .px(px(10.0))
                .on_click(on_open)
                .child("Open"),
        )
}
