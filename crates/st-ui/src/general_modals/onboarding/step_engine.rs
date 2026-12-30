use super::*;

pub(super) struct StepEngineCtx<'a> {
    pub active_asr_label: &'a str,
    pub kyutai_ready: bool,
    pub model_entries: &'a [st_models::ModelWithStatus],
    pub onnx_ready: bool,
    pub qwen_ready: bool,
    pub rt_dir_path: &'a std::path::Path,
    pub rt_options: &'a [(String, String, ComputeDevice, bool)],
    pub runtimes_dir: &'a str,
    pub sel_model_entry: &'a Option<st_models::ModelWithStatus>,
    pub sel_model_prog: &'a Option<st_models::DownloadProgress>,
    pub sel_pack_info: &'a Option<st_models::RuntimePackInfo>,
    pub sel_pack_prog: &'a Option<st_models::RuntimeInstallProgress>,
    pub trit_ready: bool,
    pub whisper_ready: bool,
}

impl OnboardingWindow {
    pub(super) fn render_step_engine(
        &mut self,
        t: FluentTheme,
        ctx: StepEngineCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        let StepEngineCtx {
            active_asr_label,
            kyutai_ready,
            model_entries,
            onnx_ready,
            qwen_ready,
            rt_dir_path,
            rt_options,
            runtimes_dir,
            sel_model_entry,
            sel_model_prog,
            sel_pack_info,
            sel_pack_prog,
            trit_ready,
            whisper_ready,
        } = ctx;
        let active_asr_label = active_asr_label.to_string();
        let rt_dir_path = rt_dir_path.to_path_buf();
        let runtimes_dir = runtimes_dir.to_string();
        let model_entries = model_entries.to_vec();
        let rt_options = rt_options.to_vec();

        let backend_card = |target: AsrBackendTab,
                            icon: &'static str,
                            title: &'static str,
                            desc: &'static str,
                            ready: bool,
                            cx: &mut Context<Self>| {
            let selected = self.backend == target;
            div()
                .id(SharedString::from(format!("ob-be-{target:?}")))
                .debug_selector(move || format!("ob-be-{target:?}"))
                .flex_1()
                .min_w(px(175.0))
                .p(px(10.0))
                .rounded(px(7.0))
                .bg(if selected {
                    if t.is_dark {
                        rgba(0x22d3ee14)
                    } else {
                        rgba(0x0078d410)
                    }
                } else {
                    t.bg_card
                })
                .border_1()
                .border_color(if selected { t.accent } else { t.border_subtle })
                .cursor_pointer()
                .hover(move |d| d.bg(t.bg_control_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sync_backend_defaults(target);
                    cx.notify();
                }))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(fluent_icon(
                                    icon,
                                    13.0,
                                    if selected { t.accent } else { t.text_secondary },
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(title),
                                ),
                        )
                        .when(ready, |d| d.child(badge(t.success_bg, t.success, "Ready"))),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(desc),
                )
        };

        let choices = div()
            .flex()
            .gap(px(8.0))
            .flex_wrap()
            .child(backend_card(
                AsrBackendTab::WhisperCpp,
                "cpu",
                "whisper.cpp",
                "Offline GGML models (CPU / CUDA / Vulkan / Metal).",
                whisper_ready,
                cx,
            ))
            .child(backend_card(
                AsrBackendTab::OnnxLocal,
                "sparkles",
                "Sherpa ONNX",
                "Fast Parakeet, SenseVoice, Canary & Moonshine packs.",
                onnx_ready,
                cx,
            ))
            .child(backend_card(
                AsrBackendTab::Trit,
                "zap",
                "Trit",
                "Rust local speech engine supporting Moonshine & Whisper.",
                trit_ready,
                cx,
            ))
            .child(backend_card(
                AsrBackendTab::Kyutai,
                "waveform",
                "Kyutai",
                "Low-latency streaming STT model for real-time capture.",
                kyutai_ready,
                cx,
            ))
            .child(backend_card(
                AsrBackendTab::Qwen,
                "globe",
                "Qwen3-ASR",
                "Multilingual recognition for 30 languages & 22 Chinese dialects.",
                qwen_ready,
                cx,
            ))
            .child(backend_card(
                AsrBackendTab::CloudOpenAi,
                "globe",
                "Cloud API",
                "Groq, OpenAI, or custom endpoint (no local GPU).",
                false,
                cx,
            ));

        let setup_panel: Div = if self.backend == AsrBackendTab::CloudOpenAi {
            let preset_btn = |lbl: &'static str,
                              url: &'static str,
                              model: &'static str,
                              id: &'static str,
                              cx: &mut Context<Self>| {
                fluent_btn(t, false)
                    .id(id)
                    .h(px(24.0))
                    .px(px(9.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cloud_url_input
                            .update(cx, |i, cx| i.set_value(url, cx));
                        this.cloud_model_input
                            .update(cx, |i, cx| i.set_value(model, cx));
                        cx.notify();
                    }))
                    .child(lbl)
            };
            group_box(t)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Quick Cloud / OpenAI-Compatible Setup"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(6.0))
                                        .child(preset_btn("Groq", "https://api.groq.com/openai/v1", "whisper-large-v3-turbo", "ob-cl-groq", cx))
                                        .child(preset_btn("OpenAI", "https://api.openai.com/v1", "whisper-1", "ob-cl-oai", cx))
                                        .child(preset_btn("Local Server", "http://127.0.0.1:8000/v1", "whisper-1", "ob-cl-loc", cx)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("Base URL:"))
                                .child(div().flex_1().child(self.cloud_url_input.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("API Key:"))
                                .child(div().flex_1().child(self.cloud_key_input.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("Remote Model:"))
                                .child(div().flex_1().child(self.cloud_model_input.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child("You can test and adjust headers/proxies later in Settings -> STT / ASR."),
                                )
                                .child(
                                    fluent_btn(t, true)
                                        .id("ob-save-cloud")
                                        .h(px(28.0))
                                        .px(px(12.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_cloud_asr_profile(cx);
                                            cx.notify();
                                        }))
                                        .child("Save & Use Cloud Profile"),
                                ),
                        )
        } else {
            let needs_decoder = self.backend == AsrBackendTab::OnnxLocal
                && matches!(self.selected_runtime_id.as_str(), "onnx-cpu" | "onnx-gpu")
                && sel_pack_info.as_ref().is_some_and(|p| p.ready)
                && !self.state.lock().sherpa_decoder_ready();
            let rt_sel_lbl = rt_options
                .iter()
                .find(|(id, _, _, _)| id == &self.selected_runtime_id)
                .map(|(_, lbl, _, _)| lbl.clone())
                .unwrap_or_else(|| "Select runtime…".into());
            let rt_sel_ready = rt_options
                .iter()
                .find(|(id, _, _, _)| id == &self.selected_runtime_id)
                .is_some_and(|(_, _, _, ok)| *ok);
            let rt_dd_opts: Vec<DropdownOption> = rt_options
                .iter()
                .map(|(id, lbl, _, ok)| {
                    DropdownOption::with_sub(
                        id.clone(),
                        lbl.clone(),
                        if *ok { "Ready" } else { "Not installed" },
                        id == &self.selected_runtime_id,
                    )
                })
                .collect();
            let rt_installing = sel_pack_prog.is_some();
            let cuda_selected = self.backend == AsrBackendTab::Kyutai
                && self.selected_runtime_id == st_models::kyutai::INSTALL_ID;
            let cuda_available =
                cuda_selected && kyutai_ready && self.state.lock().kyutai.cuda_worker;
            let rt_can_install = needs_decoder
                || cuda_available
                || sel_pack_info
                    .as_ref()
                    .is_some_and(|p| p.has_official_prebuilt && !p.ready && !rt_installing);
            let rt_install_id = if needs_decoder {
                "sherpa-cpu".to_owned()
            } else {
                self.selected_runtime_id.clone()
            };
            let rt_install_lbl = if needs_decoder {
                "Install Sherpa decoder".to_owned()
            } else if cuda_available {
                format!(
                    "Install CUDA (~{} MB)",
                    st_models::kyutai::DOWNLOAD_BYTES.div_ceil(1_000_000)
                )
            } else {
                sel_pack_info
                    .as_ref()
                    .filter(|p| p.approx_size_mb > 0)
                    .map(|p| format!("Install (~{} MB)", p.approx_size_mb))
                    .unwrap_or_else(|| "Install Runtime".into())
            };
            let rt_guidance: Option<(&str, &str)> =
                st_models::RuntimePackId::from_str_id(&self.selected_runtime_id)
                    .and_then(|id| id.unavailable_guidance())
                    .or_else(|| match self.backend {
                        AsrBackendTab::OnnxLocal if needs_decoder => Some((
                            "Speech recognition needs a Sherpa decoder.",
                            "Install the CPU build to decode speech with the selected ONNX Runtime."
                        )),
                        AsrBackendTab::Kyutai if !rt_sel_ready => {
                            if cuda_available {None} else if cuda_selected {
                                Some((
                                    "The Kyutai GPU worker is missing from this build.",
                                    "Choose CPU or install a package that includes the GPU worker.",
                                ))
                            } else {
                                Some((
                                    "The Kyutai worker is missing beside the desktop app.",
                                    "Use the complete package or run python scripts/build_local.py dev-kyutai.",
                                ))
                            }
                        }
                        _ => None,
                    });
            let rt_dir_for_inst = rt_dir_path.clone();

            let model_dd_opts: Vec<DropdownOption> = model_entries
                .iter()
                .map(|m| {
                    let st_txt = if m.state.is_ready() {
                        "Downloaded".to_string()
                    } else if m.spec.tags.iter().any(|t| t == "recommended") {
                        "Recommended".to_string()
                    } else {
                        "Available".to_string()
                    };
                    DropdownOption::with_sub(
                        m.spec.id.clone(),
                        m.spec.display_name.clone(),
                        st_txt,
                        sel_model_entry
                            .as_ref()
                            .is_some_and(|s| s.spec.id == m.spec.id),
                    )
                })
                .collect();
            let model_lbl = sel_model_entry
                .as_ref()
                .map(|m| m.spec.display_name.clone())
                .unwrap_or_else(|| "No model selected".into());
            let model_ready = sel_model_entry.as_ref().is_some_and(|m| m.state.is_ready());
            let model_downloading = sel_model_prog.is_some();
            let dl_spec = sel_model_entry.as_ref().map(|m| m.spec.clone());
            let dl_id = sel_model_entry.as_ref().map(|m| m.spec.id.clone());
            let can_save_prof = !self.selected_runtime_id.is_empty() && sel_model_entry.is_some();
            let pending_rt = Arc::clone(&self.pending_runtime_pick);
            let pending_mdl = Arc::clone(&self.pending_model_pick);

            group_box(t)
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
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("{} Quick Setup", self.backend.label())),
                                )
                                .child(badge(
                                    if rt_sel_ready && model_ready {
                                        t.success_bg
                                    } else {
                                        t.bg_control
                                    },
                                    if rt_sel_ready && model_ready {
                                        t.success
                                    } else {
                                        t.text_secondary
                                    },
                                    if rt_sel_ready && model_ready {
                                        "Ready to transcribe"
                                    } else {
                                        "Setup needed"
                                    },
                                )),
                        )
                        // Runtime chooser + inline Install
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("1. Runtime:"),
                                )
                                .child(
                                    combo_trigger(t, rt_sel_lbl, false)
                                        .id("ob-rt-cb")
                                        .debug_selector(|| "ob-rt-cb".into())
                                        .w(px(270.0))
                                        .h(px(28.0))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                let pick = Arc::clone(&pending_rt);
                                                let opts = rt_dd_opts.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            300.0,
                                                        ),
                                                        width: 300.0,
                                                        max_height: 260.0,
                                                        searchable: false,
                                                        options: opts,
                                                        on_select: Arc::new(move |val| {
                                                            *pick.lock() = Some(val);
                                                            st_cb.lock().notify_ui();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                )
                                .child(if rt_sel_ready {
                                    badge(t.success_bg, t.success, "Installed").into_any_element()
                                } else if rt_installing {
                                    fluent_btn(t, false)
                                        .id("ob-rt-cancel")
                                        .h(px(26.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(tok) = this.state.lock().runtime_cancels.get(&rt_install_id) {
                                                tok.cancel();
                                            }
                                            cx.notify();
                                        }))
                                        .child("Cancel")
                                        .into_any_element()
                                } else if rt_can_install {
                                    let inst_id = rt_install_id.clone();
                                    fluent_btn(t, true)
                                        .id("ob-rt-install")
                                        .debug_selector(||"ob-rt-install".into())
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if cuda_available {
                                                crate::pages::runtimes_ui::install_kyutai_cuda(this.state.clone(), false);
                                                cx.notify();
                                            } else if let Some(pack_enum) = st_models::RuntimePackId::from_str_id(&inst_id) {
                                                crate::pages::runtimes_ui::spawn_runtime_install(
                                                    this.state.clone(),
                                                    pack_enum,
                                                    rt_dir_for_inst.clone(),
                                                    None,
                                                    None,
                                                );
                                                cx.notify();
                                            }
                                        }))
                                        .child(rt_install_lbl)
                                        .into_any_element()
                                } else {
                                    badge(rgba(0xf59e0b22), t.warning, if self.backend==AsrBackendTab::Kyutai {"Worker missing"} else {"Manual setup"}).into_any_element()
                                }),
                        )
                        .when_some(sel_pack_prog.as_ref(), |d, prog| {
                            d.child(fluent_download_progress_card(
                                t,
                                format!("Installing {}", prog.pack_id),
                                format!("{}%", (prog.fraction() * 100.0).floor() as u32),
                                format!("{} · {}", ob_fmt_bytes(prog.processed_bytes), prog.filename),
                                prog.fraction(),
                                false,
                            ))
                        })
                        .when(!rt_sel_ready && rt_guidance.is_some(), |d| {
                            let (why, next_step) = rt_guidance.unwrap();
                            d.child(
                                div()
                                    .p(px(8.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(0xf59e0b16))
                                    .border_1()
                                    .border_color(rgba(0xf59e0b44))
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(format!("{why} {next_step}")),
                            )
                        })
                        // Model chooser + inline Download
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("2. Model:"),
                                )
                                .child(
                                    combo_trigger(t, model_lbl, false)
                                        .id("ob-mdl-cb")
                                        .debug_selector(|| "ob-mdl-cb".into())
                                        .w(px(270.0))
                                        .h(px(28.0))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                let pick = Arc::clone(&pending_mdl);
                                                let opts = model_dd_opts.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            320.0,
                                                        ),
                                                        width: 320.0,
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: opts,
                                                        on_select: Arc::new(move |val| {
                                                            *pick.lock() = Some(val);
                                                            st_cb.lock().notify_ui();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                )
                                .child(if model_ready {
                                    badge(t.success_bg, t.success, "Downloaded").into_any_element()
                                } else if model_downloading {
                                    let cid = dl_id.clone().unwrap_or_default();
                                    fluent_btn(t, false)
                                        .id("ob-mdl-cancel")
                                        .h(px(26.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(tok) = this.state.lock().download_cancels.get(&cid) {
                                                tok.cancel();
                                            }
                                            cx.notify();
                                        }))
                                        .child("Cancel")
                                        .into_any_element()
                                } else if let Some(spec) = dl_spec.clone() {
                                    fluent_btn(t, !rt_can_install)
                                        .id("ob-mdl-dl")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let st = this.state.clone();
                                            let (dest_dir, mirror, tokio_rt) = {
                                                let mut s = st.lock();
                                                if s.download_cancels.contains_key(&spec.id) {
                                                    return;
                                                }
                                                let dest = s.registry.model_dir_for(&spec);
                                                let m = s.config.huggingface_mirror.clone();
                                                let rt = s.tokio_rt.clone();
                                                let cancel = CancellationToken::new();
                                                s.download_cancels.insert(spec.id.clone(), cancel.clone());
                                                s.set_runtime_notice(InfoSeverity::Info, format!("Downloading {}…", spec.display_name));
                                                (dest, m, (rt, cancel))
                                            };
                                            let spec_cl = spec.clone();
                                            tokio_rt.0.spawn(crate::pages::settings::download_model(
                                                st,
                                                spec_cl,
                                                dest_dir,
                                                mirror,
                                                tokio_rt.1,
                                            ));
                                            cx.notify();
                                        }))
                                        .child("Download Model")
                                        .into_any_element()
                                } else {
                                    badge(t.bg_control, t.text_muted, "Unavailable").into_any_element()
                                }),
                        )
                        .when_some(sel_model_prog.as_ref(), |d, prog| {
                            d.child(fluent_download_progress_card(
                                t,
                                format!("Downloading {}", prog.model_id),
                                format!("{}%", (prog.fraction() * 100.0).floor() as u32),
                                format!(
                                    "{} / {}",
                                    ob_fmt_bytes(prog.downloaded_bytes),
                                    ob_fmt_bytes(prog.total_bytes.unwrap_or(0))
                                ),
                                prog.fraction(),
                                false,
                            ))
                        })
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
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(format!("Storage: {runtimes_dir}")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            fluent_btn(t, false)
                                                .id("ob-go-asr")
                                                .h(px(26.0))
                                                .px(px(9.0))
                                                .on_click(cx.listener(|this, _, _, _| {
                                                    let s = this.state.lock();
                                                    let _ = s.ui_tx.send(
                                                        UiEvent::OpenSettingsSection(
                                                            SettingsSection::SpeechAsr,
                                                        ),
                                                    );
                                                    let _ = s.ui_tx.send(UiEvent::ShowMainWindow);
                                                }))
                                                .child("Full Settings"),
                                        )
                                        .child(
                                            guarded_btn(
                                                t,
                                                "ob-save-local-prof",
                                                true,
                                                ActionGuard::check(
                                                    can_save_prof,
                                                    "Save this runtime and model as your active ASR profile",
                                                    "Select both a runtime and a model first",
                                                ),
                                                cx.listener(|this, _, _, cx| {
                                                    this.save_local_asr_profile();
                                                    this.state.lock().set_notice(
                                                        InfoSeverity::Success,
                                                        "Speech profile saved and selected.",
                                                    );
                                                    cx.notify();
                                                }),
                                            )
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .child("Save as Active Profile"),
                                        ),
                                ),
                        )
        };

        div()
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
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Choose & set up your speech engine"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(format!("Current active profile: {active_asr_label}")),
                    ),
            )
            .child(choices)
            .child(setup_panel)
    }
}
