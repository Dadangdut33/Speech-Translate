use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::pages;
use crate::state::{AppState, InfoSeverity, NavPage};
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_asr::diarization::OnlineSpeakerClusterer;
use st_asr::{AsrRequest, transcribe_with_spec};
use st_audio::AudioCaptureHandle;
use st_core::{AudioCaptureMode, ModelSource, ThemeMode, TranslatorKind, remove_repetitions};
use st_hotkeys::{HotkeyAction, HotkeyService};
use st_ipc::{IpcCommand, IpcResponse, start_ipc_server, start_obs_caption_bridge};
use st_translate::translate_texts;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Root Fluent Design GPUI View (PyQt-Fluent-Widgets / WinUI 3 layout).
pub struct SpeechTranslateApp {
    pub state: Arc<Mutex<AppState>>,
    pub active_page: NavPage,
    pub nav_collapsed: bool,
    hotkeys: Option<HotkeyService>,
}

impl SpeechTranslateApp {
    pub fn new(state: Arc<Mutex<AppState>>, cx: &mut Context<Self>) -> Self {
        let (shortcut_cfg, ipc_cfg, rt, sub_rx) = {
            let s = state.lock();
            (
                s.config.shortcuts.clone(),
                s.config.ipc.clone(),
                s.tokio_rt.clone(),
                s.subtitle_broadcast.subscribe(),
            )
        };

        let hotkeys = HotkeyService::new(&shortcut_cfg).ok();

        // Start cross-platform IPC server & optional OBS caption bridge on the Tokio runtime
        let state_ipc = Arc::clone(&state);
        let ipc_cancel = CancellationToken::new();
        if ipc_cfg.enabled {
            let sock = ipc_cfg.socket_name.clone();
            let cancel_clone = ipc_cancel.clone();
            rt.spawn(async move {
                if let Ok(mut rx) = start_ipc_server(&sock, cancel_clone).await {
                    while let Some(call) = rx.recv().await {
                        let resp = handle_ipc_command(&state_ipc, call.command);
                        let _ = call.reply_tx.send(resp);
                    }
                }
            });
        }
        if ipc_cfg.enable_obs_http_bridge {
            let port = ipc_cfg.obs_bridge_port;
            let cancel_obs = ipc_cancel.clone();
            rt.spawn(async move {
                let _ = start_obs_caption_bridge(port, sub_rx, cancel_obs).await;
            });
        }

        // Smooth 120ms UI refresh + global hotkey poller
        cx.spawn(async move |weak, cx| loop {
            cx.background_executor().timer(Duration::from_millis(120)).await;
            let alive = weak
                .update(cx, |this, cx| {
                    let mut actions = Vec::new();
                    if let Some(hk) = &this.hotkeys {
                        while let Some(action) = hk.poll_action() {
                            actions.push(action);
                        }
                    }
                    for action in actions {
                        this.handle_hotkey(action, cx);
                    }
                    let should_notify = {
                        let s = this.state.lock();
                        s.is_recording || !s.active_downloads.is_empty()
                    };
                    if should_notify {
                        cx.notify();
                    }
                })
                .is_ok();
            if !alive {
                break;
            }
        })
        .detach();

        Self {
            state,
            active_page: NavPage::LiveStudio,
            nav_collapsed: false,
            hotkeys,
        }
    }

    fn handle_hotkey(&mut self, action: HotkeyAction, cx: &mut Context<Self>) {
        match action {
            HotkeyAction::ToggleRecord => self.toggle_live_recording(cx),
            HotkeyAction::ToggleOverlay => {
                let mode = self.state.lock().profiles.active().overlay_mode;
                SubtitleOverlayWindow::open(self.state.clone(), mode, cx);
            }
            HotkeyAction::ToggleClickThrough => {
                let mut s = self.state.lock();
                s.config.overlay.click_through = !s.config.overlay.click_through;
                let on = s.config.overlay.click_through;
                s.set_notice(
                    InfoSeverity::Info,
                    format!("Overlay click-through: {}", if on { "ON" } else { "OFF" }),
                );
                cx.notify();
            }
            HotkeyAction::ClearSubtitles => {
                self.state.lock().clear_live_subtitles();
                cx.notify();
            }
            HotkeyAction::SwitchInputMode => {
                let mut s = self.state.lock();
                let next = match s.profiles.active().capture_mode {
                    AudioCaptureMode::Microphone => AudioCaptureMode::SystemLoopback,
                    AudioCaptureMode::SystemLoopback => AudioCaptureMode::Microphone,
                };
                s.profiles.active_mut().capture_mode = next;
                s.save_all();
                s.set_notice(InfoSeverity::Info, format!("Input mode switched to {next:?}"));
                cx.notify();
            }
            HotkeyAction::ToggleS2sMute => {
                let mut s = self.state.lock();
                let next = !s.profiles.active().enable_s2s_tts;
                s.profiles.active_mut().enable_s2s_tts = next;
                s.save_all();
                cx.notify();
            }
        }
    }

    /// Starts or stops the real-time Audio Capture → VAD → ASR → Diarization → Translate pipeline.
    pub fn toggle_live_recording(&mut self, cx: &mut Context<Self>) {
        let already_recording = self.state.lock().is_recording;
        if already_recording {
            let mut s = self.state.lock();
            if let Some(h) = s.capture_handle.take() {
                h.flush_remaining();
            }
            if let Some(tok) = s.recording_cancel.take() {
                tok.cancel();
            }
            s.is_recording = false;
            s.set_notice(InfoSeverity::Info, "Live recording session stopped.");
            cx.notify();
            return;
        }

        let (mode, pref_dev, vad_cfg, rt) = {
            let s = self.state.lock();
            let p = s.profiles.active();
            let dev = match p.capture_mode {
                AudioCaptureMode::Microphone => s.config.audio.preferred_mic_device.clone(),
                AudioCaptureMode::SystemLoopback => s.config.audio.preferred_loopback_device.clone(),
            };
            (p.capture_mode, dev, s.config.audio.vad.clone(), s.tokio_rt.clone())
        };

        match AudioCaptureHandle::start(mode, pref_dev.as_deref(), vad_cfg) {
            Ok((handle, mut seg_rx)) => {
                let dev_name = handle.device_name.clone();
                let cancel = CancellationToken::new();
                {
                    let mut s = self.state.lock();
                    s.capture_handle = Some(handle);
                    s.recording_cancel = Some(cancel.clone());
                    s.is_recording = true;
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Recording live from '{dev_name}' ({mode:?})"),
                    );
                }

                let state_worker = Arc::clone(&self.state);
                rt.spawn(async move {
                    let mut diarizer = OnlineSpeakerClusterer::new(0.82, 6);
                    loop {
                        tokio::select! {
                            _ = cancel.cancelled() => break,
                            maybe_seg = seg_rx.recv() => {
                                let Some(captured) = maybe_seg else { break };
                                process_live_segment(&state_worker, &mut diarizer, captured).await;
                            }
                        }
                    }
                });
            }
            Err(e) => {
                self.state.lock().set_notice(
                    InfoSeverity::Error,
                    format!("Audio capture error: {e}"),
                );
            }
        }
        cx.notify();
    }

    fn render_nav_item(
        &self,
        t: FluentTheme,
        page: NavPage,
        icon: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.active_page == page;
        div()
            .id(SharedString::from(format!("nav-{page:?}")))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .when(active, |d| d.bg(t.bg_card))
            .when(!active, |d| d.hover(move |s| s.bg(t.bg_layer)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_page = page;
                cx.notify();
            }))
            // Signature PyQt-Fluent-Widgets 3px vertical accent pill
            .child(
                div()
                    .w(px(3.0))
                    .h(px(16.0))
                    .rounded(px(999.0))
                    .bg(if active { t.accent } else { rgba(0x00000000) }),
            )
            .child(div().text_sm().child(icon.to_string()))
            .when(!self.nav_collapsed, |d| {
                d.child(
                    div()
                        .text_xs()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active { t.text_primary } else { t.text_secondary })
                        .child(label.to_string()),
                )
            })
    }
}

impl Render for SpeechTranslateApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, notice, pill_text, active_profile_name, is_recording) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.notice.clone(),
                s.telemetry_snapshot.status_pill_text(),
                s.profiles.active().name.clone(),
                s.is_recording,
            )
        };
        let t = FluentTheme::from_mode(theme_mode);

        let page_content = match self.active_page {
            NavPage::LiveStudio => pages::live::render_live_studio(self, t, cx),
            NavPage::BatchFiles => pages::batch::render_batch_files(self, t, cx),
            NavPage::SubtitleEditor => pages::editor::render_subtitle_editor(self, t, cx),
            NavPage::SpeechToSpeech => pages::s2s::render_s2s_studio(self, t, cx),
            NavPage::ModelHub => pages::models::render_model_hub(self, t, cx),
            NavPage::TelemetryLogs => pages::telemetry::render_telemetry_logs(self, t, cx),
            NavPage::Settings => pages::settings::render_settings(self, t, cx),
        };

        div()
            .size_full()
            .bg(t.bg_base)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            // Top Fluent Header Bar
            .child(
                div()
                    .h(px(44.0))
                    .px(px(14.0))
                    .bg(t.bg_nav)
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .id("nav-collapse-btn")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(t.bg_card))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.nav_collapsed = !this.nav_collapsed;
                                        cx.notify();
                                    }))
                                    .child("☰"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Speech-Translate v2"),
                            )
                            .child(badge(rgba(0x4cc2ff22), t.accent, "Rust • GPUI • Fluent")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .when(is_recording, |d| {
                                d.child(badge(rgba(0xff6b7a2c), t.danger, "● LIVE RECORDING"))
                            })
                            .child(badge(t.bg_card, t.text_secondary, format!("Profile: {active_profile_name}")))
                            .child(
                                fluent_button_base(t, false)
                                    .id("hdr-theme-toggle")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.theme = match s.config.theme {
                                            ThemeMode::Dark | ThemeMode::System => ThemeMode::Light,
                                            ThemeMode::Light => ThemeMode::Dark,
                                        };
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child(if t.is_dark { "☀ Light" } else { "🌙 Dark" }),
                            ),
                    ),
            )
            // Main Body: Fluent NavigationView + Scrollable Page Area
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.0))
                    // Left Fluent Navigation Rail
                    .child(
                        div()
                            .w(if self.nav_collapsed { px(58.0) } else { px(214.0) })
                            .h_full()
                            .bg(t.bg_nav)
                            .border_r_1()
                            .border_color(t.border_subtle)
                            .p(px(8.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(self.render_nav_item(t, NavPage::LiveStudio, "🎙️", "Live Studio", cx))
                                    .child(self.render_nav_item(t, NavPage::BatchFiles, "📂", "Batch & Files", cx))
                                    .child(self.render_nav_item(t, NavPage::SubtitleEditor, "🎬", "Subtitle Editor", cx))
                                    .child(self.render_nav_item(t, NavPage::SpeechToSpeech, "🗣️", "Speech-to-Speech", cx))
                                    .child(self.render_nav_item(t, NavPage::ModelHub, "📦", "Model Hub", cx)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .pt(px(8.0))
                                    .border_t_1()
                                    .border_color(t.border_subtle)
                                    .child(self.render_nav_item(t, NavPage::TelemetryLogs, "📊", "Telemetry & Logs", cx))
                                    .child(self.render_nav_item(t, NavPage::Settings, "⚙️", "Settings", cx)),
                            ),
                    )
                    // Right Content Surface
                    .child(
                        div()
                            .id("main-scroll-area")
                            .flex_1()
                            .h_full()
                            .overflow_y_scroll()
                            .p(px(20.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .when_some(notice, |d, n| {
                                let (bg, accent) = match n.severity {
                                    InfoSeverity::Info => (rgba(0x4cc2ff1f), t.accent),
                                    InfoSeverity::Success => (rgba(0x6ccb5f22), t.success),
                                    InfoSeverity::Warning => (rgba(0xfce10022), t.warning),
                                    InfoSeverity::Error => (rgba(0xff6b7a26), t.danger),
                                };
                                d.child(
                                    div()
                                        .px(px(12.0))
                                        .py(px(8.0))
                                        .rounded(px(8.0))
                                        .bg(bg)
                                        .border_1()
                                        .border_color(accent)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(div().text_xs().text_color(t.text_primary).child(n.message))
                                        .child(
                                            div()
                                                .id("dismiss-notice")
                                                .text_xs()
                                                .text_color(t.text_muted)
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.state.lock().notice = None;
                                                    cx.notify();
                                                }))
                                                .child("✕"),
                                        ),
                                )
                            })
                            .child(page_content),
                    ),
            )
            // Bottom Status Bar with Hardware Acceleration Pill (#81)
            .child(
                div()
                    .h(px(28.0))
                    .px(px(14.0))
                    .bg(t.bg_nav)
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .text_color(t.text_muted)
                    .child(
                        div()
                            .id("status-gpu-pill")
                            .cursor_pointer()
                            .text_color(t.text_secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_page = NavPage::TelemetryLogs;
                                cx.notify();
                            }))
                            .child(format!("⚡ {pill_text}")),
                    )
                    .child("Windows • Linux • macOS • IPC Ready"),
            )
    }
}

async fn process_live_segment(
    state: &Arc<Mutex<AppState>>,
    diarizer: &mut OnlineSpeakerClusterer,
    captured: st_audio::CapturedSegment,
) {
    let (spec, registry, api_key, profile, tl_cfg, filter, use_filter, use_dedupe) = {
        let s = state.lock();
        let prof = s.profiles.active().clone();
        let Some(model) = s.registry.get(&prof.asr_model_id) else {
            return;
        };
        let key = match &model.spec.source {
            ModelSource::CloudApi { api_key_setting, .. } => s
                .config
                .translator
                .cloud_api_keys
                .get(api_key_setting)
                .cloned(),
            _ => None,
        };
        (
            model.spec,
            s.registry.clone(),
            key,
            prof,
            s.config.translator.clone(),
            s.hallucination_filter.clone(),
            s.config.enable_hallucination_filter,
            s.config.enable_repetition_removal,
        )
    };

    let speaker_id = if profile.enable_diarization {
        let sig = OnlineSpeakerClusterer::quick_acoustic_signature(&captured.pcm_16khz);
        Some(diarizer.assign(&sig))
    } else {
        None
    };

    let params = profile
        .asr_params_override
        .unwrap_or_else(|| spec.params.clone());
    let req = AsrRequest {
        source_language: profile.source_language.clone(),
        translate_to_english: profile.translator == TranslatorKind::WhisperNativeToEnglish,
        time_offset_ms: captured.start_ms,
        params,
    };

    match transcribe_with_spec(&spec, &registry, api_key.as_deref(), &captured.pcm_16khz, &req).await
    {
        Ok(out) => {
            let mut segments = out.segments;
            if use_filter {
                let fcfg = st_core::HallucinationFilterConfig::default();
                let lang = out
                    .detected_language
                    .as_deref()
                    .unwrap_or(&profile.source_language);
                segments.retain(|seg| !filter.is_hallucination(lang, &seg.text, &fcfg));
            }
            if use_dedupe {
                segments = remove_repetitions(segments, 1);
            }
            if segments.is_empty() {
                return;
            }

            if profile.enable_translate && profile.translator != TranslatorKind::WhisperNativeToEnglish {
                let texts: Vec<String> = segments.iter().map(|s| s.text.clone()).collect();
                if let Ok(translated) = translate_texts(
                    &profile.translator,
                    &tl_cfg,
                    &texts,
                    &profile.source_language,
                    &profile.target_language,
                    profile.llm_prompt.as_deref(),
                )
                .await
                {
                    for (seg, tl) in segments.iter_mut().zip(translated.into_iter()) {
                        seg.translated_text = Some(tl);
                    }
                }
            }

            let mut s = state.lock();
            s.telemetry.record_inference(
                spec.display_name.clone(),
                out.accelerator,
                out.audio_duration_ms,
                out.inference_ms,
            );
            s.telemetry_snapshot = s.telemetry.snapshot();

            for mut seg in segments {
                if let Some(ref sid) = speaker_id {
                    s.live_transcript.ensure_speaker(sid);
                    seg.speaker_id = Some(sid.clone());
                }
                let broadcast_line = seg
                    .translated_text
                    .clone()
                    .unwrap_or_else(|| seg.text.clone());
                let _ = s.subtitle_broadcast.send(broadcast_line);
                s.live_transcript.segments.push(seg);
            }
        }
        Err(e) => {
            state
                .lock()
                .set_notice(InfoSeverity::Warning, format!("ASR: {e}"));
        }
    }
}

fn handle_ipc_command(state: &Arc<Mutex<AppState>>, cmd: IpcCommand) -> IpcResponse {
    match cmd {
        IpcCommand::Ping => IpcResponse::ok("pong", None),
        IpcCommand::Status => {
            let s = state.lock();
            let data = serde_json::json!({
                "is_recording": s.is_recording,
                "active_profile": s.profiles.active().id,
                "asr_model": s.profiles.active().asr_model_id,
                "translator": s.profiles.active().translator,
                "segments": s.live_transcript.segments.len(),
                "hardware": s.telemetry_snapshot.status_pill_text(),
            });
            IpcResponse::ok("status", Some(data))
        }
        IpcCommand::SubtitleClear => {
            state.lock().clear_live_subtitles();
            IpcResponse::ok("Subtitles cleared", None)
        }
        IpcCommand::ProfileList => {
            let s = state.lock();
            let list: Vec<_> = s
                .profiles
                .profiles
                .iter()
                .map(|p| serde_json::json!({"id": p.id, "name": p.name, "active": p.id == s.profiles.active_profile_id}))
                .collect();
            IpcResponse::ok("profiles", Some(serde_json::Value::Array(list)))
        }
        IpcCommand::ProfileUse { profile_id } => {
            let mut s = state.lock();
            match s.profiles.set_active(&profile_id) {
                Ok(p) => {
                    let name = p.name.clone();
                    s.save_all();
                    IpcResponse::ok(format!("Switched to profile '{name}'"), None)
                }
                Err(e) => IpcResponse::err(e.to_string()),
            }
        }
        IpcCommand::OpenFiles { paths } => {
            let mut s = state.lock();
            for p in &paths {
                s.batch_queue.push(crate::state::BatchQueueItem {
                    path: p.clone(),
                    status: "Queued".into(),
                    segments_count: 0,
                });
            }
            IpcResponse::ok(format!("Queued {} file(s)", paths.len()), None)
        }
        IpcCommand::RecordStart | IpcCommand::RecordStop | IpcCommand::RecordToggle | IpcCommand::OverlayToggle => {
            IpcResponse::ok("Command acknowledged", None)
        }
    }
}
