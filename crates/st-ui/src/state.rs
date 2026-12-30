mod audio;
mod editor;
mod history;
mod languages;
mod persistence;
mod predictions;
mod projects;
mod readiness;
pub(crate) mod recommendations;
mod types;

pub use editor::*;
pub use types::*;

use chrono::Local;
use gpui::AnyWindowHandle;
use parking_lot::Mutex;
use st_audio::{AudioCaptureHandle, AudioDeviceInfo, list_audio_devices};
use st_core::{
    AppConfig, AppDatabase, AppPaths, AsrBackendTab, CustomTask, HallucinationFilterPack,
    HistorySession, LanguageCache, MediaProject, OverlayStyleKey, OverlayToolbarItem, ProfileStore,
    Transcript, TranslatorTab,
};
use st_models::{
    DownloadProgress, HardwareTelemetry, ModelRegistry, PerformanceSnapshot,
    RuntimeInstallProgress, RuntimePackInfo, TelemetrySnapshot, WorkerManager,
    inspect_runtime_packs_full,
};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(crate) struct LocalVoiceInfo {
    pub path: Option<PathBuf>,
    pub speakers: Vec<String>,
    pub piper: Option<st_tts::piper::PiperVoiceMeta>,
}

pub struct VoicePreviewPlayer {
    pub player: st_audio::AudioPlayer,
    pub duration_ms: u64,
    pub label: String,
    pub signature: String,
    pub generation: u64,
}

impl Default for VoicePreviewPlayer {
    fn default() -> Self {
        Self {
            player: st_audio::AudioPlayer::new(),
            duration_ms: 0,
            label: String::new(),
            signature: String::new(),
            generation: 0,
        }
    }
}

pub struct AppState {
    pub tokio_rt: tokio::runtime::Handle,
    pub ui_tx: mpsc::UnboundedSender<UiEvent>,
    pub ui_rx: Option<mpsc::UnboundedReceiver<UiEvent>>,
    pub paths: AppPaths,
    pub db: Option<AppDatabase>,
    pub config: AppConfig,
    pub profiles: ProfileStore,
    pub registry: ModelRegistry,
    pub catalog_status: BTreeMap<String, String>,
    pub catalog_loading: std::collections::BTreeSet<String>,
    pub lang_cache: LanguageCache,
    pub language_refresh: bool,
    pub kyutai: st_models::kyutai::Availability,
    pub rust_runtimes: std::collections::HashMap<st_core::RustEngine, PathBuf>,
    pub runtime_packs: Vec<RuntimePackInfo>,
    pub runtime_versions: BTreeMap<String, String>,
    pub(crate) nmt_files: Option<(PathBuf, Option<HashSet<String>>)>,
    pub(crate) nmt_scan: u64,
    pub(crate) nmt_page: usize,
    pub(crate) nmt_installed_only: bool,
    pub(crate) nmt_language: String,
    pub(crate) argos_installed_only: bool,
    pub(crate) argos_group: bool,
    pub(crate) argos_page: usize,
    pub(crate) argos_selected: std::collections::HashSet<String>,
    pub(crate) argos_collapsed: std::collections::HashSet<String>,
    pub argos_catalog: st_translate::argos::Catalog,
    pub argos_releases: st_translate::argos::Releases,
    pub(crate) argos_checking: bool,
    pub argos_loaded: Option<(PathBuf, PathBuf, PathBuf)>,
    pub argos_pair: String,
    pub runtime_installs: BTreeMap<String, RuntimeInstallProgress>,
    pub runtime_cancels: BTreeMap<String, CancellationToken>,
    pub runtime_logs: VecDeque<String>,
    pub(crate) setup_log_revision: u64,
    pub(crate) app_log_revision: u64,
    pub runtime_log_autoscroll: bool,
    pub backup_ui: crate::pages::backup_ui::BackupUiState,
    pub worker_manager: WorkerManager,
    pub perf_snapshot: PerformanceSnapshot,
    pub telemetry: HardwareTelemetry,
    pub telemetry_snapshot: TelemetrySnapshot,
    pub(crate) recommendation_data: recommendations::RecommendationData,
    pub hallucination_packs: Vec<HallucinationFilterPack>,
    pub overlay_toolbar: Vec<OverlayToolbarItem>,
    /// Session-only highlights for buttons without an underlying app setting.
    pub(crate) toolbar_pressed: HashSet<String>,
    pub custom_tasks: Vec<CustomTask>,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub capture_handle: Option<AudioCaptureHandle>,
    pub monitor_handle: Option<AudioCaptureHandle>,
    device_cancel: CancellationToken,
    device_task: Option<tokio::task::JoinHandle<()>>,
    pub(crate) dictation: crate::dictation::Dictation,
    pub is_recording: bool,
    pub is_warming_model: bool,
    pub(crate) capture_settings: tokio::sync::watch::Sender<()>,
    pub is_paused: bool,
    pub is_monitoring: bool,
    pub dirty_save_at: Option<std::time::Instant>,
    pub live_transcript: Transcript,
    predictions: [predictions::Lane; 2],
    pub live_partial_text: Option<String>,
    pub live_partial_translated: Option<String>,
    // Keep previews display-only until their corresponding final translations arrive.
    pub(crate) pending_previews: [Option<(uuid::Uuid, String)>; 2],
    pub live_translating: bool,
    pub meter_source_override: Option<(st_core::AudioCaptureMode, String)>,
    pub auto_pip_shown: bool,
    pub auto_pip_dismissed_this_hide: bool,
    pub live_stage: Option<String>,
    pub live_queue_depth: usize,
    pub live_last_inference_ms: Option<u64>,
    pub diarizer_reset_gen: Arc<AtomicU64>,
    pub editing_speaker_id: Option<String>,
    pub last_s2s_spoken: Option<String>,
    pub last_s2s_status: String,
    pub voice_preview_running: bool,
    pub voice_preview: VoicePreviewPlayer,
    pub(crate) local_voice_info: LocalVoiceInfo,
    pub tts_preview_lang: String,
    pub force_tts_preview_preset_sync: bool,
    pub system_tts_voices: Vec<String>,
    pub history: Vec<HistoryRecord>,
    pub history_sessions: Vec<HistorySession>,
    pub active_history_session_id: Option<String>,
    pub expanded_history_session_ids: HashSet<String>,
    pub selected_history_session_id: Option<String>,
    pub history_source_filter: String,
    pub history_modal_session_id: Option<String>,
    pub selected_history_id: Option<i64>,
    pub media_projects: Vec<MediaProject>,
    pub media_hub_tab: MediaHubTab,
    pub media_hub_filter: MediaHubFilter,
    pub media_hub_sort: MediaHubSort,
    pub media_hub_grid: bool,
    pub media_hub_page: usize,
    pub active_editor_project_id: Option<String>,
    pub edit_hub_project: Option<String>,
    pub reprocess_project: Option<String>,
    pub reexport_project: Option<String>,
    pub imports: std::collections::VecDeque<(PathBuf, bool)>,
    pub batch_output: Option<PathBuf>,
    pub(crate) batch_log: crate::pages::batch::BatchLog,
    pub batch_queue: Vec<BatchQueueItem>,
    pub batch_running: bool,
    pub batch_cancel: Option<CancellationToken>,
    pub editor: EditorState,
    pub active_downloads: BTreeMap<String, DownloadProgress>,
    pub download_cancels: BTreeMap<String, CancellationToken>,
    pub logs: VecDeque<LogEntry>,
    pub log_level_filter: String,
    pub log_auto_scroll: bool,
    pub log_wrap_text: bool,
    pub notice: Option<BannerNotice>,
    pub subtitle_broadcast: broadcast::Sender<String>,
    // Tracked single-instance window handles (strict window counts + Tools page)
    pub main_window_handle: Option<AnyWindowHandle>,
    pub main_win_bounds: (f32, f32, f32, f32),
    pub main_win_always_on_top: bool,
    pub quitting: bool,
    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) startup_pending: bool,
    pub combined_overlay_win: Option<AnyWindowHandle>,
    pub source_overlay_win: Option<AnyWindowHandle>,
    pub translated_overlay_win: Option<AnyWindowHandle>,
    pub combined_toolbar_win: Option<AnyWindowHandle>,
    pub source_toolbar_win: Option<AnyWindowHandle>,
    pub translated_toolbar_win: Option<AnyWindowHandle>,
    pub overlay_ctx_win: Option<AnyWindowHandle>,
    pub overlay_win_bounds: (f32, f32, f32, f32),
    pub overlay_sub_hovered: bool,
    pub overlay_tb_hovered: bool,
    pub overlay_last_hover_at: Option<std::time::Instant>,
    pub editor_win: Option<AnyWindowHandle>,
    pub reprocess_win: Option<AnyWindowHandle>,
    pub history_session_win: Option<AnyWindowHandle>,
    pub(crate) opening_capture_review: bool,
    pub capture_review_win: Option<AnyWindowHandle>,
    pub quick_control_win: Option<AnyWindowHandle>,
    pub changelog_win: Option<AnyWindowHandle>,
    pub lang_picker_win: Option<AnyWindowHandle>,
    pub lang_picker_target: Option<crate::pages::lang_override_ui::LangTarget>,
    pub onboarding_win: Option<AnyWindowHandle>,
    pub dropdown_popup_win: Option<AnyWindowHandle>,
    pub task_editor_win: Option<AnyWindowHandle>,
    pub toolbar_editor_win: Option<AnyWindowHandle>,
    pub repo_activity_win: Option<AnyWindowHandle>,
    pub hotkey_editor_win: Option<AnyWindowHandle>,
    pub custom_tasks_win: Option<AnyWindowHandle>,
    // Table pagination cursors (every table is paginated!)
    pub filter_profiles_tab: bool,
    pub hal_page: usize,
    pub key_override_page: usize,
    pub model_lang_page: usize,
    pub models_table_page: usize,
    pub model_list_scope: ModelListScope,
    pub model_lang_filter: String,
    pub tts_models_table_page: usize,
    pub tts_model_list_scope: ModelListScope,
    pub tts_model_lang_filter: String,
    pub tts_model_lang_page: usize,
    pub web_tl_page: usize,
    pub history_page: usize,
    pub audio_dev_page: usize,
    pub hotkeys_page: usize,
    /// Active `(column_index, ascending)` sort state per table ID.
    pub table_sorts: BTreeMap<&'static str, (usize, bool)>,
    /// Modal displaying all supported languages for a clicked model or translator row.
    pub model_langs_modal: Option<ModelLanguagesModal>,
    pub ipc_debug: st_ipc::SharedIpcDebug,
    pub overlay_preview_yt_override: Option<bool>,
    pub pending_confirm: Option<PendingConfirm>,
    pub selected_hotkey_id: Option<String>,
    /// Confirmation modal on Global Hotkeys page: `Some((hotkey_id, is_remove))` (`false` = duplicate).
    pub hotkey_confirm_dialog: Option<(String, bool)>,
    /// Currently recording a keyboard shortcut inline for this hotkey row ID.
    pub recording_hotkey_id: Option<String>,
    // Settings & modal state
    pub settings_section: SettingsSection,
    pub settings_overlay_tab: OverlayStyleKey,
    pub settings_asr_tab: AsrBackendTab,
    pub settings_tl_tab: TranslatorTab,
    pub settings_tts_tab: st_core::TtsBackendTab,
    pub settings_selected_asr_profile_id: String,
    pub settings_selected_tl_profile_id: String,
    pub settings_selected_tts_profile_id: String,
    pub expanded_runtime_packs: std::collections::BTreeSet<String>,
    pub selected_runtime_cards: BTreeMap<String, String>,
    pub pending_max_rows_input_sync: Option<usize>,
    pub pending_max_words_input_sync: Option<usize>,
    pub pending_tl_test_sample_sync: Option<String>,
    pub pending_tts_profile_inputs_reload: bool,
    pub tl_lang_override_target: String,
    pub settings_web_provider: String,
    pub web_probe_status: String,
    pub tl_test_engine: String,
    pub tl_test_from: String,
    pub tl_test_to: String,
    pub tl_test_output: String,
    pub tl_test_latency_ms: Option<u128>,
    pub key_override_asr_tab: AsrBackendTab,
    pub key_override_asr_model_id: String,
    pub key_override_provider: String,
    pub key_override_show_incompat: bool,
    pub key_override_editing_code: Option<String>,
    pub cloud_asr_testing: bool,
    pub cloud_asr_test_status: String,
    pub selected_hallucination_pack_id: String,
    pub hal_lang_filter: String,
    pub editing_toolbar_item_id: Option<String>,
    pub editing_toolbar_modal_tab: u8,
    pub selected_custom_task_id: Option<String>,
    pub model_template: String,
    pub custom_model_modal_open: bool,
    pub custom_model_target_tts: Option<st_core::TtsBackendTab>,
    pub editing_custom_model_id: Option<String>,
    pub custom_model_fetch_status: String,
    /// Session-only runtime overrides for VAD / Word Alignment / Diarization (never persisted).
    pub runtime_asr_overrides: RuntimeAsrOverrides,
    pub support_dialog_open: bool,
    pub updater: UpdaterState,
    pub open_dropdown: Option<OpenDropdown>,
    pub deepl_quota_status: String,
    pub deepl_quota_fraction: f32,
}

impl AppState {
    // Only close windows opened automatically. A manual dismissal lasts until
    // the main window returns or the current recording ends.
    pub fn auto_pip_action(&mut self, hidden: bool) -> Option<bool> {
        let eligible =
            hidden && self.is_recording && self.config.auto_pip_quick_control && !self.quitting;
        if !eligible {
            self.auto_pip_dismissed_this_hide = false;
            if std::mem::take(&mut self.auto_pip_shown) && self.quick_control_win.is_some() {
                return Some(false);
            }
        } else if !self.auto_pip_dismissed_this_hide
            && self.quick_control_win.is_none()
            && !self.auto_pip_shown
        {
            self.auto_pip_shown = true;
            return Some(true);
        }
        None
    }

    pub fn init(tokio_rt: tokio::runtime::Handle) -> Arc<Mutex<Self>> {
        Self::init_in_dir(tokio_rt, None)
    }

    /// Initialize isolated application state rooted in `base_dir_override` (used by headless UI & integration tests
    /// so tests never touch the user's live config, SQLite database, or models directory).
    pub fn init_in_dir(
        tokio_rt: tokio::runtime::Handle,
        base_dir_override: Option<PathBuf>,
    ) -> Arc<Mutex<Self>> {
        let initial_paths = match &base_dir_override {
            Some(dir) => AppPaths::resolve_from_base(dir.clone(), None, None),
            None => AppPaths::resolve(None, None),
        };
        let _ = initial_paths.ensure_dirs();
        let db = AppDatabase::open(&initial_paths.db_file()).ok();

        let mut config = db
            .as_ref()
            .and_then(|d| d.load_config().ok().flatten())
            .unwrap_or_else(|| AppConfig::load_or_create(&initial_paths.config_file()));
        let paths = match &base_dir_override {
            Some(dir) => AppPaths::resolve_from_base(dir.clone(), None, None),
            None => config.paths(),
        };
        let _ = paths.ensure_dirs();

        let profiles = ProfileStore::load_or_create(&paths.profiles_file());
        let registry = ModelRegistry::load(paths.user_models_file(), paths.models_dir.clone());
        let lang_cache = LanguageCache::load_or_default(&paths.cache_dir.join("languages.json"));
        let kyutai = st_models::kyutai::Availability::inspect(&paths.runtimes_dir);
        let rust_runtimes =
            Self::find_rust_runtimes(&paths.runtimes_dir, config.runtime_resolution_mode);
        let runtime_packs = inspect_runtime_packs_full(
            &paths.runtimes_dir,
            config.runtime_resolution_mode,
            st_asr::WHISPER_CPP_ENABLED,
            st_asr::ONNX_ENABLED,
        );

        let hallucination_packs = db
            .as_ref()
            .and_then(|d| d.load_or_seed_hallucination_packs().ok())
            .unwrap_or_else(HallucinationFilterPack::default_packs);
        let overlay_toolbar = db
            .as_ref()
            .and_then(|d| d.load_or_seed_overlay_toolbar().ok())
            .unwrap_or_else(OverlayToolbarItem::default_toolbar);
        let custom_tasks = db
            .as_ref()
            .and_then(|d| d.load_or_seed_custom_tasks().ok())
            .unwrap_or_else(CustomTask::default_tasks);
        let history: Vec<HistoryRecord> = db
            .as_ref()
            .and_then(|d| d.list_history(1000).ok())
            .unwrap_or_default()
            .into_iter()
            .map(HistoryRecord::from)
            .collect();
        let history_sessions = db
            .as_ref()
            .and_then(|d| d.list_history_sessions(250).ok())
            .unwrap_or_default();
        let media_projects = db
            .as_ref()
            .and_then(|d| d.list_media_projects().ok())
            .unwrap_or_default();

        let mut worker_manager = WorkerManager::new();
        let perf_snapshot = worker_manager.sample_now(&config.performance);
        let mut telemetry = HardwareTelemetry::new();
        let telemetry_snapshot = telemetry.snapshot();
        // Isolated states (headless tests) do not enumerate the user's devices.
        let audio_devices = if base_dir_override.is_some() {
            Vec::new()
        } else {
            list_audio_devices()
        };
        let (subtitle_broadcast, _) = broadcast::channel(64);
        let (ui_tx, ui_rx) = mpsc::unbounded_channel();

        let sel_asr = profiles.active_asr_profile_id.clone();
        let sel_tl = profiles.active_translator_profile_id.clone();
        let sel_tts = profiles.active_tts_profile_id.clone();
        let init_tts_tab = profiles.active_tts().map(|p| p.engine).unwrap_or_else(|| {
            st_core::TtsBackendTab::from_engine_id(&config.tts_studio.active_engine)
        });
        if config.tts_studio.active_engine == "edge" {
            config.tts_studio.active_engine = "system".into();
        }
        let sel_pack = hallucination_packs
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "base-filter".into());
        let sel_task = custom_tasks.first().map(|t| t.id.clone());

        let mut logs = VecDeque::with_capacity(400);
        logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: "INFO".into(),
            target: "st_app::init".into(),
            message: format!(
                "Speech Translate v{} ready · DB: {} · {}",
                crate::VERSION,
                if db.is_some() {
                    "SQLite OK"
                } else {
                    "JSON fallback"
                },
                telemetry_snapshot.status_pill_text()
            ),
        });

        let mut state = Self {
            tokio_rt,
            ui_tx,
            ui_rx: Some(ui_rx),
            paths,
            db,
            config,
            profiles,
            registry,
            catalog_status: BTreeMap::new(),
            catalog_loading: Default::default(),
            lang_cache,
            language_refresh: false,
            kyutai,
            rust_runtimes,
            runtime_packs,
            runtime_versions: BTreeMap::new(),
            nmt_files: None,
            nmt_scan: 0,
            nmt_page: 0,
            nmt_installed_only: false,
            nmt_language: String::new(),
            argos_installed_only: false,
            argos_group: true,
            argos_page: 0,
            argos_selected: Default::default(),
            argos_collapsed: Default::default(),
            argos_catalog: Default::default(),
            argos_releases: Default::default(),
            argos_checking: false,
            argos_loaded: None,
            argos_pair: String::new(),
            runtime_installs: BTreeMap::new(),
            runtime_cancels: BTreeMap::new(),
            runtime_logs: VecDeque::with_capacity(120),
            setup_log_revision: 0,
            app_log_revision: 0,
            runtime_log_autoscroll: true,
            backup_ui: Default::default(),
            worker_manager,
            perf_snapshot,
            telemetry,
            telemetry_snapshot,
            recommendation_data: Default::default(),
            hallucination_packs,
            overlay_toolbar,
            toolbar_pressed: HashSet::new(),
            custom_tasks,
            audio_devices,
            capture_handle: None,
            monitor_handle: None,
            device_cancel: CancellationToken::new(),
            device_task: None,
            dictation: Default::default(),
            is_recording: false,
            is_warming_model: false,
            capture_settings: tokio::sync::watch::channel(()).0,
            is_paused: false,
            is_monitoring: false,
            dirty_save_at: None,
            live_transcript: Transcript::new("Live Session", "auto"),
            predictions: Default::default(),
            live_partial_text: None,
            live_partial_translated: None,
            pending_previews: Default::default(),
            live_translating: false,
            meter_source_override: None,
            auto_pip_shown: false,
            auto_pip_dismissed_this_hide: false,
            live_stage: None,
            live_queue_depth: 0,
            live_last_inference_ms: None,
            diarizer_reset_gen: Arc::new(AtomicU64::new(0)),
            editing_speaker_id: None,
            last_s2s_spoken: None,
            last_s2s_status: "Idle".into(),
            voice_preview_running: false,
            voice_preview: VoicePreviewPlayer::default(),
            local_voice_info: LocalVoiceInfo::default(),
            tts_preview_lang: "auto".into(),
            force_tts_preview_preset_sync: false,
            system_tts_voices: vec!["OS Default Speech Voice".into()],
            history,
            history_sessions,
            active_history_session_id: None,
            expanded_history_session_ids: HashSet::new(),
            selected_history_session_id: None,
            history_source_filter: "all".into(),
            history_modal_session_id: None,
            selected_history_id: None,
            media_projects,
            media_hub_tab: MediaHubTab::LibraryHub,
            media_hub_filter: MediaHubFilter::All,
            media_hub_sort: MediaHubSort::LastOpened,
            media_hub_grid: true,
            media_hub_page: 0,
            active_editor_project_id: None,
            edit_hub_project: None,
            reprocess_project: None,
            reexport_project: None,
            imports: Default::default(),
            batch_output: None,
            batch_log: Default::default(),
            batch_queue: Vec::new(),
            batch_running: false,
            batch_cancel: None,
            editor: EditorState::default(),
            active_downloads: BTreeMap::new(),
            download_cancels: BTreeMap::new(),
            logs,
            log_level_filter: "DEBUG".into(),
            log_auto_scroll: true,
            log_wrap_text: true,
            notice: None,
            subtitle_broadcast,
            main_window_handle: None,
            main_win_bounds: (160.0, 120.0, 1240.0, 760.0),
            main_win_always_on_top: false,
            quitting: false,
            #[cfg(any(windows, target_os = "linux"))]
            startup_pending: false,
            combined_overlay_win: None,
            source_overlay_win: None,
            translated_overlay_win: None,
            combined_toolbar_win: None,
            source_toolbar_win: None,
            translated_toolbar_win: None,
            overlay_ctx_win: None,
            overlay_win_bounds: (300.0, 560.0, 840.0, 180.0),
            overlay_sub_hovered: false,
            overlay_tb_hovered: false,
            overlay_last_hover_at: None,
            editor_win: None,
            reprocess_win: None,
            history_session_win: None,
            opening_capture_review: false,
            capture_review_win: None,
            quick_control_win: None,
            changelog_win: None,
            lang_picker_win: None,
            lang_picker_target: None,
            onboarding_win: None,
            dropdown_popup_win: None,
            task_editor_win: None,
            toolbar_editor_win: None,
            repo_activity_win: None,
            hotkey_editor_win: None,
            custom_tasks_win: None,
            filter_profiles_tab: false,
            hal_page: 0,
            key_override_page: 0,
            model_lang_page: 0,
            models_table_page: 0,
            model_list_scope: ModelListScope::Recommended,
            model_lang_filter: "all".into(),
            tts_models_table_page: 0,
            tts_model_list_scope: ModelListScope::Recommended,
            tts_model_lang_filter: "all".into(),
            tts_model_lang_page: 0,
            web_tl_page: 0,
            history_page: 0,
            audio_dev_page: 0,
            hotkeys_page: 0,
            table_sorts: BTreeMap::new(),
            model_langs_modal: None,
            ipc_debug: st_ipc::new_ipc_debug(),
            overlay_preview_yt_override: None,
            pending_confirm: None,
            selected_hotkey_id: None,
            hotkey_confirm_dialog: None,
            recording_hotkey_id: None,
            settings_section: SettingsSection::General,
            settings_overlay_tab: OverlayStyleKey::Combined,
            settings_asr_tab: AsrBackendTab::WhisperCpp,
            settings_tl_tab: TranslatorTab::WebTranslators,
            settings_tts_tab: init_tts_tab,
            settings_selected_asr_profile_id: sel_asr,
            settings_selected_tl_profile_id: sel_tl,
            settings_selected_tts_profile_id: sel_tts,
            expanded_runtime_packs: std::collections::BTreeSet::new(),
            selected_runtime_cards: BTreeMap::new(),
            pending_max_rows_input_sync: None,
            pending_max_words_input_sync: None,
            pending_tl_test_sample_sync: None,
            pending_tts_profile_inputs_reload: false,
            tl_lang_override_target: "web:google".into(),
            settings_web_provider: "google".into(),
            web_probe_status: String::new(),
            tl_test_engine: "web:google".into(),
            tl_test_from: "en".into(),
            tl_test_to: "ja".into(),
            tl_test_output: String::new(),
            tl_test_latency_ms: None,
            key_override_asr_tab: AsrBackendTab::WhisperCpp,
            key_override_asr_model_id: String::new(),
            key_override_provider: "web:google".into(),
            key_override_show_incompat: true,
            key_override_editing_code: None,
            cloud_asr_testing: false,
            cloud_asr_test_status: String::new(),
            selected_hallucination_pack_id: sel_pack,
            hal_lang_filter: "all".into(),
            editing_toolbar_item_id: None,
            editing_toolbar_modal_tab: 0,
            selected_custom_task_id: sel_task,
            model_template: String::new(),
            custom_model_modal_open: false,
            custom_model_target_tts: None,
            editing_custom_model_id: None,
            custom_model_fetch_status: String::new(),
            runtime_asr_overrides: RuntimeAsrOverrides::default(),
            support_dialog_open: false,
            updater: UpdaterState::default(),
            open_dropdown: None,
            deepl_quota_status: "Not checked yet".into(),
            deepl_quota_fraction: 0.0,
        };
        state.ensure_source_language();
        Arc::new(Mutex::new(state))
    }

    pub fn notify_ui(&self) {
        let _ = self.ui_tx.send(UiEvent::Refresh);
    }
}
