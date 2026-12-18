use serde::{Deserialize, Serialize};

/// Actions that can be placed on the customizable floating Subtitle Overlay toolbar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OverlayToolbarAction {
    DragHandle,
    ModeSwitch,
    RecordMic,
    RecordSpeaker,
    ToggleTranslate,
    ToggleS2s,
    ClearSubtitles,
    CopyOriginal,
    CopyTranslated,
    SourceLanguage,
    TargetLanguage,
    SwapLanguages,
    ToggleClickThrough,
    TogglePin,
    LockPosition,
    OpenMainWindow,
    OpenSettings,
    HideOverlay,
    FlexibleSpacer,
    DividerLine,
    RunCustomTask { task_id: String },
}

impl OverlayToolbarAction {
    pub fn label(&self) -> String {
        match self {
            Self::DragHandle => "Drag Handle".into(),
            Self::ModeSwitch => "Overlay Mode (Bilingual / TC / TL)".into(),
            Self::RecordMic => "Record Microphone".into(),
            Self::RecordSpeaker => "Record System Audio".into(),
            Self::ToggleTranslate => "Toggle Translation".into(),
            Self::ToggleS2s => "Toggle Speech-to-Speech".into(),
            Self::ClearSubtitles => "Clear Subtitles".into(),
            Self::CopyOriginal => "Copy Original Text".into(),
            Self::CopyTranslated => "Copy Translated Text".into(),
            Self::SourceLanguage => "Source Language".into(),
            Self::TargetLanguage => "Target Language".into(),
            Self::SwapLanguages => "Swap Languages".into(),
            Self::ToggleClickThrough => "Click-Through".into(),
            Self::TogglePin => "Pin Always-on-Top".into(),
            Self::LockPosition => "Lock Position & Size".into(),
            Self::OpenMainWindow => "Show Main Window".into(),
            Self::OpenSettings => "Open Settings".into(),
            Self::HideOverlay => "Hide Overlay".into(),
            Self::FlexibleSpacer => "Flexible Spacer".into(),
            Self::DividerLine => "Divider Line".into(),
            Self::RunCustomTask { task_id } => format!("Custom Task: {task_id}"),
        }
    }

    pub fn all_standard() -> Vec<Self> {
        vec![
            Self::DragHandle,
            Self::ModeSwitch,
            Self::RecordMic,
            Self::RecordSpeaker,
            Self::ToggleTranslate,
            Self::ToggleS2s,
            Self::ClearSubtitles,
            Self::CopyOriginal,
            Self::CopyTranslated,
            Self::SourceLanguage,
            Self::TargetLanguage,
            Self::SwapLanguages,
            Self::ToggleClickThrough,
            Self::TogglePin,
            Self::LockPosition,
            Self::OpenMainWindow,
            Self::OpenSettings,
            Self::HideOverlay,
            Self::FlexibleSpacer,
            Self::DividerLine,
        ]
    }
}

/// ShareX-inspired after-capture / after-utterance workflow overrides attachable to any toolbar button or custom task.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct AfterCaptureWorkflow {
    #[serde(default)]
    pub override_enabled: bool,
    #[serde(default)]
    pub copy_original: bool,
    #[serde(default)]
    pub copy_translated: bool,
    #[serde(default = "default_true_wf")]
    pub save_history: bool,
    #[serde(default)]
    pub speak_tts: bool,
    #[serde(default)]
    pub play_beep: bool,
    #[serde(default)]
    pub custom_shell_command: String,
}

fn default_true_wf() -> bool {
    true
}

/// One configurable item on the Subtitle Overlay multi-row floating toolbar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OverlayToolbarItem {
    pub id: String,
    pub enabled: bool,
    pub icon: String,
    pub label: String,
    pub action: OverlayToolbarAction,
    /// Row index `1..=4`.
    pub row: u8,
    pub show_text: bool,
    pub expand: bool,
    #[serde(default)]
    pub bg_color_hex: String,
    #[serde(default)]
    pub fg_color_hex: String,
    #[serde(default)]
    pub workflow: AfterCaptureWorkflow,
}

impl OverlayToolbarItem {
    pub fn default_toolbar() -> Vec<Self> {
        vec![
            Self {
                id: "tb-drag".into(),
                enabled: true,
                icon: "menu".into(),
                label: "Drag Handle".into(),
                action: OverlayToolbarAction::DragHandle,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-mode".into(),
                enabled: true,
                icon: "overlay".into(),
                label: "Bilingual".into(),
                action: OverlayToolbarAction::ModeSwitch,
                row: 1,
                show_text: true,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-mic".into(),
                enabled: true,
                icon: "mic".into(),
                label: "Mic".into(),
                action: OverlayToolbarAction::RecordMic,
                row: 1,
                show_text: true,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-spk".into(),
                enabled: true,
                icon: "speaker".into(),
                label: "Speaker".into(),
                action: OverlayToolbarAction::RecordSpeaker,
                row: 1,
                show_text: true,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-clear".into(),
                enabled: true,
                icon: "trash".into(),
                label: "Clear".into(),
                action: OverlayToolbarAction::ClearSubtitles,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-spacer".into(),
                enabled: true,
                icon: "sliders".into(),
                label: "Flexible Spacer".into(),
                action: OverlayToolbarAction::FlexibleSpacer,
                row: 1,
                show_text: false,
                expand: true,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-copy-tl".into(),
                enabled: true,
                icon: "copy".into(),
                label: "Copy Result".into(),
                action: OverlayToolbarAction::CopyTranslated,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-pin".into(),
                enabled: true,
                icon: "pin".into(),
                label: "Pin".into(),
                action: OverlayToolbarAction::TogglePin,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-close".into(),
                enabled: true,
                icon: "clear".into(),
                label: "Hide Overlay".into(),
                action: OverlayToolbarAction::HideOverlay,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            // Row 2: Quick language & mode bar
            Self {
                id: "tb-src".into(),
                enabled: true,
                icon: "globe".into(),
                label: "Source Language".into(),
                action: OverlayToolbarAction::SourceLanguage,
                row: 2,
                show_text: true,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-swap".into(),
                enabled: true,
                icon: "swap".into(),
                label: "Swap Languages".into(),
                action: OverlayToolbarAction::SwapLanguages,
                row: 2,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-tgt".into(),
                enabled: true,
                icon: "translate".into(),
                label: "Target Language".into(),
                action: OverlayToolbarAction::TargetLanguage,
                row: 2,
                show_text: true,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-s2s".into(),
                enabled: true,
                icon: "headphones".into(),
                label: "Speech-to-Speech".into(),
                action: OverlayToolbarAction::ToggleS2s,
                row: 2,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-click".into(),
                enabled: true,
                icon: "sliders".into(),
                label: "Click-through".into(),
                action: OverlayToolbarAction::ToggleClickThrough,
                row: 2,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-settings".into(),
                enabled: true,
                icon: "settings".into(),
                label: "Settings".into(),
                action: OverlayToolbarAction::OpenSettings,
                row: 2,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
        ]
    }
}

/// One step inside a ShareX-style Custom Task workflow.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum CustomTaskStep {
    SwitchAsrProfile { profile_id: String },
    SwitchTranslatorProfile { profile_id: String },
    StartMicCapture,
    StartSpeakerCapture,
    StopCapture,
    ToggleOverlay,
    ClearSubtitles,
    CopyLatestOriginal,
    CopyLatestTranslated,
    SpeakLatestTranslated,
    DelayMs { ms: u64 },
    RunShellCommand { command: String },
}

impl CustomTaskStep {
    pub fn summary(&self) -> String {
        match self {
            Self::SwitchAsrProfile { profile_id } => format!("Switch ASR -> {profile_id}"),
            Self::SwitchTranslatorProfile { profile_id } => {
                format!("Switch Translator -> {profile_id}")
            }
            Self::StartMicCapture => "Start Microphone Capture".into(),
            Self::StartSpeakerCapture => "Start System Audio Capture".into(),
            Self::StopCapture => "Stop Capture".into(),
            Self::ToggleOverlay => "Toggle Subtitle Overlay".into(),
            Self::ClearSubtitles => "Clear Live Subtitles".into(),
            Self::CopyLatestOriginal => "Copy Latest Original Text".into(),
            Self::CopyLatestTranslated => "Copy Latest Translation".into(),
            Self::SpeakLatestTranslated => "Speak Latest Translation (TTS)".into(),
            Self::DelayMs { ms } => format!("Wait {ms} ms"),
            Self::RunShellCommand { command } => format!("Run Command: {command}"),
        }
    }
}

/// ShareX-style Custom Task Preset (strictly user-created presets with per-task overrides,
/// completely separate from built-in app actions & hotkeys).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomTask {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub hotkey: String,
    #[serde(default)]
    pub override_capture: bool,
    #[serde(default)]
    pub capture_source: String,
    #[serde(default)]
    pub override_asr: bool,
    #[serde(default)]
    pub asr_profile_id: String,
    #[serde(default)]
    pub override_translator: bool,
    #[serde(default)]
    pub translator_id: String,
    #[serde(default)]
    pub override_languages: bool,
    #[serde(default)]
    pub source_language: String,
    #[serde(default)]
    pub target_language: String,
    #[serde(default)]
    pub override_overlay_mode: bool,
    #[serde(default)]
    pub overlay_mode: String,
    #[serde(default)]
    pub steps: Vec<CustomTaskStep>,
    #[serde(default)]
    pub after_workflow: AfterCaptureWorkflow,
}

impl Default for CustomTask {
    fn default() -> Self {
        Self {
            id: "custom-task-1".into(),
            name: "New Custom Task".into(),
            description: String::new(),
            hotkey: String::new(),
            override_capture: false,
            capture_source: "mic".into(),
            override_asr: false,
            asr_profile_id: String::new(),
            override_translator: false,
            translator_id: String::new(),
            override_languages: false,
            source_language: "auto".into(),
            target_language: "en".into(),
            override_overlay_mode: false,
            overlay_mode: "bilingual".into(),
            steps: Vec::new(),
            after_workflow: AfterCaptureWorkflow::default(),
        }
    }
}

impl CustomTask {
    /// Returns an empty list by default so Custom Tasks are strictly user-created presets
    /// and never mixed with built-in original app actions.
    pub fn default_tasks() -> Vec<Self> {
        Vec::new()
    }
}
