//! Runtime selection, decoder requirements and per-profile device controls.
use super::*;

pub(super) fn render(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    selected_prof: &AsrEngineProfile,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let tab = selected_prof.backend;
    let cur_rt = selected_prof.runtime_pack_id.clone();
    let is_gpu = selected_prof.params.device != ComputeDevice::Cpu;
    let (gpu_hint, rt_options, needs_decoder, installing_decoder, system_only) = {
        let s = app.state.lock();
        let hint = s.telemetry_snapshot.primary_gpu().map(|g| {
            if let Some(vram) = g.vram_total_mb {
                format!("{} ({:.1} GB VRAM)", g.name, vram as f64 / 1024.0)
            } else {
                g.name.clone()
            }
        });
        (
            hint,
            s.asr_profile_runtime_options(tab),
            tab == AsrBackendTab::OnnxLocal && !s.sherpa_decoder_ready(),
            s.runtime_cancels.contains_key("sherpa-cpu"),
            s.config.runtime_resolution_mode == st_core::RuntimeResolutionMode::System,
        )
    };
    let shared =
        tab == AsrBackendTab::OnnxLocal && matches!(cur_rt.as_str(), "onnx-cpu" | "onnx-gpu");
    let selected_rt = rt_options.iter().find(|(id, _, _, _)| id == &cur_rt);
    let rt_missing = cur_rt.trim().is_empty() || selected_rt.is_none();
    let rt_ready = selected_rt.is_some_and(|(_, _, _, ok)| *ok);
    let rt_label = selected_rt
        .map(|(_, lbl, _, _)| lbl.clone())
        .unwrap_or_else(|| "Select runtime (required)…".into());
    let rt_dropdown_opts: Vec<DropdownOption> = rt_options
        .iter()
        .map(|(id, lbl, _, ok)| {
            DropdownOption::with_sub(
                id.clone(),
                lbl.clone(),
                if *ok {
                    "Ready"
                } else if needs_decoder && matches!(id.as_str(), "onnx-cpu" | "onnx-gpu") {
                    "Needs Sherpa decoder"
                } else {
                    "Not installed"
                },
                id == &cur_rt,
            )
        })
        .collect();
    let pid_rt = selected_prof.id.clone();
    let pid_cpu = selected_prof.id.clone();
    let pid_gpu = selected_prof.id.clone();

    div()
        .locate(app, t, "compute-device")
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .w(px(120.0))
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("Runtime (required):"),
                )
                .child(
                    combo_trigger(t, rt_label, false)
                        .id("asr-prof-runtime-cb")
                        .debug_selector(|| "asr-prof-runtime-cb".into())
                        .w(px(280.0))
                        .h(px(28.0))
                        .when(rt_missing, |el| el.border_color(t.warning))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                let pid_cb = pid_rt.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            310.0,
                                        ),
                                        width: 310.0,
                                        max_height: 280.0,
                                        searchable: false,
                                        options: rt_dropdown_opts.clone(),
                                        on_select: Arc::new(move |val| {
                                            let mut s = st_cb.lock();
                                            select_runtime(&mut s, &pid_cb, &val);
                                            s.notify_ui();
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(if rt_missing {
                    badge(rgba(0xf59e0b24), t.warning, "Required")
                } else if rt_ready {
                    badge(t.success_bg, t.success, "Ready")
                } else {
                    badge(rgba(0xf59e0b24), t.warning, if shared && needs_decoder { "Needs decoder" } else { "Not installed" })
                })
                .when_some(gpu_hint, |r, hint| {
                    r.child(
                        div()
                            .pl(px(4.0))
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(format!("Detected: {hint}")),
                    )
                }),
        )
        .when(rt_missing, |col| {
            col.child(
                div()
                    .pl(px(130.0))
                    .text_size(px(11.0))
                    .text_color(t.warning)
                    .child("Choose a runtime above before this profile can be used for transcription."),
            )
        })
        .when(shared && !rt_missing, |col| {
            let hint = if needs_decoder && system_only {
                "Add sherpa-onnx-offline to PATH or enable managed runtimes."
            } else if needs_decoder {
                "Install Sherpa ONNX (CPU) for audio decoding. The selected ONNX Runtime runs the model."
            } else if cur_rt == "onnx-gpu" {
                "The managed GPU pack includes CUDA and cuDNN. Requires a compatible NVIDIA driver."
            } else {
                "Uses the Sherpa decoder with the selected ONNX Runtime CPU library."
            };
            col.child(div().pl(px(130.)).flex().items_center().gap(px(8.)).text_size(px(11.))
                .text_color(if needs_decoder { t.warning } else { t.text_secondary })
                .child(div().flex_1().child(hint))
                .when(needs_decoder && !system_only, |row| row.child(
                    guarded_btn(t, "asr-install-decoder", false,
                        ActionGuard::check(!installing_decoder,"Install Sherpa ONNX (CPU)", "Installation in progress"),
                        cx.listener(|this, _, _, cx| {
                            crate::pages::runtimes_ui::install_dependency(this, st_models::RuntimePackId::SherpaCpu);
                            cx.notify();
                        }))
                    .debug_selector(|| "asr-install-decoder".into())
                    .child(if installing_decoder { "Installing…" } else { "Install decoder" })
                )))
        })
        .when(!rt_missing && !rt_ready && !(shared && needs_decoder), |col| {
            col.child(
                div()
                    .pl(px(130.0))
                    .text_size(px(11.0))
                    .text_color(t.warning)
                    .child("This runtime is not ready yet. Install or verify it in the Runtime Packs card above."),
            )
        })
        .when(tab == AsrBackendTab::Trit && cur_rt == "trit", |col| {
            col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(120.0))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child("Execution device:"),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "asr-prof-dev-cpu",
                            !is_gpu,
                            ActionGuard::check(
                                rt_ready,
                                "Run Trit on CPU",
                                "Install Trit above first",
                            ),
                            cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid_cpu) {
                                    p.params.device = ComputeDevice::Cpu;
                                    s.save_all();
                                }
                                cx.notify();
                            }),
                        )
                        .debug_selector(|| "asr-dev-cpu".into())
                        .h(px(26.0))
                        .px(px(10.0))
                        .child("CPU"),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "asr-prof-dev-gpu",
                            is_gpu,
                            ActionGuard::check(
                                rt_ready,
                                "Run Trit on GPU",
                                "Install Trit above first",
                            ),
                            cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid_gpu) {
                                    p.params.device = ComputeDevice::Gpu;
                                    s.save_all();
                                }
                                cx.notify();
                            }),
                        )
                        .debug_selector(|| "asr-dev-gpu".into())
                        .h(px(26.0))
                        .px(px(10.0))
                        .child("GPU"),
                    ),
            )
        })
}

fn select_runtime(s: &mut crate::state::AppState, profile: &str, id: &str) {
    let Some(tab) = s
        .profiles
        .asr_profiles
        .iter()
        .find(|p| p.id == profile)
        .map(|p| p.backend)
    else {
        return;
    };
    let Some((_, _, device, _)) = s
        .asr_profile_runtime_options(tab)
        .into_iter()
        .find(|opt| opt.0 == id)
    else {
        return;
    };
    let Some(p) = s.profiles.asr_profiles.iter_mut().find(|p| p.id == profile) else {
        return;
    };
    p.runtime_pack_id = id.to_owned();
    if tab == AsrBackendTab::OnnxLocal {
        if let Some(provider) = st_models::sherpa::Provider::available()
            .iter()
            .find(|pr| pr.pack().as_str() == id)
        {
            provider.select(&mut p.params);
        }
    } else {
        p.params.device = device;
    }
    let key = match tab {
        AsrBackendTab::OnnxLocal => Some("asr-rt:sherpa"),
        AsrBackendTab::Kyutai => Some("kyutai"),
        _ => None,
    };
    if let Some(key) = key {
        s.selected_runtime_cards
            .insert(key.to_owned(), id.to_owned());
        s.expanded_runtime_packs.insert(id.to_owned());
    }
    s.save_all();
}
