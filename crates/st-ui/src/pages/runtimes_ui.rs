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
    install_runtime_pack, pack_dir, uninstall_runtime_pack, verify_runtime_pack,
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
                .gap(px(8.0))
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
                                    let mut s = this.state.lock();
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
                .gap(px(10.0))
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
                        .w(px(210.0))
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
                                .map(|m| {
                                    DropdownOption::simple(
                                        m.as_str(),
                                        m.label(),
                                        m == cur,
                                    )
                                })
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

/// Renders manageable external runtime packs (optionally filtered to `"whisper"` or `"onnx"`).
pub fn render_runtime_packs_section(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    backend_filter: Option<&str>,
    id_prefix: &'static str,
    show_dir_card: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (packs, installs, rt_dir, logs, console_open) = {
        let s = app.state.lock();
        let filtered: Vec<_> = s
            .runtime_packs
            .iter()
            .filter(|p| backend_filter.map(|b| p.backend == b).unwrap_or(true))
            .cloned()
            .collect();
        (
            filtered,
            s.runtime_installs.clone(),
            s.paths.runtimes_dir.clone(),
            s.runtime_logs.iter().cloned().collect::<Vec<_>>(),
            s.runtime_console_open,
        )
    };

    let mut out = div().w_full().flex().flex_col().gap(px(10.0));
    if show_dir_card {
        out = out.child(render_runtime_directory_card(app, t, id_prefix, cx));
    }

    // Section header + Verify All / Log Console toggle
    out = out.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child(match backend_filter {
                                Some("whisper") => "whisper.cpp Runtime Packs",
                                Some("onnx") => "ONNX Runtime Packs",
                                _ => "Separate Model Runtime Packs",
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child("Kept outside the main executable so the app stays small. Install only the backend packs you need."),
                    ),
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
                                    format!("Verified runtime packs: {ready_cnt} ready."),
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

    for pack in packs {
        let Some(pack_enum) = RuntimePackId::from_str_id(&pack.id) else {
            continue;
        };
        let pid_str = pack.id.clone();
        let active_prog = installs.get(&pack.id).cloned();
        let is_installing = active_prog.is_some();

        let (status_bg, status_fg, status_lbl): (Rgba, Rgba, String) = match &pack.state {
            RuntimePackState::Installed {
                version,
                size_bytes,
                marker_verified,
                ..
            } => (
                t.success_bg,
                t.success,
                if *marker_verified {
                    format!("Installed · {version} ({})", fmt_size_mb(*size_bytes))
                } else {
                    format!("Detected ({})", fmt_size_mb(*size_bytes))
                },
            ),
            RuntimePackState::SystemDetected { .. } => {
                (rgba(0x22d3ee1f), t.accent, "System PATH".into())
            }
            RuntimePackState::Embedded => (t.success_bg, t.success, "Built into binary".into()),
            RuntimePackState::MissingFiles { .. } => {
                (rgba(0xf59e0b24), t.warning, "Missing files".into())
            }
            RuntimePackState::NotInstalled => (
                t.bg_control,
                t.text_muted,
                format!("Not installed (~{} MB)", pack.approx_size_mb),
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
            !is_installing && !matches!(pack.state, RuntimePackState::Embedded),
            "Download and install the latest official release archive for this OS/CPU",
            if is_installing {
                "Installation already in progress"
            } else {
                "Runtime is already compiled into this binary"
            },
        );
        let import_guard = ActionGuard::check(
            !is_installing && !matches!(pack.state, RuntimePackState::Embedded),
            "Import an already-unpacked local runtime folder",
            if is_installing {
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
        let pid_cancel = pid_str.clone();
        let pack_name_uninst = pack.name.clone();
        let pack_name_verify = pack.name.clone();
        let pack_name_import = pack.name.clone();

        let mut card = group_box(t)
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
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
                                    .child(format!("Folder: {}", pack.path)),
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
                                        !pack.installed,
                                        install_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            spawn_runtime_install(
                                                this.state.clone(),
                                                pack_enum,
                                                rt_dir_install.clone(),
                                                None,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .child(if pack.installed { "Update" } else { "Install" }),
                                )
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
                                    false,
                                    import_guard,
                                    cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let rt_d = rt_dir_import.clone();
                                        let pname = pack_name_import.clone();
                                        std::thread::spawn(move || {
                                            let picked = rfd::FileDialog::new()
                                                .set_title(format!("Import Local Folder for {pname}"))
                                                .pick_folder();
                                            if let Some(src_dir) = picked {
                                                match import_runtime_folder(pack_enum, &rt_d, &src_dir) {
                                                    Ok(marker) => {
                                                        let mut s = st.lock();
                                                        s.refresh_runtime_packs();
                                                        s.push_runtime_log(format!(
                                                            "Imported {pname} from {} ({}).",
                                                            src_dir.display(),
                                                            marker.primary_file
                                                        ));
                                                        s.set_notice(
                                                            InfoSeverity::Success,
                                                            format!("Imported {pname} successfully."),
                                                        );
                                                    }
                                                    Err(e) => {
                                                        let mut s = st.lock();
                                                        s.push_runtime_log(format!("Import failed for {pname}: {e}"));
                                                        s.set_notice(InfoSeverity::Error, e);
                                                    }
                                                }
                                            }
                                        });
                                        cx.notify();
                                    }),
                                )
                                .h(px(26.0))
                                .px(px(8.0))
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
                                    SharedString::from(format!("{id_prefix}-rel-{pid_str}")),
                                    "globe",
                                    false,
                                    ActionGuard::ready("Open official GitHub Releases page"),
                                    move |_, _, _| {
                                        let _ = open::that(&rel_url);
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
                                                s.push_runtime_log(format!("Uninstall failed: {e}"));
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
            );

        if let Some(prog) = active_prog {
            let pct = prog.fraction();
            let done_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
            let tot_mb = prog.total_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0);
            let spd_mb = prog.speed_bps as f64 / (1024.0 * 1024.0);
            let eta_txt = prog
                .eta_secs
                .map(|s| format!(" · ETA {}s", s))
                .unwrap_or_default();
            let detail = if tot_mb > 0.0 {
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
                "Connecting...".into()
            } else {
                format!("{:.0}%", pct * 100.0)
            };
            card = card.child(fluent_download_progress_card(
                t,
                format!("Installing {}", pack.name),
                pill,
                detail,
                pct,
                false,
            ));
        }

        out = out.child(card);
    }

    if console_open {
        let mut log_box = div()
            .id(SharedString::from(format!("{id_prefix}-rt-console-log")))
            .track_scroll(&app.runtime_log_scroll_handle)
            .w_full()
            .max_h(px(140.0))
            .overflow_y_scroll()
            .rounded(px(5.0))
            .bg(t.bg_input)
            .border_1()
            .border_color(t.border_subtle)
            .p(px(8.0))
            .pr(px(14.0))
            .flex()
            .flex_col()
            .gap(px(2.0));
        if logs.is_empty() {
            log_box = log_box.child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child("No runtime setup activity yet."),
            );
        } else {
            for line in logs.iter().rev().take(40) {
                log_box = log_box.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(line.clone()),
                );
            }
        }
        out = out.child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Runtime Setup Console"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("{id_prefix}-rt-log-clear")))
                                .h(px(22.0))
                                .px(px(8.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().runtime_logs.clear();
                                    cx.notify();
                                }))
                                .child("Clear"),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .w_full()
                        .child(log_box)
                        .child(fluent_v_scrollbar(t, &app.runtime_log_scroll_handle)),
                ),
        );
    }

    out
}

fn spawn_runtime_install(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    custom_url: Option<String>,
) {
    let cancel = CancellationToken::new();
    let (rt, proxy_url) = {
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
        (s.tokio_rt.clone(), proxy)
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
                        format!(
                            "Installed {} ({}).",
                            pack_id.display_name(),
                            marker.version
                        ),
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
        }
    });

    let st_done = state.clone();
    let tx_fail = tx.clone();
    let key_done = pack_id.as_str().to_string();
    rt.spawn(async move {
        if let Err(err) =
            install_runtime_pack(pack_id, runtimes_dir, custom_url, proxy_url, cancel, tx).await
        {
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
