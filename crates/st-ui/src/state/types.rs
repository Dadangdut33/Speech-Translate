use super::AppState;
use st_core::{HistoryEntry, MediaProjectStatus, Transcript};
use std::path::PathBuf;
use std::sync::Arc;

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
    pub diarization_method: st_core::DiarizationMethod,
    pub vad: bool,
    pub align: bool,
    pub formats: Vec<st_core::ExportFormat>,
    pub language: String,
}

impl BatchOptions {
    pub fn from_state(s: &AppState) -> Self {
        let diarization_method = s
            .profiles
            .active_asr()
            .map(|p| p.diarization.method)
            .unwrap_or_default();
        Self {
            asr_profile: s.profiles.active_asr_profile_id.clone(),
            translator_profile: s.profiles.active_translator_profile_id.clone(),
            max_words_per_line: 0,
            target: s.config.target_language.clone(),
            output: None,
            translate: s.config.enable_translate,
            diarize: s.effective_diarization(),
            diarization_method,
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
    /// Measured per-file completion fraction in `0.0..=1.0` for Batch Process progress bars.
    pub progress: f32,
    /// Latest fine-grained stage message shown alongside the card progress bar while running.
    pub progress_detail: String,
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
    SelectReadyAsr(String),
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
    OpenReprocessWindow(String),
    ShowBatchProcessPage,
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

/// Modal dialog listing all supported languages for a model or translator row.
#[derive(Clone, Debug)]
pub struct ModelLanguagesModal {
    pub title: String,
    pub subtitle: String,
    pub languages: Vec<st_core::LanguageEntry>,
}
