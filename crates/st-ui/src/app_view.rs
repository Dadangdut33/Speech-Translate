use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::pages;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, InfoSeverity, NavPage, UiEvent};
use crate::text_input::{FluentTextInput, TextInputEvent};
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

/// Root Fluent Design GPUI View (PyQt-Fluent-Widgets / WinUI 3 layout)
/// with event-driven Tokio→GPUI reactivity, FluentTextInput entities, live IPC control,
/// global hotkeys, and native Windows 11 Mica backdrop.
pub struct SpeechTranslateApp {
    pub state: Arc<Mutex<AppState>>,
    pub active_page: NavPage,
    pub nav_collapsed: bool,
    hotkeys: Option<HotkeyService>,
    // Idiomatic GPUI Entity inputs across Editor, Settings, S2S, and Model Hub
    pub editor_text_input: Entity<FluentTextInput>,
    pub editor_tl_input: Entity<FluentTextInput>,
    pub s2s_test_input: Entity<FluentTextInput>,
    pub custom_model_name_input: Entity<FluentTextInput>,
    pub custom_model_source_input: Entity<FluentTextInput>,
    pub deepl_key_input: Entity<FluentTextInput>,
    pub yandex_key_input: Entity<FluentTextInput>,
    pub groq_key_input: Entity<FluentTextInput>,
    pub openai_key_input: Entity<FluentTextInput>,
    pub llm_url_input: Entity<FluentTextInput>,
    pub llm_model_input: Entity<FluentTextInput>,
    pub libre_url_input: Entity<FluentTextInput>,
    _subscriptions: Vec<Subscription>,
}

impl SpeechTranslateApp {
    pub fn new(state: Arc<Mutex<AppState>>, cx: &mut Context<Self>) -> Self {
        let (
            shortcut_cfg,
            ipc_cfg,
            rt,
            sub_rx,
            ui_rx,
            cfg_snapshot,
            first_cue_txt,
            first_cue_tl,
        ) = {
            let mut s = state.lock();
            let c = s.config.clone();
            let t0 = s
                .editor
                .transcript
                .segments
                .first()
                .map(|x| x.text.clone())
                .unwrap_or_default();
            let tl0 = s
                .editor
                .transcript
                .segments
                .first()
                .and_then(|x| x.translated_text.clone())
                .unwrap_or_default();
            (
                c.shortcuts.clone(),
                c.ipc.clone(),
                s.tokio_rt.clone(),
                s.subtitle_broadcast.subscribe(),
                s.ui_rx.take(),
                c,
                t0,
                tl0,
            )
        };

        let editor_text_input = cx.new(|cx| {
            FluentTextInput::new(first_cue_txt, "Select a cue to edit original text...", false, cx)
        });
        let editor_tl_input = cx.new(|cx| {
            FluentTextInput::new(first_cue_tl, "Translated text for selected cue...", false, cx)
        });
        let s2s_test_input = cx.new(|cx| {
            FluentTextInput::new(
                "Hello! Speech-Translate v2 real-time voice synthesis is working.",
                "Type text to speak...",
                false,
                cx,
            )
        });
        let custom_model_name_input = cx.new(|cx| {
            FluentTextInput::new("", "Custom model name (e.g. My Colab Whisper)...", false, cx)
        });
        let custom_model_source_input = cx.new(|cx| {
            FluentTextInput::new(
                "",
                "Local path, HF repo (owner/repo), direct .bin URL, or OpenAI-compatible http://... URL",
                false,
                cx,
            )
        });

        let deepl_key_input = cx.new(|cx| {
            FluentTextInput::new(cfg_snapshot.translator.deepl_api_key.clone(), "DeepL API Key...", true, cx)
        });
        let yandex_key_input = cx.new(|cx| {
            FluentTextInput::new(cfg_snapshot.translator.yandex_api_key.clone(), "Yandex API Key...", true, cx)
        });
        let groq_key_input = cx.new(|cx| {
            FluentTextInput::new(
                cfg_snapshot.translator.cloud_api_keys.get("groq_api_key").cloned().unwrap_or_default(),
                "gsk_... (Groq Cloud Whisper)",
                true,
                cx,
            )
        });
        let openai_key_input = cx.new(|cx| {
            FluentTextInput::new(
                cfg_snapshot.translator.cloud_api_keys.get("openai_api_key").cloned().unwrap_or_default(),
                "sk-... (OpenAI ASR/LLM/TTS)",
                true,
                cx,
            )
        });
        let llm_url_input = cx.new(|cx| {
            FluentTextInput::new(cfg_snapshot.translator.llm.base_url.clone(), "https://api.openai.com/v1 or http://localhost:11434/v1", false, cx)
        });
        let llm_model_input = cx.new(|cx| {
            FluentTextInput::new(cfg_snapshot.translator.llm.model.clone(), "gpt-4o-mini / llama3.2...", false, cx)
        });
        let libre_url_input = cx.new(|cx| {
            FluentTextInput::new(cfg_snapshot.translator.libre_url.clone(), "http://localhost:5000", false, cx)
        });

        // Subscribe to Subtitle Editor inline text input edits
        let mut subs = Vec::new();
        subs.push(cx.subscribe(&editor_text_input, |this, _, ev: &TextInputEvent, cx| {
            let (TextInputEvent::Changed(new_val) | TextInputEvent::Submit(new_val)) = ev;
            let mut s = this.state.lock();
            if let Some(idx) = s.editor.selected_index {
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    seg.text = new_val.clone();
                }
            }
            cx.notify();
        }));
        subs.push(cx.subscribe(&editor_tl_input, |this, _, ev: &TextInputEvent, cx| {
            let (TextInputEvent::Changed(new_val) | TextInputEvent::Submit(new_val)) = ev;
            let mut s = this.state.lock();
            if let Some(idx) = s.editor.selected_index {
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    seg.translated_text = if new_val.trim().is_empty() {
                        None
                    } else {
                        Some(new_val.clone())
                    };
                }
            }
            cx.notify();
        }));

        let hotkeys = HotkeyService::new(&shortcut_cfg).ok();

        // Cross-platform IPC server & optional OBS caption bridge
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

        // Event-driven GPUI UI loop: drains UiEvent channel from Tokio/IPC/Downloads + polls hotkeys & active audio meters.
        if let Some(mut rx) = ui_rx {
            cx.spawn(async move |weak, cx| loop {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                let mut events = Vec::new();
                while let Ok(ev) = rx.try_recv() {
                    events.push(ev);
                }
                let alive = weak
                    .update(cx, |this, cx| {
                        let mut dirty = !events.is_empty();
                        for ev in events {
                            match ev {
                                UiEvent::Refresh => {}
                                UiEvent::RecordToggle => this.toggle_live_recording(cx),
                                UiEvent::RecordStart => {
                                    if !this.state.lock().is_recording {
                                        this.toggle_live_recording(cx);
                                    }
                                }
                                UiEvent::RecordStop => {
                                    if this.state.lock().is_recording {
                                        this.toggle_live_recording(cx);
                                    }
                                }
                                UiEvent::ToggleOverlay => {
                                    let mode = this.state.lock().profiles.active().overlay_mode;
                                    SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                                }
                            }
                        }

                        let mut actions = Vec::new();
                        if let Some(hk) = &this.hotkeys {
                            while let Some(action) = hk.poll_action() {
                                actions.push(action);
                            }
                        }
                        for action in actions {
                            this.handle_hotkey(action, cx);
                            dirty = true;
                        }

                        let active_stream = {
                            let s = this.state.lock();
                            s.is_recording
                                || !s.active_downloads.is_empty()
                                || s.editor.player.is_playing()
                        };
                        if dirty || active_stream {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            })
            .detach();
        }

        Self {
            state,
            active_page: NavPage::LiveStudio,
            nav_collapsed: false,
            hotkeys,
            editor_text_input,
            editor_tl_input,
            s2s_test_input,
            custom_model_name_input,
            custom_model_source_input,
            deepl_key_input,
            yandex_key_input,
            groq_key_input,
            openai_key_input,
            llm_url_input,
            llm_model_input,
            libre_url_input,
            _subscriptions: subs,
        }
    }

    pub fn sync_inputs_to_config(&self, cx: &App) {
        let mut s = self.state.lock();
        s.config.translator.deepl_api_key = self.deepl_key_input.read(cx).value().trim().to_string();
        s.config.translator.yandex_api_key = self.yandex_key_input.read(cx).value().trim().to_string();
        s.config.translator.libre_url = self.libre_url_input.read(cx).value().trim().to_string();
        s.config.translator.llm.base_url = self.llm_url_input.read(cx).value().trim().to_string();
        s.config.translator.llm.model = self.llm_model_input.read(cx).value().trim().to_string();
        let openai = self.openai_key_input.read(cx).value().trim().to_string();
        let groq = self.groq_key_input.read(cx).value().trim().to_string();
        s.config.translator.llm.api_key = openai.clone();
        s.config
            .translator
            .cloud_api_keys
            .insert("openai_api_key".into(), openai);
        s.config
            .translator
            .cloud_api_keys
            .insert("groq_api_key".into(), groq);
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
                self.state
                    .lock()
                    .set_notice(InfoSeverity::Error, format!("Audio capture error: {e}"));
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, mica, notice, pill_text, active_profile_name, is_recording) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.notice.clone(),
                s.telemetry_snapshot.status_pill_text(),
                s.profiles.active().name.clone(),
                s.is_recording,
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        // Keep input entities in sync with dark/light mode
        for input in [
            &self.editor_text_input,
            &self.editor_tl_input,
            &self.s2s_test_input,
            &self.custom_model_name_input,
            &self.custom_model_source_input,
            &self.deepl_key_input,
            &self.yandex_key_input,
            &self.groq_key_input,
            &self.openai_key_input,
            &self.llm_url_input,
            &self.llm_model_input,
            &self.libre_url_input,
        ] {
            input.update(cx, |inp, _| inp.set_theme_mode(theme_mode));
        }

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
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.0))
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
    let (
        spec,
        registry,
        api_key,
        profile,
        tl_cfg,
        s2s_cfg,
        tts_spec,
        tts_api_key,
        filter,
        use_filter,
        use_dedupe,
    ) = {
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
        let tid = prof.tts_model_id.as_deref().unwrap_or("kokoro-82m-onnx");
        let tts_sp = s.registry.get(tid).map(|m| m.spec);
        let tts_key = s
            .config
            .translator
            .cloud_api_keys
            .get("openai_api_key")
            .cloned();
        (
            model.spec,
            s.registry.clone(),
            key,
            prof,
            s.config.translator.clone(),
            s.config.s2s.clone(),
            tts_sp,
            tts_key,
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

            let mut speak_batch = Vec::new();
            {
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
                    let _ = s.subtitle_broadcast.send(broadcast_line.clone());
                    if profile.enable_s2s_tts {
                        speak_batch.push(broadcast_line);
                    }
                    s.live_transcript.segments.push(seg);
                }
                s.notify_ui();
            }

            // Live Speech-to-Speech playback (#65)
            if profile.enable_s2s_tts && !speak_batch.is_empty() {
                if let Some(tts_model) = tts_spec {
                    let combined = speak_batch.join(" ");
                    let _ = st_tts::speak_to_device(
                        &tts_model,
                        tts_api_key.as_deref(),
                        &combined,
                        profile.tts_voice.as_deref(),
                        s2s_cfg.speed,
                        s2s_cfg.output_device,
                    )
                    .await;
                }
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
                    s.notify_ui();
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
            s.notify_ui();
            IpcResponse::ok(format!("Queued {} file(s)", paths.len()), None)
        }
        IpcCommand::RecordStart => {
            let _ = state.lock().ui_tx.send(UiEvent::RecordStart);
            IpcResponse::ok("Recording start requested", None)
        }
        IpcCommand::RecordStop => {
            let _ = state.lock().ui_tx.send(UiEvent::RecordStop);
            IpcResponse::ok("Recording stop requested", None)
        }
        IpcCommand::RecordToggle => {
            let _ = state.lock().ui_tx.send(UiEvent::RecordToggle);
            IpcResponse::ok("Recording toggle requested", None)
        }
        IpcCommand::OverlayToggle => {
            let _ = state.lock().ui_tx.send(UiEvent::ToggleOverlay);
            IpcResponse::ok("Overlay toggle requested", None)
        }
    }
}
