use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
    trigger_bounds_tracker,
};
use crate::fluent::*;
use crate::repo_activity_window::RepoActivityWindow;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::FUNDING_YML;
use std::sync::Arc;

/// Parses funding links directly from `.github/FUNDING.yml` (Ko-fi, PayPal, GitHub Sponsors, etc.).
fn parse_funding_links() -> Vec<(String, &'static str, String)> {
    let mut links = Vec::new();
    for line in FUNDING_YML.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = trimmed.split_once(':') {
            let val = v
                .trim()
                .trim_matches(|c| c == '[' || c == ']' || c == '\'' || c == '"');
            if val.is_empty() {
                continue;
            }
            match k.trim() {
                "ko_fi" => {
                    links.push(("Ko-fi".into(), "coffee", format!("https://ko-fi.com/{val}")))
                }
                "github" => links.push((
                    "GitHub Sponsors".into(),
                    "github",
                    format!("https://github.com/sponsors/{val}"),
                )),
                "patreon" => links.push((
                    "Patreon".into(),
                    "credit-card",
                    format!("https://patreon.com/{val}"),
                )),
                "custom" => {
                    for part in val.split(',') {
                        let u = part.trim().trim_matches(|c| c == '\'' || c == '"');
                        if !u.is_empty() {
                            let full = if u.starts_with("http") {
                                u.to_string()
                            } else {
                                format!("https://{u}")
                            };
                            let lower = full.to_lowercase();
                            let (label, icon) = if lower.contains("paypal") {
                                ("PayPal".into(), "credit-card")
                            } else if lower.contains("ko-fi") {
                                ("Ko-fi".into(), "coffee")
                            } else if lower.contains("saweria") {
                                ("Saweria".into(), "coffee")
                            } else if lower.contains("trakteer") {
                                ("Trakteer".into(), "coffee")
                            } else {
                                ("Support Link".into(), "credit-card")
                            };
                            links.push((label, icon, full));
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
            "github",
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
    let (paths, upd, blocker) = {
        let s = app.state.lock();
        (s.paths.clone(), s.updater.clone(), s.upgrade_blocker())
    };
    let base_dir = paths.base_dir.clone();
    let db_path = paths.db_file();
    let mdl_dir = paths.models_dir.clone();
    let rt_dir = paths.runtimes_dir.clone();
    let funding_links = parse_funding_links();

    let libs = [
        // UI Framework, Components & Icons
        ("GPUI", "0.3.0", "https://www.gpui.rs"),
        (
            "gpui-fluent-widgets",
            "Fluent UI Library",
            "https://github.com/Dadangdut33/gpui-fluent-widgets",
        ),
        (
            "PyQt-Fluent-Widgets",
            "Design Reference",
            "https://github.com/zhiyiYo/PyQt-Fluent-Widgets",
        ),
        ("Lucide Icons", "SVG Icon Set", "https://lucide.dev"),
        // Speech Recognition, VAD & Audio
        (
            "whisper.cpp",
            "Local ASR Engine",
            "https://github.com/ggml-org/whisper.cpp",
        ),
        (
            "whisper-rs",
            "0.16",
            "https://github.com/tazz4843/whisper-rs",
        ),
        (
            "Sherpa-ONNX",
            "ONNX ASR Runtime",
            "https://github.com/k2-fsa/sherpa-onnx",
        ),
        ("ort (ONNX Runtime)", "2.0.0-rc.15", "https://ort.pyke.io"),
        ("Trit", "Rust ASR Engine", "https://github.com/Hi9841/trit"),
        (
            "Kyutai STT",
            "Streaming ASR",
            "https://github.com/kyutai-labs/delayed-streams-modeling",
        ),
        (
            "Qwen3-ASR",
            "Multilingual ASR",
            "https://github.com/QwenLM/Qwen3-ASR",
        ),
        (
            "Silero VAD",
            "Voice Activity",
            "https://github.com/snakers4/silero-vad",
        ),
        ("cpal", "0.18", "https://github.com/RustAudio/cpal"),
        (
            "Symphonia",
            "0.5.5",
            "https://github.com/pdeljanov/Symphonia",
        ),
        // Translation & Text-to-Speech
        (
            "uliontse/translators",
            "Web Translation Ref",
            "https://github.com/uliontse/translators",
        ),
        (
            "Pocket TTS",
            "Local Neural TTS",
            "https://github.com/kyutai-labs/pocket-tts",
        ),
        (
            "Kokoro-ONNX",
            "Local Neural TTS",
            "https://github.com/thewh1teagle/kokoro-onnx",
        ),
        (
            "Piper TTS",
            "Local Neural TTS",
            "https://github.com/OHF-Voice/piper1-gpl",
        ),
        // Core Runtime, Storage & OS Integration
        ("Tokio", "1.x", "https://tokio.rs"),
        ("reqwest", "0.12", "https://github.com/seanmonstar/reqwest"),
        (
            "rusqlite (bundled SQLite)",
            "0.37",
            "https://github.com/rusqlite/rusqlite",
        ),
        (
            "tray-icon",
            "0.21",
            "https://github.com/tauri-apps/tray-icon",
        ),
        (
            "global-hotkey",
            "0.11",
            "https://github.com/tauri-apps/global-hotkey",
        ),
        (
            "interprocess",
            "2.4",
            "https://github.com/kotauskas/interprocess",
        ),
        ("rfd", "0.18", "https://github.com/PolyMeilex/rfd"),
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
                .gap(px(8.0))
                .text_xs()
                .child(div().w(px(195.0)).text_color(t.text_primary).child(name))
                .child(div().w(px(135.0)).text_color(t.text_secondary).child(ver))
                .child(
                    div()
                        .id(SharedString::from(format!("lib-url-{name}")))
                        .flex_1()
                        .min_w(px(0.0))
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
            "SHA-256 verified · Installer cached".to_string()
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

    let about_scroll = app.about_scroll_handle.clone();
    div().relative().size_full().child(
        div()
            .id("about-scroll")
            .track_scroll(&app.about_scroll_handle)
            .size_full()
            .pr(px(12.0))
            .overflow_y_scroll()
            .on_scroll(move |ev, win, cx| {
                handle_fluent_scroll_event(
                    "st-about-scroll",
                    &about_scroll,
                    ev,
                    win,
                    cx,
                    t,
                    None,
                    false,
                    true,
                );
            })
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
                        .items_center()
                        .gap(px(14.0))
                        .child(
                            img("app/icon.png")
                                .size(px(52.0))
                                .rounded(px(10.0))
                                .flex_shrink_0(),
                        )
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
                                        .child(format!("Version {} · {}", crate::VERSION, std::env::consts::ARCH)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child("Cross-platform real-time speech transcription, translation, speaker diarization, Speech-to-Speech, and subtitle alignment."),
                                ),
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
                                    !upd.checking && !upd.downloading && !upd.installing,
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
                        .child({
                            let links = funding_links.clone();
                            let st = app.state.clone();
                            fluent_btn(t, false)
                                .id("abt-support")
                                .relative()
                                .on_mouse_down(MouseButton::Left, move |ev, win, cx| {
                                    let options: Vec<DropdownOption> = links
                                        .iter()
                                        .map(|(label, icon, url)| {
                                            DropdownOption::with_icon(
                                                url.clone(),
                                                label.clone(),
                                                *icon,
                                                false,
                                            )
                                        })
                                        .collect();
                                    DropdownPopupWindow::open(
                                        st.clone(),
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                160.0,
                                            ),
                                            width: 160.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options,
                                            on_select: Arc::new(|url| {
                                                let _ = open::that(url);
                                            }),
                                        },
                                        cx,
                                    );
                                })
                                .child(trigger_bounds_tracker())
                                .child(fluent_icon("credit-card", 13.0, t.text_primary))
                                .child("Support The Project")
                        })
                        .child({
                            let st = app.state.clone();
                            fluent_btn(t, false)
                                .id("abt-contrib")
                                .on_click(move |_, _, cx| {
                                    RepoActivityWindow::open(st.clone(), cx);
                                })
                                .child("Contributors & Commits")
                        }),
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
        .when(upd.update_available, |d| {
            let version = upd.latest_version.as_deref().unwrap_or_default();
            let url = upd.release_url.clone();
            let busy = upd.checking || upd.installing || upd.downloading;
            let upgrade = upd.completed;
            let notes = if upd.release_notes.is_empty() {
                "See the release page for details.".to_owned()
            } else {
                upd.release_notes.clone()
            };
            d.child(group_box(t).flex().flex_col().gap(px(10.))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD)
                    .child(format!("What’s new in v{version}")))
                .child(div().relative().child(
                    div().id("release-notes").max_h(px(210.)).pr(px(14.))
                        .overflow_y_scroll().track_scroll(&app.release_scroll)
                        .text_xs().text_color(t.text_secondary).child(notes))
                    .child(fluent_v_scrollbar(t, &app.release_scroll)))
                .when(upgrade, |d| d.when_some(blocker, |d, msg| d.child(
                    div().text_xs().text_color(t.warning).child(msg))))
                .child(div().flex().items_center().gap(px(8.))
                    .when(upd.download_url.is_some(), |d| d.child(
                        guarded_btn(t,"upd-dl-now",true,ActionGuard::check(
                            !busy && (!upgrade || blocker.is_none()),
                            if upgrade {"Run setup and restart Speech Translate"} else {"Download and verify the installer"},
                            blocker.unwrap_or("Update in progress")),
                            cx.listener(move |this,_,_,cx| {
                                this.run_update(upgrade);
                                cx.notify();
                            }))
                        .debug_selector(move || if upgrade { "upgrade-now".into() } else { "download-update".into() })
                        .child(if upd.installing {"Starting setup…"} else if upgrade {"Upgrade now"} else if upd.downloading {"Downloading…"} else {"Download update"})))
                    .child(fluent_btn(t,upd.download_url.is_none()).id("upd-open-rel")
                        .on_click(move |_,_,cx| cx.open_url(&url))
                        .child("Open release page"))))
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
                                .gap(px(8.0))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(div().w(px(195.0)).child("Project / Library"))
                                .child(div().w(px(135.0)).child("Role / Version"))
                                .child(div().flex_1().child("URL")),
                        )
                        .child(lib_rows),
                ),
        ),
    )
    .child(fluent_v_scrollbar(t, &app.about_scroll_handle))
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
                .child(
                    div()
                        .w(px(130.0))
                        .flex_shrink_0()
                        .text_color(t.text_muted)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_color(t.text_primary)
                        .child(value),
                ),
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
