use serde::{Deserialize, Serialize};

/// Actions that can be placed on the customizable floating Subtitle Overlay toolbar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OverlayToolbarAction {
    DragHandle,
    RunTask,
    ModeSwitch,
    RecordMic,
    RecordSpeaker,
    RecordBoth,
    ToggleSubtitleStyle,
    ToggleTranslate,
    ToggleS2s,
    ClearSubtitles,
    CopyOriginal,
    CopyTranslated,
    AudioDevice,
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
            Self::RunTask => "Run / Stop Selected Task".into(),
            Self::ModeSwitch => "Overlay Mode (Bilingual / Separate / TC / TL)".into(),
            Self::RecordMic => "Select Microphone Mode".into(),
            Self::RecordBoth => "Select Microphone and System Audio".into(),
            Self::RecordSpeaker => "Select System Audio Mode".into(),
            Self::ToggleSubtitleStyle => "YouTube Subtitle Style".into(),
            Self::ToggleTranslate => "Toggle Translation".into(),
            Self::ToggleS2s => "Toggle Speech-to-Speech".into(),
            Self::ClearSubtitles => "Clear Subtitles".into(),
            Self::CopyOriginal => "Copy Original Text".into(),
            Self::CopyTranslated => "Copy Translated Text".into(),
            Self::AudioDevice => "Audio Device (Mic / Speaker)".into(),
            Self::SourceLanguage => "Source Language".into(),
            Self::TargetLanguage => "Target Language".into(),
            Self::SwapLanguages => "Swap Languages".into(),
            Self::ToggleClickThrough => "Click-Through".into(),
            Self::TogglePin => "Pin Always-on-Top".into(),
            Self::LockPosition => "Lock Position & Size".into(),
            Self::OpenMainWindow => "Show Main Window".into(),
            Self::OpenSettings => "Open Settings".into(),
            Self::HideOverlay => "Close Overlay".into(),
            Self::FlexibleSpacer => "Flexible Spacer".into(),
            Self::DividerLine => "Divider Line".into(),
            Self::RunCustomTask { task_id } => format!("Custom Task: {task_id}"),
        }
    }

    pub fn all_standard() -> Vec<Self> {
        vec![
            Self::RunTask,
            Self::RecordMic,
            Self::RecordSpeaker,
            Self::RecordBoth,
            Self::ModeSwitch,
            Self::ToggleSubtitleStyle,
            Self::ToggleTranslate,
            Self::ToggleS2s,
            Self::ClearSubtitles,
            Self::CopyOriginal,
            Self::CopyTranslated,
            Self::AudioDevice,
            Self::SourceLanguage,
            Self::TargetLanguage,
            Self::SwapLanguages,
            Self::ToggleClickThrough,
            Self::TogglePin,
            Self::LockPosition,
            Self::OpenMainWindow,
            Self::OpenSettings,
            Self::HideOverlay,
            Self::DragHandle,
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
            // Row 1: Mode selector capsule (Mic / Speaker) + Cyan dynamic Start/Stop button + toggles + utility icons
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
                id: "tb-both".into(),
                enabled: true,
                icon: "mic-speaker".into(),
                label: "Both".into(),
                action: OverlayToolbarAction::RecordBoth,
                row: 1,
                show_text: true,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-run".into(),
                enabled: true,
                icon: "play".into(),
                label: "Start Mic".into(),
                action: OverlayToolbarAction::RunTask,
                row: 1,
                show_text: true,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-spacer-1".into(),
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
                id: "tb-mode".into(),
                enabled: true,
                icon: "overlay".into(),
                label: "Switch Overlay Layout (Bilingual / Separate / Source / Translated)".into(),
                action: OverlayToolbarAction::ModeSwitch,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-substyle".into(),
                enabled: true,
                icon: "editor".into(),
                label: "Toggle YouTube Subtitle Style".into(),
                action: OverlayToolbarAction::ToggleSubtitleStyle,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-s2s".into(),
                enabled: true,
                icon: "headphones".into(),
                label: "Toggle Speech-to-Speech".into(),
                action: OverlayToolbarAction::ToggleS2s,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-div-1".into(),
                enabled: true,
                icon: "sliders".into(),
                label: "Divider".into(),
                action: OverlayToolbarAction::DividerLine,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-copy-tl".into(),
                enabled: true,
                icon: "copy".into(),
                label: "Copy Translated Text".into(),
                action: OverlayToolbarAction::CopyTranslated,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-clear".into(),
                enabled: true,
                icon: "trash".into(),
                label: "Clear Subtitles".into(),
                action: OverlayToolbarAction::ClearSubtitles,
                row: 1,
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
                label: "Overlay Settings".into(),
                action: OverlayToolbarAction::OpenSettings,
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
                label: "Close Overlay".into(),
                action: OverlayToolbarAction::HideOverlay,
                row: 1,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            // Row 2: Compact/Non-Compact Language ComboBoxes + Swap + Audio Device + Click-Through/Pin/Lock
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
                id: "tb-div-2".into(),
                enabled: true,
                icon: "sliders".into(),
                label: "Divider".into(),
                action: OverlayToolbarAction::DividerLine,
                row: 2,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-dev".into(),
                enabled: true,
                icon: "mic".into(),
                label: "Audio Device".into(),
                action: OverlayToolbarAction::AudioDevice,
                row: 2,
                show_text: true,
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
                row: 2,
                show_text: false,
                expand: true,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-click".into(),
                enabled: true,
                icon: "click-through".into(),
                label: "Toggle Click-Through".into(),
                action: OverlayToolbarAction::ToggleClickThrough,
                row: 2,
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
                label: "Pin Always-on-Top".into(),
                action: OverlayToolbarAction::TogglePin,
                row: 2,
                show_text: false,
                expand: false,
                bg_color_hex: String::new(),
                fg_color_hex: String::new(),
                workflow: AfterCaptureWorkflow::default(),
            },
            Self {
                id: "tb-lock".into(),
                enabled: true,
                icon: "lock".into(),
                label: "Lock Position & Size".into(),
                action: OverlayToolbarAction::LockPosition,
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

/// ShareX-style Custom Task multi-step pipeline (strictly user-created workflows,
/// bindable to any Global Hotkey, IPC action, or Overlay Toolbar button).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomTask {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default = "default_task_icon")]
    pub icon: String,
    #[serde(default)]
    pub hotkey: String,
    #[serde(default = "default_sound_mode")]
    pub sound_mode: String,
    #[serde(default = "default_sound_cue")]
    pub sound_id: String,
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

fn default_task_icon() -> String {
    "star".into()
}

fn default_sound_mode() -> String {
    "default".into()
}

fn default_sound_cue() -> String {
    "done".into()
}

impl Default for CustomTask {
    fn default() -> Self {
        Self {
            id: "custom-task-1".into(),
            name: "New Custom Task".into(),
            description: String::new(),
            icon: "star".into(),
            hotkey: String::new(),
            sound_mode: "default".into(),
            sound_id: "done".into(),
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
    /// Returns an empty list by default so Custom Tasks are strictly user-created workflows
    /// and never mixed with built-in original app actions.
    pub fn default_tasks() -> Vec<Self> {
        Vec::new()
    }

    /// Starter presets available from the "Load Starter Preset" button inside the Custom Task editor.
    pub fn starter_presets() -> Vec<Self> {
        vec![
            Self {
                id: "preset-silent-grab".into(),
                name: "Silent Mic Capture & Copy".into(),
                description: "Clear subtitles, capture mic, and copy latest translation.".into(),
                icon: "mic".into(),
                sound_mode: "none".into(),
                steps: vec![
                    CustomTaskStep::ClearSubtitles,
                    CustomTaskStep::StartMicCapture,
                    CustomTaskStep::DelayMs { ms: 4000 },
                    CustomTaskStep::StopCapture,
                    CustomTaskStep::CopyLatestTranslated,
                ],
                ..Self::default()
            },
            Self {
                id: "preset-speaker-overlay".into(),
                name: "System Audio to Overlay + TTS".into(),
                description: "Show overlay, capture system audio, and speak translation.".into(),
                icon: "speaker".into(),
                steps: vec![
                    CustomTaskStep::ToggleOverlay,
                    CustomTaskStep::StartSpeakerCapture,
                    CustomTaskStep::SpeakLatestTranslated,
                ],
                ..Self::default()
            },
            Self {
                id: "preset-quick-copy".into(),
                name: "Copy & Speak Latest Translation".into(),
                description: "Copy the last translated line to clipboard and speak it aloud."
                    .into(),
                icon: "copy".into(),
                steps: vec![
                    CustomTaskStep::CopyLatestTranslated,
                    CustomTaskStep::SpeakLatestTranslated,
                ],
                ..Self::default()
            },
        ]
    }
}

/// Built-in hotkey task catalog: `(task_id, display_label, icon_name)`.
pub fn builtin_hotkey_tasks() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("toggle_mic", "Toggle Microphone Capture", "mic"),
        ("toggle_speaker", "Toggle System Audio Capture", "speaker"),
        ("toggle_overlay", "Subtitle Overlay: Show / Hide", "overlay"),
        (
            "toggle_quick_control",
            "Quick Control Window: Show / Hide",
            "gauge",
        ),
        (
            "toggle_click_through",
            "Subtitle Overlay: Click-Through",
            "lock",
        ),
        ("clear_subtitles", "Clear Live Subtitles", "trash"),
        ("toggle_s2s", "Toggle Speech-to-Speech (TTS)", "headphones"),
        ("copy_translated", "Copy Latest Translation", "copy"),
        ("copy_original", "Copy Latest Original Text", "copy"),
        ("open_editor", "Open Subtitle Editor Window", "editor"),
        ("show_main_window", "Show / Focus Main Window", "layout"),
    ]
}

/// Resolve display label & icon for any built-in or `"custom:<id>"` hotkey task target.
pub fn resolve_hotkey_task_meta(task_id: &str, custom_tasks: &[CustomTask]) -> (String, String) {
    if let Some(cid) = task_id.strip_prefix("custom:") {
        if let Some(ct) = custom_tasks.iter().find(|t| t.id == cid) {
            return (format!("Custom: {}", ct.name), ct.icon.clone());
        }
        return (format!("Custom Task ({cid})"), "star".into());
    }
    for (id, label, icon) in builtin_hotkey_tasks() {
        if id == task_id {
            return (label.to_string(), icon.to_string());
        }
    }
    (task_id.to_string(), "zap".into())
}

/// Configurable Global Hotkey row matching Screen Translate's Global Hotkeys table & Task Settings modal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HotkeyTaskEntry {
    pub id: String,
    pub enabled: bool,
    pub task_id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub hotkey: String,
    #[serde(default)]
    pub ipc_name: String,
    #[serde(default = "default_task_icon")]
    pub icon: String,
    #[serde(default)]
    pub delay_ms: u32,
    // After-capture workflow override
    #[serde(default)]
    pub override_after_capture: bool,
    #[serde(default = "default_direct_action")]
    pub direct_action: String,
    #[serde(default = "default_tri_state")]
    pub copy_original_mode: String,
    #[serde(default = "default_tri_state")]
    pub copy_translated_mode: String,
    #[serde(default = "default_tri_state")]
    pub speak_tts_mode: String,
    #[serde(default = "default_tri_state")]
    pub save_history_mode: String,
    // Window visibility override
    #[serde(default)]
    pub override_window_vis: bool,
    #[serde(default)]
    pub hide_main_on_trigger: bool,
    #[serde(default)]
    pub show_overlay_on_trigger: bool,
    // ASR & Translation override
    #[serde(default)]
    pub override_asr_tl: bool,
    #[serde(default)]
    pub asr_profile_id: String,
    #[serde(default)]
    pub translator_id: String,
    #[serde(default)]
    pub source_language: String,
    #[serde(default)]
    pub target_language: String,
    // Sound feedback override
    #[serde(default)]
    pub override_sound: bool,
    #[serde(default = "default_sound_mode")]
    pub sound_mode: String,
    #[serde(default = "default_sound_cue")]
    pub sound_id: String,
}

fn default_direct_action() -> String {
    "transcribe_translate".into()
}

fn default_tri_state() -> String {
    "default".into()
}

impl HotkeyTaskEntry {
    pub fn new_default(id: &str, enabled: bool, task_id: &str, hotkey: &str, icon: &str) -> Self {
        Self {
            id: id.into(),
            enabled,
            task_id: task_id.into(),
            description: String::new(),
            hotkey: hotkey.into(),
            ipc_name: String::new(),
            icon: icon.into(),
            delay_ms: 0,
            override_after_capture: false,
            direct_action: "transcribe_translate".into(),
            copy_original_mode: "default".into(),
            copy_translated_mode: "default".into(),
            speak_tts_mode: "default".into(),
            save_history_mode: "default".into(),
            override_window_vis: false,
            hide_main_on_trigger: false,
            show_overlay_on_trigger: false,
            override_asr_tl: false,
            asr_profile_id: String::new(),
            translator_id: String::new(),
            source_language: "auto".into(),
            target_language: "en".into(),
            override_sound: false,
            sound_mode: "default".into(),
            sound_id: "start".into(),
        }
    }

    pub fn effective_ipc_display(&self) -> String {
        if self.ipc_name.trim().is_empty() {
            format!("auto: {}", self.id)
        } else {
            self.ipc_name.trim().to_string()
        }
    }

    pub fn effective_ipc_cli_name(&self) -> String {
        if self.ipc_name.trim().is_empty() {
            self.id.clone()
        } else {
            self.ipc_name.trim().to_string()
        }
    }

    pub fn default_entries() -> Vec<Self> {
        vec![
            Self::new_default("toggle_mic", false, "toggle_mic", "shift+alt+r", "mic"),
            Self::new_default(
                "toggle_speaker",
                false,
                "toggle_speaker",
                "shift+alt+s",
                "speaker",
            ),
            Self::new_default(
                "toggle_overlay",
                false,
                "toggle_overlay",
                "shift+alt+o",
                "overlay",
            ),
            Self::new_default(
                "toggle_quick_control",
                false,
                "toggle_quick_control",
                "shift+alt+q",
                "gauge",
            ),
            Self::new_default(
                "clear_subtitles",
                false,
                "clear_subtitles",
                "shift+alt+x",
                "trash",
            ),
            Self::new_default(
                "copy_translated",
                false,
                "copy_translated",
                "shift+alt+c",
                "copy",
            ),
            Self::new_default(
                "toggle_click_through",
                false,
                "toggle_click_through",
                "shift+alt+k",
                "lock",
            ),
            Self::new_default(
                "toggle_s2s",
                false,
                "toggle_s2s",
                "shift+alt+t",
                "headphones",
            ),
            Self::new_default("open_editor", false, "open_editor", "shift+alt+e", "editor"),
        ]
    }
}
