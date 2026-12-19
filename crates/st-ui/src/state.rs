use chrono::Local;
use gpui::AnyWindowHandle;
use parking_lot::Mutex;
use st_audio::{AudioCaptureHandle, AudioDeviceInfo, AudioPlayer, list_audio_devices, play_sound_cue};
use st_core::{
    AppConfig, AppDatabase, AppPaths, AsrBackendTab, CustomTask, HallucinationFilter,
    HallucinationFilterPack, HistoryEntry, LanguageCache, OverlayToolbarItem, ProfileStore,
    Transcript, TranslatorTab,
};
use st_models::{
    DownloadProgress, HardwareTelemetry, ModelRegistry, PerformanceSnapshot,
    RuntimeInstallProgress, RuntimePackInfo, TelemetrySnapshot, WorkerManager,
    inspect_runtime_packs_full,
};
use st_translate::FREE_WEB_PROVIDERS;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

/// Top-level pages in the collapsible left rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavPage {
    Transcribe,
    Tools,
    BatchFiles,
    SpeechToSpeech,
    History,
    Log,
    About,
    Settings,
}

impl NavPage {
    /// Slot index for the top 6 main pages so the sliding cyan nav indicator glides smoothly.
    pub fn top_slot_index(self) -> Option<usize> {
        match self {
            Self::Transcribe => Some(0),
            Self::Tools => Some(1),
            Self::BatchFiles => Some(2),
            Self::SpeechToSpeech => Some(3),
            Self::History => Some(4),
            Self::Log => Some(5),
            Self::About | Self::Settings => None,
        }
    }
}

/// Nested collapsible sidebar inside Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Appearance,
    Animations,
    Sound,
    AudioVad,
    SpeechAsr,
    KeyOverrides,
    HallucinationFilters,
    Translation,
    TtsS2s,
    Proxy,
    Hotkeys,
    Overlays,
    OverlayToolbar,
    IpcBridge,
    Performance,
    Storage,
    HardwareDebug,
}

/// Active open floating searchable dropdown popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenDropdown {
    MainAsrProfile,
    MainTranslatorProfile,
    SourceLanguage,
    TargetLanguage,
    SettingsAsrProfile,
    SettingsAsrModel,
    SettingsTlProfile,
    SettingsWebProvider,
    SettingsTtsProfile,
    LogLevel,
    TranslatorTestFrom,
    TranslatorTestTo,
    TranslatorTestEngine,
    ProxyCollection,
    KeyOverrideProvider,
    TtsVoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoSeverity {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct BannerNotice {
    pub severity: InfoSeverity,
    pub message: String,
    pub created_at: std::time::Instant,
}

impl BannerNotice {
    pub fn is_expired(&self) -> bool {
        let ttl_secs = match self.severity {
            InfoSeverity::Error => 6.0,
            InfoSeverity::Warning => 5.0,
            InfoSeverity::Info | InfoSeverity::Success => 4.0,
        };
        self.created_at.elapsed().as_secs_f32() >= ttl_secs
    }
}

/// Runtime-only session overrides for per-profile ASR pipeline toggles.
/// Stored strictly in memory (never written to SQLite, `config.json`, or `profiles.json`).
#[derive(Debug, Clone, Default)]
pub struct RuntimeAsrOverrides {
    pub enable_vad: Option<bool>,
    pub enable_forced_alignment: Option<bool>,
    pub enable_diarization: Option<bool>,
}

impl RuntimeAsrOverrides {
    pub fn has_any(&self) -> bool {
        self.enable_vad.is_some()
            || self.enable_forced_alignment.is_some()
            || self.enable_diarization.is_some()
    }

    pub fn clear(&mut self) {
        self.enable_vad = None;
        self.enable_forced_alignment = None;
        self.enable_diarization = None;
    }
}

#[derive(Debug, Clone)]
pub struct BatchQueueItem {
    pub path: String,
    pub status: String,
    pub segments_count: usize,
    pub transcript: Option<Transcript>,
    pub waveform_peaks: Vec<f32>,
    pub pcm_16khz: Option<Arc<Vec<f32>>>,
    pub sample_rate: u32,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub struct HistoryRecord {
    pub id: i64,
    pub from_lang: String,
    pub to_lang: String,
    pub asr_engine: String,
    pub translator: String,
    pub query: String,
    pub result: String,
}

impl From<HistoryEntry> for HistoryRecord {
    fn from(e: HistoryEntry) -> Self {
        Self {
            id: e.id,
            from_lang: e.from_lang,
            to_lang: e.to_lang,
            asr_engine: e.asr_engine,
            translator: e.translator,
            query: e.query,
            result: e.result,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub target: String,
    pub message: String,
}

/// In-app GitHub Release Updater state (progress displayed in About page & Update dialog).
#[derive(Debug, Clone)]
pub struct UpdaterState {
    pub checking: bool,
    pub status_text: String,
    pub latest_version: Option<String>,
    pub release_notes: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub update_available: bool,
    pub dialog_open: bool,
    pub downloading: bool,
    pub completed: bool,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub elapsed_secs: u64,
    pub eta_secs: Option<u64>,
}

impl Default for UpdaterState {
    fn default() -> Self {
        Self {
            checking: false,
            status_text: "Update status: not checked yet".into(),
            latest_version: None,
            release_notes: String::new(),
            release_url: "https://github.com/Dadangdut33/Speech-Translate/releases".into(),
            download_url: None,
            update_available: false,
            dialog_open: false,
            downloading: false,
            completed: false,
            bytes_done: 0,
            bytes_total: None,
            elapsed_secs: 0,
            eta_secs: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    Refresh,
    RecordStart,
    RecordStop,
    RecordToggle,
    ToggleOverlay,
    OpenSubtitleEditor,
    OpenSettingsSection(SettingsSection),
    RunCustomTask(String),
    ShowMainWindow,
    ToggleMainWindow,
    QuitApp,
}

pub struct EditorState {
    pub transcript: Transcript,
    pub media_filename: Option<String>,
    pub waveform_peaks: Vec<f32>,
    pub duration_ms: u64,
    pub playhead_ms: u64,
    pub selected_index: Option<usize>,
    pub undo_stack: Vec<Transcript>,
    pub redo_stack: Vec<Transcript>,
    pub player: AudioPlayer,
    pub audio_loaded: bool,
    pub timeline_zoom: f32,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            transcript: Transcript::new("Untitled Subtitle Project", "auto"),
            media_filename: None,
            waveform_peaks: Vec::new(),
            duration_ms: 0,
            playhead_ms: 0,
            selected_index: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            player: AudioPlayer::new(),
            audio_loaded: false,
            timeline_zoom: 1.0,
        }
    }
}

impl EditorState {
    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.transcript.clone());
        if self.undo_stack.len() > 50 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.transcript.clone());
            self.transcript = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.transcript.clone());
            self.transcript = next;
            true
        } else {
            false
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
    pub lang_cache: LanguageCache,
    pub runtime_packs: Vec<RuntimePackInfo>,
    pub runtime_installs: BTreeMap<String, RuntimeInstallProgress>,
    pub runtime_cancels: BTreeMap<String, CancellationToken>,
    pub runtime_logs: VecDeque<String>,
    pub runtime_console_open: bool,
    pub runtime_log_autoscroll: bool,
    pub worker_manager: WorkerManager,
    pub perf_snapshot: PerformanceSnapshot,
    pub telemetry: HardwareTelemetry,
    pub telemetry_snapshot: TelemetrySnapshot,
    pub hallucination_filter: HallucinationFilter,
    pub hallucination_packs: Vec<HallucinationFilterPack>,
    pub overlay_toolbar: Vec<OverlayToolbarItem>,
    pub custom_tasks: Vec<CustomTask>,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub capture_handle: Option<AudioCaptureHandle>,
    pub recording_cancel: Option<CancellationToken>,
    pub is_recording: bool,
    pub live_transcript: Transcript,
    pub history: Vec<HistoryRecord>,
    pub selected_history_id: Option<i64>,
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
    pub dropdown_popup_win: Option<AnyWindowHandle>,
    pub task_editor_win: Option<AnyWindowHandle>,
    pub toolbar_editor_win: Option<AnyWindowHandle>,
    pub repo_activity_win: Option<AnyWindowHandle>,
    pub hotkey_editor_win: Option<AnyWindowHandle>,
    pub custom_tasks_win: Option<AnyWindowHandle>,
    // Table pagination cursors (every table is paginated!)
    pub hal_page: usize,
    pub key_override_page: usize,
    pub model_lang_page: usize,
    pub models_table_page: usize,
    pub web_tl_page: usize,
    pub history_page: usize,
    pub audio_dev_page: usize,
    pub hotkeys_page: usize,
    pub selected_hotkey_id: Option<String>,
    /// Confirmation modal on Global Hotkeys page: `Some((hotkey_id, is_remove))` (`false` = duplicate).
    pub hotkey_confirm_dialog: Option<(String, bool)>,
    /// Currently recording a keyboard shortcut inline for this hotkey row ID.
    pub recording_hotkey_id: Option<String>,
    // Settings & modal state
    pub settings_section: SettingsSection,
    pub settings_asr_tab: AsrBackendTab,
    pub settings_tl_tab: TranslatorTab,
    pub settings_selected_asr_profile_id: String,
    pub settings_selected_tl_profile_id: String,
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
    pub custom_model_modal_open: bool,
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

        let config = db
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
            .and_then(|d| d.list_history(200).ok())
            .unwrap_or_default()
            .into_iter()
            .map(HistoryRecord::from)
            .collect();

        let mut worker_manager = WorkerManager::new();
        let perf_snapshot = worker_manager.sample_now(&config.performance);
        let mut telemetry = HardwareTelemetry::new();
        let telemetry_snapshot = telemetry.snapshot();
        let audio_devices = list_audio_devices();
        let (subtitle_broadcast, _) = broadcast::channel(64);
        let (ui_tx, ui_rx) = mpsc::unbounded_channel();

        let sel_asr = profiles.active_asr_profile_id.clone();
        let sel_tl = profiles.active_translator_profile_id.clone();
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
                "Speech Translate v2.0.0 ready · Base: {} · DB: {} · {}",
                paths.base_dir.display(),
                if db.is_some() { "SQLite OK" } else { "JSON fallback" },
                telemetry_snapshot.status_pill_text()
            ),
        });

        Arc::new(Mutex::new(Self {
            tokio_rt,
            ui_tx,
            ui_rx: Some(ui_rx),
            paths,
            db,
            config,
            profiles,
            registry,
            lang_cache,
            runtime_packs,
            runtime_installs: BTreeMap::new(),
            runtime_cancels: BTreeMap::new(),
            runtime_logs: VecDeque::with_capacity(120),
            runtime_console_open: false,
            runtime_log_autoscroll: true,
            worker_manager,
            perf_snapshot,
            telemetry,
            telemetry_snapshot,
            hallucination_filter: HallucinationFilter::default_builtin(),
            hallucination_packs,
            overlay_toolbar,
            custom_tasks,
            audio_devices,
            capture_handle: None,
            recording_cancel: None,
            is_recording: false,
            live_transcript: Transcript::new("Live Session", "auto"),
            history,
            selected_history_id: None,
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
            dropdown_popup_win: None,
            task_editor_win: None,
            toolbar_editor_win: None,
            repo_activity_win: None,
            hotkey_editor_win: None,
            custom_tasks_win: None,
            hal_page: 0,
            key_override_page: 0,
            model_lang_page: 0,
            models_table_page: 0,
            web_tl_page: 0,
            history_page: 0,
            audio_dev_page: 0,
            hotkeys_page: 0,
            selected_hotkey_id: None,
            hotkey_confirm_dialog: None,
            recording_hotkey_id: None,
            settings_section: SettingsSection::SpeechAsr,
            settings_asr_tab: AsrBackendTab::WhisperCpp,
            settings_tl_tab: TranslatorTab::WebTranslators,
            settings_selected_asr_profile_id: sel_asr,
            settings_selected_tl_profile_id: sel_tl,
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
            custom_model_modal_open: false,
            editing_custom_model_id: None,
            custom_model_fetch_status: String::new(),
            runtime_asr_overrides: RuntimeAsrOverrides::default(),
            support_dialog_open: false,
            updater: UpdaterState::default(),
            open_dropdown: None,
            deepl_quota_status: "Not checked yet".into(),
            deepl_quota_fraction: 0.0,
        }))
    }

    pub fn notify_ui(&self) {
        let _ = self.ui_tx.send(UiEvent::Refresh);
    }

    /// Returns the real source languages supported by the currently active ASR engine/model.
    pub fn source_languages_for_active_asr(&self) -> Vec<st_core::LanguageEntry> {
        let asr = self.profiles.active_asr();
        if let Some(item) = self.registry.get(&asr.model_id) {
            st_core::languages_for_asr_model(&item.spec, &self.lang_cache)
        } else {
            self.lang_cache.for_provider("whisper").to_vec()
        }
    }

    /// Returns the real target languages supported by the currently active Translator method.
    pub fn target_languages_for_active_translator(&self) -> Vec<st_core::LanguageEntry> {
        let (kind, _) = self.resolve_translator_by_id(&self.profiles.active_translator_profile_id);
        st_core::languages_for_translator(&kind, &self.lang_cache)
            .into_iter()
            .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
            .collect()
    }

    /// Returns the real languages supported by any specific translator id (`"web:deepl"`, profile id, etc.).
    pub fn languages_for_translator_id(&self, id: &str) -> Vec<st_core::LanguageEntry> {
        let (kind, _) = self.resolve_translator_by_id(id);
        st_core::languages_for_translator(&kind, &self.lang_cache)
    }

    pub fn play_sound(&self, action_id: &str) {
        if !self.config.sound.enabled {
            return;
        }
        if let Some(act) = self.config.sound.actions.iter().find(|a| a.id == action_id) {
            if act.enabled {
                play_sound_cue(&act.sound_id, &act.custom_path, self.config.sound.volume);
            }
        }
    }

    pub fn any_toolbar_open(&self) -> bool {
        self.combined_toolbar_win.is_some()
            || self.source_toolbar_win.is_some()
            || self.translated_toolbar_win.is_some()
    }

    pub fn language_display(&self, code: &str) -> String {
        let name = self
            .lang_cache
            .for_provider("default")
            .iter()
            .find(|l| l.code.eq_ignore_ascii_case(code))
            .map(|l| l.name.clone())
            .unwrap_or_else(|| code.to_uppercase());
        if self.config.show_language_codes {
            format!("[{}] {}", code.to_uppercase(), name)
        } else {
            name
        }
    }

    pub fn language_compact_display(&self, code: &str) -> String {
        if self.config.show_language_codes {
            code.to_uppercase()
        } else {
            self.lang_cache
                .for_provider("default")
                .iter()
                .find(|l| l.code.eq_ignore_ascii_case(code))
                .map(|l| l.name.clone())
                .unwrap_or_else(|| code.to_uppercase())
        }
    }

    /// Returns `(current_label, options)` for either Microphone or System Loopback audio device selectors.
    pub fn audio_device_dropdown(
        &self,
        mode: st_core::AudioCaptureMode,
    ) -> (String, Vec<crate::dropdown_window::DropdownOption>) {
        use crate::dropdown_window::DropdownOption;
        use st_audio::AudioDeviceKind;

        let (kind, selected, default_label, icon) = match mode {
            st_core::AudioCaptureMode::Microphone => (
                AudioDeviceKind::Microphone,
                self.config.audio.preferred_mic_device.as_deref(),
                "Default Microphone",
                "mic",
            ),
            st_core::AudioCaptureMode::SystemLoopback => (
                AudioDeviceKind::SystemLoopback,
                self.config.audio.preferred_loopback_device.as_deref(),
                "Default System Audio",
                "speaker",
            ),
        };
        let mut opts = vec![DropdownOption::with_icon(
            "__default__",
            default_label,
            icon,
            selected.is_none(),
        )];
        for d in self.audio_devices.iter().filter(|d| d.kind == kind) {
            let is_sel = selected == Some(d.name.as_str()) || selected == Some(d.id.as_str());
            let lbl = if d.is_default {
                format!("{} (System Default)", d.name)
            } else {
                d.name.clone()
            };
            opts.push(DropdownOption::with_icon(d.name.clone(), lbl, icon, is_sel));
        }
        let current_label = selected
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| default_label.to_string());
        (current_label, opts)
    }

    pub fn set_preferred_audio_device(&mut self, mode: st_core::AudioCaptureMode, value: &str) {
        let val = if value == "__default__" || value.trim().is_empty() {
            None
        } else {
            Some(value.to_string())
        };
        match mode {
            st_core::AudioCaptureMode::Microphone => {
                self.config.audio.preferred_mic_device = val;
            }
            st_core::AudioCaptureMode::SystemLoopback => {
                self.config.audio.preferred_loopback_device = val;
            }
        }
        self.save_all();
    }

    /// Returns only ASR profiles that are actually usable in the main ComboBox:
    /// local models MUST be downloaded on disk before appearing; cloud API profiles appear when configured.
    pub fn ready_asr_profiles(&self) -> Vec<st_core::AsrEngineProfile> {
        self.profiles
            .asr_profiles
            .iter()
            .filter(|p| {
                if p.backend == AsrBackendTab::CloudOpenAi {
                    p.verified
                        && !p.base_url.trim().is_empty()
                        && !p.remote_model.trim().is_empty()
                } else if let Some(m) = self.registry.get(&p.model_id) {
                    m.state.is_ready()
                } else {
                    false
                }
            })
            .cloned()
            .collect()
    }

    /// Returns ALL 39 built-in Web Translators PLUS all user-configured API/Offline Translator profiles
    /// for the main Translator ComboBox and Settings Translator Tester.
    pub fn translator_combobox_entries(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        // 1. All 39 built-in free web translators (hardcoded engines, no fake profiles)
        for prov in FREE_WEB_PROVIDERS {
            out.push((
                format!("web:{}", prov.id),
                format!("{} (Web)", prov.display_name),
            ));
        }
        // 2. User-configured API / self-hosted / offline profiles (DeepL, OpenRouter, OpenAI, Libre, NMT)
        for p in &self.profiles.translator_profiles {
            if p.tab != TranslatorTab::WebTranslators {
                out.push((p.id.clone(), p.dropdown_label()));
            }
        }
        out
    }

    /// Human label for the currently active translator (handles both `web:<id>` and user profile IDs).
    pub fn active_translator_display(&self) -> String {
        let id = &self.profiles.active_translator_profile_id;
        if let Some(prov_id) = id.strip_prefix("web:") {
            if let Some(p) = FREE_WEB_PROVIDERS.iter().find(|x| x.id == prov_id) {
                return format!("{} (Web)", p.display_name);
            }
        }
        self.profiles.active_translator().dropdown_label()
    }

    /// Resolves the active translator into a `(TranslatorKind, TranslatorProfile)` pair for execution.
    pub fn resolve_translator_by_id(&self, id: &str) -> (st_core::TranslatorKind, st_core::TranslatorProfile) {
        if let Some(prov_id) = id.strip_prefix("web:") {
            let disp = st_translate::provider_display_name(prov_id);
            let prof = st_core::TranslatorProfile {
                id: id.to_string(),
                name: disp,
                tab: TranslatorTab::WebTranslators,
                kind: st_core::TranslatorKind::WebFree {
                    provider: prov_id.to_string(),
                },
                base_url: String::new(),
                api_key: String::new(),
                model: prov_id.to_string(),
                timeout_secs: self.config.translator.web_params.timeout_secs as u32,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            };
            return (prof.kind.clone(), prof);
        }
        if let Some(p) = self.profiles.translator_profiles.iter().find(|x| x.id == id) {
            return (p.kind.clone(), p.clone());
        }
        let p = self.profiles.active_translator().clone();
        (p.kind.clone(), p)
    }

    pub fn push_log(&mut self, level: &str, target: &str, msg: impl Into<String>) {
        let message = msg.into();
        if self.logs.len() >= 400 {
            self.logs.pop_front();
        }
        self.logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: level.to_string(),
            target: target.to_string(),
            message,
        });
    }

    pub fn set_notice(&mut self, severity: InfoSeverity, message: impl Into<String>) {
        let msg = message.into();
        let lvl = match severity {
            InfoSeverity::Info | InfoSeverity::Success => "INFO",
            InfoSeverity::Warning => "WARN",
            InfoSeverity::Error => "ERROR",
        };
        if severity == InfoSeverity::Error {
            self.play_sound("error_alert");
        }
        self.push_log(lvl, "st_ui", msg.clone());
        self.notice = Some(BannerNotice {
            severity,
            message: msg,
            created_at: std::time::Instant::now(),
        });
        self.notify_ui();
    }

    pub fn save_all(&self) {
        let _ = self.config.save(&self.paths.config_file());
        let _ = self.profiles.save(&self.paths.profiles_file());
        let _ = self.registry.save();
        let _ = self.lang_cache.save(&self.paths.cache_dir.join("languages.json"));
        if let Some(db) = &self.db {
            let _ = db.save_config(&self.config);
            let _ = db.save_hallucination_packs(&self.hallucination_packs);
            let _ = db.save_overlay_toolbar(&self.overlay_toolbar);
            let _ = db.save_custom_tasks(&self.custom_tasks);
        }
    }

    pub fn record_history_entry(
        &mut self,
        from_lang: &str,
        to_lang: &str,
        asr_engine: &str,
        translator: &str,
        query: &str,
        result: &str,
    ) {
        let rec = if let Some(db) = &self.db {
            db.insert_history(from_lang, to_lang, asr_engine, translator, query, result)
                .map(HistoryRecord::from)
                .unwrap_or_else(|_| HistoryRecord {
                    id: (self.history.len() + 1) as i64,
                    from_lang: from_lang.into(),
                    to_lang: to_lang.into(),
                    asr_engine: asr_engine.into(),
                    translator: translator.into(),
                    query: query.into(),
                    result: result.into(),
                })
        } else {
            HistoryRecord {
                id: (self.history.len() + 1) as i64,
                from_lang: from_lang.into(),
                to_lang: to_lang.into(),
                asr_engine: asr_engine.into(),
                translator: translator.into(),
                query: query.into(),
                result: result.into(),
            }
        };
        self.history.insert(0, rec);
    }

    pub fn delete_history_entry(&mut self, id: i64) {
        if let Some(db) = &self.db {
            let _ = db.delete_history(id);
        }
        self.history.retain(|h| h.id != id);
        if self.selected_history_id == Some(id) {
            self.selected_history_id = None;
        }
    }

    pub fn clear_all_history(&mut self) {
        if let Some(db) = &self.db {
            let _ = db.clear_history();
        }
        self.history.clear();
        self.selected_history_id = None;
    }

    pub fn relocate_base_dir(&mut self, new_base: PathBuf) -> Result<(), String> {
        let new_paths = AppPaths::set_base_dir(&new_base).map_err(|e| e.to_string())?;
        self.paths = new_paths.clone();
        self.db = AppDatabase::open(&new_paths.db_file()).ok();
        self.registry = ModelRegistry::load(new_paths.user_models_file(), new_paths.models_dir.clone());
        self.refresh_runtime_packs();
        self.save_all();
        self.set_notice(
            InfoSeverity::Success,
            format!("Base data directory switched to {}", new_paths.base_dir.display()),
        );
        Ok(())
    }

    /// Update or reset (`None` -> `"auto"`) an individual managed feature directory under Storage settings.
    pub fn set_dir_override(&mut self, slot: &str, dir: Option<PathBuf>) {
        let val = dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "auto".into());
        match slot {
            "models" => self.config.models_dir = val,
            "exports" => self.config.exports_dir = val,
            "runtimes" => self.config.runtimes_dir = val,
            "hallucinations" => self.config.hallucinations_dir = val,
            "cache" => self.config.cache_dir = val,
            "logs" => self.config.logs_dir = val,
            _ => return,
        }
        self.paths = AppPaths::resolve_from_base_with_overrides(
            self.paths.base_dir.clone(),
            Some(&self.config.models_dir),
            Some(&self.config.exports_dir),
            Some(&self.config.runtimes_dir),
            Some(&self.config.hallucinations_dir),
            Some(&self.config.cache_dir),
            Some(&self.config.logs_dir),
        );
        let _ = self.paths.ensure_dirs();
        if slot == "models" {
            self.registry.set_models_dir(self.paths.models_dir.clone());
        }
        if slot == "runtimes" {
            self.refresh_runtime_packs();
        }
        self.save_all();
    }

    pub fn refresh_runtime_packs(&mut self) {
        self.runtime_packs = inspect_runtime_packs_full(
            &self.paths.runtimes_dir,
            self.config.runtime_resolution_mode,
            st_asr::WHISPER_CPP_ENABLED,
            st_asr::ONNX_ENABLED,
        );
    }

    pub fn set_runtime_resolution_mode(&mut self, mode: st_core::RuntimeResolutionMode) {
        self.config.runtime_resolution_mode = mode;
        self.refresh_runtime_packs();
        self.save_all();
    }

    pub fn push_runtime_log(&mut self, msg: impl Into<String>) {
        if self.runtime_logs.len() >= 120 {
            self.runtime_logs.pop_front();
        }
        let ts = Local::now().format("%H:%M:%S");
        self.runtime_logs.push_back(format!("[{ts}] {}", msg.into()));
    }

    pub fn whisper_runtime_ready(&self) -> bool {
        self.runtime_packs
            .iter()
            .any(|p| p.backend == "whisper" && p.ready)
    }

    pub fn onnx_runtime_ready(&self) -> bool {
        self.runtime_packs
            .iter()
            .any(|p| p.backend == "onnx" && p.ready)
    }

    /// Effective Silero VAD Chunking setting (runtime override wins over saved profile default).
    pub fn effective_vad(&self) -> bool {
        self.runtime_asr_overrides
            .enable_vad
            .unwrap_or_else(|| self.profiles.active_asr().enable_vad)
    }

    /// Effective Word Alignment setting (runtime override wins over saved profile default).
    pub fn effective_word_alignment(&self) -> bool {
        self.runtime_asr_overrides
            .enable_forced_alignment
            .unwrap_or_else(|| self.profiles.active_asr().enable_forced_alignment)
    }

    /// Effective Speaker Diarization setting (runtime override wins over saved profile default).
    pub fn effective_diarization(&self) -> bool {
        self.runtime_asr_overrides
            .enable_diarization
            .unwrap_or_else(|| self.profiles.active_asr().enable_diarization)
    }

    /// Load a completed batch item (audio PCM, waveform peaks, transcript, duration) directly into Subtitle Editor.
    pub fn load_batch_item_into_editor(&mut self, index: usize) -> bool {
        let Some(item) = self.batch_queue.get(index).cloned() else {
            return false;
        };
        let Some(transcript) = item.transcript else {
            return false;
        };
        let out_dev = self.config.audio.preferred_output_device.clone();
        if let Some(pcm) = item.pcm_16khz {
            let _ = self
                .editor
                .player
                .load_pcm(&pcm, item.sample_rate.max(8000), out_dev.as_deref());
            self.editor.audio_loaded = true;
        } else {
            self.editor.audio_loaded = false;
        }
        let max_end = transcript
            .segments
            .iter()
            .map(|s| s.end_ms)
            .max()
            .unwrap_or(0);
        self.editor.push_undo();
        self.editor.waveform_peaks = item.waveform_peaks;
        self.editor.duration_ms = item.duration_ms.max(max_end + 1000).max(1000);
        self.editor.media_filename = PathBuf::from(&item.path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        self.editor.selected_index = if transcript.segments.is_empty() {
            None
        } else {
            Some(0)
        };
        self.editor.playhead_ms = transcript
            .segments
            .first()
            .map(|s| s.start_ms)
            .unwrap_or(0);
        self.editor.transcript = transcript;
        true
    }

    pub fn clear_live_subtitles(&mut self) {
        self.live_transcript.segments.clear();
        let _ = self.subtitle_broadcast.send(String::new());
        self.push_log("INFO", "st_ui::overlay", "Cleared live subtitles");
        self.notify_ui();
    }

    pub fn refresh_hardware(&mut self) {
        self.telemetry_snapshot = self.telemetry.snapshot();
        self.audio_devices = list_audio_devices();
        self.refresh_runtime_packs();
        self.perf_snapshot = self.worker_manager.sample_now(&self.config.performance);
        self.notify_ui();
    }

    pub fn asr_readiness_reason(&self) -> Option<String> {
        let ready = self.ready_asr_profiles();
        if ready.is_empty() {
            return Some(
                "No ASR engine ready yet. Download a local model or test a Cloud API endpoint in Settings -> Speech & ASR.".into(),
            );
        }
        let asr = self.profiles.active_asr();
        if asr.backend == AsrBackendTab::CloudOpenAi {
            if !asr.verified {
                return Some(format!(
                    "Test connection for '{}' in Settings -> Speech & ASR before starting capture.",
                    asr.name
                ));
            }
            return None;
        }
        let Some(model) = self.registry.get(&asr.model_id) else {
            return Some(format!("Model '{}' is missing from the catalog.", asr.model_id));
        };
        if !model.state.is_ready() {
            return Some(format!(
                "Download '{}' in Settings -> Speech & ASR before starting capture.",
                model.spec.display_name
            ));
        }
        None
    }

    pub fn capture_readiness_reason(&self, mode: st_core::AudioCaptureMode) -> Option<String> {
        if let Some(asr_reason) = self.asr_readiness_reason() {
            return Some(asr_reason);
        }
        let has_dev = match mode {
            st_core::AudioCaptureMode::Microphone => self
                .audio_devices
                .iter()
                .any(|d| d.kind == st_audio::AudioDeviceKind::Microphone),
            st_core::AudioCaptureMode::SystemLoopback => self.audio_devices.iter().any(|d| {
                d.kind == st_audio::AudioDeviceKind::SystemLoopback
                    || d.kind == st_audio::AudioDeviceKind::Output
            }),
        };
        if !has_dev {
            return Some(format!("No audio device detected for {mode:?}. Click Refresh to rescan."));
        }
        None
    }
}
