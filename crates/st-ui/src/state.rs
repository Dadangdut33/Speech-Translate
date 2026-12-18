use chrono::Local;
use parking_lot::Mutex;
use st_audio::{AudioCaptureHandle, AudioDeviceInfo, AudioPlayer, list_audio_devices};
use st_core::{
    AppConfig, AppPaths, AsrBackendTab, HallucinationFilter, ProfileStore, Segment, Transcript,
    TranslatorTab,
};
use st_models::{DownloadProgress, HardwareTelemetry, ModelRegistry, TelemetrySnapshot};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

/// Top-level pages matching Screen Translate v3.8.0's clean left rail.
/// Note: Subtitle Editor opens as its own dedicated video-editor window (`SubtitleEditorWindow`)!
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

/// Nested inner sidebar inside Settings (matching Images #8–#16 of Screen Translate v3.8.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Appearance,
    AudioVad,
    SpeechAsr,
    Translation,
    TtsS2s,
    Proxy,
    Hotkeys,
    Overlays,
    IpcBridge,
    Storage,
    HardwareDebug,
}

/// Active open ComboBox popup (ensures only one floating Fluent dropdown is open at a time).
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

#[derive(Debug, Clone)]
pub struct HistoryRecord {
    pub id: usize,
    pub from_lang: String,
    pub to_lang: String,
    pub asr_engine: String,
    pub translator: String,
    pub query: String,
    pub result: String,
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
        let mut s1 = Segment::new(500, 3400, "Import an audio/video file and pair it with any subtitle or batch output.");
        s1.speaker_id = Some("SPEAKER_00".into());
        s1.translated_text = Some("音声/動画ファイルをインポートし、字幕またはバッチ結果と同期できます。".into());
        let mut s2 = Segment::new(3800, 7200, "Click anywhere on the waveform timeline to seek, split, merge, or nudge timings.");
        s2.speaker_id = Some("SPEAKER_01".into());
        s2.translated_text = Some("波形タイムラインをクリックしてシーク、分割、結合、タイミング微調整が可能です。".into());
        let mut s3 = Segment::new(7600, 11400, "Export cleanly to SRT, VTT, ASS, LRC, or JSON.");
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
    pub config: AppConfig,
    pub profiles: ProfileStore,
    pub registry: ModelRegistry,
    pub telemetry: HardwareTelemetry,
    pub telemetry_snapshot: TelemetrySnapshot,
    pub hallucination_filter: HallucinationFilter,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub capture_handle: Option<AudioCaptureHandle>,
    pub recording_cancel: Option<CancellationToken>,
    pub is_recording: bool,
    pub live_transcript: Transcript,
    pub history: Vec<HistoryRecord>,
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
    // Settings UI state
    pub settings_section: SettingsSection,
    pub settings_asr_tab: AsrBackendTab,
    pub settings_tl_tab: TranslatorTab,
    pub settings_selected_asr_profile_id: String,
    pub settings_selected_tl_profile_id: String,
    pub settings_web_provider: String,
    pub open_dropdown: Option<OpenDropdown>,
    pub deepl_quota_status: String,
    pub deepl_quota_fraction: f32,
}

impl AppState {
    pub fn init(tokio_rt: tokio::runtime::Handle) -> Arc<Mutex<Self>> {
        let initial_paths = AppPaths::resolve(None, None);
        let _ = initial_paths.ensure_dirs();
        let config = AppConfig::load_or_create(&initial_paths.config_file());
        let paths = config.paths();
        let _ = paths.ensure_dirs();

        let profiles = ProfileStore::load_or_create(&paths.profiles_file());
        let registry = ModelRegistry::load(paths.user_models_file(), paths.models_dir.clone());
        let mut telemetry = HardwareTelemetry::new();
        let telemetry_snapshot = telemetry.snapshot();
        let audio_devices = list_audio_devices();
        let (subtitle_broadcast, _) = broadcast::channel(64);
        let (ui_tx, ui_rx) = mpsc::unbounded_channel();

        let sel_asr = profiles.active_asr_profile_id.clone();
        let sel_tl = profiles.active_translator_profile_id.clone();

        let mut logs = VecDeque::with_capacity(400);
        logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: "INFO".into(),
            target: "st_app::init".into(),
            message: format!(
                "Speech Translate v2.0.0 ready • Models: {} • {}",
                paths.models_dir.display(),
                telemetry_snapshot.status_pill_text()
            ),
        });
        logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: "DEBUG".into(),
            target: "st_models::registry".into(),
            message: format!(
                "Loaded {} ASR profiles, {} Translator profiles, {} catalog models",
                profiles.asr_profiles.len(),
                profiles.translator_profiles.len(),
                registry.list(None).len()
            ),
        });

        Arc::new(Mutex::new(Self {
            tokio_rt,
            ui_tx,
            ui_rx: Some(ui_rx),
            paths,
            config,
            profiles,
            registry,
            telemetry,
            telemetry_snapshot,
            hallucination_filter: HallucinationFilter::default_builtin(),
            audio_devices,
            capture_handle: None,
            recording_cancel: None,
            is_recording: false,
            live_transcript: Transcript::new("Live Session", "auto"),
            history: Vec::new(),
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
            settings_tl_tab: TranslatorTab::DeepL,
            settings_selected_asr_profile_id: sel_asr,
            settings_selected_tl_profile_id: sel_tl,
            settings_web_provider: "google".into(),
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
    }

    pub fn clear_live_subtitles(&mut self) {
        self.live_transcript.segments.clear();
        let _ = self.subtitle_broadcast.send(String::new());
        self.push_log("INFO", "st_ui::overlay", "Cleared live subtitles (#85)");
        self.notify_ui();
    }

    pub fn refresh_hardware(&mut self) {
        self.telemetry_snapshot = self.telemetry.snapshot();
        self.audio_devices = list_audio_devices();
        self.notify_ui();
    }
}
