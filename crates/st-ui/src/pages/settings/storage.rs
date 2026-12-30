use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::path::Path;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// STORAGE (Image #15): Multi-Color Segmented Breakdown Bar + Cleanup Rows
// ---------------------------------------------------------------------------
#[derive(Default)]
pub(crate) struct StorageChart {
    paths: Vec<std::path::PathBuf>,
    totals: Arc<parking_lot::Mutex<Option<[u64; 7]>>>,
    refreshed: Option<std::time::Instant>,
    hovered: Option<usize>,
}

fn storage_graph(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    values: [u64; 7],
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let names = [
        "Models", "Exports", "Logs", "Cache", "Config", "Runtimes", "Filters",
    ];
    let colors = [
        t.accent,
        t.success,
        rgb(0xb983e8),
        t.warning,
        rgb(0x8b99ad),
        rgb(0x617bea),
        rgb(0xd86093),
    ];
    let total = values.iter().sum::<u64>();
    let hover = app.storage_chart.hovered;
    let mut bar = div()
        .w_full()
        .h(px(22.))
        .flex()
        .rounded(px(5.))
        .overflow_hidden()
        .bg(t.bg_input);
    let mut legend = div().flex().flex_wrap().gap(px(6.));
    let mut start = 0.;
    for (i, bytes) in values.iter().enumerate() {
        let fraction = *bytes as f32 / total.max(1) as f32;
        let on = hover == Some(i);
        let handler = move |app: &mut SpeechTranslateApp,
                            over: &bool,
                            _: &mut Window,
                            cx: &mut Context<SpeechTranslateApp>| {
            if *over || app.storage_chart.hovered == Some(i) {
                app.storage_chart.hovered = over.then_some(i);
                cx.notify();
            }
        };
        if *bytes > 0 {
            bar = bar.child(
                div()
                    .id(("storage-part", i))
                    .debug_selector(move || format!("storage-part-{i}"))
                    .w(relative(fraction))
                    .h_full()
                    .bg(colors[i])
                    .when(hover.is_some() && !on, |d| d.opacity(0.5))
                    .when(on, |d| d.border_2().border_color(t.text_primary))
                    .on_hover(cx.listener(handler)),
            );
        }
        legend = legend.child(
            div()
                .id(("usage-label", i))
                .debug_selector(move || format!("usage-label-{i}"))
                .flex()
                .items_center()
                .gap(px(5.))
                .px(px(7.))
                .py(px(5.))
                .rounded(px(4.))
                .when(on, |d| d.bg(t.bg_control_hover))
                .on_hover(cx.listener(handler))
                .child(div().size(px(9.)).rounded(px(2.)).bg(colors[i]))
                .child(names[i])
                .child(div().text_color(t.text_secondary).child(fmt_bytes(*bytes))),
        );
        if on {
            start = values[..i].iter().sum::<u64>() as f32 / total.max(1) as f32 + fraction / 2.;
        }
    }
    let detail = if let Some(i) = hover {
        format!(
            "{}   ·   {}   ·   {:.2}%   ·   {} bytes",
            names[i],
            fmt_bytes(values[i]),
            values[i] as f64 * 100. / total.max(1) as f64,
            values[i]
        )
    } else if app.storage_chart.totals.lock().is_none() {
        "Calculating storage usage…".into()
    } else {
        let (largest, bytes) = values
            .iter()
            .enumerate()
            .max_by_key(|(_, v)| *v)
            .unwrap_or((0, &0));
        if total == 0 {
            "Total 0 bytes".into()
        } else {
            format!(
                "Total {}   ·   Largest category   {}   ·   {} ({:.1}%)",
                fmt_bytes(total),
                names[largest],
                fmt_bytes(*bytes),
                *bytes as f64 * 100. / total as f64
            )
        }
    };
    div()
        .flex()
        .flex_col()
        .text_xs()
        .gap(px(5.))
        .child(bar)
        .child(div().h(px(6.)).relative().when(hover.is_some(), |d| {
            d.child(
                div()
                    .absolute()
                    .left(relative(start))
                    .w(px(2.))
                    .h_full()
                    .bg(t.text_primary),
            )
        }))
        .child(
            div()
                .when(hover.is_some(), |d| {
                    d.debug_selector(|| "storage-selection".into())
                })
                .text_color(if hover.is_some() {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .child(detail),
        )
        .child(legend)
}

pub(super) fn render_storage(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (paths, cfg) = {
        let s = app.state.lock();
        (s.paths.clone(), s.config.clone())
    };
    let dirs = [
        paths.models_dir.clone(),
        paths.exports_dir.clone(),
        paths.logs_dir.clone(),
        paths.cache_dir.clone(),
        paths.config_dir.clone(),
        paths.runtimes_dir.clone(),
        paths.hallucinations_dir.clone(),
    ];
    let cache = &mut app.storage_chart;
    if cache.paths != dirs
        || cache
            .refreshed
            .is_none_or(|time| time.elapsed().as_secs() > 30 && cache.totals.lock().is_some())
    {
        cache.paths = dirs.to_vec();
        cache.refreshed = Some(std::time::Instant::now());
        cache.totals = Default::default();
        let totals = cache.totals.clone();
        let state = app.state.clone();
        std::thread::spawn(move || {
            let measured = dirs.map(|p| dir_size(&p));
            *totals.lock() = Some(measured);
            state.lock().notify_ui();
        });
    }
    let values = cache.totals.lock().unwrap_or_default();
    let [
        models_bytes,
        exports_bytes,
        logs_bytes,
        cache_bytes,
        config_bytes,
        rt_bytes,
        h_bytes,
    ] = values;
    let total = values.iter().sum::<u64>();
    let graph = storage_graph(app, t, values, cx);

    let base_dir = paths.base_dir.clone();
    let is_custom_dir = |val: &str| !val.trim().is_empty() && val != "auto";

    let build_row = |slot: &'static str,
                     title: &'static str,
                     dir_path: std::path::PathBuf,
                     bytes: u64,
                     is_override: bool,
                     cx: &mut Context<SpeechTranslateApp>| {
        let open_path = dir_path.clone();
        let sub = if is_override {
            format!("{}  (Custom path)", dir_path.display())
        } else {
            format!("{}  (Follows base dir)", dir_path.display())
        };
        setting_card(
            t,
            "folder",
            title,
            sub,
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().text_xs().text_color(t.text_secondary).pr(px(4.0)).child(fmt_bytes(bytes)))
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("st-chg-{slot}")),
                        false,
                        ActionGuard::ready(format!("Choose a custom folder for {title}")),
                        cx.listener(move |this, _, _, _| {
                            let st = this.state.clone();
                            let t_dlg = format!("Choose {title} Directory");
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title(t_dlg)
                                    .pick_folder()
                                {
                                    let mut s = st.lock();
                                    s.set_dir_override(slot, Some(dir));
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Updated {title} directory."),
                                    );
                                    s.notify_ui();
                                }
                            });
                        }),
                    )
                    .h(px(26.0))
                    .px(px(8.0))
                    .child("Change..."),
                )
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("st-rst-{slot}")),
                        false,
                        ActionGuard::check(
                            is_override,
                            format!("Reset {title} back to default under base dir"),
                            format!("{title} already follows the base directory"),
                        ),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().request_confirm(
                                format!("Reset {title} Path?"),
                                format!("Reset {title} back to the default subdirectory under your base storage location? Existing files on disk will not be deleted."),
                                "Reset Path",
                                false,
                                move |s| {
                                    s.set_dir_override(slot, None);
                                    s.set_notice(
                                        InfoSeverity::Info,
                                        format!("Reset {title} back to base directory default."),
                                    );
                                },
                            );
                            cx.notify();
                        }),
                    )
                    .h(px(26.0))
                    .px(px(8.0))
                    .child("Reset"),
                )
                .child(
                    fluent_btn(t, false)
                        .id(SharedString::from(format!("st-open-{slot}")))
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(move |_, _, _| {
                            let _ = std::fs::create_dir_all(&open_path);
                            let _ = open::that(&open_path);
                        })
                        .child("Open"),
                ),
        )
    };

    let c_dir = paths.config_dir.clone();

    div()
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
                        .items_center()
                        .justify_between()
                        .child(
                            div().locate(app,t,"storage-cache")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(format!("Storage Usage  ·  {} total", fmt_bytes(total))),
                        )
                        .child(
                            fluent_btn(t, true)
                                .id("st-clean-caches")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.storage_chart.refreshed=None;
                                    let (logs_dir, cache_dir) = {
                                        let s = this.state.lock();
                                        (s.paths.logs_dir.clone(), s.paths.cache_dir.clone())
                                    };
                                    let _ = std::fs::remove_dir_all(&logs_dir);
                                    let _ = std::fs::create_dir_all(&logs_dir);
                                    let _ = std::fs::remove_dir_all(&cache_dir);
                                    let _ = std::fs::create_dir_all(&cache_dir);
                                    this.state.lock().set_notice(InfoSeverity::Success, "Cleaned safe log & temp caches.");
                                    cx.notify();
                                }))
                                .child("Clean Safe Caches"),
                        ),
                )
                .child(graph),
        )
        .child(setting_card(
            t,
            "storage",
            "App Base Data Directory",
            format!(
                "{} · Sub-folders follow this base directory unless overridden below",
                base_dir.display()
            ),
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    guarded_btn(
                        t,
                        "st-change-base",
                        true,
                        ActionGuard::ready("Choose a new base directory for SQLite DB, runtimes, models, hallucinations, exports, cache, and logs"),
                        cx.listener(|this, _, _, _| {
                            let st = this.state.clone();
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title("Choose Speech Translate Base Data Directory")
                                    .pick_folder()
                                {
                                    let mut s = st.lock();
                                    if let Err(e) = s.relocate_base_dir(dir) {
                                        s.set_notice(
                                            InfoSeverity::Error,
                                            format!("Failed to switch base dir: {e}"),
                                        );
                                    }
                                    s.notify_ui();
                                }
                            });
                        }),
                    )
                    .h(px(26.0))
                    .child("Change Base Dir..."),
                )
                .child(
                    fluent_btn(t, false)
                        .id("st-open-base")
                        .h(px(26.0))
                        .on_click(cx.listener(move |_, _, _, _| {
                            let _ = open::that(&base_dir);
                        }))
                        .child("Open"),
                ),
        ))
        .child(build_row("runtimes", "Managed Runtimes", paths.runtimes_dir.clone(), rt_bytes, is_custom_dir(&cfg.runtimes_dir), cx))
        .child(build_row("models", "AI Models & Weights", paths.models_dir.clone(), models_bytes, is_custom_dir(&cfg.models_dir), cx))
        .child(build_row("hallucinations", "Hallucination Packs", paths.hallucinations_dir.clone(), h_bytes, is_custom_dir(&cfg.hallucinations_dir), cx))
        .child(build_row("exports", "Subtitle & Audio Exports", paths.exports_dir.clone(), exports_bytes, is_custom_dir(&cfg.exports_dir), cx))
        .child(build_row("cache", "App & TTS Cache", paths.cache_dir.clone(), cache_bytes, is_custom_dir(&cfg.cache_dir), cx))
        .child(build_row("logs", "Application Logs", paths.logs_dir.clone(), logs_bytes, is_custom_dir(&cfg.logs_dir), cx))
        .child(storage_row(t, "Config & Profiles", c_dir.display().to_string(), fmt_bytes(config_bytes), "st-open-c", cx.listener(move |_, _, _, _| { let _ = open::that(&c_dir); })))
}

fn storage_row(
    t: FluentTheme,
    title: &str,
    path: String,
    size_str: String,
    id: &'static str,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    setting_card(
        t,
        "folder",
        title.to_string(),
        path,
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().text_xs().text_color(t.text_secondary).child(size_str))
            .child(
                fluent_btn(t, false)
                    .id(id)
                    .h(px(26.0))
                    .on_click(on_open)
                    .child("Open"),
            ),
    )
}

fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut sum = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|ty| !ty.is_symlink()) {
                sum += dir_size(&e.path());
            }
        }
    }
    sum
}

pub(super) fn fmt_bytes(b: u64) -> String {
    if b >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", b as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else if b >= 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}
