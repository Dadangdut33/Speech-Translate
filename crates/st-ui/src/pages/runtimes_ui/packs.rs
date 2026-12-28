use super::*;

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
        Some("espeak") => "eSpeak NG Phonemizer",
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
