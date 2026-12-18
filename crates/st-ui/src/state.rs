use chrono::Local;
use parking_lot::Mutex;
use st_audio::{AudioCaptureHandle, AudioDeviceInfo, AudioPlayer, list_audio_devices};
use st_core::{
    AppConfig, AppPaths, HallucinationFilter, ModelKind, ProfileStore, Segment, Transcript,
};
use st_models::{DownloadProgress, HardwareTelemetry, ModelRegistry, TelemetrySnapshot};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavPage {
    LiveStudio,
    BatchFiles,
    SubtitleEditor,
    SpeechToSpeech,
    ModelHub,
    TelemetryLogs,
    Settings,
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
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub message: String,
}

/// Event-driven notifications pushed from Tokio workers, IPC, and downloads to GPUI.
#[derive(Debug, Clone)]
pub enum UiEvent {
    Refresh,
    RecordStart,
    RecordStop,
    RecordToggle,
    ToggleOverlay,
}

pub struct EditorState {
    pub transcript: Transcript,
    pub waveform_peaks: Vec<f32>,
    pub duration_ms: u64,
    pub playhead_ms: u64,
    pub selected_index: Option<usize>,
    pub undo_stack: Vec<Transcript>,
    pub redo_stack: Vec<Transcript>,
    pub player: AudioPlayer,
    pub audio_loaded: bool,
}

impl Default for EditorState {
    fn default() -> Self {
        let mut demo = Transcript::new("Sample Realignment Session", "en");
        demo.target_language = Some("id".into());
        demo.ensure_speaker("SPEAKER_00");
        demo.ensure_speaker("SPEAKER_01");
        let mut s1 = Segment::new(500, 3400, "Welcome to Speech-Translate v2 built in Rust and GPUI.");
        s1.speaker_id = Some("SPEAKER_00".into());
        s1.translated_text = Some(
            "Selamat datang di Speech-Translate v2 yang dibangun dengan Rust dan GPUI.".into(),
        );
        let mut s2 = Segment::new(3600, 7100, "Drag cues, nudge timestamps, or auto-align with WhisperX.");
        s2.speaker_id = Some("SPEAKER_01".into());
        s2.translated_text = Some(
            "Geser cue, atur stempel waktu, atau selaraskan otomatis dengan WhisperX.".into(),
        );
        let mut s3 = Segment::new(7500, 11200, "Export cleanly to SRT, VTT, ASS, LRC, or JSON.");
        s3.speaker_id = Some("SPEAKER_00".into());
        s3.translated_text = Some("Ekspor bersih ke SRT, VTT, ASS, LRC, atau JSON.".into());
        demo.segments = vec![s1, s2, s3];

        let peaks: Vec<f32> = (0..180)
            .map(|i| {
                let x = i as f32 * 0.23;
                ((x.sin().abs() * 0.65) + ((x * 2.7).cos().abs() * 0.25)).clamp(0.08, 0.95)
            })
            .collect();

        Self {
            transcript: demo,
            waveform_peaks: peaks,
            duration_ms: 12_000,
            playhead_ms: 500,
            selected_index: Some(0),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            player: AudioPlayer::new(),
            audio_loaded: false,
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

/// Central application state shared across GPUI views, IPC, Hotkeys, and async Tokio workers.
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
    pub batch_queue: Vec<BatchQueueItem>,
    pub batch_running: bool,
    pub batch_cancel: Option<CancellationToken>,
    pub editor: EditorState,
    pub active_downloads: BTreeMap<String, DownloadProgress>,
    pub download_cancels: BTreeMap<String, CancellationToken>,
    pub logs: VecDeque<LogEntry>,
    pub notice: Option<BannerNotice>,
    pub subtitle_broadcast: broadcast::Sender<String>,
    pub model_hub_tab: Option<ModelKind>,
    pub show_profiles_tab: bool,
    pub inspecting_model_id: Option<String>,
    pub custom_model_runtime_idx: usize,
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

        let mut logs = VecDeque::with_capacity(256);
        logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: "INFO".into(),
            message: format!(
                "Speech-Translate v2 initialized • Models dir: {} • Telemetry: {}",
                paths.models_dir.display(),
                telemetry_snapshot.status_pill_text()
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
            batch_queue: Vec::new(),
            batch_running: false,
            batch_cancel: None,
            editor: EditorState::default(),
            active_downloads: BTreeMap::new(),
            download_cancels: BTreeMap::new(),
            logs,
            notice: None,
            subtitle_broadcast,
            model_hub_tab: None,
            show_profiles_tab: false,
            inspecting_model_id: None,
            custom_model_runtime_idx: 0,
        }))
    }

    pub fn notify_ui(&self) {
        let _ = self.ui_tx.send(UiEvent::Refresh);
    }

    pub fn push_log(&mut self, level: &str, msg: impl Into<String>) {
        let message = msg.into();
        if self.logs.len() >= 300 {
            self.logs.pop_front();
        }
        self.logs.push_back(LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: level.to_string(),
            message,
        });
    }

    pub fn set_notice(&mut self, severity: InfoSeverity, message: impl Into<String>) {
        let msg = message.into();
        let lvl = match severity {
            InfoSeverity::Info => "INFO",
            InfoSeverity::Success => "INFO",
            InfoSeverity::Warning => "WARN",
            InfoSeverity::Error => "ERROR",
        };
        self.push_log(lvl, msg.clone());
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
        self.push_log("INFO", "Cleared live subtitles (#85)");
        self.notify_ui();
    }

    pub fn refresh_hardware(&mut self) {
        self.telemetry_snapshot = self.telemetry.snapshot();
        self.audio_devices = list_audio_devices();
        self.notify_ui();
    }
}
