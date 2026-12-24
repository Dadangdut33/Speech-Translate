use chrono::Local;
use gpui::AnyWindowHandle;
use parking_lot::Mutex;
use st_audio::{
    AudioCaptureHandle, AudioDeviceInfo, AudioPlayer, list_audio_devices, play_sound_cue,
};
use st_core::{
    AppConfig, AppDatabase, AppPaths, AsrBackendTab, CustomTask, HallucinationFilterPack,
    HistoryEntry, HistorySession, LanguageCache, MediaProject, MediaProjectStatus, OverlayStyleKey,
    OverlayToolbarItem, ProfileStore, Segment, Transcript, TranslatorTab,
};
use st_models::{
    DownloadProgress, HardwareTelemetry, ModelRegistry, PerformanceSnapshot,
    RuntimeInstallProgress, RuntimePackInfo, TelemetrySnapshot, WorkerManager,
    inspect_runtime_packs_full,
};
use st_translate::FREE_WEB_PROVIDERS;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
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
    Transcription,
    Logging,
    Startup,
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
    BackupImport,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelListScope {
    #[default]
    Recommended,
    All,
    Installed,
    Custom,
}

impl ModelListScope {
    pub const ALL: [Self; 4] = [Self::Recommended, Self::All, Self::Installed, Self::Custom];

    pub fn id(self) -> &'static str {
        match self {
            Self::Recommended => "recommended",
            Self::All => "all",
            Self::Installed => "installed",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Recommended => "Recommended",
            Self::All => "All models",
            Self::Installed => "Installed",
            Self::Custom => "Custom",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "all" => Self::All,
            "installed" => Self::Installed,
            "custom" => Self::Custom,
            _ => Self::Recommended,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaHubTab {
    #[default]
    LibraryHub,
    BatchProcess,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MediaHubFilter {
    #[default]
    All,
    Favorites,
    Missing,
    Status(MediaProjectStatus),
    Diarized,
    Translated,
    Tag(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaHubSort {
    #[default]
    LastOpened,
    Newest,
    TitleAsc,
    DurationDesc,
    CueCountDesc,
}

impl MediaHubSort {
    pub fn label(self) -> &'static str {
        match self {
            Self::LastOpened => "Last Opened",
            Self::Newest => "Newest First",
            Self::TitleAsc => "Title (A-Z)",
            Self::DurationDesc => "Longest Duration",
            Self::CueCountDesc => "Most Cues",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::LastOpened => "last_opened",
            Self::Newest => "newest",
            Self::TitleAsc => "title_asc",
            Self::DurationDesc => "duration_desc",
            Self::CueCountDesc => "cue_count_desc",
        }
    }

    pub fn from_id(s: &str) -> Self {
        match s {
            "newest" => Self::Newest,
            "title_asc" => Self::TitleAsc,
            "duration_desc" => Self::DurationDesc,
            "cue_count_desc" => Self::CueCountDesc,
            _ => Self::LastOpened,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BatchOptions {
    pub asr_profile: String,
    pub translator_profile: String,
    pub max_words_per_line: usize,
    pub target: String,
    pub output: Option<PathBuf>,
    pub translate: bool,
    pub diarize: bool,
    pub vad: bool,
    pub align: bool,
    pub formats: Vec<st_core::ExportFormat>,
    pub language: String,
}

impl BatchOptions {
    pub fn from_state(s: &AppState) -> Self {
        Self {
            asr_profile: s.profiles.active_asr_profile_id.clone(),
            translator_profile: s.profiles.active_translator_profile_id.clone(),
            max_words_per_line: 0,
            target: s.config.target_language.clone(),
            output: None,
            translate: s.config.enable_translate,
            diarize: s.effective_diarization(),
            vad: s.effective_vad(),
            align: s.effective_word_alignment(),
            formats: s.config.export_formats.clone(),
            language: s.config.source_language.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BatchQueueItem {
    pub source_sha256: Option<String>,
    pub title: String,
    pub tags: Vec<String>,
    pub copy: bool,
    pub options: BatchOptions,
    pub path: String,
    pub status: String,
    pub segments_count: usize,
    pub transcript: Option<Transcript>,
    pub project_id: Option<String>,
    /// When true, batch completion merges into the existing Hub project (preserving locked cues)
    /// and syncs live into the open Subtitle Editor instead of creating a duplicate project.
    pub update_in_place: bool,
}

#[derive(Debug, Clone)]
pub struct HistoryRecord {
    pub id: i64,
    pub session_id: String,
    pub created_at: String,
    pub from_lang: String,
    pub to_lang: String,
    pub asr_engine: String,
    pub translator: String,
    pub speaker_label: String,
    pub query: String,
    pub result: String,
}

impl From<HistoryEntry> for HistoryRecord {
    fn from(e: HistoryEntry) -> Self {
        Self {
            id: e.id,
            session_id: e.session_id,
            created_at: e.created_at,
            from_lang: e.from_lang,
            to_lang: e.to_lang,
            asr_engine: e.asr_engine,
            translator: e.translator,
            speaker_label: e.speaker_label,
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
    pub digest: Option<String>,
    pub installing: bool,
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
            digest: None,
            installing: false,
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
    CapturePressed(st_core::AudioCaptureMode),
    CaptureConfirmed(st_core::AudioCaptureMode, bool),
    CopyDictation(u64, String),
    RecordToggle,
    RecordPauseToggle,
    ToggleMonitor,
    ToggleOverlay,
    ToggleQuickControl,
    OpenSubtitleEditor,
    OpenSettingsSection(SettingsSection),
    RunCustomTask(String),
    ShowMainWindow,
    ShowTranscribePage,
    ToggleMainWindow,
    QuitApp,
}

/// Reusable window-level confirmation dialog state (Delete, Clear All, Duplicate, Reset).
#[derive(Clone)]
pub struct PendingConfirm {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
    pub danger: bool,
    pub on_confirm: Arc<dyn Fn(&mut AppState) + Send + Sync>,
}

#[derive(Clone)]
pub enum EditorSource {
    Hub(String),
    History(String),
}

pub struct EditorState {
    pub checkpoint: Option<Transcript>,
    pub pending_open: Option<EditorSource>,
    pub saving: bool,
    pub close_requested: bool,
    pub quit_requested: bool,
    pub clock: Option<std::time::Instant>,
    pub streams: Vec<String>,
    pub audio_index: usize,
    pub opening_project: Option<Arc<()>>,
    pub importing: bool,
    pub audio_request: Option<Arc<()>>,
    pub message: String,
    pub revision: u64,
    pub home: bool,
    pub transcript: Transcript,
    pub media_filename: Option<String>,
    pub waveform_peaks: Vec<f32>,
    pub duration_ms: u64,
    pub playhead_ms: u64,
    pub selected_index: Option<usize>,
    pub undo_stack: Vec<Transcript>,
    pub redo_stack: Vec<Transcript>,
    pub player: AudioPlayer,
    pub video_duration_ms: u64,
    pub audio_loaded: bool,
    pub muted: bool,
    pub timeline_zoom: f32,
    /// `updated_at` timestamp of the Hub `MediaProject` last loaded/saved into this EditorState.
    pub synced_updated_at: Option<String>,
    /// Set when a background batch reprocess updated the project on disk while unsaved edits existed.
    pub external_update_notice: Option<String>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            checkpoint: None,
            pending_open: None,
            saving: false,
            close_requested: false,
            quit_requested: false,
            clock: None,
            streams: vec![],
            audio_index: 0,
            opening_project: None,
            importing: false,
            audio_request: None,
            message: String::new(),
            revision: 0,
            home: true,
            transcript: Transcript::new("Untitled Subtitle Project", "auto"),
            media_filename: None,
            waveform_peaks: Vec::new(),
            duration_ms: 0,
            playhead_ms: 0,
            selected_index: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            player: AudioPlayer::new(),
            video_duration_ms: 0,
            audio_loaded: false,
            muted: false,
            timeline_zoom: 1.0,
            synced_updated_at: None,
            external_update_notice: None,
        }
    }
}

impl EditorState {
    pub fn toggle_playback(&mut self) {
        if self.clock.take().is_some() {
            self.player.pause();
            return;
        }
        if self.playhead_ms >= self.duration_ms {
            self.playhead_ms = 0;
        }
        self.duration_ms = self.duration_ms.max(1000);
        self.clock = Some(std::time::Instant::now());
        if self.audio_loaded && !self.muted {
            self.player.seek_ms(self.playhead_ms);
            self.player.play();
        }
    }

    pub fn tick(&mut self, now: std::time::Instant) {
        if let Some(last) = self.clock {
            self.clock = Some(now);
            self.playhead_ms = if self.audio_loaded && self.player.is_playing() {
                self.player.position_ms()
            } else {
                self.playhead_ms
                    .saturating_add(now.saturating_duration_since(last).as_millis() as u64)
            };
            if self.playhead_ms >= self.duration_ms {
                self.playhead_ms = self.duration_ms;
                self.player.pause();
                self.clock = None;
            }
        }
    }

    pub fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.duration_ms = self
            .duration_ms
            .max(self.transcript.timeline_end().saturating_add(1000));
        self.selected_index = self
            .selected_index
            .filter(|&i| i < self.transcript.segments.len());
    }

    pub fn dirty(&self) -> bool {
        self.checkpoint
            .as_ref()
            .is_some_and(|tr| tr != &self.transcript)
    }

    pub fn remember_saved(&mut self) {
        if self.checkpoint.is_none() {
            self.checkpoint = Some(self.transcript.clone());
        }
    }

    pub fn push_undo(&mut self) {
        self.remember_saved();
        self.undo_stack.push(self.transcript.clone());
        if self.undo_stack.len() > 50 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.remember_saved();
            self.redo_stack.push(self.transcript.clone());
            self.transcript = prev;
            self.changed();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.remember_saved();
            self.undo_stack.push(self.transcript.clone());
            self.transcript = next;
            self.changed();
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
    pub catalog_status: BTreeMap<String, String>,
    pub catalog_loading: std::collections::BTreeSet<String>,
    pub lang_cache: LanguageCache,
    pub language_refresh: bool,
    pub kyutai: st_models::kyutai::Availability,
    pub rust_runtimes: std::collections::HashMap<st_core::RustEngine, PathBuf>,
    pub runtime_packs: Vec<RuntimePackInfo>,
    pub runtime_versions: BTreeMap<String, String>,
    pub runtime_installs: BTreeMap<String, RuntimeInstallProgress>,
    pub runtime_cancels: BTreeMap<String, CancellationToken>,
    pub runtime_logs: VecDeque<String>,
    pub runtime_console_open: bool,
    pub runtime_log_autoscroll: bool,
    pub backup_ui: crate::pages::backup_ui::BackupUiState,
    pub worker_manager: WorkerManager,
    pub perf_snapshot: PerformanceSnapshot,
    pub telemetry: HardwareTelemetry,
    pub telemetry_snapshot: TelemetrySnapshot,
    pub hallucination_packs: Vec<HallucinationFilterPack>,
    pub overlay_toolbar: Vec<OverlayToolbarItem>,
    pub custom_tasks: Vec<CustomTask>,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub capture_handle: Option<AudioCaptureHandle>,
    pub monitor_handle: Option<AudioCaptureHandle>,
    device_cancel: CancellationToken,
    device_task: Option<tokio::task::JoinHandle<()>>,
    pub(crate) dictation: crate::dictation::Dictation,
    pub is_recording: bool,
    pub is_warming_model: bool,
    pub is_paused: bool,
    pub is_monitoring: bool,
    pub dirty_save_at: Option<std::time::Instant>,
    pub live_transcript: Transcript,
    split_partials: [Option<String>; 2],
    pub live_partial_text: Option<String>,
    pub live_partial_translated: Option<String>,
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
    pub web_tl_page: usize,
    pub history_page: usize,
    pub audio_dev_page: usize,
    pub hotkeys_page: usize,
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
            runtime_installs: BTreeMap::new(),
            runtime_cancels: BTreeMap::new(),
            runtime_logs: VecDeque::with_capacity(120),
            runtime_console_open: false,
            runtime_log_autoscroll: true,
            backup_ui: Default::default(),
            worker_manager,
            perf_snapshot,
            telemetry,
            telemetry_snapshot,
            hallucination_packs,
            overlay_toolbar,
            custom_tasks,
            audio_devices,
            capture_handle: None,
            monitor_handle: None,
            device_cancel: CancellationToken::new(),
            device_task: None,
            dictation: Default::default(),
            is_recording: false,
            is_warming_model: false,
            is_paused: false,
            is_monitoring: false,
            dirty_save_at: None,
            live_transcript: Transcript::new("Live Session", "auto"),
            split_partials: [None, None],
            live_partial_text: None,
            live_partial_translated: None,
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
            web_tl_page: 0,
            history_page: 0,
            audio_dev_page: 0,
            hotkeys_page: 0,
            ipc_debug: st_ipc::new_ipc_debug(),
            overlay_preview_yt_override: None,
            pending_confirm: None,
            selected_hotkey_id: None,
            hotkey_confirm_dialog: None,
            recording_hotkey_id: None,
            settings_section: SettingsSection::SpeechAsr,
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

    /// Returns the real source languages supported by the currently active ASR engine/model.
    pub fn source_languages_for_active_asr(&self) -> Vec<st_core::LanguageEntry> {
        if let Some(asr) = self.profiles.active_asr()
            && let Some(spec) = self.registry.spec(&asr.model_id)
        {
            st_core::languages_for_asr_model(spec, &self.lang_cache)
        } else {
            vec![st_core::LanguageEntry {
                code: "auto".into(),
                name: "Auto Detect".into(),
            }]
        }
    }

    pub(crate) fn ensure_source_language(&mut self) {
        let Some(model_id) = self.profiles.active_asr().map(|a| a.model_id.as_str()) else {
            return;
        };
        if self.registry.spec(model_id).is_none() {
            return;
        }
        let valid = self.source_languages_for_active_asr();
        if !valid
            .iter()
            .any(|l| l.code.eq_ignore_ascii_case(&self.config.source_language))
            && let Some(first) = valid.first()
        {
            self.config.source_language = first.code.clone();
        }
    }

    pub(crate) fn swap_languages(&mut self) {
        let source = &self.config.source_language;
        let target = &self.config.target_language;
        if source == "auto"
            || !self
                .source_languages_for_active_asr()
                .iter()
                .any(|l| l.code.eq_ignore_ascii_case(target))
            || !self
                .target_languages_for_active_translator()
                .iter()
                .any(|l| l.code.eq_ignore_ascii_case(source))
        {
            self.set_notice(
                InfoSeverity::Warning,
                "Choose two languages supported in the reverse direction.",
            );
            return;
        }
        std::mem::swap(
            &mut self.config.source_language,
            &mut self.config.target_language,
        );
        self.save_all();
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

    pub fn save_lang_cache(&self) {
        let path = self.paths.cache_dir.join("languages.json");
        if let Err(err) = self.lang_cache.save(&path) {
            tracing::warn!("Failed to save language cache {}: {err}", path.display());
        }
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
        let name = self.lang_cache.name_for(code);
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
            self.lang_cache.name_for(code)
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
            st_core::AudioCaptureMode::Both => {
                let (_, mut mic) =
                    self.audio_device_dropdown(st_core::AudioCaptureMode::Microphone);
                let (_, mut speaker) =
                    self.audio_device_dropdown(st_core::AudioCaptureMode::SystemLoopback);
                for option in &mut mic {
                    option.id.insert_str(0, "mic:");
                }
                for option in &mut speaker {
                    option.id.insert_str(0, "speaker:");
                }
                mic.extend(speaker);
                return ("Mic + Speaker".into(), mic);
            }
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
            st_core::AudioCaptureMode::Both => {
                if let Some(name) = value.strip_prefix("mic:") {
                    self.set_preferred_audio_device(st_core::AudioCaptureMode::Microphone, name);
                } else if let Some(name) = value.strip_prefix("speaker:") {
                    self.set_preferred_audio_device(
                        st_core::AudioCaptureMode::SystemLoopback,
                        name,
                    );
                }
                return;
            }
            st_core::AudioCaptureMode::Microphone => {
                self.config.audio.preferred_mic_device = val;
            }
            st_core::AudioCaptureMode::SystemLoopback => {
                self.config.audio.preferred_loopback_device = val;
            }
        }
        self.save_all();
    }

    pub fn cpu_only_pack(&self, engine: st_core::RustEngine) -> bool {
        engine == st_core::RustEngine::Qwen
            || (engine == st_core::RustEngine::Kyutai && !self.kyutai.gpu_ready)
    }

    pub fn onnx_asr_ready(&self, params: &st_core::ModelInferenceParams) -> bool {
        let pack = st_models::sherpa::Provider::selected(params).pack();
        self.runtime_packs
            .iter()
            .any(|p| p.id == pack.as_str() && p.ready)
    }

    pub fn asr_profile_runtime_options(
        &self,
        tab: AsrBackendTab,
    ) -> Vec<(String, String, st_core::ComputeDevice, bool)> {
        let mut out = Vec::new();
        match tab {
            AsrBackendTab::WhisperCpp => {
                for p in self.runtime_packs.iter().filter(|p| p.backend == "whisper") {
                    let dev = if p.id == "whisper-cpu" {
                        st_core::ComputeDevice::Cpu
                    } else {
                        st_core::ComputeDevice::Gpu
                    };
                    let ready = st_asr::WHISPER_CPP_ENABLED || p.ready;
                    out.push((p.id.clone(), p.name.clone(), dev, ready));
                }
            }
            AsrBackendTab::OnnxLocal => {
                for &prov in st_models::sherpa::Provider::available() {
                    let pack = prov.pack();
                    let ready = self
                        .runtime_packs
                        .iter()
                        .any(|pk| pk.id == pack.as_str() && pk.ready);
                    let dev = if prov == st_models::sherpa::Provider::Cpu {
                        st_core::ComputeDevice::Cpu
                    } else {
                        st_core::ComputeDevice::Gpu
                    };
                    out.push((
                        pack.as_str().to_string(),
                        format!("Sherpa ONNX · {}", prov.label()),
                        dev,
                        ready,
                    ));
                }
            }
            AsrBackendTab::Trit => {
                let ready = self.rust_runtimes.contains_key(&st_core::RustEngine::Trit);
                out.push((
                    "trit".into(),
                    "Trit runtime (CPU / GPU)".into(),
                    st_core::ComputeDevice::Cpu,
                    ready,
                ));
            }
            AsrBackendTab::Kyutai => {
                let cpu = self
                    .rust_runtimes
                    .contains_key(&st_core::RustEngine::Kyutai);
                let gpu = self.kyutai.gpu_ready || (st_models::kyutai::METAL_PLATFORM && cpu);
                out.push((
                    "kyutai-cpu".into(),
                    "Kyutai Worker · CPU".into(),
                    st_core::ComputeDevice::Cpu,
                    cpu,
                ));
                out.push((
                    "kyutai-cuda".into(),
                    if st_models::kyutai::METAL_PLATFORM {
                        "Kyutai GPU · Apple Metal".into()
                    } else {
                        "Kyutai GPU Addon · CUDA 12".into()
                    },
                    st_core::ComputeDevice::Gpu,
                    gpu,
                ));
            }
            AsrBackendTab::Qwen => {
                let ready = self.rust_runtimes.contains_key(&st_core::RustEngine::Qwen);
                out.push((
                    "qwen-asr".into(),
                    "Qwen3-ASR · CPU".into(),
                    st_core::ComputeDevice::Cpu,
                    ready,
                ));
            }
            AsrBackendTab::CloudOpenAi => {
                out.push((
                    "cloud-api".into(),
                    "Cloud / OpenAI-compatible API".into(),
                    st_core::ComputeDevice::Auto,
                    true,
                ));
            }
        }
        out
    }

    pub fn tts_profile_runtime_options(
        &self,
        tab: st_core::TtsBackendTab,
    ) -> Vec<(String, String, st_core::ComputeDevice, bool)> {
        match tab {
            st_core::TtsBackendTab::System => vec![(
                "system-os".into(),
                "OS Speech Synthesis · CPU".into(),
                st_core::ComputeDevice::Cpu,
                true,
            )],
            st_core::TtsBackendTab::Pocket => {
                let ready = self
                    .runtime_packs
                    .iter()
                    .any(|p| p.id == "pocket-tts" && p.ready);
                vec![(
                    "pocket-tts".into(),
                    "Pocket TTS Runtime · CPU".into(),
                    st_core::ComputeDevice::Cpu,
                    ready,
                )]
            }
            st_core::TtsBackendTab::Kokoro | st_core::TtsBackendTab::Piper => {
                let cpu_ok = self
                    .runtime_packs
                    .iter()
                    .any(|p| p.id == "onnx-cpu" && p.ready);
                let gpu_ok = self
                    .runtime_packs
                    .iter()
                    .any(|p| p.id == "onnx-gpu" && p.ready);
                vec![
                    (
                        "onnx-cpu".into(),
                        "ONNX Runtime · CPU".into(),
                        st_core::ComputeDevice::Cpu,
                        cpu_ok,
                    ),
                    (
                        "onnx-gpu".into(),
                        "ONNX Runtime · GPU".into(),
                        st_core::ComputeDevice::Gpu,
                        gpu_ok,
                    ),
                ]
            }
            st_core::TtsBackendTab::Cloud => vec![(
                "cloud-api".into(),
                "Cloud TTS API (remote)".into(),
                st_core::ComputeDevice::Auto,
                true,
            )],
        }
    }

    pub fn asr_profile_runtime_ready(&self, p: &st_core::AsrEngineProfile) -> bool {
        if p.backend == AsrBackendTab::CloudOpenAi {
            return true;
        }
        let rt_id = p.runtime_pack_id.trim();
        if rt_id.is_empty() {
            return false;
        }
        match p.backend {
            AsrBackendTab::WhisperCpp => {
                st_asr::WHISPER_CPP_ENABLED
                    || self
                        .runtime_packs
                        .iter()
                        .any(|pk| pk.id == rt_id && pk.ready)
            }
            AsrBackendTab::OnnxLocal => {
                self.runtime_packs
                    .iter()
                    .any(|pk| pk.id == rt_id && pk.ready)
                    && self.onnx_asr_ready(&p.params)
            }
            AsrBackendTab::Trit => self.rust_runtimes.contains_key(&st_core::RustEngine::Trit),
            AsrBackendTab::Qwen => self.rust_runtimes.contains_key(&st_core::RustEngine::Qwen),
            AsrBackendTab::Kyutai => {
                let cpu = self
                    .rust_runtimes
                    .contains_key(&st_core::RustEngine::Kyutai);
                if rt_id == "kyutai-cuda" {
                    self.kyutai.gpu_ready || (st_models::kyutai::METAL_PLATFORM && cpu)
                } else {
                    cpu
                }
            }
            AsrBackendTab::CloudOpenAi => true,
        }
    }

    /// Returns only ASR profiles that are actually usable in the main ComboBox:
    /// local models MUST be downloaded on disk before appearing; cloud API profiles appear when configured.
    pub fn ready_asr_profiles(&self) -> Vec<st_core::AsrEngineProfile> {
        self.profiles
            .asr_profiles
            .iter()
            .filter(|p| {
                if p.backend == AsrBackendTab::CloudOpenAi {
                    p.verified && !p.base_url.trim().is_empty() && !p.remote_model.trim().is_empty()
                } else if !self.asr_profile_runtime_ready(p) {
                    false
                } else if let Some(m) = self.registry.get(&p.model_id) {
                    m.state.is_ready()
                        && m.spec.kind == st_core::ModelKind::Asr
                        && match m.spec.runtime {
                            ref runtime if runtime.is_onnx_asr() => {
                                p.backend == AsrBackendTab::OnnxLocal
                                    && self.onnx_asr_ready(&p.params)
                            }
                            st_core::ModelRuntime::RustAsr(engine) => {
                                self.rust_runtimes.contains_key(&engine)
                                    && (matches!(
                                        p.params.device,
                                        st_core::ComputeDevice::Cpu | st_core::ComputeDevice::Auto
                                    ) || !self.cpu_only_pack(engine))
                            }
                            _ => true,
                        }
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
    pub fn resolve_translator_by_id(
        &self,
        id: &str,
    ) -> (st_core::TranslatorKind, st_core::TranslatorProfile) {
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
        if let Some(p) = self
            .profiles
            .translator_profiles
            .iter()
            .find(|x| x.id == id)
        {
            return (p.kind.clone(), p.clone());
        }
        let p = self.profiles.active_translator().clone();
        (p.kind.clone(), p)
    }

    /// Only pass operational metadata here. Notices can contain private user content.
    pub(crate) fn log_event(&mut self, level: &str, component: &str, message: &str) {
        match level {
            "WARN" => tracing::warn!(component, "{message}"),
            "ERROR" => tracing::error!(component, "{message}"),
            _ => tracing::info!(component, "{message}"),
        }
        self.push_log(level, component, message);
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

    pub fn request_confirm(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        confirm_label: impl Into<String>,
        danger: bool,
        on_confirm: impl Fn(&mut AppState) + Send + Sync + 'static,
    ) {
        self.pending_confirm = Some(PendingConfirm {
            title: title.into(),
            body: body.into(),
            confirm_label: confirm_label.into(),
            danger,
            on_confirm: Arc::new(on_confirm),
        });
        self.notify_ui();
    }

    pub fn save_all(&self) {
        let _ = self.config.save(&self.paths.config_file());
        let _ = self.profiles.save(&self.paths.profiles_file());
        let _ = self.registry.save();
        if let Some(db) = &self.db {
            let _ = db.save_config(&self.config);
            let _ = db.save_hallucination_packs(&self.hallucination_packs);
            let _ = db.save_overlay_toolbar(&self.overlay_toolbar);
            let _ = db.save_custom_tasks(&self.custom_tasks);
        }
    }

    /// Marks configuration dirty during smooth slider dragging so disk/SQLite writes
    /// are coalesced once drag ends or after a short debounce instead of every frame.
    pub fn mark_save_dirty(&mut self) {
        self.dirty_save_at = Some(std::time::Instant::now());
    }

    pub fn flush_dirty_save(&mut self) -> bool {
        if self.dirty_save_at.take().is_some() {
            self.save_all();
            true
        } else {
            false
        }
    }

    pub fn flush_dirty_save_if_due(&mut self, min_idle_ms: u64) -> bool {
        if let Some(ts) = self.dirty_save_at {
            if ts.elapsed().as_millis() as u64 >= min_idle_ms {
                self.dirty_save_at = None;
                self.save_all();
                return true;
            }
        }
        false
    }

    pub fn live_vad_config(&self) -> st_core::VadConfig {
        let prep = self
            .profiles
            .active_asr()
            .map(|a| &a.preprocessing)
            .cloned()
            .unwrap_or_default();
        let mut vad_cfg = prep.to_live_vad_config(self.effective_vad());
        vad_cfg.max_segment_secs = vad_cfg.max_segment_secs.clamp(2, 6);
        vad_cfg.min_silence_ms = vad_cfg.min_silence_ms.clamp(180, 1500);
        vad_cfg
    }

    /// Pushes updated per-profile preprocessing/VAD parameters straight into any live
    /// capture or monitor stream so threshold & noise removal changes apply instantly.
    pub fn sync_live_audio_preprocessing(&self) {
        let Some(asr) = self.profiles.active_asr() else {
            return;
        };
        let vad_cfg = self.live_vad_config();
        if let Some(h) = &self.capture_handle {
            h.update_preprocessing(asr.preprocessing.clone(), vad_cfg.clone());
            h.update_streaming(
                self.config.true_live_streaming,
                self.config.streaming_interval_ms,
            );
        }
        if let Some(h) = &self.monitor_handle {
            h.update_preprocessing(asr.preprocessing.clone(), vad_cfg);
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
        let sid = self.active_history_session_id.clone().unwrap_or_default();
        self.record_history_entry_in_session(
            &sid, "", from_lang, to_lang, asr_engine, translator, query, result,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_history_entry_in_session(
        &mut self,
        session_id: &str,
        speaker_label: &str,
        from_lang: &str,
        to_lang: &str,
        asr_engine: &str,
        translator: &str,
        query: &str,
        result: &str,
    ) {
        let now = chrono::Utc::now().to_rfc3339();
        let rec = if let Some(db) = &self.db {
            db.insert_history_in_session(
                session_id,
                speaker_label,
                from_lang,
                to_lang,
                asr_engine,
                translator,
                query,
                result,
            )
            .map(HistoryRecord::from)
            .unwrap_or_else(|_| HistoryRecord {
                id: (self.history.len() + 1) as i64,
                session_id: session_id.into(),
                created_at: now,
                from_lang: from_lang.into(),
                to_lang: to_lang.into(),
                asr_engine: asr_engine.into(),
                translator: translator.into(),
                speaker_label: speaker_label.into(),
                query: query.into(),
                result: result.into(),
            })
        } else {
            HistoryRecord {
                id: (self.history.len() + 1) as i64,
                session_id: session_id.into(),
                created_at: now,
                from_lang: from_lang.into(),
                to_lang: to_lang.into(),
                asr_engine: asr_engine.into(),
                translator: translator.into(),
                speaker_label: speaker_label.into(),
                query: query.into(),
                result: result.into(),
            }
        };
        self.history.insert(0, rec);
    }

    pub fn start_history_session(
        &mut self,
        kind: &str,
        title: String,
        media_path: Option<String>,
        diarized: bool,
    ) -> String {
        let uid = Transcript::new("", "").id;
        let id = format!("sess-{}", uid.simple());
        let sess = HistorySession {
            id: id.clone(),
            title,
            kind: kind.to_string(),
            started_at: chrono::Utc::now().to_rfc3339(),
            ended_at: None,
            from_lang: self.config.source_language.to_uppercase(),
            to_lang: if self.config.enable_translate {
                self.config.target_language.to_uppercase()
            } else {
                String::new()
            },
            asr_engine: self
                .profiles
                .active_asr()
                .map(|a| a.dropdown_label())
                .unwrap_or_else(|| "None".into()),
            translator: if self.config.enable_translate {
                self.active_translator_display()
            } else {
                "ASR Only".into()
            },
            diarized,
            media_path,
        };
        if let Some(db) = &self.db {
            let _ = db.upsert_history_session(&sess);
        }
        self.history_sessions.insert(0, sess);
        id
    }

    pub fn end_history_session(&mut self, session_id: &str) {
        if let Some(sess) = self
            .history_sessions
            .iter_mut()
            .find(|s| s.id == session_id)
        {
            sess.ended_at = Some(chrono::Utc::now().to_rfc3339());
            let cloned = sess.clone();
            if let Some(db) = &self.db {
                let _ = db.upsert_history_session(&cloned);
            }
        }
    }

    /// Returns history grouped by session (newest first). Any legacy rows without `session_id`
    /// are automatically grouped cleanly by date (`legacy-YYYY-MM-DD`).
    pub fn grouped_history_sessions(&self) -> Vec<(HistorySession, Vec<HistoryRecord>)> {
        let mut by_session: BTreeMap<String, Vec<HistoryRecord>> = BTreeMap::new();
        for rec in &self.history {
            let key = if !rec.session_id.trim().is_empty() {
                rec.session_id.clone()
            } else {
                let day = rec.created_at.get(0..10).unwrap_or("earlier");
                format!("legacy-{day}")
            };
            by_session.entry(key).or_default().push(rec.clone());
        }

        let mut out: Vec<(HistorySession, Vec<HistoryRecord>)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for sess in &self.history_sessions {
            let mut entries = by_session.remove(&sess.id).unwrap_or_default();
            entries.sort_by_key(|r| r.id);
            seen.insert(sess.id.clone());
            out.push((sess.clone(), entries));
        }
        for (sid, mut entries) in by_session {
            if seen.contains(&sid) {
                continue;
            }
            entries.sort_by_key(|r| r.id);
            let first = entries.first();
            let last = entries.last();
            let day = sid.strip_prefix("legacy-").unwrap_or(&sid);
            let synth = HistorySession {
                id: sid.clone(),
                title: if sid.starts_with("legacy-") {
                    format!("Earlier Session ({day})")
                } else {
                    format!("Session {day}")
                },
                kind: "manual".into(),
                started_at: first.map(|r| r.created_at.clone()).unwrap_or_default(),
                ended_at: last.map(|r| r.created_at.clone()),
                from_lang: first.map(|r| r.from_lang.clone()).unwrap_or_default(),
                to_lang: first.map(|r| r.to_lang.clone()).unwrap_or_default(),
                asr_engine: first.map(|r| r.asr_engine.clone()).unwrap_or_default(),
                translator: first.map(|r| r.translator.clone()).unwrap_or_default(),
                diarized: entries.iter().any(|r| !r.speaker_label.is_empty()),
                media_path: None,
            };
            out.push((synth, entries));
        }
        out.sort_by(|a, b| b.0.started_at.cmp(&a.0.started_at));
        out
    }

    pub fn delete_history_session(&mut self, session_id: &str) {
        if let Some(db) = &self.db {
            let _ = db.delete_history_session(session_id);
        }
        if let Some(day) = session_id.strip_prefix("legacy-") {
            self.history
                .retain(|h| !(h.session_id.is_empty() && h.created_at.starts_with(day)));
        } else {
            self.history.retain(|h| h.session_id != session_id);
            self.history_sessions.retain(|s| s.id != session_id);
        }
        self.expanded_history_session_ids.remove(session_id);
        if self.selected_history_session_id.as_deref() == Some(session_id) {
            self.selected_history_session_id = None;
        }
        if self.history_modal_session_id.as_deref() == Some(session_id) {
            self.history_modal_session_id = None;
        }
    }

    pub fn defer_quit_for_editor(&mut self) -> bool {
        if !self.editor.dirty() && !self.editor.saving {
            return false;
        }
        self.editor.home = false;
        self.editor.quit_requested = true;
        let _ = self.ui_tx.send(UiEvent::OpenSubtitleEditor);
        true
    }

    fn defer_editor_open(&mut self, source: EditorSource) -> bool {
        if self.editor.saving || self.editor.dirty() {
            self.editor.pending_open = Some(source);
            let _ = self.ui_tx.send(UiEvent::OpenSubtitleEditor);
            return true;
        }
        false
    }

    pub fn load_history_session_into_editor(&mut self, session_id: &str) -> bool {
        if self.defer_editor_open(EditorSource::History(session_id.into())) {
            return false;
        }
        let grouped = self.grouped_history_sessions();
        let Some((sess, entries)) = grouped.into_iter().find(|(s, _)| s.id == session_id) else {
            return false;
        };
        if entries.is_empty() {
            return false;
        }
        let mut tr = Transcript::new(sess.title.clone(), sess.from_lang.to_lowercase());
        if !sess.to_lang.is_empty() {
            tr.target_language = Some(sess.to_lang.to_lowercase());
        }
        tr.asr_model_id = Some(sess.asr_engine.clone());
        if !sess.translator.is_empty() && sess.translator != "ASR Only" {
            tr.translator_id = Some(sess.translator.clone());
        }
        let mut cursor_ms = 0u64;
        for rec in entries {
            let dur = ((rec.query.chars().count() as u64) * 75).clamp(1800, 6000);
            let mut seg = Segment::new(cursor_ms, cursor_ms + dur, rec.query);
            if !rec.result.trim().is_empty() {
                seg.translated_text = Some(rec.result);
            }
            if !rec.speaker_label.trim().is_empty() {
                tr.ensure_speaker(&rec.speaker_label);
                seg.speaker_id = Some(rec.speaker_label);
            }
            tr.segments.push(seg);
            cursor_ms += dur + 250;
        }
        self.editor = EditorState {
            home: false,
            revision: self.editor.revision.wrapping_add(1),
            ..Default::default()
        };
        self.editor.duration_ms = cursor_ms.max(2000);
        self.editor.media_filename = sess.media_path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        });
        self.editor.selected_index = Some(0);
        self.editor.playhead_ms = 0;
        self.editor.audio_loaded = false;
        self.editor.waveform_peaks.clear();
        tr.media_path = sess.media_path.clone();
        self.editor.transcript = tr;
        self.active_editor_project_id = None;
        true
    }

    pub fn rename_live_speaker(&mut self, speaker_id: &str, new_name: &str) {
        let trimmed = new_name.trim();
        if !trimmed.is_empty() {
            self.live_transcript.rename_speaker(speaker_id, trimmed);
        }
        self.editing_speaker_id = None;
    }

    pub fn reset_live_speakers(&mut self) {
        self.diarizer_reset_gen.fetch_add(1, Ordering::Relaxed);
        self.live_transcript.speakers.clear();
        self.editing_speaker_id = None;
        self.set_notice(
            InfoSeverity::Info,
            "Speaker clusters reset — next utterance starts fresh as Speaker 1.",
        );
    }

    pub fn save_media_project(&mut self, project: MediaProject) {
        if let Some(db) = &self.db {
            let _ = db.upsert_media_project(&project);
        }
        self.update_project_list(project);
    }

    fn update_project_list(&mut self, project: MediaProject) {
        if let Some(existing) = self.media_projects.iter_mut().find(|p| p.id == project.id) {
            *existing = project;
        } else {
            self.media_projects.insert(0, project);
        }
        self.media_projects
            .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    }

    pub fn create_and_save_media_project_from_transcript(
        &mut self,
        title: String,
        media_path: Option<String>,
        exported_paths: Vec<String>,
        transcript: &Transcript,
        duration_ms: u64,
        diarized: bool,
        asr_engine: String,
        translator: Option<String>,
    ) -> Result<MediaProject, String> {
        self.save_batch_result(
            None,
            None,
            None,
            Vec::new(),
            title,
            media_path,
            exported_paths,
            transcript,
            duration_ms,
            diarized,
            asr_engine,
            translator,
        )
    }

    pub fn save_batch_result(
        &mut self,
        existing: Option<MediaProject>,
        import_path: Option<String>,
        source_sha256: Option<String>,
        tags: Vec<String>,
        title: String,
        media_path: Option<String>,
        exported_paths: Vec<String>,
        transcript: &Transcript,
        duration_ms: u64,
        diarized: bool,
        asr_engine: String,
        translator: Option<String>,
    ) -> Result<MediaProject, String> {
        let uid = Transcript::new("", "").id;
        let id = existing
            .as_ref()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| format!("proj-{}", uid.simple()));
        let proj_dir = self.paths.exports_dir.join("projects");
        std::fs::create_dir_all(&proj_dir).map_err(|e| e.to_string())?;
        let json_path = proj_dir.join(format!("{id}.json"));
        let temp = proj_dir.join(format!("{uid}.tmp"));
        let raw = serde_json::to_vec_pretty(transcript).map_err(|e| e.to_string())?;
        std::fs::write(&temp, raw)
            .and_then(|_| std::fs::rename(&temp, &json_path))
            .map_err(|e| e.to_string())?;
        let saved_json_path = Some(json_path.display().to_string());
        let now = chrono::Utc::now().to_rfc3339();
        let mut proj = MediaProject {
            import_path,
            source_sha256,
            batch_run: transcript.batch_run.clone(),
            id,
            title,
            media_path,
            subtitle_json_path: saved_json_path,
            exported_paths,
            source_lang: transcript.source_language.clone(),
            target_lang: transcript.target_language.clone(),
            asr_engine,
            translator,
            diarized: diarized && !transcript.speakers.is_empty(),
            speaker_count: transcript.speakers.len(),
            cue_count: transcript.segments.len(),
            duration_ms,
            favorite: false,
            status: MediaProjectStatus::Unreviewed,
            tags,
            notes: String::new(),
            created_at: now.clone(),
            updated_at: now,
            last_opened_at: None,
        };
        if let Some(old) = existing {
            proj.favorite = old.favorite;
            proj.status = old.status;
            proj.notes = old.notes;
            proj.created_at = old.created_at;
            proj.last_opened_at = old.last_opened_at;
        }
        if let Some(db) = &self.db {
            db.upsert_media_project(&proj).map_err(|e| e.to_string())?;
        }
        self.update_project_list(proj.clone());
        Ok(proj)
    }

    pub fn delete_media_project(&mut self, id: &str, delete_saved_json: bool) {
        if delete_saved_json {
            if let Some(p) = self.media_projects.iter().find(|x| x.id == id) {
                if let Some(jp) = &p.subtitle_json_path {
                    let _ = std::fs::remove_file(jp);
                }
            }
        }
        if let Some(db) = &self.db {
            let _ = db.delete_media_project(id);
        }
        self.media_projects.retain(|p| p.id != id);
        if self.active_editor_project_id.as_deref() == Some(id) {
            self.active_editor_project_id = None;
            self.editor.synced_updated_at = None;
        }
    }

    pub fn open_media_project_in_editor(state: Arc<Mutex<Self>>, project_id: String) -> bool {
        let request = Arc::new(());
        let path = {
            let mut s = state.lock();
            if s.defer_editor_open(EditorSource::Hub(project_id.clone())) {
                return false;
            }
            let Some(proj) = s.media_projects.iter().find(|p| p.id == project_id) else {
                return false;
            };
            let path = proj.subtitle_json_path.clone();
            s.editor.opening_project = Some(request.clone());
            s.editor.revision = s.editor.revision.wrapping_add(1);
            path
        };
        std::thread::spawn(move || {
            let transcript = path
                .as_deref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|raw| Transcript::from_json_compat(&raw).ok());
            {
                let mut s = state.lock();
                if !s
                    .editor
                    .opening_project
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &request))
                {
                    return;
                }
                s.editor.opening_project = None;
                s.editor.revision = s.editor.revision.wrapping_add(1);
                if s.defer_editor_open(EditorSource::Hub(project_id.clone())) {
                    return;
                }
                let loaded = s.install_media_project(&project_id, transcript);
                if !loaded {
                    s.editor.message = "Could not open the selected project.".into();
                }
                s.notify_ui();
                if !loaded {
                    return;
                }
            }
            Self::load_project_media_in_background(state, project_id);
        });
        true
    }

    fn install_media_project(&mut self, project_id: &str, transcript: Option<Transcript>) -> bool {
        let Some(mut proj) = self
            .media_projects
            .iter()
            .find(|p| p.id == project_id)
            .cloned()
        else {
            return false;
        };
        let loaded_tr = transcript.or_else(|| {
            self.batch_queue
                .iter()
                .find(|i| i.project_id.as_deref() == Some(project_id))
                .and_then(|i| i.transcript.clone())
        });
        let Some(mut transcript) = loaded_tr else {
            self.set_notice(
                InfoSeverity::Warning,
                "Saved subtitle file for this project is missing or unreadable.",
            );
            return false;
        };

        transcript.title = proj.title.clone();
        transcript.source_language = proj.source_lang.clone();
        let max_end = transcript.timeline_end();
        self.editor = EditorState {
            home: false,
            revision: self.editor.revision.wrapping_add(1),
            ..Default::default()
        };
        self.editor.transcript = transcript;
        self.editor.duration_ms = proj.duration_ms.max(max_end + 1000).max(1000);
        self.editor.media_filename = proj
            .media_path
            .as_deref()
            .and_then(|p| {
                PathBuf::from(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
            })
            .or_else(|| Some(proj.title.clone()));
        self.editor.selected_index = if self.editor.transcript.segments.is_empty() {
            None
        } else {
            Some(0)
        };
        self.editor.playhead_ms = self
            .editor
            .transcript
            .segments
            .first()
            .map(|s| s.start_ms)
            .unwrap_or(0);
        self.active_editor_project_id = Some(proj.id.clone());

        self.editor.transcript.media_path = proj.media_path.clone();
        let now = chrono::Utc::now().to_rfc3339();
        proj.last_opened_at = Some(now.clone());
        if proj.status == MediaProjectStatus::Unreviewed {
            proj.status = MediaProjectStatus::InProgress;
        }
        proj.updated_at = now;
        self.editor.synced_updated_at = Some(proj.updated_at.clone());
        self.save_media_project(proj);
        true
    }

    /// Returns the effective TTS settings from the active TTS profile (synced fallback to `config.tts_studio`).
    pub fn active_tts_settings(&self) -> st_core::TtsStudioSettings {
        self.profiles
            .active_tts()
            .map(|p| p.to_studio_settings())
            .unwrap_or_else(|| self.config.tts_studio.clone())
    }

    /// Mirrors the currently active TTS profile into `config.tts_studio` so legacy readers & backups stay aligned.
    pub fn sync_active_tts_to_config(&mut self) {
        if let Some(active) = self.profiles.active_tts() {
            self.config.tts_studio = active.to_studio_settings();
        }
    }

    /// Keeps an open/cached Editor synced when Hub project metadata changes (rename, source lang, tags).
    pub fn sync_editor_metadata_from_hub(&mut self, project_id: &str) {
        if self.active_editor_project_id.as_deref() != Some(project_id) {
            return;
        }
        let Some(proj) = self.media_projects.iter().find(|p| p.id == project_id) else {
            return;
        };
        if self.editor.transcript.title != proj.title
            || self.editor.transcript.source_language != proj.source_lang
        {
            self.editor.transcript.title = proj.title.clone();
            self.editor.transcript.source_language = proj.source_lang.clone();
            self.editor.synced_updated_at = Some(proj.updated_at.clone());
            self.editor.changed();
            self.notify_ui();
        }
    }

    /// Applies a completed in-place batch reprocess into `editor` (whether open or closed) so the
    /// Subtitle Editor never shows stale data.
    pub fn sync_editor_from_reprocess(
        &mut self,
        project_id: &str,
        updated_at: &str,
        merged: Transcript,
    ) {
        if self.active_editor_project_id.as_deref() != Some(project_id) {
            return;
        }
        let max_end = merged.timeline_end();
        self.editor.push_undo();
        self.editor.transcript = merged.clone();
        self.editor.checkpoint = Some(merged);
        self.editor.synced_updated_at = Some(updated_at.to_string());
        self.editor.duration_ms = self.editor.duration_ms.max(max_end + 1000).max(1000);
        self.editor.external_update_notice = None;
        self.editor.message = "Updated from batch reprocess (locked cues preserved).".into();
        self.editor.changed();
        self.notify_ui();
    }

    /// Reloads the active editor project from disk if Hub holds a newer `updated_at` timestamp
    /// (for example after a batch reprocess finished while the Editor window was closed).
    pub fn check_editor_freshness(state: &Arc<Mutex<Self>>) {
        let (pid, path, hub_updated, dirty) = {
            let mut s = state.lock();
            let Some(pid) = s.active_editor_project_id.clone() else {
                return;
            };
            let Some(proj) = s.media_projects.iter().find(|p| p.id == pid).cloned() else {
                // Project was deleted from Hub while editor was closed
                s.active_editor_project_id = None;
                s.editor.synced_updated_at = None;
                return;
            };
            if s.editor.synced_updated_at.as_deref() == Some(proj.updated_at.as_str()) {
                return;
            }
            (
                pid,
                proj.subtitle_json_path,
                proj.updated_at,
                s.editor.dirty(),
            )
        };
        if dirty {
            let mut s = state.lock();
            s.editor.external_update_notice = Some(
                "A newer version of this project is saved in Hub. Reopen it from Home to reload."
                    .into(),
            );
            s.notify_ui();
            return;
        }
        let Some(path) = path else { return };
        let st = Arc::clone(state);
        std::thread::spawn(move || {
            let Ok(raw) = std::fs::read_to_string(&path) else {
                return;
            };
            let Ok(fresh) = Transcript::from_json_compat(&raw) else {
                return;
            };
            let mut s = st.lock();
            if s.active_editor_project_id.as_deref() != Some(pid.as_str()) || s.editor.dirty() {
                return;
            }
            let max_end = fresh.timeline_end();
            s.editor.transcript = fresh.clone();
            s.editor.checkpoint = Some(fresh);
            s.editor.synced_updated_at = Some(hub_updated);
            s.editor.duration_ms = s.editor.duration_ms.max(max_end + 1000).max(1000);
            s.editor.external_update_notice = None;
            s.editor.message = "Synced latest project data from Hub.".into();
            s.editor.changed();
            s.notify_ui();
        });
    }

    /// Decodes a `MediaProject`'s referenced audio/video file off-thread and attaches its PCM + waveform
    /// peaks into the Subtitle Editor when the project is still active.
    pub fn load_project_media_in_background(state: Arc<Mutex<Self>>, project_id: String) {
        let path = {
            let s = state.lock();
            if s.active_editor_project_id.as_ref() != Some(&project_id) {
                return;
            }
            s.editor.transcript.media_path.clone()
        };
        if let Some(path) = path {
            Self::attach_audio(state, PathBuf::from(path), 0);
        }
    }

    pub fn attach_audio(state: Arc<Mutex<Self>>, path: PathBuf, index: usize) {
        let request = Arc::new(());
        let device = {
            let mut s = state.lock();
            let media = path.display().to_string();
            let ed = &mut s.editor;
            if ed.transcript.media_path.as_ref() != Some(&media) {
                // Video must be available even if there is no audio stream or device.
                ed.remember_saved();
                ed.transcript.media_path = Some(media);
                ed.media_filename = path.file_name().map(|n| n.to_string_lossy().into_owned());
                ed.clock = None;
                ed.player.pause();
                ed.player = AudioPlayer::new();
                ed.audio_loaded = false;
                ed.audio_index = 0;
                ed.streams.clear();
                ed.waveform_peaks.clear();
                ed.video_duration_ms = 0;
                ed.duration_ms = ed.transcript.timeline_end().saturating_add(1000);
            }
            s.editor.audio_request = Some(request.clone());
            s.editor.message = "Loading audio...".into();
            s.editor.changed();
            s.config.audio.preferred_output_device.clone()
        };
        std::thread::spawn(move || {
            let probed = st_audio::decode::probe_audio_streams(&path);
            if probed.as_ref().is_some_and(Vec::is_empty) {
                let mut s = state.lock();
                let ed = &mut s.editor;
                if ed
                    .audio_request
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &request))
                {
                    ed.audio_request = None;
                    ed.message = "No audio stream. Previewing silently.".into();
                    ed.changed();
                    s.notify_ui();
                }
                return;
            }
            let streams = probed.unwrap_or_default();
            let result = if streams.len() > 1 || index > 0 {
                st_audio::decode_audio_stream(&path, index)
            } else {
                st_audio::decode_file_to_16khz_mono(&path)
            };
            let mut player = AudioPlayer::new();
            let loaded = result.map(|dec| {
                let ready = player.load_pcm(&dec.pcm_16khz, dec.sample_rate, device.as_deref());
                (dec, ready)
            });
            let mut s = state.lock();
            let ed = &mut s.editor;
            if !ed
                .audio_request
                .as_ref()
                .is_some_and(|r| Arc::ptr_eq(r, &request))
            {
                return;
            }
            ed.audio_request = None;
            match loaded {
                Ok((dec, ready)) => {
                    ed.player.pause();
                    ed.audio_loaded = ready.is_ok();
                    ed.message = ready.err().unwrap_or_default();
                    ed.player = player;
                    if ed.clock.is_some() && ed.audio_loaded && !ed.muted {
                        ed.player.seek_ms(ed.playhead_ms);
                        ed.player.play();
                    }
                    ed.streams = streams;
                    ed.audio_index = index;
                    ed.media_filename = path.file_name().map(|n| n.to_string_lossy().into_owned());
                    ed.waveform_peaks = dec.peaks;
                    ed.duration_ms = dec.duration_ms.max(ed.video_duration_ms).max(1000);
                }
                Err(e) => ed.message = format!("Audio unavailable: {e}"),
            }
            ed.changed();
            let ready = ed.audio_loaded;
            let streams = ed.streams.len();
            if ready {
                s.log_event(
                    "INFO",
                    "editor",
                    &format!("Audio ready · {streams} streams"),
                );
            } else {
                s.log_event(
                    "WARN",
                    "editor",
                    "Audio unavailable. Using the subtitle playback clock.",
                );
            }
            s.notify_ui();
        });
    }

    /// Called on a worker. Keep serialization and project file writes outside the UI lock.
    pub fn save_editor_snapshot(state: &Arc<Mutex<Self>>, tr: &Transcript) -> Result<(), String> {
        let (previous, dir, duration) = {
            let s = state.lock();
            let previous = s
                .active_editor_project_id
                .as_ref()
                .map(|id| {
                    s.media_projects
                        .iter()
                        .find(|p| &p.id == id)
                        .cloned()
                        .ok_or_else(|| "Project no longer exists.".to_owned())
                })
                .transpose()?;
            (
                previous,
                s.paths.exports_dir.join("projects"),
                s.editor.duration_ms,
            )
        };
        let now = chrono::Utc::now().to_rfc3339();
        let mut project = previous.unwrap_or_else(|| MediaProject {
            import_path: None,
            source_sha256: None,
            batch_run: tr.batch_run.clone(),
            id: format!("proj-{}", Transcript::new("", "").id.simple()),
            title: tr.title.clone(),
            source_lang: tr.source_language.clone(),
            target_lang: tr.target_language.clone(),
            media_path: None,
            subtitle_json_path: None,
            exported_paths: vec![],
            asr_engine: "Editor".into(),
            translator: tr.translator_id.clone(),
            diarized: false,
            speaker_count: 0,
            cue_count: 0,
            duration_ms: 0,
            favorite: false,
            status: MediaProjectStatus::Unreviewed,
            tags: vec![],
            notes: String::new(),
            created_at: now.clone(),
            updated_at: now.clone(),
            last_opened_at: None,
        });
        let dest = dir.join(format!("{}.json", project.id));
        let temp = dest.with_extension("json.tmp");
        let raw = serde_json::to_vec_pretty(tr).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&temp, raw))
            .and_then(|_| std::fs::rename(&temp, &dest))
            .map_err(|e| e.to_string())?;
        project.subtitle_json_path = Some(dest.display().to_string());
        project.title = tr.title.clone();
        project.source_lang = tr.source_language.clone();
        project.target_lang = tr.target_language.clone();
        if tr.translator_id.is_some() {
            project.translator = tr.translator_id.clone();
        }
        if tr.batch_run.is_some() {
            project.batch_run = tr.batch_run.clone();
        }
        project.media_path = tr.media_path.clone();
        project.cue_count = tr.segments.len();
        project.speaker_count = tr.speakers.len();
        project.diarized = !tr.speakers.is_empty();
        project.duration_ms = duration;
        project.updated_at = now.clone();
        let mut s = state.lock();
        s.db.as_ref()
            .ok_or("Hub database unavailable.")?
            .upsert_media_project(&project)
            .map_err(|e| e.to_string())?;
        s.active_editor_project_id = Some(project.id.clone());
        s.editor.synced_updated_at = Some(now);
        s.editor.external_update_notice = None;
        s.update_project_list(project);
        s.notify_ui();
        Ok(())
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
        self.history_sessions.clear();
        self.expanded_history_session_ids.clear();
        self.selected_history_session_id = None;
        self.history_modal_session_id = None;
        self.selected_history_id = None;
    }

    pub fn relocate_base_dir(&mut self, new_base: PathBuf) -> Result<(), String> {
        let new_paths = AppPaths::set_base_dir(&new_base).map_err(|e| e.to_string())?;
        self.paths = new_paths.clone();
        self.db = AppDatabase::open(&new_paths.db_file()).ok();
        self.registry =
            ModelRegistry::load(new_paths.user_models_file(), new_paths.models_dir.clone());
        self.refresh_runtime_packs();
        self.save_all();
        self.set_notice(
            InfoSeverity::Success,
            format!(
                "Base data directory switched to {}",
                new_paths.base_dir.display()
            ),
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

    fn find_rust_runtimes(
        dir: &std::path::Path,
        mode: st_core::RuntimeResolutionMode,
    ) -> std::collections::HashMap<st_core::RustEngine, PathBuf> {
        st_core::RustEngine::ALL
            .into_iter()
            .filter_map(|e| st_models::rust_asr::locate(e, dir, mode).map(|p| (e, p)))
            .collect()
    }

    pub fn refresh_runtime_packs(&mut self) {
        self.kyutai = st_models::kyutai::Availability::inspect(&self.paths.runtimes_dir);
        self.rust_runtimes = Self::find_rust_runtimes(
            &self.paths.runtimes_dir,
            self.config.runtime_resolution_mode,
        );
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
        self.runtime_logs
            .push_back(format!("[{ts}] {}", msg.into()));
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
            .unwrap_or_else(|| self.profiles.active_asr().is_none_or(|a| a.enable_vad))
    }

    /// Effective Word Alignment setting (runtime override wins over saved profile default).
    pub fn effective_word_alignment(&self) -> bool {
        self.runtime_asr_overrides
            .enable_forced_alignment
            .unwrap_or_else(|| {
                self.profiles
                    .active_asr()
                    .is_some_and(|a| a.enable_forced_alignment)
            })
    }

    /// Effective Speaker Diarization setting (runtime override wins over saved profile default).
    pub fn effective_diarization(&self) -> bool {
        self.runtime_asr_overrides
            .enable_diarization
            .unwrap_or_else(|| {
                self.profiles
                    .active_asr()
                    .is_some_and(|a| a.enable_diarization)
            })
    }

    pub(crate) fn partial(
        &mut self,
        input: Option<st_core::AudioCaptureMode>,
        text: Option<String>,
        translated: bool,
    ) {
        use st_core::AudioCaptureMode::*;
        if let Some(mode) = input {
            let index = usize::from(mode == SystemLoopback);
            self.split_partials[index] = text;
            let lines = ["Mic", "Speaker"]
                .into_iter()
                .zip(&self.split_partials)
                .filter_map(|(name, text)| text.as_ref().map(|line| format!("{name} · {line}")))
                .collect::<Vec<_>>()
                .join("\n");
            self.live_partial_text = (!lines.is_empty()).then_some(lines);
        } else {
            self.split_partials = [None, None];
            self.live_partial_text = text;
        }
        self.live_partial_translated = if translated {
            self.live_partial_text.clone()
        } else {
            None
        };
    }

    pub fn clear_live_subtitles(&mut self) {
        self.live_transcript.segments.clear();
        self.live_transcript.speakers.clear();
        self.partial(None, None, false);
        self.editing_speaker_id = None;
        self.diarizer_reset_gen.fetch_add(1, Ordering::Relaxed);
        let _ = self.subtitle_broadcast.send(String::new());
        self.push_log("INFO", "st_ui::overlay", "Cleared live subtitles");
        self.notify_ui();
    }

    /// CPAL may pump Windows messages during endpoint discovery, start and teardown.
    /// Sequence transitions on the blocking pool, never inside a GPUI event or render.
    pub(crate) fn change_audio_device(
        &mut self,
        open: impl FnOnce(CancellationToken) + Send + 'static,
    ) {
        self.device_cancel.cancel();
        self.device_cancel = CancellationToken::new();
        let cancel = self.device_cancel.clone();
        let previous = self.device_task.take();
        let old_capture = self.capture_handle.take();
        let old_meter = self.monitor_handle.take();
        self.is_monitoring = false;
        self.device_task = Some(self.tokio_rt.spawn(async move {
            if let Some(previous) = previous {
                let _ = previous.await;
            }
            let result = tokio::task::spawn_blocking(move || {
                drop((old_capture, old_meter));
                if !cancel.is_cancelled() {
                    open(cancel);
                }
            })
            .await;
            if let Err(error) = result {
                tracing::error!(%error, "Audio device change failed");
            }
        }));
    }

    pub fn refresh_hardware(state: &Arc<Mutex<Self>>) {
        let state = state.clone();
        let (rt, dir, mode) = {
            let s = state.lock();
            (
                s.tokio_rt.clone(),
                s.paths.runtimes_dir.clone(),
                s.config.runtime_resolution_mode,
            )
        };
        rt.spawn_blocking(move || {
            let devices = list_audio_devices();
            let packs = inspect_runtime_packs_full(
                &dir,
                mode,
                st_asr::WHISPER_CPP_ENABLED,
                st_asr::ONNX_ENABLED,
            );
            let mut s = state.lock();
            if s.quitting {
                return;
            }
            if s.paths.runtimes_dir == dir && s.config.runtime_resolution_mode == mode {
                s.runtime_packs = packs;
            }
            s.audio_devices = devices;
            s.telemetry_snapshot = s.telemetry.snapshot();
            let policy = s.config.performance.clone();
            s.perf_snapshot = s.worker_manager.sample_now(&policy);
            s.notify_ui();
        });
    }

    pub fn asr_readiness_reason(&self) -> Option<String> {
        let Some(active) = self.profiles.active_asr() else {
            return Some(
                "No ASR profile configured yet. Add a profile and download a model in Settings → STT / ASR.".into(),
            );
        };
        if active.backend != AsrBackendTab::CloudOpenAi && active.runtime_pack_id.trim().is_empty()
        {
            return Some(format!(
                "Select a runtime for '{}' in Settings → STT / ASR before starting capture.",
                active.name
            ));
        }
        if active.backend == AsrBackendTab::WhisperCpp
            && !st_asr::WHISPER_CPP_ENABLED
            && !self.asr_profile_runtime_ready(active)
        {
            return Some(format!(
                "Install the selected whisper.cpp runtime ({}) in Settings → STT / ASR → whisper.cpp.",
                active.runtime_pack_id
            ));
        }
        if active.backend == AsrBackendTab::OnnxLocal {
            if !self
                .registry
                .spec(&active.model_id)
                .is_some_and(|s| s.runtime.is_onnx_asr())
            {
                return Some("Select an ONNX speech model in Settings → STT / ASR.".into());
            }
            if !self.onnx_asr_ready(&active.params) {
                let pack = st_models::sherpa::Provider::selected(&active.params).pack();
                return Some(format!(
                    "Set up {} in Settings → STT / ASR → ONNX.",
                    pack.display_name()
                ));
            }
        }
        if !matches!(
            active.params.device,
            st_core::ComputeDevice::Cpu | st_core::ComputeDevice::Auto
        ) && let Some(st_core::ModelRuntime::RustAsr(engine)) = self
            .registry
            .spec(&active.model_id)
            .map(|spec| &spec.runtime)
            && self.cpu_only_pack(*engine)
        {
            if *engine == st_core::RustEngine::Kyutai {
                return Some("Kyutai GPU support is unavailable. Choose CPU or set up the GPU in Settings → STT / ASR → Kyutai.".into());
            }
            return Some("This speech runtime uses CPU. Choose CPU or import a GPU build in Settings → STT / ASR.".into());
        }
        let ready = self.ready_asr_profiles();
        if ready.is_empty() {
            return Some(
                "No ASR engine ready yet. Download a local model or test a Cloud API endpoint in Settings -> STT / ASR.".into(),
            );
        }
        let asr = active;
        if asr.backend == AsrBackendTab::CloudOpenAi {
            if !asr.verified {
                return Some(format!(
                    "Test connection for '{}' in Settings -> STT / ASR before starting capture.",
                    asr.name
                ));
            }
            return None;
        }
        let Some(model) = self.registry.get(&asr.model_id) else {
            return Some(format!(
                "Model '{}' is missing from the catalog.",
                asr.model_id
            ));
        };
        if let st_core::ModelRuntime::RustAsr(engine) = model.spec.runtime
            && !self.rust_runtimes.contains_key(&engine)
        {
            if engine == st_core::RustEngine::Kyutai {
                return Some(
                    "The bundled Kyutai worker is missing. Reinstall Speech Translate.".into(),
                );
            }
            return Some(format!(
                "Install {} under Settings → STT / ASR.",
                engine.label()
            ));
        }
        if !model.state.is_ready() {
            return Some(format!(
                "Download '{}' in Settings -> STT / ASR before starting capture.",
                model.spec.display_name
            ));
        }
        None
    }

    pub fn capture_guards(&self) -> [crate::fluent::ActionGuard; 3] {
        use crate::fluent::ActionGuard;
        use st_core::AudioCaptureMode as Mode;
        [
            (
                Mode::Microphone,
                "Transcribe microphone",
                "Stop microphone capture",
            ),
            (
                Mode::SystemLoopback,
                "Transcribe system audio",
                "Stop system audio capture",
            ),
            (
                Mode::Both,
                "Transcribe microphone and speaker together",
                "Stop both inputs",
            ),
        ]
        .map(|(mode, start, stop)| {
            if self.is_recording {
                if self.config.capture_mode == mode {
                    ActionGuard::ready(stop)
                } else {
                    ActionGuard::disabled("Stop the current recording before switching sources")
                }
            } else if let Some(reason) = self.capture_readiness_reason(mode) {
                ActionGuard::disabled(reason)
            } else {
                ActionGuard::ready(start)
            }
        })
    }

    pub fn capture_readiness_reason(&self, mode: st_core::AudioCaptureMode) -> Option<String> {
        if let Some(asr_reason) = self.asr_readiness_reason() {
            return Some(asr_reason);
        }
        if self
            .profiles
            .active_asr()
            .is_some_and(|a| a.backend.engine().is_some())
            && self.config.enable_translate
            && self
                .resolve_translator_by_id(&self.profiles.active_translator_profile_id)
                .0
                == st_core::TranslatorKind::WhisperNativeToEnglish
        {
            return Some("Choose a separate translator for this speech engine.".into());
        }
        use st_audio::AudioDeviceKind as Kind;
        use st_core::AudioCaptureMode as Mode;
        let available = |kind, preferred: Option<&str>| {
            self.audio_devices
                .iter()
                .any(|d| d.kind == kind && preferred.is_none_or(|p| p == d.name || p == d.id))
        };
        let cfg = &self.config.audio;
        if mode != Mode::SystemLoopback
            && !available(Kind::Microphone, cfg.preferred_mic_device.as_deref())
        {
            return Some("Select an available microphone or refresh devices.".into());
        }
        if mode != Mode::Microphone
            && !available(
                Kind::SystemLoopback,
                cfg.preferred_loopback_device.as_deref(),
            )
        {
            return Some("Select a speaker loopback or monitor input and refresh devices.".into());
        }
        None
    }
}
