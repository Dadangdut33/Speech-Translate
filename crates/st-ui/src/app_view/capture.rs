use super::*;

impl SpeechTranslateApp {
    /// Executes a ShareX-style Custom Task preset (applying per-task overrides cleanly).
    pub fn run_custom_task(&mut self, task_id: &str, cx: &mut Context<Self>) {
        let task = {
            let s = self.state.lock();
            s.custom_tasks.iter().find(|t| t.id == task_id).cloned()
        };
        let Some(task) = task else {
            self.state.lock().set_notice(
                InfoSeverity::Warning,
                format!("Custom task '{task_id}' not found."),
            );
            return;
        };

        // 1. Apply ShareX-style task overrides
        {
            let mut s = self.state.lock();
            if task.override_asr && !task.asr_profile_id.is_empty() {
                let _ = s.profiles.set_active_asr(&task.asr_profile_id);
                s.ensure_source_language();
            }
            if task.override_translator && !task.translator_id.is_empty() {
                s.profiles.active_translator_profile_id = task.translator_id.clone();
            }
            if task.override_languages {
                if !task.source_language.is_empty() {
                    s.config.source_language = task.source_language.clone();
                }
                if !task.target_language.is_empty() {
                    s.config.target_language = task.target_language.clone();
                }
            }
            if task.override_capture && !s.is_recording {
                s.config.capture_mode = if task.capture_source == "both" {
                    AudioCaptureMode::Both
                } else if task.capture_source == "speaker" {
                    AudioCaptureMode::SystemLoopback
                } else {
                    AudioCaptureMode::Microphone
                };
            }
            if task.override_overlay_mode {
                s.config.overlay_mode = match task.overlay_mode.as_str() {
                    "separate" => st_core::OverlayMode::Separate,
                    "transcribe_only" => st_core::OverlayMode::TranscribeOnly,
                    "translate_only" => st_core::OverlayMode::TranslateOnly,
                    _ => st_core::OverlayMode::Bilingual,
                };
            }
            s.save_all();
        }

        if task.override_overlay_mode {
            let mode = self.state.lock().config.overlay_mode;
            SubtitleOverlayWindow::open(self.state.clone(), mode, cx);
        }
        if task.override_capture && !self.state.lock().is_recording {
            self.request_current_capture(cx);
        }
        if task.after_workflow.override_enabled {
            if task.after_workflow.copy_original {
                let txt = self
                    .state
                    .lock()
                    .live_transcript
                    .segments
                    .last()
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                if !txt.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                }
            }
            if task.after_workflow.copy_translated {
                let txt = self
                    .state
                    .lock()
                    .live_transcript
                    .segments
                    .last()
                    .and_then(|s| s.translated_text.clone().or_else(|| Some(s.text.clone())))
                    .unwrap_or_default();
                if !txt.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                }
            }
            if !task.after_workflow.custom_shell_command.trim().is_empty() {
                let cmd_owned = task.after_workflow.custom_shell_command.clone();
                let rt = self.state.lock().tokio_rt.clone();
                rt.spawn(async move {
                    #[cfg(target_os = "windows")]
                    let _ = tokio::process::Command::new("cmd")
                        .args(["/C", &cmd_owned])
                        .spawn();
                    #[cfg(not(target_os = "windows"))]
                    let _ = tokio::process::Command::new("sh")
                        .args(["-c", &cmd_owned])
                        .spawn();
                });
            }
        }

        // 2. Also execute any legacy step sequence if present
        for step in &task.steps {
            match step {
                CustomTaskStep::SwitchAsrProfile { profile_id } => {
                    let mut s = self.state.lock();
                    let _ = s.profiles.set_active_asr(profile_id);
                    s.ensure_source_language();
                    s.save_all();
                }
                CustomTaskStep::SwitchTranslatorProfile { profile_id } => {
                    let mut s = self.state.lock();
                    let _ = s.profiles.set_active_translator(profile_id);
                    s.save_all();
                }
                CustomTaskStep::StartMicCapture => {
                    if !self.state.lock().is_recording {
                        self.request_capture(AudioCaptureMode::Microphone, cx);
                    }
                }
                CustomTaskStep::StartSpeakerCapture => {
                    if !self.state.lock().is_recording {
                        self.request_capture(AudioCaptureMode::SystemLoopback, cx);
                    }
                }
                CustomTaskStep::StopCapture => {
                    if self.state.lock().is_recording {
                        self.toggle_live_recording(cx);
                    }
                }
                CustomTaskStep::ToggleOverlay => {
                    let mode = self.state.lock().config.overlay_mode;
                    SubtitleOverlayWindow::open(self.state.clone(), mode, cx);
                }
                CustomTaskStep::ClearSubtitles => {
                    self.state.lock().clear_live_subtitles();
                }
                CustomTaskStep::CopyLatestOriginal => {
                    let txt = self
                        .state
                        .lock()
                        .live_transcript
                        .segments
                        .last()
                        .map(|s| s.text.clone())
                        .unwrap_or_default();
                    if !txt.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    }
                }
                CustomTaskStep::CopyLatestTranslated => {
                    let txt = self
                        .state
                        .lock()
                        .live_transcript
                        .segments
                        .last()
                        .and_then(|s| s.translated_text.clone().or_else(|| Some(s.text.clone())))
                        .unwrap_or_default();
                    if !txt.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    }
                }
                CustomTaskStep::SpeakLatestTranslated => {
                    let (phrase, speech, speed, out_dev, rt) = {
                        let s = self.state.lock();
                        let text = s
                            .live_transcript
                            .segments
                            .last()
                            .and_then(|x| {
                                x.translated_text.clone().or_else(|| Some(x.text.clone()))
                            })
                            .unwrap_or_default();
                        (
                            text,
                            pages::s2s::SpeechOutput::selected(&s).map(|voice| {
                                let translated = s
                                    .live_transcript
                                    .segments
                                    .last()
                                    .is_some_and(|seg| seg.translated_text.is_some());
                                voice.with_language(if translated {
                                    &s.config.target_language
                                } else {
                                    &s.config.source_language
                                })
                            }),
                            s.config.s2s.speed,
                            s.config.s2s.output_device.clone(),
                            s.tokio_rt.clone(),
                        )
                    };
                    if !phrase.is_empty()
                        && let Some(speech) = speech
                    {
                        let state = self.state.clone();
                        rt.spawn(async move {
                            if let Err(e) = speech.speak(&phrase, speed, out_dev).await {
                                let mut s = state.lock();
                                s.last_s2s_status = format!("TTS error: {e}");
                                s.notify_ui();
                            }
                        });
                    }
                }
                CustomTaskStep::DelayMs { .. } => {}
                CustomTaskStep::RunShellCommand { command } => {
                    if !command.trim().is_empty() {
                        let cmd_owned = command.clone();
                        let rt = self.state.lock().tokio_rt.clone();
                        rt.spawn(async move {
                            #[cfg(target_os = "windows")]
                            let _ = tokio::process::Command::new("cmd")
                                .args(["/C", &cmd_owned])
                                .spawn();
                            #[cfg(not(target_os = "windows"))]
                            let _ = tokio::process::Command::new("sh")
                                .args(["-c", &cmd_owned])
                                .spawn();
                        });
                    }
                }
            }
        }

        self.state.lock().set_notice(
            InfoSeverity::Success,
            format!("Executed Custom Task: {}", task.name),
        );
        cx.notify();
    }

    pub(super) fn handle_hotkey(&mut self, action: HotkeyAction, cx: &mut Context<Self>) {
        match action {
            HotkeyAction::ToggleMic => self.request_capture(AudioCaptureMode::Microphone, cx),
            HotkeyAction::ToggleSpeaker => {
                self.request_capture(AudioCaptureMode::SystemLoopback, cx)
            }
            HotkeyAction::OpenEditor => SubtitleEditorWindow::open(self.state.clone(), cx),
            HotkeyAction::ShowMain => {
                let _ = self.state.lock().ui_tx.send(UiEvent::ShowMainWindow);
            }
            HotkeyAction::Custom(id) => self.run_custom_task(&id, cx),
            HotkeyAction::CopyOriginal | HotkeyAction::CopyTranslation => {
                let text = self
                    .state
                    .lock()
                    .live_transcript
                    .segments
                    .last()
                    .and_then(|seg| {
                        if action == HotkeyAction::CopyOriginal {
                            Some(seg.text.clone())
                        } else {
                            seg.translated_text.clone()
                        }
                    });
                if let Some(text) = text {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            HotkeyAction::ToggleRecord => self.request_current_capture(cx),
            HotkeyAction::ToggleOverlay => {
                let _ = self.state.lock().ui_tx.send(UiEvent::ToggleOverlay);
            }
            HotkeyAction::ToggleQuickControl => {
                QuickControlWindow::toggle(self.state.clone(), cx);
            }
            HotkeyAction::ToggleClickThrough => {
                let mut s = self.state.lock();
                let next = !s.config.overlay.click_through;
                for key in [
                    st_core::OverlayStyleKey::Combined,
                    st_core::OverlayStyleKey::SeparateSource,
                    st_core::OverlayStyleKey::SeparateTranslated,
                ] {
                    s.config
                        .overlay
                        .update_appearance(key, |a| a.click_through = next);
                }
                s.save_all();
                s.set_notice(
                    InfoSeverity::Info,
                    format!("Overlay click-through: {}", if next { "ON" } else { "OFF" }),
                );
                cx.notify();
            }
            HotkeyAction::ClearSubtitles => {
                self.state.lock().clear_live_subtitles();
                cx.notify();
            }
            HotkeyAction::SwitchInputMode => {
                let mut s = self.state.lock();
                if s.is_recording {
                    return;
                }
                let next = match s.config.capture_mode {
                    AudioCaptureMode::Microphone => AudioCaptureMode::SystemLoopback,
                    AudioCaptureMode::SystemLoopback => AudioCaptureMode::Both,
                    AudioCaptureMode::Both => AudioCaptureMode::Microphone,
                };
                s.config.capture_mode = next;
                s.save_all();
                s.set_notice(
                    InfoSeverity::Info,
                    format!("Input mode switched to {next:?}"),
                );
                cx.notify();
            }
            HotkeyAction::ToggleS2sMute => {
                let mut s = self.state.lock();
                s.config.s2s.enabled = !s.config.s2s.enabled;
                s.save_all();
                cx.notify();
            }
        }
    }

    pub fn toggle_live_pause(&mut self, cx: &mut Context<Self>) {
        let mut s = self.state.lock();
        if !s.is_recording {
            return;
        }
        let next = !s.is_paused;
        s.is_paused = next;
        if let Some(h) = &s.capture_handle {
            h.set_paused(next);
        }
        if next {
            s.partial(None, None, false);
            s.dictation.disarm();
            s.live_stage = Some("Paused — click Resume to continue".into());
            s.set_notice(InfoSeverity::Info, "Live capture paused.");
        } else {
            s.live_stage = Some("Listening...".into());
            s.set_notice(InfoSeverity::Success, "Live capture resumed.");
        }
        cx.notify();
    }

    pub fn restart_audio_monitor_if_active(&mut self, cx: &mut Context<Self>) {
        if self.state.lock().is_monitoring {
            self.start_audio_monitor(cx);
        }
    }

    pub fn toggle_audio_monitor(&mut self, cx: &mut Context<Self>) {
        let mut s = self.state.lock();
        if s.is_recording {
            s.set_notice(
                InfoSeverity::Info,
                "The level meter is already active during recording.",
            );
        } else if s.is_monitoring {
            s.change_audio_device(|_| {});
        } else {
            drop(s);
            self.start_audio_monitor(cx);
            return;
        }
        drop(s);
        cx.notify();
    }

    fn start_audio_monitor(&mut self, cx: &mut Context<Self>) {
        let (mode, pref_dev, loopback, vad_cfg, pp_cfg) = {
            let s = self.state.lock();
            let (mode, dev) = if let Some((ov_mode, ref ov_dev)) = s.meter_source_override {
                (ov_mode, Some(ov_dev.clone()))
            } else {
                let m = s.config.capture_mode;
                let d = match m {
                    AudioCaptureMode::Both | AudioCaptureMode::Microphone => {
                        s.config.audio.preferred_mic_device.clone()
                    }
                    AudioCaptureMode::SystemLoopback => {
                        s.config.audio.preferred_loopback_device.clone()
                    }
                };
                (m, d)
            };
            let prep = s
                .profiles
                .active_asr()
                .map(|a| a.preprocessing.clone())
                .unwrap_or_default();
            let vad_cfg = prep.to_live_vad_config(s.effective_vad());
            (
                mode,
                dev,
                s.config.audio.preferred_loopback_device.clone(),
                vad_cfg,
                prep,
            )
        };

        let state = self.state.clone();
        let mut s = self.state.lock();
        if s.is_recording {
            return;
        }
        s.change_audio_device(move |cancel| {
            let result = AudioCaptureHandle::start_monitor(
                mode,
                pref_dev.as_deref(),
                loopback.as_deref(),
                vad_cfg,
                pp_cfg,
            );
            let mut s = state.lock();
            if cancel.is_cancelled() || s.quitting {
                return;
            }
            match result {
                Ok(handle) => s.monitor_handle = Some(handle),
                Err(e) => {
                    s.is_monitoring = false;
                    s.set_notice(InfoSeverity::Warning, format!("Meter unavailable: {e}"));
                }
            }
            s.notify_ui();
        });
        s.is_monitoring = true;
        drop(s);
        cx.notify();
    }

    pub(super) fn request_current_capture(&mut self, cx: &mut Context<Self>) {
        let mode = self.state.lock().config.capture_mode;
        self.request_capture(mode, cx);
    }

    pub fn request_capture(&mut self, mode: AudioCaptureMode, cx: &mut Context<Self>) {
        {
            let mut s = self.state.lock();
            if s.is_recording && s.config.capture_mode != mode {
                return;
            }
            if !s.is_recording && s.config.confirm_transcription {
                drop(s);
                crate::capture_review::CaptureReviewWindow::open(self.state.clone(), mode, cx);
                return;
            }
            s.config.capture_mode = mode;
        }
        self.toggle_live_recording(cx);
    }

    pub fn toggle_live_recording(&mut self, cx: &mut Context<Self>) {
        let (already_recording, was_warming) = {
            let s = self.state.lock();
            (s.is_recording, s.is_warming_model)
        };
        if already_recording {
            let mut s = self.state.lock();
            let started = s.capture_handle.is_some();
            s.live_translating = false;
            s.pending_previews = Default::default();
            s.change_audio_device(|_| {});
            if let Some(sid) = s.active_history_session_id.take() {
                s.end_history_session(&sid);
            }
            s.dictation.disarm();
            s.is_recording = false;
            s.is_warming_model = false;
            s.is_paused = false;
            s.partial(None, None, false);
            s.live_stage = None;
            s.live_queue_depth = 0;
            if started {
                s.play_sound("capture_stop");
                tracing::info!("Live capture stopped");
                s.set_notice(InfoSeverity::Info, "Live capture session stopped.");
            } else if was_warming {
                s.set_notice(InfoSeverity::Info, "Model warm-up cancelled.");
            } else {
                s.set_notice(InfoSeverity::Info, "Capture cancelled.");
            }
            drop(s);
            cx.notify();
            return;
        }

        let (
            mode,
            pref_dev,
            loopback,
            vad_cfg,
            pp_cfg,
            stream_on,
            stream_ms,
            rt,
            asr_label,
            asr_model_id,
            asr_model_path,
            kyutai_model_dir,
            asr_device,
            prefer_gpu,
            warm_params,
            rt_dir,
            rt_mode,
            diar_cfg,
            reset_gen_arc,
            warm_enabled,
            idle_timeout,
            animate_warm,
        ) = {
            let s = self.state.lock();
            let mode = s.config.capture_mode;
            if let Some(reason) = s.capture_readiness_reason(mode) {
                drop(s);
                self.state.lock().set_notice(InfoSeverity::Warning, reason);
                cx.notify();
                return;
            }
            let dev = match mode {
                AudioCaptureMode::Both | AudioCaptureMode::Microphone => {
                    s.config.audio.preferred_mic_device.clone()
                }
                AudioCaptureMode::SystemLoopback => {
                    s.config.audio.preferred_loopback_device.clone()
                }
            };
            let Some(asr) = s.profiles.active_asr() else {
                drop(s);
                self.state.lock().set_notice(
                    InfoSeverity::Warning,
                    "No ASR profile configured yet. Add one in Settings → STT / ASR.",
                );
                cx.notify();
                return;
            };
            let vad_cfg = s.live_vad_config();
            let pp_cfg = asr.preprocessing.clone();
            let model_entry = s.registry.get(&asr.model_id);
            let model_path = model_entry
                .as_ref()
                .filter(|m| m.spec.runtime == st_core::ModelRuntime::WhisperCpp)
                .and_then(|m| s.registry.primary_file_for(&m.spec));
            let kyutai_dir = model_entry
                .as_ref()
                .filter(|m| {
                    matches!(
                        m.spec.runtime,
                        st_core::ModelRuntime::RustAsr(st_core::RustEngine::Kyutai)
                    )
                })
                .map(|m| s.registry.model_dir_for(&m.spec));
            let asr_device = asr.params.device.clone();
            let prefer_gpu = !matches!(asr_device, st_core::ComputeDevice::Cpu);
            (
                mode,
                dev,
                s.config.audio.preferred_loopback_device.clone(),
                vad_cfg,
                pp_cfg,
                s.config.true_live_streaming,
                s.config.streaming_interval_ms,
                s.tokio_rt.clone(),
                asr.dropdown_label(),
                asr.model_id.clone(),
                model_path,
                kyutai_dir,
                asr_device,
                prefer_gpu,
                asr.params.clone(),
                s.paths.runtimes_dir.clone(),
                s.config.runtime_resolution_mode,
                asr.diarization.clone(),
                s.diarizer_reset_gen.clone(),
                s.config.enable_model_warming,
                s.config.performance.asr_idle_timeout(),
                s.config.animations.enabled,
            )
        };

        let whisper_needs_warm = warm_enabled
            && asr_model_path
                .as_ref()
                .is_some_and(|p| !st_asr::is_whisper_model_warm(p, prefer_gpu, &warm_params));
        let kyutai_needs_warm = warm_enabled
            && kyutai_model_dir
                .as_ref()
                .is_some_and(|d| !st_asr::is_kyutai_model_warm(d, &rt_dir, &asr_device));
        let translation = super::translation_warmup::Plan::new(&self.state.lock());
        let needs_pre_warm = whisper_needs_warm || kyutai_needs_warm || translation.is_some();

        let state = self.state.clone();
        let mut s = self.state.lock();
        let merge_both = s.config.merge_both_inputs;
        let (started, ready) = tokio::sync::oneshot::channel();
        // A second press can cancel startup, even while warming up or opening a device.
        s.is_recording = true;
        s.is_warming_model = needs_pre_warm;
        s.is_paused = false;
        s.live_stage = Some(if whisper_needs_warm {
            "Warming up Whisper model…".into()
        } else if kyutai_needs_warm {
            "Warming up Kyutai model…".into()
        } else if translation.is_some() {
            "Warming up local translation…".into()
        } else {
            "Opening audio devices…".into()
        });
        s.change_audio_device(move |cancel| {
            let st_cap = Arc::clone(&state);
            let rt_dir_cap = rt_dir.clone();
            let rt_cap = rt.clone();
            let launch_capture = move |cancel: CancellationToken, warm_stage: Option<String>| {
                if cancel.is_cancelled() {
                    return;
                }
                let (registry, options) = {
                    let s = st_cap.lock();
                    let options = s.profiles.active_asr().map(|p| p.helpers).unwrap_or_default();
                    (s.registry.clone(), options)
                };
                let mut helpers = st_asr::helpers::SpeechHelpers::load(
                    &registry, options, &rt_dir_cap, rt_mode,
                    mode == AudioCaptureMode::Both && !merge_both,
                );
                if cancel.is_cancelled() {
                    return;
                }
                let detectors = std::mem::take(&mut helpers.detectors);
                match AudioCaptureHandle::start_with_detectors(
                    mode,
                    pref_dev.as_deref(),
                    loopback.as_deref(),
                    vad_cfg,
                    pp_cfg,
                    (stream_on, stream_ms),
                    merge_both,
                    detectors,
                ) {
                    Ok((handle, mut seg_rx)) => {
                        let dev_name = handle.device_name.clone();
                        let init_reset_gen =
                            reset_gen_arc.load(std::sync::atomic::Ordering::Relaxed);
                        {
                            let mut s = st_cap.lock();
                            if cancel.is_cancelled() || s.quitting {
                                return;
                            }
                            for warning in helpers.warnings.drain(..) {
                                s.push_log("WARN", "st_asr::helpers", warning);
                            }
                            handle.set_paused(s.is_paused);
                            let _ = s.worker_manager.ensure_worker(
                                WorkerRole::Asr,
                                asr_label,
                                &rt_dir_cap,
                                &asr_model_id,
                            );
                            s.clear_live_subtitles();
                            s.capture_handle = Some(handle);
                            s.is_warming_model = false;
                            let translate = s.config.enable_translate;
                            s.log_event(
                                "INFO",
                                "capture",
                                &format!(
                                    "Started {mode:?} · translation {translate} · streaming {stream_on}"
                                ),
                            );
                            s.live_queue_depth = 0;
                            s.live_stage = Some(if s.is_paused {
                                "Paused".into()
                            } else if let Some(st_msg) = warm_stage {
                                st_msg
                            } else {
                                "Listening...".into()
                            });
                            let kind = match mode {
                                AudioCaptureMode::Microphone => "live_mic",
                                AudioCaptureMode::SystemLoopback => "live_speaker",
                                AudioCaptureMode::Both => "live_both",
                            };
                            let title = format!(
                                "{} · {}",
                                if mode == AudioCaptureMode::Both {
                                    "Mic + Speaker"
                                } else if mode == AudioCaptureMode::Microphone {
                                    "Live Mic"
                                } else {
                                    "System Audio"
                                },
                                chrono::Local::now().format("%b %d, %H:%M")
                            );
                            let diar_on = s.effective_diarization();
                            let sid = s.start_history_session(kind, title, None, diar_on);
                            s.active_history_session_id = Some(sid.clone());
                            if s.config.open_subtitles_on_capture {
                                let _ = started.send(sid);
                            }
                            s.notify_ui();
                            s.play_sound("capture_start");
                            s.set_notice(
                                InfoSeverity::Success,
                                format!("Listening on '{dev_name}' ({mode:?})"),
                            );
                        }

                        let state_worker = Arc::clone(&st_cap);
                        rt_cap.spawn(async move {
                            let mut diarizer = OnlineSpeakerClusterer::new(
                                diar_cfg.similarity_threshold,
                                diar_cfg.max_speakers,
                            );
                            let mut loopback_diarizer = OnlineSpeakerClusterer::new(
                                diar_cfg.similarity_threshold,
                                diar_cfg.max_speakers,
                            );
                            let outputs = super::live_outputs::LiveOutputs::new(&cancel);
                            let mut seen_reset_gen = init_reset_gen;
                            let mut queue = std::collections::VecDeque::new();
                            loop {
                                if cancel.is_cancelled() {
                                    break;
                                }
                                if queue.is_empty() {
                                    let first = tokio::select! {
                                        _ = cancel.cancelled() => break,
                                        chunk = seg_rx.recv() => match chunk { Some(chunk) => chunk, None => break },
                                    };
                                    queue.extend(pending_speech(first, &mut seg_rx));
                                }
                                while let Ok(chunk) = seg_rx.try_recv() {
                                    enqueue_speech(&mut queue, chunk);
                                }
                                let Some(captured) = queue.pop_front() else {
                                    continue;
                                };
                                let cur_gen =
                                    reset_gen_arc.load(std::sync::atomic::Ordering::Relaxed);
                                if cur_gen != seen_reset_gen {
                                    diarizer.reset();
                                    loopback_diarizer.reset();
                                    seen_reset_gen = cur_gen;
                                }
                                if captured.is_partial {
                                    let external = state_worker
                                        .lock()
                                        .profiles
                                        .active_asr()
                                        .is_some_and(|a| a.backend.engine().is_some());
                                    let input = captured.input_source;
                                    let provisional = cancel.child_token();
                                    let prediction =
                                        process_live_partial(&state_worker, captured, &provisional);
                                    tokio::pin!(prediction);
                                    loop {
                                        tokio::select! {
                                            _ = cancel.cancelled() => break,
                                            _ = &mut prediction => break,
                                            Some(chunk) = seg_rx.recv() => {
                                                let completed = !chunk.is_partial;
                                                if completed {
                                                    state_worker.lock().finish_prediction(chunk.input_source);
                                                    if chunk.input_source == input { provisional.cancel(); }
                                                }
                                                enqueue_speech(&mut queue, chunk);
                                                // External helpers support kill_on_drop. In-process engines
                                                // finish their current call but cannot publish an obsolete preview.
                                                if completed && external { break; }
                                            }
                                        }
                                    }
                                } else {
                                    state_worker.lock().finish_prediction(captured.input_source);
                                    let clusterer = if captured.input_source
                                        == Some(AudioCaptureMode::SystemLoopback)
                                    {
                                        &mut loopback_diarizer
                                    } else {
                                        &mut diarizer
                                    };
                                    let turns = if options.pyannote && state_worker.lock().effective_diarization() {
                                        helpers.split_turns(captured.start_ms, captured.pcm_16khz)
                                    } else {
                                        vec![(captured.start_ms, captured.pcm_16khz)]
                                    };
                                    for (index, (start_ms, pcm_16khz)) in turns.into_iter().enumerate() {
                                        if cancel.is_cancelled() {
                                            break;
                                        }
                                        let turn = st_audio::CapturedSegment {
                                            start_ms,
                                            end_ms: start_ms + pcm_16khz.len() as u64 / 16,
                                            pcm_16khz,
                                            ..captured
                                        };
                                        process_live_segment(
                                            &state_worker, clusterer, turn, &cancel, &mut helpers, index > 0, &outputs,
                                        ).await;
                                    }
                                    for warning in helpers.warnings.drain(..) {
                                        state_worker.lock().push_log("WARN", "st_asr::helpers", warning);
                                    }
                                }
                            }
                            let mut s = state_worker.lock();
                            if !s.is_recording {
                                s.live_stage = None;
                                s.live_queue_depth = 0;
                                s.notify_ui();
                            }
                        });
                    }
                    Err(e) => {
                        let mut s = st_cap.lock();
                        if cancel.is_cancelled() || s.quitting {
                            return;
                        }
                        s.is_recording = false;
                        s.is_warming_model = false;
                        s.is_paused = false;
                        s.live_stage = None;
                        s.dictation.disarm();
                        s.set_notice(InfoSeverity::Error, format!("Audio capture error: {e}"));
                        s.notify_ui();
                    }
                }
            };

            if needs_pre_warm {
                let st_warm = Arc::clone(&state);
                let rt_dir_w = rt_dir.clone();
                let rt_for_launch = rt.clone();
                let warm_cancel = cancel.clone();
                let tick_cancel = cancel.clone();
                let st_tick = Arc::clone(&state);
                if animate_warm {
                    rt.spawn(async move {
                        let mut interval =
                            tokio::time::interval(std::time::Duration::from_millis(80));
                        loop {
                            tokio::select! {
                                _ = tick_cancel.cancelled() => break,
                                _ = interval.tick() => {
                                    let s = st_tick.lock();
                                    if !s.is_warming_model || s.quitting {
                                        break;
                                    }
                                    s.notify_ui();
                                }
                            }
                        }
                    });
                }
                rt_for_launch.spawn(async move {
                    let warm_stage: Option<String> = if let Some(mpath) = asr_model_path.filter(|_| whisper_needs_warm) {
                        let warm_fut = st_asr::warm_whisper_server(
                            &mpath,
                            &rt_dir_w,
                            rt_mode,
                            prefer_gpu,
                            &warm_params,
                        );
                        tokio::select! {
                            _ = warm_cancel.cancelled() => return,
                            res = warm_fut => match res {
                                Ok(dev) => Some(format!("Listening · Model warm ({dev})")),
                                Err(e) => {
                                    let mut s = st_warm.lock();
                                    s.push_log("WARN", "st_asr::whisper", format!("Warm server unavailable: {e}"));
                                    Some("Listening (CLI fallback)".into())
                                }
                            }
                        }
                    } else if let Some(mdir) = kyutai_model_dir.filter(|_| kyutai_needs_warm) {
                        let warm_fut = st_asr::warm_kyutai_worker(
                            &mdir,
                            &rt_dir_w,
                            asr_device.clone(),
                            idle_timeout,
                        );
                        tokio::select! {
                            _ = warm_cancel.cancelled() => return,
                            res = warm_fut => match res {
                                Ok(dev) => Some(format!("Listening · Model warm ({dev})")),
                                Err(e) => {
                                    let mut s = st_warm.lock();
                                    s.push_log("WARN", "st_asr::kyutai", format!("Warm-up unavailable: {e}"));
                                    None
                                }
                            }
                        }
                    } else {
                        None
                    };
                    if let Some(plan) = translation {
                        plan.run(&st_warm, &warm_cancel).await;
                    }
                    {
                        let mut s = st_warm.lock();
                        if s.quitting || warm_cancel.is_cancelled() {
                            return;
                        }
                        s.is_warming_model = false;
                        s.live_stage = Some("Opening audio devices…".into());
                        s.notify_ui();
                    }
                    let _ = tokio::task::spawn_blocking(move || {
                        launch_capture(warm_cancel, warm_stage);
                    })
                    .await;
                });
            } else {
                let stage_hint = if asr_model_path.is_some() || kyutai_model_dir.is_some() {
                    if warm_enabled {
                        Some("Listening · Model warm".into())
                    } else {
                        None
                    }
                } else {
                    None
                };
                launch_capture(cancel, stage_hint);
            }
        });
        drop(s);
        // Device startup can fail, be cancelled, or finish after another session starts.
        let state = self.state.clone();
        cx.spawn(async move |_, cx| {
            let Ok(session) = ready.await else { return };
            let _ = cx.update(|app| {
                SubtitleOverlayWindow::open_automatic(state, Some(&session), app);
            });
        })
        .detach();
        cx.notify();
    }
}
