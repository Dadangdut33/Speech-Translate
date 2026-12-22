use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::RuntimeResolutionMode;
use st_models::{
    RuntimeInstallEvent, RuntimePackId, RuntimePackState, import_runtime_folder,
    pack_dir, uninstall_runtime_pack, verify_runtime_pack,
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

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

/// Renders manageable external runtime packs in a sleek grouped card + copyable terminal console.
pub fn render_runtime_packs_section(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    backend_filter: Option<&str>,
    id_prefix: &'static str,
    show_dir_card: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (packs, installs, rt_dir, logs, console_open, auto_scroll, system_only) = {
        let s = app.state.lock();
        let filtered: Vec<_> = s
            .runtime_packs
            .iter()
            .filter(|p| backend_filter.map(|b| p.backend == b).unwrap_or(true))
            .filter(|p| p.id != "qwen-asr" || p.has_official_prebuilt || p.installed)
            .cloned()
            .collect();
        (
            filtered,
            s.runtime_installs.clone(),
            s.paths.runtimes_dir.clone(),
            s.runtime_logs.iter().cloned().collect::<Vec<_>>(),
            s.runtime_console_open,
            s.runtime_log_autoscroll,
            s.config.runtime_resolution_mode == RuntimeResolutionMode::System,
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
        format!("{ready_count}/{total_count} ready · {}", fmt_size_mb(total_disk_bytes))
    } else {
        format!("{ready_count}/{total_count} ready")
    };

    let mut out = div().w_full().flex().flex_col().gap(px(10.0));
    if show_dir_card {
        out = out.child(render_runtime_directory_card(app, t, id_prefix, cx));
    }

    // Grouped Runtime Pack Table Card (header + row dividers instead of 5 nested boxes)
    let mut list_card = group_box(t)
        .w_full()
        .min_w(px(0.0))
        .p(px(0.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(14.0))
                .py(px(10.0))
                .bg(t.bg_card)
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_w(px(0.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(match backend_filter {
                                    Some("whisper") => "whisper.cpp Runtime Packs",
                                    Some("onnx") => "ONNX Runtime Packs",
                                    Some("qwen") => "Qwen3-ASR runtimes",
                                    Some("kyutai") => "Kyutai runtime",
                                    Some("trit") => "Trit runtime",
                                    Some("candle") => "Candle runtime",
                                    _ => "Runtime Packs",
                                }),
                        )
                        .child(badge(
                            if ready_count > 0 { t.success_bg } else { t.bg_control },
                            if ready_count > 0 { t.success } else { t.text_muted },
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
                                        format!("Verified runtime packs: {ready_cnt}/{total_cnt} ready."),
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

    let last_idx = packs.len().saturating_sub(1);
    for (idx, pack) in packs.into_iter().enumerate() {
        let Some(pack_enum) = RuntimePackId::from_str_id(&pack.id) else {
            continue;
        };
        let speech = matches!(pack_enum, RuntimePackId::Speech(_));
        let can_build = matches!(pack_enum, RuntimePackId::Speech(e) if e.has_source_build());
        let blocked = system_only && speech;
        let pid_str = pack.id.clone();
        let active_prog = installs.get(&pack.id).cloned();
        let is_installing = active_prog.is_some();

        let (dot_col, status_bg, status_fg, status_lbl): (Rgba, Rgba, Rgba, String) = match &pack.state {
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
                    format!("Installed · {version} ({})", fmt_size_mb(*size_bytes))
                } else {
                    format!("Detected ({})", fmt_size_mb(*size_bytes))
                },
            ),
            RuntimePackState::SystemDetected { .. } => {
                (t.accent, rgba(0x22d3ee1f), t.accent, "System PATH".into())
            }
            RuntimePackState::Embedded => (t.success, t.success_bg, t.success, "Built-in".into()),
            RuntimePackState::MissingFiles { .. } => {
                (t.warning, rgba(0xf59e0b24), t.warning, "Missing files".into())
            }
            RuntimePackState::NotInstalled => (
                t.text_muted,
                t.bg_control,
                t.text_muted,
                if pack.has_official_prebuilt {
                    if pack.approx_size_mb == 0 { "Not installed".into() }
                    else { format!("Not installed (~{} MB)", pack.approx_size_mb) }
                } else {
                    if can_build { "Local build available".into() } else { "Local import only".into() }
                },
            ),
        };

        let can_uninstall = pack.state.is_uninstallable() && !is_installing;
        let uninstall_guard = ActionGuard::check(
            can_uninstall,
            "Delete this runtime pack folder and free disk space",
            if is_installing {
                "Wait for installation to finish or cancel it first"
            } else {
                "This runtime pack is not installed in the managed Runtimes folder"
            },
        );
        let install_guard = ActionGuard::check(
            pack.has_official_prebuilt && !blocked
                && !is_installing
                && !matches!(pack.state, RuntimePackState::Embedded),
            "Download the selected release for this OS and processor",
            if blocked {
                "Switch to Auto or App only to install a managed runtime"
            } else if !pack.has_official_prebuilt {
                "No official prebuilt archive is published for this backend/platform — use 'Import...' with a local build"
            } else if is_installing {
                "Installation already in progress"
            } else {
                "Runtime is already compiled into this binary"
            },
        );
        let import_guard = ActionGuard::check(
            !blocked && !is_installing && !matches!(pack.state, RuntimePackState::Embedded),
            if speech { "Import a trusted runtime ZIP or executable" } else { "Import an already-unpacked local runtime folder" },
            if blocked {
                "Switch to Auto or App only to import"
            } else if is_installing {
                "Installation already in progress"
            } else {
                "Runtime is already compiled into this binary"
            },
        );

        let rt_dir_install = rt_dir.clone();
        let rt_dir_import = rt_dir.clone();
        let rt_dir_uninst = rt_dir.clone();
        let rt_dir_verify = rt_dir.clone();
        let pack_folder_open = pack_dir(&rt_dir, pack_enum);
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
        } else if pack_enum.upstream_repo() != pack_enum.release_repo() {
            "Speech Translate packs"
        } else {
            "Releases"
        };
        let source_link = |key: &str, label: String, url: String| {
            div()
                .id(SharedString::from(format!("{id_prefix}-{key}-{pid_str}")))
                .flex()
                .gap(px(4.0))
                .items_center()
                .text_xs()
                .text_color(t.accent)
                .cursor_pointer()
                .hover(move |d| d.text_color(t.accent_hover))
                .child(fluent_icon("globe", 12.0, t.accent))
                .child(label)
                .on_click(move |_, _, _| {
                    let _ = open::that(&url);
                })
        };
        let pid_cancel = pid_str.clone();
        let pack_name_uninst = pack.name.clone();
        let pack_name_verify = pack.name.clone();
        let pack_name_import = pack.name.clone();

        let mut row = div()
            .px(px(14.0))
            .py(px(10.0))
            .when(idx < last_idx, |d| d.border_b_1().border_color(t.border_subtle))
            .bg(if pack.ready {
                if t.is_dark { rgba(0x22d3ee06) } else { rgba(0x0078d406) }
            } else {
                rgba(0x00000000)
            })
            .flex()
            .flex_col()
            .gap(px(8.0))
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
                            .items_start()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .mt(px(5.0))
                                    .w(px(7.0))
                                    .h(px(7.0))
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
                                            .child(badge(t.bg_control, t.text_secondary, pack.device_label.clone()))
                                            .child(badge(status_bg, status_fg, status_lbl)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_secondary)
                                            .child(pack.description.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .truncate().child(pack.path.clone()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .when(!is_installing, |d| {
                                d.child(
                                    guarded_btn(
                                        t,
                                        SharedString::from(format!("{id_prefix}-inst-{pid_str}")),
                                        pack.has_official_prebuilt && !pack.installed,
                                        install_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            spawn_runtime_install(
                                                this.state.clone(),
                                                pack_enum,
                                                rt_dir_install.clone(),
                                                false,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .debug_selector(move || format!("runtime-install-{}", pack_enum.as_str()))
                                    .child(if !pack.has_official_prebuilt {
                                        "Manual"
                                    } else if pinned {
                                        "Install version"
                                    } else if pack.installed {
                                        "Update"
                                    } else {
                                        "Install"
                                    }),
                                )
                            })
                            .when(can_build && !is_installing && !blocked, |d| {
                                d.child(fluent_btn(t, !pack.has_official_prebuilt)
                                    .id(SharedString::from(format!("{id_prefix}-build-{pid_str}")))
                                    .h(px(26.)).px(px(8.)).child("Build…")
                                    .on_click(cx.listener(move |this, _, _, _| {
                                        request_source_build(&this.state, pack_enum, false);
                                    })))
                            })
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
                            .child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("{id_prefix}-imp-{pid_str}")),
                                    !pack.has_official_prebuilt && !pack.installed,
                                    import_guard,
                                    cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let rt_d = rt_dir_import.clone();
                                        let pname = pack_name_import.clone();
                                        std::thread::spawn(move || {
                                            let dialog = rfd::FileDialog::new().set_title(format!("Import {pname}"));
                                            let result = if let RuntimePackId::Speech(engine) = pack_enum {
                                                dialog.pick_file().map(|path| st_models::runtimes::import_speech_file(
                                                    engine, &rt_d, &path))
                                            } else {
                                                dialog.pick_folder().map(|path| import_runtime_folder(pack_enum, &rt_d, &path))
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
                                                    Err(e) => {
                                                        let mut s = st.lock();
                                                        s.push_runtime_log(format!("ERROR: Import failed for {pname}: {e}"));
                                                        s.set_notice(InfoSeverity::Error, e);
                                                    }
                                                }
                                            }
                                        });
                                        cx.notify();
                                    }),
                                )
                                .h(px(26.0))
                                .px(px(9.0))
                                .child("Import..."),
                            )
                            .child(
                                guarded_icon_btn(
                                    t,
                                    SharedString::from(format!("{id_prefix}-ver-{pid_str}")),
                                    "check",
                                    false,
                                    ActionGuard::ready("Verify marker JSON and executable/library files"),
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
                                            if info.ready { InfoSeverity::Success } else { InfoSeverity::Warning },
                                            msg,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .w(px(26.0))
                                .h(px(26.0)),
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
                                .w(px(26.0))
                                .h(px(26.0)),
                            )
                            .child(
                                guarded_icon_btn(
                                    t,
                                    SharedString::from(format!("{id_prefix}-del-{pid_str}")),
                                    "trash",
                                    false,
                                    uninstall_guard,
                                    cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        match uninstall_runtime_pack(pack_enum, &rt_dir_uninst) {
                                            Ok(freed) => {
                                                s.refresh_runtime_packs();
                                                let msg = format!(
                                                    "Removed {pack_name_uninst} (freed {}).",
                                                    fmt_size_mb(freed)
                                                );
                                                s.push_runtime_log(msg.clone());
                                                s.set_notice(InfoSeverity::Info, msg);
                                            }
                                            Err(e) => {
                                                s.push_runtime_log(format!("ERROR: Uninstall failed: {e}"));
                                                s.set_notice(InfoSeverity::Error, e);
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )
                                .w(px(26.0))
                                .h(px(26.0)),
                            ),
                    ),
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
                    .when(pack.has_official_prebuilt, |d| {
                        d.child(source_link(
                            "release",
                            provider.into(),
                            artifact.unwrap_or(release_url),
                        ))
                    })
                    .when(
                        pack.has_official_prebuilt
                            && !blocked
                            && !is_installing
                            && !matches!(pack.state, RuntimePackState::Embedded),
                        |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Download version")
                                    .child(
                                        combo_trigger(
                                            t,
                                            version.unwrap_or_else(|| "Latest".into()),
                                            false,
                                        )
                                        .id(SharedString::from(format!(
                                            "{id_prefix}-version-{pid_str}"
                                        )))
                                        .w(px(155.))
                                        .h(px(28.))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    choose_version(this, pack_enum, ev, win, cx);
                                                },
                                            ),
                                        ),
                                    ),
                            )
                        },
                    ),
            );

        if let Some(prog) = active_prog {
            let pct = prog.fraction();
            let done_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
            let tot_mb = prog.total_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0);
            let spd_mb = prog.speed_bps as f64 / (1024.0 * 1024.0);
            let eta_txt = prog
                .eta_secs
                .map(|s| format!(" · ETA {s}s"))
                .unwrap_or_default();
            let detail = if prog.downloaded_bytes == 0 && prog.total_bytes.is_none() {
                prog.filename.clone()
            } else if tot_mb > 0.0 {
                format!(
                    "{done_mb:.1} MB / {tot_mb:.1} MB · {spd_mb:.1} MB/s · {}s elapsed{eta_txt} · {}",
                    prog.elapsed_secs, prog.filename
                )
            } else {
                format!(
                    "{done_mb:.1} MB · {spd_mb:.1} MB/s · {}s elapsed · {}",
                    prog.elapsed_secs, prog.filename
                )
            };
            let pill = if pct >= 0.999 {
                "Extracting...".into()
            } else if prog.downloaded_bytes == 0 {
                if prog.filename.starts_with("resolving") { "Resolving…".into() } else { "Working…".into() }
            } else {
                format!("{:.0}%", pct * 100.0)
            };
            row = row.child(fluent_download_progress_card(
                t,
                format!("Installing {}", pack.name),
                pill,
                detail,
                pct,
                false,
            ));
        }

        list_card = list_card.child(row);
    }

    out = out.child(list_card);

    if console_open {
        let all_logs_text = logs.join("\n");
        let copy_all_guard = ActionGuard::check(
            !logs.is_empty(),
            "Copy full setup log to clipboard",
            "Setup console is empty",
        );

        let term_bg = if t.is_dark { rgb(0x141414) } else { rgb(0xf6f6f6) };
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
            // Chronological order (oldest -> newest) like a real terminal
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

fn request_source_build(
    state: &Arc<parking_lot::Mutex<crate::state::AppState>>,
    pack: RuntimePackId,
    unavailable: bool,
) {
    let reason = if unavailable {
        "No compatible pack has been published yet. "
    } else {
        ""
    };
    let weak = Arc::downgrade(state);
    let extra = match pack {
        RuntimePackId::Speech(st_core::RustEngine::Kyutai) => {
            " Git, Python 3, CMake and a C++ compiler are also required."
        }
        RuntimePackId::Speech(st_core::RustEngine::CandleWhisper) => {
            " Git and Python 3 are also required."
        }
        _ => "",
    };
    state.lock().request_confirm(
        format!("Build {} locally?", pack.display_name()),
        format!("{reason}Download dependencies and compile a CPU runtime with Cargo and the system compiler.{extra} This can take several minutes and several GB of disk space. A successful build replaces the installed pack."),
        "Build and install", false, move |s| {
            let Some(state) = weak.upgrade() else {return};
            let dir = s.paths.runtimes_dir.clone();
            s.tokio_rt.spawn(async move { spawn_runtime_install(state, pack, dir, true); });
        },
    );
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
                    .map(|(tag, _)| format!("Newest compatible pack · {tag}"))
                    .unwrap_or_else(|| match pack {
                        RuntimePackId::Speech(e) if e.has_source_build() => {
                            "No published pack yet. Use Build or Import.".into()
                        }
                        _ => "No compatible release found for this platform".into(),
                    }),
                items,
            ),
            Err(_) => (
                "Could not load releases. Reopen to retry.".into(),
                Vec::new(),
            ),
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

fn spawn_runtime_install(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    build: bool,
) {
    let cancel = CancellationToken::new();
    let (rt, proxy_url, version) = {
        let mut s = state.lock();
        let key = pack_id.as_str().to_string();
        if s.runtime_installs.contains_key(&key) {
            return;
        }
        s.runtime_console_open = true;
        s.runtime_cancels.insert(key.clone(), cancel.clone());
        s.runtime_installs.insert(
            key,
            st_models::RuntimeInstallProgress {
                pack_id: pack_id.as_str().into(),
                filename: "resolving release...".into(),
                downloaded_bytes: 0,
                total_bytes: None,
                speed_bps: 0,
                elapsed_secs: 0,
                eta_secs: None,
            },
        );
        s.push_runtime_log(format!("Starting install for {}...", pack_id.display_name()));
        let proxy = s.config.proxy.first_proxy_url(&s.config.proxy.asr_downloads);
        (s.tokio_rt.clone(), proxy, s.runtime_versions.get(pack_id.as_str()).cloned())
    };

    let (tx, mut rx) = mpsc::unbounded_channel();
    let st_ev = state.clone();
    let key_ev = pack_id.as_str().to_string();
    rt.spawn(async move {
        while let Some(ev) = rx.recv().await {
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
                RuntimeInstallEvent::Failed(err) if !build && err.starts_with("No published ") => {
                    s.runtime_installs.remove(&key_ev);
                    s.runtime_cancels.remove(&key_ev);
                    s.push_runtime_log(err);
                    if s.pending_confirm.is_none() {
                        drop(s);
                        request_source_build(&st_ev, pack_id, true);
                        continue;
                    }
                    s.set_notice(InfoSeverity::Warning, "No compatible pack published yet. Use Build or Import.");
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
        }
    });

    let st_done = state.clone();
    let tx_fail = tx.clone();
    let key_done = pack_id.as_str().to_string();
    rt.spawn(async move {
        let result = match pack_id {
            RuntimePackId::Speech(engine) if build => {
                st_models::speech_build::build_and_install(engine, &runtimes_dir, cancel, tx).await
            }
            _ => {
                st_models::runtimes::install_runtime_pack_version(
                    pack_id,
                    runtimes_dir,
                    None,
                    proxy_url,
                    cancel,
                    tx,
                    version,
                )
                .await
            }
        };
        if let Err(err) = result {
            if err != "Cancelled" {
                let _ = tx_fail.send(RuntimeInstallEvent::Failed(err));
            } else {
                let mut s = st_done.lock();
                s.runtime_installs.remove(&key_done);
                s.runtime_cancels.remove(&key_done);
                s.notify_ui();
            }
        }
    });
}
