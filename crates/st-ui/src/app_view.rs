use crate::anim::UiAnimator;
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::pages;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, InfoSeverity, NavPage, OpenDropdown, SettingsSection, UiEvent};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_asr::diarization::OnlineSpeakerClusterer;
use st_asr::{AsrRequest, transcribe_with_spec};
use st_audio::AudioCaptureHandle;
use st_core::{
    AudioCaptureMode, CustomTaskStep, ModelSource, TranslatorConfig, TranslatorKind,
    TranslatorProfile, TranslatorTab, is_hallucination_in_packs, remove_repetitions,
};
use st_hotkeys::{HotkeyAction, HotkeyService};
use st_ipc::{IpcCommand, IpcResponse, start_ipc_server, start_obs_caption_bridge};
use st_models::WorkerRole;
use st_translate::translate_texts;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Root Fluent Design GPUI shell featuring:
/// - Smooth cubic-ease-out GPUI animations (`UiAnimator` + `request_animation_frame`)
/// - Sliding cyan active indicator pill on left rail
/// - Click-outside + Escape dropdown dismissal & draggable split-pane tracking
/// - Auto-collapsing Settings sidebar on narrow widths
/// - Live 1-second worker RAM/CPU telemetry & auto-unload tick
/// - ShareX-style Custom Task executor & multi-pack Hallucination Filtering
pub struct SpeechTranslateApp {
    pub state: Arc<Mutex<AppState>>,
    pub active_page: NavPage,
    pub nav_collapsed: bool,
    pub settings_sidebar_collapsed: bool,
    pub settings_sidebar_manual_pin: Option<bool>,
    pub animator: UiAnimator,
    // Transcribe top/bottom split-pane drag state
    pub dragging_split: bool,
    pub split_drag_start_y: f32,
    pub split_drag_start_ratio: f32,
    pub split_drag_avail_h: f32,
    hotkeys: Option<HotkeyService>,
    // Text input entities across S2S, ASR/Translator profiles, Hallucination Filters, Overlay Toolbar & Custom Tasks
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
    pub hal_pack_name_input: Entity<FluentTextInput>,
    pub hal_rule_lang_input: Entity<FluentTextInput>,
    pub hal_rule_pattern_input: Entity<FluentTextInput>,
    pub tb_item_label_input: Entity<FluentTextInput>,
    pub tb_item_bg_input: Entity<FluentTextInput>,
    pub task_name_input: Entity<FluentTextInput>,
    pub task_desc_input: Entity<FluentTextInput>,
    pub task_hotkey_input: Entity<FluentTextInput>,
    pub task_cmd_input: Entity<FluentTextInput>,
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
                "https://api.groq.com/openai/v1 or self-hosted ASR URL",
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

        let hal_pack_name_input = cx.new(|cx| {
            FluentTextInput::new("", "New filter pack name (e.g. Gaming Stream)...", false, cx)
        });
        let hal_rule_lang_input = cx.new(|cx| {
            FluentTextInput::new("*", "Language (*, en, ja, id...)", false, cx)
        });
        let hal_rule_pattern_input = cx.new(|cx| {
            FluentTextInput::new("", "Phrase or regex to suppress...", false, cx)
        });
        let tb_item_label_input = cx.new(|cx| {
            FluentTextInput::new("", "Toolbar item label / tooltip...", false, cx)
        });
        let tb_item_bg_input = cx.new(|cx| {
            FluentTextInput::new("", "Optional hex background (#22D3EE)...", false, cx)
        });
        let task_name_input = cx.new(|cx| {
            FluentTextInput::new("", "Custom task name...", false, cx)
        });
        let task_desc_input = cx.new(|cx| {
            FluentTextInput::new("", "What this workflow does...", false, cx)
        });
        let task_hotkey_input = cx.new(|cx| {
            FluentTextInput::new("Alt+Shift+3", "Hotkey (e.g. Alt+Shift+3)", false, cx)
        });
        let task_cmd_input = cx.new(|cx| {
            FluentTextInput::new("", "Optional shell command or webhook...", false, cx)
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

        // Background 1-second worker telemetry & idle auto-unload sampler
        let state_perf = Arc::clone(&state);
        rt.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let mut s = state_perf.lock();
                let policy = s.config.performance.clone();
                let (snap, unloaded) = s.worker_manager.tick(&policy);
                s.perf_snapshot = snap;
                if !unloaded.is_empty() {
                    s.push_log(
                        "INFO",
                        "st_models::workers",
                        format!("Auto-unloaded {} idle worker(s) to reclaim RAM/VRAM", unloaded.len()),
                    );
                }
            }
        });

        // Event-driven GPUI UI loop
        if let Some(mut rx) = ui_rx {
            cx.spawn(async move |weak, cx| {
                let mut tick_count: u32 = 0;
                loop {
                    cx.background_executor().timer(Duration::from_millis(80)).await;
                    tick_count = tick_count.wrapping_add(1);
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
                                    UiEvent::OpenSettingsSection(sec) => {
                                        this.navigate_to_settings_section(sec, cx);
                                    }
                                    UiEvent::RunCustomTask(task_id) => {
                                        this.run_custom_task(&task_id, cx);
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

                            let perf_visible = this.active_page == NavPage::Settings
                                && this.state.lock().settings_section == SettingsSection::Performance
                                && tick_count % 12 == 0;

                            let active_stream = {
                                let s = this.state.lock();
                                s.is_recording
                                    || !s.active_downloads.is_empty()
                                    || s.batch_running
                                    || perf_visible
                            };
                            if dirty || active_stream {
                                cx.notify();
                            }
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            })
            .detach();
        }

        Self {
            state,
            active_page: NavPage::Transcribe,
            nav_collapsed: true,
            settings_sidebar_collapsed: false,
            settings_sidebar_manual_pin: None,
            animator: UiAnimator::default(),
            dragging_split: false,
            split_drag_start_y: 0.0,
            split_drag_start_ratio: 0.50,
            split_drag_avail_h: 400.0,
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
            hal_pack_name_input,
            hal_rule_lang_input,
            hal_rule_pattern_input,
            tb_item_label_input,
            tb_item_bg_input,
            task_name_input,
            task_desc_input,
            task_hotkey_input,
            task_cmd_input,
        }
    }

    pub fn navigate_to_page(&mut self, page: NavPage, cx: &mut Context<Self>) {
        let anim_cfg = {
            let mut s = self.state.lock();
            s.open_dropdown = None;
            s.config.animations.clone()
        };
        if self.active_page != page {
            self.active_page = page;
            self.animator
                .trigger_page_switch(page.top_slot_index(), &anim_cfg);
        }
        if page == NavPage::Settings {
            self.load_selected_settings_profiles_into_inputs(cx);
        }
        cx.notify();
    }

    pub fn navigate_to_settings_section(
        &mut self,
        section: SettingsSection,
        cx: &mut Context<Self>,
    ) {
        let anim_cfg = {
            let mut s = self.state.lock();
            s.settings_section = section;
            s.open_dropdown = None;
            s.config.animations.clone()
        };
        if self.active_page != NavPage::Settings {
            self.active_page = NavPage::Settings;
            self.animator.trigger_page_switch(None, &anim_cfg);
        }
        self.animator.trigger_settings_switch(&anim_cfg);
        self.load_selected_settings_profiles_into_inputs(cx);
        cx.notify();
    }

    pub fn toggle_dropdown(&mut self, dd: OpenDropdown, cx: &mut Context<Self>) {
        let (opened, anim_cfg) = {
            let mut s = self.state.lock();
            let now_open = if s.open_dropdown == Some(dd) {
                s.open_dropdown = None;
                false
            } else {
                s.open_dropdown = Some(dd);
                true
            };
            (now_open, s.config.animations.clone())
        };
        if opened {
            self.animator.trigger_popup_open(&anim_cfg);
        }
        cx.notify();
    }

    pub fn toggle_settings_sidebar(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings_sidebar_collapsed;
        self.settings_sidebar_collapsed = next;
        self.settings_sidebar_manual_pin = Some(next);
        let anim_cfg = self.state.lock().config.animations.clone();
        self.animator.set_settings_sidebar_collapsed(next, &anim_cfg);
        cx.notify();
    }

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

    pub fn load_editing_toolbar_item_into_inputs(&self, cx: &mut Context<Self>) {
        let item_opt = {
            let s = self.state.lock();
            s.editing_toolbar_item_id.as_ref().and_then(|id| {
                s.overlay_toolbar.iter().find(|it| &it.id == id).cloned()
            })
        };
        if let Some(it) = item_opt {
            self.tb_item_label_input
                .update(cx, |i, cx| i.set_value(it.label, cx));
            self.tb_item_bg_input
                .update(cx, |i, cx| i.set_value(it.bg_color_hex, cx));
        }
    }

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

    /// Executes a ShareX-style Custom Task step sequence.
    pub fn run_custom_task(&mut self, task_id: &str, cx: &mut Context<Self>) {
        let task = {
            let s = self.state.lock();
            s.custom_tasks.iter().find(|t| t.id == task_id).cloned()
        };
        let Some(task) = task else {
            self.state
                .lock()
                .set_notice(InfoSeverity::Warning, format!("Custom task '{task_id}' not found."));
            return;
        };

        for step in &task.steps {
            match step {
                CustomTaskStep::SwitchAsrProfile { profile_id } => {
                    let mut s = self.state.lock();
                    let _ = s.profiles.set_active_asr(profile_id);
                    s.save_all();
                }
                CustomTaskStep::SwitchTranslatorProfile { profile_id } => {
                    let mut s = self.state.lock();
                    let _ = s.profiles.set_active_translator(profile_id);
                    s.save_all();
                }
                CustomTaskStep::StartMicCapture => {
                    self.state.lock().config.capture_mode = AudioCaptureMode::Microphone;
                    if !self.state.lock().is_recording {
                        self.toggle_live_recording(cx);
                    }
                }
                CustomTaskStep::StartSpeakerCapture => {
                    self.state.lock().config.capture_mode = AudioCaptureMode::SystemLoopback;
                    if !self.state.lock().is_recording {
                        self.toggle_live_recording(cx);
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
                    let (phrase, spec_opt, api_key, voice, speed, out_dev, rt) = {
                        let s = self.state.lock();
                        let text = s
                            .live_transcript
                            .segments
                            .last()
                            .and_then(|x| x.translated_text.clone().or_else(|| Some(x.text.clone())))
                            .unwrap_or_default();
                        let tts = s.profiles.active_tts();
                        let spec = s.registry.get(&tts.model_id).map(|m| m.spec);
                        let key = (!tts.api_key.is_empty()).then(|| tts.api_key.clone());
                        (
                            text,
                            spec,
                            key,
                            tts.voice.clone(),
                            s.config.s2s.speed,
                            s.config.s2s.output_device.clone(),
                            s.tokio_rt.clone(),
                        )
                    };
                    if !phrase.is_empty() {
                        if let Some(spec) = spec_opt {
                            rt.spawn(async move {
                                let _ = st_tts::speak_to_device(
                                    &spec,
                                    api_key.as_deref(),
                                    &phrase,
                                    Some(&voice),
                                    speed,
                                    out_dev,
                                )
                                .await;
                            });
                        }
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

        self.state
            .lock()
            .set_notice(InfoSeverity::Success, format!("Executed Custom Task: {}", task.name));
        cx.notify();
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

        let (mode, pref_dev, vad_cfg, rt, asr_label, asr_model_id, rt_dir) = {
            let s = self.state.lock();
            let mode = s.config.capture_mode;
            if let Some(reason) = s.capture_readiness_reason(mode) {
                drop(s);
                self.state.lock().set_notice(InfoSeverity::Warning, reason);
                cx.notify();
                return;
            }
            let dev = match mode {
                AudioCaptureMode::Microphone => s.config.audio.preferred_mic_device.clone(),
                AudioCaptureMode::SystemLoopback => s.config.audio.preferred_loopback_device.clone(),
            };
            let asr = s.profiles.active_asr();
            (
                mode,
                dev,
                s.config.audio.vad.clone(),
                s.tokio_rt.clone(),
                asr.dropdown_label(),
                asr.model_id.clone(),
                s.paths.runtimes_dir.clone(),
            )
        };

        // Ensure isolated ASR worker process is warm and tracked in Performance telemetry
        {
            let mut s = self.state.lock();
            let _ = s
                .worker_manager
                .ensure_worker(WorkerRole::Asr, asr_label, &rt_dir, &asr_model_id);
        }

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
        show_static_pill: bool,
        show_label: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.active_page == page;
        let btn = div()
            .id(SharedString::from(format!("nav-{page:?}")))
            .h(px(34.0))
            .px(if !show_label { px(0.0) } else { px(10.0) })
            .rounded(px(5.0))
            .flex()
            .items_center()
            .justify_center()
            .when(show_label, |d| d.justify_start().gap(px(10.0)))
            .cursor_pointer()
            .when(active, |d| d.bg(t.bg_control))
            .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff0a))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.navigate_to_page(page, cx);
            }))
            .when(show_static_pill && active, |d| {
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
            .when(show_label, |d| {
                d.child(
                    div()
                        .text_xs()
                        .whitespace_nowrap()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active { t.text_primary } else { t.text_secondary })
                        .child(label.to_string()),
                )
            });
        if !show_label {
            with_fluent_tooltip(btn, t, label.to_string(), false)
        } else {
            btn
        }
    }

    fn render_quick_action(
        &self,
        t: FluentTheme,
        id: &'static str,
        icon_name: &str,
        label: &str,
        active: bool,
        show_label: bool,
        guard: ActionGuard,
        on_click: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let enabled = guard.enabled;
        let tip = guard.tooltip;
        let btn = div()
            .id(id)
            .h(px(34.0))
            .px(if !show_label { px(0.0) } else { px(10.0) })
            .rounded(px(5.0))
            .flex()
            .items_center()
            .justify_center()
            .when(show_label, |d| d.justify_start().gap(px(10.0)))
            .when(!enabled, |d| d.opacity(0.42).cursor_default())
            .when(enabled && active, |d| d.bg(rgba(0x22d3ee22)).cursor_pointer())
            .when(enabled && !active, |d| {
                d.cursor_pointer().hover(move |s| s.bg(rgba(0xffffff0a)))
            })
            .when(enabled, |d| d.on_click(cx.listener(on_click)))
            .child(fluent_icon(
                icon_name,
                15.0,
                if !enabled {
                    t.text_muted
                } else if active {
                    t.accent
                } else {
                    t.text_secondary
                },
            ))
            .when(show_label, |d| {
                d.child(
                    div()
                        .text_xs()
                        .whitespace_nowrap()
                        .text_color(if active { t.accent } else { t.text_secondary })
                        .child(label.to_string()),
                )
            });
        with_fluent_tooltip(btn, t, tip, !enabled)
    }
}

impl Render for SpeechTranslateApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            mica,
            notice,
            pill_text,
            is_recording,
            capture_mode,
            active_asr_label,
            deepl_status,
            anim_cfg,
            mic_reason,
            spk_reason,
        ) = {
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
                s.config.animations.clone(),
                s.capture_readiness_reason(AudioCaptureMode::Microphone),
                s.capture_readiness_reason(AudioCaptureMode::SystemLoopback),
            )
        };

        // Responsive auto-collapse of Settings inner sidebar when window width < 920px
        let win_w = f32::from(window.viewport_size().width);
        if self.active_page == NavPage::Settings && self.settings_sidebar_manual_pin.is_none() {
            let should_collapse = win_w < 920.0;
            if self.settings_sidebar_collapsed != should_collapse {
                self.settings_sidebar_collapsed = should_collapse;
                self.animator
                    .set_settings_sidebar_collapsed(should_collapse, &anim_cfg);
            }
        }

        // Request next animation frame only while any tween is actively interpolating (0% idle CPU!)
        if self.animator.any_running() {
            window.request_animation_frame();
        }

        let rail_w = self.animator.main_rail_w.value();
        let show_rail_labels = rail_w > 105.0;
        let nav_pill_y = self.animator.main_nav_y.value();
        let page_p = self.animator.page_enter.value();
        let page_slide_y = (1.0 - page_p) * 8.0;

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
            &self.hal_pack_name_input,
            &self.hal_rule_lang_input,
            &self.hal_rule_pattern_input,
            &self.tb_item_label_input,
            &self.tb_item_bg_input,
            &self.task_name_input,
            &self.task_desc_input,
            &self.task_hotkey_input,
            &self.task_cmd_input,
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
        let show_top_pill = self.active_page.top_slot_index().is_some();

        let mic_guard = if is_recording && capture_mode == AudioCaptureMode::Microphone {
            ActionGuard::ready("Stop Mic Capture")
        } else if let Some(r) = mic_reason {
            ActionGuard::disabled(r)
        } else {
            ActionGuard::ready("Record Microphone")
        };

        let spk_guard = if is_recording && capture_mode == AudioCaptureMode::SystemLoopback {
            ActionGuard::ready("Stop Speaker Capture")
        } else if let Some(r) = spk_reason {
            ActionGuard::disabled(r)
        } else {
            ActionGuard::ready("Record System Audio")
        };

        div()
            .size_full()
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            // Click-outside anywhere in window dismisses any open floating dropdown
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    if s.open_dropdown.is_some() {
                        s.open_dropdown = None;
                        cx.notify();
                    }
                }),
            )
            // Global drag tracking for Transcribe split-pane resizer
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.dragging_split {
                    let dy = f32::from(ev.position.y) - this.split_drag_start_y;
                    let delta = dy / this.split_drag_avail_h.max(150.0);
                    let next = (this.split_drag_start_ratio + delta).clamp(0.20, 0.80);
                    this.state.lock().config.transcribe_split_ratio = next;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.dragging_split {
                        this.dragging_split = false;
                        this.state.lock().save_all();
                        cx.notify();
                    }
                }),
            )
            // Escape key dismisses open dropdowns or modals
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    let mut s = this.state.lock();
                    let changed =
                        s.open_dropdown.is_some() || s.editing_toolbar_item_id.is_some();
                    s.open_dropdown = None;
                    s.editing_toolbar_item_id = None;
                    if changed {
                        cx.notify();
                    }
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.0))
                    // Left Animated Collapsible Navigation Rail
                    .child(
                        div()
                            .w(px(rail_w))
                            .h_full()
                            .bg(t.bg_window)
                            .px(px(6.0))
                            .py(px(8.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    // Hamburger collapse/expand toggle
                                    .child(with_fluent_tooltip(
                                        div()
                                            .id("nav-hamburger")
                                            .h(px(34.0))
                                            .px(if !show_rail_labels { px(0.0) } else { px(10.0) })
                                            .rounded(px(5.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(show_rail_labels, |d| {
                                                d.justify_start().gap(px(10.0))
                                            })
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(rgba(0xffffff0a)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nav_collapsed = !this.nav_collapsed;
                                                let cfg =
                                                    this.state.lock().config.animations.clone();
                                                this.animator.set_main_rail_collapsed(
                                                    this.nav_collapsed,
                                                    &cfg,
                                                );
                                                cx.notify();
                                            }))
                                            .child(fluent_icon("menu", 16.0, t.text_secondary))
                                            .when(show_rail_labels, |d| {
                                                d.child(
                                                    div()
                                                        .text_xs()
                                                        .whitespace_nowrap()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(t.text_primary)
                                                        .child("Speech Translate"),
                                                )
                                            }),
                                        t,
                                        if self.nav_collapsed {
                                            "Expand Navigation"
                                        } else {
                                            "Collapse Navigation"
                                        },
                                        false,
                                    ))
                                    .when(show_rail_labels, |d| {
                                        d.child(section_label(t, "Pages"))
                                    })
                                    // Top 5 pages wrapper with smoothly sliding 3px electric cyan indicator!
                                    .child(
                                        div()
                                            .relative()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .when(show_top_pill, |d| {
                                                d.child(
                                                    div()
                                                        .absolute()
                                                        .left(px(1.0))
                                                        .top(px(nav_pill_y + 9.0))
                                                        .w(px(3.0))
                                                        .h(px(16.0))
                                                        .rounded(px(999.0))
                                                        .bg(t.accent),
                                                )
                                            })
                                            .child(self.render_nav_item(
                                                t,
                                                NavPage::Transcribe,
                                                "mic",
                                                "Transcribe",
                                                false,
                                                show_rail_labels,
                                                cx,
                                            ))
                                            .child(self.render_nav_item(
                                                t,
                                                NavPage::BatchFiles,
                                                "batch",
                                                "Batch Files",
                                                false,
                                                show_rail_labels,
                                                cx,
                                            ))
                                            .child(self.render_nav_item(
                                                t,
                                                NavPage::SpeechToSpeech,
                                                "headphones",
                                                "Speech-to-Speech",
                                                false,
                                                show_rail_labels,
                                                cx,
                                            ))
                                            .child(self.render_nav_item(
                                                t,
                                                NavPage::History,
                                                "history",
                                                "History",
                                                false,
                                                show_rail_labels,
                                                cx,
                                            ))
                                            .child(self.render_nav_item(
                                                t,
                                                NavPage::Log,
                                                "terminal",
                                                "Log",
                                                false,
                                                show_rail_labels,
                                                cx,
                                            )),
                                    )
                                    .child(div().my(px(6.0)).h(px(1.0)).bg(t.border_subtle))
                                    .when(show_rail_labels, |d| {
                                        d.child(section_label(t, "Capture actions"))
                                    })
                                    .child(self.render_quick_action(
                                        t,
                                        "qa-rec-mic",
                                        "mic",
                                        if is_recording
                                            && capture_mode == AudioCaptureMode::Microphone
                                        {
                                            "Stop Mic Capture"
                                        } else {
                                            "Record Microphone"
                                        },
                                        is_recording
                                            && capture_mode == AudioCaptureMode::Microphone,
                                        show_rail_labels,
                                        mic_guard,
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
                                        show_rail_labels,
                                        spk_guard,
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
                                        show_rail_labels,
                                        ActionGuard::ready("Open floating Subtitle Overlay"),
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
                                        show_rail_labels,
                                        ActionGuard::ready("Open dedicated Subtitle Editor window"),
                                        |this, _, _, cx| {
                                            SubtitleEditorWindow::open(this.state.clone(), cx);
                                        },
                                        cx,
                                    )),
                            )
                            // Bottom-pinned About & Settings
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
                                        true,
                                        show_rail_labels,
                                        cx,
                                    ))
                                    .child(self.render_nav_item(
                                        t,
                                        NavPage::Settings,
                                        "settings",
                                        "Settings",
                                        true,
                                        show_rail_labels,
                                        cx,
                                    )),
                            ),
                    )
                    // Main rounded `#272727` workspace surface with smooth page transition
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
                                div()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .opacity(0.35 + 0.65 * page_p)
                                    .pt(px(page_slide_y))
                                    .overflow_hidden()
                                    .child(page_content)
                            } else {
                                div()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .opacity(0.35 + 0.65 * page_p)
                                    .pt(px(14.0 + page_slide_y))
                                    .px(px(14.0))
                                    .pb(px(14.0))
                                    .overflow_hidden()
                                    .child(page_content)
                            }),
                    ),
            )
            // Subtle bottom status bar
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
                                        this.navigate_to_settings_section(
                                            SettingsSection::Performance,
                                            cx,
                                        );
                                    }))
                                    .child(pill_text),
                            )
                            .when(!deepl_status.starts_with("Not checked"), |d| {
                                d.child(
                                    div()
                                        .text_color(t.text_muted)
                                        .child(format!("·  {deepl_status}")),
                                )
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
        hal_packs,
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
            s.hallucination_packs.clone(),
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
                let lang = out.detected_language.as_deref().unwrap_or(&source_lang);
                segments.retain(|seg| {
                    !is_hallucination_in_packs(
                        &hal_packs,
                        &asr_profile.hallucination_pack_ids,
                        lang,
                        &seg.text,
                    )
                });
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

                    // Persist to SQLite History table
                    s.record_history_entry(
                        &source_lang.to_uppercase(),
                        &target_lang.to_uppercase(),
                        &asr_profile.dropdown_label(),
                        &tl_profile.dropdown_label(),
                        &seg.text,
                        seg.translated_text.as_deref().unwrap_or(""),
                    );

                    s.live_transcript.segments.push(seg);
                }
                s.notify_ui();
            }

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
                "app_ram_mb": s.perf_snapshot.app_ram_mb,
                "workers_count": s.perf_snapshot.workers.len(),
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
