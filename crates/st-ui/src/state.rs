use chrono::Local;
use parking_lot::Mutex;
use st_audio::{AudioCaptureHandle, AudioDeviceInfo, AudioPlayer, list_audio_devices};
use st_core::{
    AppConfig, AppDatabase, AppPaths, AsrBackendTab, CustomTask, HallucinationFilter,
    HallucinationFilterPack, HistoryEntry, OverlayToolbarItem, ProfileStore, Segment, Transcript,
    TranslatorTab,
};
use st_models::{
    DownloadProgress, HardwareTelemetry, ModelRegistry, PerformanceSnapshot, RuntimePackInfo,
    TelemetrySnapshot, WorkerManager, inspect_runtime_packs,
};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

/// Top-level pages in the collapsible left rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavPage {
    Transcribe,
    BatchFiles,
    SpeechToSpeech,
    History,
    Log,
    About,
    Settings,
}

impl NavPage {
    /// Slot index for the top 5 main pages so the sliding cyan nav indicator glides smoothly.
    pub fn top_slot_index(self) -> Option<usize> {
        match self {
            Self::Transcribe => Some(0),
            Self::BatchFiles => Some(1),
            Self::SpeechToSpeech => Some(2),
            Self::History => Some(3),
            Self::Log => Some(4),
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
    AudioVad,
    SpeechAsr,
    HallucinationFilters,
    Translation,
    TtsS2s,
    Proxy,
    Hotkeys,
    Overlays,
    OverlayToolbar,
    CustomTasks,
    IpcBridge,
    Performance,
    Storage,
    HardwareDebug,
}

/// Active open floating dropdown popup (strictly one open at a time, rendered via GPUI `deferred`).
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
}

#[derive(Debug, Clone)]
pub struct BatchQueueItem {
    pub path: String,
    pub status: String,
    pub segments_count: usize,
}

/// Session history item synced with SQLite `history` table.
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
}

pub const LANGUAGES: &[(&str, &str)] = &[
    ("auto", "[AUTO] Auto Detect"),
    ("en", "[EN] English"),
    ("ja", "[JA] Japanese"),
    ("id", "[ID] Indonesian"),
    ("zh", "[ZH] Chinese"),
    ("ko", "[KO] Korean"),
    ("es", "[ES] Spanish"),
    ("fr", "[FR] French"),
    ("de", "[DE] German"),
    ("ru", "[RU] Russian"),
    ("pt", "[PT] Portuguese"),
    ("it", "[IT] Italian"),
    ("nl", "[NL] Dutch"),
    ("ar", "[AR] Arabic"),
    ("hi", "[HI] Hindi"),
    ("vi", "[VI] Vietnamese"),
    ("th", "[TH] Thai"),
    ("tr", "[TR] Turkish"),
    ("pl", "[PL] Polish"),
    ("uk", "[UK] Ukrainian"),
];

pub fn language_display(code: &str) -> String {
    LANGUAGES
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(code))
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| format!("[{}] {code}", code.to_uppercase()))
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
        let mut demo = Transcript::new("Untitled Subtitle Project", "en");
        demo.target_language = Some("ja".into());
        demo.ensure_speaker("SPEAKER_00");
        demo.ensure_speaker("SPEAKER_01");
        let mut s1 = Segment::new(
            500,
            3400,
            "Import an audio or video file and pair it with any subtitle or batch output.",
        );
        s1.speaker_id = Some("SPEAKER_00".into());
        s1.translated_text =
            Some("音声または動画ファイルをインポートし、字幕やバッチ結果と同期できます。".into());
        let mut s2 = Segment::new(
            3800,
            7200,
            "Click anywhere on the waveform timeline to seek, split, merge, or nudge timings.",
        );
        s2.speaker_id = Some("SPEAKER_01".into());
        s2.translated_text =
            Some("波形タイムラインをクリックしてシーク、分割、結合、タイミング微調整が可能です。".into());
        let mut s3 = Segment::new(
            7600,
            11400,
            "Export cleanly to SRT, VTT, ASS, LRC, or JSON.",
        );
        s3.speaker_id = Some("SPEAKER_00".into());
        s3.translated_text = Some("SRT・VTT・ASS・LRC・JSON形式でエクスポートできます。".into());
        demo.segments = vec![s1, s2, s3];

        let peaks: Vec<f32> = (0..240)
            .map(|i| {
                let x = i as f32 * 0.19;
                ((x.sin().abs() * 0.65) + ((x * 2.9).cos().abs() * 0.28)).clamp(0.06, 0.96)
            })
            .collect();

        Self {
            transcript: demo,
            media_filename: None,
            waveform_peaks: peaks,
            duration_ms: 12_500,
            playhead_ms: 500,
            selected_index: Some(0),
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
    pub runtime_packs: Vec<RuntimePackInfo>,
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
    // Settings & interactive UI state
    pub settings_section: SettingsSection,
    pub settings_asr_tab: AsrBackendTab,
    pub settings_tl_tab: TranslatorTab,
    pub settings_selected_asr_profile_id: String,
    pub settings_selected_tl_profile_id: String,
    pub settings_web_provider: String,
    pub web_probe_status: String,
    pub selected_hallucination_pack_id: String,
    pub editing_toolbar_item_id: Option<String>,
    pub editing_toolbar_modal_tab: u8,
    pub selected_custom_task_id: Option<String>,
    pub open_dropdown: Option<OpenDropdown>,
    pub deepl_quota_status: String,
    pub deepl_quota_fraction: f32,
}

impl AppState {
    pub fn init(tokio_rt: tokio::runtime::Handle) -> Arc<Mutex<Self>> {
        let initial_paths = AppPaths::resolve(None, None);
        let _ = initial_paths.ensure_dirs();
        let db = AppDatabase::open(&initial_paths.db_file()).ok();

        let config = db
            .as_ref()
            .and_then(|d| d.load_config().ok().flatten())
            .unwrap_or_else(|| AppConfig::load_or_create(&initial_paths.config_file()));
        let paths = config.paths();
        let _ = paths.ensure_dirs();

        let profiles = ProfileStore::load_or_create(&paths.profiles_file());
        let registry = ModelRegistry::load(paths.user_models_file(), paths.models_dir.clone());
        let runtime_packs = inspect_runtime_packs(&paths.runtimes_dir);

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
            .unwrap_or_else(|| "global-whisper".into());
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
        logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: "DEBUG".into(),
            target: "st_models::registry".into(),
            message: format!(
                "Loaded {} ASR profiles, {} Translator profiles, {} hallucination packs, {} catalog models",
                profiles.asr_profiles.len(),
                profiles.translator_profiles.len(),
                hallucination_packs.len(),
                registry.list(None).len()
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
            runtime_packs,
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
            settings_section: SettingsSection::SpeechAsr,
            settings_asr_tab: AsrBackendTab::WhisperCpp,
            settings_tl_tab: TranslatorTab::WebTranslators,
            settings_selected_asr_profile_id: sel_asr,
            settings_selected_tl_profile_id: sel_tl,
            settings_web_provider: "google".into(),
            web_probe_status: "Select any of the 39 free zero-key web providers and click Test.".into(),
            selected_hallucination_pack_id: sel_pack,
            editing_toolbar_item_id: None,
            editing_toolbar_modal_tab: 0,
            selected_custom_task_id: sel_task,
            open_dropdown: None,
            deepl_quota_status: "Not checked yet — click Test connection / Refresh quota".into(),
            deepl_quota_fraction: 0.0,
        }))
    }

    pub fn notify_ui(&self) {
        let _ = self.ui_tx.send(UiEvent::Refresh);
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
        self.push_log(lvl, "st_ui", msg.clone());
        self.notice = Some(BannerNotice {
            severity,
            message: msg,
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

    /// Relocates the entire `{base_dir}` hierarchy cleanly, opening SQLite in the new base directory.
    pub fn relocate_base_dir(&mut self, new_base: PathBuf) -> Result<(), String> {
        let new_paths = AppPaths::set_base_dir(&new_base).map_err(|e| e.to_string())?;
        self.paths = new_paths.clone();
        self.db = AppDatabase::open(&new_paths.db_file()).ok();
        self.registry = ModelRegistry::load(new_paths.user_models_file(), new_paths.models_dir.clone());
        self.runtime_packs = inspect_runtime_packs(&new_paths.runtimes_dir);
        self.save_all();
        self.set_notice(
            InfoSeverity::Success,
            format!("Base data directory switched to {}", new_paths.base_dir.display()),
        );
        Ok(())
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
        self.runtime_packs = inspect_runtime_packs(&self.paths.runtimes_dir);
        self.perf_snapshot = self.worker_manager.sample_now(&self.config.performance);
        self.notify_ui();
    }

    /// Action-readiness helper: checks if the active ASR profile can run right now.
    pub fn asr_readiness_reason(&self) -> Option<String> {
        let asr = self.profiles.active_asr();
        let Some(model) = self.registry.get(&asr.model_id) else {
            return Some(format!("Model '{}' is missing from the registry.", asr.model_id));
        };
        if model.spec.runtime.is_local() && !model.state.is_ready() {
            return Some(format!(
                "Download '{}' in Settings -> Speech & ASR before starting capture.",
                model.spec.display_name
            ));
        }
        None
    }

    /// Action-readiness helper: checks if audio input devices exist for the given capture mode.
    pub fn capture_readiness_reason(&self, mode: st_core::AudioCaptureMode) -> Option<String> {
        if let Some(asr_reason) = self.asr_readiness_reason() {
            return Some(asr_reason);
        }
        let has_dev = match mode {
            st_core::AudioCaptureMode::Microphone => self
                .audio_devices
                .iter()
                .any(|d| d.kind == st_audio::AudioDeviceKind::Microphone),
            st_core::AudioCaptureMode::SystemLoopback => self
                .audio_devices
                .iter()
                .any(|d| d.kind == st_audio::AudioDeviceKind::SystemLoopback || d.kind == st_audio::AudioDeviceKind::Output),
        };
        if !has_dev {
            return Some(format!("No audio device detected for {mode:?}. Click Refresh to rescan."));
        }
        None
    }
}
