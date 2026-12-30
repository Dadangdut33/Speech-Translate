use super::*;
use st_core::S2sSpeakSource;

pub(super) struct StepTtsCtx<'a> {
    pub s2s_enabled: bool,
    pub speak_source: S2sSpeakSource,
    pub interrupt_previous: bool,
    pub out_dev_lbl: &'a str,
    pub out_dev_opts: &'a [DropdownOption],
    pub active_tts_label: &'a str,
    pub system_voice: &'a str,
    pub pocket_model: &'a str,
    pub pocket_voice: &'a str,
    pub pocket_ready: bool,
    pub kokoro_ready: bool,
    pub piper_ready: bool,
    pub cloud_tts_ready: bool,
    pub tts_rt_options: &'a [(String, String, ComputeDevice, bool)],
    pub sel_tts_pack_info: &'a Option<st_models::RuntimePackInfo>,
    pub sel_tts_pack_prog: &'a Option<st_models::RuntimeInstallProgress>,
    pub tts_model_entries: &'a [st_models::ModelWithStatus],
    pub sel_tts_model_entry: &'a Option<st_models::ModelWithStatus>,
    pub sel_tts_model_prog: &'a Option<st_models::DownloadProgress>,
    pub runtimes_dir: &'a str,
    pub rt_dir_path: &'a std::path::Path,
}

impl OnboardingWindow {
    pub(super) fn render_step_tts(
        &mut self,
        t: FluentTheme,
        ctx: StepTtsCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        let out_dev_lbl = ctx.out_dev_lbl.to_string();
        let out_dev_opts = ctx.out_dev_opts.to_vec();
        let rt_dir_path = ctx.rt_dir_path.to_path_buf();
        let runtimes_dir = ctx.runtimes_dir.to_string();
        let tts_rt_options = ctx.tts_rt_options.to_vec();
        let tts_model_entries = ctx.tts_model_entries.to_vec();

        let tts_card = |target: TtsBackendTab,
                        icon: &'static str,
                        title: &'static str,
                        desc: &'static str,
                        ready: bool,
                        cx: &mut Context<Self>| {
            let selected = self.tts_engine == target;
            div()
                .id(SharedString::from(format!("ob-tts-{target:?}")))
                .debug_selector(move || format!("ob-tts-{target:?}"))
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
                    this.sync_tts_defaults(target);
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

        let engine_grid = div()
            .flex()
            .gap(px(8.0))
            .flex_wrap()
            .child(tts_card(
                TtsBackendTab::System,
                "speaker",
                "System Voice",
                "Built-in OS speech synthesis with zero downloads.",
                true,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Pocket,
                "zap",
                "Pocket TTS",
                "Offline CPU neural speech synthesis by Kyutai.",
                ctx.pocket_ready,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Kokoro,
                "sparkles",
                "Kokoro-ONNX",
                "High-quality local ONNX voices (CPU / GPU).",
                ctx.kokoro_ready,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Piper,
                "cpu",
                "Piper-TTS",
                "Lightweight multi-language local ONNX voices.",
                ctx.piper_ready,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Cloud,
                "globe",
                "Cloud TTS",
                "OpenAI, ElevenLabs, or compatible TTS API.",
                ctx.cloud_tts_ready,
                cx,
            ));

        let open_full_tts_btn = |id: &'static str, cx: &mut Context<Self>| {
            fluent_btn(t, false)
                .id(id)
                .h(px(26.0))
                .px(px(9.0))
                .on_click(cx.listener(|this, _, _, _| {
                    let s = this.state.lock();
                    let _ = s
                        .ui_tx
                        .send(UiEvent::OpenSettingsSection(SettingsSection::TtsS2s));
                    let _ = s.ui_tx.send(UiEvent::ShowMainWindow);
                }))
                .child("Full Settings")
        };

        // Engine-specific Quick Setup panel (mirrors Step 1: Speech Engine)
        let setup_panel: Div = match self.tts_engine {
            TtsBackendTab::System => {
                const SYS_VOICES: &[&str] = &[
                    "OS Default Speech Voice",
                    #[cfg(target_os = "windows")]
                    "Microsoft David Desktop (EN-US)",
                    #[cfg(target_os = "windows")]
                    "Microsoft Zira Desktop (EN-US)",
                    #[cfg(target_os = "windows")]
                    "Microsoft Haruka Desktop (JA-JP)",
                    #[cfg(target_os = "macos")]
                    "macOS Samantha / Siri",
                    #[cfg(target_os = "linux")]
                    "Linux speech-dispatcher / espeak-ng",
                ];
                let sys_opts: Vec<DropdownOption> = SYS_VOICES
                    .iter()
                    .map(|v| DropdownOption::simple(*v, *v, ctx.system_voice == *v))
                    .collect();
                group_box(t)
                    .debug_selector(|| "ob-tts-setup-panel".into())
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
                                    .child("System Voice Quick Setup"),
                            )
                            .child(badge(t.success_bg, t.success, "Built-in · Ready")),
                    )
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
                                    .child("System voice:"),
                            )
                            .child(
                                combo_trigger(t, ctx.system_voice.to_string(), false)
                                    .id("ob-tts-sys-voice-cb")
                                    .w(px(270.0))
                                    .h(px(28.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                            cx.stop_propagation();
                                            let st = this.state.clone();
                                            let st_cb = st.clone();
                                            let opts = sys_opts.clone();
                                            DropdownPopupWindow::open(
                                                st,
                                                DropdownRequest {
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        300.0,
                                                    ),
                                                    width: 300.0,
                                                    max_height: 240.0,
                                                    searchable: true,
                                                    options: opts,
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.tts_studio.system_voice =
                                                            val.clone();
                                                        if let Some(p) = s
                                                            .profiles
                                                            .tts_profiles
                                                            .iter_mut()
                                                            .find(|p| {
                                                                p.engine == TtsBackendTab::System
                                                            })
                                                        {
                                                            p.settings.system_voice = val.clone();
                                                            p.voice = val;
                                                        }
                                                        s.save_all();
                                                        s.notify_ui();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            ),
                    )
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
                                    .child("No runtime or model download needed. Adjust rate and pitch in Full Settings."),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(open_full_tts_btn("ob-tts-full-sys", cx))
                                    .child(
                                        fluent_btn(t, true)
                                            .id("ob-tts-save-local")
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.save_local_tts_profile();
                                                this.state.lock().set_notice(
                                                    InfoSeverity::Success,
                                                    "System TTS profile saved and set active.",
                                                );
                                                cx.notify();
                                            }))
                                            .child("Save as Active Profile"),
                                    ),
                            ),
                    )
            }
            TtsBackendTab::Cloud => {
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
                            this.tts_cloud_url_input
                                .update(cx, |i, cx| i.set_value(url, cx));
                            this.tts_cloud_model_input
                                .update(cx, |i, cx| i.set_value(model, cx));
                            cx.notify();
                        }))
                        .child(lbl)
                };
                group_box(t)
                    .debug_selector(|| "ob-tts-setup-panel".into())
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
                                    .child("Quick Cloud TTS API Setup"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(preset_btn(
                                        "OpenAI TTS",
                                        "https://api.openai.com/v1",
                                        "gpt-4o-mini-tts",
                                        "ob-tts-cl-oai",
                                        cx,
                                    ))
                                    .child(preset_btn(
                                        "ElevenLabs",
                                        "https://api.elevenlabs.io/v1",
                                        "eleven_multilingual_v2",
                                        "ob-tts-cl-el",
                                        cx,
                                    ))
                                    .child(preset_btn(
                                        "Local Server",
                                        "http://127.0.0.1:8880/v1",
                                        "kokoro",
                                        "ob-tts-cl-loc",
                                        cx,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(110.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Base URL:"),
                            )
                            .child(div().flex_1().child(self.tts_cloud_url_input.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(110.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("API Key:"),
                            )
                            .child(div().flex_1().child(self.tts_cloud_key_input.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(110.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Model:"),
                            )
                            .child(div().flex_1().child(self.tts_cloud_model_input.clone())),
                    )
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
                                    .child("Adjust voice, stability, and proxy rules later in Settings -> TTS / S2S."),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(open_full_tts_btn("ob-tts-full-cloud", cx))
                                    .child(
                                        fluent_btn(t, true)
                                            .id("ob-tts-save-cloud")
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.save_cloud_tts_profile(cx);
                                                cx.notify();
                                            }))
                                            .child("Save & Use Cloud Profile"),
                                    ),
                            ),
                    )
            }
            // Local neural TTS engines: Pocket TTS, Kokoro-ONNX, Piper-TTS
            local_engine => {
                let is_pocket = local_engine == TtsBackendTab::Pocket;
                let rt_sel_lbl = tts_rt_options
                    .iter()
                    .find(|(id, _, _, _)| id == &self.selected_tts_runtime_id)
                    .map(|(_, lbl, _, _)| lbl.clone())
                    .unwrap_or_else(|| "Select runtime…".into());
                let rt_sel_ready = tts_rt_options
                    .iter()
                    .find(|(id, _, _, _)| id == &self.selected_tts_runtime_id)
                    .is_some_and(|(_, _, _, ok)| *ok);
                let rt_dd_opts: Vec<DropdownOption> = tts_rt_options
                    .iter()
                    .map(|(id, lbl, _, ok)| {
                        DropdownOption::with_sub(
                            id.clone(),
                            lbl.clone(),
                            if *ok { "Ready" } else { "Not installed" },
                            id == &self.selected_tts_runtime_id,
                        )
                    })
                    .collect();
                let rt_installing = ctx.sel_tts_pack_prog.is_some();
                let rt_can_install = ctx
                    .sel_tts_pack_info
                    .as_ref()
                    .is_some_and(|p| p.has_official_prebuilt && !p.ready && !rt_installing);
                let rt_install_id = self.selected_tts_runtime_id.clone();
                let rt_install_lbl = ctx
                    .sel_tts_pack_info
                    .as_ref()
                    .filter(|p| p.approx_size_mb > 0)
                    .map(|p| format!("Install (~{} MB)", p.approx_size_mb))
                    .unwrap_or_else(|| "Install Runtime".into());
                let rt_guidance =
                    st_models::RuntimePackId::from_str_id(&self.selected_tts_runtime_id)
                        .and_then(|id| id.unavailable_guidance());
                let rt_dir_for_inst = rt_dir_path.clone();
                let pending_rt = Arc::clone(&self.pending_tts_runtime_pick);

                let model_ready = if is_pocket {
                    rt_sel_ready
                } else {
                    ctx.sel_tts_model_entry
                        .as_ref()
                        .is_some_and(|m| m.state.is_ready())
                };
                let can_save_prof = !self.selected_tts_runtime_id.is_empty()
                    && (is_pocket || ctx.sel_tts_model_entry.is_some());

                // Row 2: Pocket language/voice OR ONNX model dropdown + inline Download
                let step2_row: Div = if is_pocket {
                    use st_tts::pocket::{MODELS, VOICES, default_voice};
                    let pocket_models: Vec<_> = MODELS
                        .iter()
                        .map(|&(id, name)| DropdownOption::simple(id, name, ctx.pocket_model == id))
                        .collect();
                    let cur_model_lbl = MODELS
                        .iter()
                        .find(|(id, _)| *id == ctx.pocket_model)
                        .map_or("English (default)", |(_, name)| *name);
                    let recommended = default_voice(ctx.pocket_model);
                    let voice_opts: Vec<_> = VOICES
                        .iter()
                        .map(|&id| {
                            DropdownOption::simple(
                                id,
                                if id == recommended {
                                    format!("{id} (default)")
                                } else {
                                    id.into()
                                },
                                ctx.pocket_voice == id,
                            )
                        })
                        .collect();
                    div().flex().flex_col().gap(px(8.0)).child(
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
                                    .child("2. Model & Voice:"),
                            )
                            .child(
                                combo_trigger(t, cur_model_lbl, false)
                                    .id("ob-tts-pocket-mdl-cb")
                                    .debug_selector(|| "ob-tts-mdl-cb".into())
                                    .w(px(195.0))
                                    .h(px(28.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                            cx.stop_propagation();
                                            let st = this.state.clone();
                                            let st_cb = st.clone();
                                            let opts = pocket_models.clone();
                                            DropdownPopupWindow::open(
                                                st,
                                                DropdownRequest {
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        240.0,
                                                    ),
                                                    width: 240.0,
                                                    max_height: 280.0,
                                                    searchable: true,
                                                    options: opts,
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        let next_voice = if s
                                                            .config
                                                            .tts_studio
                                                            .pocket_voice
                                                            == default_voice(
                                                                &s.config.tts_studio.pocket_model,
                                                            )
                                                            || !VOICES.contains(
                                                                &s.config
                                                                    .tts_studio
                                                                    .pocket_voice
                                                                    .as_str(),
                                                            ) {
                                                            default_voice(&val).to_string()
                                                        } else {
                                                            s.config.tts_studio.pocket_voice.clone()
                                                        };
                                                        s.config.tts_studio.pocket_model =
                                                            val.clone();
                                                        s.config.tts_studio.pocket_voice =
                                                            next_voice.clone();
                                                        if let Some(p) = s
                                                            .profiles
                                                            .tts_profiles
                                                            .iter_mut()
                                                            .find(|p| {
                                                                p.engine == TtsBackendTab::Pocket
                                                            })
                                                        {
                                                            p.model_id = format!("pocket-{val}");
                                                            p.settings.pocket_model = val;
                                                            p.settings.pocket_voice =
                                                                next_voice.clone();
                                                            p.voice = next_voice;
                                                        }
                                                        s.save_all();
                                                        s.notify_ui();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                            .child(
                                combo_trigger(t, ctx.pocket_voice.to_string(), false)
                                    .id("ob-tts-pocket-voice-cb")
                                    .w(px(140.0))
                                    .h(px(28.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                            cx.stop_propagation();
                                            let st = this.state.clone();
                                            let st_cb = st.clone();
                                            let opts = voice_opts.clone();
                                            DropdownPopupWindow::open(
                                                st,
                                                DropdownRequest {
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        200.0,
                                                    ),
                                                    width: 200.0,
                                                    max_height: 260.0,
                                                    searchable: true,
                                                    options: opts,
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.tts_studio.pocket_voice =
                                                            val.clone();
                                                        if let Some(p) = s
                                                            .profiles
                                                            .tts_profiles
                                                            .iter_mut()
                                                            .find(|p| {
                                                                p.engine == TtsBackendTab::Pocket
                                                            })
                                                        {
                                                            p.settings.pocket_voice = val.clone();
                                                            p.voice = val;
                                                        }
                                                        s.save_all();
                                                        s.notify_ui();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                            .child(badge(
                                t.bg_control,
                                t.text_secondary,
                                "Auto-downloads on first use",
                            )),
                    )
                } else {
                    let model_dd_opts: Vec<DropdownOption> = tts_model_entries
                        .iter()
                        .map(|m| {
                            let st_txt = if m.state.is_ready() {
                                "Downloaded".to_string()
                            } else if m.spec.tags.iter().any(|t| t == "recommended") {
                                "Recommended".to_string()
                            } else {
                                format!("~{} MB", m.spec.size_mb)
                            };
                            DropdownOption::with_sub(
                                m.spec.id.clone(),
                                m.spec.display_name.clone(),
                                st_txt,
                                ctx.sel_tts_model_entry
                                    .as_ref()
                                    .is_some_and(|s| s.spec.id == m.spec.id),
                            )
                        })
                        .collect();
                    let model_lbl = ctx
                        .sel_tts_model_entry
                        .as_ref()
                        .map(|m| m.spec.display_name.clone())
                        .unwrap_or_else(|| "No model selected".into());
                    let model_downloading = ctx.sel_tts_model_prog.is_some();
                    let dl_spec = ctx.sel_tts_model_entry.as_ref().map(|m| m.spec.clone());
                    let dl_id = ctx.sel_tts_model_entry.as_ref().map(|m| m.spec.id.clone());
                    let pending_mdl = Arc::clone(&self.pending_tts_model_pick);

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
                                .child("2. Voice Model:"),
                        )
                        .child(
                            combo_trigger(t, model_lbl, false)
                                .id("ob-tts-mdl-cb")
                                .debug_selector(|| "ob-tts-mdl-cb".into())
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
                                                max_height: 260.0,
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
                                .id("ob-tts-mdl-cancel")
                                .h(px(26.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(tok) = this.state.lock().download_cancels.get(&cid)
                                    {
                                        tok.cancel();
                                    }
                                    cx.notify();
                                }))
                                .child("Cancel")
                                .into_any_element()
                        } else if let Some(spec) = dl_spec {
                            fluent_btn(t, !rt_can_install)
                                .id("ob-tts-mdl-dl")
                                .debug_selector(|| "ob-tts-mdl-dl".into())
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
                                        s.set_runtime_notice(
                                            InfoSeverity::Info,
                                            format!("Downloading {}…", spec.display_name),
                                        );
                                        (dest, m, (rt, cancel))
                                    };
                                    let spec_cl = spec.clone();
                                    tokio_rt.0.spawn(crate::pages::settings::download_model(
                                        st, spec_cl, dest_dir, mirror, tokio_rt.1,
                                    ));
                                    cx.notify();
                                }))
                                .child("Download Model")
                                .into_any_element()
                        } else {
                            badge(t.bg_control, t.text_muted, "Unavailable").into_any_element()
                        })
                };

                group_box(t)
                    .debug_selector(|| "ob-tts-setup-panel".into())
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
                                    .child(format!("{} Quick Setup", local_engine.label())),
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
                                    "Ready to speak"
                                } else {
                                    "Setup needed"
                                },
                            )),
                    )
                    // 1. Runtime chooser + inline Install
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
                                    .id("ob-tts-rt-cb")
                                    .debug_selector(|| "ob-tts-rt-cb".into())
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
                                                    max_height: 240.0,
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
                                let cid = rt_install_id.clone();
                                fluent_btn(t, false)
                                    .id("ob-tts-rt-cancel")
                                    .h(px(26.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(tok) =
                                            this.state.lock().runtime_cancels.get(&cid)
                                        {
                                            tok.cancel();
                                        }
                                        cx.notify();
                                    }))
                                    .child("Cancel")
                                    .into_any_element()
                            } else if rt_can_install {
                                let inst_id = rt_install_id.clone();
                                fluent_btn(t, true)
                                    .id("ob-tts-rt-install")
                                    .debug_selector(|| "ob-tts-rt-install".into())
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(pack_enum) =
                                            st_models::RuntimePackId::from_str_id(&inst_id)
                                        {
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
                                badge(rgba(0xf59e0b22), t.warning, "Manual setup")
                                    .into_any_element()
                            }),
                    )
                    .when_some(ctx.sel_tts_pack_prog.as_ref(), |d, prog| {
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
                    // 2. Model / Voice row
                    .child(step2_row)
                    .when_some(ctx.sel_tts_model_prog.as_ref(), |d, prog| {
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
                                    .child(open_full_tts_btn("ob-tts-full-local", cx))
                                    .child(
                                        guarded_btn(
                                            t,
                                            "ob-tts-save-local",
                                            true,
                                            ActionGuard::check(
                                                can_save_prof,
                                                "Save this runtime and model as your active TTS profile",
                                                "Select a runtime and model first",
                                            ),
                                            cx.listener(|this, _, _, cx| {
                                                this.save_local_tts_profile();
                                                this.state.lock().set_notice(
                                                    InfoSeverity::Success,
                                                    "TTS profile saved and selected.",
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
            }
        };

        div()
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
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Choose & set up Text-to-Speech (TTS)"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(format!("Active TTS profile: {}", ctx.active_tts_label)),
                            ),
                    )
                    .child(open_full_tts_btn("ob-go-tts", cx)),
            )
            .child(setting_card(
                t,
                "headphones",
                "Enable Speech-to-Speech (TTS)",
                "Automatically speak finalized transcripts or translations aloud or to a virtual microphone.",
                div()
                    .id("ob-tts-toggle")
                    .debug_selector(|| "ob-tts-toggle".into())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.s2s.enabled = !s.config.s2s.enabled;
                        s.save_all();
                        s.notify_ui();
                        cx.notify();
                    }))
                    .child(fluent_switch(t, ctx.s2s_enabled)),
            ))
            .child(engine_grid)
            .child(setup_panel)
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
                            .gap(px(10.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Speak source:"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(
                                        fluent_btn(
                                            t,
                                            ctx.speak_source == S2sSpeakSource::Translated,
                                        )
                                        .id("ob-tts-src-tl")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.s2s.speak_source = S2sSpeakSource::Translated;
                                            s.save_all();
                                            s.notify_ui();
                                            cx.notify();
                                        }))
                                        .child("Translated Text"),
                                    )
                                    .child(
                                        fluent_btn(t, ctx.speak_source == S2sSpeakSource::Original)
                                            .id("ob-tts-src-orig")
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                s.config.s2s.speak_source =
                                                    S2sSpeakSource::Original;
                                                s.save_all();
                                                s.notify_ui();
                                                cx.notify();
                                            }))
                                            .child("Original Transcript"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Output playback device:"),
                            )
                            .child(
                                combo_trigger(t, out_dev_lbl, false)
                                    .id("ob-tts-out-cb")
                                    .w(px(280.0))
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
                                                        300.0,
                                                    ),
                                                    width: 300.0,
                                                    max_height: 240.0,
                                                    searchable: true,
                                                    options: out_dev_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.s2s.output_device =
                                                            if val == "__default__" {
                                                                None
                                                            } else {
                                                                Some(val)
                                                            };
                                                        s.save_all();
                                                        s.notify_ui();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Interrupt previous speech when a new utterance arrives:"),
                            )
                            .child(
                                div()
                                    .id("ob-tts-interrupt")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.s2s.interrupt_previous =
                                            !s.config.s2s.interrupt_previous;
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child(fluent_switch(t, ctx.interrupt_previous)),
                            ),
                    ),
            )
    }
}
