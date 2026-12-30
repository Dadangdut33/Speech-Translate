use super::*;

impl SpeechTranslateApp {
    pub(super) fn new_with_services(
        state: Arc<Mutex<AppState>>,
        start_services: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let (
            ipc_cfg,
            rt,
            sub_rx,
            ui_rx,
            init_asr,
            init_tl,
            init_tts,
            init_prx,
            check_upd_on_start,
            init_max_rows,
            init_max_words,
            init_idle_mins,
        ) = {
            let mut s = state.lock();
            let c = s.config.clone();
            let asr = s.profiles.active_asr().cloned();
            let tl = s.profiles.active_translator().clone();
            let tts = s.profiles.active_tts().cloned();
            let prx = c
                .proxy
                .collections
                .iter()
                .find(|p| p.id == c.proxy.active_collection_id)
                .cloned()
                .unwrap_or_default();
            (
                c.ipc.clone(),
                s.tokio_rt.clone(),
                s.subtitle_broadcast.subscribe(),
                s.ui_rx.take(),
                asr,
                tl,
                tts,
                prx,
                c.check_updates_on_start,
                c.main_max_visible_segments,
                c.main_max_words_per_line,
                c.performance.idle_timeout_mins,
            )
        };

        let s2s_test_input =
            cx.new(|cx| FluentTextInput::new("", "Type text to speak...", false, cx));
        cx.subscribe(
            &s2s_test_input,
            |_: &mut Self, _, _: &crate::text_input::TextInputEvent, cx| cx.notify(),
        )
        .detach();
        let main_max_rows_input = cx
            .new(|cx| FluentTextInput::new(init_max_rows.to_string(), "0 = Unlimited", false, cx));
        {
            let st = state.clone();
            cx.subscribe(
                &main_max_rows_input,
                move |_: &mut Self, inp, ev: &crate::text_input::TextInputEvent, cx| {
                    if matches!(ev, crate::text_input::TextInputEvent::Changed(_)) {
                        let raw = inp.read(cx).value();
                        let trimmed = raw.trim();
                        let parsed = if trimmed.is_empty() {
                            Some(0usize)
                        } else {
                            trimmed.parse::<usize>().ok().map(|n| n.min(5000))
                        };
                        if let Some(val) = parsed {
                            let mut s = st.lock();
                            if s.config.main_max_visible_segments != val {
                                s.config.main_max_visible_segments = val;
                                s.mark_save_dirty();
                            }
                        }
                        cx.notify();
                    }
                },
            )
            .detach();
        }
        let main_max_words_input = cx
            .new(|cx| FluentTextInput::new(init_max_words.to_string(), "0 = Unlimited", false, cx));
        {
            let st = state.clone();
            cx.subscribe(
                &main_max_words_input,
                move |_: &mut Self, inp, ev: &crate::text_input::TextInputEvent, cx| {
                    if matches!(ev, crate::text_input::TextInputEvent::Changed(_)) {
                        let raw = inp.read(cx).value();
                        let trimmed = raw.trim();
                        let parsed = if trimmed.is_empty() {
                            Some(0usize)
                        } else {
                            trimmed.parse::<usize>().ok().map(|n| n.min(500))
                        };
                        if let Some(val) = parsed {
                            let mut s = st.lock();
                            if s.config.main_max_words_per_line != val {
                                s.config.main_max_words_per_line = val;
                                s.mark_save_dirty();
                            }
                        }
                        cx.notify();
                    }
                },
            )
            .detach();
        }
        let perf_idle_timeout_input =
            cx.new(|cx| FluentTextInput::new(init_idle_mins.to_string(), "30", false, cx));
        {
            let st = state.clone();
            cx.subscribe(
                &perf_idle_timeout_input,
                move |_: &mut Self, inp, ev: &crate::text_input::TextInputEvent, cx| {
                    if matches!(ev, crate::text_input::TextInputEvent::Changed(_)) {
                        let raw = inp.read(cx).value();
                        if let Ok(val) = raw.trim().parse::<u32>() {
                            let clamped = val.min(1440);
                            let mut s = st.lock();
                            if s.config.performance.idle_timeout_mins != clamped {
                                s.config.performance.idle_timeout_mins = clamped;
                                s.mark_save_dirty();
                            }
                        }
                        cx.notify();
                    }
                },
            )
            .detach();
        }
        let asr_prof_name_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr
                    .as_ref()
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                "Profile display name...",
                false,
                cx,
            )
        });
        let asr_prof_url_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr
                    .as_ref()
                    .map(|a| a.base_url.clone())
                    .unwrap_or_default(),
                "https://api.groq.com/openai/v1 or self-hosted ASR URL",
                false,
                cx,
            )
        });
        let asr_prof_key_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr
                    .as_ref()
                    .map(|a| a.api_key.clone())
                    .unwrap_or_default(),
                "API key (leave blank to use global key)",
                true,
                cx,
            )
        });
        let asr_prof_remote_model_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr
                    .as_ref()
                    .map(|a| a.remote_model.clone())
                    .unwrap_or_default(),
                "whisper-large-v3-turbo / gpt-4o-transcribe",
                false,
                cx,
            )
        });
        let asr_prof_args_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr
                    .as_ref()
                    .map(|a| a.params.runtime_args.clone())
                    .unwrap_or_default(),
                "Optional. Leave blank to use the profile settings.",
                false,
                cx,
            )
        });

        let init_diar = init_asr
            .as_ref()
            .map(|a| a.diarization.clone())
            .unwrap_or_default();
        let init_theme = {
            let s = state.lock();
            resolve_app_theme_headless(&s.config)
        };
        let stream_interval_spin = cx.new(|cx| {
            let ms = state.lock().config.streaming_interval_ms;
            FluentSpinBox::new(
                ms as f64,
                st_core::config::MIN_STREAM_INTERVAL_MS as f64,
                st_core::config::MAX_STREAM_INTERVAL_MS as f64,
                25.,
                init_theme,
                cx,
            )
            .with_decimals(0)
            .with_keyboard_input(true)
            .with_suffix(" ms")
            .with_width(132.)
        });
        cx.subscribe(
            &stream_interval_spin,
            |this, _, event: &SpinBoxEvent, cx| {
                let (SpinBoxEvent::Changed(value) | SpinBoxEvent::Submitted(value)) = *event;
                this.state.lock().set_stream_interval(value.round() as u32);
                cx.notify();
            },
        )
        .detach();
        let asr_diar_max_speakers_spin = cx.new(|cx| {
            FluentSpinBox::new(
                init_diar.max_speakers as f64,
                st_core::DiarizationConfig::MIN_MAX_SPEAKERS as f64,
                st_core::DiarizationConfig::MAX_MAX_SPEAKERS as f64,
                1.0,
                init_theme,
                cx,
            )
            .with_decimals(0)
            .with_width(116.0)
        });
        {
            let st = state.clone();
            cx.subscribe(
                &asr_diar_max_speakers_spin,
                move |_: &mut Self, _, ev: &SpinBoxEvent, cx| {
                    let val = match *ev {
                        SpinBoxEvent::Changed(v) | SpinBoxEvent::Submitted(v) => v,
                    };
                    let n = (val.round() as usize).clamp(
                        st_core::DiarizationConfig::MIN_MAX_SPEAKERS,
                        st_core::DiarizationConfig::MAX_MAX_SPEAKERS,
                    );
                    let mut s = st.lock();
                    let sel_id = s.settings_selected_asr_profile_id.clone();
                    let tab = s.settings_asr_tab;
                    let idx = s
                        .profiles
                        .asr_profiles
                        .iter()
                        .position(|p| p.id == sel_id && p.backend == tab)
                        .or_else(|| {
                            s.profiles
                                .asr_profiles
                                .iter()
                                .position(|p| p.backend == tab)
                        });
                    if let Some(i) = idx {
                        if s.profiles.asr_profiles[i].diarization.max_speakers != n {
                            s.profiles.asr_profiles[i].diarization.max_speakers = n;
                            s.save_all();
                        }
                    }
                    cx.notify();
                },
            )
            .detach();
        }
        let asr_diar_sensitivity_spin = cx.new(|cx| {
            FluentSpinBox::new(
                init_diar.similarity_threshold as f64,
                st_core::DiarizationConfig::MIN_SENSITIVITY as f64,
                st_core::DiarizationConfig::MAX_SENSITIVITY as f64,
                0.01,
                init_theme,
                cx,
            )
            .with_decimals(2)
            .with_width(120.0)
        });
        {
            let st = state.clone();
            cx.subscribe(
                &asr_diar_sensitivity_spin,
                move |_: &mut Self, _, ev: &SpinBoxEvent, cx| {
                    let val = match *ev {
                        SpinBoxEvent::Changed(v) | SpinBoxEvent::Submitted(v) => v,
                    };
                    let clamped = ((val as f32).clamp(
                        st_core::DiarizationConfig::MIN_SENSITIVITY,
                        st_core::DiarizationConfig::MAX_SENSITIVITY,
                    ) * 100.0)
                        .round()
                        / 100.0;
                    let mut s = st.lock();
                    let sel_id = s.settings_selected_asr_profile_id.clone();
                    let tab = s.settings_asr_tab;
                    let idx = s
                        .profiles
                        .asr_profiles
                        .iter()
                        .position(|p| p.id == sel_id && p.backend == tab)
                        .or_else(|| {
                            s.profiles
                                .asr_profiles
                                .iter()
                                .position(|p| p.backend == tab)
                        });
                    if let Some(i) = idx {
                        if (s.profiles.asr_profiles[i].diarization.similarity_threshold - clamped)
                            .abs()
                            > 1e-4
                        {
                            s.profiles.asr_profiles[i].diarization.similarity_threshold = clamped;
                            s.save_all();
                        }
                    }
                    cx.notify();
                },
            )
            .detach();
        }
        let last_asr_synced_profile_id =
            init_asr.as_ref().map(|a| a.id.clone()).unwrap_or_default();

        let tl_prof_name_input = cx.new(|cx| {
            FluentTextInput::new(init_tl.name.clone(), "Profile display name...", false, cx)
        });
        let tl_prof_url_input = cx.new(|cx| {
            FluentTextInput::new(
                init_tl.base_url.clone(),
                "https://api-free.deepl.com/v2/translate or OpenAI-compatible /v1",
                false,
                cx,
            )
        });
        let tl_prof_key_input = cx.new(|cx| {
            FluentTextInput::new(init_tl.api_key.clone(), "API Key / Auth Token...", true, cx)
        });
        let tl_prof_model_input = cx.new(|cx| {
            FluentTextInput::new(
                init_tl.model.clone(),
                "openrouter/free · gpt-4o-mini · llama3.2",
                false,
                cx,
            )
        });
        let tl_prof_prompt_input = cx.new(|cx| {
            FluentTextInput::new_multiline(
                init_tl.system_template.clone(),
                "Translate from {{source_language}} to {{target_language}}...",
                104.0,
                false,
                cx,
            )
        });
        let tts_prof_name_input = cx.new(|cx| {
            FluentTextInput::new(
                init_tts
                    .as_ref()
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
                "TTS profile display name...",
                false,
                cx,
            )
        });
        let tts_prof_url_input = cx.new(|cx| {
            FluentTextInput::new(
                init_tts
                    .as_ref()
                    .map(|p| p.base_url.clone())
                    .unwrap_or_default(),
                "https://api.openai.com/v1",
                false,
                cx,
            )
        });
        let tts_prof_key_input = cx.new(|cx| {
            FluentTextInput::new(
                init_tts
                    .as_ref()
                    .map(|p| p.api_key.clone())
                    .unwrap_or_default(),
                "API key (leave blank to use global key)",
                true,
                cx,
            )
        });

        let hal_pack_name_input = cx.new(|cx| {
            FluentTextInput::new(
                "",
                "New filter pack name (e.g. Gaming Stream)...",
                false,
                cx,
            )
        });
        let hal_rule_lang_input =
            cx.new(|cx| FluentTextInput::new("*", "Language (*, en, ja, id...)", false, cx));
        let hal_rule_pattern_input =
            cx.new(|cx| FluentTextInput::new("", "Phrase or regex to suppress...", false, cx));
        let tb_item_label_input =
            cx.new(|cx| FluentTextInput::new("", "Toolbar item label / tooltip...", false, cx));
        let tb_item_bg_input = cx
            .new(|cx| FluentTextInput::new("", "Optional hex background (#22D3EE)...", false, cx));
        let task_name_input =
            cx.new(|cx| FluentTextInput::new("", "Custom task name...", false, cx));
        let task_desc_input =
            cx.new(|cx| FluentTextInput::new("", "What this workflow does...", false, cx));
        let task_hotkey_input = cx
            .new(|cx| FluentTextInput::new("Alt+Shift+3", "Hotkey (e.g. Alt+Shift+3)", false, cx));
        let task_cmd_input = cx
            .new(|cx| FluentTextInput::new("", "Optional shell command or webhook...", false, cx));
        let dropdown_search_input = cx.new(|cx| FluentTextInput::new("", "Search...", false, cx));
        let tl_test_input = cx.new(|cx| {
            FluentTextInput::new(
                "Hello, how are you today?",
                "Type text to test translation...",
                false,
                cx,
            )
        });
        let tl_test_output_input = cx.new(|cx| {
            FluentTextInput::new_multiline(
                "",
                "Translation test output will appear here...",
                82.0,
                true,
                cx,
            )
        });
        let key_override_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Search language code, name, or override...", false, cx)
        });
        let key_override_value_input = cx.new(|cx| {
            FluentTextInput::new("", "Target key (e.g. zh-Hans, pt-BR, ja)...", false, cx)
        });
        let proxy_col_name_input = cx
            .new(|cx| FluentTextInput::new(init_prx.name.clone(), "Collection name...", false, cx));
        let proxy_http_input = cx.new(|cx| {
            FluentTextInput::new_multiline(
                init_prx.http_proxies.clone(),
                "http://127.0.0.1:7890\nhttp://user:pass@proxy:8080",
                76.0,
                false,
                cx,
            )
        });
        let proxy_https_input = cx.new(|cx| {
            FluentTextInput::new_multiline(
                init_prx.https_proxies.clone(),
                "https://127.0.0.1:8443\nhttp://127.0.0.1:7890",
                76.0,
                false,
                cx,
            )
        });
        let proxy_no_proxy_input = cx.new(|cx| {
            FluentTextInput::new_multiline(
                init_prx.no_proxy.clone(),
                "localhost\n127.0.0.1\n::1",
                68.0,
                false,
                cx,
            )
        });
        let custom_model_url_input = cx.new(|cx| {
            FluentTextInput::new(
                "",
                "HuggingFace repo/URL, GitHub URL, or direct .bin/.onnx link...",
                false,
                cx,
            )
        });
        let custom_model_name_input = cx
            .new(|cx| FluentTextInput::new("", "Display name shown in the model list", false, cx));
        let custom_model_file_input = cx.new(|cx| {
            FluentTextInput::new("", "e.g. ggml-small-q5_1.bin or model.int8.onnx", false, cx)
        });
        let custom_model_docs_input = cx.new(|cx| {
            FluentTextInput::new("", "Optional documentation or repository URL", false, cx)
        });
        let custom_model_notes_input =
            cx.new(|cx| FluentTextInput::new("", "Optional short note", false, cx));
        let hal_tag_input =
            cx.new(|cx| FluentTextInput::new("", "Add tag (e.g. podcast, gaming)...", false, cx));
        let hal_rule_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search phrases...", false, cx));
        let settings_scroll_handle = ScrollHandle::new();
        let runtime_url_input =
            cx.new(|cx| FluentTextInput::new("", "https://…/runtime.zip", false, cx));
        let settings_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search settings", false, cx));
        for input in [
            &runtime_url_input,
            &custom_model_url_input,
            &custom_model_name_input,
            &custom_model_file_input,
        ] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        let nmt_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search models or languages…", false, cx));
        let model_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search models or repositories…", false, cx));
        let tts_model_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search TTS models or repositories…", false, cx));
        cx.observe(&settings_search_input, |this, _, cx| {
            this.settings_scroll_handle
                .set_offset(point(px(0.), px(0.)));
            cx.notify();
        })
        .detach();
        let argos_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search source or target language…", false, cx));
        let mut argos_query = String::new();
        cx.observe(&argos_search_input, move |this, input, cx| {
            let query = input.read(cx).value().to_string();
            if argos_query != query {
                argos_query = query;
                let mut s = this.state.lock();
                s.argos_page = 0;
                s.argos_selected.clear();
                drop(s);
                cx.notify();
            }
        })
        .detach();
        let mut nmt_query = String::new();
        cx.observe(&nmt_search_input, move |this, input, cx| {
            let query = input.read(cx).value().to_string();
            if nmt_query != query {
                nmt_query = query;
                this.state.lock().nmt_page = 0;
                cx.notify();
            }
        })
        .detach();
        cx.observe(&model_search_input, |this, input, cx| {
            let query = input.read(cx).value().trim().to_lowercase();
            if this.model_search_query != query {
                this.model_search_query = query;
                this.state.lock().models_table_page = 0;
                cx.notify();
            }
        })
        .detach();
        cx.observe(&tts_model_search_input, |this, input, cx| {
            let query = input.read(cx).value().trim().to_lowercase();
            if this.tts_model_search_query != query {
                this.tts_model_search_query = query;
                this.state.lock().tts_models_table_page = 0;
                cx.notify();
            }
        })
        .detach();
        let model_lang_search_input =
            cx.new(|cx| FluentTextInput::new("", "Filter languages...", false, cx));
        let tts_model_lang_search_input =
            cx.new(|cx| FluentTextInput::new("", "Filter languages...", false, cx));
        let model_langs_modal_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search languages or codes...", false, cx));
        cx.observe(&tts_model_lang_search_input, |this, _, cx| {
            this.state.lock().tts_model_lang_page = 0;
            cx.notify();
        })
        .detach();
        cx.observe(&model_langs_modal_search_input, |_, _, cx| {
            cx.notify();
        })
        .detach();
        let hub_search_input = cx
            .new(|cx| FluentTextInput::new("", "Search title, file, tags, language...", false, cx));
        let history_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Search sessions, utterances, engines...", false, cx)
        });
        let speaker_rename_input =
            cx.new(|cx| FluentTextInput::new("", "Speaker name (e.g. Alice)...", false, cx));
        let init_sb_format = state.lock().config.status_bar.custom_format.clone();
        let status_bar_format_input = cx.new(|cx| {
            FluentTextInput::new(
                init_sb_format,
                "Default hardware readout (or e.g. {gpu} · {vram} · {util})",
                false,
                cx,
            )
        });
        cx.observe(&status_bar_format_input, |this, input, cx| {
            let val = input.read(cx).value().to_string();
            {
                let mut s = this.state.lock();
                if s.config.status_bar.custom_format != val {
                    s.config.status_bar.custom_format = val;
                    s.mark_save_dirty();
                }
            }
            cx.notify();
        })
        .detach();
        let init_nl_repl = state
            .lock()
            .config
            .text_processing
            .newline_replacement
            .clone();
        let tp_newline_repl_input = cx.new(|cx| {
            FluentTextInput::new(init_nl_repl, "Replacement (e.g. single space)", false, cx)
        });

        let hotkeys = if start_services {
            match HotkeyService::new() {
                Ok(service) => Some(service),
                Err(err) => {
                    tracing::warn!(%err, "Global shortcuts unavailable");
                    if state.lock().config.shortcuts.enabled {
                        state.lock().set_notice(
                            InfoSeverity::Warning,
                            "Global shortcuts are unavailable on this desktop.",
                        );
                    }
                    None
                }
            }
        } else {
            None
        };

        if start_services {
            {
                let mut s = state.lock();
                let devices = s.audio_devices.len();
                s.log_event(
                    "INFO",
                    "startup",
                    &format!(
                        "Speech Translate v{} on {} · {} audio devices · IPC {} · OBS {}",
                        crate::VERSION,
                        std::env::consts::OS,
                        devices,
                        if ipc_cfg.enabled {
                            "enabled"
                        } else {
                            "disabled"
                        },
                        if ipc_cfg.enable_obs_http_bridge {
                            "enabled"
                        } else {
                            "disabled"
                        }
                    ),
                );
            }
            // Cross-platform IPC server & optional OBS caption bridge (with live diagnostics!)
            let state_ipc = Arc::clone(&state);
            let ipc_debug = state.lock().ipc_debug.clone();
            let ipc_cancel = CancellationToken::new();
            if ipc_cfg.enabled {
                let sock = ipc_cfg.socket_name.clone();
                let cancel_clone = ipc_cancel.clone();
                let dbg_ipc = ipc_debug.clone();
                rt.spawn(async move {
                    if let Ok(mut rx) =
                        start_ipc_server_with_debug(&sock, cancel_clone, Some(dbg_ipc)).await
                    {
                        state_ipc
                            .lock()
                            .log_event("INFO", "ipc", "Local command listener started");
                        while let Some(call) = rx.recv().await {
                            let resp = handle_ipc_command(&state_ipc, call.command);
                            let _ = call.reply_tx.send(resp);
                        }
                    } else {
                        let mut s = state_ipc.lock();
                        s.log_event("ERROR", "ipc", "Failed to start the local command listener");
                        s.notify_ui();
                    }
                });
            }
            if ipc_cfg.enable_obs_http_bridge {
                let port = ipc_cfg.obs_bridge_port;
                let cancel_obs = ipc_cancel.clone();
                let dbg_obs = ipc_debug.clone();
                rt.spawn(async move {
                    let _ = start_obs_caption_bridge_with_debug(
                        port,
                        sub_rx,
                        cancel_obs,
                        Some(dbg_obs),
                    )
                    .await;
                });
            }

            #[cfg(windows)]
            crate::platform::login::start_checks(&state, &rt);

            // Background 1-second worker telemetry & idle auto-unload sampler
            let state_perf = Arc::clone(&state);
            rt.spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let mut s = state_perf.lock();
                    let policy = s.config.performance.clone();
                    let (snap, unloaded) = s.worker_manager.tick(&policy);
                    s.perf_snapshot = snap;
                    drop(s);
                    if policy.auto_unload_idle && policy.auto_unload_translation {
                        st_translate::unload_idle(Duration::from_secs(
                            u64::from(policy.idle_timeout_mins.max(1)) * 60,
                        ));
                    }
                    if !unloaded.is_empty() {
                        state_perf.lock().push_log(
                            "INFO",
                            "st_models::workers",
                            format!(
                                "Auto-unloaded {} idle worker(s) to reclaim RAM/VRAM",
                                unloaded.len()
                            ),
                        );
                    }
                }
            });

            // Background hardware telemetry poller honoring `config.status_bar.refresh_interval_secs`
            let state_hw = Arc::clone(&state);
            rt.spawn(async move {
                let mut elapsed_secs: u32 = 0;
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let (quitting, interval_secs, prev_snap) = {
                        let s = state_hw.lock();
                        (
                            s.quitting,
                            s.config.status_bar.refresh_interval_secs,
                            s.telemetry_snapshot.clone(),
                        )
                    };
                    if quitting {
                        break;
                    }
                    if interval_secs == 0 {
                        elapsed_secs = 0;
                        continue;
                    }
                    elapsed_secs = elapsed_secs.saturating_add(1);
                    if elapsed_secs < interval_secs {
                        continue;
                    }
                    elapsed_secs = 0;
                    if let Ok(fresh) = tokio::task::spawn_blocking(move || {
                        st_models::TelemetrySnapshot::probe_background(&prev_snap)
                    })
                    .await
                    {
                        let mut s = state_hw.lock();
                        if s.quitting {
                            break;
                        }
                        s.telemetry_snapshot = fresh;
                        s.notify_ui();
                    }
                }
            });

            // Event-driven GPUI UI loop
            if let Some(mut rx) = ui_rx {
                let state_for_ev = Arc::clone(&state);
                cx.spawn(async move |weak, cx| {
                    let mut tick_count: u32 = 0;
                    let mut was_preview_playing = false;
                    loop {
                        cx.background_executor().timer(Duration::from_millis(80)).await;
                        tick_count = tick_count.wrapping_add(1);
                        let mut events = Vec::new();
                        while let Ok(ev) = rx.try_recv() {
                            events.push(ev);
                        }
                        let mut deferred_app_events: Vec<UiEvent> = Vec::new();
                        let alive = weak
                            .update(cx, |this, cx| {
                                let mut dirty = !events.is_empty();
                                for ev in events {
                                    match ev {
                                        UiEvent::Refresh => {}
                                        UiEvent::SelectReadyAsr(id) => this.select_ready_asr_profile(&id,cx),
                                        UiEvent::CopyDictation(ticket, text) => this.copy_dictation(ticket,text,cx),
                                        UiEvent::CapturePressed(mode) => this.request_capture(mode, cx),
                                        UiEvent::CaptureConfirmed(mode, skip) => {
                                            let mut s = this.state.lock();
                                            if s.is_recording { continue; }
                                            if let Some(reason) = s.capture_readiness_reason(mode) {
                                                s.set_notice(InfoSeverity::Error, reason);
                                                continue;
                                            }
                                            s.config.capture_mode = mode;
                                            if skip { s.config.confirm_transcription = false; }
                                            s.mark_save_dirty();
                                            drop(s);
                                            this.toggle_live_recording(cx);
                                        }
                                        UiEvent::RecordToggle => this.request_current_capture(cx),
                                        UiEvent::RecordPauseToggle => this.toggle_live_pause(cx),
                                        UiEvent::ToggleMonitor => this.toggle_audio_monitor(cx),
                                        UiEvent::RecordStart => {
                                            if !this.state.lock().is_recording {
                                                this.request_current_capture(cx);
                                            }
                                        }
                                        UiEvent::RecordStop => {
                                            if this.state.lock().is_recording {
                                                this.toggle_live_recording(cx);
                                            }
                                        }
                                        UiEvent::OpenSettingsSection(sec) => {
                                            this.navigate_to_settings_section(sec, cx);
                                        }
                                        UiEvent::RunCustomTask(task_id) => {
                                            this.run_custom_task(&task_id, cx);
                                        }
                                        UiEvent::ShowTranscribePage => {
                                            this.navigate_to_page(NavPage::Transcribe, cx);
                                            deferred_app_events.push(UiEvent::ShowMainWindow);
                                        }
                                        UiEvent::ShowBatchProcessPage => {
                                            {
                                                let mut s = this.state.lock();
                                                s.media_hub_tab = crate::state::MediaHubTab::BatchProcess;
                                                this.queue_page = s.batch_queue.len().saturating_sub(1) / 12;
                                            }
                                            this.navigate_to_page(NavPage::BatchFiles, cx);
                                            deferred_app_events.push(UiEvent::ShowMainWindow);
                                        }
                                        // Window & app lifecycle actions run AFTER `weak.update` releases `SpeechTranslateApp`
                                        UiEvent::ToggleOverlay
                                        | UiEvent::ToggleQuickControl
                                        | UiEvent::OpenSubtitleEditor
                                        | UiEvent::OpenReprocessWindow(_)
                                        | UiEvent::ShowMainWindow
                                        | UiEvent::ToggleMainWindow
                                        | UiEvent::QuitApp => {
                                            deferred_app_events.push(ev);
                                        }
                                    }
                                }

                                let mut actions = Vec::new();
                                if let Some(hk) = &mut this.hotkeys {
                                    let change = {
                                        let s = this.state.lock();
                                        let suspend = s.recording_hotkey_id.is_some() || s.hotkey_editor_win.is_some();
                                        hk.needs_sync(&s.config.shortcuts, suspend)
                                            .then(|| (s.config.shortcuts.clone(), suspend))
                                    };
                                    if let Some((cfg, suspend)) = change
                                        && let changes = hk.sync(cfg, suspend)
                                        && !changes.is_empty()
                                    {
                                        dirty = true;
                                        this.state.lock().set_notice(InfoSeverity::Warning, format!("Shortcut unavailable or already assigned · {}", changes.join(", ")));
                                    }
                                    while let Some(action) = hk.poll_action() {
                                        actions.push(action);
                                    }
                                }
                                for action in actions {
                                    this.handle_hotkey(action, cx);
                                    dirty = true;
                                }

                                {
                                    let mut s = this.state.lock();
                                    if s.notice.as_ref().map(|n| n.is_expired()).unwrap_or(false) {
                                        s.notice = None;
                                        dirty = true;
                                    }
                                    s.flush_dirty_save_if_due(220);
                                }

                                let perf_visible = this.active_page == NavPage::Settings
                                    && this.state.lock().settings_section == SettingsSection::Performance
                                    && tick_count % 12 == 0;
                                let ipc_visible = this.active_page == NavPage::Settings
                                    && this.state.lock().settings_section == SettingsSection::IpcBridge
                                    && tick_count % 10 == 0;

                                let is_preview_playing = {
                                    let mut s = this.state.lock();
                                    let now_playing = s.voice_preview.player.is_playing();
                                    if was_preview_playing && !now_playing {
                                        dirty = true;
                                        if !s.voice_preview_running {
                                            s.last_s2s_status = "Preview finished".into();
                                        }
                                    }
                                    was_preview_playing = now_playing;
                                    now_playing
                                };

                                let active_stream = {
                                    let s = this.state.lock();
                                    s.is_recording
                                        || s.is_monitoring
                                        || !s.active_downloads.is_empty()
                                        || s.batch_running
                                        || s.updater.downloading
                                        || s.voice_preview_running
                                        || is_preview_playing
                                        || perf_visible
                                        || ipc_visible
                                };
                                if dirty || active_stream {
                                    cx.notify();
                                }
                            })
                            .is_ok();
                        if !alive {
                            break;
                        }
                        // Browser-style Auto-PIP: show Quick Control when main window is minimized or hidden to tray,
                        // and auto-dismiss it when restored (unless user opened it manually or closed it).
                        let main_h = state_for_ev.lock().main_window_handle;
                        if let Some(mh) = main_h {
                            let st_pip = Arc::clone(&state_for_ev);
                            let _ = cx.update(|app| {
                                let win_state = mh
                                    .update(app, |_, win, _| {
                                        let vis = crate::platform::is_window_visible(win);
                                        let min = crate::platform::is_window_minimized(win);
                                        (vis, min)
                                    })
                                    .ok();
                                if let Some((vis, is_min)) = win_state {
                                    let hidden_or_min = !vis || is_min;
                                    let action = st_pip.lock().auto_pip_action(hidden_or_min);
                                    match action {
                                        Some(true) => QuickControlWindow::open(st_pip.clone(), app),
                                        Some(false) => QuickControlWindow::close(&st_pip, app),
                                        None => {}
                                    }
                                }
                            });
                        }
                        if !deferred_app_events.is_empty() {
                            let st_ev = Arc::clone(&state_for_ev);
                            let _ = cx.update(|app| {
                                for ev in deferred_app_events {
                                    match ev {
                                        UiEvent::ToggleOverlay => {
                                            let (any_open, mode) = {
                                                let s = st_ev.lock();
                                                (
                                                    s.combined_overlay_win.is_some()
                                                        || s.source_overlay_win.is_some()
                                                        || s.translated_overlay_win.is_some(),
                                                    s.config.overlay_mode,
                                                )
                                            };
                                            if any_open {
                                                SubtitleOverlayWindow::close_all(&st_ev, app);
                                            } else {
                                                SubtitleOverlayWindow::open(
                                                    st_ev.clone(),
                                                    mode,
                                                    app,
                                                );
                                            }
                                        }
                                        UiEvent::ToggleQuickControl => {
                                            QuickControlWindow::toggle(st_ev.clone(), app);
                                        }
                                        UiEvent::OpenSubtitleEditor => {
                                            SubtitleEditorWindow::open(st_ev.clone(), app);
                                        }
                                        UiEvent::OpenReprocessWindow(project_id) => {
                                            pages::batch::ReprocessMediaWindow::open(
                                                st_ev.clone(),
                                                project_id,
                                                app,
                                            );
                                        }
                                        UiEvent::ShowMainWindow => {
                                            let h = st_ev.lock().main_window_handle;
                                            if let Some(win_h) = h {
                                                let _ = win_h.update(app, |_, win, _| {
                                                    crate::platform::show_window_from_tray(win);
                                                });
                                            }
                                        }
                                        UiEvent::ToggleMainWindow => {
                                            let h = st_ev.lock().main_window_handle;
                                            if let Some(win_h) = h {
                                                let _ = win_h.update(app, |_, win, _| {
                                                    if crate::platform::is_window_visible(win) {
                                                        crate::platform::hide_window_to_tray(win);
                                                    } else {
                                                        crate::platform::show_window_from_tray(win);
                                                    }
                                                });
                                            }
                                        }
                                        UiEvent::QuitApp => {
                                            if !st_ev.lock().quitting
                                                && st_ev.lock().defer_quit_for_editor()
                                            {
                                                return;
                                            }
                                            let h = st_ev.lock().main_window_handle;
                                            if let Some(win_h) = h {
                                                let _ = win_h.update(app, |_, win, _| {
                                                    let mut s = st_ev.lock();
                                                    if s.config.remember_window_size {
                                                        let is_max = win.is_maximized();
                                                        let is_fs = win.is_fullscreen();
                                                        s.config.last_window_maximized = is_max;
                                                        s.config.last_window_fullscreen = is_fs;
                                                        if !is_max && !is_fs {
                                                            if let Some((x, y, w, h)) =
                                                                crate::platform::get_window_screen_rect_logical(win)
                                                            {
                                                                if w >= 600.0 && h >= 420.0 {
                                                                    s.config.last_window_x = Some(x);
                                                                    s.config.last_window_y = Some(y);
                                                                    s.config.last_window_width = Some(w);
                                                                    s.config.last_window_height = Some(h);
                                                                }
                                                            }
                                                        }
                                                        s.save_all();
                                                    }
                                                });
                                            }
                                            {
                                                let mut s = st_ev.lock();
                                                s.flush_dirty_save();
                                                s.change_audio_device(|_| {});
                                                s.quitting = true;
                                            }
                                            st_asr::stop_whisper_server();
                                            app.quit();
                                        }
                                        _ => {}
                                    }
                                }
                            });
                        }
                    }
                })
                .detach();
            }
        } else {
            let _ = (ipc_cfg, rt, sub_rx, ui_rx);
        }

        let (frameless_window, console) = {
            let s = state.lock();
            (
                s.config.custom_window_frame,
                pages::log::LogConsole::new(s.setup_log_revision),
            )
        };
        let app = Self {
            recorder_focus: cx.focus_handle(),
            state,
            frameless_window,
            last_theme_sync: None,
            active_page: NavPage::Transcribe,
            nav_collapsed: true,
            settings_sidebar_collapsed: false,
            settings_sidebar_manual_pin: None,
            animator: UiAnimator::default(),
            columns: Default::default(),
            dragging_split: false,
            split_drag_start_y: 0.0,
            split_drag_start_ratio: 0.50,
            split_drag_avail_h: 400.0,
            hotkeys,
            s2s_test_input,
            s2s_default_preview: "",
            stream_interval_spin,
            main_max_rows_input,
            main_max_words_input,
            perf_idle_timeout_input,
            status_bar_format_input,
            asr_prof_name_input,
            asr_prof_url_input,
            asr_prof_key_input,
            asr_prof_remote_model_input,
            asr_prof_args_input,
            show_asr_options: false,
            asr_diar_max_speakers_spin,
            asr_diar_sensitivity_spin,
            last_asr_synced_profile_id,
            last_api_profile: String::new(),
            last_tts_profile: String::new(),
            tl_prof_name_input,
            tl_prof_url_input,
            tl_prof_key_input,
            tl_prof_model_input,
            tl_prof_prompt_input,
            tts_prof_name_input,
            tts_prof_url_input,
            tts_prof_key_input,
            hal_pack_name_input,
            hal_rule_lang_input,
            hal_rule_pattern_input,
            tb_item_label_input,
            tb_item_bg_input,
            task_name_input,
            task_desc_input,
            task_hotkey_input,
            task_cmd_input,
            dropdown_search_input,
            tl_test_input,
            tl_test_output_input,
            key_override_search_input,
            key_override_value_input,
            proxy_col_name_input,
            proxy_http_input,
            proxy_https_input,
            proxy_no_proxy_input,
            custom_model_url_input,
            custom_model_name_input,
            custom_model_file_input,
            custom_model_docs_input,
            custom_model_notes_input,
            hal_tag_input,
            hal_rule_search_input,
            catalog_online: start_services,
            runtime_dialog: None,
            runtime_url_input,
            setting_jump: None,
            settings_search_input,
            settings_dialog_scroll: ScrollHandle::new(),
            nmt_search_input,
            argos_search_input,
            last_nmt_profile: String::new(),
            model_search_input,
            model_search_query: String::new(),
            tts_model_search_input,
            tts_model_search_query: String::new(),
            model_list_anchor: ScrollAnchor::for_handle(settings_scroll_handle.clone()),
            recommend_batch: false,
            recommendations_open: false,
            recommendations_scroll: ScrollHandle::new(),
            model_lang_search_input,
            tts_model_lang_search_input,
            model_langs_modal_search_input,
            model_langs_modal_scroll: ScrollHandle::new(),
            thumbnails: Default::default(),
            review: None,
            import_queue: Default::default(),
            queue_page: 0,
            storage_chart: Default::default(),
            memory_position: None,
            tools_scroll: ScrollHandle::new(),
            batch_terminal: Default::default(),
            queue_scroll: ScrollHandle::new(),
            filter_scroll: ScrollHandle::new(),
            hub_search_input,
            history_search_input,
            speaker_rename_input,
            tp_newline_repl_input,
            settings_scroll_handle,
            settings_nav_scroll_handle: ScrollHandle::new(),
            about_scroll_handle: ScrollHandle::new(),
            release_scroll: ScrollHandle::new(),
            console,
            ipc_log_scroll_handle: ScrollHandle::new(),
            hub_scroll_handle: ScrollHandle::new(),
            history_scroll_handle: ScrollHandle::new(),
            live_orig_scroll_handle: ScrollHandle::new(),
            live_tl_scroll_handle: ScrollHandle::new(),
            live_last_scroll_sig: (0, 0, 0, 0),
            live_drawer_scroll: ScrollHandle::new(),
            live_drawer_hovered: false,
            live_drawer_pinned: false,
        };
        if start_services {
            pages::settings::read_cached_listings(&app);
            pages::settings_more::read_cached_tts_listings(&app);
            let st_voices = app.state.clone();
            let rt_voices = st_voices.lock().tokio_rt.clone();
            rt_voices.spawn(async move {
                if let Ok(voices) = tokio::task::spawn_blocking(st_tts::list_system_voices).await
                    && !voices.is_empty()
                {
                    let mut s = st_voices.lock();
                    s.system_tts_voices = voices;
                    s.notify_ui();
                }
            });
        }
        app.watch_profile_edits(cx);
        if start_services && check_upd_on_start {
            app.check_for_updates(false);
        }
        app
    }
}
