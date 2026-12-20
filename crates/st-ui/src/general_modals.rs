use crate::dropdown_window::{
    DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, InfoSeverity, SettingsSection, UiEvent};
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{AudioCaptureMode, OverlayMode};
use std::sync::Arc;

struct ReleaseEntry {
    version: &'static str,
    title: &'static str,
    is_latest: bool,
    bullets: &'static [&'static str],
}

const CHANGELOG_RELEASES: &[ReleaseEntry] = &[
    ReleaseEntry {
        version: "v2.0.0-alpha.1",
        title: "Rust + GPUI Fluent Rebuild, Managed Runtimes & Hub",
        is_latest: true,
        bullets: &[
            "Rebuilt the desktop interface in Rust and GPUI with Windows 11 Fluent Dark and Light themes, smooth animations, and collapsible navigation",
            "Added persistent warm whisper-server execution so local GPU/CPU live transcription stays loaded in memory without per-utterance cold starts",
            "Added managed external runtime packs (whisper.cpp CPU/CUDA, ONNX Runtime CPU/GPU) with folder configuration, import, verify, uninstall, and terminal setup console",
            "Added Hub for organizing media, choosing batch tasks and output formats per file, and opening projects in the multi-track Subtitle Editor",
            "Added session-grouped nested History with a searchable Detail modal and export to all subtitle formats (SRT, VTT, ASS, LRC, TXT, CSV, TSV, JSON)",
            "Added live Speaker Diarization chips with inline renaming and cluster reset, clearer Speech-to-Speech signal flow, and an ASR-Only toggle button",
            "Added independent Subtitle Overlay settings for Combined, Separate Captured, and Separate Translated modes with auto-compact toolbars, YouTube style shadow removal, and Left/Center/Right text alignment",
            "Added Text Processing cleanup, rolling disk logging, administrator/startup integration, Changelog Viewer, and a 7-step Onboarding wizard",
        ],
    },
    ReleaseEntry {
        version: "v1.4.x",
        title: "Legacy Python Release Line",
        is_latest: false,
        bullets: &[
            "Supported OpenAI Whisper models for live microphone, system audio loopback, and audio/video file transcription",
            "Integrated free web translation engines, LibreTranslate, and configurable floating subtitle windows",
            "Provided basic SRT/VTT/TXT export, hallucination filtering, and global hotkey bindings",
        ],
    },
];

/// Single-instance Release Timeline & Changelog modal modeled after Screen Translate.
pub struct ChangelogWindow {
    state: Arc<Mutex<AppState>>,
    scroll_handle: ScrollHandle,
}

impl ChangelogWindow {
    pub fn open(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, cx: &mut App) {
        if let Some(existing) = state.lock().changelog_win {
            if existing
                .update(cx, |_, win, _| crate::platform::focus_window_async(win))
                .is_ok()
            {
                return;
            }
            state.lock().changelog_win = None;
        }
        let bounds = Bounds::centered(None, size(px(760.0), px(560.0)), cx);
        let st = Arc::clone(&state);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Changelog — Speech Translate".into()),
                    ..Default::default()
                }),
                show: true,
                focus: true,
                ..Default::default()
            },
            move |window, cx| {
                st.lock().changelog_win = Some(window.window_handle());
                let (is_dark, mica) = {
                    let s = st.lock();
                    (
                        FluentTheme::from_mode(s.config.theme).is_dark,
                        s.config.enable_mica_backdrop,
                    )
                };
                apply_fluent_window_backdrop(window, is_dark, mica);
                cx.new(|cx| {
                    let st_drop = Arc::clone(&st);
                    cx.on_release(move |_, _| {
                        st_drop.lock().changelog_win = None;
                    })
                    .detach();
                    ChangelogWindow {
                        state: st,
                        scroll_handle: ScrollHandle::new(),
                    }
                })
            },
        )
        .detach();
    }
}

impl Render for ChangelogWindow {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, mica) = {
            let s = self.state.lock();
            (s.config.theme, s.config.enable_mica_backdrop)
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        let mut timeline = div().flex().flex_col().gap(px(14.0)).pr(px(14.0));
        for rel in CHANGELOG_RELEASES {
            let mut bullet_list = div().flex().flex_col().gap(px(5.0));
            for b in rel.bullets {
                bullet_list = bullet_list.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(
                            div()
                                .mt(px(6.0))
                                .w(px(4.0))
                                .h(px(4.0))
                                .flex_shrink_0()
                                .rounded(px(999.0))
                                .bg(if rel.is_latest { t.accent } else { t.text_muted }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .line_height(px(17.0))
                                .text_color(t.text_secondary)
                                .child(*b),
                        ),
                );
            }

            timeline = timeline.child(
                div()
                    .flex()
                    .items_stretch()
                    .gap(px(14.0))
                    // Left vertical timeline rail + dot
                    .child(
                        div()
                            .w(px(18.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .mt(px(16.0))
                                    .w(px(10.0))
                                    .h(px(10.0))
                                    .rounded(px(999.0))
                                    .bg(if rel.is_latest { t.accent } else { t.border_control }),
                            )
                            .child(div().flex_1().w(px(2.0)).mt(px(4.0)).bg(t.border_subtle)),
                    )
                    // Release Card
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .p(px(14.0))
                            .rounded(px(8.0))
                            .bg(t.bg_card)
                            .border_1()
                            .border_color(if rel.is_latest { t.accent } else { t.border_subtle })
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .flex_wrap()
                                            .child(badge(
                                                if rel.is_latest {
                                                    rgba(0x22d3ee22)
                                                } else {
                                                    t.bg_control
                                                },
                                                if rel.is_latest {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                },
                                                rel.version,
                                            ))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(t.text_primary)
                                                    .child(rel.title),
                                            ),
                                    )
                                    .when(rel.version.trim_start_matches('v') == crate::VERSION, |d| {
                                        d.child(badge(t.success_bg, t.success, "Installed"))
                                    }),
                            )
                            .child(bullet_list),
                    ),
            );
        }

        div()
            .id("chg-root")
            .size_full()
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .on_mouse_move(|ev: &MouseMoveEvent, window, _| {
                handle_scrollbar_drag_move(ev, window);
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_scrollbar_drag();
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child("Release Timeline & Changelog"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("Version history, new features, and fixes across Speech Translate releases."),
                            ),
                    )
                    .child(badge(t.bg_control, t.text_secondary, format!("v{}", crate::VERSION))),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        div()
                            .id("chg-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .child(timeline),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll_handle)),
            )
            .child(
                div()
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(format!("{} releases", CHANGELOG_RELEASES.len())),
                    )
                    .child(
                        fluent_btn(t, true)
                            .id("chg-close")
                            .on_click(|_, win, _| win.remove_window())
                            .child(fluent_icon("check", 13.0, t.accent_text))
                            .child("Close"),
                    ),
            )
    }
}

/// Single-instance 7-step Setup & Onboarding wizard modeled after Screen Translate.
pub struct OnboardingWindow {
    state: Arc<Mutex<AppState>>,
    step: usize,
}

const ONBOARD_STEPS: &[&str] = &[
    "Welcome",
    "Speech Engine",
    "Runtime & Model",
    "Audio & OS",
    "Hotkeys",
    "Overlay & TTS",
    "Ready",
];

impl OnboardingWindow {
    pub fn open(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, cx: &mut App) {
        if let Some(existing) = state.lock().onboarding_win {
            if existing
                .update(cx, |_, win, _| crate::platform::focus_window_async(win))
                .is_ok()
            {
                return;
            }
            state.lock().onboarding_win = None;
        }
        let bounds = Bounds::centered(None, size(px(860.0), px(620.0)), cx);
        let st = Arc::clone(&state);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Speech Translate — Setup & Onboarding".into()),
                    ..Default::default()
                }),
                show: true,
                focus: true,
                ..Default::default()
            },
            move |window, cx| {
                st.lock().onboarding_win = Some(window.window_handle());
                let (is_dark, mica) = {
                    let s = st.lock();
                    (
                        FluentTheme::from_mode(s.config.theme).is_dark,
                        s.config.enable_mica_backdrop,
                    )
                };
                apply_fluent_window_backdrop(window, is_dark, mica);
                cx.new(|cx| {
                    let st_drop = Arc::clone(&st);
                    cx.on_release(move |_, _| {
                        st_drop.lock().onboarding_win = None;
                    })
                    .detach();
                    OnboardingWindow { state: st, step: 0 }
                })
            },
        )
        .detach();
    }
}

impl Render for OnboardingWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            mica,
            whisper_ready,
            onnx_ready,
            ready_asrs,
            mic_lbl,
            mic_opts,
            spk_lbl,
            spk_opts,
            ov_mode,
            runtimes_dir,
        ) = {
            let s = self.state.lock();
            let (ml, mo) = s.audio_device_dropdown(AudioCaptureMode::Microphone);
            let (sl, so) = s.audio_device_dropdown(AudioCaptureMode::SystemLoopback);
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.whisper_runtime_ready(),
                s.onnx_runtime_ready(),
                s.ready_asr_profiles().len(),
                ml,
                mo,
                sl,
                so,
                s.config.overlay_mode,
                s.paths.runtimes_dir.display().to_string(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        let cur = self.step;
        let feature_card = |icon: &'static str, title: &'static str, desc: &'static str| {
            div()
                .flex_1()
                .min_w(px(300.0))
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_icon(icon, 16.0, t.accent))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .line_height(px(17.0))
                        .text_color(t.text_secondary)
                        .child(desc),
                )
        };

        // Step indicator strip
        let mut step_bar = div().flex().items_center().justify_between().gap(px(6.0));
        for (idx, lbl) in ONBOARD_STEPS.iter().enumerate() {
            let active = idx == cur;
            let done = idx < cur;
            step_bar = step_bar.child(
                div()
                    .id(SharedString::from(format!("ob-step-{idx}")))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.step = idx;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(22.0))
                            .h(px(22.0))
                            .rounded(px(999.0))
                            .bg(if active {
                                t.accent
                            } else if done {
                                t.success_bg
                            } else {
                                t.bg_control
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if active {
                                t.accent_text
                            } else if done {
                                t.success
                            } else {
                                t.text_muted
                            })
                            .child(format!("{}", idx + 1)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active {
                                t.text_primary
                            } else {
                                t.text_muted
                            })
                            .whitespace_nowrap()
                            .child(*lbl),
                    ),
            );
        }

        let body: Div = match cur {
            0 => div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Welcome to Speech Translate"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Real-time speech transcription, translation, speaker diarization, batch subtitle workflows, and TTS dubbing."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(feature_card(
                            "mic",
                            "Live Mic & System Audio",
                            "Transcribe and translate your microphone or system audio with low-latency persistent GPU/CPU whisper-server acceleration.",
                        ))
                        .child(feature_card(
                            "overlay",
                            "Floating Subtitle Overlays",
                            "Use a single Combined window or Separate Captured/Translated windows with YouTube-style borderless captions and auto-compact toolbars.",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(feature_card(
                            "library",
                            "Hub & Subtitle Editor",
                            "Drop files into Hub, choose batch tasks, and edit subtitle tracks with or without audio. Queue exports in Deliver.",
                        ))
                        .child(feature_card(
                            "keyboard",
                            "Hotkeys, IPC & S2S TTS",
                            "Automate workflows with global shortcuts or `stctl`, rename live speakers, and speak translated lines to speakers or a virtual mic.",
                        )),
                )
                .child(
                    group_box(t)
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("How Speech Translate works on your OS"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(if cfg!(target_os = "windows") {
                                    "Windows: Native WASAPI loopback, multi-monitor overlays, and global hotkeys work out of the box. Install a managed whisper.cpp runtime pack next for local GPU transcription."
                                } else if cfg!(target_os = "macos") {
                                    "macOS: Grant Microphone, Accessibility (global hotkeys), and Screen Recording permissions for system audio loopback."
                                } else {
                                    "Linux: PipeWire/PulseAudio loopback works cleanly. On Wayland, global hotkeys can also be triggered via `stctl` IPC commands."
                                }),
                        ),
                ),
            1 => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Choose your primary speech backend"),
                )
                .child(setting_card(
                    t,
                    "cpu",
                    "Local whisper.cpp (Recommended)",
                    "Fast offline GGML models accelerated by NVIDIA CUDA or CPU via managed whisper-server.",
                    badge(
                        if whisper_ready { t.success_bg } else { t.bg_control },
                        if whisper_ready { t.success } else { t.text_muted },
                        if whisper_ready { "Runtime Ready" } else { "Not Installed" },
                    ),
                ))
                .child(setting_card(
                    t,
                    "sparkles",
                    "Local ONNX Models",
                    "Alternative speech & TTS models (Parakeet, SenseVoice, Moonshine, Kokoro, Piper).",
                    badge(
                        if onnx_ready { t.success_bg } else { t.bg_control },
                        if onnx_ready { t.success } else { t.text_muted },
                        if onnx_ready { "Runtime Ready" } else { "Not Installed" },
                    ),
                ))
                .child(setting_card(
                    t,
                    "globe",
                    "Cloud OpenAI-Compatible API",
                    "Zero local GPU usage using Groq, OpenAI, Deepgram, or any custom endpoint.",
                    fluent_btn(t, false)
                        .id("ob-go-asr")
                        .on_click(cx.listener(|this, _, _, _| {
                            let _ = this
                                .state
                                .lock()
                                .ui_tx
                                .send(UiEvent::OpenSettingsSection(SettingsSection::SpeechAsr));
                        }))
                        .child("Configure in Settings"),
                )),
            2 => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Runtime & Model Setup"),
                )
                .child(setting_card(
                    t,
                    "storage",
                    "Managed Runtimes Folder",
                    runtimes_dir,
                    fluent_btn(t, true)
                        .id("ob-open-perf")
                        .on_click(cx.listener(|this, _, _, _| {
                            let _ = this
                                .state
                                .lock()
                                .ui_tx
                                .send(UiEvent::OpenSettingsSection(SettingsSection::Performance));
                        }))
                        .child("Open Runtime Manager"),
                ))
                .child(setting_card(
                    t,
                    "download",
                    "Downloaded / Verified ASR Models",
                    format!("{ready_asrs} ready ASR profile(s) detected."),
                    fluent_btn(t, false)
                        .id("ob-open-models")
                        .on_click(cx.listener(|this, _, _, _| {
                            let _ = this
                                .state
                                .lock()
                                .ui_tx
                                .send(UiEvent::OpenSettingsSection(SettingsSection::SpeechAsr));
                        }))
                        .child("Manage Models"),
                )),
            3 => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Default Audio Devices"),
                )
                .child(setting_card(
                    t,
                    "mic",
                    "Microphone Input",
                    "Used when capturing your own voice.",
                    combo_trigger(t, mic_lbl, false)
                        .id("ob-mic-cb")
                        .w(px(260.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 280.0),
                                        width: 280.0,
                                        max_height: 240.0,
                                        searchable: true,
                                        options: mic_opts.clone(),
                                        on_select: Arc::new(move |val| {
                                            st_cb.lock().set_preferred_audio_device(
                                                AudioCaptureMode::Microphone,
                                                &val,
                                            );
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                ))
                .child(setting_card(
                    t,
                    "speaker",
                    "System Audio Loopback",
                    "Used when transcribing meetings, videos, streams, or games.",
                    combo_trigger(t, spk_lbl, false)
                        .id("ob-spk-cb")
                        .w(px(260.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 280.0),
                                        width: 280.0,
                                        max_height: 240.0,
                                        searchable: true,
                                        options: spk_opts.clone(),
                                        on_select: Arc::new(move |val| {
                                            st_cb.lock().set_preferred_audio_device(
                                                AudioCaptureMode::SystemLoopback,
                                                &val,
                                            );
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )),
            4 => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Global Hotkeys & IPC Automation"),
                )
                .child(setting_card(
                    t,
                    "keyboard",
                    "Toggle Capture / Overlay / Click-Through",
                    "Defaults: Alt+Shift+R (Record), Alt+Shift+O (Overlay), Alt+Shift+S (Click-through), Alt+Shift+X (Clear).",
                    fluent_btn(t, false)
                        .id("ob-open-hk")
                        .on_click(cx.listener(|this, _, _, _| {
                            let _ = this
                                .state
                                .lock()
                                .ui_tx
                                .send(UiEvent::OpenSettingsSection(SettingsSection::Hotkeys));
                        }))
                        .child("Customize Hotkeys"),
                )),
            5 => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Subtitle Overlay Mode & TTS"),
                )
                .child(setting_card(
                    t,
                    "overlay",
                    "Default Overlay Layout",
                    "Each mode (Combined, Separate Captured, Separate Translated) keeps its own independent style and alignment.",
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, ov_mode != OverlayMode::Separate)
                                .id("ob-ov-comb")
                                .h(px(28.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay_mode = OverlayMode::Bilingual;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("Combined (1 Window)"),
                        )
                        .child(
                            fluent_btn(t, ov_mode == OverlayMode::Separate)
                                .id("ob-ov-sep")
                                .h(px(28.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay_mode = OverlayMode::Separate;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("Separate (2 Windows)"),
                        ),
                ))
                .child(setting_card(
                    t,
                    "headphones",
                    "Speech-to-Speech Dubbing",
                    "Configure System, Kokoro-ONNX, Piper-TTS, Edge, or Cloud voices anytime from Settings -> TTS / S2S.",
                    fluent_btn(t, false)
                        .id("ob-open-tts")
                        .on_click(cx.listener(|this, _, _, _| {
                            let _ = this
                                .state
                                .lock()
                                .ui_tx
                                .send(UiEvent::OpenSettingsSection(SettingsSection::TtsS2s));
                        }))
                        .child("TTS Settings"),
                )),
            _ => div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .py(px(36.0))
                .child(fluent_icon("check", 32.0, t.success))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("You're all set!"),
                )
                .child(
                    div()
                        .max_w(px(460.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("Click Finish Setup to save your preferences. You can re-open this wizard anytime from Settings -> General -> Redo onboarding."),
                ),
        };

        let is_first = cur == 0;
        let is_last = cur == ONBOARD_STEPS.len() - 1;

        div()
            .id("ob-root")
            .size_full()
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .p(px(22.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child("Set up Speech Translate"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("Follow these steps to configure ASR, audio capture, and overlays. Everything can be changed later in Settings."),
                            ),
                    )
                    .child(badge(
                        t.bg_control,
                        t.text_secondary,
                        format!("Step {} of {}", cur + 1, ONBOARD_STEPS.len()),
                    )),
            )
            .child(step_bar)
            .child(div().h(px(1.0)).bg(t.border_subtle))
            .child(div().flex_1().min_h(px(0.0)).overflow_hidden().child(body))
            .child(
                div()
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .when(!is_first, |d| {
                                d.child(
                                    fluent_btn(t, false)
                                        .id("ob-back")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.step = this.step.saturating_sub(1);
                                            cx.notify();
                                        }))
                                        .child("Back"),
                                )
                            })
                            .child(
                                fluent_btn(t, false)
                                    .id("ob-skip")
                                    .on_click(cx.listener(|this, _, win, _| {
                                        let mut s = this.state.lock();
                                        s.config.onboarding_completed = true;
                                        s.save_all();
                                        win.remove_window();
                                    }))
                                    .child("Skip"),
                            ),
                    )
                    .child(
                        fluent_btn(t, true)
                            .id("ob-next")
                            .on_click(cx.listener(move |this, _, win, cx| {
                                if is_last {
                                    let mut s = this.state.lock();
                                    s.config.onboarding_completed = true;
                                    s.save_all();
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        "Setup complete — ready to transcribe!",
                                    );
                                    win.remove_window();
                                } else {
                                    this.step += 1;
                                    cx.notify();
                                }
                            }))
                            .child(if is_first {
                                "Get Started ->"
                            } else if is_last {
                                "Finish Setup"
                            } else {
                                "Next ->"
                            }),
                    ),
            )
    }
}
