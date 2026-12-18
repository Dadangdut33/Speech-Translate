use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::{InfoSeverity, OpenDropdown, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{
    AsrBackendTab, AsrEngineProfile, ComputeDevice, ModelInferenceParams, ModelKind, ModelRuntime,
    ModelSource, ModelSpec, Quantization, ThemeMode, TranslatorKind, TranslatorProfile,
    TranslatorTab,
};
use st_models::{DownloadEvent, InstalledState, ModelDownloader};
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// Nested-sidebar Settings page faithfully matching Screen Translate v3.8.0 (Images #8–#16).
pub fn render_settings_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let section = app.state.lock().settings_section;

    let sidebar = div()
        .id("settings-nav-scroll")
        .w(px(195.0))
        .h_full()
        .bg(t.bg_window)
        .border_r_1()
        .border_color(t.border_subtle)
        .p(px(8.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .overflow_y_scroll()
        .child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_primary)
                .child("Settings"),
        )
        .child(section_label(t, "CORE"))
        .child(settings_nav_item(t, section, SettingsSection::General, "settings", "General", cx))
        .child(settings_nav_item(t, section, SettingsSection::Appearance, "sliders", "Appearance", cx))
        .child(settings_nav_item(t, section, SettingsSection::AudioVad, "mic", "Audio & VAD", cx))
        .child(section_label(t, "SPEECH & MODELS"))
        .child(settings_nav_item(t, section, SettingsSection::SpeechAsr, "waveform", "Speech & ASR", cx))
        .child(section_label(t, "TRANSLATION & TTS"))
        .child(settings_nav_item(t, section, SettingsSection::Translation, "translate", "Translation", cx))
        .child(settings_nav_item(t, section, SettingsSection::TtsS2s, "headphones", "TTS / S2S", cx))
        .child(section_label(t, "NETWORK"))
        .child(settings_nav_item(t, section, SettingsSection::Proxy, "globe", "Proxy & Mirrors", cx))
        .child(section_label(t, "SHORTCUTS & OVERLAYS"))
        .child(settings_nav_item(t, section, SettingsSection::Hotkeys, "keyboard", "Hotkeys", cx))
        .child(settings_nav_item(t, section, SettingsSection::Overlays, "overlay", "Subtitle Overlay", cx))
        .child(settings_nav_item(t, section, SettingsSection::IpcBridge, "terminal", "IPC & OBS Bridge", cx))
        .child(section_label(t, "DATA & DIAGNOSTICS"))
        .child(settings_nav_item(t, section, SettingsSection::Storage, "storage", "Storage", cx))
        .child(settings_nav_item(t, section, SettingsSection::HardwareDebug, "cpu", "Hardware & Audio", cx));

    let content = match section {
        SettingsSection::General => render_general(app, t, cx),
        SettingsSection::Appearance => render_appearance(app, t, cx),
        SettingsSection::AudioVad => render_audio_vad(app, t, cx),
        SettingsSection::SpeechAsr => render_speech_asr(app, t, cx),
        SettingsSection::Translation => render_translation(app, t, cx),
        SettingsSection::TtsS2s => render_tts_s2s(app, t, cx),
        SettingsSection::Proxy => render_proxy(app, t, cx),
        SettingsSection::Hotkeys => render_hotkeys(app, t, cx),
        SettingsSection::Overlays => render_overlays(app, t, cx),
        SettingsSection::IpcBridge => render_ipc(app, t, cx),
        SettingsSection::Storage => render_storage(app, t, cx),
        SettingsSection::HardwareDebug => render_hardware_debug(app, t, cx),
    };

    div()
        .size_full()
        .flex()
        .overflow_hidden()
        .child(sidebar)
        .child(
            div()
                .id("settings-body-scroll")
                .flex_1()
                .h_full()
                .overflow_y_scroll()
                .p(px(16.0))
                .child(content),
        )
}

fn settings_nav_item(
    t: FluentTheme,
    current: SettingsSection,
    target: SettingsSection,
    icon_name: &str,
    label: &str,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let active = current == target;
    div()
        .id(SharedString::from(format!("snav-{target:?}")))
        .h(px(30.0))
        .px(px(8.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .when(active, |d| d.bg(t.bg_control))
        .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff08))))
        .on_click(cx.listener(move |this, _, _, cx| {
            {
                let mut s = this.state.lock();
                s.settings_section = target;
                s.open_dropdown = None;
            }
            this.load_selected_settings_profiles_into_inputs(cx);
            cx.notify();
        }))
        .child(
            div()
                .w(px(3.0))
                .h(px(14.0))
                .rounded(px(999.0))
                .bg(if active { t.accent } else { rgba(0x00000000) }),
        )
        .child(fluent_icon(
            icon_name,
            14.0,
            if active { t.text_primary } else { t.text_secondary },
        ))
        .child(
            div()
                .text_xs()
                .text_color(if active { t.text_primary } else { t.text_secondary })
                .child(label.to_string()),
        )
}

// ---------------------------------------------------------------------------
// SPEECH & ASR (Images #11, #12, #13): Provider Tabs + 3-Step Stepper +
// Compute Toggle + Per-Engine Profiles + Models Table + Inference Params
// ---------------------------------------------------------------------------
fn render_speech_asr(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        tab,
        active_asr_label,
        tab_profiles,
        selected_prof,
        models,
        downloads,
        models_dir,
        open_dd,
        vram_total,
    ) = {
        let s = app.state.lock();
        let tab = s.settings_asr_tab;
        let matching: Vec<AsrEngineProfile> = s
            .profiles
            .asr_profiles
            .iter()
            .filter(|p| p.backend == tab)
            .cloned()
            .collect();
        let sel = matching
            .iter()
            .find(|p| p.id == s.settings_selected_asr_profile_id)
            .cloned()
            .or_else(|| matching.first().cloned())
            .unwrap_or_else(|| s.profiles.active_asr().clone());

        let all_models = s.registry.list(None);
        let filtered: Vec<_> = all_models
            .into_iter()
            .filter(|m| match tab {
                AsrBackendTab::WhisperCpp => {
                    m.spec.runtime == ModelRuntime::WhisperCpp
                        || m.spec.kind == ModelKind::Vad
                        || m.spec.kind == ModelKind::Alignment
                        || m.spec.kind == ModelKind::Diarization
                }
                AsrBackendTab::OnnxLocal => matches!(
                    m.spec.runtime,
                    ModelRuntime::OnnxParakeet
                        | ModelRuntime::OnnxCanary
                        | ModelRuntime::OnnxMoonshine
                        | ModelRuntime::OnnxSenseVoice
                        | ModelRuntime::OnnxZipformerStreaming
                        | ModelRuntime::OnnxSileroVad
                        | ModelRuntime::OnnxWav2Vec2Align
                        | ModelRuntime::OnnxPyannoteDiarize
                ),
                AsrBackendTab::CloudOpenAi => !m.spec.runtime.is_local() && m.spec.kind == ModelKind::Asr,
            })
            .collect();

        (
            tab,
            s.profiles.active_asr().dropdown_label(),
            matching,
            sel,
            filtered,
            s.active_downloads.clone(),
            s.paths.models_dir.clone(),
            s.open_dropdown,
            s.telemetry_snapshot.primary_gpu().and_then(|g| g.vram_total_mb),
        )
    };

    let downloaded_count = models
        .iter()
        .filter(|m| m.state.is_ready())
        .count();
    let is_gpu = !matches!(selected_prof.params.device, ComputeDevice::Cpu);
    let runtime_ready = match tab {
        AsrBackendTab::WhisperCpp => st_asr::WHISPER_CPP_ENABLED,
        AsrBackendTab::OnnxLocal => st_asr::ONNX_ENABLED,
        AsrBackendTab::CloudOpenAi => true,
    };

    // Per-engine profile dropdown menu
    let prof_menu = if open_dd == Some(OpenDropdown::SettingsAsrProfile) {
        let mut m = div()
            .rounded(px(6.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .p(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0));
        for p in &tab_profiles {
            let pid = p.id.clone();
            let is_sel = pid == selected_prof.id;
            m = m.child(
                div()
                    .id(SharedString::from(format!("s-asrp-{pid}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        {
                            let mut s = this.state.lock();
                            s.settings_selected_asr_profile_id = pid.clone();
                            let _ = s.profiles.set_active_asr(&pid);
                            s.open_dropdown = None;
                            s.save_all();
                        }
                        this.load_selected_settings_profiles_into_inputs(cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(14.0))
                            .rounded(px(999.0))
                            .bg(if is_sel { t.accent } else { rgba(0x00000000) }),
                    )
                    .child(div().text_xs().text_color(t.text_primary).child(p.dropdown_label())),
            );
        }
        Some(m)
    } else {
        None
    };

    // Models Table (matching Image #12!)
    let mut model_rows = div().flex().flex_col();
    for item in &models {
        let spec = &item.spec;
        let mid = spec.id.clone();
        let is_bound = selected_prof.model_id == spec.id;
        let dl = downloads.get(&spec.id).cloned();
        let vram_note = match (spec.vram_mb, vram_total) {
            (0, _) => "Cloud".into(),
            (v, Some(tot)) if v as u64 <= tot => format!("{v} MB"),
            (v, Some(_)) => format!("{v} MB (High)"),
            (v, None) => format!("{v} MB"),
        };

        let mid_use = mid.clone();
        let mid_dl = mid.clone();
        let mid_cancel = mid.clone();
        let mid_del = mid.clone();

        model_rows = model_rows.child(
            div()
                .px(px(10.0))
                .py(px(7.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .bg(if is_bound { rgba(0x22d3ee12) } else { t.bg_input })
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_xs()
                .child(
                    div()
                        .id(SharedString::from(format!("m-use-{mid_use}")))
                        .w(px(62.0))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            let sel_id = s.settings_selected_asr_profile_id.clone();
                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel_id) {
                                p.model_id = mid_use.clone();
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, is_bound, "Use")),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().text_color(t.text_primary).child(spec.display_name.clone()))
                        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(spec.id.clone())),
                )
                .child(div().w(px(70.0)).text_color(t.text_secondary).child(spec.quantization.label()))
                .child(div().w(px(80.0)).text_color(t.text_secondary).child(vram_note))
                .child(
                    div()
                        .w(px(130.0))
                        .text_color(if item.state.is_ready() { t.success } else { t.text_muted })
                        .child(if let Some(p) = &dl {
                            format!("{:.0}%", p.fraction() * 100.0)
                        } else {
                            item.state.badge_label()
                        }),
                )
                .child(
                    div()
                        .w(px(100.0))
                        .flex()
                        .justify_end()
                        .gap(px(4.0))
                        .when(dl.is_some(), |d| {
                            d.child(
                                fluent_btn(t, false)
                                    .id(SharedString::from(format!("m-can-{mid_cancel}")))
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(tok) = s.download_cancels.remove(&mid_cancel) {
                                            tok.cancel();
                                        }
                                        s.active_downloads.remove(&mid_cancel);
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            )
                        })
                        .when(dl.is_none() && matches!(item.state, InstalledState::NotDownloaded), |d| {
                            d.child(
                                fluent_btn(t, false)
                                    .id(SharedString::from(format!("m-dl-{mid_dl}")))
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        start_model_download(this, &mid_dl);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("download", 12.0, t.text_primary))
                                    .child("Get"),
                            )
                        })
                        .when(
                            dl.is_none()
                                && matches!(item.state, InstalledState::Installed { .. })
                                && !matches!(spec.source, ModelSource::LocalPath { .. }),
                            |d| {
                                d.child(
                                    toolbar_icon_btn(t, "trash", false)
                                        .id(SharedString::from(format!("m-del-{mid_del}")))
                                        .w(px(24.0))
                                        .h(px(24.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let s = this.state.lock();
                                            let _ = s.registry.delete_downloaded_files(&mid_del);
                                            cx.notify();
                                        })),
                                )
                            },
                        ),
                ),
        );
    }

    let sel_id_dup = selected_prof.id.clone();
    let sel_id_del = selected_prof.id.clone();
    let models_dir_open = models_dir.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(t.text_primary)
                .child("Speech & ASR"),
        )
        // Top Active ASR Backend Summary (Image #11)
        .child(setting_card(
            t,
            "waveform",
            "Active ASR Engine Profile",
            "Every profile configured in the tabs below automatically appears in the main window's ASR dropdown.",
            badge(t.bg_control, t.accent, active_asr_label),
        ))
        // Horizontal Provider Pivot Tabs (Image #11)
        .child(
            div()
                .flex()
                .border_b_1()
                .border_color(t.border_subtle)
                .child(
                    pivot_tab(t, "whisper.cpp", tab == AsrBackendTab::WhisperCpp)
                        .id("asr-tab-wcpp")
                        .on_click(cx.listener(|this, _, _, cx| {
                            switch_asr_tab(this, AsrBackendTab::WhisperCpp, cx);
                        })),
                )
                .child(
                    pivot_tab(t, "ONNX (Parakeet / SenseVoice / Moonshine)", tab == AsrBackendTab::OnnxLocal)
                        .id("asr-tab-onnx")
                        .on_click(cx.listener(|this, _, _, cx| {
                            switch_asr_tab(this, AsrBackendTab::OnnxLocal, cx);
                        })),
                )
                .child(
                    pivot_tab(t, "Cloud / OpenAI-Compatible", tab == AsrBackendTab::CloudOpenAi)
                        .id("asr-tab-cloud")
                        .on_click(cx.listener(|this, _, _, cx| {
                            switch_asr_tab(this, AsrBackendTab::CloudOpenAi, cx);
                        })),
                ),
        )
        // 3-Step Readiness Stepper (Image #11 & #12!)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(stepper_step(
                    t,
                    "1",
                    "Step 1 · Runtime",
                    if runtime_ready {
                        "Compiled & ready"
                    } else {
                        "Build with --features whisper-vulkan / onnx-runtime"
                    },
                    runtime_ready,
                    !runtime_ready,
                ))
                .child(stepper_step(
                    t,
                    "2",
                    "Step 2 · Models",
                    format!("{downloaded_count} ready"),
                    downloaded_count > 0,
                    runtime_ready && downloaded_count == 0,
                ))
                .child(stepper_step(
                    t,
                    "3",
                    "Ready",
                    if runtime_ready && downloaded_count > 0 {
                        "Ready to transcribe"
                    } else {
                        "Complete Step 1 & 2"
                    },
                    runtime_ready && downloaded_count > 0,
                    false,
                )),
        )
        // Compute Device Segmented Toggle (Image #12: [ CPU | GPU ])
        .when(tab != AsrBackendTab::CloudOpenAi, |d| {
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Compute Device"))
                    .child(
                        div()
                            .flex()
                            .rounded(px(5.0))
                            .bg(t.bg_input)
                            .border_1()
                            .border_color(t.border_subtle)
                            .p(px(2.0))
                            .child(
                                div()
                                    .id("asr-dev-cpu")
                                    .flex_1()
                                    .h(px(28.0))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .cursor_pointer()
                                    .when(!is_gpu, |d| d.bg(t.bg_control).text_color(t.text_primary).font_weight(FontWeight::SEMIBOLD))
                                    .when(is_gpu, |d| d.text_color(t.text_muted))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        let sel = s.settings_selected_asr_profile_id.clone();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                            p.params.device = ComputeDevice::Cpu;
                                        }
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child("CPU"),
                            )
                            .child(
                                div()
                                    .id("asr-dev-gpu")
                                    .flex_1()
                                    .h(px(28.0))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .cursor_pointer()
                                    .when(is_gpu, |d| d.bg(t.bg_control).text_color(t.text_primary).font_weight(FontWeight::SEMIBOLD))
                                    .when(!is_gpu, |d| d.text_color(t.text_muted))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        let sel = s.settings_selected_asr_profile_id.clone();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                            p.params.device = ComputeDevice::Auto;
                                        }
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child("GPU (Vulkan / CUDA / Metal)"),
                            ),
                    ),
            )
        })
        // PER-ENGINE PROFILES BOX (EXACTLY like Images #9 & #10!)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(format!("{} profiles", tab.label())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            combo_trigger(
                                t,
                                selected_prof.dropdown_label(),
                                open_dd == Some(OpenDropdown::SettingsAsrProfile),
                            )
                            .id("s-asr-prof-cb")
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.open_dropdown = if s.open_dropdown == Some(OpenDropdown::SettingsAsrProfile) {
                                    None
                                } else {
                                    Some(OpenDropdown::SettingsAsrProfile)
                                };
                                cx.notify();
                            })),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("s-asr-prof-add")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        let n = s.profiles.asr_profiles.len() + 1;
                                        let default_model = match tab {
                                            AsrBackendTab::WhisperCpp => "whisper-small-q5_1",
                                            AsrBackendTab::OnnxLocal => "onnx-parakeet-tdt-0.6b-v2-int8",
                                            AsrBackendTab::CloudOpenAi => "cloud-custom-openai",
                                        };
                                        let id = format!("asr-profile-{n}");
                                        s.profiles.add_asr_profile(AsrEngineProfile {
                                            id: id.clone(),
                                            name: format!("Custom {} #{n}", tab.short_tag()),
                                            backend: tab,
                                            model_id: default_model.into(),
                                            base_url: if tab == AsrBackendTab::CloudOpenAi {
                                                "https://api.groq.com/openai/v1".into()
                                            } else {
                                                String::new()
                                            },
                                            api_key: String::new(),
                                            remote_model: if tab == AsrBackendTab::CloudOpenAi {
                                                "whisper-large-v3-turbo".into()
                                            } else {
                                                String::new()
                                            },
                                            params: ModelInferenceParams::default(),
                                            enable_vad: true,
                                            enable_forced_alignment: false,
                                            enable_diarization: false,
                                        });
                                        s.settings_selected_asr_profile_id = id;
                                        s.save_all();
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                }))
                                .child(fluent_icon("plus", 12.0, t.text_primary))
                                .child("Add"),
                        )
                        .child(
                            toolbar_icon_btn(t, "copy", false)
                                .id("s-asr-prof-dup")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        if let Ok(copy) = s.profiles.duplicate_asr_profile(&sel_id_dup) {
                                            s.settings_selected_asr_profile_id = copy.id.clone();
                                            let _ = s.profiles.set_active_asr(&copy.id);
                                            s.save_all();
                                        }
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            toolbar_icon_btn(t, "trash", false)
                                .id("s-asr-prof-del")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        if let Err(e) = s.profiles.delete_asr_profile(&sel_id_del) {
                                            s.set_notice(InfoSeverity::Warning, e.to_string());
                                        } else {
                                            s.settings_selected_asr_profile_id =
                                                s.profiles.active_asr_profile_id.clone();
                                            s.save_all();
                                        }
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                })),
                        ),
                )
                .when_some(prof_menu, |d, m| d.child(m))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Add profiles here to show each model & configuration as its own entry in the main ASR engine dropdown."),
                )
                // Profile Editable Fields
                .child(form_row(t, "Profile name:", app.asr_prof_name_input.clone()))
                .when(tab == AsrBackendTab::CloudOpenAi, |d| {
                    d.child(form_row(t, "Base URL:", app.asr_prof_url_input.clone()))
                        .child(form_row(t, "API Key:", app.asr_prof_key_input.clone()))
                        .child(form_row(t, "Remote Model:", app.asr_prof_remote_model_input.clone()))
                })
                // Performance & Pipeline Checkboxes
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .flex_wrap()
                        .child(
                            div()
                                .id("asr-p-vad")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let sel = s.settings_selected_asr_profile_id.clone();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                        p.enable_vad = !p.enable_vad;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, selected_prof.enable_vad, "Silero VAD Chunking")),
                        )
                        .child(
                            div()
                                .id("asr-p-align")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let sel = s.settings_selected_asr_profile_id.clone();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                        p.enable_forced_alignment = !p.enable_forced_alignment;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, selected_prof.enable_forced_alignment, "WhisperX Alignment (#38)")),
                        )
                        .child(
                            div()
                                .id("asr-p-diar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let sel = s.settings_selected_asr_profile_id.clone();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                        p.enable_diarization = !p.enable_diarization;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, selected_prof.enable_diarization, "Speaker Diarization (#72/#94)")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    fluent_btn(t, false)
                                        .id("asr-beam-cycle")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            let sel = s.settings_selected_asr_profile_id.clone();
                                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                                p.params.beam_size = (p.params.beam_size % 5) + 1;
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(format!("Beam size: {}", selected_prof.params.beam_size)),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("asr-threads-cycle")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            let sel = s.settings_selected_asr_profile_id.clone();
                                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                                p.params.cpu_threads = match p.params.cpu_threads {
                                                    0 => 4,
                                                    4 => 8,
                                                    8 => 12,
                                                    _ => 0,
                                                };
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(format!(
                                            "CPU threads: {}",
                                            if selected_prof.params.cpu_threads == 0 {
                                                "Auto".into()
                                            } else {
                                                selected_prof.params.cpu_threads.to_string()
                                            }
                                        )),
                                ),
                        )
                        .child(
                            fluent_btn(t, true)
                                .id("asr-prof-save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_asr_profile_inputs(cx);
                                    cx.notify();
                                }))
                                .child("Save Profile"),
                        ),
                ),
        )
        // STEP 2: MODELS TABLE & MODEL DIRECTORY (Image #12 & #13!)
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
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Step 2 · Models & Weights (Transparent Registry)"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    fluent_btn(t, false)
                                        .id("asr-import-local")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            import_local_model_dialog(this);
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("plus", 12.0, t.text_primary))
                                        .child("Import Local File..."),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("asr-browse-dir")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(dir) = rfd::FileDialog::new()
                                                .set_title("Choose Custom Models Directory")
                                                .pick_folder()
                                            {
                                                let mut s = this.state.lock();
                                                s.config.models_dir = dir.display().to_string();
                                                s.paths = s.config.paths();
                                                let _ = s.paths.ensure_dirs();
                                                s.registry.set_models_dir(dir);
                                                s.save_all();
                                                cx.notify();
                                            }
                                        }))
                                        .child("Browse..."),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("asr-open-dir")
                                        .on_click(cx.listener(move |_, _, _, _| {
                                            let _ = open::that(&models_dir_open);
                                        }))
                                        .child("Open folder"),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!("Location: {}", models_dir.display())),
                )
                .child(
                    div()
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .bg(t.bg_control)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .gap(px(8.0))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(div().w(px(62.0)).child("Active"))
                                .child(div().flex_1().child("Model"))
                                .child(div().w(px(70.0)).child("Quant"))
                                .child(div().w(px(80.0)).child("VRAM"))
                                .child(div().w(px(130.0)).child("Status"))
                                .child(div().w(px(100.0)).child("Action")),
                        )
                        .child(model_rows),
                ),
        )
}

// ---------------------------------------------------------------------------
// TRANSLATION (Images #8, #9, #10): Horizontal Tabs + Per-Provider Profiles
// (DeepL multi-account + quota bar, OpenRouter/OpenAI prompt templates, Web, Libre, NMT)
// ---------------------------------------------------------------------------
fn render_translation(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (tab, tab_profiles, selected_prof, open_dd, deepl_status, deepl_frac, pool_mode, auto_switch) = {
        let s = app.state.lock();
        let tab = s.settings_tl_tab;
        let matching: Vec<TranslatorProfile> = s
            .profiles
            .translator_profiles
            .iter()
            .filter(|p| p.tab == tab)
            .cloned()
            .collect();
        let sel = matching
            .iter()
            .find(|p| p.id == s.settings_selected_tl_profile_id)
            .cloned()
            .or_else(|| matching.first().cloned())
            .unwrap_or_else(|| s.profiles.active_translator().clone());
        (
            tab,
            matching,
            sel,
            s.open_dropdown,
            s.deepl_quota_status.clone(),
            s.deepl_quota_fraction,
            s.profiles.deepl_pool_mode.clone(),
            s.profiles.deepl_auto_switch,
        )
    };

    let prof_menu = if open_dd == Some(OpenDropdown::SettingsTlProfile) {
        let mut m = div()
            .rounded(px(6.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .p(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0));
        for p in &tab_profiles {
            let pid = p.id.clone();
            let is_sel = pid == selected_prof.id;
            m = m.child(
                div()
                    .id(SharedString::from(format!("s-tlp-{pid}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        {
                            let mut s = this.state.lock();
                            s.settings_selected_tl_profile_id = pid.clone();
                            let _ = s.profiles.set_active_translator(&pid);
                            s.open_dropdown = None;
                            s.save_all();
                        }
                        this.load_selected_settings_profiles_into_inputs(cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(14.0))
                            .rounded(px(999.0))
                            .bg(if is_sel { t.accent } else { rgba(0x00000000) }),
                    )
                    .child(div().text_xs().text_color(t.text_primary).child(p.dropdown_label())),
            );
        }
        Some(m)
    } else {
        None
    };

    let sel_id_dup = selected_prof.id.clone();
    let sel_id_del = selected_prof.id.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Horizontal Translation Provider Tabs (exact match to Images #8, #9, #10!)
        .child(
            div()
                .flex()
                .border_b_1()
                .border_color(t.border_subtle)
                .child(tl_tab_btn(t, tab, TranslatorTab::WebTranslators, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::OfflineOnnxNmt, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::LibreTranslate, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::OpenRouter, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::OpenAiCompatible, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::DeepL, cx)),
        )
        // Provider Description Card (Image #9 & #10)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_icon("translate", 15.0, t.text_primary))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(tab.label()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(match tab {
                            TranslatorTab::DeepL => "Official DeepL Free & Pro API (#74, #86). Add multiple account profiles and chain them when quota runs out.",
                            TranslatorTab::OpenRouter => "LLM-backed subtitle translation via OpenRouter. Prompt templates support {{source_language}}, {{target_language}}, and {{text}}.",
                            TranslatorTab::OpenAiCompatible => "Any OpenAI-compatible chat-completions API (OpenAI, Gemini, DeepSeek, Groq, local Ollama / llama.cpp).",
                            TranslatorTab::LibreTranslate => "Self-hosted or public LibreTranslate REST endpoint.",
                            TranslatorTab::OfflineOnnxNmt => "Local offline NLLB-200 / Opus-MT neural translation via ONNX Runtime.",
                            TranslatorTab::WebTranslators => "Google Translate, Yandex Cloud Translate (#74), MyMemory, and Bing.",
                        }),
                ),
        )
        // Per-Provider Profiles Bar (Images #9 & #10!)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(format!("{} profiles", tab.label())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            combo_trigger(
                                t,
                                selected_prof.dropdown_label(),
                                open_dd == Some(OpenDropdown::SettingsTlProfile),
                            )
                            .id("s-tl-prof-cb")
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.open_dropdown = if s.open_dropdown == Some(OpenDropdown::SettingsTlProfile) {
                                    None
                                } else {
                                    Some(OpenDropdown::SettingsTlProfile)
                                };
                                cx.notify();
                            })),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("s-tl-prof-add")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        let n = s.profiles.translator_profiles.len() + 1;
                                        let id = format!("tl-profile-{n}");
                                        let (kind, url, model) = match tab {
                                            TranslatorTab::DeepL => (
                                                TranslatorKind::DeepL,
                                                "https://api-free.deepl.com/v2/translate",
                                                "",
                                            ),
                                            TranslatorTab::OpenRouter => (
                                                TranslatorKind::LlmOpenAiCompat,
                                                "https://openrouter.ai/api/v1",
                                                "openrouter/free",
                                            ),
                                            TranslatorTab::OpenAiCompatible => (
                                                TranslatorKind::LlmOpenAiCompat,
                                                "http://localhost:11434/v1",
                                                "llama3.2",
                                            ),
                                            TranslatorTab::LibreTranslate => (
                                                TranslatorKind::LibreTranslate,
                                                "http://localhost:5000",
                                                "",
                                            ),
                                            TranslatorTab::OfflineOnnxNmt => (
                                                TranslatorKind::LocalOnnxNmt,
                                                "",
                                                "onnx-nllb-200-distilled-600m",
                                            ),
                                            TranslatorTab::WebTranslators => (
                                                TranslatorKind::Yandex,
                                                "https://translate.api.cloud.yandex.net/translate/v2/translate",
                                                "",
                                            ),
                                        };
                                        s.profiles.add_translator_profile(TranslatorProfile {
                                            id: id.clone(),
                                            name: format!("Profile #{n}"),
                                            tab,
                                            kind,
                                            base_url: url.into(),
                                            api_key: String::new(),
                                            model: model.into(),
                                            timeout_secs: 45,
                                            system_template: "Translate from {{source_language}} to {{target_language}}. Return only the translated text.".into(),
                                            user_template: "{{text}}".into(),
                                            include_in_pool: tab == TranslatorTab::DeepL,
                                            debug_logging: false,
                                        });
                                        s.settings_selected_tl_profile_id = id;
                                        s.save_all();
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                }))
                                .child(fluent_icon("plus", 12.0, t.text_primary))
                                .child("Add"),
                        )
                        .child(
                            toolbar_icon_btn(t, "copy", false)
                                .id("s-tl-prof-dup")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        if let Ok(copy) = s.profiles.duplicate_translator_profile(&sel_id_dup) {
                                            s.settings_selected_tl_profile_id = copy.id.clone();
                                            let _ = s.profiles.set_active_translator(&copy.id);
                                            s.save_all();
                                        }
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            toolbar_icon_btn(t, "trash", false)
                                .id("s-tl-prof-del")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        if let Err(e) = s.profiles.delete_translator_profile(&sel_id_del) {
                                            s.set_notice(InfoSeverity::Warning, e.to_string());
                                        } else {
                                            s.settings_selected_tl_profile_id =
                                                s.profiles.active_translator_profile_id.clone();
                                            s.save_all();
                                        }
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                })),
                        ),
                )
                .when_some(prof_menu, |d, m| d.child(m))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Add profiles here to show each model/account as its own entry in engine dropdowns."),
                )
                .child(form_row(t, "Profile name:", app.tl_prof_name_input.clone()))
                .child(form_row(t, "Base URL:", app.tl_prof_url_input.clone()))
                .child(form_row(t, "API Key:", app.tl_prof_key_input.clone()))
                .when(
                    matches!(tab, TranslatorTab::OpenRouter | TranslatorTab::OpenAiCompatible | TranslatorTab::OfflineOnnxNmt),
                    |d| d.child(form_row(t, "Model:", app.tl_prof_model_input.clone())),
                )
                .when(
                    matches!(tab, TranslatorTab::OpenRouter | TranslatorTab::OpenAiCompatible),
                    |d| d.child(form_row(t, "System template:", app.tl_prof_prompt_input.clone())),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .child(
                            fluent_btn(t, true)
                                .id("s-tl-prof-save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_tl_profile_inputs(cx);
                                    cx.notify();
                                }))
                                .child("Save Profile"),
                        ),
                ),
        )
        // DeepL Multi-Account Routing & Quota Bar (EXACTLY Image #9!)
        .when(tab == TranslatorTab::DeepL, |d| {
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Multi-Account Routing & Quota"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(div().text_xs().text_color(t.text_secondary).child("Pool mode:"))
                            .child(
                                fluent_btn(t, false)
                                    .id("deepl-pool-cycle")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.profiles.deepl_pool_mode = match s.profiles.deepl_pool_mode.as_str() {
                                            "single" => "chain".into(),
                                            "chain" => "random".into(),
                                            _ => "single".into(),
                                        };
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child(match pool_mode.as_str() {
                                        "chain" => "Smart Chain",
                                        "random" => "Smart Random",
                                        _ => "Single account (selected profile)",
                                    }),
                            )
                            .child(
                                div()
                                    .id("deepl-autoswitch")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.profiles.deepl_auto_switch = !s.profiles.deepl_auto_switch;
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child(fluent_checkbox(
                                        t,
                                        auto_switch,
                                        "Auto-switch to an account with remaining quota when limit is reached",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                fluent_btn(t, true)
                                    .id("deepl-test-conn")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_tl_profile_inputs(cx);
                                        check_deepl_quota(this);
                                        cx.notify();
                                    }))
                                    .child("Test connection"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("deepl-refresh-quota")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        check_deepl_quota(this);
                                        cx.notify();
                                    }))
                                    .child("Refresh quota"),
                            ),
                    )
                    .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(deepl_status))
                    .child(
                        div()
                            .h(px(4.0))
                            .w_full()
                            .rounded(px(999.0))
                            .bg(t.bg_control)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(deepl_frac.clamp(0.0, 1.0)))
                                    .rounded(px(999.0))
                                    .bg(t.accent),
                            ),
                    ),
            )
        })
}

fn tl_tab_btn(
    t: FluentTheme,
    current: TranslatorTab,
    target: TranslatorTab,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    pivot_tab(t, target.label(), current == target)
        .id(SharedString::from(format!("tltab-{target:?}")))
        .on_click(cx.listener(move |this, _, _, cx| {
            {
                let mut s = this.state.lock();
                s.settings_tl_tab = target;
                s.open_dropdown = None;
                if let Some(first) = s
                    .profiles
                    .translator_profiles
                    .iter()
                    .find(|p| p.tab == target)
                    .map(|p| p.id.clone())
                {
                    s.settings_selected_tl_profile_id = first;
                }
            }
            this.load_selected_settings_profiles_into_inputs(cx);
            cx.notify();
        }))
}

// ---------------------------------------------------------------------------
// STORAGE (Image #15): Multi-Color Segmented Breakdown Bar + Cleanup Rows
// ---------------------------------------------------------------------------
fn render_storage(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let paths = app.state.lock().paths.clone();
    let models_bytes = dir_size(&paths.models_dir);
    let exports_bytes = dir_size(&paths.exports_dir);
    let logs_bytes = dir_size(&paths.logs_dir);
    let config_bytes = dir_size(&paths.config_dir);
    let total = (models_bytes + exports_bytes + logs_bytes + config_bytes).max(1);

    let m_frac = (models_bytes as f32 / total as f32).max(0.02);
    let e_frac = (exports_bytes as f32 / total as f32).max(0.01);
    let l_frac = (logs_bytes as f32 / total as f32).max(0.01);

    let m_dir = paths.models_dir.clone();
    let e_dir = paths.exports_dir.clone();
    let l_dir = paths.logs_dir.clone();
    let c_dir = paths.config_dir.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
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
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(format!("Storage Usage  ·  {} total", fmt_bytes(total))),
                        )
                        .child(
                            fluent_btn(t, true)
                                .id("st-clean-caches")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let logs_dir = this.state.lock().paths.logs_dir.clone();
                                    let _ = std::fs::remove_dir_all(&logs_dir);
                                    let _ = std::fs::create_dir_all(&logs_dir);
                                    this.state.lock().set_notice(InfoSeverity::Success, "Cleaned safe log & temp caches.");
                                    cx.notify();
                                }))
                                .child("Clean Safe Caches"),
                        ),
                )
                // Multi-color horizontal breakdown bar (Image #15!)
                .child(
                    div()
                        .h(px(10.0))
                        .w_full()
                        .rounded(px(4.0))
                        .bg(t.bg_input)
                        .overflow_hidden()
                        .flex()
                        .child(div().h_full().w(relative(m_frac)).bg(rgb(0x3b82f6)))
                        .child(div().h_full().w(relative(e_frac)).bg(rgb(0x10b981)))
                        .child(div().h_full().w(relative(l_frac)).bg(rgb(0xa855f7))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(18.0))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(format!("● AI Models: {}", fmt_bytes(models_bytes)))
                        .child(format!("● Subtitle Exports: {}", fmt_bytes(exports_bytes)))
                        .child(format!("● Logs: {}", fmt_bytes(logs_bytes)))
                        .child(format!("● Config & Profiles: {}", fmt_bytes(config_bytes))),
                ),
        )
        .child(storage_row(t, "AI Models & Weights", m_dir.display().to_string(), fmt_bytes(models_bytes), "st-open-m", cx.listener(move |_, _, _, _| { let _ = open::that(&m_dir); })))
        .child(storage_row(t, "Subtitle Exports", e_dir.display().to_string(), fmt_bytes(exports_bytes), "st-open-e", cx.listener(move |_, _, _, _| { let _ = open::that(&e_dir); })))
        .child(storage_row(t, "Application Logs", l_dir.display().to_string(), fmt_bytes(logs_bytes), "st-open-l", cx.listener(move |_, _, _, _| { let _ = open::that(&l_dir); })))
        .child(storage_row(t, "Settings & Profiles JSON", c_dir.display().to_string(), fmt_bytes(config_bytes), "st-open-c", cx.listener(move |_, _, _, _| { let _ = open::that(&c_dir); })))
}

fn storage_row(
    t: FluentTheme,
    title: &str,
    path: String,
    size_str: String,
    id: &'static str,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    setting_card(
        t,
        "folder",
        title.to_string(),
        path,
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().text_xs().text_color(t.text_secondary).child(size_str))
            .child(fluent_btn(t, false).id(id).h(px(26.0)).on_click(on_open).child("Open")),
    )
}

// ---------------------------------------------------------------------------
// HARDWARE & AUDIO DEBUG (Image #16 + Issue #81)
// ---------------------------------------------------------------------------
fn render_hardware_debug(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (snap, devs) = {
        let s = app.state.lock();
        (s.telemetry_snapshot.clone(), s.audio_devices.clone())
    };

    let mut dev_rows = div().flex().flex_col();
    for (i, d) in devs.iter().enumerate() {
        dev_rows = dev_rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .text_xs()
                .child(div().w(px(30.0)).text_color(t.text_muted).child(format!("{}", i + 1)))
                .child(div().flex_1().text_color(t.text_primary).child(d.name.clone()))
                .child(div().w(px(120.0)).text_color(t.accent).child(format!("{:?}", d.kind)))
                .child(
                    div()
                        .w(px(80.0))
                        .text_color(t.text_secondary)
                        .child(d.sample_rate.map(|r| format!("{r} Hz")).unwrap_or_else(|| "—".into())),
                )
                .child(
                    div()
                        .w(px(60.0))
                        .text_color(t.text_secondary)
                        .child(d.channels.map(|c| format!("{c} ch")).unwrap_or_else(|| "—".into())),
                )
                .child(
                    div()
                        .w(px(60.0))
                        .text_color(if d.is_default { t.success } else { t.text_muted })
                        .child(if d.is_default { "Yes" } else { "No" }),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("GPU & Compute Verification (#81)"))
                        .child(
                            fluent_btn(t, false)
                                .id("hw-refresh")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().refresh_hardware();
                                    cx.notify();
                                }))
                                .child(fluent_icon("refresh", 12.0, t.text_primary))
                                .child("Refresh"),
                        ),
                )
                .child(div().text_xs().text_color(t.accent).child(snap.status_pill_text()))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!(
                            "CPU: {} ({} threads) • RAM: {:.1}/{:.1} GB • Note: Windows Task Manager's default 3D graph often shows ~2% when CUDA/Compute is active.",
                            snap.cpu_brand,
                            snap.cpu_cores,
                            snap.ram_used_mb as f32 / 1024.0,
                            snap.ram_total_mb as f32 / 1024.0
                        )),
                ),
        )
        .child(
            group_box(t)
                .p(px(0.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child(div().w(px(30.0)).child("#"))
                        .child(div().flex_1().child("Connected Audio Device"))
                        .child(div().w(px(120.0)).child("Mode"))
                        .child(div().w(px(80.0)).child("Rate"))
                        .child(div().w(px(60.0)).child("Ch"))
                        .child(div().w(px(60.0)).child("Default")),
                )
                .child(dev_rows),
        )
}

// ---------------------------------------------------------------------------
// Remaining Clean Settings Sections (General, Appearance, AudioVad, Tts, Proxy, Hotkeys, Overlays, IPC)
// ---------------------------------------------------------------------------
fn render_general(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let cfg = app.state.lock().config.clone();
    let cfg_path = app.state.lock().paths.config_file();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("General"))
        .child(setting_card(
            t,
            "sliders",
            "Hallucination & Repetition Filter (#83, #89)",
            "Filter common silence hallucinations and deduplicate looped phrases in Rust.",
            div()
                .id("gen-halluc")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.enable_hallucination_filter = !s.config.enable_hallucination_filter;
                    s.config.enable_repetition_removal = s.config.enable_hallucination_filter;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.enable_hallucination_filter)),
        ))
        .child(setting_card(
            t,
            "folder",
            "Configuration File",
            cfg_path.display().to_string(),
            fluent_btn(t, false)
                .id("gen-open-cfg")
                .on_click(cx.listener(move |this, _, _, _| {
                    this.state.lock().save_all();
                    let _ = open::that(&cfg_path);
                }))
                .child("Open config.json"),
        ))
}

fn render_appearance(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let cfg = app.state.lock().config.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Appearance"))
        .child(setting_card(
            t,
            "sliders",
            "Theme Mode",
            "Switch between Dark Charcoal (Screen Translate) and Light Fluent themes.",
            fluent_btn(t, false)
                .id("app-theme-btn")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.theme = match s.config.theme {
                        ThemeMode::Dark | ThemeMode::System => ThemeMode::Light,
                        ThemeMode::Light => ThemeMode::Dark,
                    };
                    s.save_all();
                    cx.notify();
                }))
                .child(format!("{:?}", cfg.theme)),
        ))
        .child(setting_card(
            t,
            "overlay",
            "Windows 11 Mica Backdrop",
            "Apply native DWM Mica material on Windows 11 builds >= 22621.",
            div()
                .id("app-mica-btn")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.enable_mica_backdrop = !s.config.enable_mica_backdrop;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.enable_mica_backdrop)),
        ))
}

fn render_audio_vad(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let vad = app.state.lock().config.audio.vad.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Audio & VAD"))
        .child(setting_card(
            t,
            "mic",
            "Strict 512-Sample Framed VAD Gate (#96)",
            format!(
                "Threshold: {:.2} • Energy gate: {:.0} dB • Max segment: {}s",
                vad.threshold, vad.energy_gate_db, vad.max_segment_secs
            ),
            div()
                .id("aud-vad-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.audio.vad.enabled = !s.config.audio.vad.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, vad.enabled)),
        ))
}

fn render_tts_s2s(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let (s2s, tts_profiles, active_id) = {
        let s = app.state.lock();
        (
            s.config.s2s.clone(),
            s.profiles.tts_profiles.clone(),
            s.profiles.active_tts_profile_id.clone(),
        )
    };
    let mut rows = div().flex().flex_col().gap(px(6.0));
    for p in tts_profiles {
        let pid = p.id.clone();
        let active = pid == active_id;
        rows = rows.child(setting_card(
            t,
            "headphones",
            p.name,
            format!("Model: {} • Voice: {}", p.model_id, p.voice),
            fluent_btn(t, active)
                .id(SharedString::from(format!("tts-sel-{pid}")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.profiles.active_tts_profile_id = pid.clone();
                    s.save_all();
                    cx.notify();
                }))
                .child(if active { "Active" } else { "Select" }),
        ));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("TTS & Speech-to-Speech (#65)"))
        .child(setting_card(
            t,
            "speaker",
            "Enable Live Speech-to-Speech Output",
            format!("Speed: {:.1}x • Output: {}", s2s.speed, s2s.output_device.as_deref().unwrap_or("System Default")),
            div()
                .id("set-s2s-en")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.s2s.enabled = !s.config.s2s.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, s2s.enabled)),
        ))
        .child(rows)
}

fn render_proxy(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let cfg = app.state.lock().config.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Proxy & Mirrors"))
        .child(setting_card(
            t,
            "globe",
            "HuggingFace Download Mirror",
            format!("Current: {}", cfg.huggingface_mirror),
            fluent_btn(t, false)
                .id("prx-mirror-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.huggingface_mirror = if s.config.huggingface_mirror.contains("hf-mirror") {
                        "https://huggingface.co".into()
                    } else {
                        "https://hf-mirror.com".into()
                    };
                    s.save_all();
                    cx.notify();
                }))
                .child("Toggle HF Mirror"),
        ))
}

fn render_hotkeys(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let hk = app.state.lock().config.shortcuts.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Global Hotkeys"))
        .child(setting_card(
            t,
            "keyboard",
            "Enable Global Keyboard Shortcuts",
            format!(
                "Record: {} • Overlay: {} • Clear Subtitles (#85): {} • Click-Through: {}",
                hk.toggle_record, hk.toggle_overlay, hk.clear_subtitles, hk.toggle_click_through
            ),
            div()
                .id("hk-enable")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.shortcuts.enabled = !s.config.shortcuts.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, hk.enabled)),
        ))
}

fn render_overlays(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let ov = app.state.lock().config.overlay.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Subtitle Overlay"))
        .child(setting_card(
            t,
            "pin",
            "Always On Top",
            "Keep detached floating subtitle windows above games & fullscreen media.",
            div()
                .id("ov-set-top")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.always_on_top = !s.config.overlay.always_on_top;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.always_on_top)),
        ))
        .child(setting_card(
            t,
            "overlay",
            "Click-Through Overlay",
            "Let mouse clicks pass straight through the floating subtitle window.",
            div()
                .id("ov-set-ct")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.click_through = !s.config.overlay.click_through;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.click_through)),
        ))
}

fn render_ipc(app: &mut SpeechTranslateApp, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let ipc = app.state.lock().config.ipc.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("IPC & OBS Browser Source Bridge"))
        .child(setting_card(
            t,
            "terminal",
            "Local IPC Server (stctl CLI)",
            format!("Named Pipe / Socket: {}", ipc.socket_name),
            div()
                .id("ipc-en")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.ipc.enabled = !s.config.ipc.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ipc.enabled)),
        ))
        .child(setting_card(
            t,
            "overlay",
            "OBS Browser Source SSE Caption Bridge",
            format!("http://127.0.0.1:{}/", ipc.obs_bridge_port),
            div()
                .id("obs-en")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.ipc.enable_obs_http_bridge = !s.config.ipc.enable_obs_http_bridge;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ipc.enable_obs_http_bridge)),
        ))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
fn form_row(t: FluentTheme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child(label.to_string()))
        .child(div().flex_1().child(control))
}

fn switch_asr_tab(app: &mut SpeechTranslateApp, tab: AsrBackendTab, cx: &mut Context<SpeechTranslateApp>) {
    {
        let mut s = app.state.lock();
        s.settings_asr_tab = tab;
        s.open_dropdown = None;
        if let Some(first) = s
            .profiles
            .asr_profiles
            .iter()
            .find(|p| p.backend == tab)
            .map(|p| p.id.clone())
        {
            s.settings_selected_asr_profile_id = first;
        }
    }
    app.load_selected_settings_profiles_into_inputs(cx);
    cx.notify();
}

fn import_local_model_dialog(app: &SpeechTranslateApp) {
    if let Some(path) = rfd::FileDialog::new()
        .set_title("Import Local Model Weights (.bin, .gguf, .onnx)")
        .add_filter("Model Weights", &["bin", "gguf", "onnx"])
        .pick_file()
    {
        let fname = path
            .file_stem()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or_else(|| "local-model".into());
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let runtime = if ext == "onnx" {
            ModelRuntime::OnnxSenseVoice
        } else {
            ModelRuntime::WhisperCpp
        };
        let mut s = app.state.lock();
        let id = format!("local-{fname}");
        let spec = ModelSpec {
            id: id.clone(),
            display_name: format!("Local · {fname}"),
            description: format!("Imported from {}", path.display()),
            kind: ModelKind::Asr,
            runtime,
            quantization: Quantization::Custom("Local".into()),
            source: ModelSource::LocalPath {
                path: path.display().to_string(),
            },
            sha256: None,
            size_mb: (std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) / (1024 * 1024)) as u32,
            vram_mb: 0,
            languages: vec!["multilingual".into()],
            supports_translate_to_en: true,
            supports_word_timestamps: true,
            supports_streaming: false,
            params: ModelInferenceParams::default(),
            is_user_defined: true,
            is_modified: false,
            tags: vec!["local".into()],
        };
        let _ = s.registry.add_custom_model(spec);
        s.set_notice(InfoSeverity::Success, format!("Imported local model '{id}'"));
    }
}

fn start_model_download(app: &SpeechTranslateApp, model_id: &str) {
    let (spec, dest_dir, mirror, rt) = {
        let mut s = app.state.lock();
        let Some(item) = s.registry.get(model_id) else {
            return;
        };
        let dest = s.registry.model_dir_for(&item.spec);
        let mirror = s.config.huggingface_mirror.clone();
        let rt = s.tokio_rt.clone();
        let cancel = CancellationToken::new();
        s.download_cancels.insert(model_id.to_string(), cancel);
        s.set_notice(InfoSeverity::Info, format!("Downloading {}...", item.spec.display_name));
        (item.spec, dest, mirror, rt)
    };

    let state = app.state.clone();
    let cancel = state.lock().download_cancels.get(model_id).cloned().unwrap_or_default();

    rt.spawn(async move {
        let downloader = ModelDownloader::new(mirror);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let state_rx = state.clone();
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                let mut s = state_rx.lock();
                match ev {
                    DownloadEvent::Progress(p) => {
                        s.active_downloads.insert(p.model_id.clone(), p);
                        s.notify_ui();
                    }
                    DownloadEvent::Completed { model_id, path } => {
                        s.active_downloads.remove(&model_id);
                        s.download_cancels.remove(&model_id);
                        s.set_notice(InfoSeverity::Success, format!("Downloaded '{model_id}' → {}", path.display()));
                    }
                    DownloadEvent::Failed { model_id, error } => {
                        s.active_downloads.remove(&model_id);
                        s.download_cancels.remove(&model_id);
                        s.set_notice(InfoSeverity::Error, format!("Download failed: {error}"));
                    }
                    DownloadEvent::Cancelled { model_id } => {
                        s.active_downloads.remove(&model_id);
                        s.download_cancels.remove(&model_id);
                        s.set_notice(InfoSeverity::Warning, format!("Cancelled '{model_id}'"));
                    }
                }
            }
        });
        let _ = downloader.download_model(&spec, &dest_dir, cancel, Some(tx)).await;
    });
}

fn check_deepl_quota(app: &SpeechTranslateApp) {
    let (key, rt) = {
        let s = app.state.lock();
        let sel = s.settings_selected_tl_profile_id.clone();
        let k = s
            .profiles
            .translator_profiles
            .iter()
            .find(|p| p.id == sel)
            .map(|p| p.api_key.clone())
            .filter(|k| !k.trim().is_empty())
            .unwrap_or_else(|| s.config.translator.deepl_api_key.clone());
        (k, s.tokio_rt.clone())
    };
    let state = app.state.clone();
    if key.trim().is_empty() {
        state.lock().deepl_quota_status = "Enter a DeepL API key first.".into();
        return;
    }
    rt.spawn(async move {
        let url = if key.trim().ends_with(":fx") {
            "https://api-free.deepl.com/v2/usage"
        } else {
            "https://api.deepl.com/v2/usage"
        };
        let client = reqwest::Client::new();
        match client
            .get(url)
            .header("Authorization", format!("DeepL-Auth-Key {}", key.trim()))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    let used = json.get("character_count").and_then(|v| v.as_u64()).unwrap_or(0);
                    let limit = json.get("character_limit").and_then(|v| v.as_u64()).unwrap_or(500_000).max(1);
                    let frac = used as f32 / limit as f32;
                    let mut s = state.lock();
                    s.deepl_quota_fraction = frac;
                    s.deepl_quota_status = format!(
                        "DeepL Quota: {used} / {limit} chars ({:.1}% used · {} remaining)",
                        frac * 100.0,
                        limit.saturating_sub(used)
                    );
                    s.notify_ui();
                }
            }
            Ok(resp) => {
                let mut s = state.lock();
                s.deepl_quota_status = format!("DeepL connection error: HTTP {}", resp.status());
                s.notify_ui();
            }
            Err(e) => {
                let mut s = state.lock();
                s.deepl_quota_status = format!("Network error: {e}");
                s.notify_ui();
            }
        }
    });
}

fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut sum = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            sum += dir_size(&e.path());
        }
    }
    sum
}

fn fmt_bytes(b: u64) -> String {
    if b >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", b as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else if b >= 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}
