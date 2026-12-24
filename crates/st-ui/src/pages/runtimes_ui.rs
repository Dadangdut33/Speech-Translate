use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::RuntimeResolutionMode;
use st_models::speech_build::BuildDevice;

#[derive(Clone, Copy)]
pub enum RuntimeDialog {
    Build(RuntimePackId, BuildDevice),
    Import(RuntimePackId),
}

fn devices(app: &SpeechTranslateApp, pack: RuntimePackId) -> Vec<BuildDevice> {
    let nvidia = app
        .state
        .lock()
        .telemetry_snapshot
        .gpus
        .iter()
        .any(|g| g.accelerator == st_models::RuntimeAccelerator::Cuda);
    BuildDevice::options(pack, nvidia)
}

fn speech_pack(pack: RuntimePackId) -> bool {
    matches!(pack, RuntimePackId::Speech(_))
}
use st_models::{
    RuntimeInstallEvent, RuntimeInstallPhase, RuntimeInstallProgress, RuntimePackId,
    RuntimePackState, import_runtime_folder, pack_dir, uninstall_runtime_pack, verify_runtime_pack,
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn install_progress_card(t: FluentTheme, name: &str, progress: &RuntimeInstallProgress) -> Div {
    let phase = match progress.phase {
        RuntimeInstallPhase::Preparing => "Preparing",
        RuntimeInstallPhase::Downloading => "Downloading",
        RuntimeInstallPhase::Extracting => "Extracting",
        RuntimeInstallPhase::Verifying => "Verifying",
    };
    let pct = progress.fraction();
    let measured = matches!(
        progress.phase,
        RuntimeInstallPhase::Downloading | RuntimeInstallPhase::Extracting
    );
    let pill = if measured && progress.total_bytes.is_some_and(|n| n > 0) {
        format!("{}%", (pct * 100.0).floor() as u32)
    } else {
        "Working…".into()
    };
    let detail = if measured {
        let total = progress
            .total_bytes
            .map(|n| format!(" / {}", fmt_size_mb(n)))
            .unwrap_or_default();
        let eta = progress
            .eta_secs
            .filter(|s| *s > 0)
            .map(|s| format!(" · ETA {s}s"))
            .unwrap_or_default();
        format!(
            "{}{total} · {}/s · {}s elapsed{eta} · {}",
            fmt_size_mb(progress.processed_bytes),
            fmt_size_mb(progress.speed_bps),
            progress.elapsed_secs,
            progress.filename
        )
    } else {
        progress.filename.clone()
    };
    let pack_id = progress.pack_id.clone();
    fluent_download_progress_card(t, format!("{phase} {name}"), pill, detail, pct, false)
        .debug_selector(move || format!("runtime-{phase}-{pack_id}"))
}

fn fmt_size_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else if bytes > 0 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        "0 B".into()
    }
}

/// Splits a console entry like `"[13:25:38] ERROR: ..."` into `(timestamp, body)`.
fn split_log_timestamp(line: &str) -> (Option<&str>, &str) {
    if line.starts_with('[') {
        if let Some(end) = line.find("] ") {
            return (Some(&line[..=end]), &line[end + 2..]);
        }
    }
    (None, line)
}

fn log_body_color(t: FluentTheme, body: &str) -> Rgba {
    let low = body.to_lowercase();
    if low.starts_with("error") || low.contains("failed") {
        t.danger
    } else if low.starts_with("installed")
        || low.starts_with("imported")
        || low.contains("verified ready")
    {
        t.success
    } else if low.starts_with("selected")
        || low.starts_with("downloaded")
        || low.starts_with("starting install")
    {
        t.accent
    } else if low.contains("cancelled") {
        t.warning
    } else {
        t.text_secondary
    }
}

/// Shared Runtime Directory & Resolution Mode card (mirrors Screen Translate's external runtime manager).
pub fn render_runtime_directory_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    id_prefix: &'static str,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (runtimes_dir, raw_override, mode) = {
        let s = app.state.lock();
        (
            s.paths.runtimes_dir.clone(),
            s.config.runtimes_dir.clone(),
            s.config.runtime_resolution_mode,
        )
    };
    let is_custom = !raw_override.trim().is_empty() && raw_override != "auto";
    let rt_open = runtimes_dir.clone();
    let rt_init = runtimes_dir.clone();

    let reset_guard = ActionGuard::check(
        is_custom,
        "Reset Runtimes folder back to {base_dir}/runtimes",
        "Already using the default {base_dir}/runtimes directory",
    );

    group_box(t)
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("folder", 13.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Managed Runtimes Directory"),
                                )
                                .child(badge(
                                    if is_custom { rgba(0x22d3ee1f) } else { t.bg_control },
                                    if is_custom { t.accent } else { t.text_muted },
                                    if is_custom { "Custom" } else { "Default" },
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(runtimes_dir.display().to_string()),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            guarded_btn(
                                t,
                                SharedString::from(format!("{id_prefix}-rt-pick")),
                                false,
                                ActionGuard::ready("Choose a folder for separate model runtime packs"),
                                cx.listener(move |this, _, _, cx| {
                                    let st = this.state.clone();
                                    let initial = rt_init.clone();
                                    std::thread::spawn(move || {
                                        let picked = rfd::FileDialog::new()
                                            .set_title("Select Managed Runtimes Directory")
                                            .set_directory(&initial)
                                            .pick_folder();
                                        if let Some(dir) = picked {
                                            let mut s = st.lock();
                                            s.set_dir_override("runtimes", Some(dir.clone()));
                                            s.push_runtime_log(format!(
                                                "Runtimes directory changed to {}",
                                                dir.display()
                                            ));
                                            s.set_notice(
                                                InfoSeverity::Success,
                                                format!("Runtimes directory set to {}", dir.display()),
                                            );
                                        }
                                    });
                                    cx.notify();
                                }),
                            )
                            .h(px(26.0))
                            .px(px(10.0))
                            .child("Change Folder..."),
                        )
                        .child(
                            guarded_btn(
                                t,
                                SharedString::from(format!("{id_prefix}-rt-reset")),
                                false,
                                reset_guard,
                                cx.listener(|this, _, _, cx| {
                                    this.state.lock().request_confirm(
                                        "Reset Runtimes Directory?",
                                        "Reset the managed runtimes folder back to the default subdirectory under your base storage location?",
                                        "Reset Directory",
                                        false,
                                        |s| {
                                            s.set_dir_override("runtimes", None);
                                            let p = s.paths.runtimes_dir.clone();
                                            s.push_runtime_log(format!(
                                                "Reset runtimes directory to default {}",
                                                p.display()
                                            ));
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                format!("Runtimes directory reset to {}", p.display()),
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
                            guarded_icon_btn(
                                t,
                                SharedString::from(format!("{id_prefix}-rt-open")),
                                "folder",
                                false,
                                ActionGuard::ready("Open the managed runtimes directory"),
                                move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&rt_open);
                                    let _ = open::that(&rt_open);
                                },
                            )
                            .w(px(26.0))
                            .h(px(26.0)),
                        ),
                ),
        )
        .child(fluent_divider(t))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_primary)
                                .child("Runtime Resolution Mode"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(mode.description()),
                        ),
                )
                .child(
                    combo_trigger(t, mode.label(), false)
                        .id(SharedString::from(format!("{id_prefix}-rt-mode")))
                        .w(px(220.0))
                        .h(px(28.0))
                        .flex_shrink_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.runtime_resolution_mode;
                                let opts = [
                                    RuntimeResolutionMode::AppOnly,
                                    RuntimeResolutionMode::Auto,
                                    RuntimeResolutionMode::System,
                                ]
                                .into_iter()
                                .map(|m| DropdownOption::simple(m.as_str(), m.label(), m == cur))
                                .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            220.0,
                                        ),
                                        width: 220.0,
                                        max_height: 180.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            let next = RuntimeResolutionMode::from_str_id(&val);
                                            let mut s = st_cb.lock();
                                            s.set_runtime_resolution_mode(next);
                                            s.push_runtime_log(format!(
                                                "Runtime resolution mode set to {}",
                                                next.label()
                                            ));
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                ),
        )
}

/// Renders manageable external runtime packs as Windows 11 Fluent expandable cards
/// (`ExpandSettingCard` style): click any card to inspect status, version chooser, location,
/// prerequisites/unavailability guidance, check updates, repair, build, import, open folder,
/// or uninstall. Compute device selection lives on each engine profile (not here).
pub fn render_runtime_packs_section(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    backend_filter: Option<&str>,
    id_prefix: &'static str,
    show_dir_card: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    if backend_filter == Some("kyutai") {
        let mut out = div().w_full().flex().flex_col().gap(px(10.0));
        out = out.child(kyutai_card(app, t, cx));
        if show_dir_card {
            out = out.child(render_runtime_directory_card(app, t, id_prefix, cx));
        }
        return out;
    }
    let (
        packs,
        installs,
        rt_dir,
        logs,
        console_open,
        auto_scroll,
        system_only,
        expanded_set,
        selected_card_id,
    ) = {
        let mut s = app.state.lock();
        let filtered: Vec<_> = s
            .runtime_packs
            .iter()
            .filter(|p| {
                backend_filter
                    .is_none_or(|b| p.backend == b || (b == "sherpa" && p.backend == "onnx"))
            })
            .filter(|p| p.id != "qwen-asr" || p.has_official_prebuilt || p.installed)
            .cloned()
            .collect();
        let card_key = format!("{id_prefix}:{}", backend_filter.unwrap_or("all"));
        let stored = s.selected_runtime_cards.get(&card_key).cloned();
        let selected_id = stored
            .filter(|id| filtered.iter().any(|p| &p.id == id))
            .unwrap_or_else(|| {
                let def = filtered
                    .iter()
                    .find(|p| p.ready && backend_filter.is_none_or(|b| p.backend == b))
                    .or_else(|| {
                        filtered
                            .iter()
                            .find(|p| backend_filter.is_none_or(|b| p.backend == b))
                    })
                    .or_else(|| filtered.iter().find(|p| p.ready))
                    .or_else(|| filtered.first())
                    .map(|p| p.id.clone())
                    .unwrap_or_default();
                if !def.is_empty() {
                    s.selected_runtime_cards
                        .insert(card_key.clone(), def.clone());
                    s.expanded_runtime_packs.insert(def.clone());
                }
                def
            });
        (
            filtered,
            s.runtime_installs.clone(),
            s.paths.runtimes_dir.clone(),
            s.runtime_logs.iter().cloned().collect::<Vec<_>>(),
            s.runtime_console_open,
            s.runtime_log_autoscroll,
            s.config.runtime_resolution_mode == RuntimeResolutionMode::System,
            s.expanded_runtime_packs.clone(),
            selected_id,
        )
    };

    if auto_scroll && console_open && logs.len() != app.runtime_log_last_len {
        app.runtime_log_scroll_handle.scroll_to_bottom();
    }
    app.runtime_log_last_len = logs.len();

    let ready_count = packs.iter().filter(|p| p.ready).count();
    let total_count = packs.len();
    let total_disk_bytes: u64 = packs.iter().map(|p| p.size_bytes).sum();
    let summary_text = if total_disk_bytes > 0 {
        format!(
            "{ready_count}/{total_count} ready · {}",
            fmt_size_mb(total_disk_bytes)
        )
    } else {
        format!("{ready_count}/{total_count} ready")
    };

    let heading = match backend_filter {
        Some("whisper") => "whisper.cpp Runtimes",
        Some("sherpa") => "Sherpa ONNX & Shared Runtimes",
        Some("onnx") => "ONNX Runtime",
        Some("pocket-tts") => "Pocket TTS Runtime",
        Some("qwen") => "Qwen3-ASR Runtime",
        Some("trit") => "Trit Runtime",
        _ => "Runtime Packs",
    };

    let mut out = div().w_full().flex().flex_col().gap(px(8.0)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .flex_wrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w(px(0.0))
                    .flex_wrap()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child(heading),
                    )
                    .child(badge(
                        if ready_count > 0 {
                            t.success_bg
                        } else {
                            t.bg_control
                        },
                        if ready_count > 0 {
                            t.success
                        } else {
                            t.text_secondary
                        },
                        summary_text,
                    )),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        fluent_btn(t, console_open)
                            .id(SharedString::from(format!("{id_prefix}-rt-log-toggle")))
                            .h(px(26.0))
                            .px(px(9.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.runtime_console_open = !s.runtime_console_open;
                                cx.notify();
                            }))
                            .child(format!("Setup Log ({})", logs.len())),
                    )
                    .child(
                        guarded_btn(
                            t,
                            SharedString::from(format!("{id_prefix}-rt-verify-all")),
                            false,
                            ActionGuard::ready("Rescan all managed runtime pack markers and files"),
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.refresh_runtime_packs();
                                let ready_cnt = s.runtime_packs.iter().filter(|p| p.ready).count();
                                let total_cnt = s.runtime_packs.len();
                                s.push_runtime_log(format!(
                                    "Rescanned runtimes: {ready_cnt}/{total_cnt} pack(s) ready."
                                ));
                                s.set_notice(
                                    InfoSeverity::Info,
                                    format!(
                                        "Verified runtime packs: {ready_cnt}/{total_cnt} ready."
                                    ),
                                );
                                cx.notify();
                            }),
                        )
                        .h(px(26.0))
                        .px(px(9.0))
                        .child("Rescan"),
                    ),
            ),
    );

    let kv_row =
        |label: &'static str, value: String, value_col: Rgba, trail: Option<AnyElement>| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .w(px(116.0))
                        .flex_shrink_0()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(11.0))
                        .text_color(value_col)
                        .truncate()
                        .child(value),
                )
                .when_some(trail, |d, el| d.child(el))
        };

    if packs.is_empty() {
        out = out.child(
            group_box(t)
                .w_full()
                .text_xs()
                .text_color(t.text_muted)
                .child("No runtime packs are available for this engine on this platform."),
        );
    } else if let Some(sel_pack) = packs
        .iter()
        .find(|p| p.id == selected_card_id)
        .or_else(|| packs.first())
    {
        let card_opts: Vec<DropdownOption> = packs
            .iter()
            .map(|p| {
                let sub_status = match &p.state {
                    RuntimePackState::Installed {
                        version,
                        marker_verified,
                        ..
                    } => {
                        if *marker_verified {
                            format!("Installed · {version}")
                        } else {
                            "Detected".into()
                        }
                    }
                    RuntimePackState::SystemDetected { .. } => "System PATH".into(),
                    RuntimePackState::Embedded => "Built-in".into(),
                    RuntimePackState::MissingFiles { .. } => "Missing files".into(),
                    RuntimePackState::NotInstalled => {
                        let guided = RuntimePackId::from_str_id(&p.id)
                            .and_then(|id| id.unavailable_guidance())
                            .is_some();
                        if guided {
                            "Manual setup".into()
                        } else if p.approx_size_mb > 0 {
                            format!("Not installed (~{} MB)", p.approx_size_mb)
                        } else {
                            "Not installed".into()
                        }
                    }
                };
                DropdownOption::with_sub(
                    p.id.clone(),
                    format!("{} · {}", p.name, p.device_label),
                    sub_status,
                    p.id == sel_pack.id,
                )
            })
            .collect();
        let sel_label = format!("{} · {}", sel_pack.name, sel_pack.device_label);
        let (sel_bg, sel_fg, sel_badge) = if sel_pack.ready {
            (t.success_bg, t.success, "Ready")
        } else if matches!(sel_pack.state, RuntimePackState::MissingFiles { .. }) {
            (rgba(0xf59e0b24), t.warning, "Missing files")
        } else if RuntimePackId::from_str_id(&sel_pack.id)
            .and_then(|id| id.unavailable_guidance())
            .is_some()
        {
            (rgba(0xf59e0b1a), t.warning, "Manual setup")
        } else {
            (t.bg_control, t.text_muted, "Not installed")
        };
        let prefix_cb = format!("{id_prefix}:{}", backend_filter.unwrap_or("all"));
        let opts_cb = card_opts.clone();
        out = out.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .flex_shrink_0()
                        .child("Selected runtime:"),
                )
                .child(
                    combo_trigger(t, sel_label, false)
                        .id(SharedString::from(format!("{id_prefix}-card-select")))
                        .debug_selector(move || format!("runtime-card-selector-{id_prefix}"))
                        .w(px(300.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                let prefix_cb = prefix_cb.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            340.0,
                                        ),
                                        width: 340.0,
                                        max_height: 300.0,
                                        searchable: opts_cb.len() > 5,
                                        options: opts_cb.clone(),
                                        on_select: Arc::new(move |val| {
                                            let mut s = st_cb.lock();
                                            s.selected_runtime_cards
                                                .insert(prefix_cb.clone(), val.clone());
                                            s.expanded_runtime_packs.insert(val);
                                            s.notify_ui();
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(badge(sel_bg, sel_fg, sel_badge))
                .when(packs.len() > 1, |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(format!("{} options", packs.len())),
                    )
                }),
        );
    }

    for pack in packs.into_iter().filter(|p| p.id == selected_card_id) {
        let Some(pack_enum) = RuntimePackId::from_str_id(&pack.id) else {
            continue;
        };
        let speech = matches!(pack_enum, RuntimePackId::Speech(_));
        let build_device = devices(app, pack_enum).first().copied();
        let blocked = system_only
            && (speech || pack.backend == "sherpa" || pack_enum == RuntimePackId::PocketTts);
        let pid_str = pack.id.clone();
        let active_prog = installs.get(&pack.id).cloned();
        let is_installing = active_prog.is_some();
        let is_missing_files = matches!(pack.state, RuntimePackState::MissingFiles { .. });
        let is_expanded = expanded_set.contains(&pid_str) || is_missing_files;
        let guidance = pack_enum.unavailable_guidance();
        let prereq = pack_enum.prerequisite_note();

        let (dot_col, status_bg, status_fg, status_lbl, status_detail): (
            Rgba,
            Rgba,
            Rgba,
            String,
            String,
        ) = match &pack.state {
            RuntimePackState::Installed {
                version,
                size_bytes,
                marker_verified,
                ..
            } => (
                t.success,
                t.success_bg,
                t.success,
                if *marker_verified {
                    format!("Installed · {version}")
                } else {
                    "Detected".into()
                },
                if *marker_verified {
                    format!(
                        "Installed & verified (st-runtime.json present) · {}",
                        fmt_size_mb(*size_bytes)
                    )
                } else {
                    format!(
                        "Binary detected without marker metadata · {}",
                        fmt_size_mb(*size_bytes)
                    )
                },
            ),
            RuntimePackState::SystemDetected { path, .. } => (
                t.accent,
                rgba(0x22d3ee1f),
                t.accent,
                "System PATH".into(),
                format!("Detected outside the managed folder at {path}"),
            ),
            RuntimePackState::Embedded => (
                t.success,
                t.success_bg,
                t.success,
                "Built-in".into(),
                "Compiled directly into this Speech Translate binary.".into(),
            ),
            RuntimePackState::MissingFiles { reason, .. } => (
                t.warning,
                rgba(0xf59e0b24),
                t.warning,
                "Missing files".into(),
                reason.clone(),
            ),
            RuntimePackState::NotInstalled => (
                if guidance.is_some() {
                    t.warning
                } else {
                    t.text_muted
                },
                if guidance.is_some() {
                    rgba(0xf59e0b1a)
                } else {
                    t.bg_control
                },
                if guidance.is_some() {
                    t.warning
                } else {
                    t.text_muted
                },
                if guidance.is_some() {
                    "Manual setup".into()
                } else if pack.approx_size_mb == 0 {
                    "Not installed".into()
                } else {
                    format!("Not installed (~{} MB)", pack.approx_size_mb)
                },
                if let Some((why, _)) = guidance {
                    why.to_string()
                } else if pack.approx_size_mb > 0 {
                    format!(
                        "Not installed yet. Official download is ~{} MB.",
                        pack.approx_size_mb
                    )
                } else {
                    "Not installed yet.".into()
                },
            ),
        };

        let can_uninstall = pack.state.is_uninstallable() && !is_installing;
        let installed = matches!(pack.state, RuntimePackState::Installed { .. });
        let can_install_direct = pack.has_official_prebuilt
            && !blocked
            && !is_installing
            && !matches!(pack.state, RuntimePackState::Embedded);
        let can_repair = (installed || is_missing_files) && can_install_direct;

        let uninstall_guard = ActionGuard::check(
            can_uninstall,
            "Remove this runtime pack folder and free disk space",
            if is_installing {
                "Wait for installation to finish or cancel it first"
            } else {
                "Not installed in the managed Runtimes directory"
            },
        );
        let install_guard = ActionGuard::check(
            can_install_direct,
            "Download the selected release for this OS and processor",
            if blocked {
                "Switch Runtime Resolution Mode to Auto or App only first"
            } else if let Some((why, _)) = guidance {
                why
            } else if is_installing {
                "Installation already in progress"
            } else {
                "Runtime is already built into this binary"
            },
        );
        let repair_guard = ActionGuard::check(
            can_repair,
            "Re-download and replace this runtime pack to fix missing or corrupted files",
            if blocked {
                "Switch Runtime Resolution Mode to Auto or App only first"
            } else if !pack.has_official_prebuilt {
                "Manual setup pack — use Build… or Import… to repair"
            } else if is_installing {
                "Wait for the current operation to finish"
            } else {
                "Install this runtime pack first before repairing"
            },
        );
        let import_guard = ActionGuard::check(
            !blocked && !is_installing && !matches!(pack.state, RuntimePackState::Embedded),
            if speech {
                "Import an HTTPS archive, local ZIP, or executable"
            } else {
                "Import an HTTPS archive or an extracted folder"
            },
            if blocked {
                "Switch Runtime Resolution Mode to Auto or App only to import"
            } else if is_installing {
                "Installation already in progress"
            } else {
                "Runtime is already built into this binary"
            },
        );

        let rt_dir_install = rt_dir.clone();
        let rt_dir_repair = rt_dir.clone();
        let rt_dir_uninst = rt_dir.clone();
        let rt_dir_verify = rt_dir.clone();
        let pack_folder_open = pack_dir(&rt_dir, pack_enum);
        let pack_folder_open2 = pack_folder_open.clone();
        let pack_path_copy = pack.path.clone();
        let rel_url = pack.source_page_url.clone();
        let version = app.state.lock().runtime_versions.get(&pid_str).cloned();
        let pinned = version.is_some();
        let release_url = format!("https://github.com/{}/releases", pack_enum.release_repo());
        let artifact = pack
            .installed_source
            .as_deref()
            .filter(|url| {
                url.starts_with(&format!(
                    "https://github.com/{}/releases/download/",
                    pack_enum.release_repo()
                ))
            })
            .map(str::to_owned);
        let provider = if artifact.is_some() {
            "Installed archive"
        } else {
            "Releases"
        };
        let pid_toggle = pid_str.clone();
        let pid_cancel = pid_str.clone();
        let pack_name_uninst = pack.name.clone();
        let pack_name_verify = pack.name.clone();
        let pack_name_install = pack.name.clone();
        let pack_name_repair = pack.name.clone();
        let install_version = version.clone();
        let repair_version = version.clone().or_else(|| {
            pack.version
                .clone()
                .filter(|v| !matches!(v.as_str(), "untracked" | "system" | "embedded"))
        });
        let installed_ver_display = pack.version.clone().unwrap_or_else(|| "—".into());
        let size_display = if pack.size_bytes > 0 {
            fmt_size_mb(pack.size_bytes)
        } else if pack.approx_size_mb > 0 {
            format!("~{} MB (download)", pack.approx_size_mb)
        } else {
            "—".into()
        };
        let subtitle_line = guidance
            .map(|(why, _)| why.to_string())
            .unwrap_or_else(|| pack.description.clone());

        let source_link = |key: &str, label: String, url: String| {
            div()
                .id(SharedString::from(format!("{id_prefix}-{key}-{pid_str}")))
                .flex()
                .gap(px(4.0))
                .items_center()
                .text_size(px(11.0))
                .text_color(t.accent)
                .cursor_pointer()
                .hover(move |d| d.text_color(t.accent_hover))
                .child(fluent_icon("globe", 11.0, t.accent))
                .child(label)
                .on_click(move |_, _, _| {
                    let _ = open::that(&url);
                })
        };

        let mut card = group_box(t)
            .w_full()
            .min_w(px(0.0))
            .p(px(0.0))
            .overflow_hidden()
            .debug_selector(move || format!("runtime-card-{}", pack_enum.as_str()))
            .when(pack.ready, |d| {
                d.border_color(if t.is_dark {
                    rgba(0x22c55e3a)
                } else {
                    rgba(0x15803d40)
                })
            })
            .when(is_missing_files, |d| d.border_color(rgba(0xf59e0b66)))
            .flex()
            .flex_col();

        // Collapsed / header bar (click anywhere on left to toggle expand)
        let header = div()
            .px(px(13.0))
            .py(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .hover(move |d| d.bg(t.bg_control_hover.opacity(0.45)))
            .child(
                div()
                    .id(SharedString::from(format!("{id_prefix}-exp-{pid_str}")))
                    .debug_selector(move || format!("runtime-expand-{}", pack_enum.as_str()))
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        if !s.expanded_runtime_packs.remove(&pid_toggle) {
                            s.expanded_runtime_packs.insert(pid_toggle.clone());
                        }
                        cx.notify();
                    }))
                    .child(fluent_icon(
                        if is_expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        13.0,
                        t.text_secondary,
                    ))
                    .child(
                        div()
                            .w(px(8.0))
                            .h(px(8.0))
                            .flex_shrink_0()
                            .rounded(px(999.0))
                            .bg(dot_col),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(pack.name.clone()),
                                    )
                                    .child(badge(
                                        t.bg_control,
                                        t.text_secondary,
                                        pack.device_label.clone(),
                                    ))
                                    .child(badge(status_bg, status_fg, status_lbl)),
                            )
                            .when(!is_expanded, |d| {
                                d.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(if guidance.is_some() {
                                            t.warning
                                        } else {
                                            t.text_muted
                                        })
                                        .truncate()
                                        .child(subtitle_line),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when(is_installing, |d| {
                        d.child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("{id_prefix}-cncl-{pid_cancel}")))
                                .h(px(26.0))
                                .px(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let s = this.state.lock();
                                    if let Some(tok) = s.runtime_cancels.get(&pid_cancel) {
                                        tok.cancel();
                                    }
                                    cx.notify();
                                }))
                                .child("Cancel"),
                        )
                    })
                    .when(
                        pack.has_official_prebuilt && !is_installing && !is_expanded,
                        |d| {
                            let p_name = pack_name_install.clone();
                            let p_dir = rt_dir_install.clone();
                            let p_ver = install_version.clone();
                            let p_installed_ver = pack.version.clone();
                            d.child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("{id_prefix}-qinst-{pid_str}")),
                                    !installed,
                                    install_guard.clone(),
                                    cx.listener(move |this, _, _, cx| {
                                        trigger_runtime_install_or_update(
                                            this.state.clone(),
                                            pack_enum,
                                            p_name.clone(),
                                            p_dir.clone(),
                                            p_ver.clone(),
                                            p_installed_ver.clone(),
                                            installed,
                                            pinned,
                                            pack.approx_size_mb,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .debug_selector(move || {
                                    format!("runtime-install-{}", pack_enum.as_str())
                                })
                                .h(px(26.0))
                                .px(px(10.0))
                                .child(if pinned {
                                    "Install version"
                                } else if installed {
                                    "Update check"
                                } else {
                                    "Install"
                                }),
                            )
                        },
                    )
                    .when(
                        !pack.has_official_prebuilt
                            && !is_installing
                            && !is_expanded
                            && !matches!(pack.state, RuntimePackState::Embedded),
                        |d| {
                            d.child(
                                fluent_btn(t, false)
                                    .id(SharedString::from(format!("{id_prefix}-qwhy-{pid_str}")))
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .on_click(cx.listener({
                                        let id_open = pid_str.clone();
                                        move |this, _, _, cx| {
                                            this.state
                                                .lock()
                                                .expanded_runtime_packs
                                                .insert(id_open.clone());
                                            cx.notify();
                                        }
                                    }))
                                    .child(fluent_icon("info", 12.0, t.warning))
                                    .child("Details"),
                            )
                        },
                    ),
            );

        card = card.child(header);

        if let Some(prog) = active_prog {
            card = card.child(
                div()
                    .px(px(13.0))
                    .pb(px(10.0))
                    .child(install_progress_card(t, &pack.name, &prog)),
            );
        }

        if is_expanded {
            let body_bg = if t.is_dark {
                rgba(0x00000028)
            } else {
                rgba(0x00000008)
            };
            let mut details = div()
                .px(px(14.0))
                .py(px(12.0))
                .bg(body_bg)
                .border_t_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(10.0));

            if let Some((why, next_step)) = guidance {
                details = details.child(
                    div()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(rgba(0xf59e0b16))
                        .border_1()
                        .border_color(rgba(0xf59e0b44))
                        .flex()
                        .items_start()
                        .gap(px(9.0))
                        .child(fluent_icon("info", 14.0, t.warning))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .text_size(px(11.0))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Why direct download is unavailable"),
                                )
                                .child(div().text_color(t.text_secondary).child(why))
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text_primary)
                                        .child(format!("What to do: {next_step}")),
                                ),
                        ),
                );
            } else if let Some(note) = prereq {
                details = details.child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .bg(if t.is_dark {
                            rgba(0x22d3ee10)
                        } else {
                            rgba(0x0078d40f)
                        })
                        .border_1()
                        .border_color(if t.is_dark {
                            rgba(0x22d3ee38)
                        } else {
                            rgba(0x0078d438)
                        })
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(fluent_icon("info", 13.0, t.accent))
                        .child(note),
                );
            }

            // Key-value details grid
            details = details.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(kv_row("Status", status_detail, t.text_primary, None))
                    .child(kv_row(
                        "Installed version",
                        installed_ver_display,
                        t.text_primary,
                        None,
                    ))
                    .child(kv_row("Size", size_display, t.text_secondary, None))
                    .child(kv_row(
                        "Location",
                        pack.path.clone(),
                        t.text_secondary,
                        Some(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    guarded_icon_btn(
                                        t,
                                        SharedString::from(format!("{id_prefix}-cpy-{pid_str}")),
                                        "copy",
                                        false,
                                        ActionGuard::ready("Copy install path to clipboard"),
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                pack_path_copy.clone(),
                                            ));
                                            this.state.lock().set_notice(
                                                InfoSeverity::Info,
                                                "Copied runtime path to clipboard.",
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .w(px(22.0))
                                    .h(px(22.0)),
                                )
                                .child(
                                    guarded_icon_btn(
                                        t,
                                        SharedString::from(format!("{id_prefix}-opn-{pid_str}")),
                                        "folder",
                                        false,
                                        ActionGuard::ready("Open pack directory"),
                                        move |_, _, _| {
                                            let _ = std::fs::create_dir_all(&pack_folder_open);
                                            let _ = open::that(&pack_folder_open);
                                        },
                                    )
                                    .w(px(22.0))
                                    .h(px(22.0)),
                                )
                                .into_any_element(),
                        ),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(116.0))
                                    .flex_shrink_0()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child("Source"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(14.0))
                                    .child(source_link(
                                        "source",
                                        pack_enum.upstream_repo().into(),
                                        rel_url,
                                    ))
                                    .child(source_link(
                                        "release",
                                        provider.into(),
                                        artifact.unwrap_or(release_url),
                                    )),
                            ),
                    ),
            );

            // Version chooser row (for directly downloadable packs)
            if pack.has_official_prebuilt
                && !blocked
                && !matches!(pack.state, RuntimePackState::Embedded)
            {
                details = details.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(
                            div()
                                .w(px(116.0))
                                .flex_shrink_0()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child("Download version"),
                        )
                        .child(
                            combo_trigger(
                                t,
                                version.unwrap_or_else(|| "Latest compatible release".into()),
                                false,
                            )
                            .id(SharedString::from(format!("{id_prefix}-version-{pid_str}")))
                            .w(px(230.0))
                            .h(px(28.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    choose_version(this, pack_enum, ev, win, cx);
                                }),
                            ),
                        )
                        .when(pinned, |d| {
                            d.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.accent)
                                    .child("Pinned version selected"),
                            )
                        }),
                );
            }

            // Action toolbar inside expanded card
            details = details.child(fluent_divider(t)).child(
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
                            .gap(px(6.0))
                            .flex_wrap()
                            .when(pack.has_official_prebuilt && !is_installing, |d| {
                                d.child(
                                    guarded_btn(
                                        t,
                                        SharedString::from(format!("{id_prefix}-inst-{pid_str}")),
                                        !installed || pinned,
                                        install_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            trigger_runtime_install_or_update(
                                                this.state.clone(),
                                                pack_enum,
                                                pack_name_install.clone(),
                                                rt_dir_install.clone(),
                                                install_version.clone(),
                                                pack.version.clone(),
                                                installed,
                                                pinned,
                                                pack.approx_size_mb,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .debug_selector(move || {
                                        format!("runtime-install-{}", pack_enum.as_str())
                                    })
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .child(if pinned {
                                        "Install version"
                                    } else if installed {
                                        "Check for update"
                                    } else {
                                        "Install"
                                    }),
                                )
                            })
                            .when(pack.has_official_prebuilt && (installed || is_missing_files), |d| {
                                d.child(
                                    guarded_btn(
                                        t,
                                        SharedString::from(format!("{id_prefix}-rep-{pid_str}")),
                                        is_missing_files,
                                        repair_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            let st = this.state.clone();
                                            let title = pack_name_repair.clone();
                                            let dir = rt_dir_repair.clone();
                                            let target_ver = repair_version.clone();
                                            let ver_lbl = target_ver
                                                .clone()
                                                .unwrap_or_else(|| "the latest compatible release".into());
                                            let weak = Arc::downgrade(&st);
                                            st.lock().request_confirm(
                                                format!("Repair {title}?"),
                                                format!(
                                                    "Re-download and replace {title} ({ver_lbl}) inside the managed runtimes folder? Models and other runtimes will be kept."
                                                ),
                                                "Repair",
                                                false,
                                                move |s| {
                                                    let Some(state) = weak.upgrade() else { return };
                                                    let dir = dir.clone();
                                                    let target_ver = target_ver.clone();
                                                    if let Some(ref v) = target_ver {
                                                        s.runtime_versions
                                                            .insert(pack_enum.as_str().into(), v.clone());
                                                    }
                                                    s.tokio_rt.spawn(async move {
                                                        spawn_runtime_install(
                                                            state,
                                                            pack_enum,
                                                            dir,
                                                            None,
                                                            None,
                                                        );
                                                    });
                                                },
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .debug_selector(move || {
                                        format!("runtime-repair-{}", pack_enum.as_str())
                                    })
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .child(fluent_icon("refresh", 11.0, t.text_primary))
                                    .child("Repair"),
                                )
                            })
                            .when_some(
                                build_device.filter(|_| {
                                    !is_installing
                                        && !blocked
                                        && !matches!(pack.state, RuntimePackState::Embedded)
                                }),
                                |d, device| {
                                    d.child(
                                        fluent_btn(t, !pack.installed && !pack.has_official_prebuilt)
                                            .id(SharedString::from(format!(
                                                "{id_prefix}-build-{pid_str}"
                                            )))
                                            .debug_selector(move || {
                                                format!("runtime-build-{}", pack_enum.as_str())
                                            })
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .child(if pack.installed {
                                                "Rebuild…"
                                            } else {
                                                "Build…"
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.runtime_dialog =
                                                    Some(RuntimeDialog::Build(pack_enum, device));
                                                this.settings_dialog_scroll = ScrollHandle::new();
                                                cx.notify();
                                            })),
                                    )
                                },
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("{id_prefix}-imp-{pid_str}")),
                                    false,
                                    import_guard,
                                    cx.listener(move |this, _, _, cx| {
                                        this.runtime_dialog =
                                            Some(RuntimeDialog::Import(pack_enum));
                                        this.settings_dialog_scroll = ScrollHandle::new();
                                        this.runtime_url_input
                                            .update(cx, |input, cx| input.set_value("", cx));
                                        cx.notify();
                                    }),
                                )
                                .h(px(26.0))
                                .px(px(10.0))
                                .child("Import…"),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("{id_prefix}-ver-{pid_str}")),
                                    false,
                                    ActionGuard::ready(
                                        "Verify marker JSON and executable/library files",
                                    ),
                                    cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        let info = verify_runtime_pack(
                                            pack_enum,
                                            &rt_dir_verify,
                                            s.config.runtime_resolution_mode,
                                            st_asr::WHISPER_CPP_ENABLED,
                                            st_asr::ONNX_ENABLED,
                                        );
                                        s.refresh_runtime_packs();
                                        let msg = if info.ready {
                                            format!("{pack_name_verify} verified ready.")
                                        } else {
                                            format!("{pack_name_verify} is not ready yet.")
                                        };
                                        s.push_runtime_log(msg.clone());
                                        s.set_notice(
                                            if info.ready {
                                                InfoSeverity::Success
                                            } else {
                                                InfoSeverity::Warning
                                            },
                                            msg,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .h(px(26.0))
                                .px(px(9.0))
                                .child(fluent_icon("check", 11.0, t.text_primary))
                                .child("Verify"),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("{id_prefix}-opn2-{pid_str}")),
                                    false,
                                    ActionGuard::ready("Open pack directory"),
                                    move |_, _, _| {
                                        let _ = std::fs::create_dir_all(&pack_folder_open2);
                                        let _ = open::that(&pack_folder_open2);
                                    },
                                )
                                .h(px(26.0))
                                .px(px(9.0))
                                .child(fluent_icon("folder", 11.0, t.text_primary))
                                .child("Open folder"),
                            ),
                    )
                    .child(
                        guarded_btn(
                            t,
                            SharedString::from(format!("{id_prefix}-del-{pid_str}")),
                            false,
                            uninstall_guard,
                            cx.listener(move |this, _, _, cx| {
                                let state = Arc::downgrade(&this.state);
                                let root = rt_dir_uninst.clone();
                                this.state.lock().request_confirm(
                                    format!("Uninstall {pack_name_uninst}?"),
                                    "Remove this runtime from the managed runtimes folder? Downloaded models and other runtimes will be kept.",
                                    "Uninstall",
                                    true,
                                    move |s| {
                                        let Some(state) = state.upgrade() else { return };
                                        let root = root.clone();
                                        s.tokio_rt.spawn_blocking(move || {
                                            let result = uninstall_runtime_pack(pack_enum, &root);
                                            let mut s = state.lock();
                                            match result {
                                                Ok(freed) => {
                                                    s.refresh_runtime_packs();
                                                    let msg = format!(
                                                        "Removed {} (freed {}).",
                                                        pack_enum.display_name(),
                                                        fmt_size_mb(freed)
                                                    );
                                                    s.push_runtime_log(msg.clone());
                                                    s.set_notice(InfoSeverity::Info, msg);
                                                }
                                                Err(err) => s.set_notice(InfoSeverity::Error, err),
                                            }
                                        });
                                    },
                                );
                                cx.notify();
                            }),
                        )
                        .h(px(26.0))
                        .px(px(9.0))
                        .child(fluent_icon("trash", 11.0, if can_uninstall { t.danger } else { t.text_muted }))
                        .child(
                            div()
                                .text_color(if can_uninstall { t.danger } else { t.text_muted })
                                .child("Uninstall"),
                        ),
                    ),
            );

            card = card.child(details);
        }

        out = out.child(card);
    }

    if show_dir_card {
        out = out.child(render_runtime_directory_card(app, t, id_prefix, cx));
    }

    if console_open {
        let all_logs_text = logs.join("\n");
        let copy_all_guard = ActionGuard::check(
            !logs.is_empty(),
            "Copy full setup log to clipboard",
            "Setup console is empty",
        );

        let term_bg = if t.is_dark {
            rgb(0x141414)
        } else {
            rgb(0xf6f6f6)
        };
        let mut log_rows = div()
            .id(SharedString::from(format!("{id_prefix}-rt-console-log")))
            .track_scroll(&app.runtime_log_scroll_handle)
            .w_full()
            .h(px(210.0))
            .overflow_y_scroll()
            .bg(term_bg)
            .px(px(10.0))
            .py(px(8.0))
            .pr(px(18.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .font_family("Consolas");

        if logs.is_empty() {
            log_rows = log_rows.child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child("No runtime setup activity yet."),
            );
        } else {
            for (li, line) in logs.iter().enumerate() {
                let (ts_opt, body) = split_log_timestamp(line);
                let body_col = log_body_color(t, body);
                let copy_line = line.clone();
                let body_owned = body.to_string();
                let ts_owned = ts_opt.map(ToString::to_string);

                let line_el = div()
                    .id(SharedString::from(format!("{id_prefix}-rt-ln-{li}")))
                    .w_full()
                    .min_w(px(0.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(3.0))
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(if t.is_dark {
                            rgba(0xffffff0c)
                        } else {
                            rgba(0x0000000a)
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_line.clone()));
                        this.state
                            .lock()
                            .set_notice(InfoSeverity::Info, "Copied log line to clipboard.");
                        cx.notify();
                    }))
                    .when_some(ts_owned, |d, ts| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(ts),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(11.0))
                            .text_color(body_col)
                            .child(body_owned),
                    );
                log_rows = log_rows.child(line_el);
            }
        }

        out = out.child(
            group_box(t)
                .w_full()
                .min_w(px(0.0))
                .p(px(0.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .bg(t.bg_card)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("terminal", 13.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Runtime Setup Console"),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child("Click any line to copy"),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    guarded_btn(
                                        t,
                                        SharedString::from(format!("{id_prefix}-rt-log-copy")),
                                        false,
                                        copy_all_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                all_logs_text.clone(),
                                            ));
                                            this.state.lock().set_notice(
                                                InfoSeverity::Success,
                                                "Copied runtime setup log to clipboard.",
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .child("Copy All"),
                                )
                                .child(
                                    fluent_btn(t, auto_scroll)
                                        .id(SharedString::from(format!("{id_prefix}-rt-log-auto")))
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.runtime_log_autoscroll = !s.runtime_log_autoscroll;
                                            let on = s.runtime_log_autoscroll;
                                            drop(s);
                                            if on {
                                                this.runtime_log_scroll_handle.scroll_to_bottom();
                                            }
                                            cx.notify();
                                        }))
                                        .child(if auto_scroll {
                                            "Auto-scroll: On"
                                        } else {
                                            "Auto-scroll: Off"
                                        }),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!("{id_prefix}-rt-log-clear")))
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().runtime_logs.clear();
                                            this.runtime_log_last_len = 0;
                                            cx.notify();
                                        }))
                                        .child("Clear"),
                                ),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(210.0))
                        .child(log_rows)
                        .child(fluent_v_scrollbar(t, &app.runtime_log_scroll_handle)),
                ),
        );
    }

    out
}

fn trigger_runtime_install_or_update(
    st: Arc<parking_lot::Mutex<crate::state::AppState>>,
    pack_enum: RuntimePackId,
    title: String,
    dir: PathBuf,
    install_version: Option<String>,
    installed_version: Option<String>,
    installed: bool,
    pinned: bool,
    approx_size_mb: u32,
) {
    let version = install_version.unwrap_or_else(|| "Latest".into());
    let (rt, proxy) = {
        let s = st.lock();
        (
            s.tokio_rt.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
        )
    };
    rt.spawn(async move {
        match has_runtime_files(&dir, pack_enum).await {
            Ok(false) => {
                let release = if pinned {
                    format!("version {version}")
                } else {
                    "the latest compatible release".into()
                };
                let size = if approx_size_mb > 0 {
                    format!(" Estimated download size is {approx_size_mb} MB.")
                } else {
                    String::new()
                };
                let state = Arc::downgrade(&st);
                st.lock().request_confirm(
                    format!("Install {title}?"),
                    format!(
                        "Download and install {release} in the managed runtimes folder?{size}"
                    ),
                    "Install",
                    false,
                    move |s| {
                        let Some(state) = state.upgrade() else {
                            return;
                        };
                        let dir = dir.clone();
                        s.tokio_rt.spawn(async move {
                            spawn_runtime_install(state, pack_enum, dir, None, None);
                        });
                    },
                );
                return;
            }
            Err(err) => {
                st.lock().set_notice(
                    InfoSeverity::Error,
                    format!("Cannot inspect the {title} folder. {err}"),
                );
                return;
            }
            Ok(true) => {}
        }
        let releases = if pinned {
            Vec::new()
        } else {
            match st_models::runtimes::runtime_versions(pack_enum, proxy).await {
                Ok(versions) => versions,
                Err(err) => {
                    st.lock().set_notice(
                        InfoSeverity::Warning,
                        format!("Could not check compatible runtime releases: {err}"),
                    );
                    return;
                }
            }
        };
        let latest = releases.first().map(|(tag, _)| tag.clone());
        if !pinned && latest.is_none() {
            st.lock()
                .set_notice(InfoSeverity::Warning, "No compatible release for this platform.");
            return;
        }
        if !pinned && installed && installed_version == latest {
            st.lock()
                .set_notice(InfoSeverity::Success, format!("{title} is up to date."));
            return;
        }
        let update_available = installed
            && installed_version.as_ref().is_some_and(|current| {
                releases
                    .iter()
                    .position(|(tag, _)| tag == current)
                    .is_some_and(|index| index > 0)
            });
        let action = if pinned {
            "Install Version"
        } else if update_available {
            "Update"
        } else {
            "Install"
        };
        let prompt = if pinned {
            "Install Runtime Version?"
        } else if update_available {
            "Update Runtime?"
        } else {
            "Replace Runtime Files?"
        };
        let body = if pinned {
            format!(
                "Download {title} version {version} and replace the managed runtime files?"
            )
        } else if update_available {
            format!(
                "A newer compatible {title} release ({}) is available. Replace the installed runtime?",
                latest.as_deref().unwrap_or_default()
            )
        } else {
            format!(
                "Replace the existing files in the {title} folder with the latest compatible release?"
            )
        };
        let state = Arc::downgrade(&st);
        st.lock().request_confirm(prompt, body, action, false, move |s| {
            let Some(state) = state.upgrade() else {
                return;
            };
            let dir = dir.clone();
            s.tokio_rt.spawn(async move {
                spawn_runtime_install(state, pack_enum, dir, None, None);
            });
        });
    });
}

fn import_from_disk(app: &SpeechTranslateApp, pack_enum: RuntimePackId) {
    let st = app.state.clone();
    let rt_d = st.lock().paths.runtimes_dir.clone();
    let pname = pack_enum.display_name();
    std::thread::spawn(move || {
        let dialog = rfd::FileDialog::new().set_title(format!("Import {pname}"));
        let cancel = CancellationToken::new();
        let key = pack_enum.as_str();
        let result = if let RuntimePackId::Speech(engine) = pack_enum {
            let Some(path) = dialog.pick_file() else {
                return;
            };
            {
                let mut s = st.lock();
                if s.runtime_cancels.contains_key(key) {
                    return;
                }
                s.runtime_cancels.insert(key.into(), cancel.clone());
            }
            let result = st_models::runtimes::import_speech_file_with_progress(
                engine,
                &rt_d,
                &path,
                &cancel,
                |progress| {
                    let mut s = st.lock();
                    s.runtime_installs.insert(key.into(), progress);
                    s.notify_ui();
                },
            );
            let mut s = st.lock();
            s.runtime_installs.remove(key);
            s.runtime_cancels.remove(key);
            s.notify_ui();
            Some(result)
        } else {
            dialog
                .pick_folder()
                .map(|path| import_runtime_folder(pack_enum, &rt_d, &path))
        };
        if let Some(result) = result {
            match result {
                Ok(marker) => {
                    let mut s = st.lock();
                    s.refresh_runtime_packs();
                    s.push_runtime_log(format!(
                        "Imported {pname} from {} ({}).",
                        rt_d.display(),
                        marker.primary_file
                    ));
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Imported {pname} successfully."),
                    );
                    s.notify_ui();
                }
                Err(_) if cancel.is_cancelled() => {
                    st.lock()
                        .set_notice(InfoSeverity::Info, "Runtime import cancelled.");
                }
                Err(e) => {
                    let mut s = st.lock();
                    s.push_runtime_log(format!("ERROR: Import failed for {pname}: {e}"));
                    s.set_notice(InfoSeverity::Error, e);
                }
            }
        }
    });
}

pub fn dismiss(app: &mut SpeechTranslateApp, cx: &mut Context<SpeechTranslateApp>) {
    app.runtime_dialog = None;
    app.runtime_url_input
        .update(cx, |input, cx| input.set_value("", cx));
    let mut s = app.state.lock();
    s.custom_model_modal_open = false;
    s.editing_custom_model_id = None;
    drop(s);
    cx.notify();
}

pub fn settings_dialog(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> impl IntoElement {
    let content = match app.runtime_dialog {
        None => super::settings_more::render_custom_model_modal(app, t, cx),
        Some(dialog) => {
            let (pack, build) = match dialog {
                RuntimeDialog::Build(p, d) => (p, Some(d)),
                RuntimeDialog::Import(p) => (p, None),
            };
            let title = if build.is_some() { "Build" } else { "Import" };
            let mut card = div()
                .flex()
                .flex_col()
                .gap_3()
                .text_color(t.text_secondary)
                .text_sm()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(format!("{title} {}", pack.display_name())),
                );
            let mut actions = div().flex().items_center().justify_end().gap_2().child(
                fluent_btn(t, false)
                    .id("runtime-cancel")
                    .child("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| dismiss(this, cx))),
            );
            let mut url = None;
            let mut guard = ActionGuard::ready("Compile and replace this runtime");
            if let Some(device) = build {
                let choices = devices(app, pack);
                let mut row = div().flex().items_center().gap_2();
                for opt in &choices {
                    let opt = *opt;
                    row = row.child(
                        fluent_btn(t, opt == device)
                            .id(opt.label())
                            .child(if opt == BuildDevice::Cpu {
                                "CPU".to_owned()
                            } else {
                                format!("GPU · {}", opt.label())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.runtime_dialog = Some(RuntimeDialog::Build(pack, opt));
                                cx.notify();
                            })),
                    );
                }
                let tools = "CMake, Git and a C++ compiler";
                let extra = match device {
                    BuildDevice::Cuda => "CUDA Toolkit (nvcc), NVIDIA driver and compatible GPU",
                    BuildDevice::Metal => "Apple Silicon with Xcode and the Metal toolchain",
                    BuildDevice::Vulkan => "Vulkan SDK with glslc and a Vulkan graphics driver",
                    BuildDevice::Cpu => "Runs on the processor without graphics drivers.",
                };
                card=card.child(format!("Source · {}",pack.upstream_repo())).child(row)
                    .child(group_box(t).flex().flex_col().gap_2().child(tools).child(extra)
                    .when(cfg!(windows),|d|d.child("Use the x64 Visual Studio developer environment for native builds.")))
                    .child("Downloads pinned source and dependencies. Allow several GB of free space. A successful build replaces the installed runtime.");
            } else {
                let raw = app.runtime_url_input.read(cx).value().trim().to_string();
                let validation = st_models::runtimes::runtime_archive_url(&raw);
                guard = ActionGuard::check(
                    validation.is_ok(),
                    "Download and import",
                    validation.err().unwrap_or_default(),
                );
                url = Some(raw);
                card=card.child("Download an archive").child(app.runtime_url_input.clone())
                    .child(format!("Use a direct HTTPS link to a ZIP or tar.gz for {} · {}.",std::env::consts::OS,std::env::consts::ARCH))
                    .child(fluent_divider(t)).child(fluent_btn(t,false).id("runtime-from-disk")
                        .child(fluent_icon("folder",14.,t.text_primary))
                        .child(if speech_pack(pack){"Choose executable or ZIP…"}else{"Choose extracted folder…"})
                        .on_click(cx.listener(move |this,_,_,cx|{dismiss(this,cx);import_from_disk(this,pack);})))
                    .child(div().text_color(t.warning).child("Only import trusted binaries. A custom download has no publisher verification and replaces the installed runtime."));
            }
            actions = actions.child(
                guarded_btn(
                    t,
                    "runtime-submit",
                    true,
                    guard,
                    cx.listener(move |this, _, _, cx| {
                        let root = this.state.lock().paths.runtimes_dir.clone();
                        dismiss(this, cx);
                        spawn_runtime_install(this.state.clone(), pack, root, build, url.clone());
                    }),
                )
                .child(if build.is_some() {
                    "Build locally"
                } else {
                    "Import from link"
                }),
            );
            card.child(actions)
        }
    };
    div()
        .id("settings-dialog-shade")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x00000088))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                dismiss(this, cx);
            }),
        )
        .child(
            div()
                .id("settings-dialog")
                .debug_selector(|| "settings-dialog".into())
                .w(px(620.))
                .max_w(relative(0.94))
                .max_h(relative(0.9))
                .rounded_lg()
                .shadow_lg()
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .p_4()
                .relative()
                .flex()
                .min_w(px(0.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("settings-dialog-scroll")
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .pr_3()
                        .overflow_y_scroll()
                        .track_scroll(&app.settings_dialog_scroll)
                        .child(content),
                )
                .child(fluent_v_scrollbar(t, &app.settings_dialog_scroll)),
        )
}

fn choose_version(
    app: &SpeechTranslateApp,
    pack: RuntimePackId,
    ev: &MouseDownEvent,
    win: &mut Window,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let (rt, proxy, selected) = {
        let s = app.state.lock();
        (
            s.tokio_rt.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
            s.runtime_versions.get(pack.as_str()).cloned(),
        )
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let loading = DropdownOption::with_sub(
        "",
        "Latest",
        "Checking compatible releases…",
        selected.is_none(),
    );
    rt.spawn(async move {
        let (detail, releases) = match st_models::runtimes::runtime_versions(pack, proxy).await {
            Ok(items) => (
                items
                    .first()
                    .map(|(tag, _)| format!("Newest compatible release · {tag}"))
                    .unwrap_or_else(|| "No compatible release found for this platform".into()),
                items,
            ),
            Err(error) => (error, Vec::new()),
        };
        let mut options = vec![DropdownOption::with_sub(
            "",
            "Latest",
            detail,
            selected.is_none(),
        )];
        for (tag, filename) in releases {
            options.push(DropdownOption::with_sub(
                tag.clone(),
                tag.clone(),
                filename,
                selected.as_ref() == Some(&tag),
            ));
        }
        let _ = tx.send(options);
    });
    let state = app.state.clone();
    DropdownPopupWindow::open_loading(
        state.clone(),
        DropdownRequest {
            screen_origin: popup_anchor_below_click(win, ev.position, 390.0),
            width: 390.0,
            max_height: 360.0,
            searchable: true,
            options: vec![loading],
            on_select: Arc::new(move |value| {
                let mut s = state.lock();
                if value.is_empty() {
                    s.runtime_versions.remove(pack.as_str());
                } else {
                    s.runtime_versions.insert(pack.as_str().into(), value);
                }
                s.notify_ui();
            }),
        },
        rx,
        cx,
    );
}

async fn has_runtime_files(root: &std::path::Path, pack: RuntimePackId) -> std::io::Result<bool> {
    match tokio::fs::read_dir(pack_dir(root, pack)).await {
        Ok(mut entries) => Ok(entries.next_entry().await?.is_some()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}

pub(crate) fn spawn_runtime_install(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    build: Option<BuildDevice>,
    custom_url: Option<String>,
) {
    let cancel = CancellationToken::new();
    let (rt, proxy_url, version) = {
        let mut s = state.lock();
        let key = pack_id.as_str().to_string();
        if s.runtime_cancels.contains_key(&key) {
            return;
        }
        s.runtime_console_open = true;
        s.runtime_cancels.insert(key.clone(), cancel.clone());
        s.runtime_installs.insert(
            key,
            st_models::RuntimeInstallProgress {
                pack_id: pack_id.as_str().into(),
                filename: "resolving release...".into(),
                phase: RuntimeInstallPhase::Preparing,
                processed_bytes: 0,
                total_bytes: None,
                speed_bps: 0,
                elapsed_secs: 0,
                eta_secs: None,
            },
        );
        s.push_runtime_log(format!(
            "Starting install for {}...",
            pack_id.display_name()
        ));
        let proxy = s
            .config
            .proxy
            .first_proxy_url(&s.config.proxy.asr_downloads);
        (
            s.tokio_rt.clone(),
            proxy,
            s.runtime_versions.get(pack_id.as_str()).cloned(),
        )
    };

    let (tx, mut rx) = mpsc::unbounded_channel();
    let st_ev = state.clone();
    let key_ev = pack_id.as_str().to_string();
    rt.spawn(async move {
        while let Some(ev) = rx.recv().await {
            let terminal = matches!(
                ev,
                RuntimeInstallEvent::Completed(_)
                    | RuntimeInstallEvent::Failed(_)
                    | RuntimeInstallEvent::Cancelled
            );
            let mut s = st_ev.lock();
            match ev {
                RuntimeInstallEvent::Log(line) => s.push_runtime_log(line),
                RuntimeInstallEvent::Progress(prog) => {
                    s.runtime_installs.insert(key_ev.clone(), prog);
                }
                RuntimeInstallEvent::Completed(marker) => {
                    s.runtime_installs.remove(&key_ev);
                    s.runtime_cancels.remove(&key_ev);
                    s.refresh_runtime_packs();
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Installed {} ({}).", pack_id.display_name(), marker.version),
                    );
                }
                RuntimeInstallEvent::Failed(err) => {
                    s.runtime_installs.remove(&key_ev);
                    s.runtime_cancels.remove(&key_ev);
                    s.push_runtime_log(format!("ERROR: {err}"));
                    s.set_notice(InfoSeverity::Error, err);
                }
                RuntimeInstallEvent::Cancelled => {
                    s.runtime_installs.remove(&key_ev);
                    s.runtime_cancels.remove(&key_ev);
                    s.set_notice(InfoSeverity::Info, "Runtime installation cancelled.");
                }
            }
            s.notify_ui();
            if terminal {
                break;
            }
        }
    });

    let tx_fail = tx.clone();
    rt.spawn(async move {
        let result = if let Some(device) = build {
            st_models::speech_build::build_and_install(pack_id, device, &runtimes_dir, cancel, tx)
                .await
        } else {
            let pin = if custom_url.is_none() { version } else { None };
            st_models::runtimes::install_runtime_pack_version(
                pack_id,
                runtimes_dir,
                custom_url,
                proxy_url,
                cancel,
                tx,
                pin,
            )
            .await
        };
        if let Err(err) = result {
            if err != "Cancelled" {
                let _ = tx_fail.send(RuntimeInstallEvent::Failed(err));
            } else {
                // Queue cancellation after all progress events so a late update
                // cannot resurrect the cancelled install in Settings.
                let _ = tx_fail.send(RuntimeInstallEvent::Cancelled);
            }
        }
    });
}

fn kyutai_card(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    use st_models::kyutai::{CUDA_PLATFORM, DOWNLOAD_BYTES, INSTALL_ID, METAL_PLATFORM};
    let (cpu, availability, progress, busy, root_dir, expanded_set, selected_kyutai_id) = {
        let mut s = app.state.lock();
        let cpu_ok = s.rust_runtimes.contains_key(&st_core::RustEngine::Kyutai);
        let avail = s.kyutai;
        let stored = s.selected_runtime_cards.get("kyutai").cloned();
        let sel = stored
            .filter(|id| id == "kyutai-cpu" || id == "kyutai-cuda")
            .unwrap_or_else(|| {
                let def = if avail.gpu_ready {
                    "kyutai-cuda"
                } else {
                    "kyutai-cpu"
                }
                .to_string();
                s.selected_runtime_cards
                    .insert("kyutai".into(), def.clone());
                s.expanded_runtime_packs.insert(def.clone());
                def
            });
        (
            cpu_ok,
            avail,
            s.runtime_installs.get(INSTALL_ID).cloned(),
            s.runtime_cancels.contains_key(INSTALL_ID),
            s.paths.runtimes_dir.clone(),
            s.expanded_runtime_packs.clone(),
            sel,
        )
    };
    let installing = progress.is_some();
    let cpu_exp = expanded_set.contains("kyutai-cpu");
    let gpu_exp = expanded_set.contains(INSTALL_ID);
    let cpu_dir = pack_dir(
        &root_dir,
        RuntimePackId::Speech(st_core::RustEngine::Kyutai),
    );
    let cpu_dir_open = cpu_dir.clone();
    let cuda_dir = root_dir.join("rust-asr").join("kyutai-cuda");
    let cuda_dir_open = cuda_dir.clone();
    let cuda_path_copy = cuda_dir.display().to_string();
    let cpu_path_copy = cpu_dir.display().to_string();

    let (gpu_status_lbl, gpu_status_bg, gpu_status_fg, gpu_dot, gpu_why, gpu_next): (
        String,
        Rgba,
        Rgba,
        Rgba,
        Option<String>,
        Option<&'static str>,
    ) = if METAL_PLATFORM {
        (
            if cpu { "Built-in" } else { "Missing worker" }.into(),
            if cpu { t.success_bg } else { rgba(0xf59e0b24) },
            if cpu { t.success } else { t.warning },
            if cpu { t.success } else { t.warning },
            None,
            None,
        )
    } else if availability.gpu_ready {
        (
            "Installed".into(),
            t.success_bg,
            t.success,
            t.success,
            None,
            None,
        )
    } else if CUDA_PLATFORM && availability.cuda_worker {
        (
            format!("Not installed (~{} MB)", DOWNLOAD_BYTES.div_ceil(1_000_000)),
            t.bg_control,
            t.text_muted,
            t.text_muted,
            None,
            None,
        )
    } else if !cpu {
        (
            "Unavailable".into(),
            rgba(0xf59e0b24),
            t.warning,
            t.warning,
            Some("The bundled Kyutai worker binary is missing from this installation.".into()),
            Some("Reinstall Speech Translate or rebuild st-kyutai from source."),
        )
    } else {
        (
            "CPU build only".into(),
            rgba(0xf59e0b1a),
            t.warning,
            t.warning,
            Some("This build of Speech Translate does not include the CUDA GPU worker.".into()),
            Some("Use CPU mode in your Kyutai profile, or rebuild with CUDA support enabled."),
        )
    };

    let kv_row =
        |label: &'static str, value: String, value_col: Rgba, trail: Option<AnyElement>| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .w(px(116.0))
                        .flex_shrink_0()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(11.0))
                        .text_color(value_col)
                        .truncate()
                        .child(value),
                )
                .when_some(trail, |d, el| d.child(el))
        };

    let body_bg = if t.is_dark {
        rgba(0x00000028)
    } else {
        rgba(0x00000008)
    };

    // Card 1: Bundled Kyutai CPU Worker
    let mut cpu_card = group_box(t)
        .w_full()
        .p(px(0.0))
        .overflow_hidden()
        .when(cpu, |d| {
            d.border_color(if t.is_dark {
                rgba(0x22c55e3a)
            } else {
                rgba(0x15803d40)
            })
        })
        .flex()
        .flex_col()
        .child(
            div()
                .id("kyutai-cpu-exp")
                .px(px(13.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .cursor_pointer()
                .hover(move |d| d.bg(t.bg_control_hover.opacity(0.45)))
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    if !s.expanded_runtime_packs.remove("kyutai-cpu") {
                        s.expanded_runtime_packs.insert("kyutai-cpu".into());
                    }
                    cx.notify();
                }))
                .child(fluent_icon(
                    if cpu_exp {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    13.0,
                    t.text_secondary,
                ))
                .child(
                    div()
                        .w(px(8.0))
                        .h(px(8.0))
                        .flex_shrink_0()
                        .rounded(px(999.0))
                        .bg(if cpu { t.success } else { t.warning }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Kyutai Worker (Bundled)"),
                                )
                                .child(badge(t.bg_control, t.text_secondary, "CPU"))
                                .child(badge(
                                    if cpu { t.success_bg } else { rgba(0xf59e0b24) },
                                    if cpu { t.success } else { t.warning },
                                    if cpu { "Built-in · Ready" } else { "Missing" },
                                )),
                        )
                        .when(!cpu_exp, |d| {
                            d.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .truncate()
                                    .child(if cpu {
                                        "Bundled local streaming worker. No separate download required."
                                    } else {
                                        "The bundled Kyutai worker is missing. Reinstall Speech Translate or rebuild st-kyutai."
                                    }),
                            )
                        }),
                ),
        );

    if cpu_exp {
        cpu_card = cpu_card.child(
            div()
                .px(px(14.0))
                .py(px(12.0))
                .bg(body_bg)
                .border_t_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(kv_row(
                    "Status",
                    if cpu {
                        "Bundled worker detected and ready.".into()
                    } else {
                        "Worker binary missing from installation.".into()
                    },
                    if cpu { t.text_primary } else { t.warning },
                    None,
                ))
                .child(kv_row(
                    "Location",
                    cpu_dir.display().to_string(),
                    t.text_secondary,
                    Some(
                        guarded_icon_btn(
                            t,
                            "kyutai-cpu-cpy",
                            "copy",
                            false,
                            ActionGuard::ready("Copy path"),
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    cpu_path_copy.clone(),
                                ));
                                this.state
                                    .lock()
                                    .set_notice(InfoSeverity::Info, "Copied runtime path.");
                                cx.notify();
                            }),
                        )
                        .w(px(22.0))
                        .h(px(22.0))
                        .into_any_element(),
                    ),
                ))
                .child(fluent_divider(t))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, false)
                                .id("kyutai-cpu-verify")
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.refresh_runtime_packs();
                                    let ok =
                                        s.rust_runtimes.contains_key(&st_core::RustEngine::Kyutai);
                                    s.set_notice(
                                        if ok {
                                            InfoSeverity::Success
                                        } else {
                                            InfoSeverity::Warning
                                        },
                                        if ok {
                                            "Kyutai worker verified ready."
                                        } else {
                                            "Kyutai worker is missing."
                                        },
                                    );
                                    cx.notify();
                                }))
                                .child(fluent_icon("check", 11.0, t.text_primary))
                                .child("Verify"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("kyutai-cpu-open")
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&cpu_dir_open);
                                    let _ = open::that(&cpu_dir_open);
                                })
                                .child(fluent_icon("folder", 11.0, t.text_primary))
                                .child("Open folder"),
                        ),
                ),
        );
    }

    // Card 2: Kyutai GPU Addon (CUDA 12 / Apple Metal)
    let gpu_title = if METAL_PLATFORM {
        "Kyutai GPU (Apple Metal)"
    } else {
        "Kyutai GPU Addon (NVIDIA CUDA 12)"
    };
    let can_install_cuda = CUDA_PLATFORM && cpu && availability.cuda_worker && !busy;
    let can_delete_cuda = CUDA_PLATFORM && availability.cuda_installed && !busy;

    let mut gpu_card = group_box(t)
        .w_full()
        .p(px(0.0))
        .overflow_hidden()
        .when(availability.gpu_ready || (METAL_PLATFORM && cpu), |d| {
            d.border_color(if t.is_dark {
                rgba(0x22c55e3a)
            } else {
                rgba(0x15803d40)
            })
        })
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(13.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .hover(move |d| d.bg(t.bg_control_hover.opacity(0.45)))
                .child(
                    div()
                        .id("kyutai-gpu-exp")
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            if !s.expanded_runtime_packs.remove(INSTALL_ID) {
                                s.expanded_runtime_packs.insert(INSTALL_ID.into());
                            }
                            cx.notify();
                        }))
                        .child(fluent_icon(
                            if gpu_exp {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            13.0,
                            t.text_secondary,
                        ))
                        .child(
                            div()
                                .w(px(8.0))
                                .h(px(8.0))
                                .flex_shrink_0()
                                .rounded(px(999.0))
                                .bg(gpu_dot),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child(gpu_title),
                                        )
                                        .child(badge(
                                            t.bg_control,
                                            t.text_secondary,
                                            if METAL_PLATFORM { "Metal" } else { "CUDA 12" },
                                        ))
                                        .child(badge(gpu_status_bg, gpu_status_fg, gpu_status_lbl)),
                                )
                                .when(!gpu_exp, |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(if gpu_why.is_some() {
                                                t.warning
                                            } else {
                                                t.text_muted
                                            })
                                            .truncate()
                                            .child(gpu_why.clone().unwrap_or_else(|| {
                                                if METAL_PLATFORM {
                                                    "Apple Metal GPU support is bundled on Apple Silicon.".into()
                                                } else {
                                                    format!(
                                                        "Requires an NVIDIA GPU (compute capability 8.0+). Download is {} MB.",
                                                        DOWNLOAD_BYTES.div_ceil(1_000_000)
                                                    )
                                                }
                                            })),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(CUDA_PLATFORM && !availability.gpu_ready && (!busy || installing), |d| {
                            d.child(
                                guarded_btn(
                                    t,
                                    "kyutai-install",
                                    !installing,
                                    ActionGuard::check(
                                        installing || can_install_cuda,
                                        "Download and verify NVIDIA CUDA libraries for Kyutai",
                                        "The bundled Kyutai CUDA worker is missing.",
                                    ),
                                    cx.listener(move |this, _, _, cx| {
                                        if installing {
                                            if let Some(token) =
                                                this.state.lock().runtime_cancels.get(INSTALL_ID)
                                            {
                                                token.cancel();
                                            }
                                        } else {
                                            let state = Arc::downgrade(&this.state);
                                            this.state.lock().request_confirm(
                                                "Install Kyutai CUDA?",
                                                format!(
                                                    "Download {} MB of NVIDIA CUDA libraries and verify GPU support?",
                                                    DOWNLOAD_BYTES.div_ceil(1_000_000)
                                                ),
                                                "Install",
                                                false,
                                                move |s| {
                                                    if let Some(state) = state.upgrade() {
                                                        s.tokio_rt.spawn(async move {
                                                            install_kyutai_cuda(state);
                                                        });
                                                    }
                                                },
                                            );
                                        }
                                        cx.notify();
                                    }),
                                )
                                .h(px(26.0))
                                .px(px(10.0))
                                .child(if installing { "Cancel" } else { "Install CUDA" }),
                            )
                        })
                        .when(CUDA_PLATFORM && availability.cuda_installed, |d| {
                            d.child(
                                guarded_icon_btn(
                                    t,
                                    "kyutai-delete",
                                    "trash",
                                    false,
                                    ActionGuard::check(
                                        can_delete_cuda,
                                        "Uninstall Kyutai CUDA libraries",
                                        "Wait for the current operation to finish.",
                                    ),
                                    cx.listener(|this, _, _, cx| {
                                        request_kyutai_cuda_delete(this.state.clone());
                                        cx.notify();
                                    }),
                                )
                                .debug_selector(|| "kyutai-delete".into())
                                .w(px(26.0))
                                .h(px(26.0)),
                            )
                        }),
                ),
        )
        .when_some(progress, |d, p| {
            d.child(
                div()
                    .px(px(13.0))
                    .pb(px(10.0))
                    .child(install_progress_card(t, "Kyutai CUDA", &p)),
            )
        });

    if gpu_exp {
        let mut details = div()
            .px(px(14.0))
            .py(px(12.0))
            .bg(body_bg)
            .border_t_1()
            .border_color(t.border_subtle)
            .flex()
            .flex_col()
            .gap(px(9.0));

        if let (Some(why), Some(next_step)) = (gpu_why, gpu_next) {
            details = details.child(
                div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(rgba(0xf59e0b16))
                    .border_1()
                    .border_color(rgba(0xf59e0b44))
                    .flex()
                    .items_start()
                    .gap(px(9.0))
                    .child(fluent_icon("info", 14.0, t.warning))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .text_size(px(11.0))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Why GPU acceleration is unavailable"),
                            )
                            .child(div().text_color(t.text_secondary).child(why))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_primary)
                                    .child(format!("What to do: {next_step}")),
                            ),
                    ),
            );
        }

        details = details
            .child(kv_row(
                "Status",
                if METAL_PLATFORM {
                    if cpu {
                        "Apple Metal bundled with worker.".into()
                    } else {
                        "Worker missing.".into()
                    }
                } else if availability.gpu_ready {
                    "NVIDIA CUDA 12 libraries installed and verified.".into()
                } else if availability.cuda_worker {
                    format!(
                        "Ready to download (~{} MB). Requires NVIDIA GPU (compute capability 8.0+).",
                        DOWNLOAD_BYTES.div_ceil(1_000_000)
                    )
                } else {
                    "CUDA worker not included in this build.".into()
                },
                t.text_primary,
                None,
            ))
            .child(kv_row(
                "Location",
                if METAL_PLATFORM {
                    cpu_dir.display().to_string()
                } else {
                    cuda_dir.display().to_string()
                },
                t.text_secondary,
                Some(
                    guarded_icon_btn(
                        t,
                        "kyutai-gpu-cpy",
                        "copy",
                        false,
                        ActionGuard::ready("Copy path"),
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(cuda_path_copy.clone()));
                            this.state
                                .lock()
                                .set_notice(InfoSeverity::Info, "Copied runtime path.");
                            cx.notify();
                        }),
                    )
                    .w(px(22.0))
                    .h(px(22.0))
                    .into_any_element(),
                ),
            ))
            .child(fluent_divider(t))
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
                            .gap(px(6.0))
                            .when(CUDA_PLATFORM && availability.cuda_installed && !installing, |d| {
                                d.child(
                                    guarded_btn(
                                        t,
                                        "kyutai-repair",
                                        false,
                                        ActionGuard::check(
                                            can_install_cuda,
                                            "Re-download and verify Kyutai CUDA libraries",
                                            "Wait for the current operation to finish.",
                                        ),
                                        cx.listener(|this, _, _, cx| {
                                            let state = Arc::downgrade(&this.state);
                                            this.state.lock().request_confirm(
                                                "Repair Kyutai CUDA?",
                                                format!(
                                                    "Re-download {} MB of NVIDIA CUDA libraries and verify GPU support?",
                                                    DOWNLOAD_BYTES.div_ceil(1_000_000)
                                                ),
                                                "Repair",
                                                false,
                                                move |s| {
                                                    if let Some(state) = state.upgrade() {
                                                        s.tokio_rt.spawn(async move {
                                                            install_kyutai_cuda(state);
                                                        });
                                                    }
                                                },
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .child(fluent_icon("refresh", 11.0, t.text_primary))
                                    .child("Repair"),
                                )
                            })
                            .child(
                                fluent_btn(t, false)
                                    .id("kyutai-gpu-verify")
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.refresh_runtime_packs();
                                        let ok = s.kyutai.gpu_ready || (METAL_PLATFORM && s.rust_runtimes.contains_key(&st_core::RustEngine::Kyutai));
                                        s.set_notice(
                                            if ok { InfoSeverity::Success } else { InfoSeverity::Warning },
                                            if ok { "Kyutai GPU ready." } else { "Kyutai GPU not ready." },
                                        );
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("check", 11.0, t.text_primary))
                                    .child("Verify"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("kyutai-gpu-open")
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .on_click(move |_, _, _| {
                                        let _ = std::fs::create_dir_all(&cuda_dir_open);
                                        let _ = open::that(&cuda_dir_open);
                                    })
                                    .child(fluent_icon("folder", 11.0, t.text_primary))
                                    .child("Open folder"),
                            ),
                    )
                    .when(CUDA_PLATFORM && availability.cuda_installed, |d| {
                        d.child(
                            guarded_btn(
                                t,
                                "kyutai-delete-exp",
                                false,
                                ActionGuard::check(
                                    can_delete_cuda,
                                    "Uninstall Kyutai CUDA libraries",
                                    "Wait for the current operation to finish.",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    request_kyutai_cuda_delete(this.state.clone());
                                    cx.notify();
                                }),
                            )
                            .h(px(26.0))
                            .px(px(9.0))
                            .child(fluent_icon("trash", 11.0, if can_delete_cuda { t.danger } else { t.text_muted }))
                            .child(
                                div()
                                    .text_color(if can_delete_cuda { t.danger } else { t.text_muted })
                                    .child("Uninstall"),
                            ),
                        )
                    }),
            );
        gpu_card = gpu_card.child(details);
    }

    let kyutai_opts = vec![
        DropdownOption::with_sub(
            "kyutai-cpu",
            "Kyutai Worker (Bundled) · CPU",
            if cpu {
                "Built-in · Ready"
            } else {
                "Missing worker"
            },
            selected_kyutai_id == "kyutai-cpu",
        ),
        DropdownOption::with_sub(
            "kyutai-cuda",
            gpu_title,
            if availability.gpu_ready || (METAL_PLATFORM && cpu) {
                "Ready"
            } else if CUDA_PLATFORM && availability.cuda_worker {
                "Not installed"
            } else {
                "Unavailable"
            },
            selected_kyutai_id == "kyutai-cuda",
        ),
    ];
    let sel_kyutai_label = if selected_kyutai_id == "kyutai-cuda" {
        gpu_title
    } else {
        "Kyutai Worker (Bundled) · CPU"
    };
    let sel_kyutai_ready = if selected_kyutai_id == "kyutai-cuda" {
        availability.gpu_ready || (METAL_PLATFORM && cpu)
    } else {
        cpu
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .id("kyutai-runtime")
                .debug_selector(|| "kyutai-runtime".into())
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Kyutai Runtime"),
                )
                .child(badge(
                    if cpu { t.success_bg } else { t.bg_control },
                    if cpu { t.success } else { t.text_muted },
                    if availability.gpu_ready || (METAL_PLATFORM && cpu) {
                        "CPU + GPU ready"
                    } else if cpu {
                        "CPU ready"
                    } else {
                        "Missing worker"
                    },
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .flex_shrink_0()
                        .child("Selected runtime:"),
                )
                .child(
                    combo_trigger(t, sel_kyutai_label, false)
                        .id("kyutai-card-select")
                        .debug_selector(|| "runtime-card-selector-kyutai".into())
                        .w(px(300.0))
                        .h(px(28.0))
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
                                            340.0,
                                        ),
                                        width: 340.0,
                                        max_height: 200.0,
                                        searchable: false,
                                        options: kyutai_opts.clone(),
                                        on_select: Arc::new(move |val| {
                                            let mut s = st_cb.lock();
                                            s.selected_runtime_cards
                                                .insert("kyutai".into(), val.clone());
                                            s.expanded_runtime_packs.insert(val);
                                            s.notify_ui();
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(badge(
                    if sel_kyutai_ready {
                        t.success_bg
                    } else {
                        t.bg_control
                    },
                    if sel_kyutai_ready {
                        t.success
                    } else {
                        t.text_muted
                    },
                    if sel_kyutai_ready {
                        "Ready"
                    } else {
                        "Not ready"
                    },
                )),
        )
        .child(if selected_kyutai_id == "kyutai-cuda" {
            gpu_card
        } else {
            cpu_card
        })
}

fn request_kyutai_cuda_delete(state: Arc<parking_lot::Mutex<crate::state::AppState>>) {
    let weak = Arc::downgrade(&state);
    state.lock().request_confirm(
        "Uninstall Kyutai CUDA?",
        "Remove the downloaded NVIDIA libraries and switch Kyutai profiles to CPU? Your models, NVIDIA driver and other runtimes will be kept.",
        "Uninstall",
        true,
        move |s| {
            let Some(state) = weak.upgrade() else { return };
            if s.runtime_cancels.contains_key(st_models::kyutai::INSTALL_ID) {
                return;
            }
            s.runtime_cancels
                .insert(st_models::kyutai::INSTALL_ID.into(), CancellationToken::new());
            let root = s.paths.runtimes_dir.clone();
            s.tokio_rt.spawn(async move {
                let result = st_asr::remove_kyutai_cuda(&root).await;
                let availability = st_models::kyutai::Availability::inspect(&root);
                let mut s = state.lock();
                s.runtime_cancels.remove(st_models::kyutai::INSTALL_ID);
                if s.paths.runtimes_dir == root {
                    s.kyutai = availability;
                    if !availability.gpu_ready {
                        for p in &mut s.profiles.asr_profiles {
                            if p.backend == st_core::AsrBackendTab::Kyutai {
                                p.params.device = st_core::ComputeDevice::Cpu;
                            }
                        }
                        s.save_all();
                    }
                }
                match result {
                    Ok(()) => s.set_notice(InfoSeverity::Info, "Removed Kyutai CUDA."),
                    Err(err) => s.set_notice(
                        InfoSeverity::Error,
                        format!("Could not remove Kyutai CUDA. {err}"),
                    ),
                }
            });
        },
    );
}

fn install_kyutai_cuda(state: Arc<parking_lot::Mutex<crate::state::AppState>>) {
    use st_models::kyutai::{self, INSTALL_ID};
    let token = CancellationToken::new();
    let (rt, root, proxy, profile) = {
        let mut s = state.lock();
        if s.runtime_cancels.contains_key(INSTALL_ID) {
            return;
        }
        s.runtime_cancels.insert(INSTALL_ID.into(), token.clone());
        s.runtime_installs.insert(
            INSTALL_ID.into(),
            st_models::RuntimeInstallProgress {
                pack_id: INSTALL_ID.into(),
                filename: "Checking the NVIDIA GPU".into(),
                phase: RuntimeInstallPhase::Preparing,
                processed_bytes: 0,
                total_bytes: Some(kyutai::DOWNLOAD_BYTES),
                elapsed_secs: 0,
                speed_bps: 0,
                eta_secs: None,
            },
        );
        (
            s.tokio_rt.clone(),
            s.paths.runtimes_dir.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
            s.settings_selected_asr_profile_id.clone(),
        )
    };
    rt.spawn(async move {
        let progress_state = state.clone();
        let result = kyutai::install(&root, proxy, &token, move |progress| {
            let mut s = progress_state.lock();
            s.runtime_installs.insert(INSTALL_ID.into(), progress);
            s.notify_ui();
        })
        .await;
        let availability = kyutai::Availability::inspect(&root);
        let mut s = state.lock();
        s.runtime_cancels.remove(INSTALL_ID);
        s.runtime_installs.remove(INSTALL_ID);
        match result {
            Ok(()) if s.paths.runtimes_dir == root && availability.gpu_ready => {
                s.kyutai = availability;
                if let Some(p) = s
                    .profiles
                    .asr_profiles
                    .iter_mut()
                    .find(|p| p.id == profile && p.backend == st_core::AsrBackendTab::Kyutai)
                {
                    p.params.device = st_core::ComputeDevice::Gpu;
                    s.save_all();
                }
                s.set_notice(InfoSeverity::Success, "Kyutai CUDA is ready.");
            }
            Ok(()) => s.set_notice(
                InfoSeverity::Warning,
                "Check the current runtime folder for Kyutai CUDA.",
            ),
            Err(_) if token.is_cancelled() => {
                s.set_notice(InfoSeverity::Info, "CUDA installation cancelled.")
            }
            Err(err) => s.set_notice(
                InfoSeverity::Error,
                format!("Could not install Kyutai CUDA. {err}"),
            ),
        }
        s.notify_ui();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_existing_files_in_the_selected_pack_need_confirmation() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("st-install-{}", uuid::Uuid::new_v4()));
        let gpu = RuntimePackId::OnnxGpu;
        let cpu_dir = pack_dir(&root, RuntimePackId::OnnxCpu);
        std::fs::create_dir_all(&cpu_dir)?;
        std::fs::write(cpu_dir.join("onnxruntime.dll"), b"cpu")?;
        assert!(!has_runtime_files(&root, gpu).await?);
        let gpu_dir = pack_dir(&root, gpu);
        std::fs::create_dir_all(&gpu_dir)?;
        assert!(!has_runtime_files(&root, gpu).await?);
        std::fs::write(gpu_dir.join("partial.dll"), b"incomplete")?;
        assert!(has_runtime_files(&root, gpu).await?);
        std::fs::remove_dir_all(root)
    }
}
