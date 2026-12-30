//! Headless GPUI UI render-sweep tests modeled after Screen Translate's offscreen Qt suite.
//! Instantiates `SpeechTranslateApp` in an isolated temporary directory with zero live OS
//! hotkeys/IPC/network calls and renders EVERY page, EVERY Settings section, EVERY ASR &
//! Translator tab (including OpenRouter & Proxy with multi-line inputs), and EVERY modal window
//! in both Dark and Light themes so layout/text-shaping panics are caught immediately.

use gpui::TestAppContext;
use st_core::{AsrBackendTab, OverlayMode, OverlayStyleKey, ThemeMode, TranslatorTab};
use st_ui::dropdown_window::{DropdownOption, DropdownPopupWindow, DropdownRequest};
use st_ui::general_modals::{ChangelogWindow, OnboardingWindow};
use st_ui::history_window::HistorySessionWindow;
use st_ui::overlay::{OverlayToolbarWindow, SubtitleOverlayWindow, auto_compact_for_width};
use st_ui::quick_control_window::QuickControlWindow;
use st_ui::state::{InfoSeverity, MediaHubTab, SettingsSection};
use st_ui::task_editor_window::{
    CustomTaskEditorWindow, CustomTasksManagerWindow, HotkeyTaskEditorWindow,
    ToolbarItemEditorWindow,
};
use st_ui::{AppState, NavPage, SpeechTranslateApp, SubtitleEditorWindow};
use std::path::PathBuf;
use std::sync::Arc;

struct TempTestDir(PathBuf);

impl TempTestDir {
    fn new(prefix: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("st-ui-test-{prefix}-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[gpui::test]
fn render_all_pages_and_settings_sections_dark_and_light(cx: &mut TestAppContext) {
    let tmp = TempTestDir::new("all-pages");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio test runtime");
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));

    // Seed realistic multi-line proxy & OpenRouter prompt strings that previously panicked `shape_line`
    {
        let mut s = state.lock();
        if let Some(col) = s.config.proxy.collections.first_mut() {
            col.http_proxies = "http://127.0.0.1:8080\nhttp://10.0.0.2:8080".into();
            col.https_proxies = "https://127.0.0.1:8443\nhttps://10.0.0.2:8443".into();
            col.no_proxy = "localhost\n127.0.0.1\r\n::1".into();
        }
        for prof in &mut s.profiles.translator_profiles {
            if prof.tab == TranslatorTab::OpenRouter {
                prof.system_template = "Line 1: Translate cleanly.\nLine 2: Keep tone.\r\nLine 3: Output only translation.".into();
            }
        }
        // Disable animations so render sweep completes cleanly in single frames
        s.config.animations.enabled = false;
    }

    let state_for_app = Arc::clone(&state);
    let (app_view, vcx) =
        cx.add_window_view(|_window, cx| SpeechTranslateApp::new_headless(state_for_app, cx));

    let all_pages = [
        NavPage::Transcribe,
        NavPage::Tools,
        NavPage::BatchFiles,
        NavPage::SpeechToSpeech,
        NavPage::History,
        NavPage::Log,
        NavPage::About,
        NavPage::Settings,
    ];

    let all_sections = [
        SettingsSection::General,
        SettingsSection::Startup,
        SettingsSection::Logging,
        SettingsSection::Transcription,
        SettingsSection::Appearance,
        SettingsSection::Sound,
        SettingsSection::Animations,
        SettingsSection::AudioVad,
        SettingsSection::SpeechAsr,
        SettingsSection::KeyOverrides,
        SettingsSection::HallucinationFilters,
        SettingsSection::Translation,
        SettingsSection::TtsS2s,
        SettingsSection::Proxy,
        SettingsSection::Hotkeys,
        SettingsSection::Overlays,
        SettingsSection::OverlayToolbar,
        SettingsSection::IpcBridge,
        SettingsSection::Performance,
        SettingsSection::Storage,
        SettingsSection::BackupImport,
        SettingsSection::HardwareDebug,
    ];

    let all_asr_tabs = [
        AsrBackendTab::WhisperCpp,
        AsrBackendTab::OnnxLocal,
        AsrBackendTab::Trit,
        AsrBackendTab::Kyutai,
        AsrBackendTab::CloudOpenAi,
    ];

    let all_tl_tabs = [
        TranslatorTab::WebTranslators,
        TranslatorTab::OfflineOnnxNmt,
        TranslatorTab::Argos,
        TranslatorTab::LibreTranslate,
        TranslatorTab::OpenRouter,
        TranslatorTab::OpenAiCompatible,
        TranslatorTab::DeepL,
    ];

    for theme in [ThemeMode::Dark, ThemeMode::Light] {
        state.lock().config.theme = theme;

        // 1. Sweep all top-level navigation pages
        for page in all_pages {
            app_view.update(vcx, |app, cx| {
                app.navigate_to_page(page, cx);
            });
            vcx.refresh().expect("render top-level page");
            if page == NavPage::SpeechToSpeech {
                assert!(vcx.debug_bounds("s2s-profile-cb").is_some());
            }
            if page == NavPage::Tools {
                let previous = state.lock().config.overlay_mode;
                let (_, _, width, height) = state.lock().main_win_bounds;
                vcx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(520.)));
                state.lock().config.overlay_mode = OverlayMode::Separate;
                app_view.update(vcx, |_, cx| cx.notify());
                vcx.refresh().unwrap();
                let original = vcx.debug_bounds("tools-style-Original").unwrap();
                let translated = vcx.debug_bounds("tools-style-Translation").unwrap();
                assert!(translated.top() >= original.bottom());
                assert!(vcx.debug_bounds("tools-close-editor").is_some());
                assert!(translated.bottom() <= gpui::px(520.), "{translated:?}");
                state.lock().config.overlay_mode = previous;
                vcx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
            }
        }

        // 2. Sweep all Settings sections
        app_view.update(vcx, |app, cx| {
            app.navigate_to_page(NavPage::Settings, cx);
        });
        for section in all_sections {
            app_view.update(vcx, |app, cx| {
                app.navigate_to_settings_section(section, cx);
            });
            vcx.refresh().expect("render settings section");
            let graph = match section {
                SettingsSection::Storage => Some("usage-label-0"),
                SettingsSection::Performance => Some("memory-plot"),
                _ => None,
            };
            if let Some(graph) = graph {
                let pos = vcx.debug_bounds(graph).expect("usage graph").center();
                vcx.simulate_mouse_move(pos, gpui::MouseButton::Left, Default::default());
                vcx.refresh().expect("hover usage graph");
                let selection = if section == SettingsSection::Storage {
                    "storage-selection"
                } else {
                    "memory-selection"
                };
                assert!(vcx.debug_bounds(selection).is_some(), "{selection}");
            }
        }

        app_view.update(vcx, |app, cx| {
            app.state.lock().filter_profiles_tab = true;
            app.navigate_to_settings_section(SettingsSection::HallucinationFilters, cx);
        });
        vcx.refresh().expect("render filter assignments");
        state.lock().filter_profiles_tab = false;

        app_view.update(vcx, |app, cx| app.navigate_to_page(NavPage::Transcribe, cx));
        vcx.refresh().unwrap();
        let both = vcx.debug_bounds("tb-both").unwrap().center();
        vcx.simulate_click(both, Default::default());
        assert_eq!(
            state.lock().config.capture_mode,
            st_core::AudioCaptureMode::Both
        );
        assert!(state.lock().capture_review_win.is_none());
        assert!(!state.lock().is_recording);
        let previous_mode = state.lock().config.capture_mode;
        for mode in [
            st_core::AudioCaptureMode::Both,
            st_core::AudioCaptureMode::Microphone,
            st_core::AudioCaptureMode::SystemLoopback,
        ] {
            app_view.update(vcx, |app, cx| {
                app.navigate_to_page(NavPage::Transcribe, cx);
                app.state.lock().config.confirm_transcription = true;
                app.request_capture(mode, cx);
            });
            vcx.run_until_parked();
            let handle = state
                .lock()
                .capture_review_win
                .expect("separate review window");
            let mut review = gpui::VisualTestContext::from_window(handle, vcx);
            review.refresh().expect("render transcription review");
            review.simulate_keystrokes("escape");
            vcx.run_until_parked();
            app_view.update(vcx, |app, _| {
                assert!(state.lock().capture_review_win.is_none());
                let s = app.state.lock();
                assert!(!s.is_recording);
                assert_eq!(s.config.capture_mode, previous_mode);
            });
        }
        state.lock().config.confirm_transcription = false;

        // Jump from a preview to a setting below the fold, even across sections.
        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::General, cx);
            app.settings_search_input
                .update(cx, |input, cx| input.set_value("words per line", cx));
        });
        vcx.refresh().unwrap();
        let result = vcx
            .debug_bounds("result-overlay-word-limit")
            .expect("individual setting preview");
        vcx.simulate_click(result.center(), Default::default());
        vcx.refresh().unwrap();
        vcx.refresh().unwrap();
        assert_eq!(state.lock().settings_section, SettingsSection::Overlays);
        let highlighted = vcx
            .debug_bounds("highlight-overlay-word-limit")
            .expect("highlighted control");
        app_view.update(vcx, |app, cx| {
            let viewport = app.settings_scroll_handle.bounds();
            assert!(
                viewport.contains(&highlighted.center()),
                "row {highlighted:?} in {viewport:?}"
            );
            assert!(app.settings_search_input.read(cx).value().is_empty());
        });

        // 3. Sweep all STT / ASR provider tabs
        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::SpeechAsr, cx);
        });
        state.lock().telemetry_snapshot.gpus = vec![st_models::GpuInfo {
            name: "Test GPU".into(),
            vendor: "NVIDIA".into(),
            vram_total_mb: Some(8192),
            vram_used_mb: Some(1024),
            compute_util_pct: None,
            accelerator: st_models::RuntimeAccelerator::Cuda,
        }];
        if cfg!(target_os = "macos") {
            state.lock().telemetry_snapshot.gpus[0].accelerator =
                st_models::RuntimeAccelerator::Metal;
        }
        state.lock().telemetry_snapshot.ram_total_mb = if cfg!(target_os = "macos") {
            12288
        } else {
            8192
        };
        state.lock().telemetry_snapshot.ram_used_mb = 4096;
        state.lock().config.source_language = "en".into();
        state.lock().telemetry_snapshot.cpu_cores = 8;
        state.lock().telemetry_snapshot.gpus[0].compute_util_pct = Some(12);
        vcx.refresh().expect("render recommendations trigger");
        let open = vcx.debug_bounds("asr-recommendations").unwrap().center();
        vcx.simulate_click(open, Default::default());
        vcx.refresh().expect("render model recommendations");
        let dialog = vcx.debug_bounds("recommendations-dialog").unwrap();
        let primary = vcx.debug_bounds("rec-primary").unwrap();
        let alternative = vcx.debug_bounds("rec-alternative").unwrap();
        assert!(
            primary.right() <= alternative.left(),
            "{primary:?} {alternative:?}"
        );
        assert_eq!(primary.top(), alternative.top());
        assert_eq!(primary.bottom(), alternative.bottom());
        let view_model = vcx.debug_bounds("recommend-whisper-small-q5_1").unwrap();
        let other_model = vcx.debug_bounds("recommend-trit-parakeet").unwrap();
        assert_eq!(view_model.top(), other_model.top());
        assert!(dialog.contains(&view_model.center()));
        assert!(vcx.debug_bounds("rec-cpu-load").is_some());
        assert!(vcx.debug_bounds("rec-gpu-load").is_some());
        let (_, _, width, height) = state.lock().main_win_bounds;
        vcx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(510.)));
        vcx.refresh().unwrap();
        let narrow_body = vcx.debug_bounds("rec-body").unwrap();
        let first = vcx.debug_bounds("rec-primary").unwrap();
        let second = vcx.debug_bounds("rec-alternative").unwrap();
        assert!(first.bottom() <= second.top(), "{first:?} {second:?}");
        assert!(first.right() <= narrow_body.right());
        assert!(second.right() <= narrow_body.right());
        let close = vcx.debug_bounds("close-recommendations").unwrap();
        assert!(close.bottom() <= gpui::px(510.) && close.top() >= narrow_body.bottom());
        assert!(vcx.debug_bounds("rec-live").unwrap().bottom() <= narrow_body.top());
        vcx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
        vcx.refresh().unwrap();
        assert!(
            vcx.debug_bounds("recommend-whisper-large-v3-turbo")
                .is_none()
        );
        assert!(vcx.debug_bounds("recommend-whisper-small-q5_1").is_some());
        let toggle = vcx.debug_bounds("rec-keep-gpu").unwrap().center();
        vcx.simulate_click(toggle, Default::default());
        vcx.refresh().unwrap();
        assert!(vcx.debug_bounds("recommend-whisper-small-q5_1").is_none());
        assert!(vcx.debug_bounds("rec-alternative").is_none());
        assert!(vcx.debug_bounds("recommend-trit-parakeet").is_some());
        // With both the GPU reserved and too little RAM, keep rechecking available.
        let ram = state.lock().telemetry_snapshot.ram_used_mb;
        app_view.update(vcx, |_, cx| {
            let mut s = state.lock();
            s.telemetry_snapshot.ram_used_mb = s.telemetry_snapshot.ram_total_mb;
            drop(s);
            cx.notify();
        });
        vcx.refresh().unwrap();
        assert!(vcx.debug_bounds("rec-empty").is_some());
        assert!(vcx.debug_bounds("rec-recheck").is_some());
        state.lock().telemetry_snapshot.ram_used_mb = ram;
        vcx.simulate_click(toggle, Default::default());
        vcx.refresh().unwrap();
        assert!(vcx.debug_bounds("recommend-whisper-small-q5_1").is_some());
        assert!(vcx.debug_bounds("recommend-trit-parakeet").is_some());
        let batch = vcx.debug_bounds("rec-batch").unwrap().center();
        vcx.simulate_click(batch, Default::default());
        vcx.refresh().unwrap();
        let batch_cpu = if cfg!(target_os = "macos") {
            "recommend-whisper-large-v3"
        } else {
            "recommend-whisper-medium"
        };
        assert!(vcx.debug_bounds(batch_cpu).is_some());
        let runtime = if cfg!(target_os = "macos") {
            "whisper-metal"
        } else {
            "whisper-cuda"
        };
        let target = vcx
            .debug_bounds(if cfg!(target_os = "macos") {
                "recommend-runtime-whisper-metal"
            } else {
                "recommend-runtime-whisper-cuda"
            })
            .unwrap()
            .center();
        vcx.simulate_click(target, Default::default());
        vcx.refresh().unwrap();
        assert_eq!(
            state.lock().selected_runtime_cards["asr-rt:whisper"],
            runtime
        );
        assert!(state.lock().expanded_runtime_packs.contains(runtime));
        vcx.simulate_click(open, Default::default());
        vcx.refresh().unwrap();
        let view = vcx
            .debug_bounds("recommend-trit-parakeet")
            .unwrap()
            .center();
        let dialog = vcx.debug_bounds("recommendations-dialog").unwrap();
        assert!(
            dialog.contains(&view),
            "Button {view:?} outside dialog {dialog:?}"
        );
        vcx.simulate_click(view, Default::default());
        vcx.refresh().expect("open recommended model");
        app_view.update(vcx, |app, _| {
            assert!(!app.recommendations_open, "View model click at {view:?}")
        });
        assert_eq!(state.lock().settings_asr_tab, AsrBackendTab::Trit);
        app_view.update(vcx, |app, cx| {
            assert_eq!(app.model_search_query, r#""trit · parakeet redux""#);
            app.model_search_input
                .update(cx, |input, cx| input.set_value("", cx));
        });
        for asr_tab in all_asr_tabs {
            app_view.update(vcx, |app, cx| {
                app.state.lock().settings_asr_tab = asr_tab;
                app.load_selected_settings_profiles_into_inputs(cx);
                cx.notify();
            });
            vcx.refresh().expect("render ASR tab");
            assert!(
                vcx.debug_bounds("asr-engine-source").is_some(),
                "{asr_tab:?}"
            );
            assert_eq!(
                vcx.debug_bounds("asr-hf-search").is_some(),
                asr_tab != AsrBackendTab::CloudOpenAi
            );
            if asr_tab == AsrBackendTab::OnnxLocal {
                // Verify runtime card dropdown selector renders and selected card is expanded by default
                assert!(vcx.debug_bounds("runtime-card-selector-asr-rt").is_some());
                if theme == ThemeMode::Dark {
                    assert!(vcx.debug_bounds("runtime-install-sherpa-cpu").is_some());
                } else {
                    // Light pass remembers the card selected earlier; switch back to sherpa-cpu explicitly
                    app_view.update(vcx, |app, cx| {
                        let mut s = app.state.lock();
                        s.selected_runtime_cards
                            .insert("asr-rt:sherpa".into(), "sherpa-cpu".into());
                        s.expanded_runtime_packs.insert("sherpa-cpu".into());
                        drop(s);
                        cx.notify();
                    });
                    vcx.refresh().expect("render sherpa-cpu card");
                    assert!(vcx.debug_bounds("runtime-install-sherpa-cpu").is_some());
                }
                let install = vcx
                    .debug_bounds("runtime-install-sherpa-cpu")
                    .unwrap()
                    .center();
                vcx.simulate_click(install, Default::default());
                rt.block_on(async {
                    for _ in 0..100 {
                        if state.lock().pending_confirm.is_some() {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    }
                });
                vcx.refresh().unwrap();
                assert!(
                    state
                        .lock()
                        .pending_confirm
                        .as_ref()
                        .is_some_and(|p| !p.danger && p.confirm_label == "Install"),
                    "Missing confirmation at {install:?}"
                );
                vcx.simulate_keystrokes("escape");
                assert!(state.lock().pending_confirm.is_none());
                assert!(state.lock().runtime_installs.is_empty());
                assert_eq!(state.lock().registry.templates(asr_tab).count(), 8);
                assert!(vcx.debug_bounds("asr-scope-filter").is_some());
                assert!(vcx.debug_bounds("asr-lang-filter").is_some());
                // DirectML is Windows-only. A stale selection falls back to Sherpa CPU elsewhere.
                app_view.update(vcx, |app, cx| {
                    let mut s = app.state.lock();
                    s.selected_runtime_cards
                        .insert("asr-rt:sherpa".into(), "sherpa-directml".into());
                    s.expanded_runtime_packs.insert("sherpa-directml".into());
                    drop(s);
                    cx.notify();
                });
                vcx.refresh().expect("resolve Sherpa runtime selection");
                assert_eq!(
                    vcx.debug_bounds("runtime-card-sherpa-directml").is_some(),
                    cfg!(windows)
                );
                assert_eq!(
                    vcx.debug_bounds("runtime-card-sherpa-cpu").is_some(),
                    !cfg!(windows)
                );
                // Switch to onnx-gpu for extraction progress check
                let id = st_models::RuntimePackId::OnnxGpu.as_str();
                app_view.update(vcx, |app, cx| {
                    let mut s = app.state.lock();
                    s.selected_runtime_cards
                        .insert("asr-rt:sherpa".into(), id.into());
                    s.expanded_runtime_packs.insert(id.into());
                    s.runtime_installs.insert(
                        id.into(),
                        st_models::RuntimeInstallProgress {
                            pack_id: id.into(),
                            filename: "onnxruntime.zip".into(),
                            phase: st_models::RuntimeInstallPhase::Extracting,
                            processed_bytes: 512_000_000,
                            total_bytes: Some(1_024_000_000),
                            speed_bps: 128_000_000,
                            elapsed_secs: 4,
                            eta_secs: Some(4),
                        },
                    );
                    cx.notify();
                });
                vcx.refresh().expect("render runtime extraction progress");
                assert!(vcx.debug_bounds("runtime-Extracting-onnx-gpu").is_some());
                state.lock().runtime_installs.remove(id);
            }
            if let Some(engine) = asr_tab.engine() {
                let install = match engine {
                    st_core::RustEngine::Qwen => "runtime-install-qwen-asr",
                    st_core::RustEngine::Trit => {
                        // Runtime dropdown lives inside the profile card when a Trit profile exists
                        if state
                            .lock()
                            .profiles
                            .asr_profiles
                            .iter()
                            .any(|p| p.backend == AsrBackendTab::Trit)
                        {
                            assert!(vcx.debug_bounds("asr-prof-runtime-cb").is_some());
                        }
                        assert!(vcx.debug_bounds("asr-dev-auto").is_none());
                        "runtime-install-trit"
                    }
                    st_core::RustEngine::Kyutai => {
                        assert!(vcx.debug_bounds("kyutai-runtime").is_some());
                        assert!(vcx.debug_bounds("runtime-card-selector-kyutai").is_some());
                        if state
                            .lock()
                            .profiles
                            .asr_profiles
                            .iter()
                            .any(|p| p.backend == AsrBackendTab::Kyutai)
                        {
                            assert!(vcx.debug_bounds("asr-prof-runtime-cb").is_some());
                        }
                        assert!(vcx.debug_bounds("asr-dev-auto").is_none());
                        assert!(vcx.debug_bounds("runtime-install-st-kyutai").is_none());
                        if st_models::kyutai::CUDA_PLATFORM {
                            let before = state.lock().kyutai;
                            app_view.update(vcx, |app, cx| {
                                let mut s = app.state.lock();
                                s.kyutai.cuda_installed = true;
                                s.kyutai.gpu_ready = true;
                                s.selected_runtime_cards
                                    .insert("kyutai".into(), st_models::kyutai::INSTALL_ID.into());
                                s.expanded_runtime_packs
                                    .insert(st_models::kyutai::INSTALL_ID.into());
                                drop(s);
                                cx.notify();
                            });
                            vcx.refresh().unwrap();
                            let delete = vcx.debug_bounds("kyutai-delete").unwrap().center();
                            vcx.simulate_click(delete, Default::default());
                            vcx.refresh().unwrap();
                            assert!(
                                state
                                    .lock()
                                    .pending_confirm
                                    .as_ref()
                                    .is_some_and(|p| p.danger && p.title.contains("CUDA"))
                            );
                            vcx.simulate_keystrokes("escape");
                            assert!(state.lock().pending_confirm.is_none());
                            state.lock().kyutai = before;
                        }
                        continue;
                    }
                };
                assert!(vcx.debug_bounds(install).is_some(), "{install}");
                app_view.update(vcx, |app, cx| {
                    app.runtime_dialog = Some(st_ui::pages::runtimes_ui::RuntimeDialog::Import(
                        st_models::RuntimePackId::Speech(engine),
                    ));
                    cx.notify();
                });
                vcx.refresh().unwrap();
                vcx.simulate_keystrokes("escape");
                app_view.update(vcx, |app, cx| {
                    assert!(app.runtime_dialog.is_none());
                    app.state.lock().custom_model_modal_open = true;
                    cx.notify();
                });
                vcx.refresh().unwrap();
                assert!(vcx.debug_bounds("settings-dialog").unwrap().size.height > gpui::px(120.));
                vcx.simulate_keystrokes("escape");
                assert!(!state.lock().custom_model_modal_open);
            }
        }

        // 4. Sweep all Translation provider tabs (specifically exercising OpenRouter & OfflineNmt)
        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::Translation, cx);
        });
        for tl_tab in all_tl_tabs {
            app_view.update(vcx, |app, cx| {
                app.state.lock().settings_tl_tab = tl_tab;
                app.load_selected_settings_profiles_into_inputs(cx);
                cx.notify();
            });
            vcx.refresh().expect("render translator tab");
        }

        // 5. Sweep all 5 engine-specific TTS / S2S tabs (Edge TTS removed) & verify per-engine profiles
        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
        });
        for tts_tab in st_core::TtsBackendTab::ALL {
            app_view.update(vcx, |app, cx| {
                let mut s = app.state.lock();
                if !s.profiles.tts_profiles.iter().any(|p| p.engine == tts_tab) {
                    let mut p = st_core::TtsProfile::from_engine(
                        format!("test-tts-{}", tts_tab.engine_id()),
                        format!("Test {}", tts_tab.label()),
                        tts_tab,
                    );
                    if tts_tab == st_core::TtsBackendTab::Pocket {
                        p.settings.pocket_model = "french_24l".into();
                    }
                    if tts_tab == st_core::TtsBackendTab::Piper {
                        p.settings.piper_voice_model = "de_DE-thorsten-medium".into();
                    }
                    s.profiles.add_tts_profile(p);
                } else if let Some(p) = s
                    .profiles
                    .tts_profiles
                    .iter_mut()
                    .find(|p| p.engine == tts_tab)
                {
                    if tts_tab == st_core::TtsBackendTab::Pocket {
                        p.settings.pocket_model = "french_24l".into();
                    }
                    if tts_tab == st_core::TtsBackendTab::Piper {
                        p.settings.piper_voice_model = "de_DE-thorsten-medium".into();
                    }
                }
                let pid = s
                    .profiles
                    .tts_profiles
                    .iter()
                    .find(|p| p.engine == tts_tab)
                    .unwrap()
                    .id
                    .clone();
                s.settings_tts_tab = tts_tab;
                s.settings_selected_tts_profile_id = pid.clone();
                let _ = s.profiles.set_active_tts(&pid);
                s.sync_active_tts_to_config();
                cx.notify();
            });
            vcx.refresh().expect("render TTS engine tab");
            assert!(
                vcx.debug_bounds("tts-voice-preview").is_some(),
                "{tts_tab:?}"
            );
            assert!(
                vcx.debug_bounds("s-tts-prof-cb").is_some(),
                "TTS profile chooser missing on {tts_tab:?}"
            );
            app_view.update(vcx, |app, cx| {
                let value = app.s2s_test_input.read(cx).value();
                match tts_tab {
                    st_core::TtsBackendTab::Pocket => assert!(value.starts_with("Bonjour")),
                    st_core::TtsBackendTab::Piper => assert!(value.starts_with("Hallo")),
                    _ => assert!(!value.is_empty()),
                }
            });
            if tts_tab == st_core::TtsBackendTab::Pocket {
                assert!(vcx.debug_bounds("pocket-model").is_some());
                assert!(vcx.debug_bounds("pocket-voice").is_some());
            }
        }

        app_view.update(vcx, |app, cx| {
            app.s2s_test_input.update(cx, |input, cx| {
                input.set_value("A short custom sentence.", cx)
            });
            app.state.lock().settings_tts_tab = st_core::TtsBackendTab::Pocket;
            cx.notify();
        });
        vcx.refresh().expect("render custom voice preview");
        app_view.update(vcx, |app, cx| {
            assert_eq!(
                app.s2s_test_input.read(cx).value(),
                "A short custom sentence."
            );
            // The second theme reuses the same app and editable preview.
            app.s2s_test_input
                .update(cx, |input, cx| input.set_value("", cx));
        });

        // 6. Render Global Hotkeys confirmation dialogs (Remove & Duplicate)
        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::Hotkeys, cx);
            let first_id = app
                .state
                .lock()
                .config
                .shortcuts
                .entries
                .first()
                .map(|e| e.id.clone());
            if let Some(id) = first_id {
                app.state.lock().hotkey_confirm_dialog = Some((id, true));
            }
            cx.notify();
        });
        vcx.refresh().expect("render Remove Hotkey confirmation");

        app_view.update(vcx, |app, cx| {
            let cur = app.state.lock().hotkey_confirm_dialog.clone();
            if let Some((id, _)) = cur {
                app.state.lock().hotkey_confirm_dialog = Some((id, false));
            }
            cx.notify();
        });
        vcx.refresh().expect("render Duplicate Hotkey confirmation");
        state.lock().hotkey_confirm_dialog = None;

        // 7. Render Subtitle Hub (Library Hub with project card + Batch Process with diarization ON)
        app_view.update(vcx, |app, cx| {
            let mut s = app.state.lock();
            if s.media_projects.is_empty() {
                let mut tr = st_core::Transcript::new("Demo Lecture", "en");
                tr.target_language = Some("ja".into());
                tr.ensure_speaker("SPEAKER_00");
                tr.segments
                    .push(st_core::Segment::new(0, 2500, "Welcome everyone."));
                let mut proj = s
                    .create_and_save_media_project_from_transcript(
                        "Demo Lecture".into(),
                        Some("C:/missing/demo.mp4".into()),
                        Vec::new(),
                        &tr,
                        2500,
                        true,
                        "whisper".into(),
                        Some("Google".into()),
                    )
                    .expect("save demo project");
                proj.tags = vec!["test".into(), "lecture".into()];
                s.save_media_project(proj);
            }
            s.media_hub_tab = MediaHubTab::LibraryHub;
            drop(s);
            app.navigate_to_page(NavPage::BatchFiles, cx);
        });
        vcx.refresh().expect("render Subtitle Hub Library Hub");
        let edit = vcx.debug_bounds("hub-edit").unwrap().center();
        vcx.simulate_click(edit, Default::default());
        vcx.refresh().unwrap();
        assert!(state.lock().pending_confirm.is_some());
        vcx.simulate_keystrokes("escape");
        assert!(state.lock().pending_confirm.is_none());
        let project = vcx.debug_bounds("hub-project").unwrap().center();
        vcx.simulate_mouse_down(project, gpui::MouseButton::Right, Default::default());
        vcx.simulate_mouse_up(project, gpui::MouseButton::Right, Default::default());
        vcx.run_until_parked();
        let menu = state.lock().dropdown_popup_win.expect("project menu");
        let mut popup = gpui::VisualTestContext::from_window(menu, vcx);
        popup.refresh().unwrap();
        popup.simulate_keystrokes("down down down down down right");
        assert!(state.lock().dropdown_popup_win.is_some());
        popup.simulate_keystrokes("left right down enter");
        assert!(state.lock().dropdown_popup_win.is_none());
        let project_id = {
            let mut s = state.lock();
            let project = &s.media_projects[0];
            assert_eq!(project.status, st_core::MediaProjectStatus::InProgress);
            let id = project.id.clone();
            s.reprocess_project = Some(id.clone());
            id
        };
        app_view.update(vcx, |_, cx| cx.notify());
        vcx.refresh()
            .expect("trigger dedicated reprocess modal window");
        vcx.run_until_parked();
        assert!(state.lock().reprocess_project.is_none());
        let reproc_win = state
            .lock()
            .reprocess_win
            .expect("dedicated ReprocessMediaWindow should open");
        {
            let mut rvcx = gpui::VisualTestContext::from_window(reproc_win, vcx);
            rvcx.refresh().expect("render ReprocessMediaWindow");
            let apply = rvcx
                .debug_bounds("apply-import")
                .expect("visible apply button in ReprocessMediaWindow")
                .center();
            rvcx.simulate_click(apply, Default::default());
            rvcx.run_until_parked();
        }
        assert!(state.lock().reprocess_win.is_none());
        {
            let mut s = state.lock();
            assert_eq!(s.media_hub_tab, MediaHubTab::BatchProcess);
            assert_eq!(
                s.batch_queue.last().unwrap().project_id.as_ref(),
                Some(&project_id)
            );
            assert_eq!(s.media_projects.len(), 1);
            s.media_hub_tab = MediaHubTab::LibraryHub;
            s.reexport_project = Some(project_id);
            s.media_projects[0].status = st_core::MediaProjectStatus::Unreviewed;
        }
        app_view.update(vcx, |_, cx| cx.notify());
        vcx.refresh()
            .expect("render re-export without a source file");
        vcx.simulate_keystrokes("escape");
        app_view.update(vcx, |app, cx| {
            let mut s = app.state.lock();
            s.media_hub_grid = !s.media_hub_grid;
            s.imports.push_back((tmp.0.join("sample.mkv"), true));
            drop(s);
            cx.notify();
        });
        vcx.refresh()
            .expect("alternate layout and batch import review");
        assert!(vcx.debug_bounds("slider-job-wrap").is_some());
        vcx.simulate_keystrokes("escape");
        app_view.update(vcx, |app, cx| {
            let mut s = app.state.lock();
            s.batch_queue = vec![st_ui::state::BatchQueueItem {
                path: "sample.mkv".into(),
                options: st_ui::state::BatchOptions::from_state(&s),
                status: "Transcribing 2/4".into(),
                progress: 0.45,
                progress_detail: "Recognizing chunk 2 of 4".into(),
                ..Default::default()
            }];
            s.media_hub_tab = MediaHubTab::BatchProcess;
            s.runtime_asr_overrides.enable_diarization = Some(true);
            cx.notify();
        });
        vcx.refresh().expect("render Subtitle Hub Batch Process");
        assert!(vcx.debug_bounds("batch-card-0").is_some());
        assert!(vcx.debug_bounds("batch-overall-progress").is_some());
        assert!(vcx.debug_bounds("batch-card-progress-0").is_some());
        for open in [true, false] {
            let toggle = vcx.debug_bounds("batch-terminal-toggle").unwrap();
            vcx.simulate_click(toggle.center(), gpui::Modifiers::default());
            vcx.refresh().unwrap();
            assert_eq!(vcx.debug_bounds("batch-terminal-rows").is_some(), open);
        }
        let position = gpui::point(gpui::px(450.), gpui::px(270.));
        vcx.simulate_event(gpui::FileDropEvent::Entered {
            position,
            paths: gpui::ExternalPaths([tmp.0.join("sample.mp4")].into_iter().collect()),
        });
        vcx.simulate_event(gpui::FileDropEvent::Pending { position });
        vcx.refresh().unwrap();
        assert!(
            vcx.debug_bounds("media-drop-indicator")
                .unwrap()
                .contains(&position)
        );
        vcx.simulate_event(gpui::FileDropEvent::Submit { position });
        vcx.refresh().unwrap();
        assert!(vcx.debug_bounds("media-drop-indicator").is_none());
        assert!(
            vcx.debug_bounds("apply-import").is_some(),
            "review missing, waiting files: {:?}",
            state.lock().imports
        );

        // Review repeated and distinct files in one drop, then append another drop.
        for files in [vec!["sample.mp4", "b.mkv"], vec!["extra.mp4"]] {
            vcx.simulate_event(gpui::FileDropEvent::Entered {
                position,
                paths: gpui::ExternalPaths(
                    files.into_iter().map(|name| tmp.0.join(name)).collect(),
                ),
            });
            vcx.simulate_event(gpui::FileDropEvent::Pending { position });
            vcx.refresh().unwrap();
            vcx.simulate_event(gpui::FileDropEvent::Submit { position });
            vcx.refresh().unwrap();
            assert!(vcx.debug_bounds("import-queue").is_some());
            assert!(vcx.debug_bounds("allow-duplicate-1").is_some());
        }
        assert!(vcx.debug_bounds("review-file-3").is_some());
        for control in ["review-file-0", "apply-import"] {
            let pt = vcx.debug_bounds(control).unwrap().center();
            vcx.simulate_click(pt, Default::default());
            vcx.refresh().unwrap();
        }
        assert!(vcx.debug_bounds("import-queue").is_some());
        vcx.simulate_keystrokes("escape");
        state
            .lock()
            .imports
            .push_back(("C:/missing/demo.mp4".into(), false));
        app_view.update(vcx, |_, cx| cx.notify());
        vcx.refresh().unwrap();
        assert!(vcx.debug_bounds("confirm-duplicate").is_some());
        let pt = vcx.debug_bounds("apply-import").unwrap().center();
        vcx.simulate_click(pt, Default::default());
        vcx.refresh().unwrap();
        assert!(vcx.debug_bounds("confirm-duplicate").is_some());
        vcx.simulate_keystrokes("escape");

        // 8. Render Live Transcribe in ASR-only mode, Diarization strip + TTS ON pill, and floating Toast
        app_view.update(vcx, |app, cx| {
            let mut s = app.state.lock();
            s.config.enable_translate = false;
            s.config.s2s.enabled = true;
            s.runtime_asr_overrides.enable_diarization = Some(true);
            s.live_transcript.ensure_speaker("SPEAKER_00");
            s.set_notice(
                InfoSeverity::Success,
                "Floating toast above workspace with max width and zero layout shift.",
            );
            drop(s);
            app.navigate_to_page(NavPage::Transcribe, cx);
        });
        vcx.refresh()
            .expect("render Live ASR-only + speakers + TTS + floating toast");
        let mode = state.lock().config.capture_mode;
        state.lock().config.capture_mode = st_core::AudioCaptureMode::Both;
        state.lock().config.audio_meter_expanded = true;
        vcx.refresh().unwrap();
        assert!(vcx.debug_bounds("live-dual-meter").is_some());
        for expanded in [false, true] {
            let toggle = vcx.debug_bounds("live-meter-toggle").unwrap().center();
            vcx.simulate_click(toggle, Default::default());
            vcx.refresh().unwrap();
            assert_eq!(state.lock().config.audio_meter_expanded, expanded);
            assert_eq!(vcx.debug_bounds("live-dual-meter").is_some(), expanded);
        }
        state.lock().config.capture_mode = mode;
        state.lock().config.enable_translate = true;
        state.lock().config.s2s.enabled = false;
        state.lock().runtime_asr_overrides.clear();
        state.lock().notice = None;

        // 9. Render History with expanded session
        let test_sid = {
            let mut s = state.lock();
            let sid = s.start_history_session("live_speaker", "Sync Meeting".into(), None, true);
            s.record_history_entry_in_session(
                &sid,
                "Speaker 1",
                "EN",
                "JA",
                "whisper",
                "Google",
                "Hello team",
                "皆さんこんにちは",
            );
            s.expanded_history_session_ids.insert(sid.clone());
            sid
        };
        app_view.update(vcx, |app, cx| {
            app.navigate_to_page(NavPage::History, cx);
        });
        vcx.refresh().expect("render History expanded session");
        state.lock().delete_history_session(&test_sid);

        // 10. Render Settings -> Subtitle Overlay across all 3 independent modes
        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::Overlays, cx);
        });
        for key in [
            OverlayStyleKey::Combined,
            OverlayStyleKey::SeparateSource,
            OverlayStyleKey::SeparateTranslated,
        ] {
            app_view.update(vcx, |app, cx| {
                app.state.lock().settings_overlay_tab = key;
                cx.notify();
            });
            vcx.refresh().expect("render Subtitle Overlay mode tab");
        }
    }
}

#[gpui::test]
fn render_all_modal_and_secondary_windows_headless(cx: &mut TestAppContext) {
    let tmp = TempTestDir::new("modals");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio test runtime");
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    state.lock().config.animations.enabled = false;

    let first_tb_id = state
        .lock()
        .overlay_toolbar
        .first()
        .map(|i| i.id.clone())
        .expect("default toolbar item");
    let first_hk_id = state
        .lock()
        .config
        .shortcuts
        .entries
        .first()
        .map(|e| e.id.clone());

    // Verify Subtitle Editor starts clean & empty (no fake demo cues or peaks)
    {
        let s = state.lock();
        assert!(
            s.editor.transcript.segments.is_empty(),
            "Subtitle Editor must start empty on fresh launch"
        );
        assert!(s.editor.waveform_peaks.is_empty());
        assert_eq!(s.editor.duration_ms, 0);
    }

    // Verify default fresh install has no ASR profiles and overrides do NOT alter saved profile preferences
    {
        let mut s = state.lock();
        assert!(s.profiles.asr_profiles.is_empty());
        assert!(s.profiles.active_asr().is_none());
        s.profiles.add_asr_profile(st_core::AsrEngineProfile {
            id: "test-vad-profile".into(),
            name: "Test VAD".into(),
            backend: AsrBackendTab::WhisperCpp,
            model_id: AsrBackendTab::WhisperCpp.default_model().into(),
            base_url: String::new(),
            api_key: String::new(),
            remote_model: String::new(),
            params: st_core::ModelInferenceParams::default(),
            enable_vad: true,
            helpers: Default::default(),
            enable_forced_alignment: false,
            enable_diarization: false,
            diarization: st_core::DiarizationConfig::default(),
            preprocessing: st_core::VoicePreprocessingConfig::default(),
            hallucination_pack_ids: vec!["base-filter".into()],
            verified: false,
            runtime_pack_id: "whisper-cpu".into(),
        });
        let saved_vad = s.profiles.active_asr().unwrap().enable_vad;
        s.runtime_asr_overrides.enable_vad = Some(!saved_vad);
        assert_eq!(s.effective_vad(), !saved_vad);
        assert_eq!(s.profiles.active_asr().unwrap().enable_vad, saved_vad);
        s.runtime_asr_overrides.clear();
        assert_eq!(s.effective_vad(), saved_vad);
        let _ = s.profiles.delete_asr_profile("test-vad-profile");
    }

    // Verify auto-compact toolbar width hysteresis
    assert!(auto_compact_for_width(500.0, false));
    assert!(auto_compact_for_width(750.0, true));
    assert!(!auto_compact_for_width(780.0, true));
    assert!(!auto_compact_for_width(750.0, false));

    // Verify independent overlay settings per mode (Combined / Separate Source / Separate Translated)
    {
        let mut s = state.lock();
        s.config
            .overlay
            .update_appearance(OverlayStyleKey::Combined, |a| a.opacity = 0.77);
        s.config
            .overlay
            .update_appearance(OverlayStyleKey::SeparateSource, |a| a.opacity = 0.42);
        s.config
            .overlay
            .update_appearance(OverlayStyleKey::SeparateTranslated, |a| a.opacity = 0.91);
        assert!(
            (s.config
                .overlay
                .appearance_for(OverlayStyleKey::Combined)
                .opacity
                - 0.77)
                .abs()
                < 0.01
        );
        assert!(
            (s.config
                .overlay
                .appearance_for(OverlayStyleKey::SeparateSource)
                .opacity
                - 0.42)
                .abs()
                < 0.01
        );
        assert!(
            (s.config
                .overlay
                .appearance_for(OverlayStyleKey::SeparateTranslated)
                .opacity
                - 0.91)
                .abs()
                < 0.01
        );
    }

    let modal_sid = {
        let mut s = state.lock();
        let sid = s.start_history_session("batch", "Modal History Check".into(), None, true);
        s.record_history_entry_in_session(
            &sid,
            "Speaker 1",
            "EN",
            "ID",
            "whisper",
            "Google",
            "Testing modal detail",
            "Menguji detail modal",
        );
        sid
    };

    cx.update(|app| {
        HotkeyTaskEditorWindow::open(Arc::clone(&state), first_hk_id, app);
        CustomTasksManagerWindow::open(Arc::clone(&state), app);
        CustomTaskEditorWindow::open(Arc::clone(&state), None, app);
        ToolbarItemEditorWindow::open(Arc::clone(&state), first_tb_id, app);
        SubtitleEditorWindow::open(Arc::clone(&state), app);
        HistorySessionWindow::open(Arc::clone(&state), modal_sid, app);
        ChangelogWindow::open(Arc::clone(&state), app);
        OnboardingWindow::open(Arc::clone(&state), app);
        QuickControlWindow::open(Arc::clone(&state), app);
        state.lock().config.overlay.subtitle_style_enabled = true;
        SubtitleOverlayWindow::open(Arc::clone(&state), OverlayMode::Bilingual, app);
        OverlayToolbarWindow::open(Arc::clone(&state), None, app);
        DropdownPopupWindow::open(
            Arc::clone(&state),
            DropdownRequest {
                screen_origin: gpui::point(gpui::px(100.0), gpui::px(100.0)),
                width: 180.0,
                max_height: 280.0,
                searchable: true,
                options: vec![
                    DropdownOption::language("auto", "Auto Detect", true, true, false),
                    DropdownOption::language("en", "English", true, true, true),
                    DropdownOption::with_sub(
                        "long-dev",
                        "Headphones (Realtek High Definition Audio Stereo Loopback Device Virtual Cable)",
                        "Default",
                        false,
                    ),
                ],
                on_select: Arc::new(|_| {}),
            },
            app,
        );
    });

    cx.run_until_parked();
    cx.refresh()
        .expect("render all secondary & modal windows (non-compact toolbar)");

    // Resolve a release list after the popup opens without contacting GitHub.
    let (send, receive) = tokio::sync::oneshot::channel();
    let output = Arc::clone(&state);
    cx.update(|app| {
        DropdownPopupWindow::open_loading(
            Arc::clone(&state),
            DropdownRequest {
                screen_origin: gpui::point(gpui::px(100.), gpui::px(100.)),
                width: 390.,
                max_height: 360.,
                searchable: true,
                options: vec![DropdownOption::with_sub("", "Latest", "Loading", true)],
                on_select: Arc::new(move |tag| {
                    output.lock().runtime_versions.insert("trit".into(), tag);
                }),
            },
            receive,
            app,
        );
    });
    cx.run_until_parked();
    let menu = state.lock().dropdown_popup_win.expect("version menu");
    let mut versions = gpui::VisualTestContext::from_window(menu, cx);
    versions.refresh().unwrap();
    assert!(
        send.send(vec![
            DropdownOption::with_sub("", "Latest", "v2", true),
            DropdownOption::with_sub("v1", "v1", "runtime.zip", false),
        ])
        .is_ok()
    );
    versions.run_until_parked();
    versions.refresh().unwrap();
    versions.simulate_keystrokes("down enter");
    assert_eq!(
        state
            .lock()
            .runtime_versions
            .get("trit")
            .map(String::as_str),
        Some("v1")
    );

    let overlay = state.lock().combined_overlay_win.expect("combined overlay");
    let mut overlay_view = gpui::VisualTestContext::from_window(overlay, cx);
    overlay_view.refresh().unwrap();
    let point = gpui::point(gpui::px(30.), gpui::px(32.));
    overlay_view.simulate_mouse_down(point, gpui::MouseButton::Right, Default::default());
    overlay_view.simulate_mouse_up(point, gpui::MouseButton::Right, Default::default());
    cx.run_until_parked();
    let menu = state.lock().overlay_ctx_win.expect("overlay menu");
    let mut menu_view = gpui::VisualTestContext::from_window(menu, cx);
    menu_view.refresh().unwrap();
    let rail = menu_view.debug_bounds("dctx-idle-op").unwrap();
    menu_view.simulate_mouse_down(rail.center(), gpui::MouseButton::Left, Default::default());
    let end = gpui::point(rail.left() + rail.size.width * 0.25, rail.center().y);
    menu_view.simulate_mouse_move(end, gpui::MouseButton::Left, Default::default());
    menu_view.simulate_mouse_up(end, gpui::MouseButton::Left, Default::default());
    {
        let s = state.lock();
        assert!(
            (0.18..0.30).contains(
                &s.config
                    .overlay
                    .appearance_for(OverlayStyleKey::Combined)
                    .opacity
            )
        );
        assert_eq!(
            s.config
                .overlay
                .appearance_for(OverlayStyleKey::SeparateSource)
                .opacity,
            0.42
        );
    }
    menu_view.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(state.lock().overlay_ctx_win.is_none());

    // Switch back to compact mode and verify Separate dual overlays + dual toolbars render cleanly
    state.lock().config.overlay.compact_toolbar = true;
    cx.update(|app| {
        SubtitleOverlayWindow::open(Arc::clone(&state), OverlayMode::Separate, app);
        OverlayToolbarWindow::open(Arc::clone(&state), None, app);
    });
    cx.run_until_parked();
    cx.refresh()
        .expect("render separate dual overlays and toolbars");
    {
        let s = state.lock();
        assert!(s.combined_overlay_win.is_none());
        assert!(s.source_overlay_win.is_some());
        assert!(s.translated_overlay_win.is_some());
        assert!(s.source_toolbar_win.is_some());
        assert!(s.translated_toolbar_win.is_some());
    }

    // Verify closing all overlays also cleanly dismisses all detached toolbars & context menu
    cx.update(|app| {
        SubtitleOverlayWindow::close_all(&state, app);
    });
    cx.run_until_parked();
    {
        let s = state.lock();
        assert!(s.combined_overlay_win.is_none());
        assert!(s.source_overlay_win.is_none());
        assert!(s.translated_overlay_win.is_none());
        assert!(!s.any_toolbar_open());
        assert!(s.overlay_ctx_win.is_none());
    }
}

#[gpui::test]
fn presets_unlimited_no_panic_required_runtime_and_warming_ui(cx: &mut TestAppContext) {
    let tmp = TempTestDir::new("presets-runtime-warm");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    state.lock().config.animations.enabled = false;
    let state_for_app = Arc::clone(&state);
    let (app_view, vcx) =
        cx.add_window_view(|_win, cx| SpeechTranslateApp::new_headless(state_for_app, cx));

    // 1. Default model warming enabled + warm-up banner renders cleanly when warming
    assert!(state.lock().config.enable_model_warming);
    {
        let mut s = state.lock();
        s.is_recording = true;
        s.is_warming_model = true;
        s.live_stage = Some("Warming up Whisper model…".into());
    }
    app_view.update(vcx, |app, cx| {
        app.active_page = NavPage::Transcribe;
        cx.notify();
    });
    vcx.refresh().expect("render warming banner");
    assert!(vcx.debug_bounds("live-model-warming-banner").is_some());
    {
        let mut s = state.lock();
        s.is_recording = false;
        s.is_warming_model = false;
        s.live_stage = None;
    }

    // 2. Empty runtime_pack_id blocks readiness
    {
        let mut s = state.lock();
        s.profiles.add_asr_profile(st_core::AsrEngineProfile {
            id: "no-rt".into(),
            name: "No Runtime".into(),
            backend: AsrBackendTab::WhisperCpp,
            model_id: AsrBackendTab::WhisperCpp.default_model().into(),
            base_url: String::new(),
            api_key: String::new(),
            remote_model: String::new(),
            params: st_core::ModelInferenceParams::default(),
            enable_vad: true,
            helpers: Default::default(),
            enable_forced_alignment: false,
            enable_diarization: false,
            diarization: st_core::DiarizationConfig::default(),
            preprocessing: st_core::VoicePreprocessingConfig::default(),
            hallucination_pack_ids: vec!["base-filter".into()],
            verified: false,
            runtime_pack_id: String::new(),
        });
        assert!(s.ready_asr_profiles().is_empty());
        let reason = s.asr_readiness_reason().expect("must reject empty runtime");
        assert!(reason.contains("Select a runtime"), "unexpected: {reason}");
    }

    // 3. Transcription page: model warming toggle + Unlimited preset selection does NOT panic
    app_view.update(vcx, |app, cx| {
        app.active_page = NavPage::Settings;
        app.state.lock().settings_section = SettingsSection::Transcription;
        cx.notify();
    });
    vcx.refresh().expect("render transcription settings");
    assert!(vcx.debug_bounds("gen-model-warming").is_some());
    let warm_pt = vcx.debug_bounds("gen-model-warming").unwrap().center();
    vcx.simulate_click(warm_pt, Default::default());
    vcx.refresh().unwrap();
    assert!(!state.lock().config.enable_model_warming);
    assert!(state.lock().config.warm_local_translation);
    let warm_local = vcx.debug_bounds("warm-local-translation").unwrap().center();
    vcx.simulate_click(warm_local, Default::default());
    vcx.refresh().unwrap();
    assert!(!state.lock().config.warm_local_translation);

    // Test Max utterances -> Unlimited via real DropdownPopupWindow
    let rows_btn = vcx.debug_bounds("gen-main-max-rows-cb").unwrap().center();
    vcx.simulate_mouse_down(rows_btn, gpui::MouseButton::Left, Default::default());
    vcx.run_until_parked();
    let dd_win = state.lock().dropdown_popup_win.expect("rows popup opened");
    let mut dd_vcx = gpui::VisualTestContext::from_window(dd_win, vcx);
    dd_vcx.refresh().expect("render rows dropdown");
    let unlim_rows = dd_vcx
        .debug_bounds("ddwin-opt-6")
        .expect("Unlimited rows opt")
        .center();
    dd_vcx.simulate_click(unlim_rows, Default::default());
    vcx.run_until_parked();
    app_view.update(vcx, |_, cx| cx.notify());
    vcx.refresh()
        .expect("refresh after selecting unlimited rows");
    assert_eq!(state.lock().config.main_max_visible_segments, 0);
    app_view.update(vcx, |app, cx| {
        assert_eq!(app.main_max_rows_input.read(cx).value(), "0");
    });

    // Test Max words -> Unlimited via real DropdownPopupWindow
    let words_btn = vcx.debug_bounds("gen-main-max-words-cb").unwrap().center();
    vcx.simulate_mouse_down(words_btn, gpui::MouseButton::Left, Default::default());
    vcx.run_until_parked();
    let dd_win = state.lock().dropdown_popup_win.expect("words popup opened");
    let mut dd_vcx = gpui::VisualTestContext::from_window(dd_win, vcx);
    dd_vcx.refresh().expect("render words dropdown");
    let unlim_words = dd_vcx
        .debug_bounds("ddwin-opt-7")
        .expect("Unlimited words opt")
        .center();
    dd_vcx.simulate_click(unlim_words, Default::default());
    vcx.run_until_parked();
    app_view.update(vcx, |_, cx| cx.notify());
    vcx.refresh()
        .expect("refresh after selecting unlimited words");
    assert_eq!(state.lock().config.main_max_words_per_line, 0);
    app_view.update(vcx, |app, cx| {
        assert_eq!(app.main_max_words_input.read(cx).value(), "0");
    });

    // 4. Key Overrides renders inline model->translator dropdowns cleanly
    app_view.update(vcx, |app, cx| {
        app.state.lock().settings_section = SettingsSection::KeyOverrides;
        cx.notify();
    });
    vcx.refresh().expect("render key overrides");
    assert!(
        vcx.debug_bounds("ko-ov-en").is_some()
            || vcx.debug_bounds("ko-ov-auto").is_some()
            || vcx.debug_bounds("ko-ov-af").is_some(),
        "expected inline key override dropdown in model language rows"
    );

    // 5. Translation's language card tracks the active tab, and the visual zero-typing
    //    language picker opens as a standalone modal (no duplicate chip strip).
    app_view.update(vcx, |app, cx| {
        app.state.lock().settings_section = SettingsSection::SpeechAsr;
        app.state.lock().settings_asr_tab = AsrBackendTab::WhisperCpp;
        cx.notify();
    });
    vcx.refresh()
        .expect("render speech asr customize languages button");
    assert!(vcx.debug_bounds("model-lang-edit-btn").is_some());

    app_view.update(vcx, |app, cx| {
        app.state.lock().settings_section = SettingsSection::Translation;
        app.state.lock().settings_tl_tab = TranslatorTab::WebTranslators;
        cx.notify();
    });
    vcx.refresh()
        .expect("render translator manual override card (web)");
    assert!(vcx.debug_bounds("tl-lang-override-card").is_some());
    assert!(vcx.debug_bounds("tl-lang-ov-cb").is_some());
    assert!(vcx.debug_bounds("tl-lang-edit-btn").is_some());

    // Switching tab to DeepL syncs the card's target away from web:google
    app_view.update(vcx, |app, cx| {
        app.state.lock().settings_tl_tab = TranslatorTab::DeepL;
        cx.notify();
    });
    vcx.refresh()
        .expect("render translator manual override card (deepl)");
    assert!(!state.lock().tl_lang_override_target.starts_with("web:"));

    // Open the modal via top-level TestAppContext after releasing `vcx`
    cx.update(|app| {
        st_ui::pages::lang_override_ui::LangPickerWindow::open(
            Arc::clone(&state),
            st_ui::pages::lang_override_ui::LangTarget::Model {
                model_id: AsrBackendTab::WhisperCpp.default_model().into(),
                label: "Whisper Small".into(),
            },
            app,
        );
    });
    cx.run_until_parked();
    let lp_win = state
        .lock()
        .lang_picker_win
        .expect("lang picker modal opened");
    let mut lp_vcx = gpui::VisualTestContext::from_window(lp_win, cx);
    lp_vcx.refresh().expect("render lang picker modal");
    assert!(lp_vcx.debug_bounds("lang-picker-modal").is_some());
    assert!(lp_vcx.debug_bounds("ml-tile-auto").is_some());
    assert!(lp_vcx.debug_bounds("ml-chip-rm-0").is_none());
    lp_vcx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(state.lock().lang_picker_win.is_none());
}

#[gpui::test]
fn fluent_window_skins_backdrops_and_animations_settings_no_panic(cx: &mut TestAppContext) {
    use st_core::{MaxFpsPolicy, SmoothScrollCurve, WindowBackdrop};

    let tmp = TempTestDir::new("fluent-integration");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    state.lock().config.animations.enabled = false;

    // Default Settings section must open at General (not STT/ASR)
    assert_eq!(state.lock().settings_section, SettingsSection::General);

    // Exercise both custom frameless window shell (default true) and native OS frame fallback (false)
    for custom_frame in [true, false] {
        state.lock().config.custom_window_frame = custom_frame;
        let state_for_app = Arc::clone(&state);
        let (app_view, vcx) =
            cx.add_window_view(|_win, cx| SpeechTranslateApp::new_headless(state_for_app, cx));

        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::Appearance, cx);
        });
        vcx.refresh()
            .expect("render Appearance with Status Bar controls");
        assert!(vcx.debug_bounds("status-bar-settings-card").is_some());
        assert!(vcx.debug_bounds("sb-auto-setup-log").is_some());
        assert!(vcx.debug_bounds("sb-interval-cb").is_some());
        assert!(vcx.debug_bounds("sb-format-input").is_some());

        // Sweep ThemeMode (including Follow System), skins, custom accent, and all 5 OS backdrops
        for mode in [ThemeMode::System, ThemeMode::Dark, ThemeMode::Light] {
            for skin in ["default", "nord", "catppuccin", "dracula", "monochrome"] {
                for backdrop in WindowBackdrop::ALL {
                    {
                        let mut s = state.lock();
                        s.config.theme = mode;
                        s.config.theme_skin = skin.into();
                        s.config.use_custom_accent = skin == "nord";
                        s.config.accent_color_hex = "#6366F1".into();
                        s.config.window_backdrop = backdrop;
                    }
                    app_view.update(vcx, |_, cx| cx.notify());
                    vcx.refresh()
                        .expect("render Appearance with skin + backdrop");
                }
            }
        }

        // Sweep Animations section with reduce_motion, MaxFps variants, and SmoothScroll curves
        app_view.update(vcx, |app, cx| {
            app.navigate_to_settings_section(SettingsSection::Animations, cx);
        });
        for (reduce, fps, curve) in [
            (
                false,
                MaxFpsPolicy::FollowMonitor,
                SmoothScrollCurve::Quadratic,
            ),
            (true, MaxFpsPolicy::Custom(120), SmoothScrollCurve::Cosine),
            (false, MaxFpsPolicy::Uncapped, SmoothScrollCurve::NoSmooth),
        ] {
            {
                let mut s = state.lock();
                s.config.animations.reduce_motion = reduce;
                s.config.animations.max_fps = fps;
                s.config.animations.smooth_scrolling = curve != SmoothScrollCurve::NoSmooth;
                s.config.animations.smooth_scroll_mode = curve;
            }
            app_view.update(vcx, |_, cx| cx.notify());
            vcx.refresh()
                .expect("render Animations with motion + smooth scroll");
        }

        // Verify Settings Search indexes the new Appearance and Animations entries
        for (query, expected_selector) in [
            ("backdrop", "result-window-backdrop"),
            ("skin", "result-theme-skin"),
            ("frame rate", "result-max-frame-rate"),
            ("smooth scrolling", "result-smooth-scrolling"),
            ("reduce motion", "result-reduce-motion"),
        ] {
            app_view.update(vcx, |app, cx| {
                app.settings_search_input
                    .update(cx, |inp, cx| inp.set_value(query, cx));
                cx.notify();
            });
            vcx.refresh().expect("render settings search results");
            assert!(
                vcx.debug_bounds(expected_selector).is_some(),
                "expected settings search hit `{expected_selector}` for query `{query}`"
            );
        }
    }
}

#[gpui::test]
fn per_profile_diarization_spinboxes_and_overhauled_onboarding_work(cx: &mut TestAppContext) {
    use st_core::{AsrEngineProfile, DiarizationConfig, VoicePreprocessingConfig};

    let tmp = TempTestDir::new("diar-and-onboarding");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    {
        let mut s = state.lock();
        s.config.animations.enabled = false;
        s.profiles.add_asr_profile(AsrEngineProfile {
            id: "asr-w".into(),
            name: "Whisper Meeting".into(),
            backend: AsrBackendTab::WhisperCpp,
            model_id: AsrBackendTab::WhisperCpp.default_model().into(),
            base_url: String::new(),
            api_key: String::new(),
            remote_model: String::new(),
            params: Default::default(),
            enable_vad: true,
            helpers: Default::default(),
            enable_forced_alignment: false,
            enable_diarization: true,
            diarization: DiarizationConfig {
                method: st_core::DiarizationMethod::Auto,
                max_speakers: 17,
                similarity_threshold: 0.73,
                include_labels_in_export: true,
            },
            preprocessing: VoicePreprocessingConfig::default(),
            hallucination_pack_ids: vec!["base-filter".into()],
            verified: false,
            runtime_pack_id: "whisper-cpu".into(),
        });
        s.profiles.add_asr_profile(AsrEngineProfile {
            id: "asr-o".into(),
            name: "ONNX Duo".into(),
            backend: AsrBackendTab::OnnxLocal,
            model_id: AsrBackendTab::OnnxLocal.default_model().into(),
            base_url: String::new(),
            api_key: String::new(),
            remote_model: String::new(),
            params: Default::default(),
            enable_vad: true,
            helpers: Default::default(),
            enable_forced_alignment: false,
            enable_diarization: true,
            diarization: DiarizationConfig {
                method: st_core::DiarizationMethod::Classic,
                max_speakers: 3,
                similarity_threshold: 0.92,
                include_labels_in_export: false,
            },
            preprocessing: VoicePreprocessingConfig::default(),
            hallucination_pack_ids: vec!["base-filter".into()],
            verified: false,
            runtime_pack_id: "sherpa-cpu".into(),
        });
        s.settings_asr_tab = AsrBackendTab::WhisperCpp;
        s.settings_selected_asr_profile_id = "asr-w".into();
    }

    let state_for_app = Arc::clone(&state);
    let (app_view, vcx) =
        cx.add_window_view(|_win, cx| SpeechTranslateApp::new_headless(state_for_app, cx));

    // 1. Verify Whisper profile diarization spinboxes sync to (17, 0.73)
    app_view.update(vcx, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::SpeechAsr, cx);
    });
    vcx.refresh().expect("render whisper diarization");
    assert!(vcx.debug_bounds("asr-runtime-args").is_some());
    let help = vcx.debug_bounds("asr-options-help").unwrap();
    app_view.update(vcx, |app, cx| {
        let scroll = &app.settings_scroll_handle;
        let y = scroll.offset().y + scroll.bounds().top() - help.top() + gpui::px(50.);
        scroll.set_offset(gpui::point(gpui::px(0.), y.min(gpui::px(0.))));
        cx.notify();
    });
    vcx.refresh().unwrap();
    for visible in [true, false] {
        let button = vcx.debug_bounds("asr-options-help").unwrap().center();
        vcx.simulate_click(button, Default::default());
        vcx.refresh().unwrap();
        assert_eq!(vcx.debug_bounds("asr-supported-options").is_some(), visible);
    }
    for (draft, expected) in [
        ("--prompt 'New York'", "--prompt 'New York'"),
        ("--model invalid", "--prompt 'New York'"),
        ("", ""),
        ("--temperature 0.2", "--temperature 0.2"),
    ] {
        app_view.update(vcx, |app, cx| {
            app.asr_prof_args_input.update(cx, |i, cx| {
                i.set_value(draft, cx);
                cx.emit(st_ui::text_input::TextInputEvent::Changed(draft.into()));
            });
        });
        vcx.refresh().unwrap();
        assert_eq!(
            state.lock().profiles.asr_profiles[0].params.runtime_args,
            expected
        );
    }
    assert!(vcx.debug_bounds("asr-helpers").is_some());
    assert!(vcx.debug_bounds("helper-get-wav2vec2-align-en").is_some());
    assert!(
        vcx.debug_bounds("helper-get-mms-align-multilingual")
            .is_some()
    );
    let header = vcx.debug_bounds("asr-frozen-header").unwrap();
    let picker = vcx.debug_bounds("asr-ready-profiles").unwrap();
    {
        let mut s = state.lock();
        s.runtime_packs
            .iter_mut()
            .find(|p| p.id == "onnx-cpu")
            .unwrap()
            .ready = true;
        let spec = s.registry.spec("wav2vec2-align-en").unwrap();
        let dir = s.registry.model_dir_for(spec);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["model_quantized.onnx", "vocab.json"] {
            std::fs::write(dir.join(name), b"fixture").unwrap();
        }
    }
    app_view.update(vcx, |_, cx| cx.notify());
    vcx.refresh().unwrap();
    let control = "helper-use-wav2vec2-align-en";
    let bounds = vcx.debug_bounds(control).unwrap();
    app_view.update(vcx, |app, cx| {
        let scroll = &app.settings_scroll_handle;
        let y = scroll.offset().y + scroll.bounds().top() - bounds.top() + gpui::px(80.);
        scroll.set_offset(gpui::point(gpui::px(0.), y.min(gpui::px(0.))));
        cx.notify();
    });
    vcx.refresh().unwrap();
    assert_eq!(vcx.debug_bounds("asr-frozen-header").unwrap(), header);
    assert_eq!(vcx.debug_bounds("asr-ready-profiles").unwrap(), picker);
    app_view.update(vcx, |app, _| {
        assert!(app.settings_scroll_handle.offset().y < gpui::px(0.));
        assert!(app.settings_scroll_handle.bounds().top() >= header.bottom());
    });
    // The MMS language list must be available before downloading the helper.
    {
        // A cached card may contain only a code until resolved for display.
        let s = state.lock();
        let spec = s.registry.spec("mms-align-multilingual").unwrap();
        let mut cache = s.lang_cache.clone();
        cache.asr_models.insert(
            spec.id.clone(),
            st_core::lang_cache::ModelLanguages {
                source: st_core::lang_cache::model_language_source(spec).unwrap(),
                checked: chrono::Utc::now(),
                languages: vec![st_core::LanguageEntry {
                    code: "ak".into(),
                    name: "AK".into(),
                }],
            },
        );
        assert_eq!(
            st_core::languages_for_asr_model(spec, &cache)[0].name,
            "Akan"
        );
    }
    let link = vcx.debug_bounds("helper-mms-languages").unwrap().center();
    vcx.simulate_click(link, Default::default());
    vcx.refresh().unwrap();
    {
        let s = state.lock();
        let modal = s.model_langs_modal.as_ref().unwrap();
        assert!(modal.title.contains("MMS"));
        assert_eq!(modal.languages.len(), 129);
        for language in &modal.languages {
            assert!(
                !language.name.eq_ignore_ascii_case(&language.code),
                "{}",
                language.code
            );
        }
        for code in ["nl", "ja", "sw"] {
            assert!(modal.languages.iter().any(|lang| lang.code == code));
        }
        assert!(modal.languages.iter().all(|lang| lang.code != "auto"));
    }
    let (list, page) = app_view.update(vcx, |app, _| {
        (
            app.model_langs_modal_scroll.clone(),
            app.settings_scroll_handle.clone(),
        )
    });
    let page_before = page.offset();
    let scroll = |vcx: &mut gpui::VisualTestContext, dy| {
        vcx.simulate_event(gpui::ScrollEvent {
            position: list.bounds().center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(dy))),
            modifiers: Default::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: gpui::ScrollSource::Pointer,
        });
        vcx.refresh().unwrap();
        assert_eq!(
            page.offset(),
            page_before,
            "wheel reached the Settings page"
        );
    };
    scroll(vcx, -100.);
    assert!(list.offset().y < gpui::px(0.));
    scroll(vcx, 200.);
    assert_eq!(list.offset().y, gpui::px(0.));
    scroll(vcx, 100.); // Even at the edge, the page must stay still.
    let close = vcx
        .debug_bounds("model-langs-modal-close")
        .unwrap()
        .center();
    vcx.simulate_click(close, Default::default());
    vcx.refresh().unwrap();
    let pos = vcx.debug_bounds(control).unwrap().center();
    vcx.simulate_click(pos, Default::default());
    vcx.refresh().unwrap();
    {
        let s = state.lock();
        let p = s
            .profiles
            .asr_profiles
            .iter()
            .find(|p| p.id == "asr-w")
            .unwrap();
        assert!(p.helpers.wav2vec2 && p.enable_forced_alignment);
        assert_eq!(p.model_id, AsrBackendTab::WhisperCpp.default_model());
        assert!(
            !s.profiles
                .asr_profiles
                .iter()
                .find(|p| p.id == "asr-o")
                .unwrap()
                .helpers
                .wav2vec2
        );
    }
    assert!(vcx.debug_bounds("asr-diar-max-spin").is_some());
    assert!(vcx.debug_bounds("asr-diar-sens-spin").is_some());
    app_view.update(vcx, |app, cx| {
        assert_eq!(app.asr_diar_max_speakers_spin.read(cx).value(), 17.0);
        assert!((app.asr_diar_sensitivity_spin.read(cx).value() - 0.73).abs() < 1e-4);
    });

    // Only verified, usable profiles can be selected, even if a popup goes stale.
    {
        let mut s = state.lock();
        let mut cloud = s.profiles.asr_profiles[0].clone();
        cloud.backend = AsrBackendTab::CloudOpenAi;
        cloud.base_url = "https://example.invalid/v1".into();
        cloud.remote_model = "test".into();
        cloud.id = "unverified".into();
        s.profiles.add_asr_profile(cloud.clone());
        cloud.verified = true;
        cloud.id = "ready".into();
        s.profiles.add_asr_profile(cloud);
        s.runtime_asr_overrides.enable_vad = Some(false);
    }
    app_view.update(vcx, |app, cx| {
        app.select_ready_asr_profile("ready", cx);
        app.select_ready_asr_profile("unverified", cx);
    });
    vcx.refresh().unwrap();
    {
        let s = state.lock();
        assert_eq!(s.settings_asr_tab, AsrBackendTab::CloudOpenAi);
        assert_eq!(s.settings_selected_asr_profile_id, "ready");
        assert_eq!(s.profiles.active_asr().unwrap().id, "ready");
        assert!(!s.runtime_asr_overrides.has_any());
    }

    // 2. Switch to ONNX profile -> spinboxes sync independently to (3, 0.92)
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        s.settings_asr_tab = AsrBackendTab::OnnxLocal;
        s.settings_selected_asr_profile_id = "asr-o".into();
        drop(s);
        // A native dropdown callback only updates the selected ID.
        cx.notify();
    });
    vcx.refresh().expect("render onnx diarization");
    app_view.update(vcx, |app, cx| {
        assert!(app.asr_prof_args_input.read(cx).value().is_empty());
        assert_eq!(app.asr_diar_max_speakers_spin.read(cx).value(), 3.0);
        assert!((app.asr_diar_sensitivity_spin.read(cx).value() - 0.92).abs() < 1e-4);
    });

    // 3. Render updated About page attributions
    app_view.update(vcx, |app, cx| {
        app.navigate_to_page(NavPage::About, cx);
    });
    vcx.refresh().expect("render updated About page");

    // 4. Open Onboarding and walk Step 0 (Base Dir), Step 1 (ALL 6 Speech Engines), Step 4 (Overlay), Step 5 (Dedicated TTS), Step 6 (Ready)
    cx.update(|app| {
        OnboardingWindow::open(Arc::clone(&state), app);
    });
    cx.run_until_parked();
    let ob_win = state.lock().onboarding_win.expect("onboarding window");
    let mut ob = gpui::VisualTestContext::from_window(ob_win, cx);
    ob.refresh().expect("render onboarding step 0");
    assert!(ob.debug_bounds("ob-base-dir-card").is_some());
    assert!(ob.debug_bounds("ob-choose-base-dir").is_some());

    // Step 1: Speech Engine must show ALL 6 engines
    let step1 = ob.debug_bounds("ob-step-1").expect("step 1 tab").center();
    ob.simulate_click(step1, Default::default());
    ob.refresh().expect("render onboarding step 1");
    for engine_sel in [
        "ob-be-WhisperCpp",
        "ob-be-OnnxLocal",
        "ob-be-Trit",
        "ob-be-Kyutai",
        "ob-be-Qwen",
        "ob-be-CloudOpenAi",
    ] {
        assert!(
            ob.debug_bounds(engine_sel).is_some(),
            "missing onboarding engine card `{engine_sel}`"
        );
    }
    // Click Qwen & Kyutai cards to ensure zero panics on every engine panel
    for pick in ["ob-be-Qwen", "ob-be-Kyutai"] {
        let pt = ob.debug_bounds(pick).unwrap().center();
        ob.simulate_click(pt, Default::default());
        ob.refresh().expect("render selected speech engine panel");
    }

    // Step 4: Overlay
    let step4 = ob.debug_bounds("ob-step-4").expect("step 4 tab").center();
    ob.simulate_click(step4, Default::default());
    ob.refresh().expect("render onboarding step 4 (Overlay)");
    assert!(ob.debug_bounds("ob-ov-comb").is_some());
    assert!(ob.debug_bounds("ob-ov-sep").is_some());

    // Step 5: Dedicated TTS step with all 5 TTS engines + interactive runtime/model setup panel
    let step5 = ob.debug_bounds("ob-step-5").expect("step 5 tab").center();
    ob.simulate_click(step5, Default::default());
    ob.refresh().expect("render onboarding step 5 (TTS)");
    assert!(ob.debug_bounds("ob-tts-toggle").is_some());
    assert!(ob.debug_bounds("ob-tts-setup-panel").is_some());
    for tts_sel in [
        "ob-tts-System",
        "ob-tts-Pocket",
        "ob-tts-Kokoro",
        "ob-tts-Piper",
        "ob-tts-Cloud",
    ] {
        assert!(
            ob.debug_bounds(tts_sel).is_some(),
            "missing onboarding TTS engine card `{tts_sel}`"
        );
    }
    // Click Kokoro, Piper, Pocket, and Cloud cards and verify runtime/model setup controls render
    for pick in ["ob-tts-Kokoro", "ob-tts-Piper", "ob-tts-Pocket"] {
        let pt = ob.debug_bounds(pick).unwrap().center();
        ob.simulate_click(pt, Default::default());
        ob.refresh().expect("render selected local TTS panel");
        assert!(
            ob.debug_bounds("ob-tts-rt-cb").is_some(),
            "missing runtime selector for `{pick}`"
        );
        assert!(
            ob.debug_bounds("ob-tts-mdl-cb").is_some(),
            "missing model selector for `{pick}`"
        );
    }
    let cloud_tts_pt = ob.debug_bounds("ob-tts-Cloud").unwrap().center();
    ob.simulate_click(cloud_tts_pt, Default::default());
    ob.refresh().expect("render Cloud TTS setup panel");
    assert!(ob.debug_bounds("ob-tts-setup-panel").is_some());

    // Step 6: Summary Ready checklist + Full Settings customization notice & redirect button
    let step6 = ob.debug_bounds("ob-step-6").expect("step 6 tab").center();
    ob.simulate_click(step6, Default::default());
    ob.refresh().expect("render onboarding step 6 (Ready)");
    assert!(ob.debug_bounds("ob-ready-settings-notice").is_some());
    assert!(ob.debug_bounds("ob-ready-open-settings").is_some());
}

#[gpui::test]
fn tts_models_and_weights_downloader_full_parity(cx: &mut TestAppContext) {
    let tmp = TempTestDir::new("tts-models-parity");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio test runtime");
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    state.lock().config.animations.enabled = false;

    // Verify curated TTS templates and expanded catalog entries exist for Pocket, Kokoro, and Piper
    {
        let s = state.lock();
        let pocket_tpls: Vec<_> = s
            .registry
            .tts_templates(st_core::TtsBackendTab::Pocket)
            .map(|m| m.id.clone())
            .collect();
        let kokoro_tpls: Vec<_> = s
            .registry
            .tts_templates(st_core::TtsBackendTab::Kokoro)
            .map(|m| m.id.clone())
            .collect();
        let piper_tpls: Vec<_> = s
            .registry
            .tts_templates(st_core::TtsBackendTab::Piper)
            .map(|m| m.id.clone())
            .collect();
        assert!(pocket_tpls.contains(&"pocket-english".to_string()));
        assert!(pocket_tpls.contains(&"pocket-english_18m_2026-10".to_string()));
        assert!(pocket_tpls.len() >= 20);
        assert!(kokoro_tpls.contains(&"kokoro-82m-onnx".to_string()));
        assert!(kokoro_tpls.contains(&"kokoro-82m-onnx-fp16".to_string()));
        assert!(kokoro_tpls.contains(&"kokoro-82m-onnx-fp32".to_string()));
        assert!(piper_tpls.contains(&"piper-en-us-lessac".to_string()));
        assert!(piper_tpls.contains(&"piper-en-amy".to_string()));
        assert!(piper_tpls.len() >= 8);
        assert_eq!(
            s.registry
                .tts_templates(st_core::TtsBackendTab::System)
                .count(),
            0
        );
    }

    let (app_view, vcx) =
        cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(Arc::clone(&state), cx));
    vcx.refresh().expect("initial render");

    // Open Settings -> TTS / S2S on Kokoro tab
    app_view.update(vcx, |app, cx| {
        app.state.lock().settings_tts_tab = st_core::TtsBackendTab::Kokoro;
        app.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
    });
    vcx.refresh().expect("render Kokoro TTS settings");

    assert!(vcx.debug_bounds("tts-models-card").is_some());
    assert!(vcx.debug_bounds("tts-hf-search").is_some());
    assert!(vcx.debug_bounds("tts-add-custom-modal").is_some());
    assert!(vcx.debug_bounds("tts-scope-filter").is_some());
    assert!(vcx.debug_bounds("tts-lang-filter").is_some());
    assert!(vcx.debug_bounds("tts-refresh-default-models").is_some());
    assert!(vcx.debug_bounds("tts-m-dl-kokoro-82m-onnx").is_some());

    let scroll_to = |vcx: &mut gpui::VisualTestContext,
                     app_view: &gpui::Entity<SpeechTranslateApp>,
                     sel: &'static str| {
        let bounds = vcx
            .debug_bounds(sel)
            .unwrap_or_else(|| panic!("missing `{sel}`"));
        app_view.update(vcx, |app, cx| {
            let vp = app.settings_scroll_handle.bounds();
            let y = app.settings_scroll_handle.offset().y + vp.origin.y - bounds.origin.y
                + gpui::px(48.0);
            app.settings_scroll_handle
                .set_offset(gpui::point(gpui::px(0.0), y.min(gpui::px(0.0))));
            cx.notify();
        });
        vcx.refresh().expect("scroll refresh");
        vcx.debug_bounds(sel)
            .unwrap_or_else(|| panic!("missing `{sel}` after scroll"))
            .center()
    };

    // Open Add Custom Model modal for Kokoro and verify Escape dismisses cleanly
    let add_btn = scroll_to(vcx, &app_view, "tts-add-custom-modal");
    vcx.simulate_click(add_btn, Default::default());
    vcx.refresh().expect("render Kokoro Add Custom Model modal");
    {
        let s = state.lock();
        assert!(s.custom_model_modal_open);
        assert_eq!(
            s.custom_model_target_tts,
            Some(st_core::TtsBackendTab::Kokoro)
        );
    }
    vcx.simulate_keystrokes("escape");
    vcx.refresh().expect("dismiss Kokoro modal");
    {
        let s = state.lock();
        assert!(!s.custom_model_modal_open);
        assert_eq!(s.custom_model_target_tts, None);
    }

    // Clicking Get opens confirmation dialog
    let get_btn = scroll_to(vcx, &app_view, "tts-m-dl-kokoro-82m-onnx");
    vcx.simulate_click(get_btn, Default::default());
    vcx.refresh().expect("render download confirmation");
    assert!(state.lock().pending_confirm.is_some());
    vcx.simulate_keystrokes("escape");
    vcx.refresh().expect("dismiss confirm");
    assert!(state.lock().pending_confirm.is_none());

    // Switch to Piper tab and verify Piper voices & All scope + Custom Modal
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        s.settings_tts_tab = st_core::TtsBackendTab::Piper;
        s.tts_model_list_scope = st_ui::state::ModelListScope::All;
        s.tts_models_table_page = 0;
        drop(s);
        cx.notify();
    });
    vcx.refresh().expect("render Piper TTS settings");
    assert!(vcx.debug_bounds("tts-models-card").is_some());
    assert!(vcx.debug_bounds("tts-m-dl-piper-en-us-lessac").is_some());
    assert!(vcx.debug_bounds("tts-m-dl-piper-zh-huayan").is_some());

    // Open Add Custom Model modal for Piper
    let add_piper = scroll_to(vcx, &app_view, "tts-add-custom-modal");
    vcx.simulate_click(add_piper, Default::default());
    vcx.refresh().expect("render Piper Add Custom Model modal");
    {
        let s = state.lock();
        assert!(s.custom_model_modal_open);
        assert_eq!(
            s.custom_model_target_tts,
            Some(st_core::TtsBackendTab::Piper)
        );
    }
    vcx.simulate_keystrokes("escape");
    vcx.refresh().expect("dismiss Piper modal");

    // Switch to Pocket TTS tab and verify full Models & Weights parity + Refresh + Custom Modal
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        s.settings_tts_tab = st_core::TtsBackendTab::Pocket;
        s.tts_model_list_scope = st_ui::state::ModelListScope::Recommended;
        s.tts_models_table_page = 0;
        drop(s);
        cx.notify();
    });
    vcx.refresh().expect("render Pocket TTS settings");
    assert!(vcx.debug_bounds("tts-models-card").is_some());
    assert!(vcx.debug_bounds("tts-refresh-default-models").is_some());
    assert!(vcx.debug_bounds("tts-m-dl-pocket-english").is_some());

    let add_pocket = scroll_to(vcx, &app_view, "tts-add-custom-modal");
    vcx.simulate_click(add_pocket, Default::default());
    vcx.refresh().expect("render Pocket Add Custom Model modal");
    {
        let s = state.lock();
        assert!(s.custom_model_modal_open);
        assert_eq!(
            s.custom_model_target_tts,
            Some(st_core::TtsBackendTab::Pocket)
        );
    }
    vcx.simulate_keystrokes("escape");
    vcx.refresh().expect("dismiss Pocket modal");

    // Verify dynamic Piper multi-speaker selector strictly follows the selected profile's model:
    // Without a Piper profile, no model is falsely bound and the speaker selector stays hidden.
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        s.settings_tts_tab = st_core::TtsBackendTab::Piper;
        s.registry.set_tts_voices(
            "piper-en-us-lessac".to_string(),
            vec!["speaker_a".to_string(), "speaker_b".to_string()],
        );
        drop(s);
        cx.notify();
    });
    vcx.refresh().expect("render Piper without profile");
    assert!(vcx.debug_bounds("tts-piper-speaker-cb").is_none());
    assert!(vcx.debug_bounds("tts-languages-card").is_some());
    assert!(vcx.debug_bounds("tts-model-lang-edit-btn").is_none());

    // After creating a Piper profile bound to piper-en-us-lessac, selected model, speaker picker,
    // per-profile languages, and voice preview transport all render cleanly.
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        let mut prof = st_core::TtsProfile::from_engine(
            "tts-piper-profile-1".into(),
            "Piper Lessac".into(),
            st_core::TtsBackendTab::Piper,
        );
        prof.model_id = "piper-en-us-lessac".into();
        s.profiles.add_tts_profile(prof);
        s.settings_selected_tts_profile_id = "tts-piper-profile-1".into();
        s.sync_active_tts_to_config();
        drop(s);
        cx.notify();
    });
    vcx.refresh()
        .expect("render dynamic multi-speaker Piper with profile");
    assert!(vcx.debug_bounds("tts-prof-selected-model").is_some());
    assert!(vcx.debug_bounds("tts-piper-speaker-cb").is_some());
    assert!(vcx.debug_bounds("piper-phon-backend-cb").is_some());
    assert!(vcx.debug_bounds("tts-piper-use-defaults").is_some());
    assert!(vcx.debug_bounds("tts-languages-card").is_some());
    assert!(vcx.debug_bounds("tts-model-lang-edit-btn").is_some());
    assert!(vcx.debug_bounds("tts-preview-transport").is_some());
    assert!(vcx.debug_bounds("tts-preview-play-pause").is_some());
    assert!(vcx.debug_bounds("tts-preview-stop").is_some());
    assert!(vcx.debug_bounds("tts-preview-seekbar").is_some());
    // Single-language Piper voice hides the dropdown and shows the read-only language pill
    assert!(vcx.debug_bounds("tts-preview-lang-cb").is_none());
    assert!(vcx.debug_bounds("tts-preview-lang-badge").is_some());

    // Community single-language Pocket model (e.g. pocket-tts-ja with Online metadata JA)
    // automatically shows the Japanese pill and switches the preview text preset to Japanese.
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        let mut ja_spec = s
            .registry
            .spec("pocket-english")
            .expect("pocket-english spec")
            .clone();
        ja_spec.id = "pocket-hf-community-pocket-tts-ja".into();
        ja_spec.display_name = "Pocket TTS · pocket-tts-ja".into();
        ja_spec.source = st_core::ModelSource::HuggingFace {
            repo_id: "community/pocket-tts-ja".into(),
            revision: "main".into(),
            files: vec!["config.yaml".into()],
        };
        ja_spec.languages = vec!["ja".into()];
        ja_spec.tags.clear();
        s.registry
            .add_custom_model(ja_spec)
            .expect("add pocket-tts-ja model");
        let mut ja_prof = st_core::TtsProfile::from_engine(
            "tts-pocket-ja".into(),
            "Pocket TTS".into(),
            st_core::TtsBackendTab::Pocket,
        );
        ja_prof.model_id = "pocket-hf-community-pocket-tts-ja".into();
        s.profiles.add_tts_profile(ja_prof);
        s.settings_tts_tab = st_core::TtsBackendTab::Pocket;
        s.settings_selected_tts_profile_id = "tts-pocket-ja".into();
        let _ = s.profiles.set_active_tts("tts-pocket-ja");
        s.sync_active_tts_to_config();
        drop(s);
        cx.notify();
    });
    vcx.refresh()
        .expect("render single-language Japanese Pocket community model");
    assert!(vcx.debug_bounds("tts-preview-lang-cb").is_none());
    assert!(vcx.debug_bounds("tts-preview-lang-badge").is_some());
    app_view.update(vcx, |app, cx| {
        assert!(
            app.s2s_test_input
                .read(cx)
                .value()
                .starts_with("こんにちは"),
            "single-language Japanese model must auto-use Japanese preset, got: {}",
            app.s2s_test_input.read(cx).value()
        );
        let mut s = app.state.lock();
        s.settings_tts_tab = st_core::TtsBackendTab::Piper;
        s.settings_selected_tts_profile_id = "tts-piper-profile-1".into();
        let _ = s.profiles.set_active_tts("tts-piper-profile-1");
        s.sync_active_tts_to_config();
        drop(s);
        cx.notify();
    });
    vcx.refresh().expect("restore Piper profile 1");

    // Per-profile manual language override on Piper profile 1 does not leak to Piper profile 2
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        let mut prof2 = st_core::TtsProfile::from_engine(
            "tts-piper-profile-2".into(),
            "Piper Thorsten".into(),
            st_core::TtsBackendTab::Piper,
        );
        prof2.model_id = "piper-de-thorsten".into();
        s.profiles.add_tts_profile(prof2);
        s.lang_cache.set_manual_model_languages(
            "tts-profile:tts-piper-profile-1",
            vec![
                st_core::LanguageEntry {
                    code: "ja".into(),
                    name: "Japanese".into(),
                },
                st_core::LanguageEntry {
                    code: "en".into(),
                    name: "English".into(),
                },
            ],
        );
        let p1 = s
            .profiles
            .tts_profiles
            .iter()
            .find(|p| p.id == "tts-piper-profile-1")
            .cloned();
        let p2 = s
            .profiles
            .tts_profiles
            .iter()
            .find(|p| p.id == "tts-piper-profile-2")
            .cloned();
        let (langs1, manual1) = st_ui::pages::settings_more::effective_languages_for_tts_profile(
            &s,
            st_core::TtsBackendTab::Piper,
            p1.as_ref(),
        );
        let (langs2, manual2) = st_ui::pages::settings_more::effective_languages_for_tts_profile(
            &s,
            st_core::TtsBackendTab::Piper,
            p2.as_ref(),
        );
        assert!(manual1);
        assert!(langs1.iter().any(|l| l.code == "ja"));
        assert!(!manual2);
        assert!(langs2.iter().any(|l| l.code == "de"));
        assert!(!langs2.iter().any(|l| l.code == "ja"));
        drop(s);
        cx.notify();
    });
    vcx.refresh()
        .expect("render Piper profile 1 with 2 languages");
    // Now that profile 1 has 2 languages (ja + en), the preview language picker appears
    assert!(vcx.debug_bounds("tts-preview-lang-cb").is_some());

    // Choosing Japanese in the Voice Preview language picker switches the preview text preset to Japanese
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        s.tts_preview_lang = "ja".into();
        s.force_tts_preview_preset_sync = true;
        drop(s);
        cx.notify();
    });
    vcx.refresh().expect("apply Japanese preview preset");
    app_view.update(vcx, |app, cx| {
        assert!(
            app.s2s_test_input
                .read(cx)
                .value()
                .starts_with("こんにちは"),
            "preview text must switch to Japanese preset, got: {}",
            app.s2s_test_input.read(cx).value()
        );
    });

    // Open per-profile TTS language picker window via Customize languages button
    let edit_langs_btn = scroll_to(vcx, &app_view, "tts-model-lang-edit-btn");
    vcx.simulate_click(edit_langs_btn, Default::default());
    vcx.run_until_parked();
    let lp_win = state
        .lock()
        .lang_picker_win
        .expect("TTS per-profile Customize languages must open LangPickerWindow");
    {
        let mut picker_cx = gpui::VisualTestContext::from_window(lp_win, vcx);
        picker_cx.refresh().expect("render TTS LangPickerWindow");
        assert!(picker_cx.debug_bounds("lang-picker-modal").is_some());
        picker_cx.simulate_keystrokes("escape");
    }
    vcx.run_until_parked();
    assert!(state.lock().lang_picker_win.is_none());

    // Multilingual Kokoro profile shows preview language picker and follows French selection
    app_view.update(vcx, |app, cx| {
        let mut s = app.state.lock();
        let kokoro_prof = st_core::TtsProfile::from_engine(
            "tts-kokoro-multi".into(),
            "Kokoro Multi".into(),
            st_core::TtsBackendTab::Kokoro,
        );
        s.profiles.add_tts_profile(kokoro_prof);
        s.settings_tts_tab = st_core::TtsBackendTab::Kokoro;
        s.settings_selected_tts_profile_id = "tts-kokoro-multi".into();
        let _ = s.profiles.set_active_tts("tts-kokoro-multi");
        s.sync_active_tts_to_config();
        s.tts_preview_lang = "fr".into();
        s.force_tts_preview_preset_sync = true;
        drop(s);
        cx.notify();
    });
    vcx.refresh()
        .expect("render multilingual Kokoro with French preview");
    assert!(vcx.debug_bounds("tts-preview-lang-cb").is_some());
    app_view.update(vcx, |app, cx| {
        assert!(
            app.s2s_test_input.read(cx).value().starts_with("Bonjour"),
            "preview text must switch to French preset, got: {}",
            app.s2s_test_input.read(cx).value()
        );
    });

    // Verify S2S Studio also renders the Voice Preview language picker & seekbar transport
    app_view.update(vcx, |app, cx| {
        app.navigate_to_page(NavPage::SpeechToSpeech, cx);
    });
    vcx.refresh().expect("render Speech-to-Speech Studio");
    assert!(vcx.debug_bounds("tts-preview-lang-cb").is_some());
    assert!(vcx.debug_bounds("tts-preview-transport").is_some());
    assert!(vcx.debug_bounds("tts-preview-play-pause").is_some());
    assert!(vcx.debug_bounds("tts-preview-stop").is_some());
    assert!(vcx.debug_bounds("tts-preview-seekbar").is_some());

    // Return to Settings -> TTS / S2S and verify System & Cloud tabs hide Models & Weights
    // while still showing the Languages table and Voice Preview transport (and Cloud shows lang picker).
    app_view.update(vcx, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
    });
    for tab in [
        st_core::TtsBackendTab::System,
        st_core::TtsBackendTab::Cloud,
    ] {
        app_view.update(vcx, |app, cx| {
            app.state.lock().settings_tts_tab = tab;
            cx.notify();
        });
        vcx.refresh().expect("render non-local TTS tab");
        assert!(vcx.debug_bounds("tts-models-card").is_none());
        assert!(vcx.debug_bounds("tts-languages-card").is_some());
        assert!(vcx.debug_bounds("tts-preview-transport").is_some());
        if tab == st_core::TtsBackendTab::Cloud {
            assert!(vcx.debug_bounds("tts-preview-lang-cb").is_some());
        }
    }
}

#[gpui::test]
fn sortable_table_columns_and_clickable_multi_language_modal(cx: &mut TestAppContext) {
    let tmp = TempTestDir::new("table-sort-langs-modal");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    state.lock().config.animations.enabled = false;
    let state_for_app = Arc::clone(&state);
    let (app_view, vcx) =
        cx.add_window_view(|_win, cx| SpeechTranslateApp::new_headless(state_for_app, cx));

    let scroll_to = |vcx: &mut gpui::VisualTestContext,
                     app_view: &gpui::Entity<SpeechTranslateApp>,
                     sel: &'static str| {
        let bounds = vcx
            .debug_bounds(sel)
            .unwrap_or_else(|| panic!("missing `{sel}`"));
        app_view.update(vcx, |app, cx| {
            let vp = app.settings_scroll_handle.bounds();
            let y = app.settings_scroll_handle.offset().y + vp.origin.y - bounds.origin.y
                + gpui::px(48.0);
            app.settings_scroll_handle
                .set_offset(gpui::point(gpui::px(0.0), y.min(gpui::px(0.0))));
            cx.notify();
        });
        vcx.refresh().expect("scroll refresh");
        vcx.debug_bounds(sel)
            .unwrap_or_else(|| panic!("missing `{sel}` after scroll"))
            .center()
    };

    // Use the complete catalog so the fixture is independent of hardware.
    state.lock().model_list_scope = st_ui::state::ModelListScope::All;
    // 1. STT / ASR Models table: sort cycling + clickable multi-language cell modal
    app_view.update(vcx, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::SpeechAsr, cx);
    });
    vcx.refresh().expect("render STT settings");

    let sort_model_hdr = scroll_to(vcx, &app_view, "sort-models-1");
    vcx.simulate_click(sort_model_hdr, Default::default());
    vcx.refresh().expect("sort STT models asc");
    assert_eq!(
        state.lock().table_sorts.get("models").copied(),
        Some((1, true))
    );

    vcx.simulate_click(sort_model_hdr, Default::default());
    vcx.refresh().expect("sort STT models desc");
    assert_eq!(
        state.lock().table_sorts.get("models").copied(),
        Some((1, false))
    );

    vcx.simulate_click(sort_model_hdr, Default::default());
    vcx.refresh().expect("clear STT models sort");
    assert_eq!(state.lock().table_sorts.get("models").copied(), None);

    // Click multilingual Whisper cell to open ModelLanguagesModal
    let whisper_lang_cell = scroll_to(vcx, &app_view, "m-lang-whisper-tiny-q5_1");
    vcx.simulate_click(whisper_lang_cell, Default::default());
    vcx.refresh()
        .expect("render model languages modal for Whisper");
    {
        let s = state.lock();
        let modal = s
            .model_langs_modal
            .as_ref()
            .expect("multilingual STT model must open ModelLanguagesModal");
        assert!(
            modal.languages.len() > 50,
            "expected Whisper languages list, got {}",
            modal.languages.len()
        );
    }
    assert!(vcx.debug_bounds("model-langs-modal").is_some());
    let close_btn = vcx
        .debug_bounds("model-langs-modal-close")
        .expect("modal close button")
        .center();
    vcx.simulate_click(close_btn, Default::default());
    vcx.refresh().expect("close model languages modal");
    assert!(state.lock().model_langs_modal.is_none());

    app_view.update(vcx, |app, cx| {
        app.state.lock().model_list_scope = st_ui::state::ModelListScope::Recommended;
        cx.notify();
    });
    vcx.refresh().unwrap();
    // Optional helpers explain the benefit before download and cannot replace the ASR model.
    assert!(vcx.debug_bounds("model-file-note-silero-vad-v5").is_none());
    for tab in [AsrBackendTab::WhisperCpp, AsrBackendTab::OnnxLocal] {
        app_view.update(vcx, |app, cx| {
            app.model_search_input
                .update(cx, |input, cx| input.set_value("helper", cx));
            {
                let mut s = app.state.lock();
                s.settings_asr_tab = tab;
                s.model_list_scope = st_ui::state::ModelListScope::All;
            }
            cx.notify();
        });
        vcx.refresh().unwrap();
        for id in [
            "model-file-note-silero-vad-v5",
            "model-file-note-wav2vec2-align-en",
            "model-file-note-mms-align-multilingual",
            "model-file-note-pyannote-diarize-v3",
        ] {
            assert!(vcx.debug_bounds(id).is_some(), "{tab:?} {id}");
        }
        let languages = scroll_to(vcx, &app_view, "m-lang-mms-align-multilingual");
        vcx.simulate_click(languages, Default::default());
        vcx.refresh().unwrap();
        {
            let s = state.lock();
            let modal = s.model_langs_modal.as_ref().unwrap();
            for code in ["ja", "nl", "de", "fr", "es", "ru"] {
                assert!(modal.languages.iter().any(|l| l.code == code));
            }
        }
        vcx.simulate_keystrokes("escape");
        vcx.refresh().unwrap();
        let get = scroll_to(vcx, &app_view, "m-dl-silero-vad-v5");
        vcx.simulate_click(get, Default::default());
        vcx.refresh().unwrap();
        {
            let s = state.lock();
            let prompt = &s.pending_confirm.as_ref().unwrap().body;
            assert!(
                prompt.contains("background noise") && prompt.contains("Optional speech helpers")
            );
        }
        vcx.simulate_keystrokes("escape");
    }

    // 2. TTS / S2S Models table (Kokoro): sort cycling + clickable multi-language cell modal
    app_view.update(vcx, |app, cx| {
        app.state.lock().settings_tts_tab = st_core::TtsBackendTab::Kokoro;
        app.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
    });
    vcx.refresh().expect("render TTS Kokoro settings");

    let tts_sort_hdr = scroll_to(vcx, &app_view, "sort-tts-models-4");
    vcx.simulate_click(tts_sort_hdr, Default::default());
    vcx.refresh().expect("sort TTS models by size asc");
    assert_eq!(
        state.lock().table_sorts.get("tts-models").copied(),
        Some((4, true))
    );
    vcx.simulate_click(tts_sort_hdr, Default::default());
    vcx.simulate_click(tts_sort_hdr, Default::default());
    vcx.refresh().expect("clear TTS models sort");
    assert_eq!(state.lock().table_sorts.get("tts-models").copied(), None);

    let kokoro_lang_cell = scroll_to(vcx, &app_view, "tts-m-lang-kokoro-82m-onnx");
    vcx.simulate_click(kokoro_lang_cell, Default::default());
    vcx.refresh()
        .expect("render model languages modal for Kokoro");
    {
        let s = state.lock();
        let modal = s
            .model_langs_modal
            .as_ref()
            .expect("multilingual Kokoro model must open ModelLanguagesModal");
        assert!(modal.languages.len() >= 5);
    }
    assert!(vcx.debug_bounds("model-langs-modal").is_some());
    vcx.simulate_keystrokes("escape");
    vcx.refresh().expect("dismiss modal on Escape");
    assert!(state.lock().model_langs_modal.is_none());

    // 3. Translation -> Web Translators table: sort by Languages + clickable language count modal
    app_view.update(vcx, |app, cx| {
        app.state.lock().settings_tl_tab = st_core::TranslatorTab::WebTranslators;
        app.navigate_to_settings_section(SettingsSection::Translation, cx);
    });
    vcx.refresh().expect("render Web Translators settings");

    let web_sort_hdr = scroll_to(vcx, &app_view, "sort-translators-2");
    vcx.simulate_click(web_sort_hdr, Default::default());
    vcx.refresh()
        .expect("sort Web Translators by language count");
    assert_eq!(
        state.lock().table_sorts.get("translators").copied(),
        Some((2, true))
    );
    vcx.simulate_click(web_sort_hdr, Default::default());
    vcx.simulate_click(web_sort_hdr, Default::default());
    vcx.refresh().expect("reset Web Translators sort");

    let google_lang_cell = scroll_to(vcx, &app_view, "web-lang-google");
    vcx.simulate_click(google_lang_cell, Default::default());
    vcx.refresh()
        .expect("render model languages modal for Google");
    assert!(state.lock().model_langs_modal.is_some());
    assert!(vcx.debug_bounds("model-langs-modal").is_some());
    vcx.simulate_keystrokes("escape");
    vcx.refresh().expect("dismiss Google languages modal");
    assert!(state.lock().model_langs_modal.is_none());
}

#[gpui::test]
fn status_console_switches_buffers_and_collapses_across_pages(cx: &mut TestAppContext) {
    let tmp = TempTestDir::new("status-console");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    {
        let mut s = state.lock();
        s.config.animations.enabled = false;
        s.config.status_bar.auto_show_setup_log = false;
        s.config.status_bar.custom_format = "{gpu} ".repeat(40);
        s.logs.clear();
        s.push_log("INFO", "test", "first app entry");
        s.push_runtime_log("Starting install");
    }
    let shared = state.clone();
    let (view, vcx) = cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(shared, cx));
    let click = |vcx: &mut gpui::VisualTestContext, selector: &'static str| {
        let bounds = vcx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"));
        vcx.simulate_click(bounds.center(), Default::default());
        vcx.refresh().unwrap();
    };
    let clipboard = |vcx: &mut gpui::VisualTestContext| {
        vcx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
            .unwrap()
    };
    view.update(vcx, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::SpeechAsr, cx)
    });
    vcx.refresh().unwrap();
    assert!(vcx.debug_bounds("log-console").is_none());
    click(vcx, "status-logs-toggle");
    let panel = vcx.debug_bounds("log-console").unwrap();
    assert!(panel.bottom() <= vcx.debug_bounds("status-logs-toggle").unwrap().top());
    assert!(vcx.debug_bounds("console-level").is_some());
    click(vcx, "console-line-0");
    assert!(clipboard(vcx).contains("first app entry"));
    click(vcx, "console-setup");
    assert!(vcx.debug_bounds("console-level").is_none());
    click(vcx, "console-auto");
    assert!(!state.lock().runtime_log_autoscroll);
    assert!(state.lock().log_auto_scroll);
    state.lock().push_runtime_log("Installed test pack");
    vcx.refresh().unwrap();
    click(vcx, "console-copy");
    let text = clipboard(vcx);
    assert!(text.contains("Starting install") && text.contains("Installed test pack"));
    assert!(!text.contains("first app entry"));
    click(vcx, "console-clear");
    assert!(state.lock().runtime_logs.is_empty());
    assert!(!state.lock().logs.is_empty());
    click(vcx, "status-logs-toggle");
    assert!(vcx.debug_bounds("log-console").is_none());
    state.lock().config.theme = ThemeMode::Light;
    view.update(vcx, |app, cx| app.navigate_to_page(NavPage::Log, cx));
    vcx.refresh().unwrap();
    click(vcx, "status-logs-toggle");
    assert!(vcx.debug_bounds("console-level").is_none());
    click(vcx, "console-app");
    assert!(vcx.debug_bounds("console-level").is_some());
    vcx.simulate_keystrokes("escape");
    vcx.refresh().unwrap();
    assert!(vcx.debug_bounds("log-console").is_none());
    click(vcx, "status-logs-toggle");
    click(vcx, "console-collapse");
    assert!(vcx.debug_bounds("log-console").is_none());
    click(vcx, "status-logs-toggle");
    vcx.simulate_click(
        gpui::point(gpui::px(40.), gpui::px(60.)),
        Default::default(),
    );
    vcx.refresh().unwrap();
    assert!(vcx.debug_bounds("log-console").is_none());
    // Starting an install should draw attention to Setup without obscuring the active page.
    {
        let mut s = state.lock();
        s.runtime_installs.insert(
            "test".into(),
            st_models::RuntimeInstallProgress {
                pack_id: "test".into(),
                filename: "fixture".into(),
                phase: st_models::RuntimeInstallPhase::Preparing,
                processed_bytes: 0,
                total_bytes: None,
                speed_bps: 0,
                elapsed_secs: 0,
                eta_secs: None,
            },
        );
        for i in 0..125 {
            s.push_runtime_log(format!("Setup line {i}"));
        }
    }
    vcx.refresh().unwrap();
    assert!(vcx.debug_bounds("log-console").is_none());
    click(vcx, "status-logs-toggle");
    assert!(vcx.debug_bounds("console-level").is_none());
    click(vcx, "console-auto");
    let rows = vcx.debug_bounds("console-rows").unwrap();
    let progress = vcx.debug_bounds("console-setup-progress-0").unwrap();
    assert!(progress.size.height > gpui::px(0.) && progress.bottom() <= rows.top());
    assert!(rows.contains(&vcx.debug_bounds("console-line-119").unwrap().center()));
    click(vcx, "console-app");
    assert!(vcx.debug_bounds("console-setup-progress-0").is_none());
    click(vcx, "console-setup");
    assert!(vcx.debug_bounds("console-setup-progress-0").is_some());
    click(vcx, "console-wrap");
    assert!(!state.lock().log_wrap_text);
    click(vcx, "console-wrap");
    view.update(vcx, |app, cx| {
        app.state.lock().config.status_bar.show_status_bar = false;
        cx.notify();
    });
    vcx.refresh().unwrap();
    assert!(vcx.debug_bounds("log-console").is_none());
    assert!(vcx.debug_bounds("status-logs-toggle").is_none());
    click(vcx, "log-page-setup");
    assert!(vcx.debug_bounds("log-page-level").is_none());
    assert!(vcx.debug_bounds("log-page-setup-progress-0").is_some());
    state.lock().runtime_installs.clear();
    view.update(vcx, |_, cx| cx.notify());
    vcx.refresh().unwrap();
    assert!(vcx.debug_bounds("log-page-setup-progress-0").is_none());
}

#[gpui::test]
fn setup_console_follows_overlapping_jobs_and_respects_manual_control(cx: &mut TestAppContext) {
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;

    let tmp = TempTestDir::new("setup-console");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(tmp.0.clone()));
    assert!(state.lock().config.status_bar.auto_show_setup_log);
    state.lock().config.animations.enabled = false;
    let (view, vcx) =
        cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
    let refresh = |vcx: &mut gpui::VisualTestContext| {
        view.update(vcx, |_, cx| cx.notify());
        vcx.refresh().unwrap();
    };
    let advance = |vcx: &mut gpui::VisualTestContext| {
        vcx.run_until_parked();
        vcx.executor().advance_clock(Duration::from_secs(3));
        vcx.run_until_parked();
        refresh(vcx);
    };
    let click = |vcx: &mut gpui::VisualTestContext, selector: &'static str| {
        let bounds = vcx.debug_bounds(selector).unwrap();
        vcx.simulate_click(bounds.center(), Default::default());
        vcx.refresh().unwrap();
    };
    refresh(vcx);
    assert!(vcx.debug_bounds("log-console").is_none());
    {
        let mut s = state.lock();
        s.download_cancels
            .insert("model".into(), CancellationToken::new());
        s.push_runtime_log("Downloading model");
    }
    refresh(vcx);
    assert!(vcx.debug_bounds("log-console").is_some());
    assert!(vcx.debug_bounds("console-level").is_none());
    assert!(vcx.debug_bounds("console-setup-progress-0").is_some());
    {
        let mut s = state.lock();
        s.active_downloads.insert(
            "model".into(),
            st_models::DownloadProgress {
                model_id: "model".into(),
                filename: "weights".into(),
                downloaded_bytes: 256,
                total_bytes: None,
                file_index: 1,
                total_files: 2,
            },
        );
        s.runtime_installs.insert(
            "pack".into(),
            st_models::RuntimeInstallProgress {
                pack_id: "pack".into(),
                filename: "runtime.zip".into(),
                phase: st_models::RuntimeInstallPhase::Downloading,
                processed_bytes: 256,
                total_bytes: Some(1024),
                speed_bps: 128,
                elapsed_secs: 2,
                eta_secs: Some(6),
            },
        );
        s.runtime_cancels
            .insert("pack".into(), CancellationToken::new());
    }
    refresh(vcx);
    let first = vcx.debug_bounds("console-setup-progress-0").unwrap();
    let second = vcx.debug_bounds("console-setup-progress-1").unwrap();
    assert!(first.bottom() < second.top());
    assert!(second.bottom() <= vcx.debug_bounds("console-rows").unwrap().top());
    assert!(vcx.debug_bounds("console-setup-progress-2").is_none());
    {
        let mut s = state.lock();
        s.active_downloads.clear();
        s.download_cancels.clear();
        s.push_runtime_log("Downloaded model");
    }
    refresh(vcx);
    advance(vcx);
    assert!(vcx.debug_bounds("log-console").is_some());
    assert!(vcx.debug_bounds("console-setup-progress-1").is_none());
    {
        let mut s = state.lock();
        s.runtime_installs.clear();
        s.runtime_cancels.clear();
    }
    refresh(vcx);
    assert!(vcx.debug_bounds("console-setup-progress-0").is_none());
    assert!(vcx.debug_bounds("log-console").is_some());
    advance(vcx);
    assert!(vcx.debug_bounds("log-console").is_none());

    state
        .lock()
        .download_cancels
        .insert("second".into(), CancellationToken::new());
    refresh(vcx);
    click(vcx, "console-collapse");
    state.lock().push_runtime_log("second file");
    refresh(vcx);
    assert!(vcx.debug_bounds("log-console").is_none());
    state.lock().download_cancels.clear();
    state.lock().push_runtime_log("Cancelled download");
    refresh(vcx);
    assert!(vcx.debug_bounds("log-console").is_none());

    // A quick setup action can finish between two frames.
    state.lock().push_runtime_log("Verified ready");
    refresh(vcx);
    click(vcx, "console-app");
    advance(vcx);
    assert!(vcx.debug_bounds("console-level").is_some());
    click(vcx, "console-collapse");
    state.lock().config.status_bar.auto_show_setup_log = false;
    state.lock().push_runtime_log("Selected another pack");
    refresh(vcx);
    assert!(vcx.debug_bounds("log-console").is_none());
}
