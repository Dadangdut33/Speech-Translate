use crate::anim::UiAnimator;
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::pages;
use crate::platform::apply_fluent_window_backdrop;
use crate::quick_control_window::QuickControlWindow;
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
    resolve_language_key,
};
use st_hotkeys::{HotkeyAction, HotkeyService};
use st_ipc::{
    IpcCommand, IpcResponse, start_ipc_server_with_debug, start_obs_caption_bridge_with_debug,
};
use st_models::WorkerRole;
use st_translate::{build_client, fetch_dynamic_languages, translate_texts};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// Root Fluent Design GPUI shell featuring:
/// - Smooth cubic-ease-out GPUI animations (`UiAnimator` + `request_animation_frame`)
/// - Sliding cyan active indicator pill on left rail
/// - Click-outside + Escape dropdown dismissal & draggable split-pane tracking
/// - Auto-collapsing Settings sidebar on narrow widths
/// - Live 1-second worker RAM/CPU telemetry & auto-unload tick
/// - ShareX-style Custom Task executor & multi-pack Hallucination Filtering
pub struct SpeechTranslateApp {
    pub pending_capture: Option<AudioCaptureMode>,
    pub(crate) capture_focus: FocusHandle,
    pub(crate) capture_scroll: ScrollHandle,
    pub(crate) skip_capture_review: bool,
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
    pub dropdown_search_input: Entity<FluentTextInput>,
    pub tl_test_input: Entity<FluentTextInput>,
    pub tl_test_output_input: Entity<FluentTextInput>,
    pub key_override_search_input: Entity<FluentTextInput>,
    pub key_override_value_input: Entity<FluentTextInput>,
    pub proxy_col_name_input: Entity<FluentTextInput>,
    pub proxy_http_input: Entity<FluentTextInput>,
    pub proxy_https_input: Entity<FluentTextInput>,
    pub proxy_no_proxy_input: Entity<FluentTextInput>,
    pub custom_model_url_input: Entity<FluentTextInput>,
    pub custom_model_name_input: Entity<FluentTextInput>,
    pub custom_model_file_input: Entity<FluentTextInput>,
    pub custom_model_docs_input: Entity<FluentTextInput>,
    pub custom_model_notes_input: Entity<FluentTextInput>,
    pub hal_tag_input: Entity<FluentTextInput>,
    pub hal_rule_search_input: Entity<FluentTextInput>,
    pub model_lang_search_input: Entity<FluentTextInput>,
    pub(crate) thumbnails: pages::batch::Thumbnails,
    pub(crate) review: Option<pages::batch::Review>,
    pub(crate) queue_page: usize,
    pub(crate) queue_scroll: ScrollHandle,
    pub(crate) filter_scroll: ScrollHandle,
    pub hub_search_input: Entity<FluentTextInput>,
    pub history_search_input: Entity<FluentTextInput>,
    pub speaker_rename_input: Entity<FluentTextInput>,
    pub tp_newline_repl_input: Entity<FluentTextInput>,
    pub settings_scroll_handle: ScrollHandle,
    pub settings_nav_scroll_handle: ScrollHandle,
    pub about_scroll_handle: ScrollHandle,
    pub runtime_log_scroll_handle: ScrollHandle,
    pub ipc_log_scroll_handle: ScrollHandle,
    pub hub_scroll_handle: ScrollHandle,
    pub history_scroll_handle: ScrollHandle,
    pub live_orig_scroll_handle: ScrollHandle,
    pub live_tl_scroll_handle: ScrollHandle,
    pub live_last_scroll_sig: (usize, usize, usize),
    pub live_drawer_hovered: bool,
    pub live_drawer_pinned: bool,
    pub runtime_log_last_len: usize,
}

impl SpeechTranslateApp {
    pub fn new(state: Arc<Mutex<AppState>>, cx: &mut Context<Self>) -> Self {
        Self::new_with_services(state, true, cx)
    }

    /// Headless constructor for `#[gpui::test]` UI regression tests: builds the complete GPUI
    /// view tree without registering OS global hotkeys, binding live IPC sockets, or making network calls.
    pub fn new_headless(state: Arc<Mutex<AppState>>, cx: &mut Context<Self>) -> Self {
        Self::new_with_services(state, false, cx)
    }

    fn new_with_services(
        state: Arc<Mutex<AppState>>,
        start_services: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let (shortcut_cfg, ipc_cfg, rt, sub_rx, ui_rx, init_asr, init_tl, init_prx, check_upd_on_start) = {
            let mut s = state.lock();
            let c = s.config.clone();
            let asr = s.profiles.active_asr().clone();
            let tl = s.profiles.active_translator().clone();
            let prx = c
                .proxy
                .collections
                .iter()
                .find(|p| p.id == c.proxy.active_collection_id)
                .cloned()
                .unwrap_or_default();
            (
                c.shortcuts.clone(),
                c.ipc.clone(),
                s.tokio_rt.clone(),
                s.subtitle_broadcast.subscribe(),
                s.ui_rx.take(),
                asr,
                tl,
                prx,
                c.check_updates_on_start,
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
        cx.subscribe(&s2s_test_input, |_: &mut Self, _, _: &crate::text_input::TextInputEvent, cx| cx.notify()).detach();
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
            FluentTextInput::new_multiline(
                init_tl.system_template.clone(),
                "Translate from {{source_language}} to {{target_language}}...",
                104.0,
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
        let dropdown_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Search...", false, cx)
        });
        let tl_test_input = cx.new(|cx| {
            FluentTextInput::new("Hello, how are you today?", "Type text to test translation...", false, cx)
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
        let proxy_col_name_input = cx.new(|cx| {
            FluentTextInput::new(init_prx.name.clone(), "Collection name...", false, cx)
        });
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
            FluentTextInput::new("", "HuggingFace repo/URL, GitHub URL, or direct .bin/.onnx link...", false, cx)
        });
        let custom_model_name_input = cx.new(|cx| {
            FluentTextInput::new("", "Display name shown in the model list", false, cx)
        });
        let custom_model_file_input = cx.new(|cx| {
            FluentTextInput::new("", "e.g. ggml-small-q5_1.bin or model.int8.onnx", false, cx)
        });
        let custom_model_docs_input = cx.new(|cx| {
            FluentTextInput::new("", "Optional documentation or repository URL", false, cx)
        });
        let custom_model_notes_input = cx.new(|cx| {
            FluentTextInput::new("", "Optional short note", false, cx)
        });
        let hal_tag_input = cx.new(|cx| {
            FluentTextInput::new("", "Add tag (e.g. podcast, gaming)...", false, cx)
        });
        let hal_rule_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Search phrases...", false, cx)
        });
        let model_lang_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Filter languages...", false, cx)
        });
        let hub_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Search title, file, tags, language...", false, cx)
        });
        let history_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Search sessions, utterances, engines...", false, cx)
        });
        let speaker_rename_input = cx.new(|cx| {
            FluentTextInput::new("", "Speaker name (e.g. Alice)...", false, cx)
        });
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
            HotkeyService::new(&shortcut_cfg).ok()
        } else {
            None
        };

        if start_services {
            // Cross-platform IPC server & optional OBS caption bridge (with live diagnostics!)
            let state_ipc = Arc::clone(&state);
            let ipc_debug = state.lock().ipc_debug.clone();
            let ipc_cancel = CancellationToken::new();
            if ipc_cfg.enabled {
                let sock = ipc_cfg.socket_name.clone();
                let cancel_clone = ipc_cancel.clone();
                let dbg_ipc = ipc_debug.clone();
                rt.spawn(async move {
                    if let Ok(mut rx) = start_ipc_server_with_debug(&sock, cancel_clone, Some(dbg_ipc)).await {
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
                let dbg_obs = ipc_debug.clone();
                rt.spawn(async move {
                    let _ = start_obs_caption_bridge_with_debug(port, sub_rx, cancel_obs, Some(dbg_obs)).await;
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
                            format!(
                                "Auto-unloaded {} idle worker(s) to reclaim RAM/VRAM",
                                unloaded.len()
                            ),
                        );
                    }
                }
            });

            // Event-driven GPUI UI loop
            if let Some(mut rx) = ui_rx {
                let state_for_ev = Arc::clone(&state);
                cx.spawn(async move |weak, cx| {
                    let mut tick_count: u32 = 0;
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
                                        UiEvent::CopyDictation(ticket, text) => this.copy_dictation(ticket,text,cx),
                                        UiEvent::CapturePressed(mode) => this.request_capture(mode, cx),
                                        UiEvent::RecordToggle => this.toggle_live_recording(cx),
                                        UiEvent::RecordPauseToggle => this.toggle_live_pause(cx),
                                        UiEvent::ToggleMonitor => this.toggle_audio_monitor(cx),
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
                                        // Window & app lifecycle actions run AFTER `weak.update` releases `SpeechTranslateApp`
                                        UiEvent::ToggleOverlay
                                        | UiEvent::ToggleQuickControl
                                        | UiEvent::OpenSubtitleEditor
                                        | UiEvent::ShowMainWindow
                                        | UiEvent::ToggleMainWindow
                                        | UiEvent::QuitApp => {
                                            deferred_app_events.push(ev);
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

                                let active_stream = {
                                    let s = this.state.lock();
                                    s.is_recording
                                        || s.is_monitoring
                                        || !s.active_downloads.is_empty()
                                        || s.batch_running
                                        || s.updater.downloading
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
                                    let action = {
                                        let mut s = st_pip.lock();
                                        if hidden_or_min {
                                            if s.config.auto_pip_quick_control
                                                && !s.quitting
                                                && !s.auto_pip_dismissed_this_hide
                                                && s.quick_control_win.is_none()
                                            {
                                                s.auto_pip_shown = true;
                                                Some(true)
                                            } else {
                                                None
                                            }
                                        } else {
                                            s.auto_pip_dismissed_this_hide = false;
                                            if s.auto_pip_shown && s.quick_control_win.is_some() {
                                                s.auto_pip_shown = false;
                                                Some(false)
                                            } else {
                                                None
                                            }
                                        }
                                    };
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
                                            if st_ev.lock().defer_quit_for_editor() {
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
                                                s.monitor_handle.take();
                                                s.is_monitoring = false;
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
            let _ = (shortcut_cfg, ipc_cfg, rt, sub_rx, ui_rx);
        }

        let app = Self {
            pending_capture: None,
            capture_focus: cx.focus_handle(),
            capture_scroll: ScrollHandle::new(),
            skip_capture_review: false,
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
            model_lang_search_input,
            thumbnails: Default::default(),
            review: None,
            queue_page: 0,
            queue_scroll: ScrollHandle::new(),
            filter_scroll: ScrollHandle::new(),
            hub_search_input,
            history_search_input,
            speaker_rename_input,
            tp_newline_repl_input,
            settings_scroll_handle: ScrollHandle::new(),
            settings_nav_scroll_handle: ScrollHandle::new(),
            about_scroll_handle: ScrollHandle::new(),
            runtime_log_scroll_handle: ScrollHandle::new(),
            ipc_log_scroll_handle: ScrollHandle::new(),
            hub_scroll_handle: ScrollHandle::new(),
            history_scroll_handle: ScrollHandle::new(),
            live_orig_scroll_handle: ScrollHandle::new(),
            live_tl_scroll_handle: ScrollHandle::new(),
            live_last_scroll_sig: (0, 0, 0),
            live_drawer_hovered: false,
            live_drawer_pinned: false,
            runtime_log_last_len: 0,
        };
        if start_services && check_upd_on_start {
            app.check_for_updates(false);
        }
        app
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
            self.dropdown_search_input
                .update(cx, |inp, cx| inp.set_value("", cx));
            self.animator.trigger_popup_open(&anim_cfg);
        }
        cx.notify();
    }

    pub fn load_active_proxy_collection_into_inputs(&self, cx: &mut Context<Self>) {
        let col = {
            let s = self.state.lock();
            s.config
                .proxy
                .collections
                .iter()
                .find(|c| c.id == s.config.proxy.active_collection_id)
                .cloned()
                .unwrap_or_default()
        };
        self.proxy_col_name_input
            .update(cx, |i, cx| i.set_value(col.name, cx));
        self.proxy_http_input
            .update(cx, |i, cx| i.set_value(col.http_proxies, cx));
        self.proxy_https_input
            .update(cx, |i, cx| i.set_value(col.https_proxies, cx));
        self.proxy_no_proxy_input
            .update(cx, |i, cx| i.set_value(col.no_proxy, cx));
    }

    pub fn save_active_proxy_collection_from_inputs(&self, cx: &App) {
        let name = self.proxy_col_name_input.read(cx).value().trim().to_string();
        let http = self.proxy_http_input.read(cx).value().trim().to_string();
        let https = self.proxy_https_input.read(cx).value().trim().to_string();
        let no_p = self.proxy_no_proxy_input.read(cx).value().trim().to_string();
        let mut s = self.state.lock();
        let active_id = s.config.proxy.active_collection_id.clone();
        if let Some(c) = s
            .config
            .proxy
            .collections
            .iter_mut()
            .find(|c| c.id == active_id)
        {
            if !name.is_empty() {
                c.name = name;
            }
            c.http_proxies = http;
            c.https_proxies = https;
            c.no_proxy = no_p;
        }
        if let Some(u) = s.config.proxy.first_proxy_url(&active_id) {
            s.config.translator.http_proxy = u;
        }
        s.save_all();
    }

    /// Dynamically refreshes supported language list from online providers and persists to local cache.
    pub fn refresh_dynamic_languages_cache(&self) {
        let (cfg, rt, cache_path) = {
            let mut s = self.state.lock();
            s.set_notice(InfoSeverity::Info, "Refreshing language catalog...");
            (
                s.config.translator.clone(),
                s.tokio_rt.clone(),
                s.paths.cache_dir.join("languages.json"),
            )
        };
        let state = self.state.clone();
        rt.spawn(async move {
            let Ok(client) = build_client(&cfg) else {
                return;
            };
            let fetched = fetch_dynamic_languages(&client, &cfg, "google").await;
            let count = fetched.len();
            if count > 0 {
                let mut s = state.lock();
                s.lang_cache.update_provider("default", fetched.clone());
                s.lang_cache.update_provider("web:google", fetched);
                let _ = s.lang_cache.save(&cache_path);
                s.set_notice(
                    InfoSeverity::Success,
                    format!("Refreshed {count} languages and updated local cache."),
                );
                s.notify_ui();
            }
        });
    }

    /// Checks GitHub Releases for newer Speech Translate versions.
    pub fn check_for_updates(&self, manual: bool) {
        let rt = {
            let mut s = self.state.lock();
            if s.updater.checking {
                return;
            }
            s.updater.checking = true;
            s.updater.status_text = "Checking GitHub Releases...".into();
            s.tokio_rt.clone()
        };
        let state = self.state.clone();
        let current_ver = env!("CARGO_PKG_VERSION").to_string();
        rt.spawn(async move {
            let client = reqwest::Client::builder()
                .user_agent("Speech-Translate-Updater/2.0")
                .timeout(Duration::from_secs(12))
                .build();
            let Ok(client) = client else {
                let mut s = state.lock();
                s.updater.checking = false;
                s.updater.status_text = "Failed to initialize HTTP client.".into();
                s.notify_ui();
                return;
            };
            let url = "https://api.github.com/repos/Dadangdut33/Speech-Translate/releases/latest";
            match client.get(url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let tag = json
                            .get("tag_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let notes = json
                            .get("body")
                            .and_then(|v| v.as_str())
                            .unwrap_or("See release notes on GitHub.")
                            .to_string();
                        let html_url = json
                            .get("html_url")
                            .and_then(|v| v.as_str())
                            .unwrap_or("https://github.com/Dadangdut33/Speech-Translate/releases")
                            .to_string();
                        let asset_url = json
                            .get("assets")
                            .and_then(|v| v.as_array())
                            .and_then(|arr| {
                                arr.iter()
                                    .find(|a| {
                                        let n = a
                                            .get("name")
                                            .and_then(|x| x.as_str())
                                            .unwrap_or("")
                                            .to_lowercase();
                                        #[cfg(target_os = "windows")]
                                        let want = n.ends_with(".exe")
                                            || n.ends_with(".msi")
                                            || n.ends_with(".zip");
                                        #[cfg(not(target_os = "windows"))]
                                        let want = n.ends_with(".appimage")
                                            || n.ends_with(".tar.gz")
                                            || n.ends_with(".deb");
                                        want
                                    })
                                    .or_else(|| arr.first())
                                    .and_then(|a| {
                                        a.get("browser_download_url").and_then(|u| u.as_str())
                                    })
                            })
                            .unwrap_or(&html_url)
                            .to_string();

                        let clean_tag = tag.trim_start_matches('v');
                        let is_newer = !clean_tag.is_empty() && clean_tag != current_ver;
                        let mut s = state.lock();
                        s.updater.checking = false;
                        s.updater.latest_version = if tag.is_empty() { None } else { Some(tag.clone()) };
                        s.updater.release_notes = notes;
                        s.updater.download_url = Some(asset_url);
                        if is_newer {
                            s.updater.status_text =
                                format!("Update available: {tag} (current: v{current_ver})");
                            s.updater.dialog_open = true;
                        } else {
                            s.updater.status_text = format!(
                                "You are up to date (v{current_ver} · latest release: {tag})."
                            );
                            if manual {
                                s.set_notice(
                                    InfoSeverity::Success,
                                    format!("Speech Translate v{current_ver} is up to date."),
                                );
                            }
                        }
                        s.notify_ui();
                    }
                }
                Ok(resp) => {
                    let mut s = state.lock();
                    s.updater.checking = false;
                    s.updater.status_text =
                        format!("Update check returned HTTP {}.", resp.status());
                    s.notify_ui();
                }
                Err(e) => {
                    let mut s = state.lock();
                    s.updater.checking = false;
                    s.updater.status_text = format!("Update check failed: {e}");
                    s.notify_ui();
                }
            }
        });
    }

    /// Streams the latest release asset into `{base_dir}/cache/` with live elapsed, ETA, and percentage.
    pub fn download_latest_update(&self) {
        let (url_opt, cache_dir, ver_tag, rt) = {
            let mut s = self.state.lock();
            if s.updater.downloading {
                return;
            }
            let Some(u) = s.updater.download_url.clone() else {
                s.set_notice(InfoSeverity::Warning, "Check for updates first.");
                return;
            };
            s.updater.downloading = true;
            s.updater.completed = false;
            s.updater.bytes_done = 0;
            s.updater.bytes_total = None;
            s.updater.elapsed_secs = 0;
            s.updater.eta_secs = None;
            s.updater.dialog_open = false;
            let tag = s
                .updater
                .latest_version
                .clone()
                .unwrap_or_else(|| "latest".into());
            (Some(u), s.paths.cache_dir.clone(), tag, s.tokio_rt.clone())
        };
        let Some(url) = url_opt else {
            return;
        };
        let state = self.state.clone();
        rt.spawn(async move {
            let started = Instant::now();
            let client = reqwest::Client::builder()
                .user_agent("Speech-Translate-Updater/2.0")
                .build();
            let Ok(client) = client else {
                state.lock().updater.downloading = false;
                return;
            };
            match client.get(&url).send().await {
                Ok(mut resp) if resp.status().is_success() => {
                    let total = resp.content_length();
                    let fname = url
                        .rsplit('/')
                        .next()
                        .filter(|x| !x.is_empty())
                        .unwrap_or("speech-translate-update.bin");
                    let _ = std::fs::create_dir_all(&cache_dir);
                    let dest = cache_dir.join(format!("update-{ver_tag}-{fname}"));
                    {
                        let mut s = state.lock();
                        s.updater.bytes_total = total;
                        s.notify_ui();
                    }
                    let Ok(mut file) = std::fs::File::create(&dest) else {
                        state.lock().updater.downloading = false;
                        return;
                    };
                    let mut downloaded: u64 = 0;
                    use std::io::Write;
                    while let Ok(Some(chunk)) = resp.chunk().await {
                        if file.write_all(&chunk).is_err() {
                            break;
                        }
                        downloaded += chunk.len() as u64;
                        let elapsed = started.elapsed().as_secs();
                        let eta = total.and_then(|tot| {
                            if downloaded > 0 && elapsed > 0 && tot > downloaded {
                                let bps = downloaded as f64 / elapsed as f64;
                                Some(((tot - downloaded) as f64 / bps).round() as u64)
                            } else {
                                None
                            }
                        });
                        let mut s = state.lock();
                        s.updater.bytes_done = downloaded;
                        s.updater.elapsed_secs = elapsed;
                        s.updater.eta_secs = eta;
                        s.notify_ui();
                    }
                    let mut s = state.lock();
                    s.updater.downloading = false;
                    s.updater.completed = true;
                    s.updater.elapsed_secs = started.elapsed().as_secs();
                    s.updater.eta_secs = None;
                    s.updater.status_text = format!("Downloaded to {}", dest.display());
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Update downloaded to {}", dest.display()),
                    );
                    s.play_sound("success");
                    s.notify_ui();
                }
                Ok(resp) => {
                    let mut s = state.lock();
                    s.updater.downloading = false;
                    s.updater.status_text = format!("Download failed: HTTP {}", resp.status());
                    s.notify_ui();
                }
                Err(e) => {
                    let mut s = state.lock();
                    s.updater.downloading = false;
                    s.updater.status_text = format!("Download error: {e}");
                    s.notify_ui();
                }
            }
        });
    }

    /// Queries HuggingFace or GitHub API to auto-fill Display Name, exact weight filename(s), Docs/Original URL, and Notes.
    pub fn fetch_custom_model_metadata(&self, cx: &mut Context<Self>) {
        let raw = self.custom_model_url_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let rt = {
            let mut s = self.state.lock();
            s.custom_model_fetch_status = "Fetching metadata...".into();
            s.tokio_rt.clone()
        };
        let state = self.state.clone();
        let name_inp = self.custom_model_name_input.clone();
        let file_inp = self.custom_model_file_input.clone();
        let docs_inp = self.custom_model_docs_input.clone();
        let notes_inp = self.custom_model_notes_input.clone();

        cx.spawn(async move |weak, cx| {
            let fetched: Result<(String, String, String, String), String> = rt
                .spawn(async move {
                    let client = reqwest::Client::builder()
                        .user_agent("Speech-Translate/2.0")
                        .timeout(Duration::from_secs(12))
                        .build()
                        .map_err(|e| e.to_string())?;

                    match st_models::parse_model_source_url(&raw) {
                        st_models::ParsedModelUrl::HuggingFaceFile {
                            repo_id,
                            revision,
                            file,
                            original_url,
                        } => {
                            let disp = st_models::humanize_model_filename(&file);
                            let api = format!(
                                "https://huggingface.co/api/models/{repo_id}?blobs=true&revision={revision}"
                            );
                            let mut size_note = String::new();
                            if let Ok(resp) = client.get(&api).send().await {
                                if let Ok(json) = resp.json::<serde_json::Value>().await {
                                    if let Some(bytes) = json
                                        .get("siblings")
                                        .and_then(|v| v.as_array())
                                        .and_then(|arr| {
                                            arr.iter().find(|s| {
                                                s.get("rfilename").and_then(|x| x.as_str())
                                                    == Some(file.as_str())
                                            })
                                        })
                                        .and_then(|s| s.get("size").and_then(|x| x.as_u64()))
                                    {
                                        let mb = bytes as f64 / (1024.0 * 1024.0);
                                        size_note = format!(" ({mb:.1} MB)");
                                    }
                                }
                            }
                            let note = format!(
                                "Exact HuggingFace file from {repo_id}@{revision}{size_note}"
                            );
                            Ok((disp, file, original_url, note))
                        }
                        st_models::ParsedModelUrl::HuggingFaceRepo {
                            repo_id,
                            original_url,
                        } => {
                            let api = format!("https://huggingface.co/api/models/{repo_id}");
                            let json: serde_json::Value = client
                                .get(&api)
                                .send()
                                .await
                                .map_err(|e| e.to_string())?
                                .json()
                                .await
                                .map_err(|e| e.to_string())?;
                            let all_weights: Vec<String> = json
                                .get("siblings")
                                .and_then(|v| v.as_array())
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|f| f.get("rfilename").and_then(|x| x.as_str()))
                                        .filter(|n| {
                                            let nl = n.to_lowercase();
                                            !nl.contains("for-tests")
                                                && (nl.ends_with(".bin")
                                                    || nl.ends_with(".gguf")
                                                    || nl.ends_with(".onnx"))
                                        })
                                        .map(|s| s.to_string())
                                        .collect()
                                })
                                .unwrap_or_default();
                            let disp = repo_id.rsplit('/').next().unwrap_or(&repo_id).to_string();
                            let (file_str, note) = if all_weights.is_empty() {
                                (
                                    "model.bin".into(),
                                    format!("HuggingFace repo {repo_id} (specify weight filename manually)"),
                                )
                            } else if all_weights.len() == 1 {
                                (
                                    all_weights[0].clone(),
                                    format!("Fetched 1 weight file from {repo_id}"),
                                )
                            } else {
                                let preview: Vec<String> = all_weights.iter().take(6).cloned().collect();
                                (
                                    all_weights[0].clone(),
                                    format!(
                                        "Repo has {} weight files (tip: paste exact /blob/main/<file> URL). Examples: {}",
                                        all_weights.len(),
                                        preview.join(", ")
                                    ),
                                )
                            };
                            Ok((disp, file_str, original_url, note))
                        }
                        st_models::ParsedModelUrl::GitHubFile {
                            repo_slug,
                            filename,
                            original_url,
                            ..
                        } => {
                            let disp = st_models::humanize_model_filename(&filename);
                            let note = format!("Exact GitHub file from {repo_slug}");
                            Ok((disp, filename, original_url, note))
                        }
                        st_models::ParsedModelUrl::GitHubRepo {
                            repo_slug,
                            original_url,
                        } => {
                            let api = format!("https://api.github.com/repos/{repo_slug}");
                            let json: serde_json::Value = client
                                .get(&api)
                                .send()
                                .await
                                .map_err(|e| e.to_string())?
                                .json()
                                .await
                                .map_err(|e| e.to_string())?;
                            let disp = json
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&repo_slug)
                                .to_string();
                            let desc = json
                                .get("description")
                                .and_then(|v| v.as_str())
                                .unwrap_or("GitHub repository model")
                                .to_string();
                            let docs = json
                                .get("html_url")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&original_url)
                                .to_string();
                            Ok((disp, "model.bin".into(), docs, desc))
                        }
                        st_models::ParsedModelUrl::DirectFile { url, filename } => {
                            let disp = st_models::humanize_model_filename(&filename);
                            let note = "Direct weight download URL".to_string();
                            Ok((disp, filename, url, note))
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));

            let _ = weak.update(cx, |_, cx| match fetched {
                Ok((disp, files, docs, note)) => {
                    name_inp.update(cx, |i, cx| i.set_value(disp, cx));
                    file_inp.update(cx, |i, cx| i.set_value(files, cx));
                    docs_inp.update(cx, |i, cx| i.set_value(docs, cx));
                    notes_inp.update(cx, |i, cx| i.set_value(note.clone(), cx));
                    state.lock().custom_model_fetch_status = format!("Fetched: {note}");
                    cx.notify();
                }
                Err(e) => {
                    state.lock().custom_model_fetch_status = format!("Fetch failed: {e}");
                    cx.notify();
                }
            });
        })
        .detach();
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
            let conn_changed = p.base_url != url || p.api_key != key || p.remote_model != remote;
            p.base_url = url;
            p.api_key = key;
            p.remote_model = remote;
            if p.backend == st_core::AsrBackendTab::CloudOpenAi && conn_changed {
                p.verified = false;
                s.cloud_asr_test_status = "Connection settings changed — click Test connection to verify.".into();
            }
            s.save_all();
            s.set_notice(InfoSeverity::Success, "Saved ASR profile settings.");
        }
    }

    /// Tests a Cloud / OpenAI-Compatible ASR profile endpoint (`/models`) off-thread.
    /// A Cloud ASR profile is marked `verified = true` (Ready) ONLY after this live test passes!
    pub fn test_cloud_asr_connection(&self, cx: &App) {
        self.save_asr_profile_inputs(cx);
        let (prof_id, base_url, api_key, remote_model, proxy_url, rt) = {
            let mut s = self.state.lock();
            let sel_id = s.settings_selected_asr_profile_id.clone();
            let Some(p) = s.profiles.asr_profiles.iter().find(|x| x.id == sel_id).cloned() else {
                return;
            };
            if p.base_url.trim().is_empty() || p.remote_model.trim().is_empty() {
                s.cloud_asr_test_status = "Enter both API base URL and Model ID before testing.".into();
                s.set_notice(InfoSeverity::Warning, "Enter API base URL and Model ID first.");
                return;
            }
            s.cloud_asr_testing = true;
            s.cloud_asr_test_status = format!("Testing {} ...", p.base_url);
            let proxy = s.config.proxy.first_proxy_url(&s.config.proxy.asr_cloud);
            (p.id, p.base_url, p.api_key, p.remote_model, proxy, s.tokio_rt.clone())
        };

        let st = Arc::clone(&self.state);
        rt.spawn(async move {
            let mut builder = reqwest::Client::builder()
                .timeout(Duration::from_secs(12))
                .user_agent("Speech-Translate/2.0");
            if let Some(p_url) = proxy_url {
                if let Ok(prx) = reqwest::Proxy::all(&p_url) {
                    builder = builder.proxy(prx);
                }
            }
            let client = builder.build().unwrap_or_default();
            let endpoint = format!("{}/models", base_url.trim_end_matches('/'));
            let mut req = client.get(&endpoint);
            if !api_key.trim().is_empty() {
                req = req.bearer_auth(api_key.trim());
            }

            let res = req.send().await;
            let mut s = st.lock();
            s.cloud_asr_testing = false;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == prof_id) {
                        p.verified = true;
                    }
                    let _ = s.profiles.set_active_asr(&prof_id);
                    s.cloud_asr_test_status = format!(
                        "Verified & Ready (HTTP {} · model '{}'). Now available in the main ASR dropdown.",
                        resp.status().as_u16(),
                        remote_model
                    );
                    s.save_all();
                    s.set_notice(InfoSeverity::Success, "Cloud ASR endpoint verified and ready.");
                }
                Ok(resp) => {
                    let code = resp.status();
                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == prof_id) {
                        p.verified = false;
                    }
                    s.cloud_asr_test_status = format!(
                        "Connection failed (HTTP {code}). Check API base URL and API key."
                    );
                    s.save_all();
                    s.set_notice(InfoSeverity::Error, format!("Cloud ASR test failed: HTTP {code}"));
                }
                Err(e) => {
                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == prof_id) {
                        p.verified = false;
                    }
                    s.cloud_asr_test_status = format!("Connection error: {e}");
                    s.save_all();
                    s.set_notice(InfoSeverity::Error, format!("Cloud ASR test failed: {e}"));
                }
            }
            s.notify_ui();
        });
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

    /// Executes a ShareX-style Custom Task preset (applying per-task overrides cleanly).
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

        // 1. Apply ShareX-style task overrides
        {
            let mut s = self.state.lock();
            if task.override_asr && !task.asr_profile_id.is_empty() {
                let _ = s.profiles.set_active_asr(&task.asr_profile_id);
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
                s.config.capture_mode = if task.capture_source == "both" { AudioCaptureMode::Both } else if task.capture_source == "speaker" {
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
            self.toggle_live_recording(cx);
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
                    s.save_all();
                }
                CustomTaskStep::SwitchTranslatorProfile { profile_id } => {
                    let mut s = self.state.lock();
                    let _ = s.profiles.set_active_translator(profile_id);
                    s.save_all();
                }
                CustomTaskStep::StartMicCapture => {
                    if !self.state.lock().is_recording {
                        self.state.lock().config.capture_mode = AudioCaptureMode::Microphone;
                        self.toggle_live_recording(cx);
                    }
                }
                CustomTaskStep::StartSpeakerCapture => {
                    if !self.state.lock().is_recording {
                        self.state.lock().config.capture_mode = AudioCaptureMode::SystemLoopback;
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
                    s.config.overlay.update_appearance(key, |a| a.click_through = next);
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
                if s.is_recording { return; }
                let next = match s.config.capture_mode {
                    AudioCaptureMode::Microphone => AudioCaptureMode::SystemLoopback,
                    AudioCaptureMode::SystemLoopback => AudioCaptureMode::Both,
                    AudioCaptureMode::Both => AudioCaptureMode::Microphone,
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
        let should_restart = {
            let s = self.state.lock();
            s.is_monitoring && !s.is_recording
        };
        if !should_restart {
            return;
        }
        {
            let mut s = self.state.lock();
            s.monitor_handle.take();
            s.is_monitoring = false;
        }
        self.toggle_audio_monitor(cx);
    }

    pub fn toggle_audio_monitor(&mut self, cx: &mut Context<Self>) {
        {
            let mut s = self.state.lock();
            if s.is_recording {
                s.set_notice(
                    InfoSeverity::Info,
                    "dB meter is already live during active recording.",
                );
                cx.notify();
                return;
            }
            if s.is_monitoring {
                s.monitor_handle.take();
                s.is_monitoring = false;
                cx.notify();
                return;
            }
        }

        let (mode, pref_dev, loopback, vad_cfg, pp_cfg) = {
            let s = self.state.lock();
            let (mode, dev) = if let Some((ov_mode, ref ov_dev)) = s.meter_source_override {
                (ov_mode, Some(ov_dev.clone()))
            } else {
                let m = s.config.capture_mode;
                let d = match m {
                    AudioCaptureMode::Both | AudioCaptureMode::Microphone => s.config.audio.preferred_mic_device.clone(),
                    AudioCaptureMode::SystemLoopback => {
                        s.config.audio.preferred_loopback_device.clone()
                    }
                };
                (m, d)
            };
            let asr = s.profiles.active_asr();
            let vad_cfg = asr.preprocessing.to_live_vad_config(s.effective_vad());
            (mode, dev, s.config.audio.preferred_loopback_device.clone(), vad_cfg, asr.preprocessing.clone())
        };

        match AudioCaptureHandle::start_monitor(mode, pref_dev.as_deref(), loopback.as_deref(), vad_cfg, pp_cfg) {
            Ok(handle) => {
                let mut s = self.state.lock();
                s.monitor_handle = Some(handle);
                s.is_monitoring = true;
            }
            Err(e) => {
                self.state
                    .lock()
                    .set_notice(InfoSeverity::Warning, format!("Meter unavailable: {e}"));
            }
        }
        cx.notify();
    }

    pub fn request_capture(&mut self, mode: AudioCaptureMode, cx: &mut Context<Self>) {
        {
            let mut s = self.state.lock();
            if self.pending_capture.is_some() || (s.is_recording && s.config.capture_mode != mode) {
                return;
            }
            if !s.is_recording && s.config.confirm_transcription {
                self.pending_capture = Some(mode);
                self.skip_capture_review = false;
                self.capture_scroll.set_offset(point(px(0.), px(0.)));
                let _ = s.ui_tx.send(UiEvent::ShowMainWindow);
                drop(s);
                cx.notify();
                return;
            }
            s.config.capture_mode = mode;
        }
        self.toggle_live_recording(cx);
    }

    pub fn toggle_live_recording(&mut self, cx: &mut Context<Self>) {
        self.pending_capture = None;
        let already_recording = self.state.lock().is_recording;
        if already_recording {
            let mut s = self.state.lock();
            if let Some(h) = s.capture_handle.take() {
                h.flush_remaining();
            }
            if let Some(tok) = s.recording_cancel.take() {
                tok.cancel();
            }
            if let Some(sid) = s.active_history_session_id.take() {
                s.end_history_session(&sid);
            }
            s.dictation.disarm();
            s.is_recording = false;
            s.is_paused = false;
            s.live_partial_text = None;
            s.live_partial_translated = None;
            s.live_stage = None;
            s.live_queue_depth = 0;
            s.play_sound("capture_stop");
            s.set_notice(InfoSeverity::Info, "Live capture session stopped.");
            cx.notify();
            return;
        }

        let (mode, pref_dev, loopback, vad_cfg, pp_cfg, stream_on, stream_ms, rt, asr_label, asr_model_id, asr_model_path, prefer_gpu, cpu_threads, rt_dir, rt_mode, diar_cfg, reset_gen_arc) = {
            let s = self.state.lock();
            let mode = s.config.capture_mode;
            if let Some(reason) = s.capture_readiness_reason(mode) {
                drop(s);
                self.state.lock().set_notice(InfoSeverity::Warning, reason);
                cx.notify();
                return;
            }
            let dev = match mode {
                AudioCaptureMode::Both | AudioCaptureMode::Microphone => s.config.audio.preferred_mic_device.clone(),
                AudioCaptureMode::SystemLoopback => s.config.audio.preferred_loopback_device.clone(),
            };
            let asr = s.profiles.active_asr();
            let vad_cfg = s.live_vad_config();
            let pp_cfg = asr.preprocessing.clone();
            let model_path = s
                .registry
                .get(&asr.model_id)
                .filter(|m| m.spec.runtime == st_core::ModelRuntime::WhisperCpp)
                .and_then(|m| s.registry.primary_file_for(&m.spec));
            let prefer_gpu = !matches!(asr.params.device, st_core::ComputeDevice::Cpu);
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
                prefer_gpu,
                asr.params.cpu_threads,
                s.paths.runtimes_dir.clone(),
                s.config.runtime_resolution_mode,
                s.config.diarization.clone(),
                s.diarizer_reset_gen.clone(),
            )
        };

        // Ensure isolated ASR worker process is warm and tracked in Performance telemetry
        {
            let mut s = self.state.lock();
            s.monitor_handle.take();
            s.is_monitoring = false;
            let _ = s
                .worker_manager
                .ensure_worker(WorkerRole::Asr, asr_label, &rt_dir, &asr_model_id);
        }

        match AudioCaptureHandle::start(
            mode,
            pref_dev.as_deref(),
            loopback.as_deref(),
            vad_cfg,
            pp_cfg,
            stream_on,
            stream_ms,
        ) {
            Ok((handle, mut seg_rx)) => {
                let dev_name = handle.device_name.clone();
                let cancel = CancellationToken::new();
                let init_reset_gen = reset_gen_arc.load(std::sync::atomic::Ordering::Relaxed);
                {
                    let mut s = self.state.lock();
                    // Automatically clear current live boxes on every new live task start
                    s.clear_live_subtitles();
                    s.capture_handle = Some(handle);
                    s.recording_cancel = Some(cancel.clone());
                    s.is_recording = true;
                    s.is_paused = false;
                    s.live_queue_depth = 0;
                    s.live_stage = Some(if asr_model_path.is_some() {
                        "Loading Whisper model into GPU/memory...".into()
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
                    s.active_history_session_id = Some(sid);
                    s.play_sound("capture_start");
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Listening on '{dev_name}' ({mode:?})"),
                    );
                }

                // Pre-warm persistent whisper-server immediately so utterances transcribe in ~100-250ms
                let st_warm = Arc::clone(&self.state);
                if let Some(mpath) = asr_model_path {
                    let rt_dir_w = rt_dir.clone();
                    rt.spawn(async move {
                        match st_asr::warm_whisper_server(
                            &mpath,
                            &rt_dir_w,
                            rt_mode,
                            prefer_gpu,
                            cpu_threads,
                        )
                        .await
                        {
                            Ok(dev) => {
                                let mut s = st_warm.lock();
                                if s.is_recording {
                                    s.live_stage = Some(format!("Listening · Model warm ({dev})"));
                                    s.notify_ui();
                                }
                            }
                            Err(e) => {
                                let mut s = st_warm.lock();
                                if s.is_recording {
                                    s.live_stage = Some("Listening (CLI fallback)".into());
                                    s.push_log("WARN", "st_asr::whisper", format!("Warm server unavailable: {e}"));
                                    s.notify_ui();
                                }
                            }
                        }
                    });
                }

                let state_worker = Arc::clone(&self.state);
                rt.spawn(async move {
                    let mut diarizer = OnlineSpeakerClusterer::new(
                        diar_cfg.similarity_threshold,
                        diar_cfg.max_speakers,
                    );
                    let mut seen_reset_gen = init_reset_gen;
                    loop {
                        tokio::select! {
                            _ = cancel.cancelled() => break,
                            maybe_seg = seg_rx.recv() => {
                                let Some(mut captured) = maybe_seg else { break };
                                // Always prefer the latest streaming partial or finalized chunk so live predictions stay fresh.
                                if captured.is_partial {
                                    while let Ok(newer) = seg_rx.try_recv() {
                                        captured = newer;
                                        if !captured.is_partial {
                                            break;
                                        }
                                    }
                                }
                                let cur_gen = reset_gen_arc.load(std::sync::atomic::Ordering::Relaxed);
                                if cur_gen != seen_reset_gen {
                                    diarizer.reset();
                                    seen_reset_gen = cur_gen;
                                }
                                if captured.is_partial {
                                    process_live_partial(&state_worker, captured).await;
                                } else {
                                    process_live_segment(&state_worker, &mut diarizer, captured).await;
                                }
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
            .relative()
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
            })
            .when(show_static_pill && active, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(1.0))
                        .top(px(9.0))
                        .w(px(3.0))
                        .h(px(16.0))
                        .rounded(px(999.0))
                        .bg(t.accent),
                )
            });
        if !show_label {
            with_fluent_tooltip(btn, t, label.to_string(), false)
        } else {
            btn
        }
    }
}

impl Render for SpeechTranslateApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            mica,
            notice,
            pending_confirm,
            tl_test_out,
            pill_text,
            is_recording,
            active_asr_label,
            deepl_status,
            anim_cfg,
        ) = {
            let mut s = self.state.lock();
            if s.notice.as_ref().map(|n| n.is_expired()).unwrap_or(false) {
                s.notice = None;
            }
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.notice.clone(),
                s.pending_confirm.clone(),
                s.tl_test_output.clone(),
                s.telemetry_snapshot.status_pill_text(),
                s.is_recording,
                s.profiles.active_asr().dropdown_label(),
                s.deepl_quota_status.clone(),
                s.config.animations.clone(),
            )
        };
        set_current_tab_anim_progress(self.animator.tab_enter.value());
        if self.tl_test_output_input.read(cx).value() != tl_test_out {
            self.tl_test_output_input
                .update(cx, |inp, cx| inp.set_value(tl_test_out, cx));
        }

        // Track main window bounds for Tools Window Manager page
        {
            let b = window.bounds();
            self.state.lock().main_win_bounds = (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            );
        }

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
            &self.dropdown_search_input,
            &self.tl_test_input,
            &self.tl_test_output_input,
            &self.key_override_search_input,
            &self.key_override_value_input,
            &self.proxy_col_name_input,
            &self.proxy_http_input,
            &self.proxy_https_input,
            &self.proxy_no_proxy_input,
            &self.custom_model_url_input,
            &self.custom_model_name_input,
            &self.custom_model_file_input,
            &self.custom_model_docs_input,
            &self.custom_model_notes_input,
            &self.hal_tag_input,
            &self.hal_rule_search_input,
            &self.model_lang_search_input,
            &self.hub_search_input,
            &self.history_search_input,
            &self.speaker_rename_input,
            &self.tp_newline_repl_input,
        ] {
            input.update(cx, |inp, _| inp.set_theme_mode(theme_mode));
        }

        let page_content = match self.active_page {
            NavPage::Transcribe => pages::live::render_transcribe_page(self, t, cx),
            NavPage::Tools => pages::tools::render_tools_page(self, t, cx),
            NavPage::BatchFiles => pages::batch::render_batch_files(self, t, cx),
            NavPage::SpeechToSpeech => pages::s2s::render_s2s_studio(self, t, cx),
            NavPage::History => pages::history::render_history_page(self, t, cx),
            NavPage::Log => pages::log::render_log_page(self, t, cx),
            NavPage::About => pages::about::render_about_page(self, t, cx),
            NavPage::Settings => pages::settings::render_settings_page(self, t, cx),
        };

        let review = pages::batch::review_modal(self, t, cx);
        let capture_review = self.pending_capture.map(|mode| {
            if !self.capture_focus.is_focused(window) {
                window.focus(&self.capture_focus, cx);
            }
            self.capture_review(t, mode, window, cx).into_any_element()
        });
        let is_settings = self.active_page == NavPage::Settings;
        let show_top_pill = self.active_page.top_slot_index().is_some();

        div()
            .relative()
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
            // Global drag tracking for Transcribe split-pane resizer, Fluent sliders, and Fluent scrollbars
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                if handle_scrollbar_drag_move(ev, window) {
                    return;
                }
                if handle_slider_drag_move(ev, window, cx) {
                    return;
                }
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
                    end_scrollbar_drag();
                    let slider_ended = end_slider_drag();
                    let flushed = this.state.lock().flush_dirty_save();
                    if this.dragging_split {
                        this.dragging_split = false;
                        this.state.lock().save_all();
                        cx.notify();
                    } else if slider_ended || flushed {
                        cx.notify();
                    }
                }),
            )
            // Global keyboard handling: inline Hotkey Recorder + Escape dismisses modals/dropdowns
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                let rec_id = this.state.lock().recording_hotkey_id.clone();
                if let Some(target_id) = rec_id {
                    cx.stop_propagation();
                    if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                        this.state.lock().recording_hotkey_id = None;
                        cx.notify();
                        return;
                    }
                    if let Some(combo) =
                        crate::task_editor_window::format_recorded_keystroke(ev)
                    {
                        let mut s = this.state.lock();
                        if let Some(entry) = s
                            .config
                            .shortcuts
                            .entries
                            .iter_mut()
                            .find(|e| e.id == target_id)
                        {
                            entry.hotkey = combo;
                        }
                        s.recording_hotkey_id = None;
                        s.save_all();
                        cx.notify();
                    }
                    return;
                }
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    let mut s = this.state.lock();
                    let changed = this.review.take().is_some() || s.open_dropdown.is_some()
                        || s.editing_toolbar_item_id.is_some()
                        || s.hotkey_confirm_dialog.is_some()
                        || s.pending_confirm.is_some();
                    s.open_dropdown = None;
                    s.editing_toolbar_item_id = None;
                    s.hotkey_confirm_dialog = None;
                    s.pending_confirm = None;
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
                                    // Top 6 pages wrapper — sliding 3px cyan pill painted AFTER items so it is never obscured!
                                    .child(
                                        div()
                                            .relative()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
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
                                                NavPage::Tools,
                                                "layout",
                                                "Tools",
                                                false,
                                                show_rail_labels,
                                                cx,
                                            ))
                                            .child(self.render_nav_item(
                                                t,
                                                NavPage::BatchFiles,
                                                "batch",
                                                "Hub",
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
                                            ))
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
                                            }),
                                    )
                                    .child(div().flex().flex_col().gap(px(2.0)).mt(px(5.0)).pt(px(6.0))
                                        .border_t_1().border_color(t.border_subtle)
                                        .children([
                                            ("editor", "Subtitle Editor", UiEvent::OpenSubtitleEditor),
                                            ("gauge", "Quick Control", UiEvent::ToggleQuickControl),
                                            ("overlay", "Floating Subtitles", UiEvent::ToggleOverlay),
                                        ].into_iter().map(|(icon, label, event)| {
                                            let button=div().id(label).h(px(34.0)).w_full().rounded(px(5.0))
                                                .flex().items_center().justify_center().cursor_pointer()
                                                .hover(move|d|d.bg(t.bg_control_hover))
                                                .on_click(cx.listener(move |this, _, _, _| {
                                                    let _=this.state.lock().ui_tx.send(event.clone());
                                                }))
                                                .child(fluent_icon(icon,16.0,t.text_secondary))
                                                .when(show_rail_labels, |d|d.justify_start().px(px(10.0)).gap(px(10.0))
                                                    .child(div().text_xs().whitespace_nowrap().text_color(t.text_secondary).child(label)));
                                            if show_rail_labels {button} else {with_fluent_tooltip(button,t,label,false)}
                                        }))),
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
                    // Main rounded workspace surface with floating non-reflowing toast overlay
                    .child(
                        div()
                            .relative()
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
                            })
                            // Floating notification toast: sits ABOVE all page content, max_w(420px), zero layout shift!
                            .when_some(notice, |d, n| {
                                let (accent_col, border_col, icon_name) = match n.severity {
                                    InfoSeverity::Info => (t.accent, t.accent, "info"),
                                    InfoSeverity::Success => (t.success, t.success_border, "check"),
                                    InfoSeverity::Warning => (t.warning, t.warning, "help"),
                                    InfoSeverity::Error => (t.danger, t.danger, "clear"),
                                };
                                d.child(
                                    div()
                                        .absolute()
                                        .top(px(12.0))
                                        .right(px(20.0))
                                        .max_w(px(420.0))
                                        .min_w(px(220.0))
                                        .px(px(12.0))
                                        .py(px(8.0))
                                        .rounded(px(8.0))
                                        .bg(t.bg_popup)
                                        .border_1()
                                        .border_color(border_col)
                                        .shadow_lg()
                                        .flex()
                                        .items_start()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .mt(px(1.0))
                                                .child(fluent_icon(icon_name, 14.0, accent_col)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .text_xs()
                                                .line_height(px(16.0))
                                                .text_color(t.text_primary)
                                                .child(n.message),
                                        )
                                        .child(
                                            div()
                                                .id("dismiss-notice")
                                                .flex_shrink_0()
                                                .w(px(20.0))
                                                .h(px(20.0))
                                                .rounded(px(4.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(move |s| s.bg(t.bg_control_hover))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.state.lock().notice = None;
                                                    cx.notify();
                                                }))
                                                .child(fluent_icon("clear", 12.0, t.text_muted)),
                                        ),
                                )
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
            .when_some(review, |d, modal| d.child(modal))
            // Global window-level confirmation dialog overlay (Delete, Clear All, Duplicate, Reset)
            .when_some(pending_confirm, |d, pc| {
                let on_ok = pc.on_confirm.clone();
                let danger = pc.danger;
                d.child(
                    div()
                        .id("global-confirm-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x00000088))
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.state.lock().pending_confirm = None;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .id("global-confirm-card")
                                .w(px(420.0))
                                .max_w(px(480.0))
                                .p(px(20.0))
                                .rounded(px(10.0))
                                .bg(t.bg_popup)
                                .border_1()
                                .border_color(if danger { t.danger } else { t.border_control })
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(9.0))
                                        .child(fluent_icon(
                                            if danger { "trash" } else { "help" },
                                            16.0,
                                            if danger { t.danger } else { t.accent },
                                        ))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.text_primary)
                                                .child(pc.title),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .line_height(px(17.0))
                                        .text_color(t.text_secondary)
                                        .child(pc.body),
                                )
                                .child(
                                    div()
                                        .pt(px(4.0))
                                        .flex()
                                        .items_center()
                                        .justify_end()
                                        .gap(px(8.0))
                                        .child(
                                            fluent_btn(t, false)
                                                .id("global-confirm-cancel")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.state.lock().pending_confirm = None;
                                                    cx.notify();
                                                }))
                                                .child("Cancel"),
                                        )
                                        .child(
                                            div()
                                                .id("global-confirm-ok")
                                                .h(px(30.0))
                                                .px(px(14.0))
                                                .rounded(px(5.0))
                                                .bg(if danger { t.danger } else { t.accent })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(if danger { rgb(0xffffff) } else { t.accent_text })
                                                .hover(move |s| s.opacity(0.9))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let mut s = this.state.lock();
                                                    s.pending_confirm = None;
                                                    on_ok(&mut s);
                                                    cx.notify();
                                                }))
                                                .child(pc.confirm_label),
                                        ),
                                ),
                        ),
                )
            })
            .when_some(capture_review, |d, card| d.child(card))
    }
}

pub fn build_translator_config_from_profile(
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

/// Runs a fast rolling hypothesis transcription on an in-progress utterance BEFORE silence ends it,
/// updating `live_partial_text` (and `live_partial_translated` for native Whisper-to-EN) smoothly
/// without duplicating history entries or triggering TTS/S2S early.
async fn process_live_partial(
    state: &Arc<Mutex<AppState>>,
    captured: st_audio::CapturedSegment,
) {
    let (
        spec,
        registry,
        api_key,
        asr_profile,
        tl_kind,
        enable_translate,
        source_lang,
        hal_packs,
        use_filter,
        text_proc_cfg,
        rt_dir,
        rt_mode,
    ) = {
        let mut s = state.lock();
        if !s.is_recording || s.is_paused || !s.config.true_live_streaming {
            return;
        }
        let mut asr_prof = s.profiles.active_asr().clone();
        asr_prof.params.word_timestamps = false;
        let active_tl_id = s.profiles.active_translator_profile_id.clone();
        let (tl_kind_resolved, _) = s.resolve_translator_by_id(&active_tl_id);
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
        let src_lang = resolve_language_key(
            &s.config.language_key_overrides,
            asr_prof.backend.short_tag(),
            &active_tl_id,
            &s.config.source_language,
        );
        s.live_stage = Some("Live predicting...".into());
        s.notify_ui();
        (
            model.spec,
            s.registry.clone(),
            key,
            asr_prof,
            tl_kind_resolved,
            s.config.enable_translate,
            src_lang,
            s.hallucination_packs.clone(),
            s.config.enable_hallucination_filter,
            s.config.text_processing.clone(),
            s.paths.runtimes_dir.clone(),
            s.config.runtime_resolution_mode,
        )
    };

    let whisper_tr = enable_translate && tl_kind == TranslatorKind::WhisperNativeToEnglish;
    let req = AsrRequest {
        source_language: source_lang.clone(),
        translate_to_english: whisper_tr,
        time_offset_ms: captured.start_ms,
        params: asr_profile.params,
        runtime_dir: Some(rt_dir),
        runtime_mode: rt_mode,
    };

    if let Ok(out) =
        transcribe_with_spec(&spec, &registry, api_key.as_deref(), &captured.pcm_16khz, &req).await
    {
        let mut combined: Vec<String> = Vec::new();
        let lang = out.detected_language.as_deref().unwrap_or(&source_lang);
        for seg in out.segments {
            let clean = st_core::apply_text_processing(&seg.text, &text_proc_cfg);
            if clean.is_empty() {
                continue;
            }
            if use_filter
                && is_hallucination_in_packs(
                    &hal_packs,
                    &asr_profile.hallucination_pack_ids,
                    lang,
                    &clean,
                )
            {
                continue;
            }
            combined.push(clean);
        }
        let text = combined.join(" ");
        let mut s = state.lock();
        if !s.is_recording || s.is_paused {
            return;
        }
        s.live_last_inference_ms = Some(out.inference_ms);
        if text.is_empty() {
            s.live_partial_text = None;
            s.live_partial_translated = None;
            s.live_stage = Some("Listening...".into());
        } else {
            s.live_partial_text = Some(text.clone());
            s.live_partial_translated = if whisper_tr { Some(text) } else { None };
            s.live_stage = Some(format!("Streaming · {} ms", out.inference_ms));
        }
        s.notify_ui();
    }
}

async fn process_live_segment(
    state: &Arc<Mutex<AppState>>,
    diarizer: &mut OnlineSpeakerClusterer,
    captured: st_audio::CapturedSegment,
) {
    let dictation = state.lock().dictation.clone();
    let initial_destination = dictation.destination_at_start().await;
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
        text_proc_cfg,
        rt_dir,
        rt_mode,
    ) = {
        let mut s = state.lock();
        s.live_queue_depth += 1;
        s.live_stage = Some("Transcribing speech...".into());
        s.notify_ui();
        let mut asr_prof = s.profiles.active_asr().clone();
        // Apply session-only runtime overrides (never modifies saved profile!)
        asr_prof.enable_vad = s.effective_vad();
        asr_prof.enable_forced_alignment = s.effective_word_alignment();
        asr_prof.enable_diarization = s.effective_diarization();
        asr_prof.params.word_timestamps = asr_prof.enable_forced_alignment;
        let active_tl_id = s.profiles.active_translator_profile_id.clone();
        let (tl_kind_resolved, mut tl_prof) = s.resolve_translator_by_id(&active_tl_id);
        tl_prof.kind = tl_kind_resolved;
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

        let src_lang = resolve_language_key(
            &s.config.language_key_overrides,
            asr_prof.backend.short_tag(),
            &active_tl_id,
            &s.config.source_language,
        );
        let tgt_lang = resolve_language_key(
            &s.config.language_key_overrides,
            asr_prof.backend.short_tag(),
            &active_tl_id,
            &s.config.target_language,
        );

        (
            model.spec,
            s.registry.clone(),
            key,
            asr_prof,
            tl_prof,
            effective_tl_cfg,
            src_lang,
            tgt_lang,
            s.config.enable_translate,
            s.config.s2s.clone(),
            tts_prof,
            tts_sp,
            tts_key,
            s.hallucination_packs.clone(),
            s.config.enable_hallucination_filter,
            s.config.enable_repetition_removal,
            s.config.text_processing.clone(),
            s.paths.runtimes_dir.clone(),
            s.config.runtime_resolution_mode,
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
        runtime_dir: Some(rt_dir),
        runtime_mode: rt_mode,
    };

    match transcribe_with_spec(&spec, &registry, api_key.as_deref(), &captured.pcm_16khz, &req).await
    {
        Ok(out) => {
            let mut segments = out.segments;
            for seg in &mut segments {
                seg.text = st_core::apply_text_processing(&seg.text, &text_proc_cfg);
            }
            segments.retain(|seg| !seg.text.is_empty());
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
                let mut s = state.lock();
                s.live_queue_depth = s.live_queue_depth.saturating_sub(1);
                s.live_last_inference_ms = Some(out.inference_ms);
                if s.is_recording {
                    s.live_stage = Some("Listening...".into());
                }
                s.notify_ui();
                return;
            }

            if enable_translate && tl_profile.kind != TranslatorKind::WhisperNativeToEnglish {
                {
                    let mut s = state.lock();
                    s.live_stage = Some(format!("Translating -> {}...", target_lang.to_uppercase()));
                    s.notify_ui();
                }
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

            let dictation_output = dictation.ticket().map(|ticket| {
                (ticket, dictation.text(&segments, req.translate_to_english, enable_translate))
            });
            let mut speak_batch = Vec::new();
            {
                let mut s = state.lock();
                s.live_partial_text = None;
                s.live_partial_translated = None;
                s.live_last_inference_ms = Some(out.inference_ms);
                s.live_queue_depth = s.live_queue_depth.saturating_sub(1);
                s.live_stage = if s.is_recording {
                    Some(format!("Listening · Last chunk {} ms", out.inference_ms))
                } else {
                    None
                };
                s.telemetry.record_inference(
                    spec.display_name.clone(),
                    out.accelerator,
                    out.audio_duration_ms,
                    out.inference_ms,
                );
                s.telemetry_snapshot = s.telemetry.snapshot();

                for mut seg in segments {
                    let mut speaker_lbl = String::new();
                    if let Some(ref sid) = speaker_id {
                        let sp = s.live_transcript.ensure_speaker(sid);
                        speaker_lbl = sp.display_name.clone();
                        seg.speaker_id = Some(sid.clone());
                    }
                    let broadcast_line = seg
                        .translated_text
                        .clone()
                        .unwrap_or_else(|| seg.text.clone());
                    let _ = s.subtitle_broadcast.send(broadcast_line.clone());
                    if s2s_cfg.enabled {
                        let speak_text = match s2s_cfg.speak_source {
                            st_core::S2sSpeakSource::Original => seg.text.clone(),
                            st_core::S2sSpeakSource::Translated => {
                                if enable_translate {
                                    seg.translated_text
                                        .clone()
                                        .filter(|x| !x.trim().is_empty())
                                        .unwrap_or_else(|| seg.text.clone())
                                } else {
                                    seg.text.clone()
                                }
                            }
                        };
                        if !speak_text.trim().is_empty() {
                            speak_batch.push(speak_text);
                        }
                    }

                    // Persist utterance linked to active History Session
                    let hist_sid = s.active_history_session_id.clone().unwrap_or_default();
                    let to_col = if enable_translate {
                        target_lang.to_uppercase()
                    } else {
                        String::new()
                    };
                    let tl_col = if enable_translate {
                        tl_profile.dropdown_label()
                    } else {
                        "ASR Only".into()
                    };
                    s.record_history_entry_in_session(
                        &hist_sid,
                        &speaker_lbl,
                        &source_lang.to_uppercase(),
                        &to_col,
                        &asr_profile.dropdown_label(),
                        &tl_col,
                        &seg.text,
                        seg.translated_text.as_deref().unwrap_or(""),
                    );

                    s.live_transcript.segments.push(seg);
                }
                s.play_sound(if enable_translate {
                    "translation_complete"
                } else {
                    "transcription_complete"
                });
                s.notify_ui();
            }

            if let Some((ticket, text)) = dictation_output {
                crate::dictation::deliver(state, ticket, initial_destination, text).await;
            }
            if s2s_cfg.enabled && !speak_batch.is_empty() {
                if let Some(tts_model) = tts_spec {
                    let combined = speak_batch.join(" ");
                    let dest_name = s2s_cfg
                        .output_device
                        .clone()
                        .unwrap_or_else(|| "System Default Output".into());
                    {
                        let mut s = state.lock();
                        s.last_s2s_status = format!("Speaking via {} -> {dest_name}", tts_profile.voice);
                        s.last_s2s_spoken = Some(combined.clone());
                        s.notify_ui();
                    }
                    let res = st_tts::speak_to_device(
                        &tts_model,
                        tts_api_key.as_deref(),
                        &combined,
                        Some(&tts_profile.voice),
                        s2s_cfg.speed,
                        s2s_cfg.output_device,
                    )
                    .await;
                    let mut s = state.lock();
                    s.last_s2s_status = match res {
                        Ok(_) => format!("Spoke to {dest_name}"),
                        Err(e) => format!("TTS error: {e}"),
                    };
                    s.notify_ui();
                } else {
                    let mut s = state.lock();
                    s.last_s2s_status = "No TTS voice model ready — configure in Settings -> TTS / S2S".into();
                    s.notify_ui();
                }
            }
        }
        Err(e) => {
            let mut s = state.lock();
            s.live_queue_depth = s.live_queue_depth.saturating_sub(1);
            if s.is_recording {
                s.live_stage = Some("Listening (last chunk failed)".into());
            }
            s.set_notice(InfoSeverity::Warning, format!("ASR: {e}"));
        }
    }
}

fn handle_ipc_command(state: &Arc<Mutex<AppState>>, cmd: IpcCommand) -> IpcResponse {
    match cmd {
        IpcCommand::Ping => IpcResponse::ok("pong", None),
        IpcCommand::Status => {
            let s = state.lock();
            let asr = s.profiles.active_asr();
            let tl_id = s.profiles.active_translator_profile_id.clone();
            let tl_disp = s.active_translator_display();
            let data = serde_json::json!({
                "is_recording": s.is_recording,
                "active_asr_profile": asr.id,
                "asr_label": asr.dropdown_label(),
                "asr_model": asr.model_id,
                "active_translator_profile": tl_id,
                "translator_label": tl_disp,
                "source_language": s.config.source_language,
                "target_language": s.config.target_language,
                "enable_translate": s.config.enable_translate,
                "segments": s.live_transcript.segments.len(),
                "hardware": s.telemetry_snapshot.status_pill_text(),
                "app_ram_mb": s.perf_snapshot.app_ram_mb,
                "workers_count": s.perf_snapshot.workers.len(),
            });
            IpcResponse::ok("status", Some(data))
        }
        IpcCommand::ShowMainWindow => {
            let _ = state.lock().ui_tx.send(UiEvent::ShowMainWindow);
            IpcResponse::ok("Showing main window", None)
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
            for path in &paths {
                pages::batch::queue_linked(&mut s, std::path::PathBuf::from(path));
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
