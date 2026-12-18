use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::pages;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, HistoryRecord, InfoSeverity, NavPage, SettingsSection, UiEvent};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_asr::diarization::OnlineSpeakerClusterer;
use st_asr::{AsrRequest, transcribe_with_spec};
use st_audio::AudioCaptureHandle;
use st_core::{
    AudioCaptureMode, ModelSource, TranslatorConfig, TranslatorKind, TranslatorProfile,
    TranslatorTab, remove_repetitions,
};
use st_hotkeys::{HotkeyAction, HotkeyService};
use st_ipc::{IpcCommand, IpcResponse, start_ipc_server, start_obs_caption_bridge};
use st_translate::translate_texts;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Root Fluent Design GPUI shell modeled directly after Screen Translate v3.8.0 (PyQt-Fluent-Widgets):
/// - Collapsed-by-default 48px monochrome icon rail (expands to 210px on hamburger toggle)
/// - Rounded `#272727` content container over `#202020` chrome
/// - Quick-action launcher for the dedicated video-editor-style `SubtitleEditorWindow`
/// - Per-engine ASR & Translator profile inputs wired into Settings
/// - Event-driven Tokio -> GPUI reactivity, global hotkeys, IPC server, and OBS caption bridge
pub struct SpeechTranslateApp {
    pub state: Arc<Mutex<AppState>>,
    pub active_page: NavPage,
    pub nav_collapsed: bool,
    hotkeys: Option<HotkeyService>,
    // Text input entities for Speech-to-Speech and Settings per-engine profile editors
    pub s2s_test_input: Entity<FluentTextInput>,
    pub asr_prof_name_input: Entity<FluentTextInput>,
    pub asr_prof_url_input: Entity<FluentTextInput>,
    pub asr_prof_key_input: Entity<FluentTextInput>,
    pub asr_prof_remote_model_input: Entity<FluentTextInput>,
    pub tl_prof_name_input: Entity<FluentTextInput>,
    pub tl_prof_url_input: Entity<FluentTextInput>,
    pub tl_prof_key_input: Entity<FluentTextInput>,
    pub tl_prof_model_input: Entity<FluentTextInput>,
    pub tl_prof_prompt_input: Entity<FluentTextInput>,
}

impl SpeechTranslateApp {
    pub fn new(state: Arc<Mutex<AppState>>, cx: &mut Context<Self>) -> Self {
        let (shortcut_cfg, ipc_cfg, rt, sub_rx, ui_rx, init_asr, init_tl) = {
            let mut s = state.lock();
            let c = s.config.clone();
            let asr = s.profiles.active_asr().clone();
            let tl = s.profiles.active_translator().clone();
            (
                c.shortcuts.clone(),
                c.ipc.clone(),
                s.tokio_rt.clone(),
                s.subtitle_broadcast.subscribe(),
                s.ui_rx.take(),
                asr,
                tl,
            )
        };

        let s2s_test_input = cx.new(|cx| {
            FluentTextInput::new(
                "Hello! Speech Translate v2 real-time voice synthesis is ready.",
                "Type text to speak...",
                false,
                cx,
            )
        });
        let asr_prof_name_input = cx.new(|cx| {
            FluentTextInput::new(init_asr.name.clone(), "Profile display name...", false, cx)
        });
        let asr_prof_url_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr.base_url.clone(),
                "https://api.groq.com/openai/v1 or self-hosted WhisperX URL",
                false,
                cx,
            )
        });
        let asr_prof_key_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr.api_key.clone(),
                "API key (leave blank to use global key)",
                true,
                cx,
            )
        });
        let asr_prof_remote_model_input = cx.new(|cx| {
            FluentTextInput::new(
                init_asr.remote_model.clone(),
                "whisper-large-v3-turbo / gpt-4o-transcribe",
                false,
                cx,
            )
        });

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
            FluentTextInput::new(
                init_tl.system_template.clone(),
                "Translate from {{source_language}} to {{target_language}}...",
                false,
                cx,
            )
        });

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

        // Event-driven GPUI UI loop: drains UiEvent channel from Tokio/IPC/Downloads + polls hotkeys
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
                                    let mode = this.state.lock().config.overlay_mode;
                                    SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                                }
                                UiEvent::OpenSubtitleEditor => {
                                    SubtitleEditorWindow::open(this.state.clone(), cx);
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
                            s.is_recording || !s.active_downloads.is_empty() || s.batch_running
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
            active_page: NavPage::Transcribe,
            nav_collapsed: true, // Collapsed icon-only rail by default matching Image #1
            hotkeys,
            s2s_test_input,
            asr_prof_name_input,
            asr_prof_url_input,
            asr_prof_key_input,
            asr_prof_remote_model_input,
            tl_prof_name_input,
            tl_prof_url_input,
            tl_prof_key_input,
            tl_prof_model_input,
            tl_prof_prompt_input,
        }
    }

    /// Loads the currently selected ASR & Translator profile in Settings into the GPUI text inputs.
    pub fn load_selected_settings_profiles_into_inputs(&self, cx: &mut Context<Self>) {
        let (asr_opt, tl_opt) = {
            let s = self.state.lock();
            let asr = s
                .profiles
                .asr_profiles
                .iter()
                .find(|p| p.id == s.settings_selected_asr_profile_id)
                .cloned()
                .or_else(|| {
                    s.profiles
                        .asr_profiles
                        .iter()
                        .find(|p| p.backend == s.settings_asr_tab)
                        .cloned()
                });
            let tl = s
                .profiles
                .translator_profiles
                .iter()
                .find(|p| p.id == s.settings_selected_tl_profile_id)
                .cloned()
                .or_else(|| {
                    s.profiles
                        .translator_profiles
                        .iter()
                        .find(|p| p.tab == s.settings_tl_tab)
                        .cloned()
                });
            (asr, tl)
        };

        if let Some(asr) = asr_opt {
            self.asr_prof_name_input
                .update(cx, |i, cx| i.set_value(asr.name, cx));
            self.asr_prof_url_input
                .update(cx, |i, cx| i.set_value(asr.base_url, cx));
            self.asr_prof_key_input
                .update(cx, |i, cx| i.set_value(asr.api_key, cx));
            self.asr_prof_remote_model_input
                .update(cx, |i, cx| i.set_value(asr.remote_model, cx));
        }
        if let Some(tl) = tl_opt {
            self.tl_prof_name_input
                .update(cx, |i, cx| i.set_value(tl.name, cx));
            self.tl_prof_url_input
                .update(cx, |i, cx| i.set_value(tl.base_url, cx));
            self.tl_prof_key_input
                .update(cx, |i, cx| i.set_value(tl.api_key, cx));
            self.tl_prof_model_input
                .update(cx, |i, cx| i.set_value(tl.model, cx));
            self.tl_prof_prompt_input
                .update(cx, |i, cx| i.set_value(tl.system_template, cx));
        }
    }

    /// Commits edits from the ASR profile GPUI inputs into `ProfileStore` and persists `profiles.json`.
    pub fn save_asr_profile_inputs(&self, cx: &App) {
        let name = self.asr_prof_name_input.read(cx).value().trim().to_string();
        let url = self.asr_prof_url_input.read(cx).value().trim().to_string();
        let key = self.asr_prof_key_input.read(cx).value().trim().to_string();
        let remote = self
            .asr_prof_remote_model_input
            .read(cx)
            .value()
            .trim()
            .to_string();

        let mut s = self.state.lock();
        let sel_id = s.settings_selected_asr_profile_id.clone();
        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|p| p.id == sel_id) {
            if !name.is_empty() {
                p.name = name;
            }
            p.base_url = url;
            p.api_key = key;
            p.remote_model = remote;
            s.save_all();
            s.set_notice(InfoSeverity::Success, "Saved ASR profile settings.");
        }
    }

    /// Commits edits from the Translator profile GPUI inputs into `ProfileStore` and persists `profiles.json`.
    pub fn save_tl_profile_inputs(&self, cx: &App) {
        let name = self.tl_prof_name_input.read(cx).value().trim().to_string();
        let url = self.tl_prof_url_input.read(cx).value().trim().to_string();
        let key = self.tl_prof_key_input.read(cx).value().trim().to_string();
        let model = self.tl_prof_model_input.read(cx).value().trim().to_string();
        let prompt = self.tl_prof_prompt_input.read(cx).value().trim().to_string();

        let mut s = self.state.lock();
        let sel_id = s.settings_selected_tl_profile_id.clone();
        if let Some(p) = s
            .profiles
            .translator_profiles
            .iter_mut()
            .find(|p| p.id == sel_id)
        {
            if !name.is_empty() {
                p.name = name;
            }
            p.base_url = url;
            p.api_key = key;
            p.model = model;
            p.system_template = prompt;
            s.save_all();
            s.set_notice(InfoSeverity::Success, "Saved Translator profile settings.");
        }
    }

    fn handle_hotkey(&mut self, action: HotkeyAction, cx: &mut Context<Self>) {
        match action {
            HotkeyAction::ToggleRecord => self.toggle_live_recording(cx),
            HotkeyAction::ToggleOverlay => {
                let mode = self.state.lock().config.overlay_mode;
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
                let next = match s.config.capture_mode {
                    AudioCaptureMode::Microphone => AudioCaptureMode::SystemLoopback,
                    AudioCaptureMode::SystemLoopback => AudioCaptureMode::Microphone,
                };
                s.config.capture_mode = next;
                s.save_all();
                s.set_notice(InfoSeverity::Info, format!("Input mode switched to {next:?}"));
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
            s.set_notice(InfoSeverity::Info, "Live capture session stopped.");
            cx.notify();
            return;
        }

        let (mode, pref_dev, vad_cfg, rt) = {
            let s = self.state.lock();
            let mode = s.config.capture_mode;
            let dev = match mode {
                AudioCaptureMode::Microphone => s.config.audio.preferred_mic_device.clone(),
                AudioCaptureMode::SystemLoopback => s.config.audio.preferred_loopback_device.clone(),
            };
            (mode, dev, s.config.audio.vad.clone(), s.tokio_rt.clone())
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
                        format!("Listening on '{dev_name}' ({mode:?})"),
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
        icon_name: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.active_page == page;
        let collapsed = self.nav_collapsed;
        div()
            .id(SharedString::from(format!("nav-{page:?}")))
            .h(px(34.0))
            .px(if collapsed { px(0.0) } else { px(8.0) })
            .rounded(px(5.0))
            .flex()
            .items_center()
            .justify_center()
            .when(!collapsed, |d| d.justify_start().gap(px(10.0)))
            .cursor_pointer()
            .when(active, |d| d.bg(t.bg_control))
            .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff0a))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_page = page;
                this.state.lock().open_dropdown = None;
                if page == NavPage::Settings {
                    this.load_selected_settings_profiles_into_inputs(cx);
                }
                cx.notify();
            }))
            .when(active, |d| {
                d.child(
                    div()
                        .w(px(3.0))
                        .h(px(16.0))
                        .rounded(px(999.0))
                        .bg(t.accent),
                )
            })
            .child(fluent_icon(
                icon_name,
                16.0,
                if active { t.text_primary } else { t.text_secondary },
            ))
            .when(!collapsed, |d| {
                d.child(
                    div()
                        .text_xs()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active { t.text_primary } else { t.text_secondary })
                        .child(label.to_string()),
                )
            })
    }

    fn render_quick_action(
        &self,
        t: FluentTheme,
        id: &'static str,
        icon_name: &str,
        label: &str,
        active: bool,
        on_click: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let collapsed = self.nav_collapsed;
        div()
            .id(id)
            .h(px(34.0))
            .px(if collapsed { px(0.0) } else { px(10.0) })
            .rounded(px(5.0))
            .flex()
            .items_center()
            .justify_center()
            .when(!collapsed, |d| d.justify_start().gap(px(10.0)))
            .cursor_pointer()
            .when(active, |d| d.bg(rgba(0x22d3ee22)))
            .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff0a))))
            .on_click(cx.listener(on_click))
            .child(fluent_icon(
                icon_name,
                15.0,
                if active { t.accent } else { t.text_secondary },
            ))
            .when(!collapsed, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(if active { t.accent } else { t.text_secondary })
                        .child(label.to_string()),
                )
            })
    }
}

impl Render for SpeechTranslateApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, mica, notice, pill_text, is_recording, capture_mode, active_asr_label, deepl_status) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.notice.clone(),
                s.telemetry_snapshot.status_pill_text(),
                s.is_recording,
                s.config.capture_mode,
                s.profiles.active_asr().dropdown_label(),
                s.deepl_quota_status.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        // Keep input entities in sync with active theme
        for input in [
            &self.s2s_test_input,
            &self.asr_prof_name_input,
            &self.asr_prof_url_input,
            &self.asr_prof_key_input,
            &self.asr_prof_remote_model_input,
            &self.tl_prof_name_input,
            &self.tl_prof_url_input,
            &self.tl_prof_key_input,
            &self.tl_prof_model_input,
            &self.tl_prof_prompt_input,
        ] {
            input.update(cx, |inp, _| inp.set_theme_mode(theme_mode));
        }

        let page_content = match self.active_page {
            NavPage::Transcribe => pages::live::render_transcribe_page(self, t, cx),
            NavPage::BatchFiles => pages::batch::render_batch_files(self, t, cx),
            NavPage::SpeechToSpeech => pages::s2s::render_s2s_studio(self, t, cx),
            NavPage::History => pages::history::render_history_page(self, t, cx),
            NavPage::Log => pages::log::render_log_page(self, t, cx),
            NavPage::About => pages::about::render_about_page(self, t, cx),
            NavPage::Settings => pages::settings::render_settings_page(self, t, cx),
        };

        let is_settings = self.active_page == NavPage::Settings;
        let collapsed = self.nav_collapsed;

        div()
            .size_full()
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.0))
                    // Left Collapsible Fluent Navigation Rail (matching Images #1 & #17)
                    .child(
                        div()
                            .w(if collapsed { px(48.0) } else { px(210.0) })
                            .h_full()
                            .bg(t.bg_window)
                            .px(px(6.0))
                            .py(px(8.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    // Hamburger collapse/expand toggle
                                    .child(
                                        div()
                                            .id("nav-hamburger")
                                            .h(px(34.0))
                                            .px(if collapsed { px(0.0) } else { px(10.0) })
                                            .rounded(px(5.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(!collapsed, |d| d.justify_start().gap(px(10.0)))
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(rgba(0xffffff0a)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nav_collapsed = !this.nav_collapsed;
                                                cx.notify();
                                            }))
                                            .child(fluent_icon("menu", 16.0, t.text_secondary))
                                            .when(!collapsed, |d| {
                                                d.child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(t.text_primary)
                                                        .child("Speech Translate"),
                                                )
                                            }),
                                    )
                                    .when(!collapsed, |d| d.child(section_label(t, "Pages")))
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::Transcribe,
                                        "mic",
                                        "Transcribe",
                                        cx,
                                    ))
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::BatchFiles,
                                        "batch",
                                        "Batch Files",
                                        cx,
                                    ))
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::SpeechToSpeech,
                                        "headphones",
                                        "Speech-to-Speech",
                                        cx,
                                    ))
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::History,
                                        "history",
                                        "History",
                                        cx,
                                    ))
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::Log,
                                        "terminal",
                                        "Log",
                                        cx,
                                    ))
                                    // Divider before Capture / Quick actions (matches Image #1/#17)
                                    .child(div().my(px(6.0)).h(px(1.0)).bg(t.border_subtle))
                                    .when(!collapsed, |d| d.child(section_label(t, "Capture actions")))
                                    .child(self.render_quick_action(
                                        t,
                                        "qa-rec-mic",
                                        "mic",
                                        if is_recording && capture_mode == AudioCaptureMode::Microphone {
                                            "Stop Mic Capture"
                                        } else {
                                            "Record Microphone"
                                        },
                                        is_recording && capture_mode == AudioCaptureMode::Microphone,
                                        |this, _, _, cx| {
                                            this.state.lock().config.capture_mode =
                                                AudioCaptureMode::Microphone;
                                            this.toggle_live_recording(cx);
                                        },
                                        cx,
                                    ))
                                    .child(self.render_quick_action(
                                        t,
                                        "qa-rec-spk",
                                        "speaker",
                                        if is_recording
                                            && capture_mode == AudioCaptureMode::SystemLoopback
                                        {
                                            "Stop Speaker Capture"
                                        } else {
                                            "Record System Audio"
                                        },
                                        is_recording
                                            && capture_mode == AudioCaptureMode::SystemLoopback,
                                        |this, _, _, cx| {
                                            this.state.lock().config.capture_mode =
                                                AudioCaptureMode::SystemLoopback;
                                            this.toggle_live_recording(cx);
                                        },
                                        cx,
                                    ))
                                    .child(self.render_quick_action(
                                        t,
                                        "qa-overlay",
                                        "overlay",
                                        "Subtitle Overlay",
                                        false,
                                        |this, _, _, cx| {
                                            let mode = this.state.lock().config.overlay_mode;
                                            SubtitleOverlayWindow::open(
                                                this.state.clone(),
                                                mode,
                                                cx,
                                            );
                                        },
                                        cx,
                                    ))
                                    .child(self.render_quick_action(
                                        t,
                                        "qa-editor-win",
                                        "editor",
                                        "Subtitle Editor Window",
                                        false,
                                        |this, _, _, cx| {
                                            SubtitleEditorWindow::open(this.state.clone(), cx);
                                        },
                                        cx,
                                    )),
                            )
                            // Bottom-pinned About & Settings (exact match to Screen Translate)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .pt(px(6.0))
                                    .border_t_1()
                                    .border_color(t.border_subtle)
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::About,
                                        "info",
                                        "About",
                                        cx,
                                    ))
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::Settings,
                                        "settings",
                                        "Settings",
                                        cx,
                                    )),
                            ),
                    )
                    // Main rounded `#272727` workspace surface
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .min_w(px(0.0))
                            .mr(px(8.0))
                            .mt(px(4.0))
                            .rounded(px(8.0))
                            .bg(t.bg_canvas)
                            .border_1()
                            .border_color(t.border_subtle)
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .when_some(notice, |d, n| {
                                let (bg, border) = match n.severity {
                                    InfoSeverity::Info => (rgba(0x22d3ee18), t.accent),
                                    InfoSeverity::Success => (t.success_bg, t.success_border),
                                    InfoSeverity::Warning => (rgba(0xfacc151e), t.warning),
                                    InfoSeverity::Error => (rgba(0xf8717122), t.danger),
                                };
                                d.child(
                                    div()
                                        .mx(px(12.0))
                                        .mt(px(10.0))
                                        .px(px(10.0))
                                        .py(px(6.0))
                                        .rounded(px(6.0))
                                        .bg(bg)
                                        .border_1()
                                        .border_color(border)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(t.text_primary)
                                                .child(n.message),
                                        )
                                        .child(
                                            div()
                                                .id("dismiss-notice")
                                                .w(px(20.0))
                                                .h(px(20.0))
                                                .rounded(px(4.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(move |s| s.bg(rgba(0xffffff12)))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.state.lock().notice = None;
                                                    cx.notify();
                                                }))
                                                .child(fluent_icon("clear", 12.0, t.text_muted)),
                                        ),
                                )
                            })
                            .child(if is_settings {
                                div().flex_1().min_h(px(0.0)).overflow_hidden().child(page_content)
                            } else {
                                div()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .p(px(14.0))
                                    .overflow_hidden()
                                    .child(page_content)
                            }),
                    ),
            )
            // Subtle bottom status bar (matching Screen Translate's `DeepL Free: ...` footer)
            .child(
                div()
                    .h(px(24.0))
                    .px(px(14.0))
                    .bg(t.bg_window)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("status-hw-jump")
                                    .cursor_pointer()
                                    .text_color(t.text_secondary)
                                    .hover(move |s| s.text_color(t.accent))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.lock().settings_section =
                                            SettingsSection::HardwareDebug;
                                        this.active_page = NavPage::Settings;
                                        cx.notify();
                                    }))
                                    .child(pill_text),
                            )
                            .when(!deepl_status.starts_with("Not checked"), |d| {
                                d.child(div().text_color(t.text_muted).child(format!("·  {deepl_status}")))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .when(is_recording, |d| {
                                d.child(
                                    div()
                                        .text_color(t.danger)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("LIVE CAPTURE"),
                                )
                            })
                            .child(active_asr_label),
                    ),
            )
    }
}

fn build_translator_config_from_profile(
    base: &TranslatorConfig,
    prof: &TranslatorProfile,
) -> TranslatorConfig {
    let mut cfg = base.clone();
    match prof.tab {
        TranslatorTab::DeepL => {
            if !prof.api_key.is_empty() {
                cfg.deepl_api_key = prof.api_key.clone();
            }
            cfg.deepl_use_pro = prof.base_url.contains("api.deepl.com")
                && !prof.base_url.contains("api-free.deepl.com");
        }
        TranslatorTab::LibreTranslate => {
            if !prof.base_url.is_empty() {
                cfg.libre_url = prof.base_url.clone();
            }
            if !prof.api_key.is_empty() {
                cfg.libre_api_key = prof.api_key.clone();
            }
        }
        TranslatorTab::OpenRouter | TranslatorTab::OpenAiCompatible => {
            if !prof.base_url.is_empty() {
                cfg.llm.base_url = prof.base_url.clone();
            }
            if !prof.api_key.is_empty() {
                cfg.llm.api_key = prof.api_key.clone();
            }
            if !prof.model.is_empty() {
                cfg.llm.model = prof.model.clone();
            }
            if !prof.system_template.is_empty() {
                cfg.llm.system_prompt = prof.system_template.clone();
            }
        }
        TranslatorTab::WebTranslators => {
            if prof.kind == TranslatorKind::Yandex && !prof.api_key.is_empty() {
                cfg.yandex_api_key = prof.api_key.clone();
            }
        }
        TranslatorTab::OfflineOnnxNmt => {}
    }
    cfg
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
        asr_profile,
        tl_profile,
        tl_cfg,
        source_lang,
        target_lang,
        enable_translate,
        s2s_cfg,
        tts_profile,
        tts_spec,
        tts_api_key,
        filter,
        use_filter,
        use_dedupe,
    ) = {
        let s = state.lock();
        let asr_prof = s.profiles.active_asr().clone();
        let tl_prof = s.profiles.active_translator().clone();
        let tts_prof = s.profiles.active_tts().clone();

        let Some(mut model) = s.registry.get(&asr_prof.model_id) else {
            return;
        };
        if !asr_prof.base_url.is_empty() {
            if let ModelSource::CloudApi {
                ref mut base_url,
                ref mut remote_model_name,
                ..
            } = model.spec.source
            {
                *base_url = asr_prof.base_url.trim_end_matches('/').to_string();
                if !asr_prof.remote_model.is_empty() {
                    *remote_model_name = asr_prof.remote_model.clone();
                }
            }
        }
        let key = if !asr_prof.api_key.is_empty() {
            Some(asr_prof.api_key.clone())
        } else {
            match &model.spec.source {
                ModelSource::CloudApi { api_key_setting, .. } => s
                    .config
                    .translator
                    .cloud_api_keys
                    .get(api_key_setting)
                    .cloned(),
                _ => None,
            }
        };

        let effective_tl_cfg = build_translator_config_from_profile(&s.config.translator, &tl_prof);
        let tts_sp = s.registry.get(&tts_prof.model_id).map(|m| m.spec);
        let tts_key = if !tts_prof.api_key.is_empty() {
            Some(tts_prof.api_key.clone())
        } else {
            s.config
                .translator
                .cloud_api_keys
                .get("openai_api_key")
                .cloned()
        };

        (
            model.spec,
            s.registry.clone(),
            key,
            asr_prof,
            tl_prof,
            effective_tl_cfg,
            s.config.source_language.clone(),
            s.config.target_language.clone(),
            s.config.enable_translate,
            s.config.s2s.clone(),
            tts_prof,
            tts_sp,
            tts_key,
            s.hallucination_filter.clone(),
            s.config.enable_hallucination_filter,
            s.config.enable_repetition_removal,
        )
    };

    let speaker_id = if asr_profile.enable_diarization {
        let sig = OnlineSpeakerClusterer::quick_acoustic_signature(&captured.pcm_16khz);
        Some(diarizer.assign(&sig))
    } else {
        None
    };

    let req = AsrRequest {
        source_language: source_lang.clone(),
        translate_to_english: enable_translate
            && tl_profile.kind == TranslatorKind::WhisperNativeToEnglish,
        time_offset_ms: captured.start_ms,
        params: asr_profile.params.clone(),
    };

    match transcribe_with_spec(&spec, &registry, api_key.as_deref(), &captured.pcm_16khz, &req).await
    {
        Ok(out) => {
            let mut segments = out.segments;
            if use_filter {
                let fcfg = st_core::HallucinationFilterConfig::default();
                let lang = out.detected_language.as_deref().unwrap_or(&source_lang);
                segments.retain(|seg| !filter.is_hallucination(lang, &seg.text, &fcfg));
            }
            if use_dedupe {
                segments = remove_repetitions(segments, 1);
            }
            if segments.is_empty() {
                return;
            }

            if enable_translate && tl_profile.kind != TranslatorKind::WhisperNativeToEnglish {
                let texts: Vec<String> = segments.iter().map(|s| s.text.clone()).collect();
                let prompt = if tl_profile.system_template.is_empty() {
                    None
                } else {
                    Some(tl_profile.system_template.as_str())
                };
                if let Ok(translated) = translate_texts(
                    &tl_profile.kind,
                    &tl_cfg,
                    &texts,
                    &source_lang,
                    &target_lang,
                    prompt,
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
                    if s2s_cfg.enabled {
                        speak_batch.push(broadcast_line);
                    }

                    // Record to session History table (Screen Translate Image #6)
                    let next_id = s.history.len();
                    s.history.push(HistoryRecord {
                        id: next_id,
                        from_lang: source_lang.to_uppercase(),
                        to_lang: target_lang.to_uppercase(),
                        asr_engine: asr_profile.dropdown_label(),
                        translator: tl_profile.dropdown_label(),
                        query: seg.text.clone(),
                        result: seg.translated_text.clone().unwrap_or_default(),
                    });

                    s.live_transcript.segments.push(seg);
                }
                s.notify_ui();
            }

            // Live Speech-to-Speech playback (#65)
            if s2s_cfg.enabled && !speak_batch.is_empty() {
                if let Some(tts_model) = tts_spec {
                    let combined = speak_batch.join(" ");
                    let _ = st_tts::speak_to_device(
                        &tts_model,
                        tts_api_key.as_deref(),
                        &combined,
                        Some(&tts_profile.voice),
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
            let asr = s.profiles.active_asr();
            let tl = s.profiles.active_translator();
            let data = serde_json::json!({
                "is_recording": s.is_recording,
                "active_asr_profile": asr.id,
                "asr_label": asr.dropdown_label(),
                "asr_model": asr.model_id,
                "active_translator_profile": tl.id,
                "translator_label": tl.dropdown_label(),
                "source_language": s.config.source_language,
                "target_language": s.config.target_language,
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
            let asr_list: Vec<_> = s
                .profiles
                .asr_profiles
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "type": "asr",
                        "id": p.id,
                        "name": p.dropdown_label(),
                        "active": p.id == s.profiles.active_asr_profile_id
                    })
                })
                .collect();
            let tl_list: Vec<_> = s
                .profiles
                .translator_profiles
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "type": "translator",
                        "id": p.id,
                        "name": p.dropdown_label(),
                        "active": p.id == s.profiles.active_translator_profile_id
                    })
                })
                .collect();
            IpcResponse::ok(
                "profiles",
                Some(serde_json::json!({
                    "asr_profiles": asr_list,
                    "translator_profiles": tl_list
                })),
            )
        }
        IpcCommand::ProfileUse { profile_id } => {
            let mut s = state.lock();
            if let Ok(p) = s.profiles.set_active_asr(&profile_id) {
                let label = p.dropdown_label();
                s.save_all();
                s.notify_ui();
                return IpcResponse::ok(format!("Switched ASR profile to '{label}'"), None);
            }
            if let Ok(p) = s.profiles.set_active_translator(&profile_id) {
                let label = p.dropdown_label();
                s.save_all();
                s.notify_ui();
                return IpcResponse::ok(format!("Switched Translator profile to '{label}'"), None);
            }
            IpcResponse::err(format!("Profile '{profile_id}' not found"))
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
