use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, InfoSeverity, SettingsSection, UiEvent};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{
    AsrBackendTab, AsrEngineProfile, AudioCaptureMode, ComputeDevice, ModelInferenceParams,
    OverlayMode, ThemeMode, TtsBackendTab, TtsProfile, VoicePreprocessingConfig,
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

struct ReleaseEntry {
    version: &'static str,
    title: &'static str,
    is_latest: bool,
    bullets: Vec<&'static str>,
}

// The release workflow reads the same [V<version> <title>] sections.
static CHANGELOG_RELEASES: std::sync::LazyLock<Vec<ReleaseEntry>> =
    std::sync::LazyLock::new(|| {
        let mut entries: Vec<ReleaseEntry> = Vec::new();
        for line in include_str!("../../../assets/changelog.txt")
            .lines()
            .map(str::trim)
        {
            if let Some(heading) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let (version, title) = heading.split_once(' ').unwrap_or((heading, "Release"));
                entries.push(ReleaseEntry {
                    version,
                    title: title.trim(),
                    is_latest: entries.is_empty(),
                    bullets: Vec::new(),
                });
            } else if let Some(text) = line.strip_prefix("- ")
                && let Some(entry) = entries.last_mut()
            {
                entry.bullets.push(text);
            }
        }
        entries
    });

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
                    crate::platform::guard_window_input(window, cx);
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
        for rel in CHANGELOG_RELEASES.iter() {
            let mut bullet_list = div().flex().flex_col().gap(px(5.0));
            for b in &rel.bullets {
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
                                .bg(if rel.is_latest {
                                    t.accent
                                } else {
                                    t.text_muted
                                }),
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
                                    .bg(if rel.is_latest {
                                        t.accent
                                    } else {
                                        t.border_control
                                    }),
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
                            .border_color(if rel.is_latest {
                                t.accent
                            } else {
                                t.border_subtle
                            })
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
                                    .when(
                                        rel.version.trim_start_matches(['v', 'V'])
                                            == crate::VERSION,
                                        |d| d.child(badge(t.success_bg, t.success, "Installed")),
                                    ),
                            )
                            .child(bullet_list),
                    ),
            );
        }

        div()
            .id("chg-root")
            .size_full().font_family(crate::fluent::interface_font(_cx))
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

/// Single-instance interactive Setup & Onboarding wizard allowing runtime install,
/// model download, audio/language selection, hotkey opt-in, and overlay/TTS setup in-place.
pub struct OnboardingWindow {
    state: Arc<Mutex<AppState>>,
    step: usize,
    scroll_handle: ScrollHandle,
    backend: AsrBackendTab,
    selected_runtime_id: String,
    selected_model_id: String,
    pending_runtime_pick: Arc<Mutex<Option<String>>>,
    pending_model_pick: Arc<Mutex<Option<String>>>,
    cloud_url_input: Entity<FluentTextInput>,
    cloud_key_input: Entity<FluentTextInput>,
    cloud_model_input: Entity<FluentTextInput>,
    tts_engine: TtsBackendTab,
}

const ONBOARD_STEPS: &[&str] = &[
    "Welcome",
    "Speech Engine",
    "Audio & Language",
    "Hotkeys",
    "Overlay & TTS",
    "Ready",
];

fn ob_fmt_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else if bytes > 0 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        "0 B".into()
    }
}

fn ob_backend_for_model(spec: &st_core::ModelSpec, tab: AsrBackendTab) -> bool {
    if spec.kind != st_core::ModelKind::Asr {
        return false;
    }
    match tab {
        AsrBackendTab::WhisperCpp => spec.runtime == st_core::ModelRuntime::WhisperCpp,
        AsrBackendTab::OnnxLocal => spec.runtime.is_onnx_asr(),
        AsrBackendTab::Trit | AsrBackendTab::Kyutai | AsrBackendTab::Qwen => {
            matches!(spec.runtime, st_core::ModelRuntime::RustAsr(e) if tab.engine().is_some_and(|t| t.family() == e.family()))
        }
        AsrBackendTab::CloudOpenAi => false,
    }
}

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
        let bounds = Bounds::centered(None, size(px(880.0), px(650.0)), cx);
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
                let (is_dark, mica, init_backend, init_rt, init_model, init_tts) = {
                    let s = st.lock();
                    let active = s.profiles.active_asr();
                    let backend = active
                        .map(|p| p.backend)
                        .unwrap_or(AsrBackendTab::WhisperCpp);
                    let rt_opts = s.asr_profile_runtime_options(backend);
                    let init_rt = active
                        .map(|p| p.runtime_pack_id.clone())
                        .filter(|id| !id.trim().is_empty())
                        .or_else(|| {
                            rt_opts
                                .iter()
                                .find(|(_, _, _, ok)| *ok)
                                .or_else(|| rt_opts.first())
                                .map(|(id, _, _, _)| id.clone())
                        })
                        .unwrap_or_default();
                    let init_model = active
                        .map(|p| p.model_id.clone())
                        .filter(|id| !id.is_empty())
                        .unwrap_or_else(|| backend.default_model().into());
                    let init_tts = s
                        .profiles
                        .active_tts()
                        .map(|p| p.engine)
                        .unwrap_or(TtsBackendTab::System);
                    (
                        FluentTheme::from_mode(s.config.theme).is_dark,
                        s.config.enable_mica_backdrop,
                        backend,
                        init_rt,
                        init_model,
                        init_tts,
                    )
                };
                apply_fluent_window_backdrop(window, is_dark, mica);
                cx.new(|cx| {
                    crate::platform::guard_window_input(window, cx);
                    let st_drop = Arc::clone(&st);
                    cx.on_release(move |_, _| {
                        st_drop.lock().onboarding_win = None;
                    })
                    .detach();
                    let cloud_url_input = cx.new(|cx| {
                        FluentTextInput::new(
                            "https://api.groq.com/openai/v1",
                            "https://api.openai.com/v1",
                            false,
                            cx,
                        )
                    });
                    let cloud_key_input = cx.new(|cx| {
                        FluentTextInput::new("", "API Key (optional for local)", true, cx)
                    });
                    let cloud_model_input = cx.new(|cx| {
                        FluentTextInput::new(
                            "whisper-large-v3-turbo",
                            "Remote model name",
                            false,
                            cx,
                        )
                    });
                    OnboardingWindow {
                        state: st,
                        step: 0,
                        scroll_handle: ScrollHandle::new(),
                        backend: init_backend,
                        selected_runtime_id: init_rt,
                        selected_model_id: init_model,
                        pending_runtime_pick: Arc::new(Mutex::new(None)),
                        pending_model_pick: Arc::new(Mutex::new(None)),
                        cloud_url_input,
                        cloud_key_input,
                        cloud_model_input,
                        tts_engine: init_tts,
                    }
                })
            },
        )
        .detach();
    }

    fn sync_backend_defaults(&mut self, backend: AsrBackendTab) {
        self.backend = backend;
        let s = self.state.lock();
        let rt_opts = s.asr_profile_runtime_options(backend);
        self.selected_runtime_id = rt_opts
            .iter()
            .find(|(_, _, _, ok)| *ok)
            .or_else(|| rt_opts.first())
            .map(|(id, _, _, _)| id.clone())
            .unwrap_or_default();
        let def_model = backend.default_model();
        let matching: Vec<_> = s
            .registry
            .list(Some(st_core::ModelKind::Asr))
            .into_iter()
            .filter(|m| ob_backend_for_model(&m.spec, backend))
            .collect();
        self.selected_model_id = matching
            .iter()
            .find(|m| m.state.is_ready())
            .or_else(|| matching.iter().find(|m| m.spec.id == def_model))
            .or_else(|| matching.first())
            .map(|m| m.spec.id.clone())
            .unwrap_or_else(|| def_model.into());
    }

    fn save_local_asr_profile(&self) {
        let mut s = self.state.lock();
        let rt_opts = s.asr_profile_runtime_options(self.backend);
        let device = rt_opts
            .iter()
            .find(|(id, _, _, _)| id == &self.selected_runtime_id)
            .map(|(_, _, d, _)| d.clone())
            .unwrap_or(ComputeDevice::Cpu);
        let mut params = ModelInferenceParams {
            device,
            ..Default::default()
        };
        if self.backend == AsrBackendTab::OnnxLocal
            && let Some(&prov) = st_models::sherpa::Provider::available()
                .iter()
                .find(|pr| pr.pack().as_str() == self.selected_runtime_id)
        {
            prov.select(&mut params);
        }
        let model_name = s
            .registry
            .spec(&self.selected_model_id)
            .map(|sp| sp.display_name.clone())
            .unwrap_or_else(|| self.selected_model_id.clone());
        let existing_id = s
            .profiles
            .asr_profiles
            .iter()
            .find(|p| p.backend == self.backend)
            .map(|p| p.id.clone());
        if let Some(pid) = existing_id {
            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|p| p.id == pid) {
                p.model_id = self.selected_model_id.clone();
                p.runtime_pack_id = self.selected_runtime_id.clone();
                p.params = params;
            }
            let _ = s.profiles.set_active_asr(&pid);
            s.settings_selected_asr_profile_id = pid;
        } else {
            let pid = format!("asr-onboard-{}", self.backend.short_tag().to_lowercase());
            s.profiles.add_asr_profile(AsrEngineProfile {
                id: pid.clone(),
                name: model_name,
                backend: self.backend,
                model_id: self.selected_model_id.clone(),
                base_url: String::new(),
                api_key: String::new(),
                remote_model: String::new(),
                params,
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: vec!["base-filter".into()],
                verified: false,
                runtime_pack_id: self.selected_runtime_id.clone(),
            });
            let _ = s.profiles.set_active_asr(&pid);
            s.settings_selected_asr_profile_id = pid;
        }
        s.ensure_source_language();
        s.save_all();
        s.notify_ui();
    }

    fn save_cloud_asr_profile(&self, cx: &App) {
        let url = self.cloud_url_input.read(cx).value().trim().to_string();
        let key = self.cloud_key_input.read(cx).value().trim().to_string();
        let remote_model = self.cloud_model_input.read(cx).value().trim().to_string();
        if url.is_empty() || remote_model.is_empty() {
            let mut s = self.state.lock();
            s.set_notice(
                InfoSeverity::Warning,
                "Enter both a Base URL and a Remote Model name.",
            );
            return;
        }
        let mut s = self.state.lock();
        let pid = "asr-onboard-cloud".to_string();
        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|p| p.id == pid) {
            p.base_url = url;
            p.api_key = key;
            p.remote_model = remote_model.clone();
            p.name = format!("Cloud · {remote_model}");
            p.verified = true;
            p.runtime_pack_id = "cloud-api".into();
        } else {
            s.profiles.add_asr_profile(AsrEngineProfile {
                id: pid.clone(),
                name: format!("Cloud · {remote_model}"),
                backend: AsrBackendTab::CloudOpenAi,
                model_id: AsrBackendTab::CloudOpenAi.default_model().into(),
                base_url: url,
                api_key: key,
                remote_model,
                params: ModelInferenceParams::default(),
                enable_vad: true,
                enable_forced_alignment: false,
                enable_diarization: false,
                preprocessing: VoicePreprocessingConfig::default(),
                hallucination_pack_ids: vec!["base-filter".into()],
                verified: true,
                runtime_pack_id: "cloud-api".into(),
            });
        }
        let _ = s.profiles.set_active_asr(&pid);
        s.settings_selected_asr_profile_id = pid;
        s.ensure_source_language();
        s.save_all();
        s.set_notice(
            InfoSeverity::Success,
            "Cloud ASR profile saved and set active.",
        );
        s.notify_ui();
    }
}

impl Render for OnboardingWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(rt_id) = self.pending_runtime_pick.lock().take() {
            self.selected_runtime_id = rt_id;
        }
        if let Some(mdl_id) = self.pending_model_pick.lock().take() {
            self.selected_model_id = mdl_id;
        }
        let (
            theme_mode,
            mica,
            whisper_ready,
            onnx_ready,
            trit_ready,
            kyutai_ready,
            rt_options,
            sel_pack_info,
            sel_pack_prog,
            model_entries,
            sel_model_entry,
            sel_model_prog,
            ready_asrs,
            active_asr_label,
            mic_lbl,
            mic_opts,
            spk_lbl,
            spk_opts,
            enable_tl,
            active_tl_lbl,
            tl_entries,
            src_lbl,
            src_opts,
            tgt_lbl,
            tgt_opts,
            warm_enabled,
            shortcuts_enabled,
            hk_entries,
            ov_mode,
            s2s_enabled,
            out_dev_lbl,
            out_dev_opts,
            runtimes_dir,
            rt_dir_path,
        ) = {
            let s = self.state.lock();
            let (ml, mo) = s.audio_device_dropdown(AudioCaptureMode::Microphone);
            let (sl, so) = s.audio_device_dropdown(AudioCaptureMode::SystemLoopback);
            let rt_opts = s.asr_profile_runtime_options(self.backend);
            let pack_info = s
                .runtime_packs
                .iter()
                .find(|p| p.id == self.selected_runtime_id)
                .cloned();
            let pack_prog = s.runtime_installs.get(&self.selected_runtime_id).cloned();
            let mut models: Vec<_> = s
                .registry
                .list(Some(st_core::ModelKind::Asr))
                .into_iter()
                .filter(|m| ob_backend_for_model(&m.spec, self.backend))
                .collect();
            models.sort_by_key(|m| {
                (
                    if m.state.is_ready() { 0 } else { 1 },
                    if m.spec.tags.iter().any(|t| t == "recommended") {
                        0
                    } else {
                        1
                    },
                )
            });
            let sel_m = models
                .iter()
                .find(|m| m.spec.id == self.selected_model_id)
                .cloned()
                .or_else(|| models.first().cloned());
            let sel_m_prog = sel_m
                .as_ref()
                .and_then(|m| s.active_downloads.get(&m.spec.id).cloned());
            let src_langs = s.source_languages_for_active_asr();
            let tgt_langs = s.target_languages_for_active_translator();
            let cur_src = s.config.source_language.clone();
            let cur_tgt = s.config.target_language.clone();
            let so_langs = src_langs
                .iter()
                .map(|l| {
                    DropdownOption::simple(l.code.clone(), l.display_label(), l.code == cur_src)
                })
                .collect::<Vec<_>>();
            let to_langs = tgt_langs
                .iter()
                .map(|l| {
                    DropdownOption::simple(l.code.clone(), l.display_label(), l.code == cur_tgt)
                })
                .collect::<Vec<_>>();
            let mut out_opts = vec![DropdownOption::with_icon(
                "__default__",
                "System Default Playback Device",
                "speaker",
                s.config.s2s.output_device.is_none(),
            )];
            for d in s
                .audio_devices
                .iter()
                .filter(|d| d.kind == st_audio::AudioDeviceKind::Output)
            {
                out_opts.push(DropdownOption::with_icon(
                    d.name.clone(),
                    d.name.clone(),
                    "speaker",
                    s.config.s2s.output_device.as_deref() == Some(d.name.as_str()),
                ));
            }
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.whisper_runtime_ready(),
                s.runtime_packs
                    .iter()
                    .any(|p| p.backend == "sherpa" && p.ready),
                s.rust_runtimes.contains_key(&st_core::RustEngine::Trit),
                s.rust_runtimes.contains_key(&st_core::RustEngine::Kyutai),
                rt_opts,
                pack_info,
                pack_prog,
                models,
                sel_m,
                sel_m_prog,
                s.ready_asr_profiles().len(),
                s.profiles
                    .active_asr()
                    .map(|p| p.dropdown_label())
                    .unwrap_or_else(|| "None configured yet".into()),
                ml,
                mo,
                sl,
                so,
                s.config.enable_translate,
                s.active_translator_display(),
                s.translator_combobox_entries(),
                s.language_display(&cur_src),
                so_langs,
                s.language_display(&cur_tgt),
                to_langs,
                s.config.enable_model_warming,
                s.config.shortcuts.enabled,
                s.config.shortcuts.entries.clone(),
                s.config.overlay_mode,
                s.config.s2s.enabled,
                s.config
                    .s2s
                    .output_device
                    .clone()
                    .unwrap_or_else(|| "System Default Playback Device".into()),
                out_opts,
                s.paths.runtimes_dir.display().to_string(),
                s.paths.runtimes_dir.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        let cur = self.step;
        let feature_card = |icon: &'static str, title: &'static str, desc: &'static str| {
            div()
                .flex_1()
                .min_w(px(280.0))
                .p(px(13.0))
                .rounded(px(8.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_icon(icon, 15.0, t.accent))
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
                        .line_height(px(16.5))
                        .text_color(t.text_secondary)
                        .child(desc),
                )
        };

        // Step indicator strip
        let mut step_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .flex_wrap();
        for (idx, lbl) in ONBOARD_STEPS.iter().enumerate() {
            let active = idx == cur;
            let done = idx < cur;
            step_bar = step_bar.child(
                div()
                    .id(SharedString::from(format!("ob-step-{idx}")))
                    .debug_selector(move || format!("ob-step-{idx}"))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(move |d| d.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.step = idx;
                        this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(20.0))
                            .h(px(20.0))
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
                            .text_size(px(10.5))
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
                            .text_color(if active { t.text_primary } else { t.text_muted })
                            .whitespace_nowrap()
                            .child(*lbl),
                    ),
            );
        }

        let body: Div = match cur {
            // Step 0: Welcome
            0 => div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(12.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(260.0))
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
                                        .child("Set up your speech engine, audio devices, optional hotkeys, and overlays right here — no redirects required."),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    fluent_btn(t, t.is_dark)
                                        .id("ob-theme-dark")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.theme = ThemeMode::Dark;
                                            s.save_all();
                                            s.notify_ui();
                                            cx.notify();
                                        }))
                                        .child("Dark"),
                                )
                                .child(
                                    fluent_btn(t, !t.is_dark)
                                        .id("ob-theme-light")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.theme = ThemeMode::Light;
                                            s.save_all();
                                            s.notify_ui();
                                            cx.notify();
                                        }))
                                        .child("Light"),
                                ),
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
                            "Capture microphone input, system audio loopback, or both with persistent model warming to cut startup delay.",
                        ))
                        .child(feature_card(
                            "overlay",
                            "Floating Subtitle Overlays",
                            "Use a single Combined window or Separate Source/Translated windows with borderless caption styles and click-through.",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(feature_card(
                            "library",
                            "Media Hub & Subtitle Editor",
                            "Drop files for batch transcription or translation, lock edited cues, and export SRT, VTT, ASS, LRC, or JSON.",
                        ))
                        .child(feature_card(
                            "keyboard",
                            "Optional Hotkeys, Dictation & TTS",
                            "Global hotkeys start off until you opt in on Step 4. Control live sessions via `stctl` CLI or send translated speech to any device.",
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
                                .child("Platform notes"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(if cfg!(target_os = "windows") {
                                    "Windows: Native WASAPI loopback, multi-monitor overlays, and global hotkeys work directly. Install a runtime and model on the next step for offline transcription."
                                } else if cfg!(target_os = "macos") {
                                    "macOS: Grant Microphone access for capture, Accessibility for global hotkeys/dictation, and a loopback device (e.g., BlackHole) for system audio."
                                } else {
                                    "Linux: PipeWire/PulseAudio `.monitor` sources handle system audio. On Wayland, trigger actions via `stctl --action <name>` if global hotkeys are restricted."
                                }),
                        ),
                ),

            // Step 1: Interactive Speech Engine, Runtime & Model Setup
            1 => {
                let backend_card = |target: AsrBackendTab,
                                    icon: &'static str,
                                    title: &'static str,
                                    desc: &'static str,
                                    ready: bool,
                                    cx: &mut Context<Self>| {
                    let selected = self.backend == target;
                    div()
                        .id(SharedString::from(format!("ob-be-{target:?}")))
                        .debug_selector(move || format!("ob-be-{target:?}"))
                        .flex_1()
                        .min_w(px(175.0))
                        .p(px(10.0))
                        .rounded(px(7.0))
                        .bg(if selected {
                            if t.is_dark {
                                rgba(0x22d3ee14)
                            } else {
                                rgba(0x0078d410)
                            }
                        } else {
                            t.bg_card
                        })
                        .border_1()
                        .border_color(if selected { t.accent } else { t.border_subtle })
                        .cursor_pointer()
                        .hover(move |d| d.bg(t.bg_control_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.sync_backend_defaults(target);
                            cx.notify();
                        }))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(fluent_icon(icon, 13.0, if selected { t.accent } else { t.text_secondary }))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child(title),
                                        ),
                                )
                                .when(ready, |d| d.child(badge(t.success_bg, t.success, "Ready"))),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(desc),
                        )
                };

                let mut choices = div()
                    .flex()
                    .gap(px(8.0))
                    .flex_wrap()
                    .child(backend_card(
                        AsrBackendTab::WhisperCpp,
                        "cpu",
                        "whisper.cpp",
                        "Offline GGML models (CPU / CUDA / Vulkan).",
                        whisper_ready,
                        cx,
                    ))
                    .child(backend_card(
                        AsrBackendTab::OnnxLocal,
                        "sparkles",
                        "Sherpa ONNX",
                        "Fast Parakeet, SenseVoice & Moonshine packs.",
                        onnx_ready,
                        cx,
                    ))
                    .child(backend_card(
                        AsrBackendTab::Trit,
                        "zap",
                        "Trit",
                        "Local CLI supporting Moonshine & Whisper.",
                        trit_ready,
                        cx,
                    ));
                if kyutai_ready {
                    choices = choices.child(backend_card(
                        AsrBackendTab::Kyutai,
                        "waveform",
                        "Kyutai",
                        "Bundled local streaming worker.",
                        true,
                        cx,
                    ));
                }
                choices = choices.child(backend_card(
                    AsrBackendTab::CloudOpenAi,
                    "globe",
                    "Cloud API",
                    "Groq, OpenAI, or custom endpoint (no GPU).",
                    false,
                    cx,
                ));

                let setup_panel: Div = if self.backend == AsrBackendTab::CloudOpenAi {
                    let preset_btn = |lbl: &'static str,
                                      url: &'static str,
                                      model: &'static str,
                                      id: &'static str,
                                      cx: &mut Context<Self>| {
                        fluent_btn(t, false)
                            .id(id)
                            .h(px(24.0))
                            .px(px(9.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cloud_url_input
                                    .update(cx, |i, cx| i.set_value(url, cx));
                                this.cloud_model_input
                                    .update(cx, |i, cx| i.set_value(model, cx));
                                cx.notify();
                            }))
                            .child(lbl)
                    };
                    group_box(t)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Quick Cloud / OpenAI-Compatible Setup"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(6.0))
                                        .child(preset_btn("Groq", "https://api.groq.com/openai/v1", "whisper-large-v3-turbo", "ob-cl-groq", cx))
                                        .child(preset_btn("OpenAI", "https://api.openai.com/v1", "whisper-1", "ob-cl-oai", cx))
                                        .child(preset_btn("Local Server", "http://127.0.0.1:8000/v1", "whisper-1", "ob-cl-loc", cx)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("Base URL:"))
                                .child(div().flex_1().child(self.cloud_url_input.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("API Key:"))
                                .child(div().flex_1().child(self.cloud_key_input.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("Remote Model:"))
                                .child(div().flex_1().child(self.cloud_model_input.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child("You can test and adjust headers/proxies later in Settings -> STT / ASR."),
                                )
                                .child(
                                    fluent_btn(t, true)
                                        .id("ob-save-cloud")
                                        .h(px(28.0))
                                        .px(px(12.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_cloud_asr_profile(cx);
                                            cx.notify();
                                        }))
                                        .child("Save & Use Cloud Profile"),
                                ),
                        )
                } else {
                    let rt_sel_lbl = rt_options
                        .iter()
                        .find(|(id, _, _, _)| id == &self.selected_runtime_id)
                        .map(|(_, lbl, _, _)| lbl.clone())
                        .unwrap_or_else(|| "Select runtime…".into());
                    let rt_sel_ready = rt_options
                        .iter()
                        .find(|(id, _, _, _)| id == &self.selected_runtime_id)
                        .is_some_and(|(_, _, _, ok)| *ok);
                    let rt_dd_opts: Vec<DropdownOption> = rt_options
                        .iter()
                        .map(|(id, lbl, _, ok)| {
                            DropdownOption::with_sub(
                                id.clone(),
                                lbl.clone(),
                                if *ok { "Ready" } else { "Not installed" },
                                id == &self.selected_runtime_id,
                            )
                        })
                        .collect();
                    let rt_installing = sel_pack_prog.is_some();
                    let rt_can_install = sel_pack_info
                        .as_ref()
                        .is_some_and(|p| p.has_official_prebuilt && !p.ready && !rt_installing);
                    let rt_install_id = self.selected_runtime_id.clone();
                    let rt_install_lbl = sel_pack_info
                        .as_ref()
                        .filter(|p| p.approx_size_mb > 0)
                        .map(|p| format!("Install (~{} MB)", p.approx_size_mb))
                        .unwrap_or_else(|| "Install Runtime".into());
                    let rt_guidance = st_models::RuntimePackId::from_str_id(&self.selected_runtime_id)
                        .and_then(|id| id.unavailable_guidance());
                    let rt_dir_for_inst = rt_dir_path.clone();

                    let model_dd_opts: Vec<DropdownOption> = model_entries
                        .iter()
                        .map(|m| {
                            let st_txt = if m.state.is_ready() {
                                "Downloaded".to_string()
                            } else if m.spec.tags.iter().any(|t| t == "recommended") {
                                "Recommended".to_string()
                            } else {
                                "Available".to_string()
                            };
                            DropdownOption::with_sub(
                                m.spec.id.clone(),
                                m.spec.display_name.clone(),
                                st_txt,
                                sel_model_entry
                                    .as_ref()
                                    .is_some_and(|s| s.spec.id == m.spec.id),
                            )
                        })
                        .collect();
                    let model_lbl = sel_model_entry
                        .as_ref()
                        .map(|m| m.spec.display_name.clone())
                        .unwrap_or_else(|| "No model selected".into());
                    let model_ready = sel_model_entry
                        .as_ref()
                        .is_some_and(|m| m.state.is_ready());
                    let model_downloading = sel_model_prog.is_some();
                    let dl_spec = sel_model_entry.as_ref().map(|m| m.spec.clone());
                    let dl_id = sel_model_entry.as_ref().map(|m| m.spec.id.clone());
                    let can_save_prof = !self.selected_runtime_id.is_empty() && sel_model_entry.is_some();
                    let pending_rt = Arc::clone(&self.pending_runtime_pick);
                    let pending_mdl = Arc::clone(&self.pending_model_pick);

                    group_box(t)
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
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("{} Quick Setup", self.backend.label())),
                                )
                                .child(badge(
                                    if rt_sel_ready && model_ready {
                                        t.success_bg
                                    } else {
                                        t.bg_control
                                    },
                                    if rt_sel_ready && model_ready {
                                        t.success
                                    } else {
                                        t.text_secondary
                                    },
                                    if rt_sel_ready && model_ready {
                                        "Ready to transcribe"
                                    } else {
                                        "Setup needed"
                                    },
                                )),
                        )
                        // Runtime chooser + inline Install
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("1. Runtime:"),
                                )
                                .child(
                                    combo_trigger(t, rt_sel_lbl, false)
                                        .id("ob-rt-cb")
                                        .debug_selector(|| "ob-rt-cb".into())
                                        .w(px(270.0))
                                        .h(px(28.0))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                let pick = Arc::clone(&pending_rt);
                                                let opts = rt_dd_opts.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            300.0,
                                                        ),
                                                        width: 300.0,
                                                        max_height: 260.0,
                                                        searchable: false,
                                                        options: opts,
                                                        on_select: Arc::new(move |val| {
                                                            *pick.lock() = Some(val);
                                                            st_cb.lock().notify_ui();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                )
                                .child(if rt_sel_ready {
                                    badge(t.success_bg, t.success, "Installed").into_any_element()
                                } else if rt_installing {
                                    fluent_btn(t, false)
                                        .id("ob-rt-cancel")
                                        .h(px(26.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(tok) = this.state.lock().runtime_cancels.get(&rt_install_id) {
                                                tok.cancel();
                                            }
                                            cx.notify();
                                        }))
                                        .child("Cancel")
                                        .into_any_element()
                                } else if rt_can_install {
                                    let inst_id = rt_install_id.clone();
                                    fluent_btn(t, true)
                                        .id("ob-rt-install")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(pack_enum) = st_models::RuntimePackId::from_str_id(&inst_id) {
                                                crate::pages::runtimes_ui::spawn_runtime_install(
                                                    this.state.clone(),
                                                    pack_enum,
                                                    rt_dir_for_inst.clone(),
                                                    None,
                                                    None,
                                                );
                                                cx.notify();
                                            }
                                        }))
                                        .child(rt_install_lbl)
                                        .into_any_element()
                                } else {
                                    badge(rgba(0xf59e0b22), t.warning, "Manual setup").into_any_element()
                                }),
                        )
                        .when_some(sel_pack_prog, |d, prog| {
                            d.child(fluent_download_progress_card(
                                t,
                                format!("Installing {}", prog.pack_id),
                                format!("{}%", (prog.fraction() * 100.0).floor() as u32),
                                format!("{} · {}", ob_fmt_bytes(prog.processed_bytes), prog.filename),
                                prog.fraction(),
                                false,
                            ))
                        })
                        .when(!rt_sel_ready && rt_guidance.is_some(), |d| {
                            let (why, next_step) = rt_guidance.unwrap();
                            d.child(
                                div()
                                    .p(px(8.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(0xf59e0b16))
                                    .border_1()
                                    .border_color(rgba(0xf59e0b44))
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(format!("{why} {next_step}")),
                            )
                        })
                        // Model chooser + inline Download
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("2. Model:"),
                                )
                                .child(
                                    combo_trigger(t, model_lbl, false)
                                        .id("ob-mdl-cb")
                                        .debug_selector(|| "ob-mdl-cb".into())
                                        .w(px(270.0))
                                        .h(px(28.0))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                let pick = Arc::clone(&pending_mdl);
                                                let opts = model_dd_opts.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            320.0,
                                                        ),
                                                        width: 320.0,
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: opts,
                                                        on_select: Arc::new(move |val| {
                                                            *pick.lock() = Some(val);
                                                            st_cb.lock().notify_ui();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                )
                                .child(if model_ready {
                                    badge(t.success_bg, t.success, "Downloaded").into_any_element()
                                } else if model_downloading {
                                    let cid = dl_id.clone().unwrap_or_default();
                                    fluent_btn(t, false)
                                        .id("ob-mdl-cancel")
                                        .h(px(26.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(tok) = this.state.lock().download_cancels.get(&cid) {
                                                tok.cancel();
                                            }
                                            cx.notify();
                                        }))
                                        .child("Cancel")
                                        .into_any_element()
                                } else if let Some(spec) = dl_spec.clone() {
                                    fluent_btn(t, !rt_can_install)
                                        .id("ob-mdl-dl")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let st = this.state.clone();
                                            let (dest_dir, mirror, tokio_rt) = {
                                                let mut s = st.lock();
                                                if s.download_cancels.contains_key(&spec.id) {
                                                    return;
                                                }
                                                let dest = s.registry.model_dir_for(&spec);
                                                let m = s.config.huggingface_mirror.clone();
                                                let rt = s.tokio_rt.clone();
                                                let cancel = CancellationToken::new();
                                                s.download_cancels.insert(spec.id.clone(), cancel.clone());
                                                s.set_notice(InfoSeverity::Info, format!("Downloading {}…", spec.display_name));
                                                (dest, m, (rt, cancel))
                                            };
                                            let spec_cl = spec.clone();
                                            tokio_rt.0.spawn(crate::pages::settings::download_model(
                                                st,
                                                spec_cl,
                                                dest_dir,
                                                mirror,
                                                tokio_rt.1,
                                            ));
                                            cx.notify();
                                        }))
                                        .child("Download Model")
                                        .into_any_element()
                                } else {
                                    badge(t.bg_control, t.text_muted, "Unavailable").into_any_element()
                                }),
                        )
                        .when_some(sel_model_prog, |d, prog| {
                            d.child(fluent_download_progress_card(
                                t,
                                format!("Downloading {}", prog.model_id),
                                format!("{}%", (prog.fraction() * 100.0).floor() as u32),
                                format!(
                                    "{} / {}",
                                    ob_fmt_bytes(prog.downloaded_bytes),
                                    ob_fmt_bytes(prog.total_bytes.unwrap_or(0))
                                ),
                                prog.fraction(),
                                false,
                            ))
                        })
                        .child(fluent_divider(t))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(format!("Storage: {runtimes_dir}")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            fluent_btn(t, false)
                                                .id("ob-go-asr")
                                                .h(px(26.0))
                                                .px(px(9.0))
                                                .on_click(cx.listener(|this, _, _, _| {
                                                    let _ = this
                                                        .state
                                                        .lock()
                                                        .ui_tx
                                                        .send(UiEvent::OpenSettingsSection(SettingsSection::SpeechAsr));
                                                }))
                                                .child("Full Settings"),
                                        )
                                        .child(
                                            guarded_btn(
                                                t,
                                                "ob-save-local-prof",
                                                true,
                                                ActionGuard::check(
                                                    can_save_prof,
                                                    "Save this runtime and model as your active ASR profile",
                                                    "Select both a runtime and a model first",
                                                ),
                                                cx.listener(|this, _, _, cx| {
                                                    this.save_local_asr_profile();
                                                    this.state.lock().set_notice(
                                                        InfoSeverity::Success,
                                                        "Speech profile saved and selected.",
                                                    );
                                                    cx.notify();
                                                }),
                                            )
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .child("Save as Active Profile"),
                                        ),
                                ),
                        )
                };

                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Choose & set up your speech engine"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(format!("Current active profile: {active_asr_label}")),
                            ),
                    )
                    .child(choices)
                    .child(setup_panel)
            }

            // Step 2: Audio & Language
            2 => {
                let tl_opts: Vec<DropdownOption> = tl_entries
                    .iter()
                    .map(|(id, lbl)| DropdownOption::simple(id.clone(), lbl.clone(), lbl == &active_tl_lbl))
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Audio devices, languages & translation"),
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
                                                let mut s = st_cb.lock();
                                                s.set_preferred_audio_device(AudioCaptureMode::Microphone, &val);
                                                s.notify_ui();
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
                        "Used for meetings, videos, streams, or games.",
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
                                                let mut s = st_cb.lock();
                                                s.set_preferred_audio_device(AudioCaptureMode::SystemLoopback, &val);
                                                s.notify_ui();
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    ))
                    .child(setting_card(
                        t,
                        "globe",
                        "Enable live translation",
                        "Translate each finalized utterance with the selected method below.",
                        div()
                            .id("ob-tl-toggle")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.enable_translate = !s.config.enable_translate;
                                s.save_all();
                                s.notify_ui();
                                cx.notify();
                            }))
                            .child(fluent_switch(t, enable_tl)),
                    ))
                    .child(
                        group_box(t)
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Source language:"))
                                    .child(
                                        combo_trigger(t, src_lbl, false)
                                            .id("ob-src-cb")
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
                                                            max_height: 280.0,
                                                            searchable: true,
                                                            options: src_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                s.config.source_language = val;
                                                                s.save_all();
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Target language:"))
                                    .child(
                                        combo_trigger(t, tgt_lbl, false)
                                            .id("ob-tgt-cb")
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
                                                            max_height: 280.0,
                                                            searchable: true,
                                                            options: tgt_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                s.config.target_language = val;
                                                                s.save_all();
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Translation method:"))
                                    .child(
                                        combo_trigger(t, active_tl_lbl, false)
                                            .id("ob-tl-cb")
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
                                                            max_height: 300.0,
                                                            searchable: true,
                                                            options: tl_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                s.profiles.active_translator_profile_id = val;
                                                                s.save_all();
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    ),
                            ),
                    )
                    .child(setting_card(
                        t,
                        "zap",
                        "Model warming",
                        "Pre-load persistent Whisper/Kyutai models before capture starts so the first utterance responds immediately.",
                        div()
                            .id("ob-warm-toggle")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.enable_model_warming = !s.config.enable_model_warming;
                                s.save_all();
                                s.notify_ui();
                                cx.notify();
                            }))
                            .child(fluent_switch(t, warm_enabled)),
                    ))
            }

            // Step 3: Global Hotkeys (explicit opt-in since they start OFF by default!)
            3 => {
                let mut rows = div().flex().flex_col();
                for (idx, entry) in hk_entries.iter().enumerate() {
                    let meta = st_core::resolve_hotkey_task_meta(&entry.task_id, &[]);
                    let eid = entry.id.clone();
                    rows = rows.child(
                        div()
                            .id(SharedString::from(format!("ob-hk-row-{idx}")))
                            .px(px(12.0))
                            .py(px(7.0))
                            .border_b_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(e) = s.config.shortcuts.entries.iter_mut().find(|x| x.id == eid) {
                                    e.enabled = !e.enabled;
                                    if e.enabled {
                                        s.config.shortcuts.enabled = true;
                                    }
                                }
                                s.save_all();
                                s.notify_ui();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(fluent_checkbox(t, entry.enabled && shortcuts_enabled, ""))
                                    .child(fluent_icon(&meta.1, 13.0, t.text_secondary))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(if shortcuts_enabled && entry.enabled {
                                                t.text_primary
                                            } else {
                                                t.text_secondary
                                            })
                                            .child(meta.0),
                                    ),
                            )
                            .child(badge(t.bg_control, t.text_secondary, entry.hotkey.to_uppercase())),
                    );
                }

                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Global Hotkeys (Optional)"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("Global shortcuts are disabled by default so they never conflict with other apps. Turn on only the ones you want."),
                            ),
                    )
                    .child(setting_card(
                        t,
                        "keyboard",
                        "Enable global hotkeys",
                        "Listen for enabled shortcuts while Speech Translate is minimized or unfocused.",
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                fluent_btn(t, false)
                                    .id("ob-hk-rec")
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.shortcuts.enabled = true;
                                        for e in &mut s.config.shortcuts.entries {
                                            e.enabled = matches!(
                                                e.id.as_str(),
                                                "toggle_mic" | "toggle_overlay" | "clear_subtitles"
                                            );
                                        }
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child("Enable Recommended"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("ob-hk-off")
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.shortcuts.enabled = false;
                                        for e in &mut s.config.shortcuts.entries {
                                            e.enabled = false;
                                        }
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child("Turn All Off"),
                            )
                            .child(
                                div()
                                    .id("ob-hk-master")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.shortcuts.enabled = !s.config.shortcuts.enabled;
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child(fluent_switch(t, shortcuts_enabled)),
                            ),
                    ))
                    .child(
                        group_box(t)
                            .p(px(0.0))
                            .overflow_hidden()
                            .child(rows),
                    )
            }

            // Step 4: Overlay & TTS
            4 => {
                let tts_btn = |target: TtsBackendTab,
                               label: &'static str,
                               id: &'static str,
                               cx: &mut Context<Self>| {
                    let active = self.tts_engine == target;
                    fluent_btn(t, active)
                        .id(id)
                        .h(px(28.0))
                        .px(px(10.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.tts_engine = target;
                            let mut s = this.state.lock();
                            let existing = s
                                .profiles
                                .tts_profiles
                                .iter()
                                .find(|p| p.engine == target)
                                .map(|p| p.id.clone());
                            if let Some(pid) = existing {
                                let _ = s.profiles.set_active_tts(&pid);
                                s.settings_selected_tts_profile_id = pid;
                            } else {
                                let pid = format!("tts-onboard-{}", target.engine_id());
                                let prof = TtsProfile::from_engine(
                                    pid.clone(),
                                    format!("Default {}", target.short_tag()),
                                    target,
                                );
                                s.profiles.add_tts_profile(prof);
                                let _ = s.profiles.set_active_tts(&pid);
                                s.settings_selected_tts_profile_id = pid;
                            }
                            s.settings_tts_tab = target;
                            s.sync_active_tts_to_config();
                            s.save_all();
                            s.notify_ui();
                            cx.notify();
                        }))
                        .child(label)
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Subtitle Overlay Layout & Speech-to-Speech"),
                    )
                    .child(setting_card(
                        t,
                        "overlay",
                        "Default Overlay Layout",
                        "Each mode keeps its own independent font, opacity, color, and position.",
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
                                        s.notify_ui();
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
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child("Separate (2 Windows)"),
                            ),
                    ))
                    .child(setting_card(
                        t,
                        "headphones",
                        "Enable Speech-to-Speech (TTS)",
                        "Speak finalized transcripts or translations aloud or into a virtual microphone.",
                        div()
                            .id("ob-tts-toggle")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.s2s.enabled = !s.config.s2s.enabled;
                                s.save_all();
                                s.notify_ui();
                                cx.notify();
                            }))
                            .child(fluent_switch(t, s2s_enabled)),
                    ))
                    .child(
                        group_box(t)
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(t.text_secondary)
                                            .child("Default TTS voice engine:"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .flex_wrap()
                                            .child(tts_btn(TtsBackendTab::System, "System Voice", "ob-tts-sys", cx))
                                            .child(tts_btn(TtsBackendTab::Pocket, "Pocket TTS", "ob-tts-pocket", cx))
                                            .child(tts_btn(TtsBackendTab::Cloud, "Cloud TTS", "ob-tts-cloud", cx)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Output device:"))
                                    .child(
                                        combo_trigger(t, out_dev_lbl, false)
                                            .id("ob-tts-out-cb")
                                            .w(px(280.0))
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
                                                            screen_origin: popup_anchor_below_click(win, ev.position, 300.0),
                                                            width: 300.0,
                                                            max_height: 240.0,
                                                            searchable: true,
                                                            options: out_dev_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                s.config.s2s.output_device = if val == "__default__" {
                                                                    None
                                                                } else {
                                                                    Some(val)
                                                                };
                                                                s.save_all();
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    ),
                            ),
                    )
            }

            // Step 5: Live Summary Checklist
            _ => {
                let hk_on_count = hk_entries.iter().filter(|e| e.enabled).count();
                let check_row = |ok: bool, label: &'static str, detail: String, jump: usize, cx: &mut Context<Self>| {
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon(if ok { "check" } else { "info" }, 14.0, if ok { t.success } else { t.warning }))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(1.0))
                                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child(label))
                                        .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(detail)),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("ob-jump-{jump}")))
                                .h(px(24.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.step = jump;
                                    this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                                    cx.notify();
                                }))
                                .child("Edit"),
                        )
                };
                div()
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
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child(if ready_asrs > 0 {
                                        "You're ready to transcribe!"
                                    } else {
                                        "Setup summary"
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("Review your choices below. You can re-open this wizard anytime from Settings -> General -> Redo onboarding."),
                            ),
                    )
                    .child(
                        group_box(t)
                            .p(px(0.0))
                            .overflow_hidden()
                            .child(check_row(
                                ready_asrs > 0,
                                "Speech Engine & Profile",
                                if ready_asrs > 0 {
                                    format!("{ready_asrs} ready · Active: {active_asr_label}")
                                } else {
                                    format!("Active: {active_asr_label} (install runtime & download model on Step 2)")
                                },
                                1,
                                cx,
                            ))
                            .child(check_row(
                                true,
                                "Audio & Translation",
                                format!(
                                    "Mic: {mic_lbl} · Translation: {}",
                                    if enable_tl { active_tl_lbl } else { "Off".into() }
                                ),
                                2,
                                cx,
                            ))
                            .child(check_row(
                                true,
                                "Global Hotkeys",
                                if shortcuts_enabled {
                                    format!("Enabled ({hk_on_count} active shortcut(s))")
                                } else {
                                    "Disabled (default — enable anytime in Settings -> Hotkeys)".into()
                                },
                                3,
                                cx,
                            ))
                            .child(check_row(
                                true,
                                "Overlay & Speech-to-Speech",
                                format!(
                                    "Layout: {} · TTS: {}",
                                    if ov_mode == OverlayMode::Separate { "Separate (2 Windows)" } else { "Combined (1 Window)" },
                                    if s2s_enabled { "Enabled" } else { "Off" }
                                ),
                                4,
                                cx,
                            )),
                    )
            }
        };

        let is_first = cur == 0;
        let is_last = cur == ONBOARD_STEPS.len() - 1;

        div()
            .id("ob-root")
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .p(px(22.0))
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
                                    .child("Set up Speech Translate"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("Configure everything right in this wizard. You can change any option later in Settings."),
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
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        div()
                            .id("ob-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .pr(px(10.0))
                            .child(body),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll_handle)),
            )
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
                                            this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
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
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(badge(
                                if ready_asrs > 0 { t.success_bg } else { t.bg_control },
                                if ready_asrs > 0 { t.success } else { t.text_muted },
                                if ready_asrs > 0 {
                                    "Speech profile ready"
                                } else {
                                    "No speech profile ready yet"
                                },
                            ))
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
                                            this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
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
                    ),
            )
    }
}
