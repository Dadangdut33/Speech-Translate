//! Index individual controls. A result points at a rendered row, never at a pixel offset.
use crate::{app_view::SpeechTranslateApp, fluent::*, state::SettingsSection as Section};
use gpui::{prelude::FluentBuilder, *};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

pub struct Jump {
    key: &'static str,
    until: Instant,
    pending: Rc<Cell<bool>>,
}

pub trait Locate {
    fn locate(self, app: &SpeechTranslateApp, t: FluentTheme, key: &'static str) -> Self;
}
impl Locate for Div {
    fn locate(self, app: &SpeechTranslateApp, t: FluentTheme, key: &'static str) -> Self {
        let Some(jump) = app
            .setting_jump
            .as_ref()
            .filter(|j| j.key == key && Instant::now() < j.until)
        else {
            return self;
        };
        let handle = app.settings_scroll_handle.clone();
        let pending = jump.pending.clone();
        self.debug_selector(move || format!("highlight-{key}").into())
            .bg(t.accent.opacity(0.15))
            .border_2()
            .border_color(t.accent)
            .rounded_md()
            .on_children_prepainted(move |children, win, _| {
                let Some(first) = children.first() else {
                    return;
                };
                if !pending.replace(false) {
                    return;
                }
                let top = first.origin.y;
                let bottom = children
                    .iter()
                    .map(|c| c.origin.y + c.size.height)
                    .fold(top, |a, b| a.max(b));
                let scroll = handle.clone();
                win.on_next_frame(move |window, _| {
                    let viewport = scroll.bounds();
                    if top < viewport.origin.y + px(10.)
                        || bottom > viewport.origin.y + viewport.size.height - px(10.)
                    {
                        let y = scroll.offset().y + viewport.origin.y - top + px(36.);
                        scroll.set_offset(point(px(0.), y.min(px(0.))));
                        window.refresh();
                    }
                });
            })
    }
}

#[derive(Clone, Copy)]
struct Item(Section, &'static str, &'static str, &'static str);
use Section::*;
const ITEMS: &[Item] = &[
    Item(
        Animations,
        "dropdown-popup-motion",
        "Dropdown & Popup Motion",
        "Animated slide-down and opacity entrance for ComboBox menus and context menus.",
    ),
    Item(
        Animations,
        "enable-ui-animations",
        "Enable UI Animations",
        "Master toggle for all Fluent transitions, sliding nav pills, and smooth sidebar expansion.",
    ),
    Item(
        Animations,
        "max-frame-rate",
        "Max Frame Rate",
        "Cap frame pacing for smooth scrolling and driven UI transitions (Follow Monitor, 60-240 FPS, or Uncapped).",
    ),
    Item(
        Animations,
        "motion-speed-preset",
        "Motion Speed Preset",
        "Adjust transition curve duration across the entire desktop workspace.",
    ),
    Item(
        Animations,
        "page-section-transitions",
        "Page & Section Transitions",
        "Subtle fade and vertical slide when switching pages or Settings sections.",
    ),
    Item(
        Animations,
        "reduce-motion",
        "Reduce Motion",
        "Minimize transition movement and disable wheel easing while keeping instant updates.",
    ),
    Item(
        Animations,
        "sidebar-collapse-expand-motion",
        "Sidebar Collapse & Expand Motion",
        "Smoothly interpolate main navigation rail and Settings sidebar width.",
    ),
    Item(
        Animations,
        "sliding-active-nav-indicator",
        "Sliding Active Nav Indicator",
        "Smoothly glide the active bar between navigation items.",
    ),
    Item(
        Animations,
        "smooth-scrolling",
        "Smooth Scrolling",
        "Ease discrete mouse-wheel scrolling across frames with selectable curve modes.",
    ),
    Item(
        Appearance,
        "custom-accent-color",
        "Custom Accent Color",
        "Override the active skin's accent color across buttons, focus rings, and active pills.",
    ),
    Item(
        Appearance,
        "custom-window-frame",
        "Custom Fluent Window Frame",
        "Use integrated borderless Fluent title bars and native caption controls.",
    ),
    Item(
        Appearance,
        "interface-font",
        "Interface font",
        "Applies to app windows and menus. Missing fonts fall back to the system default.",
    ),
    Item(
        Appearance,
        "theme-mode",
        "Theme Mode",
        "Choose between Dark Charcoal, Light Fluent, or Follow System theme.",
    ),
    Item(
        Appearance,
        "theme-skin",
        "Theme Skin Palette",
        "Choose a surface and accent palette (Default, Nord, Solarized, Catppuccin, Dracula, Gruvbox, Monochrome).",
    ),
    Item(
        Appearance,
        "window-backdrop",
        "Window Backdrop Material",
        "Choose Opaque, Mica, Mica Alt, Acrylic, or Transparent OS window backdrop material.",
    ),
    Item(
        Appearance,
        "status-bar-telemetry",
        "Status Bar & Hardware Telemetry",
        "Customize status bar device text, visibility, GPU/RAM refresh interval and automatic Setup log for model downloads and runtime installs.",
    ),
    Item(
        AudioVad,
        "merge-inputs-in-both-mode",
        "Merge inputs in Both mode",
        "Mix the microphone and speaker or transcribe them separately.",
    ),
    Item(
        AudioVad,
        "strict-512-sample-framed-vad-gate",
        "Strict 512-Sample Framed VAD Gate",
        "Use fixed audio frames for voice activity detection.",
    ),
    Item(
        General,
        "app-base-data-directory",
        "App Base Data Directory",
        "Location of models, runtimes, exports, logs and the application database.",
    ),
    Item(
        General,
        "check-for-updates-on-launch",
        "Check for updates on launch",
        "Automatically check GitHub Releases for newer Speech Translate versions when the app starts.",
    ),
    Item(
        General,
        "close-to-system-tray",
        "Close to system tray",
        "Keep Speech Translate running quietly in the system tray when clicking the window close button (X).",
    ),
    Item(
        General,
        "initial-window-size",
        "Initial Window Size",
        "Set the width and height used when the app opens.",
    ),
    Item(
        General,
        "notify-when-minimized-to-tray",
        "Notify when minimized to tray",
        "Show a notification when closing the window keeps Speech Translate running in the background.",
    ),
    Item(
        General,
        "show-changelog-after-update",
        "Show changelog after updates",
        "Automatically open What's new and release notes on the first launch after an upgrade.",
    ),
    Item(
        General,
        "release-notes-changelog",
        "Release Notes & Changelog",
        "Browse Speech Translate version history, new features, and fixes in a timeline viewer.",
    ),
    Item(
        General,
        "remember-previous-window-size-state",
        "Remember previous window size & state",
        "Restore the main window's last dimensions, position, maximized, and fullscreen state on launch.",
    ),
    Item(
        General,
        "setup-onboarding",
        "Setup & Onboarding",
        "Re-open the guided setup wizard to review speech engines, runtimes, audio devices, and overlay modes.",
    ),
    Item(
        General,
        "show-language-codes",
        "Show language codes",
        "Display ISO codes (such as [EN], [JA], [ID]) alongside language names in selectors.",
    ),
    Item(
        General,
        "show-language-flags",
        "Show language flags",
        "Display country/language flags next to language names in dropdowns and toolbar triggers.",
    ),
    Item(
        HallucinationFilters,
        "filter-profiles",
        "Filter profiles",
        "Assign hallucination filters to selected speech profiles.",
    ),
    Item(
        HallucinationFilters,
        "filters",
        "Filters",
        "Suppress matching phrases in live and batch transcripts. Choose lists for each speech profile in Profiles.",
    ),
    Item(
        HardwareDebug,
        "audio-hardware",
        "Connected audio devices",
        "See microphone and speaker sample rates and channels.",
    ),
    Item(
        Hotkeys,
        "keyboard-shortcuts",
        "Global hotkeys",
        "Record, clear and reset keyboard shortcuts for capture, overlays and custom tasks.",
    ),
    Item(
        IpcBridge,
        "local-ipc-server-stctl-cli",
        "Local IPC Server (stctl CLI)",
        "Control recording and inspect app status from the command line.",
    ),
    Item(
        IpcBridge,
        "obs-browser-source-sse-caption-bridge",
        "OBS Browser Source SSE Caption Bridge",
        "Send captions to a browser source in OBS Studio.",
    ),
    Item(
        KeyOverrides,
        "language-keys",
        "Language key overrides",
        "Change language codes for a speech model or translation provider.",
    ),
    Item(
        Logging,
        "log-directory",
        "Log directory",
        "Choose where to store daily log files.",
    ),
    Item(
        Logging,
        "log-level",
        "Log level",
        "Choose how verbose the application log should be (takes effect on next launch).",
    ),
    Item(
        Logging,
        "log-rotation-days",
        "Log rotation days",
        "Automatically delete log files older than this many days on launch.",
    ),
    Item(
        Logging,
        "suppress-third-party-loggers",
        "Suppress third-party loggers",
        "Reduce verbose log output from external libraries and HTTP dependencies.",
    ),
    #[cfg(windows)]
    Item(
        Logging,
        "show-windows-console",
        "Show Windows console",
        "Open a separate terminal window for diagnostic logs at startup.",
    ),
    Item(
        Logging,
        "write-log-file-to-disk",
        "Write log file to disk",
        "Store daily runtime logs on disk so bugs and audio/runtime errors can be inspected later (applies on restart).",
    ),
    Item(
        OverlayToolbar,
        "toolbar-buttons",
        "Floating toolbar buttons",
        "Add, remove or reorder actions in the overlay toolbar.",
    ),
    Item(
        Overlays,
        "open-subtitles-on-launch",
        "Open subtitle windows on app launch",
        "Restore the selected overlay layout at startup.",
    ),
    Item(
        Overlays,
        "open-subtitles-on-capture",
        "Open subtitle windows when capture starts",
        "Automatically show the transcript and translation overlays for live capture.",
    ),
    Item(
        Overlays,
        "always-on-top-pinned-frameless",
        "Always On Top (Pinned Frameless)",
        "Keep the selected subtitle window above other apps.",
    ),
    Item(
        Overlays,
        "border-opacity",
        "Border opacity",
        "Set the visibility of the window border.",
    ),
    Item(
        Overlays,
        "click-through-overlay",
        "Click-Through Overlay",
        "Let mouse clicks pass straight through this floating subtitle window.",
    ),
    Item(
        Overlays,
        "font-size",
        "Base font size",
        "Set the size of subtitle text.",
    ),
    Item(
        Overlays,
        "idle-opacity",
        "Idle fill opacity",
        "Adjust the subtitle background.",
    ),
    Item(
        Overlays,
        "lock-position-size",
        "Lock Position & Size",
        "Prevent accidental dragging or resizing of this subtitle overlay window.",
    ),
    Item(
        Overlays,
        "overlay-word-limit",
        "Max words per line",
        "Wrap text on the selected subtitle overlay.",
    ),
    Item(
        Overlays,
        "pill-color",
        "Pill background color",
        "Choose the background color for YouTube style.",
    ),
    Item(
        Overlays,
        "pill-opacity",
        "Caption pill opacity",
        "Set the background opacity for YouTube style.",
    ),
    Item(
        Overlays,
        "pill-scale",
        "Caption font scale",
        "Adjust YouTube caption size.",
    ),
    Item(
        Overlays,
        "show-floating-toolbar-on-hover",
        "Show Floating Toolbar on Hover",
        "Automatically reveal the floating toolbar when hovering this window. Toolbar layout switches to compact mode automatically below 664 px width.",
    ),
    Item(
        Overlays,
        "visible-lines",
        "Visible lines & size",
        "Choose how many lines appear.",
    ),
    Item(
        Overlays,
        "youtube",
        "YouTube subtitle style",
        "Set the caption background, font, alignment and border.",
    ),
    Item(
        Performance,
        "auto-unload-asr-workers",
        "Auto-unload ASR workers",
        "Stop idle whisper.cpp and ONNX speech recognition subprocesses.",
    ),
    Item(
        Performance,
        "auto-unload-idle-workers",
        "Auto-unload idle workers",
        "Automatically terminate resident ASR, Translation, and TTS worker processes after they stay idle.",
    ),
    Item(
        Performance,
        "auto-unload-translation-workers",
        "Auto-unload Translation workers",
        "Stop idle offline ONNX NMT translation workers when inactive.",
    ),
    Item(
        Performance,
        "auto-unload-tts-workers",
        "Auto-unload TTS workers",
        "Stop idle Kokoro-ONNX and Piper neural speech synthesis workers.",
    ),
    Item(
        Performance,
        "idle-unload-timeout",
        "Idle unload timeout",
        "Minutes of inactivity before an idle background worker is terminated to free RAM & VRAM.",
    ),
    Item(
        Performance,
        "loaded-workers",
        "Active processes and workers",
        "Inspect memory usage or unload an engine.",
    ),
    Item(
        Performance,
        "preload-active-engines-on-startup",
        "Preload active engines on startup",
        "Warm up active ASR worker on app launch for instant first transcription (uses more idle RAM).",
    ),
    Item(
        Performance,
        "trim-app-memory-after-unloading",
        "Trim app memory after unloading",
        "Release unused OS working-set pages whenever idle workers are unloaded.",
    ),
    Item(
        Proxy,
        "enable-proxy-routing",
        "Enable proxy routing",
        "Route Translation, Cloud ASR, and model downloads through the configured proxy collections below.",
    ),
    Item(
        Proxy,
        "huggingface-download-mirror",
        "HuggingFace Download Mirror",
        "Change the server used for Hugging Face downloads.",
    ),
    Item(
        Proxy,
        "proxy-collections",
        "Proxy collections",
        "Edit HTTP, HTTPS and NO_PROXY lists.",
    ),
    Item(
        Sound,
        "sound-feedback",
        "Sound feedback",
        "Enable sounds and adjust volume for recording, batch jobs and notifications.",
    ),
    Item(
        SpeechAsr,
        "active-asr-engine-profile",
        "Available ASR profiles",
        "Select a ready engine profile to make it active in Live and Batch.",
    ),
    Item(
        SpeechAsr,
        "asr-arguments",
        "ASR runtime arguments",
        "Per-profile CLI options, decoding, prompt and temperature for live and batch speech.",
    ),
    Item(
        SpeechAsr,
        "beam-size",
        "Beam size",
        "Set the number of decoding candidates.",
    ),
    Item(
        SpeechAsr,
        "cloud-endpoint",
        "Cloud API endpoint",
        "Base URL, key and remote model for an OpenAI-compatible speech service.",
    ),
    Item(
        SpeechAsr,
        "compute-device",
        "Compute device",
        "Choose CPU or GPU for this speech profile.",
    ),
    Item(
        SpeechAsr,
        "cpu-threads",
        "CPU threads",
        "Choose the number of CPU threads for inference.",
    ),
    Item(
        SpeechAsr,
        "languages",
        "Supported languages",
        "Check the languages available for this model.",
    ),
    Item(
        SpeechAsr,
        "model-list",
        "Models and downloads",
        "Search checkpoints, add a custom model and refresh the catalog.",
    ),
    Item(
        SpeechAsr,
        "preprocessing",
        "Voice preprocessing",
        "Noise reduction, high-pass filter, voice threshold and loudness.",
    ),
    Item(
        SpeechAsr,
        "recommendations",
        "Model recommendations",
        "Compare live capture and batch processing models and runtimes for your CPU, RAM and GPU memory.",
    ),
    Item(
        SpeechAsr,
        "runtime",
        "Speech runtime",
        "Set up Whisper, Trit or Qwen, or install NVIDIA CUDA for Kyutai.",
    ),
    Item(
        SpeechAsr,
        "speaker-diarization",
        "Speaker diarization",
        "Per-profile speaker diarization: max speakers, sensitivity, and export labels.",
    ),
    Item(
        SpeechAsr,
        "speech-controls",
        "Voice detection, word timestamps and speaker diarization",
        "Set profile defaults and optional ONNX speech helpers for Silero VAD, English Wav2Vec2 or multilingual MMS word alignment and Pyannote.",
    ),
    #[cfg(windows)]
    Item(
        Startup,
        "administrator-mode",
        "Administrator mode",
        "Check Windows privileges or restart with elevation.",
    ),
    #[cfg(windows)]
    Item(
        Startup,
        "always-request-administrator-mode",
        "Always request administrator mode",
        "Prompt for elevation when launching Speech Translate (Windows only).",
    ),
    #[cfg(windows)]
    Item(
        Startup,
        "run-as-administrator-at-system-startup",
        "Run as administrator at system startup",
        "Launch elevated at Windows sign-in when global shortcuts must target elevated windows.",
    ),
    #[cfg(any(windows, target_os = "linux"))]
    Item(
        Startup,
        "run-at-system-startup",
        "Run at system startup",
        "Automatically launch Speech Translate when you log into your computer.",
    ),
    #[cfg(any(windows, target_os = "linux"))]
    Item(
        Startup,
        "start-in-background",
        "Start in background on system startup",
        "When Run at system startup is enabled, launch silently in the system tray at login (--minimized).",
    ),
    #[cfg(windows)]
    Item(
        Startup,
        "warn-when-an-elevated-app-is-active",
        "Warn when an elevated app is active",
        "Show a notification when Windows UIPI may block global shortcuts.",
    ),
    Item(
        Storage,
        "storage-cache",
        "Storage usage and cleanup",
        "Check disk space and clear safe caches.",
    ),
    Item(
        BackupImport,
        "backup-import",
        "Backup & Import",
        "Selectively export or restore settings JSON backups and verify SQLite database integrity.",
    ),
    Item(
        Transcription,
        "auto-capitalize-sentence-start",
        "Auto-capitalize sentence start",
        "Capitalize the first character of every transcribed utterance before translation and export.",
    ),
    Item(
        Transcription,
        "auto-show-quick-control-pip",
        "Auto-show Quick Control (PIP)",
        "Show Quick Control while transcribing when the main window is minimized or hidden in the tray.",
    ),
    Item(
        Transcription,
        "collapse-repeated-whitespace-normalize-punctuation",
        "Collapse repeated whitespace & normalize punctuation",
        "Trim extra spaces, strip space before punctuation (.,!?), and clean transcript spacing.",
    ),
    Item(
        Transcription,
        "confirm-before-transcription",
        "Confirm before transcription",
        "Review devices, languages and processing options when starting from Transcribe, Quick Control or the overlay. Hotkeys and IPC start immediately.",
    ),
    Item(
        Transcription,
        "enable-newline-replacement",
        "Enable newline replacement",
        "Flatten multi-line speech segments before translation and display.",
    ),
    Item(
        Transcription,
        "translate-live-predictions",
        "Translate live predictions",
        "Translate partial speech previews while you speak. Final translations take priority.",
    ),
    Item(
        Transcription,
        "live-output",
        "Live output",
        "Set a custom preview interval in milliseconds (100–2500 ms) for live transcription.",
    ),
    Item(
        Transcription,
        "max-utterances-shown-in-main-window",
        "Max utterances shown in main window",
        "Limit how many recent transcript rows remain displayed in the main Transcribe view (History still keeps everything).",
    ),
    Item(
        Transcription,
        "warm-local-translation",
        "Warm up local translation",
        "Preload Offline NMT or Argos Translate before live capture.",
    ),
    Item(
        Transcription,
        "model-warming",
        "Model warming",
        "Load Whisper, Kyutai and compatible ONNX recognizers before capture. Prepare the file cache for Trit and CLI-only ONNX packs.",
    ),
    Item(
        Transcription,
        "replace-newlines-with",
        "Replace newlines with",
        "Character or text inserted wherever a line break is removed (default: single space).",
    ),
    Item(
        Transcription,
        "strip-non-speech-bracket-tags",
        "Strip non-speech bracket tags",
        "Remove tags like [Music], (laughter), (applause), and musical note symbols before translation.",
    ),
    Item(
        Transcription,
        "transcription-filters",
        "Filters",
        "Filter silence hallucinations using per-model filter packs and deduplicate looped phrases.",
    ),
    Item(
        Translation,
        "automatic-fallback-chain",
        "Automatic Fallback Chain",
        "Automatically fall back (Google -> Bing -> Lingva -> MyMemory -> DeepL Web) if a web provider rate-limits.",
    ),
    Item(
        Translation,
        "decoding-parameters",
        "Decoding Parameters",
        "Tune beam search width and maximum output token length for offline NMT.",
    ),
    Item(
        Translation,
        "local-nmt-model",
        "Offline NMT models and profiles",
        "Add or refresh models, download NLLB, Opus-MT or M2M-100, manage profiles and install ONNX Runtime.",
    ),
    Item(
        Translation,
        "argos-runtime",
        "Argos Translate",
        "Select the Argos Translate version, update uv, open the runtime folder and download compatible language packs.",
    ),
    Item(
        Translation,
        "max-query-chunk-length",
        "Max Query Chunk Length",
        "Maximum characters sent per web request (matches translators library limit_of_length).",
    ),
    Item(
        Translation,
        "openai-prompt",
        "OpenAI-compatible system prompt",
        "Edit translation instructions for this provider.",
    ),
    Item(
        Translation,
        "openrouter-prompt",
        "OpenRouter system prompt",
        "Edit translation instructions for this provider.",
    ),
    Item(
        Translation,
        "pre-acceleration-edge-handling",
        "Pre-Acceleration & Edge Handling",
        "Probe fastest regional host before translating, ignore empty queries, and optionally skip truncation.",
    ),
    Item(
        Translation,
        "rate-limit-delay-sleep-seconds",
        "Rate-Limit Delay (sleep_seconds)",
        "Pause between consecutive web translation requests to avoid temporary IP throttling.",
    ),
    Item(
        Translation,
        "request-timeout",
        "Request Timeout",
        "Maximum time to wait for a web translation response before retrying or falling back.",
    ),
    Item(
        Translation,
        "session-refresh-policy",
        "Session Refresh Policy",
        "Refresh provider cookies/tokens after N requests or TTL minutes.",
    ),
    Item(
        Translation,
        "translator-language-list",
        "Translator Language List & Manual Override",
        "Visually customize supported languages for any translator using checkboxes, chips, presets, or custom codes.",
    ),
    Item(
        TtsS2s,
        "live-speech-to-speech-dubbing",
        "Live Speech-to-Speech Dubbing",
        "Automatically speak live translated subtitles through the chosen playback device.",
    ),
    Item(
        TtsS2s,
        "saved-speech-audio-cache",
        "Saved speech audio cache",
        "View or clear synthesized speech files.",
    ),
    Item(
        TtsS2s,
        "tts-models",
        "TTS Models & Weights",
        "Download, manage, or add custom Pocket TTS, Kokoro-ONNX, and Piper-TTS voice models.",
    ),
    Item(
        TtsS2s,
        "tts-languages",
        "TTS Languages",
        "Inspect or customize per-profile supported languages for Text-to-Speech.",
    ),
    Item(
        TtsS2s,
        "voice-engine",
        "Speech engine and voice",
        "Preview system, Edge, Piper, Kokoro, Pocket TTS or cloud voices.",
    ),
];

fn matches(item: &Item, category: &str, query: &str) -> bool {
    let text = format!(
        "{} {} {} {}",
        item.1.replace('-', " "),
        item.2,
        item.3,
        category
    )
    .to_lowercase();
    query.split_whitespace().all(|word| text.contains(word))
}

pub fn results(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    query: &str,
    sections: &[(&str, Section, &'static str, &'static str)],
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let mut matches_list = Vec::new();
    for &item in ITEMS {
        let Some(&(_, _, icon, label)) =
            sections.iter().find(|(_, section, ..)| *section == item.0)
        else {
            continue;
        };
        if matches(&item, label, query) {
            matches_list.push((item, icon, label));
        }
    }
    matches_list.sort_by_key(|(item, ..)| !item.2.to_lowercase().contains(query));
    let cfg = app.state.lock().config.clone();
    let mut body = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("Settings results ({})", matches_list.len())),
                )
                .child(
                    fluent_btn(t, false)
                        .id("find-clear")
                        .child("Clear search")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_search_input
                                .update(cx, |i, cx| i.set_value("", cx));
                            cx.notify();
                        })),
                ),
        )
        .when(matches_list.is_empty(), |d| {
            d.child("No settings match this search.")
        });
    for (Item(section, key, title, preview), icon, label) in matches_list {
        let toggle = |v| {
            if v {
                "On".to_string()
            } else {
                "Off".to_string()
            }
        };
        let status = match key {
            "open-subtitles-on-launch" => Some(toggle(cfg.open_subtitles_on_launch)),
            "open-subtitles-on-capture" => Some(toggle(cfg.open_subtitles_on_capture)),
            "warm-local-translation" => Some(toggle(cfg.warm_local_translation)),
            "translate-live-predictions" => Some(toggle(cfg.translate_predictions)),
            "live-output" => Some(if cfg.true_live_streaming {
                format!(
                    "{} ms",
                    st_core::config::stream_interval_ms(cfg.streaming_interval_ms)
                )
            } else {
                toggle(false)
            }),
            "confirm-before-transcription" => Some(toggle(cfg.confirm_transcription)),
            "sound-feedback" => Some(toggle(cfg.sound.enabled)),
            "start-in-background" => Some(toggle(cfg.system_integration.start_in_background)),
            "run-at-system-startup" => Some(toggle(cfg.system_integration.run_at_startup)),
            "close-to-system-tray" => Some(toggle(cfg.close_to_tray)),
            "filters" => Some(toggle(cfg.enable_hallucination_filter)),
            "enable-ui-animations" => Some(toggle(cfg.animations.enabled)),
            "reduce-motion" => Some(toggle(cfg.animations.reduce_motion)),
            "smooth-scrolling" => Some(if cfg.animations.smooth_scrolling {
                cfg.animations.smooth_scroll_mode.label().to_string()
            } else {
                toggle(false)
            }),
            "window-backdrop" => Some(cfg.window_backdrop.label().to_string()),
            "custom-window-frame" => Some(toggle(cfg.custom_window_frame)),
            "custom-accent-color" => Some(if cfg.use_custom_accent {
                cfg.accent_color_hex.clone()
            } else {
                "Skin default".to_string()
            }),
            #[cfg(windows)]
            "administrator-mode" => Some(
                match crate::platform::windows_elevation() {
                    Some(true) => "Elevated",
                    Some(false) => "Standard user",
                    None => "Unknown",
                }
                .to_string(),
            ),
            _ => None,
        };
        body = body.child(
            div()
                .id(key)
                .debug_selector(move || format!("result-{key}").into())
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_3()
                .p_3()
                .rounded_md()
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(move |d| d.bg(t.bg_control_hover))
                .child(fluent_icon(icon, 17., t.accent))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_xs().text_color(t.accent).child(label))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(div().text_xs().text_color(t.text_secondary).child(preview)),
                )
                .when_some(status, |d, value| {
                    d.child(badge(t.bg_control, t.text_primary, value))
                })
                .child(fluent_icon("chevron-right", 14., t.text_secondary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_search_input
                        .update(cx, |i, cx| i.set_value("", cx));
                    if section == Section::Translation {
                        use st_core::TranslatorTab::*;
                        let tab = match key {
                            "local-nmt-model" | "decoding-parameters" => OfflineOnnxNmt,
                            "argos-runtime" => Argos,
                            "openrouter-prompt" => OpenRouter,
                            "openai-prompt" => OpenAiCompatible,
                            _ => WebTranslators,
                        };
                        super::settings::switch_translation_tab(this, tab, cx);
                    }
                    if section == Section::SpeechAsr {
                        if key == "cloud-endpoint" {
                            super::settings::switch_asr_tab(
                                this,
                                st_core::AsrBackendTab::CloudOpenAi,
                                cx,
                            );
                        } else if this.state.lock().settings_asr_tab
                            == st_core::AsrBackendTab::CloudOpenAi
                        {
                            super::settings::switch_asr_tab(
                                this,
                                st_core::AsrBackendTab::WhisperCpp,
                                cx,
                            );
                        }
                    }
                    if section == Section::TtsS2s && key == "tts-models" {
                        let mut s = this.state.lock();
                        if !matches!(
                            s.settings_tts_tab,
                            st_core::TtsBackendTab::Pocket
                                | st_core::TtsBackendTab::Kokoro
                                | st_core::TtsBackendTab::Piper
                        ) {
                            s.settings_tts_tab = st_core::TtsBackendTab::Kokoro;
                            s.tts_models_table_page = 0;
                        }
                    }
                    if section == Section::HallucinationFilters {
                        this.state.lock().filter_profiles_tab = key == "filter-profiles";
                    }
                    this.navigate_to_settings_section(section, cx);
                    let duration = Duration::from_millis(1700);
                    this.setting_jump = Some(Jump {
                        key,
                        until: Instant::now() + duration,
                        pending: Rc::new(Cell::new(true)),
                    });
                    cx.spawn(async move |weak, cx| {
                        cx.background_executor().timer(duration).await;
                        let _ = weak.update(cx, |view, cx| {
                            if view
                                .setting_jump
                                .as_ref()
                                .is_some_and(|j| Instant::now() >= j.until)
                            {
                                view.setting_jump = None;
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                    cx.notify();
                })),
        );
    }
    body
}
