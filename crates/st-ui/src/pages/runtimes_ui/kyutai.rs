use super::*;

pub(super) fn kyutai_card(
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
    let cuda_dir = st_models::kyutai::cuda_dir(&root_dir);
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
            Some(
                "Install the full package or run python scripts/build_local.py dev-kyutai for a local build.",
            ),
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
                                    s.set_runtime_notice(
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
                                                            install_kyutai_cuda(state, true);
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
                                                            install_kyutai_cuda(state, true);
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
                                        s.set_runtime_notice(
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
            s.push_runtime_log("Removing Kyutai CUDA...");
            s.notify_ui();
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
                                p.runtime_pack_id="kyutai-cpu".into();
                            }
                        }
                        s.save_all();
                    }
                }
                match result {
                    Ok(()) => s.set_runtime_notice(InfoSeverity::Info, "Removed Kyutai CUDA."),
                    Err(err) => s.set_runtime_notice(
                        InfoSeverity::Error,
                        format!("Could not remove Kyutai CUDA. {err}"),
                    ),
                }
            });
        },
    );
}

pub(crate) fn install_kyutai_cuda(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    select_profile: bool,
) {
    use st_models::kyutai::{self, INSTALL_ID};
    let token = CancellationToken::new();
    let (rt, root, proxy, profile) = {
        let mut s = state.lock();
        if s.runtime_cancels.contains_key(INSTALL_ID) {
            return;
        }
        s.runtime_cancels.insert(INSTALL_ID.into(), token.clone());
        s.push_runtime_log("Starting install for Kyutai CUDA...");
        s.notify_ui();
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
                if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|p| {
                    select_profile && p.id == profile && p.backend == st_core::AsrBackendTab::Kyutai
                }) {
                    p.params.device = st_core::ComputeDevice::Gpu;
                    p.runtime_pack_id = INSTALL_ID.into();
                    s.save_all();
                }
                s.set_runtime_notice(InfoSeverity::Success, "Kyutai CUDA is ready.");
            }
            Ok(()) => s.set_runtime_notice(
                InfoSeverity::Warning,
                "Check the current runtime folder for Kyutai CUDA.",
            ),
            Err(_) if token.is_cancelled() => {
                s.set_runtime_notice(InfoSeverity::Info, "CUDA installation cancelled.")
            }
            Err(err) => s.set_runtime_notice(
                InfoSeverity::Error,
                format!("Could not install Kyutai CUDA. {err}"),
            ),
        }
        s.notify_ui();
    });
}
