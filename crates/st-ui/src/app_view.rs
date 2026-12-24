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
    pub(crate) recorder_focus: FocusHandle,
    pub state: Arc<Mutex<AppState>>,
    pub active_page: NavPage,
    pub nav_collapsed: bool,
    pub settings_sidebar_collapsed: bool,
    pub settings_sidebar_manual_pin: Option<bool>,
    pub animator: UiAnimator,
    // Transcribe top/bottom split-pane drag state
    pub columns: crate::columns::Columns,
    pub dragging_split: bool,
    pub split_drag_start_y: f32,
    pub split_drag_start_ratio: f32,
    pub split_drag_avail_h: f32,
    hotkeys: Option<HotkeyService>,
    // Text input entities across S2S, ASR/Translator profiles, Hallucination Filters, Overlay Toolbar & Custom Tasks
    pub s2s_test_input: Entity<FluentTextInput>,
    pub(crate) s2s_default_preview: &'static str,
    pub asr_prof_name_input: Entity<FluentTextInput>,
    pub asr_prof_url_input: Entity<FluentTextInput>,
    pub asr_prof_key_input: Entity<FluentTextInput>,
    pub asr_prof_remote_model_input: Entity<FluentTextInput>,
    pub tl_prof_name_input: Entity<FluentTextInput>,
    pub tl_prof_url_input: Entity<FluentTextInput>,
    pub tl_prof_key_input: Entity<FluentTextInput>,
    pub tl_prof_model_input: Entity<FluentTextInput>,
    pub tl_prof_prompt_input: Entity<FluentTextInput>,
    pub tts_prof_name_input: Entity<FluentTextInput>,
    pub tts_prof_url_input: Entity<FluentTextInput>,
    pub tts_prof_key_input: Entity<FluentTextInput>,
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
    pub catalog_online: bool,
    pub runtime_dialog: Option<pages::runtimes_ui::RuntimeDialog>,
    pub runtime_url_input: Entity<FluentTextInput>,
    pub setting_jump: Option<pages::settings_search::Jump>,
    pub settings_search_input: Entity<FluentTextInput>,
    pub settings_dialog_scroll: ScrollHandle,
    pub model_search_input: Entity<FluentTextInput>,
    pub model_search_query: String,
    pub model_list_anchor: ScrollAnchor,
    pub recommend_gpu: bool,
    pub recommendations_open: bool,
    pub recommendations_scroll: ScrollHandle,
    pub model_lang_search_input: Entity<FluentTextInput>,
    pub tl_lang_search_input: Entity<FluentTextInput>,
    pub lang_custom_code_input: Entity<FluentTextInput>,
    pub lang_custom_name_input: Entity<FluentTextInput>,
    pub(crate) thumbnails: pages::batch::Thumbnails,
    pub(crate) review: Option<pages::batch::Review>,
    pub(crate) import_queue: pages::batch::ImportQueue,
    pub(crate) queue_page: usize,
    pub(crate) storage_chart: pages::settings::StorageChart,
    pub(crate) memory_position: Option<f32>,
    pub(crate) tools_scroll: ScrollHandle,
    pub(crate) queue_scroll: ScrollHandle,
    pub(crate) filter_scroll: ScrollHandle,
    pub hub_search_input: Entity<FluentTextInput>,
    pub history_search_input: Entity<FluentTextInput>,
    pub speaker_rename_input: Entity<FluentTextInput>,
    pub tp_newline_repl_input: Entity<FluentTextInput>,
    pub main_max_rows_input: Entity<FluentTextInput>,
    pub main_max_words_input: Entity<FluentTextInput>,
    pub perf_idle_timeout_input: Entity<FluentTextInput>,
    pub settings_scroll_handle: ScrollHandle,
    pub settings_nav_scroll_handle: ScrollHandle,
    pub about_scroll_handle: ScrollHandle,
    pub release_scroll: ScrollHandle,
    pub runtime_log_scroll_handle: ScrollHandle,
    pub ipc_log_scroll_handle: ScrollHandle,
    pub hub_scroll_handle: ScrollHandle,
    pub history_scroll_handle: ScrollHandle,
    pub live_orig_scroll_handle: ScrollHandle,
    pub live_tl_scroll_handle: ScrollHandle,
    pub live_last_scroll_sig: (usize, usize, usize),
    pub live_drawer_scroll: ScrollHandle,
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
        let model_search_input =
            cx.new(|cx| FluentTextInput::new("", "Search models or repositories…", false, cx));
        cx.observe(&settings_search_input, |this, _, cx| {
            this.settings_scroll_handle
                .set_offset(point(px(0.), px(0.)));
            cx.notify();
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
        let model_lang_search_input =
            cx.new(|cx| FluentTextInput::new("", "Filter languages...", false, cx));
        let tl_lang_search_input =
            cx.new(|cx| FluentTextInput::new("", "Filter languages...", false, cx));
        let lang_custom_code_input =
            cx.new(|cx| FluentTextInput::new("", "e.g. jp, zh-HANS", false, cx));
        let lang_custom_name_input =
            cx.new(|cx| FluentTextInput::new("", "Display name (optional)", false, cx));
        let hub_search_input = cx
            .new(|cx| FluentTextInput::new("", "Search title, file, tags, language...", false, cx));
        let history_search_input = cx.new(|cx| {
            FluentTextInput::new("", "Search sessions, utterances, engines...", false, cx)
        });
        let speaker_rename_input =
            cx.new(|cx| FluentTextInput::new("", "Speaker name (e.g. Alice)...", false, cx));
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

        let app = Self {
            recorder_focus: cx.focus_handle(),
            state,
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
            main_max_rows_input,
            main_max_words_input,
            perf_idle_timeout_input,
            asr_prof_name_input,
            asr_prof_url_input,
            asr_prof_key_input,
            asr_prof_remote_model_input,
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
            model_search_input,
            model_search_query: String::new(),
            model_list_anchor: ScrollAnchor::for_handle(settings_scroll_handle.clone()),
            recommend_gpu: false,
            recommendations_open: false,
            recommendations_scroll: ScrollHandle::new(),
            model_lang_search_input,
            tl_lang_search_input,
            lang_custom_code_input,
            lang_custom_name_input,
            thumbnails: Default::default(),
            review: None,
            import_queue: Default::default(),
            queue_page: 0,
            storage_chart: Default::default(),
            memory_position: None,
            tools_scroll: ScrollHandle::new(),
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
            runtime_log_scroll_handle: ScrollHandle::new(),
            ipc_log_scroll_handle: ScrollHandle::new(),
            hub_scroll_handle: ScrollHandle::new(),
            history_scroll_handle: ScrollHandle::new(),
            live_orig_scroll_handle: ScrollHandle::new(),
            live_tl_scroll_handle: ScrollHandle::new(),
            live_last_scroll_sig: (0, 0, 0),
            live_drawer_scroll: ScrollHandle::new(),
            live_drawer_hovered: false,
            live_drawer_pinned: false,
            runtime_log_last_len: 0,
        };
        if start_services {
            pages::settings::read_cached_listings(&app);
        }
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
            self.live_drawer_hovered = false;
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
            self.setting_jump = None;
            s.settings_section = section;
            s.open_dropdown = None;
            s.config.animations.clone()
        };
        if self.active_page != NavPage::Settings {
            self.active_page = NavPage::Settings;
            self.animator.trigger_page_switch(None, &anim_cfg);
        }
        if section == SettingsSection::SpeechAsr {
            let tab = self.state.lock().settings_asr_tab;
            pages::settings::refresh_listing(self, tab, false);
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
        let name = self
            .proxy_col_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let http = self.proxy_http_input.read(cx).value().trim().to_string();
        let https = self.proxy_https_input.read(cx).value().trim().to_string();
        let no_p = self
            .proxy_no_proxy_input
            .read(cx)
            .value()
            .trim()
            .to_string();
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

    pub fn refresh_dynamic_languages_cache(&self) {
        let model = self
            .state
            .lock()
            .profiles
            .active_asr()
            .map(|a| a.model_id.clone());
        crate::model_languages::refresh(self, model, true);
    }

    /// Queries HuggingFace or GitHub API to auto-fill Display Name, exact weight filename(s), Docs/Original URL, and Notes.
    pub fn fetch_custom_model_metadata(&self, cx: &mut Context<Self>) {
        let raw = self
            .custom_model_url_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if raw.is_empty() {
            return;
        }
        let rt = {
            let mut s = self.state.lock();
            s.custom_model_fetch_status = "Fetching metadata...".into();
            s.tokio_rt.clone()
        };
        let state = self.state.clone();
        let (template, method, onnx_layout) = {
            let s = self.state.lock();
            let layout = s
                .registry
                .spec(&s.model_template)
                .filter(|spec| spec.runtime.is_onnx_asr())
                .cloned();
            (s.model_template.clone(), s.settings_asr_tab, layout)
        };
        let requested_url = raw.clone();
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
                            if let Some(spec)=onnx_layout {
                                let available=json["siblings"].as_array().ok_or("No files found in this repository.")?
                                    .iter().filter_map(|f|f["rfilename"].as_str()).map(str::to_owned).collect::<Vec<_>>();
                                let files=st_models::sherpa::repository_files(&spec,&available)?;
                                let name=repo_id.rsplit('/').next().unwrap_or(&repo_id).to_owned();
                                return Ok((name,files.join(", "),original_url,format!("Matched {} files for {}.",files.len(),spec.runtime.label())));
                            }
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

            let _ = weak.update(cx, |this, cx| {
                {
                    let s=state.lock();
                    if !s.custom_model_modal_open || s.model_template!=template || method!=s.settings_asr_tab || requested_url!=this.custom_model_url_input.read(cx).value().trim(){return;}
                }
                match fetched {
                Ok((disp, files, docs, note)) => {
                    name_inp.update(cx, |i, cx| i.set_value(disp, cx));
                    let use_template=method.engine().is_some() && matches!(st_models::parse_model_source_url(&requested_url),st_models::ParsedModelUrl::HuggingFaceRepo{..});
                    file_inp.update(cx, |i, cx| i.set_value(if use_template {String::new()}else{files}, cx));
                    docs_inp.update(cx, |i, cx| i.set_value(docs, cx));
                    notes_inp.update(cx, |i, cx| i.set_value(note.clone(), cx));
                    state.lock().custom_model_fetch_status = if use_template{"Repository found. Leave files empty to use the selected template.".into()}else{format!("Fetched: {note}")};
                    cx.notify();
                }
                Err(e) => {
                    state.lock().custom_model_fetch_status = format!("Fetch failed: {e}");
                    cx.notify();
                }}
            });
        })
        .detach();
    }

    pub fn toggle_settings_sidebar(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings_sidebar_collapsed;
        self.settings_sidebar_collapsed = next;
        self.settings_sidebar_manual_pin = Some(next);
        let anim_cfg = self.state.lock().config.animations.clone();
        self.animator
            .set_settings_sidebar_collapsed(next, &anim_cfg);
        cx.notify();
    }

    pub fn load_selected_settings_profiles_into_inputs(&self, cx: &mut Context<Self>) {
        let (asr_opt, tl_opt, tts_opt) = {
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
            let tts = s
                .profiles
                .tts_profiles
                .iter()
                .find(|p| p.id == s.settings_selected_tts_profile_id)
                .cloned()
                .or_else(|| {
                    s.profiles
                        .tts_profiles
                        .iter()
                        .find(|p| p.engine == s.settings_tts_tab)
                        .cloned()
                });
            (asr, tl, tts)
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
        if let Some(tts) = tts_opt {
            self.tts_prof_name_input
                .update(cx, |i, cx| i.set_value(tts.name, cx));
            self.tts_prof_url_input
                .update(cx, |i, cx| i.set_value(tts.base_url, cx));
            self.tts_prof_key_input
                .update(cx, |i, cx| i.set_value(tts.api_key, cx));
        }
    }

    pub fn save_tts_profile_inputs(&self, cx: &App) {
        let name = self.tts_prof_name_input.read(cx).value().trim().to_string();
        let url = self.tts_prof_url_input.read(cx).value().trim().to_string();
        let key = self.tts_prof_key_input.read(cx).value().trim().to_string();

        let mut s = self.state.lock();
        let sel_id = s.settings_selected_tts_profile_id.clone();
        let updated_active =
            if let Some(p) = s.profiles.tts_profiles.iter_mut().find(|p| p.id == sel_id) {
                if !name.is_empty() {
                    p.name = name;
                }
                p.base_url = url.clone();
                p.settings.cloud_base_url = url;
                p.api_key = key;
                Some(p.to_studio_settings())
            } else {
                None
            };
        if let Some(studio) = updated_active {
            if s.profiles.active_tts_profile_id == sel_id {
                s.config.tts_studio = studio;
            }
            s.save_all();
            s.set_notice(InfoSeverity::Success, "Saved TTS profile settings.");
        }
    }

    pub fn load_editing_toolbar_item_into_inputs(&self, cx: &mut Context<Self>) {
        let item_opt = {
            let s = self.state.lock();
            s.editing_toolbar_item_id
                .as_ref()
                .and_then(|id| s.overlay_toolbar.iter().find(|it| &it.id == id).cloned())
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
                s.cloud_asr_test_status =
                    "Connection settings changed — click Test connection to verify.".into();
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
            let Some(p) = s
                .profiles
                .asr_profiles
                .iter()
                .find(|x| x.id == sel_id)
                .cloned()
            else {
                return;
            };
            if p.base_url.trim().is_empty() || p.remote_model.trim().is_empty() {
                s.cloud_asr_test_status =
                    "Enter both API base URL and Model ID before testing.".into();
                s.set_notice(
                    InfoSeverity::Warning,
                    "Enter API base URL and Model ID first.",
                );
                return;
            }
            s.cloud_asr_testing = true;
            s.cloud_asr_test_status = format!("Testing {} ...", p.base_url);
            let proxy = s.config.proxy.first_proxy_url(&s.config.proxy.asr_cloud);
            (
                p.id,
                p.base_url,
                p.api_key,
                p.remote_model,
                proxy,
                s.tokio_rt.clone(),
            )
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
                    s.ensure_source_language();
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
        let prompt = self
            .tl_prof_prompt_input
            .read(cx)
            .value()
            .trim()
            .to_string();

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
                            pages::s2s::SpeechOutput::selected(&s),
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

    fn handle_hotkey(&mut self, action: HotkeyAction, cx: &mut Context<Self>) {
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

    fn request_current_capture(&mut self, cx: &mut Context<Self>) {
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
            cpu_threads,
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
                asr.params.cpu_threads,
                s.paths.runtimes_dir.clone(),
                s.config.runtime_resolution_mode,
                s.config.diarization.clone(),
                s.diarizer_reset_gen.clone(),
                s.config.enable_model_warming,
                s.config.performance.asr_idle_timeout(),
                s.config.animations.enabled,
            )
        };

        let whisper_needs_warm = warm_enabled
            && asr_model_path
                .as_ref()
                .is_some_and(|p| !st_asr::is_whisper_model_warm(p, prefer_gpu));
        let kyutai_needs_warm = warm_enabled
            && kyutai_model_dir
                .as_ref()
                .is_some_and(|d| !st_asr::is_kyutai_model_warm(d, &rt_dir, &asr_device));
        let needs_pre_warm = whisper_needs_warm || kyutai_needs_warm;

        let state = self.state.clone();
        let mut s = self.state.lock();
        let merge_both = s.config.merge_both_inputs;
        // A second press can cancel startup, even while warming up or opening a device.
        s.is_recording = true;
        s.is_warming_model = needs_pre_warm;
        s.is_paused = false;
        s.live_stage = Some(if whisper_needs_warm {
            "Warming up Whisper model…".into()
        } else if kyutai_needs_warm {
            "Warming up Kyutai model…".into()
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
                match AudioCaptureHandle::start(
                    mode,
                    pref_dev.as_deref(),
                    loopback.as_deref(),
                    vad_cfg,
                    pp_cfg,
                    (stream_on, stream_ms),
                    merge_both,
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
                            s.active_history_session_id = Some(sid);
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
                                    let prediction =
                                        process_live_partial(&state_worker, captured, &cancel);
                                    tokio::pin!(prediction);
                                    loop {
                                        tokio::select! {
                                            _ = cancel.cancelled() => break,
                                            _ = &mut prediction => break,
                                            Some(chunk) = seg_rx.recv(), if external => {
                                                let completed = !chunk.is_partial;
                                                enqueue_speech(&mut queue, chunk);
                                                // External helpers load weights per invocation. Drop the preview
                                                // (kill_on_drop) instead of delaying a finalized utterance.
                                                if completed { break; }
                                            }
                                        }
                                    }
                                } else {
                                    let clusterer = if captured.input_source
                                        == Some(AudioCaptureMode::SystemLoopback)
                                    {
                                        &mut loopback_diarizer
                                    } else {
                                        &mut diarizer
                                    };
                                    process_live_segment(
                                        &state_worker,
                                        clusterer,
                                        captured,
                                        &cancel,
                                    )
                                    .await;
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
                    let warm_stage: Option<String> = if let Some(mpath) = asr_model_path {
                        let warm_fut = st_asr::warm_whisper_server(
                            &mpath,
                            &rt_dir_w,
                            rt_mode,
                            prefer_gpu,
                            cpu_threads,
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
                    } else if let Some(mdir) = kyutai_model_dir {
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
                    if warm_cancel.is_cancelled() {
                        return;
                    }
                    {
                        let mut s = st_warm.lock();
                        if s.quitting {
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
                if active {
                    t.text_primary
                } else {
                    t.text_secondary
                },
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
                        .text_color(if active {
                            t.text_primary
                        } else {
                            t.text_secondary
                        })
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
        let family = self.state.lock().config.ui_font_family.clone();
        crate::fluent::sync_interface_font(family, window, cx);
        let has_settings_dialog =
            self.runtime_dialog.is_some() || self.state.lock().custom_model_modal_open;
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
                s.profiles
                    .active_asr()
                    .map(|a| a.dropdown_label())
                    .unwrap_or_else(|| "No ASR profile".into()),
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

        // Start the drawer tween before deciding whether to schedule another frame.
        if self.active_page == NavPage::Transcribe {
            let open = self.live_drawer_hovered
                || self.live_drawer_pinned
                || self.state.lock().editing_speaker_id.is_some();
            let target = if open { 1. } else { 0. };
            if self.animator.live_drawer.target() != target {
                let duration = if anim_cfg.sidebar_motion {
                    anim_cfg.duration_ms(if open { 145. } else { 120. })
                } else {
                    0.
                };
                self.animator.live_drawer.animate_to(target, duration);
            }
        }
        if self.active_page == NavPage::BatchFiles {
            let batch = self.state.lock().media_hub_tab == crate::state::MediaHubTab::BatchProcess;
            let target = if batch { 1. } else { 0. };
            if self.animator.hub_position.target() != target {
                let ms = if anim_cfg.nav_indicator_slide || anim_cfg.page_transitions {
                    anim_cfg.duration_ms(180.)
                } else {
                    0.
                };
                self.animator.hub_position.animate_to(target, ms);
            }
        }
        // Request next animation frame only while any tween is actively interpolating (0% idle CPU!)
        if self.animator.any_running() {
            window.request_animation_frame();
        }

        let rail_w = self.animator.main_rail_w.value();
        let show_rail_labels = rail_w > 105.0;
        let (editor_open, quick_open, subtitles_open) = {
            let s = self.state.lock();
            (
                s.editor_win.is_some(),
                s.quick_control_win.is_some(),
                s.combined_overlay_win.is_some()
                    || s.source_overlay_win.is_some()
                    || s.translated_overlay_win.is_some(),
            )
        };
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
            &self.tts_prof_name_input,
            &self.tts_prof_url_input,
            &self.tts_prof_key_input,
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
            &self.runtime_url_input,
            &self.settings_search_input,
            &self.model_search_input,
            &self.model_lang_search_input,
            &self.tl_lang_search_input,
            &self.lang_custom_code_input,
            &self.lang_custom_name_input,
            &self.hub_search_input,
            &self.history_search_input,
            &self.speaker_rename_input,
            &self.tp_newline_repl_input,
            &self.main_max_rows_input,
            &self.main_max_words_input,
            &self.perf_idle_timeout_input,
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

        {
            let mut s = self.state.lock();
            if self.active_page != NavPage::Settings
                || s.settings_section != SettingsSection::Hotkeys
                || s.hotkey_editor_win.is_some()
            {
                s.recording_hotkey_id = None;
            }
        }
        let review = pages::batch::review_modal(self, t, cx);
        let is_settings = self.active_page == NavPage::Settings;
        let show_top_pill = self.active_page.top_slot_index().is_some();

        div()
            .relative()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .track_focus(&self.recorder_focus)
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
            // Slider callbacks can be listeners on this same view. Dispatch outside its lease.
            .on_mouse_move(|ev, window, cx| {
                if !handle_scrollbar_drag_move(ev, window) {
                    handle_slider_drag_move(ev, window, cx);
                }
            })
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.columns.move_to(ev) {
                    cx.notify();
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
                    this.columns.release();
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
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                let rec_id = this.state.lock().recording_hotkey_id.clone();
                if let Some(target_id) = rec_id {
                    cx.stop_propagation();
                    if ev.is_held {
                        return;
                    }
                    if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                        this.state.lock().recording_hotkey_id = None;
                        cx.notify();
                        return;
                    }
                    if let Some(combo) = crate::task_editor_window::format_recorded_keystroke(ev) {
                        let mut s = this.state.lock();
                        if st_hotkeys::parse_hotkey(&combo).is_err() {
                            s.set_notice(
                                InfoSeverity::Warning,
                                "Unsupported shortcut. Try another key or press Escape.",
                            );
                            return;
                        }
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
                        drop(s);
                        cx.notify();
                    }
                }
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    if this.runtime_dialog.is_some() || this.state.lock().custom_model_modal_open {
                        pages::runtimes_ui::dismiss(this, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if this.recommendations_open {
                        this.recommendations_open = false;
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    if this.state.lock().pending_confirm.is_none()
                        && pages::batch::cancel_review(this)
                    {
                        cx.notify();
                        return;
                    }
                    let mut s = this.state.lock();
                    let changed = s.open_dropdown.is_some()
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
                                    .when(show_rail_labels, |d| d.child(section_label(t, "Pages")))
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
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .mt(px(5.0))
                                            .pt(px(6.0))
                                            .border_t_1()
                                            .border_color(t.border_subtle)
                                            .children(
                                                [
                                                    (
                                                        "editor",
                                                        "Subtitle Editor",
                                                        UiEvent::OpenSubtitleEditor,
                                                        editor_open,
                                                    ),
                                                    (
                                                        "gauge",
                                                        "Quick Control",
                                                        UiEvent::ToggleQuickControl,
                                                        quick_open,
                                                    ),
                                                    (
                                                        "overlay",
                                                        "Floating Subtitles",
                                                        UiEvent::ToggleOverlay,
                                                        subtitles_open,
                                                    ),
                                                ]
                                                .into_iter()
                                                .map(|(icon, label, event, open)| {
                                                    let color = if open {
                                                        t.accent
                                                    } else {
                                                        t.text_secondary
                                                    };
                                                    let button = div()
                                                        .id(label)
                                                        .relative()
                                                        .h(px(34.))
                                                        .w_full()
                                                        .rounded(px(5.))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .cursor_pointer()
                                                        .when(open, |d| {
                                                            d.bg(t.bg_control).child(
                                                                div()
                                                                    .absolute()
                                                                    .left(px(1.))
                                                                    .w(px(3.))
                                                                    .h(px(16.))
                                                                    .top(px(9.))
                                                                    .rounded_full()
                                                                    .bg(t.accent),
                                                            )
                                                        })
                                                        .hover(move |d| d.bg(t.bg_control_hover))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, _| {
                                                                let _ = this
                                                                    .state
                                                                    .lock()
                                                                    .ui_tx
                                                                    .send(event.clone());
                                                            },
                                                        ))
                                                        .child(fluent_icon(icon, 16., color))
                                                        .when(show_rail_labels, |d| {
                                                            d.justify_start()
                                                                .px(px(10.))
                                                                .gap(px(10.))
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .whitespace_nowrap()
                                                                        .text_color(color)
                                                                        .child(label),
                                                                )
                                                        });
                                                    with_fluent_tooltip(
                                                        button,
                                                        t,
                                                        format!(
                                                            "{label} · {}",
                                                            if open { "Open" } else { "Closed" }
                                                        ),
                                                        false,
                                                    )
                                                }),
                                            ),
                                    ),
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
            .when(has_settings_dialog, |d| {
                d.child(pages::runtimes_ui::settings_dialog(self, t, cx))
            })
            .when(self.recommendations_open, |d| {
                d.child(pages::recommendations::modal(self, t, cx))
            })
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
                                                .text_color(if danger {
                                                    rgb(0xffffff)
                                                } else {
                                                    t.accent_text
                                                })
                                                .hover(move |s| s.opacity(0.9))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let profile_changed={
                                                        let mut s = this.state.lock();
                                                        s.pending_confirm = None;
                                                        let asr=s.settings_selected_asr_profile_id.clone();
                                                        let tl=s.settings_selected_tl_profile_id.clone();
                                                        on_ok(&mut s);
                                                        asr!=s.settings_selected_asr_profile_id || tl!=s.settings_selected_tl_profile_id
                                                    };
                                                    if profile_changed {
                                                        this.load_selected_settings_profiles_into_inputs(cx);
                                                    }
                                                    cx.notify();
                                                }))
                                                .child(pc.confirm_label),
                                        ),
                                ),
                        ),
                )
            })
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

pub(crate) fn enqueue_speech(
    queue: &mut std::collections::VecDeque<st_audio::CapturedSegment>,
    chunk: st_audio::CapturedSegment,
) {
    // Only the tail can contain previews. Preserve finalized order, and both input lanes.
    for i in (0..queue.len()).rev() {
        if !queue[i].is_partial {
            break;
        }
        if queue[i].input_source == chunk.input_source {
            queue.remove(i);
            break;
        }
    }
    if chunk.is_partial {
        queue.push_back(chunk);
    } else {
        let pos = queue
            .iter()
            .rposition(|c| !c.is_partial)
            .map_or(0, |i| i + 1);
        queue.insert(pos, chunk);
    }
}

/// Keep all finalized utterances and only the newest pending prediction per input.
pub(crate) fn pending_speech(
    first: st_audio::CapturedSegment,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<st_audio::CapturedSegment>,
) -> impl Iterator<Item = st_audio::CapturedSegment> + use<> {
    let mut queue = std::collections::VecDeque::new();
    for chunk in std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok())) {
        enqueue_speech(&mut queue, chunk);
    }
    queue.into_iter()
}

/// Runs a fast rolling hypothesis transcription on an in-progress utterance BEFORE silence ends it,
/// updating `live_partial_text` (and `live_partial_translated` for native Whisper-to-EN) smoothly
/// without duplicating history entries or triggering TTS/S2S early.
async fn process_live_partial(
    state: &Arc<Mutex<AppState>>,
    captured: st_audio::CapturedSegment,
    cancel: &CancellationToken,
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
        idle_timeout,
    ) = {
        let mut s = state.lock();
        if cancel.is_cancelled() || !s.is_recording || s.is_paused || !s.config.true_live_streaming
        {
            return;
        }
        let Some(mut asr_prof) = s.profiles.active_asr().cloned() else {
            return;
        };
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
                ModelSource::CloudApi {
                    api_key_setting, ..
                } => s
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
            s.config.performance.asr_idle_timeout(),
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
        idle_timeout,
    };

    if let Ok(out) = transcribe_with_spec(
        &spec,
        &registry,
        api_key.as_deref(),
        &captured.pcm_16khz,
        &req,
    )
    .await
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
        if cancel.is_cancelled()
            || !s.is_recording
            || s.is_paused
            || !s.config.true_live_streaming
            || s.profiles
                .active_asr()
                .is_none_or(|a| a.model_id != spec.id)
        {
            return;
        }
        s.live_last_inference_ms = Some(out.inference_ms);
        if text.is_empty() {
            s.partial(captured.input_source, None, whisper_tr);
            s.live_stage = Some("Listening...".into());
        } else {
            s.partial(captured.input_source, Some(text), whisper_tr);
            s.live_stage = Some(format!("Streaming · {} ms", out.inference_ms));
        }
        s.notify_ui();
    }
}

async fn process_live_segment(
    state: &Arc<Mutex<AppState>>,
    diarizer: &mut OnlineSpeakerClusterer,
    captured: st_audio::CapturedSegment,
    cancel: &CancellationToken,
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
        speech_output,
        hal_packs,
        use_filter,
        use_dedupe,
        text_proc_cfg,
        rt_dir,
        rt_mode,
        idle_timeout,
    ) = {
        let mut s = state.lock();
        if cancel.is_cancelled() {
            return;
        }
        s.live_queue_depth += 1;
        s.live_stage = Some("Transcribing speech...".into());
        s.notify_ui();
        let Some(mut asr_prof) = s.profiles.active_asr().cloned() else {
            return;
        };
        // Apply session-only runtime overrides (never modifies saved profile!)
        asr_prof.enable_vad = s.effective_vad();
        asr_prof.enable_forced_alignment = s.effective_word_alignment();
        asr_prof.enable_diarization = s.effective_diarization();
        asr_prof.params.word_timestamps = asr_prof.enable_forced_alignment;
        let active_tl_id = s.profiles.active_translator_profile_id.clone();
        let (tl_kind_resolved, mut tl_prof) = s.resolve_translator_by_id(&active_tl_id);
        tl_prof.kind = tl_kind_resolved;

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
                ModelSource::CloudApi {
                    api_key_setting, ..
                } => s
                    .config
                    .translator
                    .cloud_api_keys
                    .get(api_key_setting)
                    .cloned(),
                _ => None,
            }
        };

        let effective_tl_cfg = build_translator_config_from_profile(&s.config.translator, &tl_prof);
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
            pages::s2s::SpeechOutput::selected(&s),
            s.hallucination_packs.clone(),
            s.config.enable_hallucination_filter,
            s.config.enable_repetition_removal,
            s.config.text_processing.clone(),
            s.paths.runtimes_dir.clone(),
            s.config.runtime_resolution_mode,
            s.config.performance.asr_idle_timeout(),
        )
    };

    let speaker_id = if asr_profile.enable_diarization {
        let sig = OnlineSpeakerClusterer::quick_acoustic_signature(&captured.pcm_16khz);
        let id = diarizer.assign(&sig);
        Some(match captured.input_source {
            Some(AudioCaptureMode::Microphone) => format!("mic-{id}"),
            Some(AudioCaptureMode::SystemLoopback) => format!("system-{id}"),
            _ => id,
        })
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
        idle_timeout,
    };

    match transcribe_with_spec(
        &spec,
        &registry,
        api_key.as_deref(),
        &captured.pcm_16khz,
        &req,
    )
    .await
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
                if cancel.is_cancelled() {
                    return;
                }
                s.partial(captured.input_source, None, req.translate_to_english);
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
                    if cancel.is_cancelled() {
                        return;
                    }
                    s.live_stage =
                        Some(format!("Translating -> {}...", target_lang.to_uppercase()));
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
                (
                    ticket,
                    dictation.text(&segments, req.translate_to_english, enable_translate),
                )
            });
            let mut speak_batch = Vec::new();
            {
                let mut s = state.lock();
                if cancel.is_cancelled() {
                    return;
                }
                s.partial(captured.input_source, None, req.translate_to_english);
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
                    seg.input_source = captured.input_source;
                    if let Some(ref sid) = speaker_id {
                        s.live_transcript.ensure_speaker(sid);
                        seg.speaker_id = Some(sid.clone());
                    }
                    let speaker_lbl = s.live_transcript.segment_label(&seg);
                    let broadcast_line = seg
                        .translated_text
                        .clone()
                        .unwrap_or_else(|| seg.text.clone());
                    let caption = match seg.input_label() {
                        Some(input) => format!("{input} · {broadcast_line}"),
                        None => broadcast_line.clone(),
                    };
                    let _ = s.subtitle_broadcast.send(caption);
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

                    if seg.input_source.is_some() {
                        let lines = &mut s.live_transcript.segments;
                        let index = lines.partition_point(|prev| prev.start_ms <= seg.start_ms);
                        lines.insert(index, seg);
                    } else {
                        s.live_transcript.segments.push(seg);
                    }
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
                if let Some(output) = speech_output {
                    let combined = speak_batch.join(" ");
                    let dest_name = s2s_cfg
                        .output_device
                        .clone()
                        .unwrap_or_else(|| "System Default Output".into());
                    {
                        let mut s = state.lock();
                        if cancel.is_cancelled() {
                            return;
                        }
                        s.last_s2s_status =
                            format!("Speaking via {} → {dest_name}", output.voice());
                        s.last_s2s_spoken = Some(combined.clone());
                        s.notify_ui();
                    }
                    let res = tokio::select! {
                        _ = cancel.cancelled() => return,
                        res = output.speak(&combined, s2s_cfg.speed, s2s_cfg.output_device) => res,
                    };
                    let mut s = state.lock();
                    if cancel.is_cancelled() {
                        return;
                    }
                    s.last_s2s_status = match res {
                        Ok(_) => format!("Spoke to {dest_name}"),
                        Err(e) => format!("TTS error: {e}"),
                    };
                    s.notify_ui();
                } else {
                    let mut s = state.lock();
                    if cancel.is_cancelled() {
                        return;
                    }
                    s.last_s2s_status =
                        "No TTS voice model ready — configure in Settings -> TTS / S2S".into();
                    s.notify_ui();
                }
            }
        }
        Err(e) => {
            let mut s = state.lock();
            if cancel.is_cancelled() {
                return;
            }
            s.live_queue_depth = s.live_queue_depth.saturating_sub(1);
            if s.is_recording {
                s.partial(captured.input_source, None, req.translate_to_english);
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
                "active_asr_profile": asr.map(|a| a.id.as_str()).unwrap_or(""),
                "asr_label": asr.map(|a| a.dropdown_label()).unwrap_or_else(|| "No ASR profile".into()),
                "asr_model": asr.map(|a| a.model_id.as_str()).unwrap_or(""),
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
                s.ensure_source_language();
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
            let total = paths.len();
            let state = state.clone();
            std::thread::spawn(move || {
                let review = pages::batch::enqueue_linked(&state, paths);
                let s = state.lock();
                if review > 0 {
                    let _ = s.ui_tx.send(UiEvent::ShowMainWindow);
                }
                s.notify_ui();
            });
            IpcResponse::ok(format!("Checking {total} file(s) before queueing"), None)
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
