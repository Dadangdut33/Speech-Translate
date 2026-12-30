mod asr_warmup;
mod capture;
mod ipc_handler;
mod live_outputs;
mod live_pipeline;
mod model_langs_modal;
mod navigation;
mod profile_edits;
mod profiles;
mod shell;
mod startup;
mod translation_warmup;

use ipc_handler::handle_ipc_command;
pub(crate) use live_pipeline::{enqueue_speech, pending_speech};
use live_pipeline::{process_live_partial, process_live_segment};
pub(crate) use model_langs_modal::open_model_languages_modal;
pub use profiles::build_translator_config_from_profile;

use crate::anim::UiAnimator;
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::pages;
use crate::platform::apply_app_window_backdrop;
use crate::quick_control_window::QuickControlWindow;
use crate::state::{AppState, InfoSeverity, NavPage, OpenDropdown, SettingsSection, UiEvent};
use crate::text_input::{FluentTextInput, end_textbox_resize, handle_textbox_resize_move};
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
    pub(crate) frameless_window: bool,
    pub(crate) last_theme_sync: Option<ThemeSyncKey>,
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
    pub asr_prof_args_input: Entity<FluentTextInput>,
    pub(crate) show_asr_options: bool,
    pub asr_prof_remote_model_input: Entity<FluentTextInput>,
    pub asr_diar_max_speakers_spin: Entity<FluentSpinBox>,
    pub asr_diar_sensitivity_spin: Entity<FluentSpinBox>,
    pub(crate) last_asr_synced_profile_id: String,
    pub(crate) last_api_profile: String,
    pub(crate) last_tts_profile: String,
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
    pub nmt_search_input: Entity<FluentTextInput>,
    pub argos_search_input: Entity<FluentTextInput>,
    pub last_nmt_profile: String,
    pub model_search_input: Entity<FluentTextInput>,
    pub model_search_query: String,
    pub tts_model_search_input: Entity<FluentTextInput>,
    pub tts_model_search_query: String,
    pub model_list_anchor: ScrollAnchor,
    pub recommend_batch: bool,
    pub recommendations_open: bool,
    pub recommendations_scroll: ScrollHandle,
    pub model_lang_search_input: Entity<FluentTextInput>,
    pub tts_model_lang_search_input: Entity<FluentTextInput>,
    pub model_langs_modal_search_input: Entity<FluentTextInput>,
    pub model_langs_modal_scroll: ScrollHandle,
    pub(crate) thumbnails: pages::batch::Thumbnails,
    pub(crate) review: Option<pages::batch::Review>,
    pub(crate) import_queue: pages::batch::ImportQueue,
    pub(crate) queue_page: usize,
    pub(crate) storage_chart: pages::settings::StorageChart,
    pub(crate) memory_position: Option<f32>,
    pub(crate) tools_scroll: ScrollHandle,
    pub(crate) batch_terminal: crate::pages::batch::BatchTerminal,
    pub(crate) queue_scroll: ScrollHandle,
    pub(crate) filter_scroll: ScrollHandle,
    pub hub_search_input: Entity<FluentTextInput>,
    pub history_search_input: Entity<FluentTextInput>,
    pub speaker_rename_input: Entity<FluentTextInput>,
    pub tp_newline_repl_input: Entity<FluentTextInput>,
    pub(crate) stream_interval_spin: Entity<FluentSpinBox>,
    pub main_max_rows_input: Entity<FluentTextInput>,
    pub main_max_words_input: Entity<FluentTextInput>,
    pub perf_idle_timeout_input: Entity<FluentTextInput>,
    pub status_bar_format_input: Entity<FluentTextInput>,
    pub settings_scroll_handle: ScrollHandle,
    pub settings_nav_scroll_handle: ScrollHandle,
    pub about_scroll_handle: ScrollHandle,
    pub release_scroll: ScrollHandle,
    pub(crate) console: pages::log::LogConsole,
    pub ipc_log_scroll_handle: ScrollHandle,
    pub hub_scroll_handle: ScrollHandle,
    pub history_scroll_handle: ScrollHandle,
    pub live_orig_scroll_handle: ScrollHandle,
    pub live_tl_scroll_handle: ScrollHandle,
    pub live_last_scroll_sig: (usize, usize, usize, usize),
    pub live_drawer_scroll: ScrollHandle,
    pub live_drawer_hovered: bool,
    pub live_drawer_pinned: bool,
}

impl SpeechTranslateApp {
    pub fn new(state: Arc<Mutex<AppState>>, cx: &mut Context<Self>) -> Self {
        Self::new_with_services(state, true, cx)
    }

    /// Desktop constructor bound to a live GPUI window so `ThemeMode::System` tracks OS dark/light
    /// switches automatically.
    pub fn new_in_window(
        state: Arc<Mutex<AppState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_appearance(window, |_, _, cx| {
            cx.notify();
        })
        .detach();
        Self::new_with_services(state, true, cx)
    }

    /// Headless constructor for `#[gpui::test]` UI regression tests: builds the complete GPUI
    /// view tree without registering OS global hotkeys, binding live IPC sockets, or making network calls.
    pub fn new_headless(state: Arc<Mutex<AppState>>, cx: &mut Context<Self>) -> Self {
        Self::new_with_services(state, false, cx)
    }
}
