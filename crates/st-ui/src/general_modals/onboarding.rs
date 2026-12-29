mod step_engine;
mod step_overlay;
mod step_tts;
mod step_welcome;
use step_engine::StepEngineCtx;
use step_overlay::StepOverlayCtx;
use step_tts::StepTtsCtx;
use step_welcome::StepWelcomeCtx;

use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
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

/// Single-instance interactive Setup & Onboarding wizard allowing runtime install,
/// model download, audio/language selection, hotkey opt-in, and overlay/TTS setup in-place.
pub struct OnboardingWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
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
    selected_tts_runtime_id: String,
    selected_tts_model_id: String,
    pending_tts_runtime_pick: Arc<Mutex<Option<String>>>,
    pending_tts_model_pick: Arc<Mutex<Option<String>>>,
    tts_cloud_url_input: Entity<FluentTextInput>,
    tts_cloud_key_input: Entity<FluentTextInput>,
    tts_cloud_model_input: Entity<FluentTextInput>,
}

const ONBOARD_STEPS: &[&str] = &[
    "Location",
    "Speech Engine",
    "Audio & Language",
    "Hotkeys",
    "Overlay",
    "Text-to-Speech",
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

fn ob_tts_for_model(spec: &st_core::ModelSpec, tab: TtsBackendTab) -> bool {
    if spec.kind != st_core::ModelKind::Tts {
        return false;
    }
    match tab {
        TtsBackendTab::Pocket => spec.runtime == st_core::ModelRuntime::PocketTts,
        TtsBackendTab::Kokoro => spec.runtime == st_core::ModelRuntime::OnnxKokoroTts,
        TtsBackendTab::Piper => spec.runtime == st_core::ModelRuntime::OnnxPiperTts,
        TtsBackendTab::System | TtsBackendTab::Cloud => false,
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
        let (opts, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    "Speech Translate — Setup & Onboarding",
                    WindowBounds::Windowed(bounds),
                    Some(size(px(680.0), px(520.0))),
                    true,
                    true,
                ),
                s.config.custom_window_frame,
            )
        };
        let st = Arc::clone(&state);
        cx.open_window(opts, move |window, cx| {
            st.lock().onboarding_win = Some(window.window_handle());
            let (t, init_backend, init_rt, init_model, init_tts, init_tts_rt, init_tts_model) = {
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
                let active_tts = s.profiles.active_tts();
                let init_tts = active_tts
                    .map(|p| p.engine)
                    .unwrap_or(TtsBackendTab::System);
                let tts_rt_opts = s.tts_profile_runtime_options(init_tts);
                let init_tts_rt = active_tts
                    .map(|p| p.runtime_pack_id.clone())
                    .filter(|id| !id.trim().is_empty())
                    .or_else(|| {
                        tts_rt_opts
                            .iter()
                            .find(|(_, _, _, ok)| *ok)
                            .or_else(|| tts_rt_opts.first())
                            .map(|(id, _, _, _)| id.clone())
                    })
                    .unwrap_or_default();
                let tts_matching: Vec<_> = s
                    .registry
                    .list(Some(st_core::ModelKind::Tts))
                    .into_iter()
                    .filter(|m| ob_tts_for_model(&m.spec, init_tts))
                    .collect();
                let init_tts_model = active_tts
                    .map(|p| p.model_id.clone())
                    .filter(|id| tts_matching.iter().any(|m| &m.spec.id == id))
                    .or_else(|| {
                        tts_matching
                            .iter()
                            .find(|m| m.state.is_ready())
                            .or_else(|| tts_matching.first())
                            .map(|m| m.spec.id.clone())
                    })
                    .unwrap_or_else(|| init_tts.default_model_id().into());
                (
                    resolve_app_theme(&s.config, window),
                    backend,
                    init_rt,
                    init_model,
                    init_tts,
                    init_tts_rt,
                    init_tts_model,
                )
            };
            apply_app_window_backdrop(window, t);
            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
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
                let cloud_key_input =
                    cx.new(|cx| FluentTextInput::new("", "API Key (optional for local)", true, cx));
                let cloud_model_input = cx.new(|cx| {
                    FluentTextInput::new("whisper-large-v3-turbo", "Remote model name", false, cx)
                });
                let tts_cloud_url_input = cx.new(|cx| {
                    FluentTextInput::new(
                        "https://api.openai.com/v1",
                        "https://api.openai.com/v1",
                        false,
                        cx,
                    )
                });
                let tts_cloud_key_input =
                    cx.new(|cx| FluentTextInput::new("", "API Key (optional for local)", true, cx));
                let tts_cloud_model_input = cx.new(|cx| {
                    FluentTextInput::new("gpt-4o-mini-tts", "Remote TTS model", false, cx)
                });
                OnboardingWindow {
                    state: st,
                    frameless,
                    last_theme_sync: None,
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
                    selected_tts_runtime_id: init_tts_rt,
                    selected_tts_model_id: init_tts_model,
                    pending_tts_runtime_pick: Arc::new(Mutex::new(None)),
                    pending_tts_model_pick: Arc::new(Mutex::new(None)),
                    tts_cloud_url_input,
                    tts_cloud_key_input,
                    tts_cloud_model_input,
                }
            })
        })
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
                helpers: Default::default(),
                enable_forced_alignment: false,
                enable_diarization: false,
                diarization: st_core::DiarizationConfig::default(),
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
                helpers: Default::default(),
                enable_forced_alignment: false,
                enable_diarization: false,
                diarization: st_core::DiarizationConfig::default(),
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

    fn sync_tts_defaults(&mut self, engine: TtsBackendTab) {
        self.tts_engine = engine;
        let s = self.state.lock();
        let rt_opts = s.tts_profile_runtime_options(engine);
        self.selected_tts_runtime_id = rt_opts
            .iter()
            .find(|(_, _, _, ok)| *ok)
            .or_else(|| rt_opts.first())
            .map(|(id, _, _, _)| id.clone())
            .unwrap_or_default();
        let matching: Vec<_> = s
            .registry
            .list(Some(st_core::ModelKind::Tts))
            .into_iter()
            .filter(|m| ob_tts_for_model(&m.spec, engine))
            .collect();
        self.selected_tts_model_id = matching
            .iter()
            .find(|m| m.state.is_ready())
            .or_else(|| matching.first())
            .map(|m| m.spec.id.clone())
            .unwrap_or_else(|| engine.default_model_id().into());
    }

    fn save_local_tts_profile(&self) {
        let mut s = self.state.lock();
        let engine = self.tts_engine;
        let rt_opts = s.tts_profile_runtime_options(engine);
        let device = rt_opts
            .iter()
            .find(|(id, _, _, _)| id == &self.selected_tts_runtime_id)
            .map(|(_, _, d, _)| d.clone())
            .unwrap_or(ComputeDevice::Cpu);
        let model_id = if matches!(engine, TtsBackendTab::Kokoro | TtsBackendTab::Piper)
            && !self.selected_tts_model_id.is_empty()
        {
            self.selected_tts_model_id.clone()
        } else {
            engine.default_model_id().to_string()
        };
        let rt_id = if self.selected_tts_runtime_id.is_empty() {
            TtsProfile::inferred_runtime_pack_id(engine, &device)
        } else {
            self.selected_tts_runtime_id.clone()
        };
        let existing = s
            .profiles
            .tts_profiles
            .iter()
            .find(|p| p.engine == engine)
            .map(|p| p.id.clone());
        let pid = if let Some(pid) = existing {
            if let Some(p) = s.profiles.tts_profiles.iter_mut().find(|p| p.id == pid) {
                p.model_id = model_id;
                p.runtime_pack_id = rt_id;
                p.compute_device = device;
            }
            pid
        } else {
            let pid = format!("tts-onboard-{}", engine.engine_id());
            let mut prof = TtsProfile::from_engine(
                pid.clone(),
                format!("Default {}", engine.short_tag()),
                engine,
            );
            prof.model_id = model_id;
            prof.runtime_pack_id = rt_id;
            prof.compute_device = device;
            s.profiles.add_tts_profile(prof);
            pid
        };
        let _ = s.profiles.set_active_tts(&pid);
        s.settings_selected_tts_profile_id = pid;
        s.settings_tts_tab = engine;
        s.sync_active_tts_to_config();
        s.save_all();
        s.notify_ui();
    }

    fn save_cloud_tts_profile(&self, cx: &App) {
        let url = self.tts_cloud_url_input.read(cx).value().trim().to_string();
        let key = self.tts_cloud_key_input.read(cx).value().trim().to_string();
        let model = self
            .tts_cloud_model_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if url.is_empty() || model.is_empty() {
            let mut s = self.state.lock();
            s.set_notice(
                InfoSeverity::Warning,
                "Enter both a Base URL and a Model name for Cloud TTS.",
            );
            return;
        }
        let mut s = self.state.lock();
        let is_el = url.to_lowercase().contains("elevenlabs");
        let provider = if is_el { "elevenlabs" } else { "openai_tts" };
        let pid = "tts-onboard-cloud".to_string();
        if let Some(p) = s.profiles.tts_profiles.iter_mut().find(|p| p.id == pid) {
            p.base_url = url.clone();
            p.api_key = key;
            p.name = format!("Cloud TTS · {model}");
            p.settings.cloud_provider = provider.into();
            p.settings.cloud_base_url = url;
            p.settings.cloud_model = model;
            p.runtime_pack_id = "cloud-api".into();
        } else {
            let mut prof = TtsProfile::from_engine(
                pid.clone(),
                format!("Cloud TTS · {model}"),
                TtsBackendTab::Cloud,
            );
            prof.base_url = url.clone();
            prof.api_key = key;
            prof.settings.cloud_provider = provider.into();
            prof.settings.cloud_base_url = url;
            prof.settings.cloud_model = model;
            prof.runtime_pack_id = "cloud-api".into();
            s.profiles.add_tts_profile(prof);
        }
        let _ = s.profiles.set_active_tts(&pid);
        s.settings_selected_tts_profile_id = pid;
        s.settings_tts_tab = TtsBackendTab::Cloud;
        s.sync_active_tts_to_config();
        s.save_all();
        s.set_notice(
            InfoSeverity::Success,
            "Cloud TTS profile saved and set active.",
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
        if let Some(rt_id) = self.pending_tts_runtime_pick.lock().take() {
            self.selected_tts_runtime_id = rt_id;
        }
        if let Some(mdl_id) = self.pending_tts_model_pick.lock().take() {
            self.selected_tts_model_id = mdl_id;
        }
        struct ObSnap {
            base_dir: std::path::PathBuf,
            theme_mode: ThemeMode,
            whisper_ready: bool,
            onnx_ready: bool,
            trit_ready: bool,
            kyutai_ready: bool,
            qwen_ready: bool,
            rt_options: Vec<(String, String, ComputeDevice, bool)>,
            sel_pack_info: Option<st_models::RuntimePackInfo>,
            sel_pack_prog: Option<st_models::RuntimeInstallProgress>,
            model_entries: Vec<st_models::ModelWithStatus>,
            sel_model_entry: Option<st_models::ModelWithStatus>,
            sel_model_prog: Option<st_models::DownloadProgress>,
            ready_asrs: usize,
            active_asr_label: String,
            mic_lbl: String,
            mic_opts: Vec<DropdownOption>,
            spk_lbl: String,
            spk_opts: Vec<DropdownOption>,
            enable_tl: bool,
            active_tl_lbl: String,
            tl_entries: Vec<(String, String)>,
            src_lbl: String,
            src_opts: Vec<DropdownOption>,
            tgt_lbl: String,
            tgt_opts: Vec<DropdownOption>,
            warm_enabled: bool,
            shortcuts_enabled: bool,
            hk_entries: Vec<st_core::HotkeyTaskEntry>,
            ov_mode: OverlayMode,
            ov_aot: bool,
            ov_style: bool,
            ov_ct: bool,
            s2s_enabled: bool,
            speak_source: st_core::S2sSpeakSource,
            interrupt_previous: bool,
            out_dev_lbl: String,
            out_dev_opts: Vec<DropdownOption>,
            active_tts_label: String,
            system_voice: String,
            pocket_model: String,
            pocket_voice: String,
            pocket_ready: bool,
            kokoro_ready: bool,
            piper_ready: bool,
            cloud_tts_ready: bool,
            tts_rt_options: Vec<(String, String, ComputeDevice, bool)>,
            sel_tts_pack_info: Option<st_models::RuntimePackInfo>,
            sel_tts_pack_prog: Option<st_models::RuntimeInstallProgress>,
            tts_model_entries: Vec<st_models::ModelWithStatus>,
            sel_tts_model_entry: Option<st_models::ModelWithStatus>,
            sel_tts_model_prog: Option<st_models::DownloadProgress>,
            runtimes_dir: String,
            rt_dir_path: std::path::PathBuf,
        }

        let snap = {
            let s = self.state.lock();
            let (ml, mo) = s.audio_device_dropdown(AudioCaptureMode::Microphone);
            let (sl, so) = s.audio_device_dropdown(AudioCaptureMode::SystemLoopback);
            let rt_opts = s.asr_profile_runtime_options(self.backend);
            let pack_info = s
                .runtime_packs
                .iter()
                .find(|p| p.id == self.selected_runtime_id)
                .cloned();
            let pack_prog = s
                .runtime_installs
                .get(&self.selected_runtime_id)
                .or_else(|| {
                    (self.backend == AsrBackendTab::OnnxLocal
                        && matches!(self.selected_runtime_id.as_str(), "onnx-cpu" | "onnx-gpu")
                        && pack_info.as_ref().is_some_and(|p| p.ready)
                        && !s.sherpa_decoder_ready())
                    .then(|| s.runtime_installs.get("sherpa-cpu"))
                    .flatten()
                })
                .cloned();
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
            let onnx_tts_rt = s.onnx_runtime_ready();
            let pocket_ready = s
                .runtime_packs
                .iter()
                .any(|p| p.id == "pocket-tts" && p.ready);
            let kokoro_ready = onnx_tts_rt
                && s.registry
                    .list(Some(st_core::ModelKind::Tts))
                    .into_iter()
                    .any(|m| {
                        m.spec.runtime == st_core::ModelRuntime::OnnxKokoroTts && m.state.is_ready()
                    });
            let piper_ready = onnx_tts_rt
                && s.registry
                    .list(Some(st_core::ModelKind::Tts))
                    .into_iter()
                    .any(|m| {
                        m.spec.runtime == st_core::ModelRuntime::OnnxPiperTts && m.state.is_ready()
                    });
            let cloud_tts_ready = s
                .profiles
                .tts_profiles
                .iter()
                .any(|p| p.engine == TtsBackendTab::Cloud && !p.api_key.trim().is_empty())
                || s.config
                    .translator
                    .cloud_api_keys
                    .get("openai_api_key")
                    .is_some_and(|k| !k.trim().is_empty())
                || s.config
                    .translator
                    .cloud_api_keys
                    .get("elevenlabs_api_key")
                    .is_some_and(|k| !k.trim().is_empty());
            let tts_rt_opts = s.tts_profile_runtime_options(self.tts_engine);
            let sel_tts_pack_info = s
                .runtime_packs
                .iter()
                .find(|p| p.id == self.selected_tts_runtime_id)
                .cloned();
            let sel_tts_pack_prog = s
                .runtime_installs
                .get(&self.selected_tts_runtime_id)
                .cloned();
            let mut tts_models: Vec<_> = s
                .registry
                .list(Some(st_core::ModelKind::Tts))
                .into_iter()
                .filter(|m| ob_tts_for_model(&m.spec, self.tts_engine))
                .collect();
            tts_models.sort_by_key(|m| if m.state.is_ready() { 0 } else { 1 });
            let sel_tts_model_entry = tts_models
                .iter()
                .find(|m| m.spec.id == self.selected_tts_model_id)
                .cloned()
                .or_else(|| tts_models.first().cloned());
            let sel_tts_model_prog = sel_tts_model_entry
                .as_ref()
                .and_then(|m| s.active_downloads.get(&m.spec.id).cloned());

            ObSnap {
                base_dir: s.paths.base_dir.clone(),
                theme_mode: s.config.theme,
                whisper_ready: s.whisper_runtime_ready(),
                onnx_ready: s
                    .runtime_packs
                    .iter()
                    .any(|p| p.backend == "sherpa" && p.ready),
                trit_ready: s.rust_runtimes.contains_key(&st_core::RustEngine::Trit),
                kyutai_ready: s.rust_runtimes.contains_key(&st_core::RustEngine::Kyutai),
                qwen_ready: s.rust_runtimes.contains_key(&st_core::RustEngine::Qwen),
                rt_options: rt_opts,
                sel_pack_info: pack_info,
                sel_pack_prog: pack_prog,
                model_entries: models,
                sel_model_entry: sel_m,
                sel_model_prog: sel_m_prog,
                ready_asrs: s.ready_asr_profiles().len(),
                active_asr_label: s
                    .profiles
                    .active_asr()
                    .map(|p| p.dropdown_label())
                    .unwrap_or_else(|| "None configured yet".into()),
                mic_lbl: ml,
                mic_opts: mo,
                spk_lbl: sl,
                spk_opts: so,
                enable_tl: s.config.enable_translate,
                active_tl_lbl: s.active_translator_display(),
                tl_entries: s.translator_combobox_entries(),
                src_lbl: s.language_display(&cur_src),
                src_opts: so_langs,
                tgt_lbl: s.language_display(&cur_tgt),
                tgt_opts: to_langs,
                warm_enabled: s.config.enable_model_warming,
                shortcuts_enabled: s.config.shortcuts.enabled,
                hk_entries: s.config.shortcuts.entries.clone(),
                ov_mode: s.config.overlay_mode,
                ov_aot: s.config.overlay.always_on_top,
                ov_style: s.config.overlay.subtitle_style_enabled,
                ov_ct: s.config.overlay.click_through,
                s2s_enabled: s.config.s2s.enabled,
                speak_source: s.config.s2s.speak_source,
                interrupt_previous: s.config.s2s.interrupt_previous,
                out_dev_lbl: s
                    .config
                    .s2s
                    .output_device
                    .clone()
                    .unwrap_or_else(|| "System Default Playback Device".into()),
                out_dev_opts: out_opts,
                active_tts_label: s
                    .profiles
                    .active_tts()
                    .map(|p| p.dropdown_label())
                    .unwrap_or_else(|| "System Voice".into()),
                system_voice: s.config.tts_studio.system_voice.clone(),
                pocket_model: s.config.tts_studio.pocket_model.clone(),
                pocket_voice: s.config.tts_studio.pocket_voice.clone(),
                pocket_ready,
                kokoro_ready,
                piper_ready,
                cloud_tts_ready,
                tts_rt_options: tts_rt_opts,
                sel_tts_pack_info,
                sel_tts_pack_prog,
                tts_model_entries: tts_models,
                sel_tts_model_entry,
                sel_tts_model_prog,
                runtimes_dir: s.paths.runtimes_dir.display().to_string(),
                rt_dir_path: s.paths.runtimes_dir.clone(),
            }
        };
        let (t, sync_key) = {
            let s = self.state.lock();
            let t = resolve_app_theme(&s.config, window);
            let k = ThemeSyncKey::from_config(&s.config, t.is_dark);
            (t, k)
        };
        apply_app_window_backdrop(window, t);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for inp in [
                &self.cloud_url_input,
                &self.cloud_key_input,
                &self.cloud_model_input,
                &self.tts_cloud_url_input,
                &self.tts_cloud_key_input,
                &self.tts_cloud_model_input,
            ] {
                inp.update(cx, |i, cx| i.set_theme(t, cx));
            }
        }

        let cur = self.step;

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
            // Step 0: Location & Welcome (First setting: Settings & Data Directory)
            0 => self.render_step_welcome(
                t,
                StepWelcomeCtx {
                    base_dir: &snap.base_dir,
                    theme_mode: snap.theme_mode,
                },
                cx,
            ),

            // Step 1: Interactive Speech Engine, Runtime & Model Setup (all engines shown)
            1 => self.render_step_engine(
                t,
                StepEngineCtx {
                    active_asr_label: &snap.active_asr_label,
                    kyutai_ready: snap.kyutai_ready,
                    model_entries: &snap.model_entries,
                    onnx_ready: snap.onnx_ready,
                    qwen_ready: snap.qwen_ready,
                    rt_dir_path: &snap.rt_dir_path,
                    rt_options: &snap.rt_options,
                    runtimes_dir: &snap.runtimes_dir,
                    sel_model_entry: &snap.sel_model_entry,
                    sel_model_prog: &snap.sel_model_prog,
                    sel_pack_info: &snap.sel_pack_info,
                    sel_pack_prog: &snap.sel_pack_prog,
                    trit_ready: snap.trit_ready,
                    whisper_ready: snap.whisper_ready,
                },
                cx,
            ),

            // Step 2: Audio & Language
            2 => {
                let tl_opts: Vec<DropdownOption> = snap
                    .tl_entries
                    .iter()
                    .map(|(id, lbl)| {
                        DropdownOption::simple(id.clone(), lbl.clone(), lbl == &snap.active_tl_lbl)
                    })
                    .collect();
                let mic_opts = snap.mic_opts.clone();
                let spk_opts = snap.spk_opts.clone();
                let src_opts = snap.src_opts.clone();
                let tgt_opts = snap.tgt_opts.clone();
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
                        combo_trigger(t, snap.mic_lbl.clone(), false)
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
                        combo_trigger(t, snap.spk_lbl.clone(), false)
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
                                s.toggle_translation();
                                s.save_all();
                                s.notify_ui();
                                cx.notify();
                            }))
                            .child(fluent_switch(t, snap.enable_tl)),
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
                                        combo_trigger(t, snap.src_lbl.clone(), false)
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
                                        combo_trigger(t, snap.tgt_lbl.clone(), false)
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
                                        combo_trigger(t, snap.active_tl_lbl.clone(), false)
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
                        "Load Whisper and Kyutai before capture. Prepare the Trit weight cache and cache ONNX model files. Trit and ONNX still start a process per segment.",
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
                            .child(fluent_switch(t, snap.warm_enabled)),
                    ))
            }

            // Step 3: Global Hotkeys (explicit opt-in since they start OFF by default!)
            3 => {
                let mut rows = div().flex().flex_col();
                for (idx, entry) in snap.hk_entries.iter().enumerate() {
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
                                if let Some(e) =
                                    s.config.shortcuts.entries.iter_mut().find(|x| x.id == eid)
                                {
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
                                    .child(fluent_checkbox(
                                        t,
                                        entry.enabled && snap.shortcuts_enabled,
                                        "",
                                    ))
                                    .child(fluent_icon(&meta.1, 13.0, t.text_secondary))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(
                                                if snap.shortcuts_enabled && entry.enabled {
                                                    t.text_primary
                                                } else {
                                                    t.text_secondary
                                                },
                                            )
                                            .child(meta.0),
                                    ),
                            )
                            .child(badge(
                                t.bg_control,
                                t.text_secondary,
                                entry.hotkey.to_uppercase(),
                            )),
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
                                    .child(fluent_switch(t, snap.shortcuts_enabled)),
                            ),
                    ))
                    .child(
                        group_box(t)
                            .p(px(0.0))
                            .overflow_hidden()
                            .child(rows),
                    )
            }

            // Step 4: Dedicated Floating Subtitle Overlay step
            4 => self.render_step_overlay(
                t,
                StepOverlayCtx {
                    ov_mode: snap.ov_mode,
                    always_on_top: snap.ov_aot,
                    subtitle_style_enabled: snap.ov_style,
                    click_through: snap.ov_ct,
                },
                cx,
            ),

            // Step 5: Dedicated Text-to-Speech (TTS / Speech-to-Speech) step
            5 => self.render_step_tts(
                t,
                StepTtsCtx {
                    s2s_enabled: snap.s2s_enabled,
                    speak_source: snap.speak_source,
                    interrupt_previous: snap.interrupt_previous,
                    out_dev_lbl: &snap.out_dev_lbl,
                    out_dev_opts: &snap.out_dev_opts,
                    active_tts_label: &snap.active_tts_label,
                    system_voice: &snap.system_voice,
                    pocket_model: &snap.pocket_model,
                    pocket_voice: &snap.pocket_voice,
                    pocket_ready: snap.pocket_ready,
                    kokoro_ready: snap.kokoro_ready,
                    piper_ready: snap.piper_ready,
                    cloud_tts_ready: snap.cloud_tts_ready,
                    tts_rt_options: &snap.tts_rt_options,
                    sel_tts_pack_info: &snap.sel_tts_pack_info,
                    sel_tts_pack_prog: &snap.sel_tts_pack_prog,
                    tts_model_entries: &snap.tts_model_entries,
                    sel_tts_model_entry: &snap.sel_tts_model_entry,
                    sel_tts_model_prog: &snap.sel_tts_model_prog,
                    runtimes_dir: &snap.runtimes_dir,
                    rt_dir_path: &snap.rt_dir_path,
                },
                cx,
            ),

            // Step 6: Live Summary Checklist
            _ => {
                let hk_on_count = snap.hk_entries.iter().filter(|e| e.enabled).count();
                let check_row = |ok: bool,
                                 label: &'static str,
                                 detail: String,
                                 jump: usize,
                                 cx: &mut Context<Self>| {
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
                                .child(fluent_icon(
                                    if ok { "check" } else { "info" },
                                    14.0,
                                    if ok { t.success } else { t.warning },
                                ))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(1.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child(label),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_secondary)
                                                .child(detail),
                                        ),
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
                                    .child(if snap.ready_asrs > 0 {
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
                                true,
                                "Settings & Data Directory",
                                snap.base_dir.display().to_string(),
                                0,
                                cx,
                            ))
                            .child(check_row(
                                snap.ready_asrs > 0,
                                "Speech Engine & Profile",
                                if snap.ready_asrs > 0 {
                                    format!("{} ready · Active: {}", snap.ready_asrs, snap.active_asr_label)
                                } else {
                                    format!("Active: {} (install runtime & download model on Step 2)", snap.active_asr_label)
                                },
                                1,
                                cx,
                            ))
                            .child(check_row(
                                true,
                                "Audio & Translation",
                                format!(
                                    "Mic: {} · Translation: {}",
                                    snap.mic_lbl,
                                    if snap.enable_tl { snap.active_tl_lbl.clone() } else { "Off".into() }
                                ),
                                2,
                                cx,
                            ))
                            .child(check_row(
                                true,
                                "Global Hotkeys",
                                if snap.shortcuts_enabled {
                                    format!("Enabled ({hk_on_count} active shortcut(s))")
                                } else {
                                    "Disabled (default — enable anytime in Settings -> Hotkeys)".into()
                                },
                                3,
                                cx,
                            ))
                            .child(check_row(
                                true,
                                "Subtitle Overlay",
                                format!(
                                    "Layout: {} · Style: {}",
                                    if snap.ov_mode == OverlayMode::Separate { "Separate (2 Windows)" } else { "Combined (1 Window)" },
                                    if snap.ov_style { "Borderless" } else { "Framed" }
                                ),
                                4,
                                cx,
                            ))
                            .child(check_row(
                                true,
                                "Text-to-Speech (TTS)",
                                format!(
                                    "{} · Engine: {} · Output: {}",
                                    if snap.s2s_enabled { "Enabled" } else { "Off" },
                                    snap.active_tts_label,
                                    snap.out_dev_lbl
                                ),
                                5,
                                cx,
                            )),
                    )
                    // Notice directing user to Full Settings for deeper profile customization
                    .child(
                        group_box(t)
                            .debug_selector(|| "ob-ready-settings-notice".into())
                            .border_color(t.accent)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(260.0))
                                    .flex()
                                    .items_start()
                                    .gap(px(9.0))
                                    .child(
                                        div()
                                            .pt(px(2.0))
                                            .child(fluent_icon("sliders", 15.0, t.accent)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(t.text_primary)
                                                    .child("Customize your profiles further in Settings"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .line_height(px(16.0))
                                                    .text_color(t.text_secondary)
                                                    .child("Onboarding configures quick defaults. Open Full Settings to fine-tune per-profile Speaker Diarization, Voice Preprocessing, Translation APIs & prompts, TTS voices & speeds, Subtitle Overlay styling, Custom Tasks, and Themes."),
                                            ),
                                    ),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("ob-ready-open-settings")
                                    .debug_selector(|| "ob-ready-open-settings".into())
                                    .h(px(30.0))
                                    .px(px(12.0))
                                    .on_click(cx.listener(|this, _, win, _| {
                                        let mut s = this.state.lock();
                                        s.config.onboarding_completed = true;
                                        s.save_all();
                                        let _ = s.ui_tx.send(UiEvent::OpenSettingsSection(
                                            SettingsSection::SpeechAsr,
                                        ));
                                        let _ = s.ui_tx.send(UiEvent::ShowMainWindow);
                                        drop(s);
                                        win.remove_window();
                                    }))
                                    .child(fluent_icon("settings", 13.0, t.text_primary))
                                    .child("Open Full Settings"),
                            ),
                    )
            }
        };

        let is_first = cur == 0;
        let is_last = cur == ONBOARD_STEPS.len() - 1;
        let ob_scroll = self.scroll_handle.clone();

        let body = div()
            .id("ob-root")
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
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
                            .on_scroll(move |ev, win, cx| {
                                handle_fluent_scroll_event(
                                    "st-onboarding-scroll",
                                    &ob_scroll,
                                    ev,
                                    win,
                                    cx,
                                    t,
                                    None,
                                    false,
                                    true,
                                );
                            })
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
                                if snap.ready_asrs > 0 { t.success_bg } else { t.bg_control },
                                if snap.ready_asrs > 0 { t.success } else { t.text_muted },
                                if snap.ready_asrs > 0 {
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
            );
        wrap_secondary_window(
            t,
            window,
            self.frameless,
            "sparkles",
            "Speech Translate — Setup & Onboarding",
            body,
        )
    }
}
