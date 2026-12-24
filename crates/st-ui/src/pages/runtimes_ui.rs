use super::settings_search::Locate;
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

/// Renders manageable external runtime packs in a sleek grouped card + copyable terminal console.
pub fn render_runtime_packs_section(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    backend_filter: Option<&str>,
    id_prefix: &'static str,
    show_dir_card: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    if backend_filter == Some("kyutai") {
        return kyutai_card(app, t, cx);
    }
    let (packs, installs, rt_dir, logs, console_open, auto_scroll, system_only, gpu_hint) = {
        let s = app.state.lock();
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
        let hint = s.telemetry_snapshot.primary_gpu().map(|g| {
            if let Some(vram) = g.vram_total_mb {
                format!(
                    "Detected GPU: {} ({:.1} GB VRAM)",
                    g.name,
                    vram as f64 / 1024.0
                )
            } else {
                format!("Detected GPU: {}", g.name)
            }
        });
        (
            filtered,
            s.runtime_installs.clone(),
            s.paths.runtimes_dir.clone(),
            s.runtime_logs.iter().cloned().collect::<Vec<_>>(),
            s.runtime_console_open,
            s.runtime_log_autoscroll,
            s.config.runtime_resolution_mode == RuntimeResolutionMode::System,
            hint,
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

    // Determine active compute device label for unified Runtime & Compute Device header
    let active_device_badge: Option<(String, bool)> = {
        let s = app.state.lock();
        let sel = s
            .profiles
            .asr_profiles
            .iter()
            .find(|x| x.id == s.settings_selected_asr_profile_id);
        match backend_filter {
            Some("whisper") => {
                let is_gpu = sel.is_some_and(|x| x.params.device != st_core::ComputeDevice::Cpu);
                let ready = if is_gpu {
                    packs.iter().any(|p| p.id != "whisper-cpu" && p.ready)
                } else {
                    packs.iter().any(|p| p.id == "whisper-cpu" && p.ready)
                };
                if sel.is_none() {
                    Some(("No profile selected".into(), false))
                } else if is_gpu {
                    Some((
                        if ready {
                            "Active: GPU"
                        } else {
                            "GPU · Not installed"
                        }
                        .into(),
                        ready,
                    ))
                } else {
                    Some((
                        if ready {
                            "Active: CPU"
                        } else {
                            "CPU · Not installed"
                        }
                        .into(),
                        ready,
                    ))
                }
            }
            Some("sherpa") => {
                if let Some(p) = sel.filter(|x| x.backend == st_core::AsrBackendTab::OnnxLocal) {
                    let prov = st_models::sherpa::Provider::selected(&p.params);
                    let ready = packs
                        .iter()
                        .any(|pk| pk.id == prov.pack().as_str() && pk.ready);
                    Some((
                        if ready {
                            format!("Active: {}", prov.label())
                        } else {
                            format!("{} · Not installed", prov.label())
                        },
                        ready,
                    ))
                } else if ready_count > 0 {
                    Some(("Click a ready runtime to pair".into(), false))
                } else {
                    Some(("No runtime installed".into(), false))
                }
            }
            Some("trit") => {
                let trit_ok = s.rust_runtimes.contains_key(&st_core::RustEngine::Trit);
                if let Some(p) = sel.filter(|x| x.backend == st_core::AsrBackendTab::Trit) {
                    let lbl = if p.params.device == st_core::ComputeDevice::Cpu {
                        "CPU"
                    } else {
                        "GPU"
                    };
                    Some((
                        if trit_ok {
                            format!("Active: {lbl}")
                        } else {
                            "Not installed".into()
                        },
                        trit_ok,
                    ))
                } else {
                    Some((
                        if trit_ok {
                            "Ready".into()
                        } else {
                            "Not installed".into()
                        },
                        trit_ok,
                    ))
                }
            }
            Some("onnx") => {
                let is_gpu = s.config.tts_studio.compute_device != st_core::ComputeDevice::Cpu;
                let ready = packs
                    .iter()
                    .any(|pk| (pk.id == "onnx-gpu") == is_gpu && pk.ready);
                Some((
                    if is_gpu {
                        if ready {
                            "Active: GPU"
                        } else {
                            "GPU · Not installed"
                        }
                    } else if ready {
                        "Active: CPU"
                    } else {
                        "CPU · Not installed"
                    }
                    .into(),
                    ready,
                ))
            }
            _ => None,
        }
    };

    let mut out = div().w_full().flex().flex_col().gap(px(10.0));

    // Unified Runtime & Compute Device Card (header + selectable device rows)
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
                .flex_col()
                .gap(px(6.0))
                .child(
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
                                        .locate(app, t, "compute-device")
                                        .child(match backend_filter {
                                            Some("whisper") => "Runtime & Compute Device",
                                            Some("sherpa") => "Runtime & Compute Device (ONNX)",
                                            Some("onnx") => "ONNX Runtime & Compute Device",
                                            Some("pocket-tts") => "Pocket TTS Runtime",
                                            Some("qwen") => "Qwen3-ASR Runtime",
                                            Some("trit") => "Trit Runtime & Compute Device",
                                            _ => "Runtime Packs",
                                        }),
                                )
                                .when_some(active_device_badge, |d, (label, ok)| {
                                    d.child(badge(
                                        if ok { t.success_bg } else { t.bg_control },
                                        if ok { t.success } else { t.text_muted },
                                        label,
                                    ))
                                })
                                .child(badge(t.bg_control, t.text_secondary, summary_text)),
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
                                        ActionGuard::ready(
                                            "Rescan all managed runtime pack markers and files",
                                        ),
                                        cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.refresh_runtime_packs();
                                            let ready_cnt =
                                                s.runtime_packs.iter().filter(|p| p.ready).count();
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
                )
                .when(
                    matches!(backend_filter, Some("whisper") | Some("sherpa") | Some("trit")),
                    |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(fluent_icon("cpu", 11.0, t.text_muted))
                                .child(gpu_hint.unwrap_or_else(|| {
                                    "No dedicated GPU detected — CPU is recommended.".into()
                                })),
                        )
                    },
                ),
        );

    let last_idx = packs.len().saturating_sub(1);
    for (idx, pack) in packs.into_iter().enumerate() {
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

        let (dot_col, status_bg, status_fg, status_lbl): (Rgba, Rgba, Rgba, String) = match &pack
            .state
        {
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
            RuntimePackState::MissingFiles { .. } => (
                t.warning,
                rgba(0xf59e0b24),
                t.warning,
                "Missing files".into(),
            ),
            RuntimePackState::NotInstalled => (
                t.text_muted,
                t.bg_control,
                t.text_muted,
                if pack.has_official_prebuilt {
                    if pack.approx_size_mb == 0 {
                        "Not installed".into()
                    } else {
                        format!("Not installed (~{} MB)", pack.approx_size_mb)
                    }
                } else {
                    "Not installed".into()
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
            pack.has_official_prebuilt
                && !blocked
                && !is_installing
                && !matches!(pack.state, RuntimePackState::Embedded),
            "Download the selected release for this OS and processor",
            if blocked {
                "Switch to Auto or App only to install a managed runtime"
            } else if !pack.has_official_prebuilt {
                "No managed release archive is currently available for this platform"
            } else if is_installing {
                "Installation already in progress"
            } else {
                "Runtime is already compiled into this binary"
            },
        );
        let import_guard = ActionGuard::check(
            !blocked && !is_installing && !matches!(pack.state, RuntimePackState::Embedded),
            if speech {
                "Import an HTTPS archive, local ZIP or executable"
            } else {
                "Import an HTTPS archive or an extracted folder"
            },
            if blocked {
                "Switch to Auto or App only to import"
            } else if is_installing {
                "Installation already in progress"
            } else {
                "Runtime is already compiled into this binary"
            },
        );

        let rt_dir_install = rt_dir.clone();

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
        let pack_name_install = pack.name.clone();
        let installed = matches!(pack.state, RuntimePackState::Installed { .. });
        let install_version = version.clone();
        let install_dir = rt_dir_install.clone();

        // Pair ready runtime packs directly with the active compute device selector.
        let pairing: Option<(
            bool,
            st_core::AsrBackendTab,
            Option<st_models::sherpa::Provider>,
            bool,
        )> = {
            let s = app.state.lock();
            match (backend_filter, pack_enum) {
                (Some("sherpa"), p) if p.backend() == "sherpa" => {
                    let target = match p {
                        RuntimePackId::SherpaCpu => st_models::sherpa::Provider::Cpu,
                        RuntimePackId::SherpaCuda12 => st_models::sherpa::Provider::Cuda12,
                        RuntimePackId::SherpaCuda13 => st_models::sherpa::Provider::Cuda13,
                        RuntimePackId::SherpaDirectMl => st_models::sherpa::Provider::DirectMl,
                        RuntimePackId::SherpaOpenVino => st_models::sherpa::Provider::OpenVino,
                        _ => st_models::sherpa::Provider::Cpu,
                    };
                    let sel = s
                        .profiles
                        .asr_profiles
                        .iter()
                        .find(|x| x.id == s.settings_selected_asr_profile_id)
                        .or_else(|| {
                            s.profiles
                                .asr_profiles
                                .iter()
                                .find(|x| x.backend == st_core::AsrBackendTab::OnnxLocal)
                        });
                    let cur = sel.map(|x| st_models::sherpa::Provider::selected(&x.params));
                    Some((
                        cur == Some(target),
                        st_core::AsrBackendTab::OnnxLocal,
                        Some(target),
                        false,
                    ))
                }
                (Some("whisper"), p) if p.backend() == "whisper" => {
                    let sel = s
                        .profiles
                        .asr_profiles
                        .iter()
                        .find(|x| x.id == s.settings_selected_asr_profile_id)
                        .or_else(|| {
                            s.profiles
                                .asr_profiles
                                .iter()
                                .find(|x| x.backend == st_core::AsrBackendTab::WhisperCpp)
                        });
                    let is_gpu =
                        sel.is_some_and(|x| x.params.device != st_core::ComputeDevice::Cpu);
                    let pack_is_gpu = p != RuntimePackId::WhisperCpu;
                    Some((
                        is_gpu == pack_is_gpu,
                        st_core::AsrBackendTab::WhisperCpp,
                        None,
                        pack_is_gpu,
                    ))
                }
                (Some("onnx"), p) if p.backend() == "onnx" => {
                    let is_gpu = s.config.tts_studio.compute_device != st_core::ComputeDevice::Cpu;
                    let pack_is_gpu = p == RuntimePackId::OnnxGpu;
                    Some((
                        is_gpu == pack_is_gpu,
                        st_core::AsrBackendTab::OnnxLocal,
                        None,
                        pack_is_gpu,
                    ))
                }
                _ => None,
            }
        };

        let is_selected_active = pairing.is_some_and(|(active, ..)| active && pack.ready);
        let radio_selector: Option<String> =
            pairing.and_then(|(_, tab_target, sherpa_prov, want_gpu)| {
                if let Some(prov) = sherpa_prov {
                    Some(format!("asr-onnx-{}", prov.label()))
                } else if tab_target == st_core::AsrBackendTab::WhisperCpp {
                    if want_gpu {
                        Some("asr-dev-gpu".into())
                    } else {
                        Some("asr-dev-cpu".into())
                    }
                } else {
                    None
                }
            });
        let mut row = div()
            .id(SharedString::from(format!("{id_prefix}-row-{pid_str}")))
            .when_some(radio_selector, |d, sel_id| d.debug_selector(move || sel_id.clone()))
            .px(px(14.0))
            .py(px(11.0))
            .when(idx < last_idx, |d| {
                d.border_b_1().border_color(t.border_subtle)
            })
            .when(is_selected_active, |d| d.border_l_2().border_color(t.accent))
            .bg(if is_selected_active {
                if t.is_dark {
                    rgba(0x22d3ee12)
                } else {
                    rgba(0x0078d410)
                }
            } else if pack.ready {
                if t.is_dark {
                    rgba(0x22d3ee04)
                } else {
                    rgba(0x0078d404)
                }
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
                            .child(if pairing.is_some() {
                                div()
                                    .mt(px(2.0))
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .flex_shrink_0()
                                    .rounded(px(999.0))
                                    .border_1()
                                    .border_color(if is_selected_active {
                                        t.accent
                                    } else if pack.ready {
                                        t.border_control
                                    } else {
                                        t.border_subtle
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(is_selected_active, |d| {
                                        d.child(
                                            div()
                                                .w(px(8.0))
                                                .h(px(8.0))
                                                .rounded(px(999.0))
                                                .bg(t.accent),
                                        )
                                    })
                            } else {
                                div()
                                    .mt(px(5.0))
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .flex_shrink_0()
                                    .rounded(px(999.0))
                                    .bg(dot_col)
                            })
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
                                            .truncate()
                                            .child(pack.path.clone()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .when_some(pairing, |d, (is_active, tab_target, sherpa_prov, want_gpu)| {
                                if !pack.ready {
                                    return d;
                                }
                                if is_active {
                                    return d.child(badge(t.success_bg, t.success, "Active"));
                                }
                                let is_onnx_shared = backend_filter == Some("onnx");
                                d.child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!("{id_prefix}-use-{pid_str}")))
                                        .h(px(26.0))
                                        .px(px(9.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            {
                                                let mut s = this.state.lock();
                                                if is_onnx_shared {
                                                    s.config.tts_studio.compute_device = if want_gpu {
                                                        st_core::ComputeDevice::Gpu
                                                    } else {
                                                        st_core::ComputeDevice::Cpu
                                                    };
                                                } else if let Some(prov) = sherpa_prov {
                                                    let sel = s.settings_selected_asr_profile_id.clone();
                                                    if let Some(prof) = s.profiles.asr_profiles.iter_mut().find(|p| p.id == sel && p.backend == st_core::AsrBackendTab::OnnxLocal) {
                                                        prov.select(&mut prof.params);
                                                    }
                                                } else {
                                                    let sel = s.settings_selected_asr_profile_id.clone();
                                                    if let Some(prof) = s.profiles.asr_profiles.iter_mut().find(|p| p.id == sel && p.backend == tab_target) {
                                                        prof.params.device = if want_gpu {
                                                            st_core::ComputeDevice::Gpu
                                                        } else {
                                                            st_core::ComputeDevice::Cpu
                                                        };
                                                    }
                                                }
                                                s.save_all();
                                            }
                                            cx.notify();
                                        }))
                                        .child("Use"),
                                )
                            })
                            .when(pack.has_official_prebuilt && !is_installing, |d| {
                                d.child(
                                    guarded_btn(
                                        t,
                                        SharedString::from(format!("{id_prefix}-inst-{pid_str}")),
                                        pack.has_official_prebuilt
                                            && !blocked
                                            && !is_installing
                                            && !matches!(pack.state, RuntimePackState::Embedded),
                                        install_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            let st = this.state.clone();
                                            let title = pack_name_install.clone();
                                            let version = install_version.clone().unwrap_or_else(|| "Latest".into());
                                            let dir = install_dir.clone();
                                            let installed_version = pack.version.clone();
                                            let (rt, proxy) = {
                                                let s = st.lock();
                                                (
                                                    s.tokio_rt.clone(),
                                                    s.config.proxy.first_proxy_url(&s.config.proxy.asr_downloads),
                                                )
                                            };
                                            rt.spawn(async move {
                                                // Only the selected managed folder can be replaced. A
                                                // system install or another device's pack is independent.
                                                match has_runtime_files(&dir, pack_enum).await {
                                                    Ok(false) => {
                                                        let release = if pinned {format!("version {version}")} else {"the latest compatible release".into()};
                                                        let size = if pack.approx_size_mb > 0 {format!(" Estimated download size is {} MB.",pack.approx_size_mb)} else {String::new()};
                                                        let state=Arc::downgrade(&st);
                                                        st.lock().request_confirm(
                                                            format!("Install {title}?"),
                                                            format!("Download and install {release} in the managed runtimes folder?{size}"),
                                                            "Install", false,
                                                            move |s| {
                                                                let Some(state)=state.upgrade() else {return};
                                                                let dir=dir.clone();
                                                                s.tokio_rt.spawn(async move {spawn_runtime_install(state,pack_enum,dir,None,None);});
                                                            },
                                                        );
                                                        return;
                                                    }
                                                    Err(err) => {
                                                        st.lock().set_notice(InfoSeverity::Error, format!("Cannot inspect the {title} folder. {err}"));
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
                                                            st.lock().set_notice(InfoSeverity::Warning, format!("Could not check compatible runtime releases: {err}"));
                                                            return;
                                                        }
                                                    }
                                                };
                                                let latest = releases.first().map(|(tag, _)| tag.clone());
                                                if !pinned && latest.is_none() {
                                                    st.lock().set_notice(InfoSeverity::Warning, "No compatible release for this platform.");
                                                    return;
                                                }
                                                if !pinned && installed && installed_version == latest {
                                                    st.lock().set_notice(InfoSeverity::Success, format!("{title} is up to date."));
                                                    return;
                                                }
                                                let update_available = installed
                                                    && installed_version.as_ref().is_some_and(|current| {
                                                        releases.iter().position(|(tag, _)| tag == current).is_some_and(|index| index > 0)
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
                                                    format!("Download {title} version {version} and replace the managed runtime files?")
                                                } else if update_available {
                                                    format!("A newer compatible {title} release ({}) is available. Replace the installed runtime?", latest.as_deref().unwrap_or_default())
                                                } else {
                                                    format!("Replace the existing files in the {title} folder with the latest compatible release?")
                                                };
                                                let state = Arc::downgrade(&st);
                                                st.lock().request_confirm(
                                                    prompt,
                                                    body,
                                                    action,
                                                    false,
                                                    move |s| {
                                                        let Some(state) = state.upgrade() else {return};
                                                        let dir = dir.clone();
                                                        s.tokio_rt.spawn(async move {
                                                            spawn_runtime_install(state, pack_enum, dir, None, None);
                                                        });
                                                    },
                                                );
                                            });
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .debug_selector(move || {
                                        format!("runtime-install-{}", pack_enum.as_str())
                                    })
                                    .child(if pinned { "Install version" } else if installed { "Check for update" } else { "Install" }),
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
                                        fluent_btn(t, !pack.installed)
                                            .id(SharedString::from(format!(
                                                "{id_prefix}-build-{pid_str}"
                                            )))
                                            .debug_selector(move || {
                                                format!("runtime-build-{}", pack_enum.as_str())
                                            })
                                            .h(px(26.))
                                            .px(px(9.))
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
                            .when(is_installing, |d| {
                                d.child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!(
                                            "{id_prefix}-cncl-{pid_cancel}"
                                        )))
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
                                        this.runtime_dialog =
                                            Some(RuntimeDialog::Import(pack_enum));
                                        this.settings_dialog_scroll = ScrollHandle::new();
                                        this.runtime_url_input
                                            .update(cx, |input, cx| input.set_value("", cx));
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
                                        let state=Arc::downgrade(&this.state);
                                        let root=rt_dir_uninst.clone();
                                        this.state.lock().request_confirm(
                                            format!("Delete {pack_name_uninst}?"),
                                            "Remove this runtime from the managed runtimes folder? Downloaded models and other runtimes will be kept.",
                                            "Delete", true,
                                            move |s| {
                                                let Some(state)=state.upgrade() else {return};
                                                let root=root.clone();
                                                s.tokio_rt.spawn_blocking(move ||{
                                                    let result=uninstall_runtime_pack(pack_enum,&root);
                                                    let mut s=state.lock();
                                                    match result{
                                                        Ok(freed)=>{
                                                            s.refresh_runtime_packs();
                                                            let msg=format!("Removed {} (freed {}).",pack_enum.display_name(),fmt_size_mb(freed));
                                                            s.push_runtime_log(msg.clone());
                                                            s.set_notice(InfoSeverity::Info,msg);
                                                        }
                                                        Err(err)=>s.set_notice(InfoSeverity::Error,err),
                                                    }
                                                });
                                            }
                                        );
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
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child(div().flex_shrink_0().whitespace_nowrap().child("Download version"))
                                    .child(
                                        combo_trigger(
                                            t,
                                            version.unwrap_or_else(|| "Latest".into()),
                                            false,
                                        )
                                        .id(SharedString::from(format!(
                                            "{id_prefix}-version-{pid_str}"
                                        )))
                                        .w(px(190.))
                                        .flex_shrink_0()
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
            row = row.child(install_progress_card(t, &pack.name, &prog));
        }

        list_card = list_card.child(row);
    }

    // Embedded CPU / GPU execution device chooser directly inside the Trit runtime card
    if backend_filter == Some("trit") {
        let (trit_ready, sel_id, is_gpu) = {
            let s = app.state.lock();
            let trit_ok = s.rust_runtimes.contains_key(&st_core::RustEngine::Trit);
            let sel = s.profiles.asr_profiles.iter().find(|p| {
                p.id == s.settings_selected_asr_profile_id
                    && p.backend == st_core::AsrBackendTab::Trit
            });
            (
                trit_ok,
                sel.map(|p| p.id.clone()),
                sel.is_some_and(|p| p.params.device != st_core::ComputeDevice::Cpu),
            )
        };
        let can_pick = trit_ready && sel_id.is_some();
        let reason = if !trit_ready {
            "Install Trit above first"
        } else {
            "Add a Trit profile below to bind a device"
        };
        let choices = [
            (
                "asr-dev-cpu",
                "CPU",
                "Runs strictly on CPU.",
                st_core::ComputeDevice::Cpu,
                !is_gpu && sel_id.is_some(),
            ),
            (
                "asr-dev-gpu",
                "GPU",
                "Uses a compatible GPU adapter. Short clips may fall back to CPU.",
                st_core::ComputeDevice::Gpu,
                is_gpu && sel_id.is_some(),
            ),
        ];
        list_card = list_card.child(
            div()
                .px(px(14.0))
                .py(px(10.0))
                .border_t_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Execution Device"),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .flex_wrap()
                        .children(choices.into_iter().map(|(id, label, desc, dev, active)| {
                            let prof_id = sel_id.clone();
                            guarded_btn(
                                t,
                                id,
                                active,
                                ActionGuard::check(can_pick, desc, reason),
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(ref pid) = prof_id {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == *pid) {
                                            p.params.device = dev.clone();
                                            s.save_all();
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .debug_selector(move || id.into())
                            .flex_1()
                            .min_w(px(180.0))
                            .h(px(34.0))
                            .justify_center()
                            .child(fluent_icon(
                                if label == "GPU" { "zap" } else { "cpu" },
                                13.0,
                                if active { t.accent_text } else { t.text_secondary },
                            ))
                            .child(label)
                        })),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(if trit_ready {
                            "Trit ships CPU and GPU support in one binary. Select the preferred execution device for the active profile."
                        } else {
                            "Install Trit above to choose CPU or GPU execution."
                        }),
                ),
        );
    }

    out = out.child(list_card);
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

fn spawn_runtime_install(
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
    let (cpu, availability, progress, busy, sel_id, is_gpu) = {
        let s = app.state.lock();
        let sel = s.profiles.asr_profiles.iter().find(|p| {
            p.id == s.settings_selected_asr_profile_id
                && p.backend == st_core::AsrBackendTab::Kyutai
        });
        (
            s.rust_runtimes.contains_key(&st_core::RustEngine::Kyutai),
            s.kyutai,
            s.runtime_installs.get(INSTALL_ID).cloned(),
            s.runtime_cancels.contains_key(INSTALL_ID),
            sel.map(|p| p.id.clone()),
            sel.is_some_and(|p| p.params.device != st_core::ComputeDevice::Cpu),
        )
    };
    let message = if !cpu {
        "The Kyutai worker is missing. Reinstall Speech Translate or build the worker from source."
            .to_owned()
    } else if METAL_PLATFORM {
        "CPU and Apple Metal are bundled. Choose a device below.".to_owned()
    } else if availability.gpu_ready {
        "CPU is bundled and NVIDIA CUDA is installed.".to_owned()
    } else if availability.cuda_worker {
        format!(
            "CPU is bundled. CUDA requires an NVIDIA GPU with compute capability 8.0 or newer. Download size is {} MB.",
            DOWNLOAD_BYTES.div_ceil(1_000_000)
        )
    } else {
        "This build includes CPU support only.".to_owned()
    };
    let installing = progress.is_some();
    let action = div().flex().items_center().gap_2()
    .when(CUDA_PLATFORM && availability.cuda_installed, |d| {
        d.child(guarded_icon_btn(t,"kyutai-delete","trash",false,
            ActionGuard::check(!busy,"Delete Kyutai CUDA","Wait for the current operation to finish."),
            cx.listener(|this,_,_,cx|{
                let state=Arc::downgrade(&this.state);
                this.state.lock().request_confirm(
                    "Delete Kyutai CUDA?",
                    "Remove the downloaded NVIDIA libraries and switch Kyutai profiles to CPU? Your models, NVIDIA driver and other runtimes will be kept.",
                    "Delete",true, move |s|{
                        let Some(state)=state.upgrade() else {return};
                        if s.runtime_cancels.contains_key(INSTALL_ID){return;}
                        s.runtime_cancels.insert(INSTALL_ID.into(),CancellationToken::new());
                        let root=s.paths.runtimes_dir.clone();
                        s.tokio_rt.spawn(async move {
                            let result=st_asr::remove_kyutai_cuda(&root).await;
                            let availability=st_models::kyutai::Availability::inspect(&root);
                            let mut s=state.lock();
                            s.runtime_cancels.remove(INSTALL_ID);
                            if s.paths.runtimes_dir==root {
                                s.kyutai=availability;
                                if !availability.gpu_ready {
                                    for p in &mut s.profiles.asr_profiles {
                                        if p.backend==st_core::AsrBackendTab::Kyutai {p.params.device=st_core::ComputeDevice::Cpu;}
                                    }
                                    s.save_all();
                                }
                            }
                            match result{
                                Ok(())=>s.set_notice(InfoSeverity::Info,"Removed Kyutai CUDA."),
                                Err(err)=>s.set_notice(InfoSeverity::Error,format!("Could not remove Kyutai CUDA. {err}")),
                            }
                        });
                    });
                cx.notify();
            })).debug_selector(||"kyutai-delete".into()))
    }).when(CUDA_PLATFORM && !availability.gpu_ready && (!busy || installing), |d| {
        d.child(
            guarded_btn(
                t,
                "kyutai-install",
                !installing,
                ActionGuard::check(
                    installing || (cpu && availability.cuda_worker),
                    "Manage NVIDIA libraries for Kyutai",
                    "The bundled Kyutai worker is missing.",
                ),
                cx.listener(move |this, _, _, cx| {
                    if installing {
                        if let Some(token) = this.state.lock().runtime_cancels.get(INSTALL_ID) {
                            token.cancel();
                        }
                    } else {
                        let state=Arc::downgrade(&this.state);
                        this.state.lock().request_confirm(
                            "Install Kyutai CUDA?",
                            format!("Download {} MB of NVIDIA libraries, test the GPU and use it for this Kyutai profile?",DOWNLOAD_BYTES.div_ceil(1_000_000)),
                            "Install", false,
                            move |s| {
                                if let Some(state)=state.upgrade(){
                                    s.tokio_rt.spawn(async move { install_kyutai_cuda(state); });
                                }
                            },
                        );
                    }
                    cx.notify();
                }),
            )
            .child(if installing {
                "Cancel"
            } else {
                "Install CUDA and use GPU"
            }),
        )
    });
    let gpu_ready = if METAL_PLATFORM {
        cpu
    } else {
        availability.gpu_ready
    };
    let active_label = if sel_id.is_none() {
        "No profile selected"
    } else if is_gpu {
        if gpu_ready {
            "Active: GPU"
        } else {
            "GPU · Not installed"
        }
    } else if cpu {
        "Active: CPU"
    } else {
        "CPU · Missing"
    };
    let active_ok = sel_id.is_some() && if is_gpu { gpu_ready } else { cpu };
    let radio_dot = |active: bool, ready: bool| {
        div()
            .w(px(16.0))
            .h(px(16.0))
            .flex_shrink_0()
            .rounded(px(999.0))
            .border_1()
            .border_color(if active {
                t.accent
            } else if ready {
                t.border_control
            } else {
                t.border_subtle
            })
            .flex()
            .items_center()
            .justify_center()
            .when(active, |d| {
                d.child(div().w(px(8.0)).h(px(8.0)).rounded(px(999.0)).bg(t.accent))
            })
    };
    let cpu_active = sel_id.is_some() && !is_gpu && cpu;
    let gpu_active = sel_id.is_some() && is_gpu && gpu_ready;
    let cpu_pid = sel_id.clone();
    let gpu_pid = sel_id.clone();
    let gpu_title = if METAL_PLATFORM {
        "GPU · Apple Metal"
    } else {
        "GPU · NVIDIA CUDA 12"
    };
    let can_pick_cpu = cpu && sel_id.is_some();
    let can_pick_gpu = gpu_ready && sel_id.is_some();

    div().child(
        group_box(t)
            .id("kyutai-runtime")
            .debug_selector(|| "kyutai-runtime".into())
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
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Kyutai Runtime & Compute Device"),
                        )
                        .child(badge(
                            if active_ok { t.success_bg } else { t.bg_control },
                            if active_ok { t.success } else { t.text_muted },
                            active_label,
                        )),
                ),
        )
        .child(
            div()
                .id("kyutai-dev-cpu")
                .debug_selector(|| "asr-dev-cpu".into())
                .px(px(14.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .when(cpu_active, |d| d.border_l_2().border_color(t.accent))
                .bg(if cpu_active {
                    if t.is_dark { rgba(0x22d3ee12) } else { rgba(0x0078d410) }
                } else {
                    rgba(0x00000000)
                })
                .when(can_pick_cpu, |d| {
                    d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ref pid) = cpu_pid {
                            let mut s = this.state.lock();
                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == *pid) {
                                p.params.device = st_core::ComputeDevice::Cpu;
                                s.save_all();
                            }
                        }
                        cx.notify();
                    }))
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(radio_dot(cpu_active, cpu))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child("CPU · Bundled Worker"),
                                        )
                                        .child(badge(
                                            if cpu { t.success_bg } else { t.bg_control },
                                            if cpu { t.success } else { t.text_muted },
                                            if cpu { "Ready" } else { "Missing" },
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .child("Bundled local streaming worker. No extra downloads required."),
                                ),
                        ),
                )
                .when(cpu_active, |d| {
                    d.child(badge(t.success_bg, t.success, "Active"))
                }),
        )
        .child(
            div()
                .id("kyutai-dev-gpu")
                .debug_selector(|| "asr-dev-gpu".into())
                .px(px(14.0))
                .py(px(10.0))
                .when(gpu_active, |d| d.border_l_2().border_color(t.accent))
                .bg(if gpu_active {
                    if t.is_dark { rgba(0x22d3ee12) } else { rgba(0x0078d410) }
                } else {
                    rgba(0x00000000)
                })
                .when(can_pick_gpu, |d| {
                    d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ref pid) = gpu_pid {
                            let mut s = this.state.lock();
                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == *pid) {
                                p.params.device = st_core::ComputeDevice::Gpu;
                                s.save_all();
                            }
                        }
                        cx.notify();
                    }))
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(radio_dot(gpu_active, gpu_ready))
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
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child(gpu_title),
                                        )
                                        .child(badge(
                                            if gpu_ready { t.success_bg } else { t.bg_control },
                                            if gpu_ready { t.success } else { t.text_muted },
                                            if gpu_ready { "Ready" } else { "Not installed" },
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .child(message),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(gpu_active, |d| {
                            d.child(badge(t.success_bg, t.success, "Active"))
                        })
                        .child(action),
                ),
        )
        .when_some(progress, |d, p| {
            d.child(
                div()
                    .px(px(14.0))
                    .pb(px(10.0))
                    .child(install_progress_card(t, "Kyutai CUDA", &p)),
            )
        }),
    )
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
