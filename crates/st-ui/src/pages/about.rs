use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::FUNDING_YML;

/// Parses funding links directly from `.github/FUNDING.yml` (Ko-fi, PayPal, GitHub Sponsors, etc.).
fn parse_funding_links() -> Vec<(String, String)> {
    let mut links = Vec::new();
    for line in FUNDING_YML.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = trimmed.split_once(':') {
            let val = v.trim().trim_matches(|c| c == '[' || c == ']' || c == '\'' || c == '"');
            if val.is_empty() {
                continue;
            }
            match k.trim() {
                "ko_fi" => links.push(("Ko-fi".into(), format!("https://ko-fi.com/{val}"))),
                "github" => links.push((
                    "GitHub Sponsors".into(),
                    format!("https://github.com/sponsors/{val}"),
                )),
                "patreon" => links.push(("Patreon".into(), format!("https://patreon.com/{val}"))),
                "custom" => {
                    for part in val.split(',') {
                        let u = part.trim().trim_matches(|c| c == '\'' || c == '"');
                        if !u.is_empty() {
                            let full = if u.starts_with("http") {
                                u.to_string()
                            } else {
                                format!("https://{u}")
                            };
                            links.push(("Support Link".into(), full));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    if links.is_empty() {
        links.push((
            "GitHub FUNDING.yml".into(),
            "https://github.com/Dadangdut33/Speech-Translate/blob/master/.github/FUNDING.yml"
                .into(),
        ));
    }
    links
}

/// About / Info page with In-App Updater + Fluent Download Progress Card,
/// Support This Project dialog (`.github/FUNDING.yml`), Environment paths, and Credits.
pub fn render_about_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (paths, upd, support_open) = {
        let s = app.state.lock();
        (s.paths.clone(), s.updater.clone(), s.support_dialog_open)
    };
    let base_dir = paths.base_dir.clone();
    let db_path = paths.db_file();
    let mdl_dir = paths.models_dir.clone();
    let rt_dir = paths.runtimes_dir.clone();
    let funding_links = parse_funding_links();

    let libs = [
        ("gpui", "0.3.0", "https://www.gpui.rs"),
        ("rusqlite (bundled SQLite)", "0.37.0", "https://github.com/rusqlite/rusqlite"),
        ("whisper-rs (whisper.cpp)", "0.16.0", "https://github.com/tazz4843/whisper-rs"),
        ("ort (ONNX Runtime)", "2.0.0-rc.15", "https://ort.pyke.io"),
        ("cpal", "0.18.2", "https://github.com/RustAudio/cpal"),
        ("symphonia", "0.5.5", "https://github.com/pdeljanov/Symphonia"),
        ("tray-icon", "0.21", "https://github.com/tauri-apps/tray-icon"),
        ("interprocess", "2.4.11", "https://github.com/kotauskas/interprocess"),
        ("global-hotkey", "0.11.0", "https://github.com/tauri-apps/global-hotkey"),
    ];

    let mut lib_rows = div().flex().flex_col();
    for (name, ver, url) in libs {
        let url_click = url.to_string();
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
                .child(
                    div()
                        .id(SharedString::from(format!("lib-url-{name}")))
                        .flex_1()
                        .text_color(t.accent)
                        .cursor_pointer()
                        .on_click(move |_, _, _| {
                            let _ = open::that(&url_click);
                        })
                        .child(url),
                ),
        );
    }

    // Fluent Download Progress Card (when update download is active or completed)
    let updater_progress = if upd.downloading || upd.completed {
        let frac = upd
            .bytes_total
            .filter(|&tot| tot > 0)
            .map(|tot| upd.bytes_done as f32 / tot as f32)
            .unwrap_or(if upd.completed { 1.0 } else { 0.15 });
        let pct = (frac * 100.0).clamp(0.0, 100.0);
        let pill = if upd.completed {
            "Complete".to_string()
        } else if upd.bytes_done == 0 {
            "Starting".to_string()
        } else {
            format!("{pct:.0}%")
        };
        let elapsed = format!("{:02}:{:02}", upd.elapsed_secs / 60, upd.elapsed_secs % 60);
        let eta = upd
            .eta_secs
            .map(|e| format!(" · ETA {:02}:{:02}", e / 60, e % 60))
            .unwrap_or_default();
        let sub = if upd.completed {
            format!("Update package downloaded cleanly ({elapsed} elapsed).")
        } else {
            format!(
                "Downloading update... ({elapsed} elapsed{eta} · {:.1} MB)",
                upd.bytes_done as f64 / (1024.0 * 1024.0)
            )
        };
        Some(fluent_download_progress_card(
            t,
            if upd.completed {
                "Update download complete"
            } else {
                "Downloading Speech Translate update..."
            },
            pill,
            sub,
            frac,
            upd.completed,
        ))
    } else {
        None
    };

    div().size_full().child(
        div()
            .id("about-scroll")
            .size_full()
            .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Header Card (matching Screen Translate Image #7)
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
                                .child("Version 2.0.0 (Rust · GPUI · SQLite)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Cross-platform real-time speech transcription, translation, speaker diarization, Speech-to-Speech, and subtitle alignment."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            guarded_btn(
                                t,
                                "abt-check-upd",
                                true,
                                ActionGuard::check(
                                    !upd.checking && !upd.downloading,
                                    "Check GitHub Releases for a newer version",
                                    "Update check or download is already in progress",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    this.check_for_updates(true);
                                    cx.notify();
                                }),
                            )
                            .child("Check for Updates"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "abt-support",
                                false,
                                ActionGuard::ready("Support Speech Translate development via FUNDING.yml platforms"),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.support_dialog_open = !s.support_dialog_open;
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("sparkles", 13.0, t.accent))
                            .child("Support The Project"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("abt-contrib")
                                .on_click(cx.listener(|_, _, _, _| {
                                    let _ = open::that(
                                        "https://github.com/Dadangdut33/Speech-Translate/graphs/contributors",
                                    );
                                }))
                                .child("Contributors & Commits"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if upd.update_available {
                            t.accent
                        } else {
                            t.text_muted
                        })
                        .child(upd.status_text.clone()),
                )
                .when_some(updater_progress, |d, card| d.child(card)),
        )
        // Support This Project Card (from `.github/FUNDING.yml`)
        .when(support_open, |d| {
            let mut btns = div().flex().items_center().gap(px(8.0)).flex_wrap();
            for (idx, (label, url)) in funding_links.iter().enumerate() {
                let u = url.clone();
                btns = btns.child(
                    fluent_btn(t, idx == 0)
                        .id(SharedString::from(format!("fund-link-{idx}")))
                        .on_click(move |_, _, _| {
                            let _ = open::that(&u);
                        })
                        .child(format!("{label} ({url})")),
                );
            }
            d.child(
                group_box(t)
                    .border_color(t.accent)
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
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Support Speech Translate"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("fund-open-yml")
                                    .h(px(26.0))
                                    .on_click(|_, _, _| {
                                        let _ = open::that(
                                            "https://github.com/Dadangdut33/Speech-Translate/blob/master/.github/FUNDING.yml",
                                        );
                                    })
                                    .child("View FUNDING.yml on GitHub"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child("Speech Translate is free and open-source. Links loaded from .github/FUNDING.yml:"),
                    )
                    .child(btns),
            )
        })
        // In-App Update Available Dialog
        .when(upd.dialog_open && upd.update_available, |d| {
            let ver = upd.latest_version.clone().unwrap_or_else(|| "latest".into());
            let rel_url = upd.release_url.clone();
            let has_asset = upd.download_url.is_some();
            d.child(
                group_box(t)
                    .border_color(t.accent)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(format!("Update Available: {ver}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child(if upd.release_notes.is_empty() {
                                "A newer Speech Translate release is available on GitHub.".into()
                            } else {
                                upd.release_notes.clone()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                guarded_btn(
                                    t,
                                    "upd-dl-now",
                                    true,
                                    ActionGuard::check(
                                        has_asset && !upd.downloading,
                                        "Download the release archive directly in-app",
                                        "No direct binary asset matched this OS — use Open Release Page",
                                    ),
                                    cx.listener(|this, _, _, cx| {
                                        this.download_latest_update();
                                        cx.notify();
                                    }),
                                )
                                .child("Download Update"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("upd-open-rel")
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&rel_url);
                                    })
                                    .child("Open Release Page"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("upd-dismiss")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.lock().updater.dialog_open = false;
                                        cx.notify();
                                    }))
                                    .child("Later"),
                            ),
                    ),
            )
        })
        // Environment Card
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
        // Attributions Table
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
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_xs()
                .child(div().w(px(130.0)).flex_shrink_0().text_color(t.text_muted).child(label.to_string()))
                .child(div().flex_1().min_w(px(0.0)).text_color(t.text_primary).child(value)),
        )
        .child(
            fluent_btn(t, false)
                .id(btn_id)
                .h(px(26.0))
                .px(px(10.0))
                .flex_shrink_0()
                .on_click(on_open)
                .child("Open"),
        )
}
