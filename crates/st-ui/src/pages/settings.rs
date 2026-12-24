use super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::{settings_extra, settings_more};
use crate::state::{InfoSeverity, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{
    AsrBackendTab, AsrEngineProfile, ComputeDevice, ModelInferenceParams, ModelKind, ModelRuntime,
    ModelSource, ThemeMode, TranslatorKind, TranslatorProfile, TranslatorTab,
    VoicePreprocessingConfig, VoicePreprocessingPreset, languages_for_asr_model,
    languages_for_asr_runtime, languages_for_translator,
};
use st_models::{DownloadEvent, InstalledState, ModelDownloader};
use st_translate::FREE_WEB_PROVIDERS;
use std::path::Path;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Collapsible, auto-collapsing nested-sidebar Settings page.
pub fn render_settings_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let section = app.state.lock().settings_section;
    let sb_w = app.animator.settings_sidebar_w.value();
    let show_labels = sb_w > 100.0;
    let sec_p = app.animator.settings_enter.value();
    let sec_slide = (1.0 - sec_p) * 6.0;

    let sidebar_inner = div()
        .id("settings-nav-scroll")
        .track_scroll(&app.settings_nav_scroll_handle)
        .size_full()
        .p(px(6.0))
        .pr(px(12.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .overflow_y_scroll()
        .child(
            div()
                .flex_shrink_0()
                .h(px(30.0))
                .px(if show_labels { px(8.0) } else { px(0.0) })
                .flex()
                .items_center()
                .justify_between()
                .when(!show_labels, |d| d.justify_center())
                .when(show_labels, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Settings"),
                    )
                })
                .child(
                    guarded_icon_btn(
                        t,
                        "settings-sb-toggle",
                        if app.settings_sidebar_collapsed {
                            "chevrons-right"
                        } else {
                            "chevrons-left"
                        },
                        false,
                        ActionGuard::ready(if app.settings_sidebar_collapsed {
                            "Expand Settings sidebar"
                        } else {
                            "Collapse Settings sidebar"
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.toggle_settings_sidebar(cx);
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                ),
        )
        .when(show_labels, |d| {
            d.child(
                div()
                    .px_1()
                    .py_1()
                    .flex_shrink_0()
                    .child(app.settings_search_input.clone()),
            )
        });
    let mut sidebar_inner = sidebar_inner;
    let query = if show_labels {
        app.settings_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase()
    } else {
        String::new()
    };
    let sections = [
        ("CORE", SettingsSection::General, "settings", "General"),
        (
            "CORE",
            SettingsSection::Startup,
            "zap",
            "Startup & permissions",
        ),
        ("CORE", SettingsSection::Appearance, "sliders", "Appearance"),
        ("CORE", SettingsSection::Sound, "speaker", "Sound"),
        (
            "CORE",
            SettingsSection::Animations,
            "sparkles",
            "Animations",
        ),
        ("CORE", SettingsSection::AudioVad, "mic", "Audio & VAD"),
        (
            "SPEECH & MODELS",
            SettingsSection::Transcription,
            "mic",
            "Transcription",
        ),
        (
            "SPEECH & MODELS",
            SettingsSection::SpeechAsr,
            "waveform",
            "STT / ASR",
        ),
        (
            "SPEECH & MODELS",
            SettingsSection::KeyOverrides,
            "sliders",
            "Key Overrides",
        ),
        (
            "SPEECH & MODELS",
            SettingsSection::HallucinationFilters,
            "shield",
            "Filters",
        ),
        (
            "TRANSLATION & TTS",
            SettingsSection::Translation,
            "translate",
            "Translation",
        ),
        (
            "TRANSLATION & TTS",
            SettingsSection::TtsS2s,
            "headphones",
            "TTS / S2S",
        ),
        ("NETWORK", SettingsSection::Proxy, "globe", "Proxy"),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::Hotkeys,
            "keyboard",
            "Hotkeys",
        ),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::Overlays,
            "overlay",
            "Subtitle Overlay",
        ),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::OverlayToolbar,
            "layout",
            "Overlay Toolbar",
        ),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::IpcBridge,
            "terminal",
            "IPC & OBS Bridge",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::Performance,
            "gauge",
            "Performance",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::Storage,
            "storage",
            "Storage",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::BackupImport,
            "save",
            "Backup & Import",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::Logging,
            "terminal",
            "Logging",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::HardwareDebug,
            "cpu",
            "Hardware & Audio",
        ),
    ];
    let mut prior = "";
    for &(group, target, icon, title) in &sections {
        if show_labels && group != prior {
            sidebar_inner = sidebar_inner.child(section_label(t, group));
        }
        prior = group;
        sidebar_inner = sidebar_inner.child(settings_nav_item(
            t,
            section,
            target,
            icon,
            title,
            show_labels,
            cx,
        ));
    }
    let sidebar = div()
        .relative()
        .w(px(sb_w))
        .h_full()
        .flex_shrink_0()
        .bg(t.bg_window)
        .border_r_1()
        .border_color(t.border_subtle)
        .child(sidebar_inner)
        .child(fluent_v_scrollbar(t, &app.settings_nav_scroll_handle));

    let content = if !query.is_empty() {
        super::settings_search::results(app, t, &query, &sections, cx)
    } else {
        match section {
            SettingsSection::General => render_general(app, t, cx),
            SettingsSection::Transcription => render_transcription(app, t, cx),
            SettingsSection::Logging => render_logging(app, t, cx),
            SettingsSection::Startup => render_startup(app, t, cx),
            SettingsSection::Appearance => render_appearance(app, t, cx),
            SettingsSection::Sound => settings_more::render_sound_settings(app, t, cx),
            SettingsSection::Animations => settings_extra::render_animations_settings(app, t, cx),
            SettingsSection::AudioVad => render_audio_vad(app, t, cx),
            SettingsSection::SpeechAsr => render_speech_asr(app, t, cx),
            SettingsSection::KeyOverrides => {
                settings_more::render_key_overrides_settings(app, t, cx)
            }
            SettingsSection::HallucinationFilters => {
                settings_extra::render_hallucination_filters_settings(app, t, cx)
            }
            SettingsSection::Translation => render_translation(app, t, cx),
            SettingsSection::TtsS2s => settings_more::render_tts_studio_settings(app, t, cx),
            SettingsSection::Proxy => settings_more::render_proxy_settings(app, t, cx),
            SettingsSection::Hotkeys => render_hotkeys(app, t, cx),
            SettingsSection::Overlays => render_overlays(app, t, cx),
            SettingsSection::OverlayToolbar => {
                settings_extra::render_overlay_toolbar_settings(app, t, cx)
            }
            SettingsSection::IpcBridge => render_ipc(app, t, cx),
            SettingsSection::Performance => settings_extra::render_performance_settings(app, t, cx),
            SettingsSection::Storage => render_storage(app, t, cx),
            SettingsSection::BackupImport => {
                super::backup_ui::render_backup_import_settings(app, t, cx)
            }
            SettingsSection::HardwareDebug => render_hardware_debug(app, t, cx),
        }
    };

    div()
        .size_full()
        .flex()
        .overflow_hidden()
        .child(sidebar)
        .child(
            div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .child(
                    div()
                        .id("settings-body-scroll")
                        .track_scroll(&app.settings_scroll_handle)
                        .size_full()
                        .overflow_scroll()
                        .opacity(0.4 + 0.6 * sec_p)
                        .pt(px(16.0 + sec_slide))
                        .pl(px(16.0))
                        .pr(px(22.0))
                        .pb(px(24.0))
                        .child(content.min_w(px(720.0))),
                )
                .child(fluent_v_scrollbar(t, &app.settings_scroll_handle))
                .child(fluent_h_scrollbar(t, &app.settings_scroll_handle)),
        )
}

fn settings_nav_item(
    t: FluentTheme,
    current: SettingsSection,
    target: SettingsSection,
    icon_name: &str,
    label: &str,
    show_label: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let active = current == target;
    let item = div()
        .id(SharedString::from(format!("snav-{target:?}")))
        .relative()
        .flex_shrink_0()
        .h(px(30.0))
        .px(if show_label { px(10.0) } else { px(0.0) })
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .when(show_label, |d| d.justify_start().gap(px(8.0)))
        .cursor_pointer()
        .when(active, |d| d.bg(t.bg_control))
        .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff08))))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings_search_input
                .update(cx, |i, cx| i.set_value("", cx));
            this.navigate_to_settings_section(target, cx);
        }))
        .child(fluent_icon(
            icon_name,
            14.0,
            if active {
                t.text_primary
            } else {
                t.text_secondary
            },
        ))
        .when(show_label, |d| {
            d.child(
                div()
                    .text_xs()
                    .whitespace_nowrap()
                    .text_color(if active {
                        t.text_primary
                    } else {
                        t.text_secondary
                    })
                    .child(label.to_string()),
            )
        })
        // Positioned absolutely on the left edge so active state NEVER shifts/pads icon or text
        .when(active, |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(1.0))
                    .top(px(8.0))
                    .w(px(3.0))
                    .h(px(14.0))
                    .rounded(px(999.0))
                    .bg(t.accent),
            )
        });
    if !show_label {
        with_fluent_tooltip(item, t, label.to_string(), false)
    } else {
        item
    }
}

// ---------------------------------------------------------------------------
// SPEECH & ASR (Images #11, #12, #13): Provider Tabs + 3-Step Stepper +
// Compute Toggle + Per-Engine Profiles + Models Table + Inference Params
// ---------------------------------------------------------------------------
fn model_language_summary(
    spec: &st_core::ModelSpec,
    cache: &st_core::LanguageCache,
) -> (String, String) {
    let source_langs = if spec.runtime == ModelRuntime::WhisperCpp
        && spec.languages.iter().any(|l| l == "multilingual")
    {
        return (
            "Multilingual".into(),
            "Multilingual Whisper checkpoint (99–100 languages)".into(),
        );
    } else if let Some(saved) = cache.cached_model_languages(spec) {
        saved
            .languages
            .iter()
            .filter(|l| l.code != "auto")
            .map(|l| l.code.clone())
            .collect::<Vec<_>>()
    } else {
        spec.languages.clone()
    };
    if source_langs.iter().any(|l| l == "multilingual") {
        return ("Multilingual".into(), "Multilingual speech model".into());
    }
    if source_langs.iter().any(|l| l == "universal") {
        return ("All".into(), "Language-independent model".into());
    }
    let mut codes = source_langs
        .iter()
        .filter_map(|tag| st_core::lang_cache::normalized_language_code(tag))
        .collect::<Vec<_>>();
    codes.sort();
    codes.dedup();
    if codes.is_empty() {
        return (
            "—".into(),
            "Language list not specified by source metadata".into(),
        );
    }
    let names = codes.iter().map(|c| cache.name_for(c)).collect::<Vec<_>>();
    let full = names.join(", ");
    let compact = if codes.len() == 1 {
        names[0].clone()
    } else if codes.len() <= 3 {
        codes
            .iter()
            .map(|c| c.to_ascii_uppercase())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        format!("{} langs", codes.len())
    };
    (compact, full)
}

fn model_search_url(tab: AsrBackendTab) -> Option<&'static str> {
    Some(match tab {
        AsrBackendTab::WhisperCpp => "https://huggingface.co/models?search=whisper.cpp",
        AsrBackendTab::OnnxLocal => "https://huggingface.co/models?search=sherpa-onnx",
        AsrBackendTab::Qwen => "https://huggingface.co/models?search=Qwen3-ASR&library=safetensors",
        AsrBackendTab::Trit => "https://huggingface.co/models?author=handy-computer&search=gguf",
        AsrBackendTab::Kyutai => "https://huggingface.co/models?author=kyutai&search=candle",
        AsrBackendTab::CloudOpenAi => return None,
    })
}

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
        has_tab_profile,
        models,
        downloads,
        models_dir,
        lang_cache,
        models_page,
        model_scope,
        model_lang_filter,
        lang_page,
        cloud_testing,
        cloud_status,
        whisper_rt_installed,
        whisper_gpu_installed,
        onnx_rt_installed,
        trit_rt_installed,
        kyutai_cpu_installed,
        kyutai_gpu_installed,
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
        let sel_opt = matching
            .iter()
            .find(|p| p.id == s.settings_selected_asr_profile_id)
            .cloned()
            .or_else(|| matching.first().cloned());
        let has_tab_profile = sel_opt.is_some();
        let sel = sel_opt.unwrap_or_else(|| AsrEngineProfile {
            id: String::new(),
            name: String::new(),
            backend: tab,
            model_id: tab.default_model().into(),
            base_url: String::new(),
            api_key: String::new(),
            remote_model: String::new(),
            params: ModelInferenceParams {
                device: if tab == AsrBackendTab::WhisperCpp {
                    ComputeDevice::Gpu
                } else {
                    ComputeDevice::Cpu
                },
                ..Default::default()
            },
            enable_vad: true,
            enable_forced_alignment: false,
            enable_diarization: false,
            preprocessing: VoicePreprocessingConfig::default(),
            hallucination_pack_ids: vec!["base-filter".into()],
            verified: false,
            runtime_pack_id: String::new(),
        });

        let filtered = s.registry.list_matching(|spec| match tab {
            AsrBackendTab::WhisperCpp => {
                spec.runtime == ModelRuntime::WhisperCpp
                    || spec.kind == ModelKind::Vad
                    || spec.kind == ModelKind::Alignment
                    || spec.kind == ModelKind::Diarization
            }
            AsrBackendTab::Qwen | AsrBackendTab::Trit | AsrBackendTab::Kyutai => {
                matches!(spec.runtime, st_core::ModelRuntime::RustAsr(engine)
                    if tab.engine().is_some_and(|e| e.family() == engine.family())
                        && (engine != st_core::RustEngine::Qwen
                            || st_models::RuntimePackId::Speech(engine).has_official_prebuilt()
                            || s.rust_runtimes.contains_key(&engine)
                            || sel.model_id == spec.id))
            }
            AsrBackendTab::OnnxLocal => {
                spec.runtime.is_onnx_asr()
                    || matches!(
                        spec.kind,
                        ModelKind::Vad | ModelKind::Alignment | ModelKind::Diarization
                    )
            }
            AsrBackendTab::CloudOpenAi => false,
        });

        let whisper_installed = s.whisper_runtime_ready();
        let whisper_gpu = s.runtime_packs.iter().any(|p| {
            matches!(
                p.id.as_str(),
                "whisper-cuda" | "whisper-vulkan" | "whisper-metal"
            ) && p.ready
        });
        let onnx_installed = s.onnx_asr_ready(&sel.params);
        let trit_installed = s.rust_runtimes.contains_key(&st_core::RustEngine::Trit);
        let kyutai_cpu = s.rust_runtimes.contains_key(&st_core::RustEngine::Kyutai);
        let kyutai_gpu = s.kyutai.gpu_ready;
        let active_ready = s.asr_readiness_reason().is_none();
        let active_lbl = if let Some(active) = s.profiles.active_asr() {
            if active_ready {
                active.dropdown_label()
            } else {
                format!("{} (Not ready)", active.name)
            }
        } else {
            "No ASR profile yet".into()
        };

        (
            tab,
            active_lbl,
            matching,
            sel,
            has_tab_profile,
            filtered,
            s.active_downloads.clone(),
            s.paths.models_dir.clone(),
            s.lang_cache.clone(),
            s.models_table_page,
            s.model_list_scope,
            s.model_lang_filter.clone(),
            s.model_lang_page,
            s.cloud_asr_testing,
            s.cloud_asr_test_status.clone(),
            whisper_installed,
            whisper_gpu,
            onnx_installed,
            trit_installed,
            kyutai_cpu,
            kyutai_gpu,
        )
    };

    let (refreshing, catalog_label) = {
        let s = app.state.lock();
        let key = tab.default_model();
        (
            s.catalog_loading.contains(key),
            s.catalog_status
                .get(key)
                .cloned()
                .unwrap_or_else(|| "Built-in list".to_owned()),
        )
    };
    let _ = (
        whisper_gpu_installed,
        onnx_rt_installed,
        trit_rt_installed,
        kyutai_cpu_installed,
        kyutai_gpu_installed,
    );
    let asr_prof_opts: Vec<DropdownOption> = tab_profiles
        .iter()
        .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == selected_prof.id))
        .collect();

    // Build searchable Language filter options from all models on the active tab
    let mut available_lang_codes = std::collections::BTreeSet::<String>::new();
    let mut has_multilingual = false;
    for item in &models {
        let spec = &item.spec;
        let cached = lang_cache.cached_model_languages(spec).map(|r| {
            r.languages
                .iter()
                .map(|l| l.code.clone())
                .collect::<Vec<_>>()
        });
        let tags = cached.as_deref().unwrap_or(&spec.languages);
        for tag in tags {
            if tag == "multilingual" {
                has_multilingual = true;
            } else if let Some(code) = st_core::lang_cache::normalized_language_code(tag)
                && code != "auto"
            {
                available_lang_codes.insert(code);
            }
        }
    }
    let mut lang_filter_entries: Vec<(String, String)> = available_lang_codes
        .into_iter()
        .map(|code| {
            let name = lang_cache.name_for(&code);
            (code, name)
        })
        .collect();
    lang_filter_entries.sort_by(|a, b| a.1.cmp(&b.1));
    let mut model_lang_filter_opts = vec![DropdownOption::simple(
        "all",
        "All languages",
        model_lang_filter == "all",
    )];
    if has_multilingual {
        model_lang_filter_opts.push(DropdownOption::simple(
            "multilingual",
            "Multilingual",
            model_lang_filter == "multilingual",
        ));
    }
    for (code, name) in &lang_filter_entries {
        model_lang_filter_opts.push(DropdownOption::simple(
            code.clone(),
            format!("{name} ({})", code.to_uppercase()),
            model_lang_filter.eq_ignore_ascii_case(code),
        ));
    }
    let model_lang_filter_label = if model_lang_filter == "all" {
        "All languages".to_string()
    } else if model_lang_filter == "multilingual" {
        "Multilingual".to_string()
    } else {
        lang_cache.name_for(&model_lang_filter)
    };
    let model_scope_opts: Vec<DropdownOption> = crate::state::ModelListScope::ALL
        .into_iter()
        .map(|sc| DropdownOption::simple(sc.id(), sc.label(), sc == model_scope))
        .collect();

    // Paginated Models Table (10 per page)
    let models_per_page = 10usize;
    let search = app.model_search_query.clone();
    let query = search.as_str();
    let matches: Vec<_> = models
        .iter()
        .filter(|item| {
            let spec = &item.spec;
            let scope_ok = match model_scope {
                crate::state::ModelListScope::All => true,
                crate::state::ModelListScope::Recommended => {
                    spec.tags.iter().any(|t| t == "recommended")
                        || spec.id == selected_prof.model_id
                        || item.state.is_ready()
                        || spec.is_user_defined
                }
                crate::state::ModelListScope::Installed => item.state.is_ready(),
                crate::state::ModelListScope::Custom => spec.is_user_defined,
            };
            if !scope_ok {
                return false;
            }
            if model_lang_filter != "all" {
                let cached = lang_cache
                    .cached_model_languages(spec)
                    .map(|r| r.languages.iter().map(|l| l.code.clone()).collect::<Vec<_>>());
                let tags = cached.as_deref().unwrap_or(&spec.languages);
                let is_multi = tags.iter().any(|t| t == "multilingual" || t == "universal");
                let lang_ok = if model_lang_filter == "multilingual" {
                    is_multi
                } else {
                    is_multi
                        || tags.iter().any(|t| {
                            st_core::lang_cache::normalized_language_code(t)
                                .is_some_and(|c| c.eq_ignore_ascii_case(&model_lang_filter))
                        })
                };
                if !lang_ok {
                    return false;
                }
            }
            if let Some(name) = query.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                return spec.display_name.to_lowercase() == name;
            }
            if query.is_empty() {
                return true;
            }
            let (lang_short, lang_full) = model_language_summary(spec, &lang_cache);
            spec.id.contains(query)
                || spec.display_name.to_lowercase().contains(query)
                || lang_short.to_lowercase().contains(query)
                || lang_full.to_lowercase().contains(query)
                || matches!(&spec.source, ModelSource::HuggingFace { repo_id, .. } if repo_id.to_lowercase().contains(query))
        })
        .collect();
    let total_models = matches.len();
    let total_model_pages = total_models.div_ceil(models_per_page).max(1);
    let safe_models_page = models_page.min(total_model_pages - 1);
    let m_start = safe_models_page * models_per_page;
    let m_end = (m_start + models_per_page).min(total_models);

    let models_cols = app.columns.table(
        "models",
        1,
        [
            (58., 44.),
            (0., 156.),
            (108., 74.),
            (64., 48.),
            (72., 54.),
            (72., 56.),
            (100., 68.),
            (128., 112.),
        ],
    );
    let mut model_rows = div().flex().flex_col();
    for item in &matches[m_start..m_end] {
        let spec = &item.spec;
        let mid = spec.id.clone();
        let is_bound = selected_prof.model_id == spec.id;
        let dl = downloads.get(&spec.id).cloned();
        let vram_note = if matches!(
            spec.runtime,
            ModelRuntime::RustAsr(st_core::RustEngine::Qwen)
        ) {
            "CPU only".to_owned()
        } else if let Some(gb) = super::recommendations::whisper_reference(&spec.id) {
            format!("~{gb} GB")
        } else if spec.vram_mb > 0 {
            format!("~{} MB", spec.vram_mb)
        } else {
            "—".to_string()
        };

        let fixed_cpu = matches!(
            spec.runtime,
            ModelRuntime::RustAsr(st_core::RustEngine::Qwen)
        );
        let mid_use = mid.clone();
        let mid_dl = mid.clone();
        let mid_cancel = mid.clone();
        let mid_del = mid.clone();
        let mid_edit = mid.clone();
        let mid_rm = mid.clone();
        let is_custom = spec.is_user_defined;
        let source_url_opt = spec.source_web_url();
        let source_sub_lbl = match &spec.source {
            ModelSource::HuggingFace { repo_id, .. } => format!("Hugging Face · {repo_id}"),
            ModelSource::DirectUrl { .. } => "Direct download".to_string(),
            ModelSource::LocalPath { .. } => "Local files".to_string(),
            ModelSource::CloudApi {
                remote_model_name, ..
            } => format!("API · {remote_model_name}"),
        };
        let (lang_short, lang_full) = model_language_summary(spec, &lang_cache);
        let spec_for_edit = spec.clone();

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
                        .w(models_cols.width(0)).flex_shrink_0()
                        .when(spec.kind != ModelKind::Asr, |d|d.text_color(t.text_muted).child("Helper"))
                        .when(spec.kind == ModelKind::Asr, |d|d.cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            let sel_id = s.settings_selected_asr_profile_id.clone();
                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel_id && x.backend == tab) {
                                p.model_id = mid_use.clone();
                                if fixed_cpu {p.params.device=ComputeDevice::Cpu;}
                                s.model_lang_page = 0;
                                s.ensure_source_language();
                                s.save_all();
                            } else {
                                s.set_notice(
                                    InfoSeverity::Info,
                                    format!("Click Add under {} profiles first to select a model.", tab.label()),
                                );
                            }
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, has_tab_profile && is_bound, "Use"))),
                )
                .child(
                    models_cols.cell(1)
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_color(t.text_primary)
                                        .font_weight(if is_bound { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                        .child(spec.display_name.clone()),
                                )
                                .when(is_custom, |d| {
                                    d.child(badge(rgba(0x22d3ee1f), t.accent, "Custom"))
                                }),
                        )
                        .child(match source_url_opt {
                            Some(url) => {
                                let url_open = url.clone();
                                let row_id = SharedString::from(format!("m-url-{mid}"));
                                with_fluent_tooltip(
                                    div()
                                        .id(row_id)
                                        .text_size(px(10.5))
                                        .text_color(t.accent)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .cursor_pointer()
                                        .hover(move |s| s.text_color(t.accent_hover))
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&url_open);
                                        })
                                        .child(source_sub_lbl.clone()),
                                    t,
                                    "Click to open source URL in browser",
                                    false,
                                )
                                .into_any_element()
                            }
                            None => div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(source_sub_lbl)
                                .into_any_element(),
                        }),
                )
                .child(
                    with_fluent_tooltip(
                        div()
                            .id(SharedString::from(format!("m-lang-{mid}")))
                            .w(models_cols.width(2))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(if lang_short == "—" {
                                t.text_muted
                            } else {
                                t.text_secondary
                            })
                            .child(lang_short),
                        t,
                        lang_full,
                        false,
                    ),
                )
                .child(div().w(models_cols.width(3)).flex_shrink_0().text_color(t.text_secondary).child(spec.quantization.label()))
                .child(div().w(models_cols.width(4)).flex_shrink_0().text_color(t.text_secondary).child(if spec.size_mb==0{"—".to_owned()}else{format!("{} MB",spec.size_mb)}))
                .child(div().w(models_cols.width(5)).flex_shrink_0().text_color(t.text_secondary).child(vram_note))
                .child(
                    div()
                        .w(models_cols.width(6)).flex_shrink_0()
                        .text_color(if item.state.is_ready() { t.success } else { t.text_muted })
                        .child(if let Some(p) = &dl {
                            format!("{:.0}%", p.fraction() * 100.0)
                        } else {
                            item.state.badge_label()
                        }),
                )
                .child(
                    div()
                        .w(models_cols.width(7)).flex_shrink_0()
                        .flex()
                        .justify_end()
                        .items_center()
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
                                        confirm_model_action(this, &mid_dl, ModelAction::Download);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("download", 12.0, t.text_primary))
                                    .child("Get"),
                            )
                        })
                        .when(is_custom && dl.is_none(), |d| {
                            d.child(
                                guarded_icon_btn(
                                    t,
                                    SharedString::from(format!("m-edit-{mid_edit}")),
                                    "edit",
                                    false,
                                    ActionGuard::ready("Edit custom model details"),
                                    cx.listener(move |this, _, _, cx| {
                                        let src_url = match &spec_for_edit.source {
                                            ModelSource::LocalPath{path}=>path.clone(),
                                            ModelSource::DirectUrl{url,..}=>url.clone(),
                                            ModelSource::HuggingFace{repo_id,revision,files} if revision!="main" && !files.is_empty()=>format!("https://huggingface.co/{repo_id}/resolve/{revision}/{}",files[0]),
                                            ModelSource::HuggingFace{repo_id,..}=>repo_id.clone(),
                                            _=>String::new(),
                                        };
                                        let files_str = match &spec_for_edit.source {
                                            ModelSource::HuggingFace { files, .. } => {
                                                files.join(", ")
                                            }
                                            ModelSource::DirectUrl { filename, .. } => {
                                                filename.clone()
                                            }
                                            ModelSource::LocalPath { path } => path.clone(),
                                            ModelSource::CloudApi {
                                                remote_model_name, ..
                                            } => remote_model_name.clone(),
                                        };
                                        let docs_str = spec_for_edit
                                            .source_web_url()
                                            .unwrap_or_default();
                                        this.custom_model_url_input
                                            .update(cx, |i, cx| i.set_value(src_url, cx));
                                        this.custom_model_name_input.update(cx, |i, cx| {
                                            i.set_value(spec_for_edit.display_name.clone(), cx)
                                        });
                                        this.custom_model_file_input
                                            .update(cx, |i, cx| i.set_value(files_str, cx));
                                        this.custom_model_docs_input
                                            .update(cx, |i, cx| i.set_value(docs_str, cx));
                                        this.custom_model_notes_input.update(cx, |i, cx| {
                                            i.set_value(spec_for_edit.description.clone(), cx)
                                        });
                                        let mut s = this.state.lock();
                                        s.model_template=spec_for_edit.tags.iter().find_map(|t|t.strip_prefix("template:")).unwrap_or(tab.default_model()).to_string();
                                        s.editing_custom_model_id = Some(mid_edit.clone());
                                        s.custom_model_modal_open = true;
                                        s.custom_model_fetch_status.clear();
                                        drop(s);
                                        cx.notify();
                                    }),
                                )
                                .w(px(24.0))
                                .h(px(24.0)),
                            )
                            .child(
                                guarded_icon_btn(
                                    t,
                                    SharedString::from(format!("m-rm-{mid_rm}")),
                                    "trash",
                                    false,
                                    ActionGuard::ready(
                                        "Delete this custom model from catalog (and remove downloaded files)",
                                    ),
                                    cx.listener(move |this, _, _, cx| {
                                        confirm_model_action(this, &mid_rm, ModelAction::RemoveCustom);
                                        cx.notify();
                                    }),
                                )
                                .w(px(24.0))
                                .h(px(24.0)),
                            )
                        })
                        .when(
                            !is_custom
                                && dl.is_none()
                                && matches!(item.state, InstalledState::Installed { .. })
                                && !matches!(spec.source, ModelSource::LocalPath { .. }),
                            |d| {
                                d.child(
                                    guarded_icon_btn(
                                        t,
                                        SharedString::from(format!("m-del-{mid_del}")),
                                        "trash",
                                        false,
                                        ActionGuard::ready("Delete downloaded model weights"),
                                        cx.listener(move |this, _, _, cx| {
                                            confirm_model_action(this, &mid_del, ModelAction::DeleteWeights);
                                            cx.notify();
                                        }),
                                    )
                                    .w(px(24.0))
                                    .h(px(24.0)),
                                )
                            },
                        ),
                ),
        );
    }

    let sel_id_dup = selected_prof.id.clone();
    let sel_id_del = selected_prof.id.clone();
    let delete_name = selected_prof.name.clone();
    let models_dir_open = models_dir.clone();

    // Active download progress cards (Fluent Download Progress Card with elapsed/ETA/%)
    let mut dl_cards = div().flex().flex_col().gap(px(6.0));
    for (mid, prog) in &downloads {
        let m_name = models
            .iter()
            .find(|m| &m.spec.id == mid)
            .map(|m| m.spec.display_name.clone())
            .unwrap_or_else(|| mid.clone());
        let done_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
        let tot_mb = prog.total_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0);
        let pct = prog.fraction();
        let detail = if tot_mb > 0.0 {
            format!("{done_mb:.1} MB / {tot_mb:.1} MB · {}", prog.filename)
        } else {
            format!("{done_mb:.1} MB · {}", prog.filename)
        };
        let pill = if pct >= 0.999 {
            "Complete".to_string()
        } else if prog.downloaded_bytes == 0 {
            "Starting".to_string()
        } else {
            format!("{:.0}%", pct * 100.0)
        };
        dl_cards = dl_cards.child(fluent_download_progress_card(
            t,
            format!("Downloading {m_name}"),
            pill,
            detail,
            pct,
            pct >= 0.999,
        ));
    }

    // Paginated Supported Languages table for selected ASR model
    let bound_spec = if tab == AsrBackendTab::CloudOpenAi {
        app.state
            .lock()
            .registry
            .spec(&selected_prof.model_id)
            .cloned()
    } else {
        models
            .iter()
            .find(|m| m.spec.id == selected_prof.model_id && m.spec.kind == ModelKind::Asr)
            .map(|m| m.spec.clone())
    };
    let bound_label = bound_spec
        .as_ref()
        .map(|s| s.display_name.clone())
        .unwrap_or_else(|| tab.label().to_string());
    let model_langs = if let Some(ref sp) = bound_spec {
        languages_for_asr_model(sp, &lang_cache)
    } else {
        let rt = match tab {
            AsrBackendTab::WhisperCpp => ModelRuntime::WhisperCpp,
            AsrBackendTab::Qwen | AsrBackendTab::Trit | AsrBackendTab::Kyutai => {
                st_core::ModelRuntime::RustAsr(tab.engine().unwrap_or(st_core::RustEngine::Qwen))
            }
            AsrBackendTab::OnnxLocal => ModelRuntime::OnnxParakeet,
            AsrBackendTab::CloudOpenAi => ModelRuntime::CloudOpenAi,
        };
        languages_for_asr_runtime(&rt, &lang_cache)
    };
    let refresh_source = bound_spec
        .as_ref()
        .and_then(st_core::lang_cache::model_language_source);
    let lang_count = model_langs.iter().filter(|l| l.code != "auto").count();
    let (refreshing_languages, is_manual_model_langs, model_lang_editor_open, sync_model_lang_txt) = {
        let mut s = app.state.lock();
        let manual = bound_spec
            .as_ref()
            .is_some_and(|sp| s.lang_cache.has_manual_model_languages(&sp.id));
        (
            s.language_refresh,
            manual,
            s.model_lang_editor_open,
            s.pending_model_lang_input_sync.take(),
        )
    };
    if let Some(txt) = sync_model_lang_txt {
        app.model_lang_override_input
            .update(cx, |i, cx| i.set_value(txt, cx));
    }
    let refresh_id = selected_prof.model_id.clone();
    let manual_model_id = bound_spec.as_ref().map(|sp| sp.id.clone());
    let current_langs_csv = st_core::format_language_list(&model_langs);
    let language_info = if let Some(record) = bound_spec
        .as_ref()
        .and_then(|spec| lang_cache.cached_model_languages(spec))
    {
        if record.is_manual() {
            format!(
                "Manual override · Saved {}",
                record
                    .checked
                    .with_timezone(&chrono::Local)
                    .format("%b %d, %H:%M")
            )
        } else {
            format!(
                "Cached {} · {}",
                record
                    .checked
                    .with_timezone(&chrono::Local)
                    .format("%b %d, %H:%M"),
                if record.source.contains("/api/models/") {
                    "Model card"
                } else {
                    "Model configuration"
                }
            )
        }
    } else if lang_count == 0 {
        "The model does not list individual language options.".to_string()
    } else if refresh_source.is_none() {
        "Bundled model specification · No online language list".to_string()
    } else {
        "Bundled model specification".to_string()
    };
    let lang_q = app
        .model_lang_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let filtered_langs: Vec<_> = model_langs
        .iter()
        .filter(|l| {
            lang_q.is_empty()
                || l.code.to_lowercase().contains(&lang_q)
                || l.name.to_lowercase().contains(&lang_q)
        })
        .collect();
    let langs_per_page = 12usize;
    let total_langs = filtered_langs.len();
    let total_lang_pages = total_langs.div_ceil(langs_per_page).max(1);
    let safe_lang_page = lang_page.min(total_lang_pages - 1);
    let l_start = safe_lang_page * langs_per_page;
    let l_end = (l_start + langs_per_page).min(total_langs);

    let languages_cols = app
        .columns
        .table("languages", 1, [(60., 45.), (0., 110.), (90., 60.)]);
    let mut lang_rows = div().flex().flex_col();
    for l in &filtered_langs[l_start..l_end] {
        lang_rows = lang_rows.child(
            div()
                .px(px(10.0))
                .py(px(5.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .child(
                    div()
                        .w(languages_cols.width(0))
                        .flex_shrink_0()
                        .text_color(t.accent)
                        .child(l.code.to_uppercase()),
                )
                .child(
                    languages_cols
                        .cell(1)
                        .text_color(t.text_primary)
                        .child(l.name.clone()),
                )
                .child(
                    div()
                        .w(languages_cols.width(2))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(if l.code == "auto" {
                            "Automatic"
                        } else {
                            "Language"
                        }),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div().flex().items_center().justify_between()
                .child(div().text_lg().font_weight(FontWeight::BOLD).text_color(t.text_primary).child("STT / ASR").locate(app,t,"recommendations"))
                .child(fluent_btn(t,false).id("asr-recommendations").debug_selector(||"asr-recommendations".into())
                    .child(fluent_icon("cpu",15.,t.text_primary)).child("Model recommendations")
                    .on_click(cx.listener(|this,_,_,cx|{
                        this.recommendations_scroll = ScrollHandle::new();
                        this.recommend_gpu=!this.state.lock().telemetry_snapshot.gpus.is_empty();
                        this.recommendations_open = true;
                        cx.notify();
                    }))),
        )
        // Top Active ASR Backend Summary (Image #11)
        .child(setting_card(
            t,
            "waveform",
            "Active ASR Engine Profile",
            "Profiles appear in Live and Batch when their model and runtime are ready.",
            badge(t.bg_control, t.accent, active_asr_label),
        ).locate(app,t,"active-asr-engine-profile"))
        // Horizontal Provider Pivot Tabs (Image #11)
        .child(
            div()
                .flex().flex_wrap()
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
                    pivot_tab(t, "ONNX", tab == AsrBackendTab::OnnxLocal)
                        .id("asr-tab-onnx")
                        .on_click(cx.listener(|this, _, _, cx| {
                            switch_asr_tab(this, AsrBackendTab::OnnxLocal, cx);
                        })),
                )
                .children(AsrBackendTab::SPEECH_ENGINES.map(|engine| {
                    pivot_tab(t, engine.label(), tab == engine)
                        .id(SharedString::from(format!("asr-tab-{engine:?}")))
                        .on_click(cx.listener(move |this, _, _, cx| switch_asr_tab(this, engine, cx)))
                }))
                .child(
                    pivot_tab(t, "Cloud", tab == AsrBackendTab::CloudOpenAi)
                        .id("asr-tab-cloud")
                        .on_click(cx.listener(|this, _, _, cx| {
                            switch_asr_tab(this, AsrBackendTab::CloudOpenAi, cx);
                        })),
                ),
        )
        .child({
            let (title, description, source, url) = match tab {
                AsrBackendTab::WhisperCpp => (
                    "whisper.cpp",
                    "Port of OpenAI’s Whisper model in C/C++.",
                    "ggml-org/whisper.cpp",
                    "https://github.com/ggml-org/whisper.cpp",
                ),
                AsrBackendTab::OnnxLocal => (
                    "ONNX ASR",
                    "ONNX Runtime is a cross-platform accelerator for machine learning inference and training.",
                    "microsoft/onnxruntime",
                    "https://github.com/microsoft/onnxruntime",
                ),
                AsrBackendTab::Qwen => (
                    "Qwen3-ASR",
                    "Supports language identification and speech recognition for 30 languages and 22 Chinese dialects.",
                    "QwenLM/Qwen3-ASR",
                    "https://github.com/QwenLM/Qwen3-ASR",
                ),
                AsrBackendTab::Kyutai => (
                    "Kyutai STT",
                    "A model for streaming speech-to-text optimized for real-time usage.",
                    "kyutai-labs/delayed-streams-modeling",
                    "https://github.com/kyutai-labs/delayed-streams-modeling",
                ),
                AsrBackendTab::Trit => (
                    "Trit",
                    "Offline speech-to-text and text-to-speech engine written in Rust.",
                    "Hi9841/trit",
                    "https://github.com/Hi9841/trit",
                ),
                AsrBackendTab::CloudOpenAi => (
                    "Cloud / OpenAI-Compatible STT/ASR API",
                    "Transcribe audio using a self-hosted or OpenAI-compatible speech API.",
                    "OpenAI speech-to-text guide",
                    "https://platform.openai.com/docs/guides/speech-to-text",
                ),
            };
            group_box(t)
                .w_full()
                .min_w(px(0.0))
                .border_l_2()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .flex()
                        .items_start()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .id("asr-engine-source")
                                .debug_selector(|| "asr-engine-source".into())
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .text_xs()
                                .text_color(t.accent)
                                .cursor_pointer()
                                .hover(move |style| style.text_color(t.accent_hover))
                                .on_click(move |_, _, cx| cx.open_url(url))
                                .child(fluent_icon("globe", 12.0, t.accent))
                                .child(source),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(description),
                )
        })
        // Unified 3-Step Setup Flow + Runtime & Compute Device + Managed Directory card
        .when(tab != AsrBackendTab::CloudOpenAi, |d| {
            let (backend, rt_ready) = match tab {
                AsrBackendTab::WhisperCpp => ("whisper", whisper_rt_installed),
                AsrBackendTab::OnnxLocal => ("sherpa", onnx_rt_installed),
                _ => {
                    let engine = bound_spec.as_ref().and_then(|spec| match spec.runtime {
                        ModelRuntime::RustAsr(engine) => Some(engine),
                        _ => None,
                    }).or_else(|| tab.engine());
                    let Some(engine) = engine else { return d; };
                    (engine.family(), app.state.lock().rust_runtimes.contains_key(&engine))
                }
            };
            let model_ready = models.iter().any(|m| m.spec.kind == ModelKind::Asr && m.spec.id == selected_prof.model_id && m.state.is_ready());
            let rt_sub: SharedString = if rt_ready {
                "Runtime verified".into()
            } else if tab == AsrBackendTab::Kyutai {
                "Bundled worker missing".into()
            } else if tab.engine().is_some_and(|engine| !st_models::RuntimePackId::Speech(engine).has_official_prebuilt()) {
                "Build or import below".into()
            } else {
                "Set up runtime below".into()
            };
            let mdl_sub: SharedString = if model_ready {
                "Selected model installed".into()
            } else {
                "Download a model below".into()
            };
            let all_ok = rt_ready && model_ready;
            d.child(setup_flow_banner(
                t,
                vec![
                    SetupFlowStep {
                        number: 1,
                        title: "Runtime".into(),
                        subtitle: rt_sub,
                        status: if rt_ready {
                            SetupStepStatus::Done
                        } else {
                            SetupStepStatus::Active
                        },
                    },
                    SetupFlowStep {
                        number: 2,
                        title: "Models".into(),
                        subtitle: mdl_sub,
                        status: if model_ready {
                            SetupStepStatus::Done
                        } else if rt_ready {
                            SetupStepStatus::Active
                        } else {
                            SetupStepStatus::Pending
                        },
                    },
                    SetupFlowStep {
                        number: 3,
                        title: "Ready".into(),
                        subtitle: if all_ok {
                            "Available in Live Transcribe".into()
                        } else {
                            "Complete steps 1 & 2".into()
                        },
                        status: if all_ok {
                            SetupStepStatus::Done
                        } else {
                            SetupStepStatus::Pending
                        },
                    },
                ],
            ))
            .child(crate::pages::runtimes_ui::render_runtime_packs_section(
                app,
                t,
                Some(backend),
                "asr-rt",
                true,
                cx,
            ).locate(app,t,"runtime"))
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
                .when(!has_tab_profile, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(200.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child(format!(
                                        "No {} profiles yet. Add one to choose a model and use it in Live Transcribe and Batch.",
                                        tab.label()
                                    )),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("s-asr-prof-add-empty")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        {
                                            let mut s = this.state.lock();
                                            let n = s.profiles.asr_profiles.len() + 1;
                                            let default_model = tab.default_model();
                                            let id = format!("asr-profile-{n}");
                                            s.profiles.add_asr_profile(AsrEngineProfile {
                                                id: id.clone(),
                                                name: format!("{} {n}", tab.short_tag()),
                                                backend: tab,
                                                model_id: default_model.into(),
                                                base_url: if tab == AsrBackendTab::CloudOpenAi {
                                                    "http://127.0.0.1:8000/v1".into()
                                                } else {
                                                    String::new()
                                                },
                                                api_key: String::new(),
                                                remote_model: if tab == AsrBackendTab::CloudOpenAi {
                                                    "whisper-1".into()
                                                } else {
                                                    String::new()
                                                },
                                                params: if tab.engine().is_some() || tab == AsrBackendTab::OnnxLocal {
                                                    ModelInferenceParams { device: ComputeDevice::Cpu, ..Default::default() }
                                                } else if tab == AsrBackendTab::WhisperCpp {
                                                    ModelInferenceParams { device: ComputeDevice::Gpu, ..Default::default() }
                                                } else {
                                                    ModelInferenceParams::default()
                                                },
                                                enable_vad: true,
                                                enable_forced_alignment: false,
                                                enable_diarization: false,
                                                preprocessing: VoicePreprocessingConfig::default(),
                                                hallucination_pack_ids: vec!["base-filter".into()],
                                                verified: false,
                                                runtime_pack_id: if tab == AsrBackendTab::CloudOpenAi {
                                                    "cloud-api".into()
                                                } else {
                                                    String::new()
                                                },
                                            });
                                            s.settings_selected_asr_profile_id = id;
                                            s.save_all();
                                        }
                                        this.load_selected_settings_profiles_into_inputs(cx);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("plus", 12.0, t.accent_text))
                                    .child(format!("Add {} profile", tab.short_tag())),
                            ),
                    )
                })
                .when(has_tab_profile, |d| {
                    d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .child(
                                    combo_trigger(t, selected_prof.dropdown_label(), false)
                                        .id("s-asr-prof-cb")
                                        .w_full()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            300.0,
                                                        ),
                                                        width: 300.0,
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: asr_prof_opts.clone(),
                                                        on_select: Arc::new(move |pid| {
                                                            let mut s = st_cb.lock();
                                                            s.settings_selected_asr_profile_id = pid.clone();
                                                            let _ = s.profiles.set_active_asr(&pid);
                                                            s.ensure_source_language();
                                                            s.save_all();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("s-asr-prof-add")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        let n = s.profiles.asr_profiles.len() + 1;
                                        let default_model = tab.default_model();
                                        let id = format!("asr-profile-{n}");
                                        s.profiles.add_asr_profile(AsrEngineProfile {
                                            id: id.clone(),
                                            name: format!("Custom {} {n}", tab.short_tag()),
                                            backend: tab,
                                            model_id: default_model.into(),
                                            base_url: if tab == AsrBackendTab::CloudOpenAi {
                                                "http://127.0.0.1:8000/v1".into()
                                            } else {
                                                String::new()
                                            },
                                            api_key: String::new(),
                                            remote_model: if tab == AsrBackendTab::CloudOpenAi {
                                                "whisper-1".into()
                                            } else {
                                                String::new()
                                            },
                                            params: if tab.engine().is_some() || tab==AsrBackendTab::OnnxLocal {
                                                ModelInferenceParams { device: ComputeDevice::Cpu, ..Default::default() }
                                            } else if tab==AsrBackendTab::WhisperCpp {
                                                ModelInferenceParams {device:ComputeDevice::Gpu,..Default::default()}
                                            } else { ModelInferenceParams::default() },
                                            enable_vad: true,
                                            enable_forced_alignment: false,
                                            enable_diarization: false,
                                            preprocessing: VoicePreprocessingConfig::default(),
                                            hallucination_pack_ids: vec!["base-filter".into()],
                                            verified: false,
                                            runtime_pack_id: if tab == AsrBackendTab::CloudOpenAi {
                                                "cloud-api".into()
                                            } else {
                                                String::new()
                                            },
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
                            guarded_icon_btn(
                                t,
                                "s-asr-prof-dup",
                                "copy",
                                false,
                                ActionGuard::ready("Duplicate selected ASR profile"),
                                cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        if let Ok(copy) = s.profiles.duplicate_asr_profile(&sel_id_dup) {
                                            s.settings_selected_asr_profile_id = copy.id.clone();
                                            let _ = s.profiles.set_active_asr(&copy.id);
                                            s.ensure_source_language();
                                            s.save_all();
                                        }
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "s-asr-prof-del",
                                "trash",
                                false,
                                ActionGuard::ready("Delete selected ASR profile"),
                                cx.listener(move |this, _, _, cx| {
                                    let sel_id_del = sel_id_del.clone();
                                    this.state.lock().request_confirm(
                                        "Delete speech profile?",
                                        format!("Delete the profile “{delete_name}”? Downloaded models and runtimes will be kept."),
                                        "Delete", true, move |s| {
                                            if let Err(e) = s.profiles.delete_asr_profile(&sel_id_del) {
                                                s.set_notice(InfoSeverity::Warning, e.to_string());
                                            } else {
                                                s.settings_selected_asr_profile_id = s
                                                    .profiles
                                                    .asr_profiles
                                                    .iter()
                                                    .find(|p| p.backend == tab)
                                                    .map(|p| p.id.clone())
                                                    .unwrap_or_default();
                                                s.save_all();
                                            }
                                        });
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Add profiles here to show each model & configuration as its own entry in the main ASR engine dropdown."),
                )
                // Profile Editable Fields
                .child(form_row(t, "Profile name:", app.asr_prof_name_input.clone()))
                .when(tab != AsrBackendTab::CloudOpenAi, |d| {
                    let sel_pid = selected_prof.id.clone();
                    let cur_rt = selected_prof.runtime_pack_id.clone();
                    let is_gpu = selected_prof.params.device != ComputeDevice::Cpu;
                    let (gpu_hint, rt_options) = {
                        let s = app.state.lock();
                        let hint = s.telemetry_snapshot.primary_gpu().map(|g| {
                            if let Some(vram) = g.vram_total_mb {
                                format!("{} ({:.1} GB VRAM)", g.name, vram as f64 / 1024.0)
                            } else {
                                g.name.clone()
                            }
                        });
                        (hint, s.asr_profile_runtime_options(tab))
                    };
                    let selected_rt = rt_options.iter().find(|(id, _, _, _)| id == &cur_rt);
                    let rt_missing = cur_rt.trim().is_empty() || selected_rt.is_none();
                    let rt_ready = selected_rt.is_some_and(|(_, _, _, ok)| *ok);
                    let rt_label = selected_rt
                        .map(|(_, lbl, _, _)| lbl.clone())
                        .unwrap_or_else(|| "Select runtime (required)…".into());
                    let rt_dropdown_opts: Vec<DropdownOption> = rt_options
                        .iter()
                        .map(|(id, lbl, _, ok)| {
                            DropdownOption::with_sub(
                                id.clone(),
                                lbl.clone(),
                                if *ok { "Ready" } else { "Not installed" },
                                id == &cur_rt,
                            )
                        })
                        .collect();
                    let rt_lookup = rt_options.clone();
                    let pid_rt = sel_pid.clone();
                    let pid_cpu = sel_pid.clone();
                    let pid_gpu = sel_pid.clone();
                    let trit_ready = selected_rt.is_some_and(|(_, _, _, ok)| *ok);

                    d.child(
                        div()
                            .locate(app, t, "compute-device")
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .w(px(120.0))
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(t.text_secondary)
                                            .child("Runtime (required):"),
                                    )
                                    .child(
                                        combo_trigger(t, rt_label, false)
                                            .id("asr-prof-runtime-cb")
                                            .debug_selector(|| "asr-prof-runtime-cb".into())
                                            .w(px(280.0))
                                            .h(px(28.0))
                                            .when(rt_missing, |el| el.border_color(t.warning))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    let pid_cb = pid_rt.clone();
                                                    let lookup = rt_lookup.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                310.0,
                                                            ),
                                                            width: 310.0,
                                                            max_height: 280.0,
                                                            searchable: false,
                                                            options: rt_dropdown_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                if let Some(p) = s
                                                                    .profiles
                                                                    .asr_profiles
                                                                    .iter_mut()
                                                                    .find(|x| x.id == pid_cb)
                                                                {
                                                                    p.runtime_pack_id = val.clone();
                                                                    if p.backend == AsrBackendTab::OnnxLocal {
                                                                        if let Some(&prov) = st_models::sherpa::Provider::available()
                                                                            .iter()
                                                                            .find(|pr| pr.pack().as_str() == val)
                                                                        {
                                                                            prov.select(&mut p.params);
                                                                        }
                                                                    } else if let Some((_, _, dev, _)) =
                                                                        lookup.iter().find(|(id, _, _, _)| id == &val)
                                                                    {
                                                                        p.params.device = dev.clone();
                                                                    }
                                                                    s.save_all();
                                                                }
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    )
                                    .child(if rt_missing {
                                        badge(rgba(0xf59e0b24), t.warning, "Required")
                                    } else if rt_ready {
                                        badge(t.success_bg, t.success, "Ready")
                                    } else {
                                        badge(rgba(0xf59e0b24), t.warning, "Not installed")
                                    })
                                    .when_some(gpu_hint, |r, hint| {
                                        r.child(
                                            div()
                                                .pl(px(4.0))
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(format!("Detected: {hint}")),
                                        )
                                    }),
                            )
                            .when(rt_missing, |col| {
                                col.child(
                                    div()
                                        .pl(px(130.0))
                                        .text_size(px(11.0))
                                        .text_color(t.warning)
                                        .child("Choose a runtime above before this profile can be used for transcription."),
                                )
                            })
                            .when(!rt_missing && !rt_ready, |col| {
                                col.child(
                                    div()
                                        .pl(px(130.0))
                                        .text_size(px(11.0))
                                        .text_color(t.warning)
                                        .child("This runtime is not ready yet. Install or verify it in the Runtime Packs card above."),
                                )
                            })
                            .when(tab == AsrBackendTab::Trit && cur_rt == "trit", |col| {
                                col.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .w(px(120.0))
                                                .flex_shrink_0()
                                                .text_xs()
                                                .text_color(t.text_secondary)
                                                .child("Execution device:"),
                                        )
                                        .child(
                                            guarded_btn(
                                                t,
                                                "asr-prof-dev-cpu",
                                                !is_gpu,
                                                ActionGuard::check(
                                                    trit_ready,
                                                    "Run Trit on CPU",
                                                    "Install Trit above first",
                                                ),
                                                cx.listener(move |this, _, _, cx| {
                                                    let mut s = this.state.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid_cpu) {
                                                        p.params.device = ComputeDevice::Cpu;
                                                        s.save_all();
                                                    }
                                                    cx.notify();
                                                }),
                                            )
                                            .debug_selector(|| "asr-dev-cpu".into())
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .child("CPU"),
                                        )
                                        .child(
                                            guarded_btn(
                                                t,
                                                "asr-prof-dev-gpu",
                                                is_gpu,
                                                ActionGuard::check(
                                                    trit_ready,
                                                    "Run Trit on GPU",
                                                    "Install Trit above first",
                                                ),
                                                cx.listener(move |this, _, _, cx| {
                                                    let mut s = this.state.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid_gpu) {
                                                        p.params.device = ComputeDevice::Gpu;
                                                        s.save_all();
                                                    }
                                                    cx.notify();
                                                }),
                                            )
                                            .debug_selector(|| "asr-dev-gpu".into())
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .child("GPU"),
                                        ),
                                )
                            }),
                    )
                })
                .when(tab == AsrBackendTab::CloudOpenAi, |d| {
                    d.child(form_row(t, "Base URL:", app.asr_prof_url_input.clone()).locate(app,t,"cloud-endpoint"))
                        .child(form_row(t, "API Key:", app.asr_prof_key_input.clone()))
                        .child(form_row(t, "Remote Model:", app.asr_prof_remote_model_input.clone()))
                })
                // Per-Profile Pipeline Defaults (temporarily overridable at runtime in the main window)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div().locate(app,t,"speech-controls")
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child("Profile defaults (saved per profile · can be overridden temporarily from the main window for the current session):"),
                        )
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
                                .when(tab.engine().is_none(), |row|row.child(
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
                                        .child(fluent_checkbox(t, selected_prof.enable_forced_alignment, "WhisperX Word Alignment")),
                                ))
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
                                        .child(fluent_checkbox(t, selected_prof.enable_diarization, "Speaker Diarization")),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .when(tab.engine().is_none(), |row|row.child(
                            div().locate(app,t,"beam-size")
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Beam size:"))
                                .child({
                                    let cur_beam = selected_prof.params.beam_size;
                                    let beam_opts: Vec<DropdownOption> = (1..=8u32)
                                        .map(|b| {
                                            DropdownOption::simple(
                                                b.to_string(),
                                                format!("Beam {b}"),
                                                b == cur_beam,
                                            )
                                        })
                                        .collect();
                                    combo_trigger(t, format!("Beam {cur_beam}"), false)
                                        .id("asr-beam-cb")
                                        .w(px(110.0))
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
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            140.0,
                                                        ),
                                                        width: 140.0,
                                                        max_height: 260.0,
                                                        searchable: false,
                                                        options: beam_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            if let Ok(b) = val.parse::<u32>() {
                                                                let mut s = st_cb.lock();
                                                                let sel = s.settings_selected_asr_profile_id.clone();
                                                                if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                                                    p.params.beam_size = b;
                                                                }
                                                                s.save_all();
                                                            }
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        )
                                })
                                .child(div().text_xs().text_color(t.text_secondary).child("CPU threads:").locate(app,t,"cpu-threads"))
                                .child({
                                    let cur_thr = selected_prof.params.cpu_threads;
                                    let thr_opts: Vec<DropdownOption> = [0u32, 2, 4, 6, 8, 12, 16]
                                        .into_iter()
                                        .map(|th| {
                                            DropdownOption::simple(
                                                th.to_string(),
                                                if th == 0 { "Auto".into() } else { format!("{th} threads") },
                                                th == cur_thr,
                                            )
                                        })
                                        .collect();
                                    combo_trigger(
                                        t,
                                        if cur_thr == 0 { "Auto".into() } else { format!("{cur_thr} threads") },
                                        false,
                                    )
                                    .id("asr-threads-cb")
                                    .w(px(120.0))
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
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        150.0,
                                                    ),
                                                    width: 150.0,
                                                    max_height: 240.0,
                                                    searchable: false,
                                                    options: thr_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        if let Ok(th) = val.parse::<u32>() {
                                                            let mut s = st_cb.lock();
                                                            let sel = s.settings_selected_asr_profile_id.clone();
                                                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == sel) {
                                                                p.params.cpu_threads = th;
                                                            }
                                                            s.save_all();
                                                        }
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    )
                                }),
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .when(tab == AsrBackendTab::CloudOpenAi, |d| {
                                    d.child(
                                        guarded_btn(
                                            t,
                                            "asr-cloud-test",
                                            true,
                                            ActionGuard::check(
                                                !cloud_testing,
                                                "Test connection against {base_url}/models and mark profile Ready on success",
                                                "Connection test is already running",
                                            ),
                                            cx.listener(|this, _, _, cx| {
                                                this.test_cloud_asr_connection(cx);
                                                cx.notify();
                                            }),
                                        )
                                        .child(if cloud_testing { "Testing..." } else { "Test connection" }),
                                    )
                                })
                                .child(
                                    fluent_btn(t, tab != AsrBackendTab::CloudOpenAi)
                                        .id("asr-prof-save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_asr_profile_inputs(cx);
                                            cx.notify();
                                        }))
                                        .child("Save Profile"),
                                ),
                        ),
                )
                .when(tab == AsrBackendTab::CloudOpenAi && !cloud_status.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(if selected_prof.verified { t.success } else { t.warning })
                            .child(cloud_status),
                    )
                })
                }),
        )
        // Per-ASR Profile Voice Preprocessing Card (applies live & in batch!)
        .when(has_tab_profile, |outer| outer.child({
            let pp = selected_prof.preprocessing.clone();
            let sel_pp_id = selected_prof.id.clone();
            let sel_pp_name = selected_prof.name.clone();
            let mut preset_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
            for preset in VoicePreprocessingPreset::all() {
                let p_val = *preset;
                let preset_id = sel_pp_id.clone();
                let is_match = pp == VoicePreprocessingConfig::from_preset(p_val);
                preset_row = preset_row.child(
                    fluent_btn(t, is_match)
                        .id(SharedString::from(format!("asr-pp-preset-{p_val:?}")))
                        .h(px(24.0))
                        .px(px(9.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == preset_id) {
                                p.preprocessing = VoicePreprocessingConfig::from_preset(p_val);
                            }
                            s.sync_live_audio_preprocessing();
                            s.save_all();
                            cx.notify();
                        }))
                        .child(p_val.label()),
                );
            }
            let pp_id_en = sel_pp_id.clone();
            let pp_id_hp = sel_pp_id.clone();
            let pp_id_ns = sel_pp_id.clone();
            let pp_id_agc = sel_pp_id.clone();
            let pp_id_gain = sel_pp_id.clone();
            let pp_id_hphz = sel_pp_id.clone();
            let pp_id_nss = sel_pp_id.clone();
            let pp_id_thr = sel_pp_id.clone();
            let pp_id_vadp = sel_pp_id.clone();
            let pp_id_tgt = sel_pp_id.clone();
            let pp_id_ms = sel_pp_id.clone();
            let pp_id_sil = sel_pp_id.clone();
            let pp_id_max = sel_pp_id.clone();

            group_box(t).locate(app,t,"preprocessing")
                .flex()
                .flex_col()
                .gap(px(9.0))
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
                                .gap(px(7.0))
                                .child(fluent_icon("waveform", 14.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("Voice Preprocessing · {sel_pp_name}")),
                                ),
                        )
                        .child(
                            div()
                                .id("asr-pp-enable")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_en) {
                                        p.preprocessing.enabled = !p.preprocessing.enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_switch(t, pp.enabled)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Saved independently per ASR profile. Cleans mic rumble, background noise, and loudness before VAD and transcription (changes apply immediately to live monitoring and capture)."),
                )
                .child(preset_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .flex_wrap()
                        .when(!pp.enabled, |d| d.opacity(0.45))
                        .child(
                            div()
                                .id("asr-pp-hp-cb")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_hp) {
                                        p.preprocessing.high_pass_enabled = !p.preprocessing.high_pass_enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, pp.high_pass_enabled, "High-pass rumble filter")),
                        )
                        .child(
                            div()
                                .id("asr-pp-ns-cb")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_ns) {
                                        p.preprocessing.noise_suppression_enabled = !p.preprocessing.noise_suppression_enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, pp.noise_suppression_enabled, "Auto noise removal")),
                        )
                        .child(
                            div()
                                .id("asr-pp-agc-cb")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_agc) {
                                        p.preprocessing.auto_gain_enabled = !p.preprocessing.auto_gain_enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, pp.auto_gain_enabled, "Auto gain (AGC)")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .when(!pp.enabled, |d| d.opacity(0.45))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Voice threshold (gate):"))
                                .child(fluent_slider(
                                    "asr-pp-thr-sl",
                                    t,
                                    ((pp.voice_threshold_db + 65.0) / 50.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_thr) {
                                            p.preprocessing.voice_threshold_db = (-65.0 + *v * 50.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} dB", pp.voice_threshold_db))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Noise removal strength:"))
                                .child(fluent_slider(
                                    "asr-pp-ns-sl",
                                    t,
                                    pp.noise_suppression_strength.clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_nss) {
                                            p.preprocessing.noise_suppression_strength = (*v * 100.0).round() / 100.0;
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", pp.noise_suppression_strength * 100.0))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Input preamp gain:"))
                                .child(fluent_slider(
                                    "asr-pp-gain-sl",
                                    t,
                                    ((pp.input_gain_db + 12.0) / 30.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_gain) {
                                            p.preprocessing.input_gain_db = (-12.0 + *v * 30.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:+.0} dB", pp.input_gain_db))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("High-pass cutoff:"))
                                .child(fluent_slider(
                                    "asr-pp-hp-sl",
                                    t,
                                    ((pp.high_pass_hz - 40.0) / 210.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_hphz) {
                                            p.preprocessing.high_pass_hz = (40.0 + *v * 210.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} Hz", pp.high_pass_hz))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("VAD sensitivity:"))
                                .child(fluent_slider(
                                    "asr-pp-vadp-sl",
                                    t,
                                    ((pp.vad_threshold - 0.15) / 0.80).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_vadp) {
                                            p.preprocessing.vad_threshold = ((0.15 + *v * 0.80) * 100.0).round() / 100.0;
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", pp.vad_threshold))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("AGC target level:"))
                                .child(fluent_slider(
                                    "asr-pp-tgt-sl",
                                    t,
                                    ((pp.target_rms_db + 32.0) / 20.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_tgt) {
                                            p.preprocessing.target_rms_db = (-32.0 + *v * 20.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} dB", pp.target_rms_db))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Min speech:"))
                                .child(combo_trigger(t, format!("{} ms", pp.min_speech_ms), false)
                                    .id("asr-pp-ms-cb")
                                    .w(px(94.0))
                                    .h(px(26.0))
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = pp.min_speech_ms;
                                        let opts = [120u32, 180, 220, 250, 300, 400, 600]
                                            .into_iter()
                                            .map(|v| DropdownOption::simple(v.to_string(), format!("{v} ms"), v == cur))
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let pid = pp_id_ms.clone();
                                        DropdownPopupWindow::open(st, DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                            width: 130.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(ms) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid) {
                                                        p.preprocessing.min_speech_ms = ms;
                                                    }
                                                    s.sync_live_audio_preprocessing();
                                                    s.save_all();
                                                }
                                            }),
                                        }, cx);
                                    }))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("End silence:"))
                                .child(combo_trigger(t, format!("{} ms", pp.min_silence_ms), false)
                                    .id("asr-pp-sil-cb")
                                    .w(px(94.0))
                                    .h(px(26.0))
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = pp.min_silence_ms;
                                        let opts = [200u32, 280, 340, 380, 450, 600, 850]
                                            .into_iter()
                                            .map(|v| DropdownOption::simple(v.to_string(), format!("{v} ms"), v == cur))
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let pid = pp_id_sil.clone();
                                        DropdownPopupWindow::open(st, DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                            width: 130.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(ms) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid) {
                                                        p.preprocessing.min_silence_ms = ms;
                                                    }
                                                    s.sync_live_audio_preprocessing();
                                                    s.save_all();
                                                }
                                            }),
                                        }, cx);
                                    }))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Max live chunk:"))
                                .child(combo_trigger(t, format!("{} s", pp.max_segment_secs), false)
                                    .id("asr-pp-max-cb")
                                    .w(px(80.0))
                                    .h(px(26.0))
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = pp.max_segment_secs;
                                        let opts = [2u32, 3, 4, 5, 6, 8, 10]
                                            .into_iter()
                                            .map(|v| DropdownOption::simple(v.to_string(), format!("{v} s"), v == cur))
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let pid = pp_id_max.clone();
                                        DropdownPopupWindow::open(st, DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 110.0),
                                            width: 110.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(sec) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid) {
                                                        p.preprocessing.max_segment_secs = sec;
                                                    }
                                                    s.sync_live_audio_preprocessing();
                                                    s.save_all();
                                                }
                                            }),
                                        }, cx);
                                    }))),
                        ),
                )
        })
        // Speaker Diarization Tuning Card (Shared by Live Capture & Batch Process)
        .child({
            let diar_cfg = app.state.lock().config.diarization.clone();
            let spk_opts: Vec<DropdownOption> = [2usize, 3, 4, 6, 8, 12]
                .into_iter()
                .map(|n| {
                    DropdownOption::simple(
                        n.to_string(),
                        format!("Up to {n} speakers"),
                        diar_cfg.max_speakers == n,
                    )
                })
                .collect();
            group_box(t).locate(app,t,"speaker-diarization")
                .flex()
                .flex_col()
                .gap(px(8.0))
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
                                .gap(px(7.0))
                                .child(fluent_icon("users", 14.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Speaker Diarization (Live & Batch)"),
                                ),
                        )
                        .child(badge(t.bg_control, t.text_secondary, "Voice Diarization")),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Tags each transcription by voice signature."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Max speakers:"))
                                .child(
                                    combo_trigger(
                                        t,
                                        format!("Up to {} speakers", diar_cfg.max_speakers),
                                        false,
                                    )
                                    .id("asr-diar-max-cb")
                                    .w(px(152.0))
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
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        180.0,
                                                    ),
                                                    width: 180.0,
                                                    max_height: 220.0,
                                                    searchable: false,
                                                    options: spk_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        if let Ok(n) = val.parse::<usize>() {
                                                            let mut s = st_cb.lock();
                                                            s.config.diarization.max_speakers = n;
                                                            s.save_all();
                                                        }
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
                                .gap(px(8.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Sensitivity:"))
                                .child(fluent_slider(
                                    "asr-diar-thresh-sl",
                                    t,
                                    ((diar_cfg.similarity_threshold - 0.55) / 0.40).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.diarization.similarity_threshold =
                                            ((0.55 + *v * 0.40) * 100.0).round() / 100.0;
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .w(px(38.0))
                                        .text_xs()
                                        .text_color(t.text_primary)
                                        .child(format!("{:.2}", diar_cfg.similarity_threshold)),
                                ),
                        )
                        .child(
                            div()
                                .id("asr-diar-export-lbl")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.diarization.include_labels_in_export =
                                        !s.config.diarization.include_labels_in_export;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(
                                    t,
                                    diar_cfg.include_labels_in_export,
                                    "Include speaker labels in exports",
                                )),
                        ),
                )
        }))
        // LOCAL MODELS & WEIGHTS TABLE (hidden on Cloud / OpenAI-Compatible tab)
        .when(tab != AsrBackendTab::CloudOpenAi, |outer| {
            outer.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div().flex().items_center().gap_3().flex_wrap()
                                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary).child("Models & Weights"))
                                    .when_some(model_search_url(tab), |d,url| d.child(
                                        div().id("asr-hf-search").debug_selector(||"asr-hf-search".into())
                                            .flex().items_center().gap(px(5.0)).text_xs()
                                            .text_color(t.accent).cursor_pointer()
                                            .hover(move |style| style.text_color(t.accent_hover))
                                            .on_click(move |_,_,cx|cx.open_url(url))
                                            .child(fluent_icon("globe",12.0,t.accent))
                                            .child("Search Hugging Face")
                                    )),
                            )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    fluent_btn(t, true)
                                        .id("asr-add-custom-modal").debug_selector(||"asr-add-custom-modal".into())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.settings_dialog_scroll=ScrollHandle::new();
                                            this.custom_model_url_input.update(cx, |i, cx| i.set_value("", cx));
                                            this.custom_model_name_input.update(cx, |i, cx| i.set_value("", cx));
                                            this.custom_model_file_input.update(cx, |i, cx| i.set_value("", cx));
                                            this.custom_model_docs_input.update(cx, |i, cx| i.set_value("", cx));
                                            this.custom_model_notes_input.update(cx, |i, cx| i.set_value("", cx));
                                            let mut s = this.state.lock();
                                            s.editing_custom_model_id = None;
                                            s.model_template=tab.default_model().into();
                                            s.custom_model_modal_open = true;
                                            s.custom_model_fetch_status.clear();
                                            drop(s);
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("plus", 12.0, t.accent_text))
                                        .child("Add Custom Model"),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("asr-browse-dir")
                                        .on_click(cx.listener(|this, _, _, _| {
                                            let st = this.state.clone();
                                            std::thread::spawn(move || {
                                                if let Some(dir) = rfd::FileDialog::new()
                                                    .set_title("Choose Custom Models Directory")
                                                    .pick_folder()
                                                {
                                                    let mut s = st.lock();
                                                    s.config.models_dir = dir.display().to_string();
                                                    s.paths = s.config.paths();
                                                    let _ = s.paths.ensure_dirs();
                                                    s.registry.set_models_dir(dir);
                                                    s.save_all();
                                                    s.notify_ui();
                                                }
                                            });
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
                .child(div().locate(app,t,"model-list").flex().flex_col().gap(px(6.0))
                    .id("asr-search-row").anchor_scroll(Some(app.model_list_anchor.clone()))
                    .child(div().flex().items_center().gap(px(8.0)).flex_wrap()
                        .child(div().flex_1().min_w(px(180.)).child(app.model_search_input.clone()))
                        .child(
                            combo_trigger(t, model_scope.label(), false)
                                .id("asr-scope-filter")
                                .debug_selector(|| "asr-scope-filter".into())
                                .w(px(138.0))
                                .h(px(28.0))
                                .flex_shrink_0()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    170.0,
                                                ),
                                                width: 170.0,
                                                max_height: 200.0,
                                                searchable: false,
                                                options: model_scope_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    s.model_list_scope = crate::state::ModelListScope::from_id(&val);
                                                    s.models_table_page = 0;
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            combo_trigger(t, model_lang_filter_label.clone(), false)
                                .id("asr-lang-filter")
                                .debug_selector(|| "asr-lang-filter".into())
                                .w(px(150.0))
                                .h(px(28.0))
                                .flex_shrink_0()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    230.0,
                                                ),
                                                width: 230.0,
                                                max_height: 300.0,
                                                searchable: true,
                                                options: model_lang_filter_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    s.model_lang_filter = val;
                                                    s.models_table_page = 0;
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(guarded_btn(t,"refresh-default-models",false,ActionGuard::check(!refreshing,"Refresh model list, sizes, and language metadata from Hugging Face and cache it locally","Already refreshing"),
                            cx.listener(move|this,_,_,cx|{refresh_listing(this,tab,true);cx.notify();})).child("Refresh"))
                        .when(!query.is_empty() || model_lang_filter != "all",|d|d.child(fluent_btn(t,false).id("asr-clear-filter").child("Clear")
                            .on_click(cx.listener(|this,_,_,cx|{
                                this.model_search_input.update(cx,|input,cx|input.set_value("",cx));
                                let mut s = this.state.lock();
                                s.model_lang_filter = "all".into();
                                s.models_table_page = 0;
                                drop(s);
                                cx.notify();
                            }))))
                    )
                    .child(div().flex().items_center().justify_between().gap(px(8.0))
                        .child(div().text_xs().text_color(t.text_muted).child(if refreshing {"Checking catalog & Hugging Face…".into()}else{catalog_label}))
                        .child(div().text_xs().text_color(t.text_secondary).child(format!("{total_models} of {}",models.len())))))
                .child(div().text_xs().text_color(t.text_muted).child("Recommended models are shown by default. Switch to All models after Refresh to browse additional Hugging Face models. VRAM estimates are model references."))
                .when(!downloads.is_empty(), |d| d.child(dl_cards))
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
                                .children(models_cols.header(t,cx,["Active".into(), "Model".into(), "Languages".into(), "Quant".into(), "Download".into(), "VRAM est.".into(), "Status".into(), "Action".into()])),
                        )
                        .when(total_models == 0, |d| d.child(div().p_3().text_xs().text_color(t.text_secondary).child("No models match your filters.")))
                        .child(model_rows)
                        .child(fluent_pagination_bar(
                            t,
                            "asr-mdl",
                            safe_models_page,
                            models_per_page,
                            total_models,
                            cx.listener(|this, _, _, cx| {
                                this.state.lock().models_table_page = 0;
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.models_table_page = s.models_table_page.saturating_sub(1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.models_table_page = (s.models_table_page + 1).min(total_model_pages - 1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                this.state.lock().models_table_page = total_model_pages - 1;
                                cx.notify();
                            }),
                        )),
                ),
            )
        })
        // Paginated Model Supported Languages table
        .child(
            group_box(t).locate(app,t,"languages")
                .flex()
                .flex_col()
                .gap(px(8.0))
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
                                .child(format!(
                                    "Languages · {bound_label} ({lang_count})",
                                )),
                        )
                        .child(div().w(px(220.0)).child(app.model_lang_search_input.clone())),
                )
                .child(
                    div().flex().items_center().gap_2().flex_wrap()
                        .child(badge(
                            if is_manual_model_langs {
                                rgba(0xf59e0b22)
                            } else if refresh_source.is_some() {
                                rgba(0x22d3ee1f)
                            } else {
                                t.bg_control
                            },
                            if is_manual_model_langs {
                                t.warning
                            } else if refresh_source.is_some() {
                                t.accent
                            } else {
                                t.text_secondary
                            },
                            if is_manual_model_langs {
                                "Manual override"
                            } else if refresh_source.is_some() {
                                "Online metadata"
                            } else {
                                "Bundled default"
                            },
                        ))
                        .child(div().flex_1().min_w(px(160.0)).text_xs().text_color(t.text_secondary).child(language_info))
                        .when_some(manual_model_id.clone(), |row, _| {
                            let prefill = current_langs_csv.clone();
                            row.child(
                                fluent_btn(t, model_lang_editor_open)
                                    .id("model-lang-edit-btn")
                                    .debug_selector(|| "model-lang-edit-btn".into())
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.model_lang_editor_open = !s.model_lang_editor_open;
                                        if s.model_lang_editor_open {
                                            s.pending_model_lang_input_sync = Some(prefill.clone());
                                        }
                                        drop(s);
                                        cx.notify();
                                    }))
                                    .child(if model_lang_editor_open {
                                        "Close editor"
                                    } else {
                                        "Manual override"
                                    }),
                            )
                        })
                        .when_some(refresh_source, |row, url| {
                            row.child(fluent_btn(t, false).id("model-language-source")
                                .h(px(26.0))
                                .child("Source")
                                .on_click(move |_, _, _| { let _ = open::that(&url); }))
                            .child(guarded_btn(t, "model-language-refresh", false,
                                ActionGuard::check(!refreshing_languages && !is_manual_model_langs,
                                    "Read language support from this checkpoint’s metadata",
                                    if is_manual_model_langs {
                                        "Reset the manual override first to refresh from upstream metadata"
                                    } else {
                                        "Language refresh in progress"
                                    }),
                                cx.listener(move |this, _, _, cx| {
                                    crate::model_languages::refresh(this, Some(refresh_id.clone()), false);
                                    cx.notify();
                                }))
                                .h(px(26.0))
                                .child(fluent_icon("refresh", 12.0, t.text_primary))
                                .child(if refreshing_languages { "Checking…" } else { "Refresh languages" }))
                        }),
                )
                .when(model_lang_editor_open && manual_model_id.is_some(), |d| {
                    let mid_save = manual_model_id.clone().unwrap_or_default();
                    let mid_reset = mid_save.clone();
                    d.child(
                        div()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(t.bg_input)
                            .border_1()
                            .border_color(t.accent)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child("Enter comma-separated language codes (optional custom label: code=Name, e.g. en, ja, zh-CN=Chinese (Simplified)). Stored locally in languages.json and protected from upstream refreshes."),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_wrap()
                                    .child(div().flex_1().min_w(px(220.0)).child(app.model_lang_override_input.clone()))
                                    .child(
                                        fluent_btn(t, true)
                                            .id("model-lang-save-ov")
                                            .debug_selector(|| "model-lang-save-ov".into())
                                            .h(px(28.0))
                                            .px(px(10.0))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let raw = this.model_lang_override_input.read(cx).value();
                                                let mut s = this.state.lock();
                                                let parsed = st_core::parse_manual_language_list(&raw, &s.lang_cache);
                                                if parsed.is_empty() {
                                                    s.set_notice(
                                                        InfoSeverity::Warning,
                                                        "Enter at least one valid language code (letters, digits, '-' or '_').",
                                                    );
                                                } else {
                                                    let cnt = parsed.len();
                                                    s.lang_cache.set_manual_model_languages(mid_save.clone(), parsed);
                                                    s.save_lang_cache();
                                                    s.model_lang_page = 0;
                                                    s.model_lang_editor_open = false;
                                                    s.ensure_source_language();
                                                    s.set_notice(
                                                        InfoSeverity::Success,
                                                        format!("Saved manual language list ({cnt} entries) for {mid_save}."),
                                                    );
                                                }
                                                drop(s);
                                                cx.notify();
                                            }))
                                            .child("Save Override"),
                                    )
                                    .child(
                                        guarded_btn(
                                            t,
                                            "model-lang-reset-ov",
                                            false,
                                            ActionGuard::check(
                                                is_manual_model_langs,
                                                "Remove manual override and revert to upstream/bundled list",
                                                "No manual override is set for this model",
                                            ),
                                            cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                s.lang_cache.clear_model_languages(&mid_reset);
                                                s.save_lang_cache();
                                                s.model_lang_page = 0;
                                                s.model_lang_editor_open = false;
                                                s.ensure_source_language();
                                                s.set_notice(
                                                    InfoSeverity::Info,
                                                    "Reset model language list to automatic/bundled default.",
                                                );
                                                drop(s);
                                                cx.notify();
                                            }),
                                        )
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .child("Reset to Auto"),
                                    ),
                            ),
                    )
                })
                .child(
                    div()
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(5.0))
                                .bg(t.bg_control)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .gap(px(10.0))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .children(languages_cols.header(t,cx,["Code".into(), "Language".into(), "Type".into()])),
                        )
                        .child(lang_rows)
                        .child(fluent_pagination_bar(
                            t,
                            "asr-lang",
                            safe_lang_page,
                            langs_per_page,
                            total_langs,
                            cx.listener(|this, _, _, cx| {
                                this.state.lock().model_lang_page = 0;
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.model_lang_page = s.model_lang_page.saturating_sub(1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.model_lang_page = (s.model_lang_page + 1).min(total_lang_pages - 1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                this.state.lock().model_lang_page = total_lang_pages - 1;
                                cx.notify();
                            }),
                        )),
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
    let (
        tab,
        tab_profiles,
        selected_prof,
        deepl_status,
        deepl_frac,
        pool_mode,
        auto_switch,
        web_params,
        free_fallback_on,
        lang_cache,
        web_page,
        active_tl_id,
        nmt_cfg,
        models_dir,
    ) = {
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
            s.deepl_quota_status.clone(),
            s.deepl_quota_fraction,
            s.profiles.deepl_pool_mode.clone(),
            s.profiles.deepl_auto_switch,
            s.config.translator.web_params.clone(),
            s.config.translator.enable_free_fallback,
            s.lang_cache.clone(),
            s.web_tl_page,
            s.profiles.active_translator_profile_id.clone(),
            s.config.nmt_offline.clone(),
            s.paths.models_dir.join("translation_nmt"),
        )
    };

    let tl_prof_opts: Vec<DropdownOption> = tab_profiles
        .iter()
        .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == selected_prof.id))
        .collect();

    let sel_id_dup = selected_prof.id.clone();
    let sel_id_del = selected_prof.id.clone();
    let delete_name = selected_prof.name.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Horizontal Translation Provider Tabs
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
        // Provider Description Card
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
                            TranslatorTab::DeepL => "Official DeepL Free & Pro API. Add multiple accounts and automatically rotate when quota runs out.",
                            TranslatorTab::OpenRouter => "LLM translation via OpenRouter. Prompt templates support {{source_language}}, {{target_language}}, and {{text}}.",
                            TranslatorTab::OpenAiCompatible => "Any OpenAI-compatible chat-completions API (OpenAI, Gemini, DeepSeek, Groq, local Ollama / llama.cpp).",
                            TranslatorTab::LibreTranslate => "Self-hosted or public LibreTranslate REST endpoint.",
                            TranslatorTab::OfflineOnnxNmt => "Local offline NLLB-200 / Opus-MT neural translation via ONNX Runtime — runs 100% locally with no URL or API key.",
                            TranslatorTab::WebTranslators => "Built-in web translators (39 engines) available directly in the main Translator dropdown. Configure shared request behavior below.",
                        }),
                ),
        )
        // ---- TAB 1: WEB TRANSLATORS (Clean Setting Cards + Real ComboBoxes + Paginated 39-Engine Table) ----
        .when(tab == TranslatorTab::WebTranslators, |d| {
            let web_per_page = 10usize;
            let total_web = FREE_WEB_PROVIDERS.len();
            let total_web_pages = total_web.div_ceil(web_per_page).max(1);
            let safe_wp = web_page.min(total_web_pages - 1);
            let w_start = safe_wp * web_per_page;
            let w_end = (w_start + web_per_page).min(total_web);

            let translators_cols=app.columns.table("translators",0,[(0.,155.),(90.,56.),(90.,70.),(140.,130.)]);
            let mut web_rows = div().flex().flex_col();
            for prov in &FREE_WEB_PROVIDERS[w_start..w_end] {
                let pid = format!("web:{}", prov.id);
                let is_active = active_tl_id == pid;
                let lang_cnt = languages_for_translator(
                    &TranslatorKind::WebFree { provider: prov.id.into() },
                    &lang_cache,
                )
                .len();
                let pid_use = pid.clone();
                let pid_test = pid.clone();
                let disp = prov.display_name;
                web_rows = web_rows.child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .bg(if is_active { rgba(0x22d3ee12) } else { t.bg_input })
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .text_xs()
                        .child(translators_cols.cell(0).text_color(t.text_primary).child(disp))
                        .child(div().w(translators_cols.width(1)).flex_shrink_0().text_color(t.text_secondary).child(prov.region))
                        .child(div().w(translators_cols.width(2)).flex_shrink_0().text_color(t.text_muted).child(format!("{lang_cnt} langs")))
                        .child(
                            div()
                                .w(translators_cols.width(3)).flex_shrink_0()
                                .flex()
                                .justify_end()
                                .gap(px(6.0))
                                .child(
                                    fluent_btn(t, is_active)
                                        .id(SharedString::from(format!("web-use-{}", prov.id)))
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.profiles.active_translator_profile_id = pid_use.clone();
                                            s.tl_test_engine = pid_use.clone();
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(if is_active { "Active" } else { "Use" }),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!("web-tst-{}", prov.id)))
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.tl_test_engine = pid_test.clone();
                                            cx.notify();
                                        }))
                                        .child("Test"),
                                ),
                        ),
                );
            }

            let timeout_lbl = format!("{:.0} seconds", web_params.timeout_secs);
            let sleep_lbl = if web_params.sleep_seconds < 0.05 {
                "None (0.0s)".into()
            } else {
                format!("{:.1} seconds", web_params.sleep_seconds)
            };
            let limit_lbl = format!("{} characters", web_params.limit_of_length);
            let sess_lbl = format!(
                "{} reqs / {} min",
                web_params.update_session_after_freq,
                web_params.update_session_after_seconds / 60
            );

            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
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
                                    .gap(px(6.0))
                                    .child(fluent_icon("info", 14.0, t.accent))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child("Dynamic Language Catalog & Attribution (uliontse/translators)"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        fluent_btn(t, false)
                                            .id("wp-refresh-langs")
                                            .h(px(24.0))
                                            .px(px(8.0))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                crate::model_languages::refresh(this, None, true);
                                                cx.notify();
                                            }))
                                            .child(fluent_icon("refresh", 11.0, t.text_primary))
                                            .child("Refresh Languages"),
                                    )
                                    .child(
                                        fluent_btn(t, false)
                                            .id("wp-open-uliontse")
                                            .h(px(24.0))
                                            .px(px(8.0))
                                            .on_click(|_, _, _| {
                                                let _ = open::that("https://github.com/uliontse/translators");
                                            })
                                            .child("uliontse/translators"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child("Free web translation architecture and request parameters are inspired by uliontse/translators. Supported language lists are dynamically fetched where endpoints expose them and cached locally under {base_dir}/cache/languages.json with per-engine fallback. Because free web endpoints are unofficial interfaces subject to upstream rate limits or changes, enable Fallback Chain or use official APIs / Offline ONNX NMT for heavy workloads."),
                    ),
            )
            .child(setting_card(
                t,
                "sliders",
                "Request Timeout",
                "Maximum time to wait for a web translation response before retrying or falling back.",
                combo_trigger(t, timeout_lbl, false)
                    .id("wp-timeout-cb")
                    .w(px(160.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let cur = this.state.lock().config.translator.web_params.timeout_secs;
                            let opts = [10.0f32, 15.0, 30.0, 60.0]
                                .into_iter()
                                .map(|v| {
                                    DropdownOption::simple(
                                        v.to_string(),
                                        format!("{v:.0} seconds"),
                                        (cur - v).abs() < 0.5,
                                    )
                                })
                                .collect();
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(win, ev.position, 170.0),
                                    width: 170.0,
                                    max_height: 200.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        if let Ok(v) = val.parse::<f32>() {
                                            let mut s = st_cb.lock();
                                            s.config.translator.web_params.timeout_secs = v;
                                            s.save_all();
                                        }
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
            ).locate(app,t,"request-timeout"))
            .child(setting_card(
                t,
                "history",
                "Rate-Limit Delay (sleep_seconds)",
                "Pause between consecutive web translation requests to avoid temporary IP throttling.",
                combo_trigger(t, sleep_lbl, false)
                    .id("wp-sleep-cb")
                    .w(px(160.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let cur = this.state.lock().config.translator.web_params.sleep_seconds;
                            let opts = [
                                (0.0f32, "None (0.0s)"),
                                (0.5, "0.5 seconds"),
                                (1.0, "1.0 seconds"),
                                (2.0, "2.0 seconds"),
                            ]
                            .into_iter()
                            .map(|(v, l)| DropdownOption::simple(v.to_string(), l, (cur - v).abs() < 0.05))
                            .collect();
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(win, ev.position, 170.0),
                                    width: 170.0,
                                    max_height: 200.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        if let Ok(v) = val.parse::<f32>() {
                                            let mut s = st_cb.lock();
                                            s.config.translator.web_params.sleep_seconds = v;
                                            s.save_all();
                                        }
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
            ).locate(app,t,"rate-limit-delay-sleep-seconds"))
            .child(setting_card(
                t,
                "translate",
                "Max Query Chunk Length",
                "Maximum characters sent per web request (matches translators library limit_of_length).",
                combo_trigger(t, limit_lbl, false)
                    .id("wp-limit-cb")
                    .w(px(160.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let cur = this.state.lock().config.translator.web_params.limit_of_length;
                            let opts = [2000usize, 5000, 10_000, 20_000]
                                .into_iter()
                                .map(|v| DropdownOption::simple(v.to_string(), format!("{v} characters"), cur == v))
                                .collect();
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(win, ev.position, 170.0),
                                    width: 170.0,
                                    max_height: 200.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        if let Ok(v) = val.parse::<usize>() {
                                            let mut s = st_cb.lock();
                                            s.config.translator.web_params.limit_of_length = v;
                                            s.save_all();
                                        }
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
            ).locate(app,t,"max-query-chunk-length"))
            .child(setting_card(
                t,
                "refresh",
                "Session Refresh Policy",
                "Refresh provider cookies/tokens after N requests or TTL minutes.",
                combo_trigger(t, sess_lbl, false)
                    .id("wp-sess-cb")
                    .w(px(170.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let cur_f = this.state.lock().config.translator.web_params.update_session_after_freq;
                            let opts = [
                                ("500:600", "500 reqs / 10 min", cur_f == 500),
                                ("1000:1500", "1000 reqs / 25 min", cur_f == 1000),
                                ("2000:3600", "2000 reqs / 60 min", cur_f == 2000),
                            ]
                            .into_iter()
                            .map(|(id, l, sel)| DropdownOption::simple(id, l, sel))
                            .collect();
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(win, ev.position, 190.0),
                                    width: 190.0,
                                    max_height: 160.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        if let Some((f, sec)) = val.split_once(':') {
                                            let mut s = st_cb.lock();
                                            if let Ok(fv) = f.parse::<u32>() {
                                                s.config.translator.web_params.update_session_after_freq = fv;
                                            }
                                            if let Ok(sv) = sec.parse::<u32>() {
                                                s.config.translator.web_params.update_session_after_seconds = sv;
                                            }
                                            s.save_all();
                                        }
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
            ).locate(app,t,"session-refresh-policy"))
            .child(setting_card(
                t,
                "globe",
                "Automatic Fallback Chain",
                "Automatically fall back (Google -> Bing -> Lingva -> MyMemory -> DeepL Web) if a web provider rate-limits.",
                div()
                    .id("s-web-fallback-sw")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.translator.enable_free_fallback =
                            !s.config.translator.enable_free_fallback;
                        s.save_all();
                        cx.notify();
                    }))
                    .child(fluent_switch(t, free_fallback_on)),
            ).locate(app,t,"automatic-fallback-chain"))
            .child(setting_card(
                t,
                "zap",
                "Pre-Acceleration & Edge Handling",
                "Probe fastest regional host before translating, ignore empty queries, and optionally skip truncation.",
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("wp-preaccel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.translator.web_params.if_use_preacceleration =
                                    !s.config.translator.web_params.if_use_preacceleration;
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, web_params.if_use_preacceleration, "Pre-accel")),
                    )
                    .child(
                        div()
                            .id("wp-ignore-empty")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.translator.web_params.if_ignore_empty_query =
                                    !s.config.translator.web_params.if_ignore_empty_query;
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, web_params.if_ignore_empty_query, "Ignore empty")),
                    )
                    .child(
                        div()
                            .id("wp-ignore-len")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.translator.web_params.if_ignore_limit_of_length =
                                    !s.config.translator.web_params.if_ignore_limit_of_length;
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, web_params.if_ignore_limit_of_length, "No truncate")),
                    ),
            ).locate(app,t,"pre-acceleration-edge-handling"))
            // Clean Paginated Table of all 39 Built-in Web Translators
            .child(
                group_box(t)
                    .p(px(0.0))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(12.0))
                            .py(px(8.0))
                            .border_b_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Built-in Web Translators (39 Engines)"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("web-refresh-langs")
                                    .h(px(26.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        crate::model_languages::refresh(this, None, true);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("refresh", 12.0, t.text_primary))
                                    .child("Refresh Language Cache"),
                            ),
                    )
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .bg(t.bg_control)
                            .border_b_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .gap(px(10.0))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_secondary)
                            .children(translators_cols.header(t,cx,["Engine".into(), "Region".into(), "Languages".into(), "Action".into()])),
                    )
                    .child(web_rows)
                    .child(fluent_pagination_bar(
                        t,
                        "web-tl",
                        safe_wp,
                        web_per_page,
                        total_web,
                        cx.listener(|this, _, _, cx| {
                            this.state.lock().web_tl_page = 0;
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.web_tl_page = s.web_tl_page.saturating_sub(1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.web_tl_page = (s.web_tl_page + 1).min(total_web_pages - 1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().web_tl_page = total_web_pages - 1;
                            cx.notify();
                        }),
                    )),
            )
        })
        // ---- TAB 2: OFFLINE ONNX NMT (100% LOCAL — NO BASE URL, NO API KEY!) ----
        .when(tab == TranslatorTab::OfflineOnnxNmt, |d| {
            let is_gpu = !matches!(nmt_cfg.compute_device, ComputeDevice::Cpu);
            let (onnx_cpu_ready, onnx_gpu_ready) = {
                let s = app.state.lock();
                let cpu = st_asr::ONNX_ENABLED
                    || s.runtime_packs.iter().any(|p| p.backend == "onnx" && p.ready);
                let gpu = s.runtime_packs.iter().any(|p| p.id == "onnx-gpu" && p.ready);
                (cpu, gpu)
            };
            let nmt_dir = models_dir.clone();
            let nmt_models = [
                ("onnx-nllb-200-distilled-600m", "NLLB-200 Distilled 600M (200 langs, INT8)"),
                ("onnx-opus-mt-en-ja", "Opus-MT English -> Japanese (ONNX)"),
                ("onnx-opus-mt-ja-en", "Opus-MT Japanese -> English (ONNX)"),
                ("onnx-opus-mt-en-id", "Opus-MT English -> Indonesian (ONNX)"),
                ("onnx-m2m100-418m-int8", "M2M-100 418M Multilingual (INT8)"),
            ];
            let cur_nmt_lbl = nmt_models
                .iter()
                .find(|(id, _)| *id == nmt_cfg.model_id)
                .map(|(_, l)| (*l).to_string())
                .unwrap_or_else(|| nmt_cfg.model_id.clone());

            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Compute Device"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                guarded_btn(
                                    t,
                                    "nmt-dev-cpu",
                                    !is_gpu,
                                    ActionGuard::check(
                                        onnx_cpu_ready,
                                        "Run local NMT on CPU",
                                        "Install ONNX Runtime (CPU) first",
                                    ),
                                    cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.nmt_offline.compute_device = ComputeDevice::Cpu;
                                        s.save_all();
                                        cx.notify();
                                    }),
                                )
                                .flex_1()
                                .justify_center()
                                .child("CPU"),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "nmt-dev-gpu",
                                    is_gpu,
                                    ActionGuard::check(
                                        onnx_gpu_ready,
                                        "Run local NMT on GPU",
                                        "Install ONNX Runtime (GPU) first",
                                    ),
                                    cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.nmt_offline.compute_device = ComputeDevice::Gpu;
                                        s.save_all();
                                        cx.notify();
                                    }),
                                )
                                .flex_1()
                                .justify_center()
                                .child("GPU (ONNX)"),
                            ),
                    ),
            )
            .child(setting_card(
                t,
                "cpu",
                "Local NMT Model",
                format!("Weights folder: {}", nmt_dir.display()),
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        combo_trigger(t, cur_nmt_lbl, false)
                            .id("nmt-model-cb")
                            .w(px(270.0))
                            .h(px(28.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur = this.state.lock().config.nmt_offline.model_id.clone();
                                    let opts = nmt_models
                                        .iter()
                                        .map(|(id, l)| DropdownOption::simple(*id, *l, *id == cur))
                                        .collect();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 300.0),
                                            width: 300.0,
                                            max_height: 240.0,
                                            searchable: true,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                let mut s = st_cb.lock();
                                                s.config.nmt_offline.model_id = val;
                                                s.save_all();
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("nmt-open-dir")
                            .h(px(28.0))
                            .on_click(move |_, _, _| {
                                let _ = std::fs::create_dir_all(&nmt_dir);
                                let _ = open::that(&nmt_dir);
                            })
                            .child("Open folder"),
                    ),
            ).locate(app,t,"local-nmt-model"))
            .child(setting_card(
                t,
                "sliders",
                "Decoding Parameters",
                "Tune beam search width and maximum output token length for offline NMT.",
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        combo_trigger(t, format!("Beam {}", nmt_cfg.beam_size), false)
                            .id("nmt-beam-cb")
                            .w(px(110.0))
                            .h(px(28.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur = this.state.lock().config.nmt_offline.beam_size;
                                    let opts = (1..=5u32)
                                        .map(|b| DropdownOption::simple(b.to_string(), format!("Beam {b}"), b == cur))
                                        .collect();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 140.0),
                                            width: 140.0,
                                            max_height: 200.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(v) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    s.config.nmt_offline.beam_size = v;
                                                    s.save_all();
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    )
                    .child(
                        combo_trigger(t, format!("{} tokens", nmt_cfg.max_output_length), false)
                            .id("nmt-maxlen-cb")
                            .w(px(120.0))
                            .h(px(28.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur = this.state.lock().config.nmt_offline.max_output_length;
                                    let opts = [128u32, 256, 512, 1024]
                                        .into_iter()
                                        .map(|m| DropdownOption::simple(m.to_string(), format!("{m} tokens"), m == cur))
                                        .collect();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 150.0),
                                            width: 150.0,
                                            max_height: 200.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(v) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    s.config.nmt_offline.max_output_length = v;
                                                    s.save_all();
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    ),
            ).locate(app,t,"decoding-parameters"))
        })
        // ---- API PROVIDERS ONLY (LibreTranslate, OpenRouter, OpenAI-Compatible, DeepL) ----
        .when(
            !matches!(tab, TranslatorTab::WebTranslators | TranslatorTab::OfflineOnnxNmt),
            |d| {
                let is_pro = selected_prof.base_url.contains("api.deepl.com")
                    && !selected_prof.base_url.contains("api-free.deepl.com");
                d.child(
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
                                    div()
                                        .flex_1()
                                        .child(
                                            combo_trigger(t, selected_prof.dropdown_label(), false)
                                                .id("s-tl-prof-cb")
                                                .w_full()
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                        cx.stop_propagation();
                                                        let st = this.state.clone();
                                                        let st_cb = st.clone();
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
                                                                searchable: true,
                                                                options: tl_prof_opts.clone(),
                                                                on_select: Arc::new(move |pid| {
                                                                    let mut s = st_cb.lock();
                                                                    s.settings_selected_tl_profile_id = pid.clone();
                                                                    s.tl_test_engine = pid.clone();
                                                                    let _ = s.profiles.set_active_translator(&pid);
                                                                    s.save_all();
                                                                }),
                                                            },
                                                            cx,
                                                        );
                                                    }),
                                                ),
                                        ),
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
                                                    _ => (
                                                        TranslatorKind::LibreTranslate,
                                                        "http://localhost:5000",
                                                        "",
                                                    ),
                                                };
                                                s.profiles.add_translator_profile(TranslatorProfile {
                                                    id: id.clone(),
                                                    name: format!("Profile {n}"),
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
                                .child(guarded_icon_btn(
                                    t,
                                    "s-tl-prof-dup",
                                    "copy",
                                    false,
                                    ActionGuard::ready("Duplicate selected Translator profile"),
                                    cx.listener(move |this, _, _, cx| {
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
                                    }),
                                ))
                                .child(guarded_icon_btn(
                                    t,
                                    "s-tl-prof-del",
                                    "trash",
                                    false,
                                    ActionGuard::check(
                                        tab_profiles.len() > 1,
                                        "Delete selected Translator profile",
                                        "Keep at least one profile in this provider tab",
                                    ),
                                    cx.listener(move |this, _, _, cx| {
                                        let sel_id_del = sel_id_del.clone();
                                        this.state.lock().request_confirm(
                                            "Delete translator profile?",
                                            format!("Delete the profile “{delete_name}”? This will remove its saved settings."),
                                            "Delete", true, move |s| {
                                                if let Err(e) = s.profiles.delete_translator_profile(&sel_id_del) {
                                                    s.set_notice(InfoSeverity::Warning, e.to_string());
                                                } else {
                                                    s.settings_selected_tl_profile_id =
                                                        s.profiles.active_translator_profile_id.clone();
                                                    s.save_all();
                                                }
                                            });
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(form_row(t, "Profile name:", app.tl_prof_name_input.clone()))
                        // Only show Base URL for providers that actually accept a custom server URL!
                        .when(
                            matches!(tab, TranslatorTab::LibreTranslate | TranslatorTab::OpenAiCompatible),
                            |d| {
                                d.child(form_row(
                                    t,
                                    if tab == TranslatorTab::LibreTranslate { "Server URL:" } else { "Base URL:" },
                                    app.tl_prof_url_input.clone(),
                                ))
                            },
                        )
                        // DeepL uses a clean Free vs Pro API tier ComboBox instead of a raw URL box
                        .when(tab == TranslatorTab::DeepL, |d| {
                            d.child(form_row(
                                t,
                                "API Tier:",
                                combo_trigger(
                                    t,
                                    if is_pro { "DeepL Pro (api.deepl.com)" } else { "DeepL Free (api-free.deepl.com)" },
                                    false,
                                )
                                .id("deepl-tier-cb")
                                .w(px(260.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts = vec![
                                            DropdownOption::simple(
                                                "https://api-free.deepl.com/v2/translate",
                                                "DeepL Free (api-free.deepl.com)",
                                                !is_pro,
                                            ),
                                            DropdownOption::simple(
                                                "https://api.deepl.com/v2/translate",
                                                "DeepL Pro (api.deepl.com)",
                                                is_pro,
                                            ),
                                        ];
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let url_inp = this.tl_prof_url_input.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 270.0),
                                                width: 270.0,
                                                max_height: 140.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |url| {
                                                    let mut s = st_cb.lock();
                                                    let sel = s.settings_selected_tl_profile_id.clone();
                                                    if let Some(p) = s.profiles.translator_profiles.iter_mut().find(|x| x.id == sel) {
                                                        p.base_url = url;
                                                    }
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                        let _ = url_inp;
                                    }),
                                ),
                            ))
                        })
                        .child(form_row(
                            t,
                            if tab == TranslatorTab::LibreTranslate { "API Key (opt):" } else { "API Key:" },
                            app.tl_prof_key_input.clone(),
                        ))
                        .when(
                            matches!(tab, TranslatorTab::OpenRouter | TranslatorTab::OpenAiCompatible),
                            |d| {
                                d.child(form_row(t, "Model:", app.tl_prof_model_input.clone()))
                                    .child(form_row_top(t, "System prompt:", app.tl_prof_prompt_input.clone()).locate(app,t,if tab == TranslatorTab::OpenRouter {"openrouter-prompt"}else{"openai-prompt"}))
                            },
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
            },
        )
        // DeepL Multi-Account Routing & Quota Bar (with real Pool Mode ComboBox!)
        .when(tab == TranslatorTab::DeepL, |d| {
            let pool_lbl = match pool_mode.as_str() {
                "chain" => "Smart Chain",
                "random" => "Smart Random",
                _ => "Single account (selected profile)",
            };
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
                            .flex_wrap()
                            .child(div().text_xs().text_color(t.text_secondary).child("Pool mode:"))
                            .child(
                                combo_trigger(t, pool_lbl, false)
                                    .id("deepl-pool-cb")
                                    .w(px(230.0))
                                    .h(px(28.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                            cx.stop_propagation();
                                            let cur = this.state.lock().profiles.deepl_pool_mode.clone();
                                            let opts = vec![
                                                DropdownOption::simple("single", "Single account (selected profile)", cur == "single"),
                                                DropdownOption::simple("chain", "Smart Chain", cur == "chain"),
                                                DropdownOption::simple("random", "Smart Random", cur == "random"),
                                            ];
                                            let st = this.state.clone();
                                            let st_cb = st.clone();
                                            DropdownPopupWindow::open(
                                                st,
                                                DropdownRequest {
                                                    screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                                                    width: 240.0,
                                                    max_height: 160.0,
                                                    searchable: false,
                                                    options: opts,
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.profiles.deepl_pool_mode = val;
                                                        s.save_all();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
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
        // Translator Language List & Manual Override (applies to Web, DeepL, Libre, NMT, LLM)
        .child({
            let (
                tl_entries_ov,
                target_id,
                cache_key,
                eff_langs,
                is_manual_tl,
                is_dynamic_tl,
                sync_tl_txt,
                refreshing_tl,
            ) = {
                let mut s = app.state.lock();
                let entries = s.translator_combobox_entries();
                if !entries.iter().any(|(id, _)| id == &s.tl_lang_override_target) {
                    if let Some((first, _)) = entries.first() {
                        s.tl_lang_override_target = first.clone();
                    }
                }
                let tid = s.tl_lang_override_target.clone();
                let (kind, _) = s.resolve_translator_by_id(&tid);
                let ckey = st_core::translator_cache_key(&kind);
                let langs = st_core::languages_for_translator(&kind, &s.lang_cache);
                let manual = s.lang_cache.has_manual_provider(&ckey);
                let dynamic = st_core::translator_has_dynamic_source(&ckey);
                (
                    entries,
                    tid,
                    ckey,
                    langs,
                    manual,
                    dynamic,
                    s.pending_tl_lang_input_sync.take(),
                    s.language_refresh,
                )
            };
            if let Some(txt) = sync_tl_txt {
                app.tl_lang_override_input
                    .update(cx, |i, cx| i.set_value(txt, cx));
            }
            let target_lbl = tl_entries_ov
                .iter()
                .find(|(id, _)| id == &target_id)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| target_id.clone());
            let tl_dd_opts: Vec<DropdownOption> = tl_entries_ov
                .iter()
                .map(|(id, lbl)| DropdownOption::simple(id.clone(), lbl.clone(), id == &target_id))
                .collect();
            let eff_csv = st_core::format_language_list(&eff_langs);
            let eff_count = eff_langs.iter().filter(|l| l.code != "auto").count();
            let ckey_save = cache_key.clone();
            let ckey_reset = cache_key.clone();
            let eff_csv_load = eff_csv.clone();

            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Translator Language List & Manual Override"),
                                )
                                .child(badge(
                                    if is_manual_tl {
                                        rgba(0xf59e0b22)
                                    } else if is_dynamic_tl {
                                        rgba(0x22d3ee1f)
                                    } else {
                                        t.bg_control
                                    },
                                    if is_manual_tl {
                                        t.warning
                                    } else if is_dynamic_tl {
                                        t.accent
                                    } else {
                                        t.text_secondary
                                    },
                                    if is_manual_tl {
                                        "Manual override"
                                    } else if is_dynamic_tl {
                                        "Dynamic (live refresh)"
                                    } else {
                                        "Hardcoded default"
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(format!("{eff_count} languages")),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "tl-lang-refresh-ov",
                                        false,
                                        ActionGuard::check(
                                            !refreshing_tl,
                                            "Refresh dynamic translator language lists (Google, Bing, Lingva, SimplyTranslate, DeepL API, LibreTranslate)",
                                            "Language refresh in progress",
                                        ),
                                        cx.listener(|this, _, _, cx| {
                                            crate::model_languages::refresh(this, None, true);
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .child(fluent_icon("refresh", 11.0, t.text_primary))
                                    .child("Refresh"),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Only Google, Bing, Lingva, SimplyTranslate, DeepL (with API key), and LibreTranslate fetch languages online; other translators use built-in defaults. Override any translator's language list below (comma-separated, optional code=Name). Manual overrides persist in languages.json and are never overwritten by Refresh."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(div().w(px(120.0)).text_xs().text_color(t.text_secondary).child("Translator:"))
                        .child(
                            combo_trigger(t, target_lbl, false)
                                .id("tl-lang-ov-cb")
                                .debug_selector(|| "tl-lang-ov-cb".into())
                                .w(px(260.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let opts = tl_dd_opts.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 320.0,
                                                searchable: true,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    s.tl_lang_override_target = val.clone();
                                                    let (kind, _) = s.resolve_translator_by_id(&val);
                                                    let langs = st_core::languages_for_translator(
                                                        &kind,
                                                        &s.lang_cache,
                                                    );
                                                    s.pending_tl_lang_input_sync =
                                                        Some(st_core::format_language_list(&langs));
                                                    s.notify_ui();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("tl-lang-load-cur")
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.tl_lang_override_input
                                        .update(cx, |i, cx| i.set_value(eff_csv_load.clone(), cx));
                                    cx.notify();
                                }))
                                .child("Load current"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_wrap()
                        .child(div().flex_1().min_w(px(220.0)).child(app.tl_lang_override_input.clone()))
                        .child(
                            fluent_btn(t, true)
                                .id("tl-lang-save-ov")
                                .debug_selector(|| "tl-lang-save-ov".into())
                                .h(px(28.0))
                                .px(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let raw = this.tl_lang_override_input.read(cx).value();
                                    let mut s = this.state.lock();
                                    let parsed = st_core::parse_manual_language_list(&raw, &s.lang_cache);
                                    if parsed.is_empty() {
                                        s.set_notice(
                                            InfoSeverity::Warning,
                                            "Enter at least one valid language code (letters, digits, '-' or '_').",
                                        );
                                    } else {
                                        let cnt = parsed.len();
                                        s.lang_cache.set_manual_provider(ckey_save.clone(), parsed);
                                        s.save_lang_cache();
                                        s.set_notice(
                                            InfoSeverity::Success,
                                            format!("Saved manual override ({cnt} entries) for {ckey_save}."),
                                        );
                                    }
                                    drop(s);
                                    cx.notify();
                                }))
                                .child("Save Override"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tl-lang-reset-ov",
                                false,
                                ActionGuard::check(
                                    is_manual_tl,
                                    "Clear manual override and restore dynamic/default languages",
                                    "No manual override is set for this translator",
                                ),
                                cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.lang_cache.clear_manual_provider(&ckey_reset);
                                    s.save_lang_cache();
                                    let (kind, _) = s.resolve_translator_by_id(&s.tl_lang_override_target);
                                    let langs = st_core::languages_for_translator(&kind, &s.lang_cache);
                                    s.pending_tl_lang_input_sync =
                                        Some(st_core::format_language_list(&langs));
                                    s.set_notice(
                                        InfoSeverity::Info,
                                        format!("Cleared manual language override for {ckey_reset}."),
                                    );
                                    drop(s);
                                    cx.notify();
                                }),
                            )
                            .h(px(28.0))
                            .px(px(10.0))
                            .child("Reset to Default"),
                        ),
                )
        })
        // Interactive Translator Tester
        .child(settings_more::render_translator_tester_card(app, t, cx))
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
            switch_translation_tab(this, target, cx);
        }))
}

pub(super) fn switch_translation_tab(
    this: &mut SpeechTranslateApp,
    target: TranslatorTab,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let anim_cfg = {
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
            s.settings_selected_tl_profile_id = first.clone();
            s.tl_test_engine = first;
        } else if target == TranslatorTab::WebTranslators {
            if s.profiles.active_translator_profile_id.starts_with("web:") {
                s.tl_test_engine = s.profiles.active_translator_profile_id.clone();
            } else {
                s.tl_test_engine = "web:google".into();
            }
        }
        s.config.animations.clone()
    };
    this.animator.trigger_tab_switch(&anim_cfg);
    this.load_selected_settings_profiles_into_inputs(cx);
    cx.notify();
}

// ---------------------------------------------------------------------------
// STORAGE (Image #15): Multi-Color Segmented Breakdown Bar + Cleanup Rows
// ---------------------------------------------------------------------------
#[derive(Default)]
pub(crate) struct StorageChart {
    paths: Vec<std::path::PathBuf>,
    totals: Arc<parking_lot::Mutex<Option<[u64; 7]>>>,
    refreshed: Option<std::time::Instant>,
    hovered: Option<usize>,
}

fn storage_graph(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    values: [u64; 7],
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let names = [
        "Models", "Exports", "Logs", "Cache", "Config", "Runtimes", "Filters",
    ];
    let colors = [
        t.accent,
        t.success,
        rgb(0xb983e8),
        t.warning,
        rgb(0x8b99ad),
        rgb(0x617bea),
        rgb(0xd86093),
    ];
    let total = values.iter().sum::<u64>();
    let hover = app.storage_chart.hovered;
    let mut bar = div()
        .w_full()
        .h(px(22.))
        .flex()
        .rounded(px(5.))
        .overflow_hidden()
        .bg(t.bg_input);
    let mut legend = div().flex().flex_wrap().gap(px(6.));
    let mut start = 0.;
    for (i, bytes) in values.iter().enumerate() {
        let fraction = *bytes as f32 / total.max(1) as f32;
        let on = hover == Some(i);
        let handler = move |app: &mut SpeechTranslateApp,
                            over: &bool,
                            _: &mut Window,
                            cx: &mut Context<SpeechTranslateApp>| {
            if *over || app.storage_chart.hovered == Some(i) {
                app.storage_chart.hovered = over.then_some(i);
                cx.notify();
            }
        };
        if *bytes > 0 {
            bar = bar.child(
                div()
                    .id(("storage-part", i))
                    .debug_selector(move || format!("storage-part-{i}"))
                    .w(relative(fraction))
                    .h_full()
                    .bg(colors[i])
                    .when(hover.is_some() && !on, |d| d.opacity(0.5))
                    .when(on, |d| d.border_2().border_color(t.text_primary))
                    .on_hover(cx.listener(handler)),
            );
        }
        legend = legend.child(
            div()
                .id(("usage-label", i))
                .debug_selector(move || format!("usage-label-{i}"))
                .flex()
                .items_center()
                .gap(px(5.))
                .px(px(7.))
                .py(px(5.))
                .rounded(px(4.))
                .when(on, |d| d.bg(t.bg_control_hover))
                .on_hover(cx.listener(handler))
                .child(div().size(px(9.)).rounded(px(2.)).bg(colors[i]))
                .child(names[i])
                .child(div().text_color(t.text_secondary).child(fmt_bytes(*bytes))),
        );
        if on {
            start = values[..i].iter().sum::<u64>() as f32 / total.max(1) as f32 + fraction / 2.;
        }
    }
    let detail = if let Some(i) = hover {
        format!(
            "{}   ·   {}   ·   {:.2}%   ·   {} bytes",
            names[i],
            fmt_bytes(values[i]),
            values[i] as f64 * 100. / total.max(1) as f64,
            values[i]
        )
    } else if app.storage_chart.totals.lock().is_none() {
        "Calculating storage usage…".into()
    } else {
        let (largest, bytes) = values
            .iter()
            .enumerate()
            .max_by_key(|(_, v)| *v)
            .unwrap_or((0, &0));
        if total == 0 {
            "Total 0 bytes".into()
        } else {
            format!(
                "Total {}   ·   Largest category   {}   ·   {} ({:.1}%)",
                fmt_bytes(total),
                names[largest],
                fmt_bytes(*bytes),
                *bytes as f64 * 100. / total as f64
            )
        }
    };
    div()
        .flex()
        .flex_col()
        .text_xs()
        .gap(px(5.))
        .child(bar)
        .child(div().h(px(6.)).relative().when(hover.is_some(), |d| {
            d.child(
                div()
                    .absolute()
                    .left(relative(start))
                    .w(px(2.))
                    .h_full()
                    .bg(t.text_primary),
            )
        }))
        .child(
            div()
                .when(hover.is_some(), |d| {
                    d.debug_selector(|| "storage-selection".into())
                })
                .text_color(if hover.is_some() {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .child(detail),
        )
        .child(legend)
}

fn render_storage(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (paths, cfg) = {
        let s = app.state.lock();
        (s.paths.clone(), s.config.clone())
    };
    let dirs = [
        paths.models_dir.clone(),
        paths.exports_dir.clone(),
        paths.logs_dir.clone(),
        paths.cache_dir.clone(),
        paths.config_dir.clone(),
        paths.runtimes_dir.clone(),
        paths.hallucinations_dir.clone(),
    ];
    let cache = &mut app.storage_chart;
    if cache.paths != dirs
        || cache
            .refreshed
            .is_none_or(|time| time.elapsed().as_secs() > 30 && cache.totals.lock().is_some())
    {
        cache.paths = dirs.to_vec();
        cache.refreshed = Some(std::time::Instant::now());
        cache.totals = Default::default();
        let totals = cache.totals.clone();
        let state = app.state.clone();
        std::thread::spawn(move || {
            let measured = dirs.map(|p| dir_size(&p));
            *totals.lock() = Some(measured);
            state.lock().notify_ui();
        });
    }
    let values = cache.totals.lock().unwrap_or_default();
    let [
        models_bytes,
        exports_bytes,
        logs_bytes,
        cache_bytes,
        config_bytes,
        rt_bytes,
        h_bytes,
    ] = values;
    let total = values.iter().sum::<u64>();
    let graph = storage_graph(app, t, values, cx);

    let base_dir = paths.base_dir.clone();
    let is_custom_dir = |val: &str| !val.trim().is_empty() && val != "auto";

    let build_row = |slot: &'static str,
                     title: &'static str,
                     dir_path: std::path::PathBuf,
                     bytes: u64,
                     is_override: bool,
                     cx: &mut Context<SpeechTranslateApp>| {
        let open_path = dir_path.clone();
        let sub = if is_override {
            format!("{}  (Custom path)", dir_path.display())
        } else {
            format!("{}  (Follows base dir)", dir_path.display())
        };
        setting_card(
            t,
            "folder",
            title,
            sub,
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().text_xs().text_color(t.text_secondary).pr(px(4.0)).child(fmt_bytes(bytes)))
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("st-chg-{slot}")),
                        false,
                        ActionGuard::ready(format!("Choose a custom folder for {title}")),
                        cx.listener(move |this, _, _, _| {
                            let st = this.state.clone();
                            let t_dlg = format!("Choose {title} Directory");
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title(t_dlg)
                                    .pick_folder()
                                {
                                    let mut s = st.lock();
                                    s.set_dir_override(slot, Some(dir));
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Updated {title} directory."),
                                    );
                                    s.notify_ui();
                                }
                            });
                        }),
                    )
                    .h(px(26.0))
                    .px(px(8.0))
                    .child("Change..."),
                )
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("st-rst-{slot}")),
                        false,
                        ActionGuard::check(
                            is_override,
                            format!("Reset {title} back to default under base dir"),
                            format!("{title} already follows the base directory"),
                        ),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().request_confirm(
                                format!("Reset {title} Path?"),
                                format!("Reset {title} back to the default subdirectory under your base storage location? Existing files on disk will not be deleted."),
                                "Reset Path",
                                false,
                                move |s| {
                                    s.set_dir_override(slot, None);
                                    s.set_notice(
                                        InfoSeverity::Info,
                                        format!("Reset {title} back to base directory default."),
                                    );
                                },
                            );
                            cx.notify();
                        }),
                    )
                    .h(px(26.0))
                    .px(px(8.0))
                    .child("Reset"),
                )
                .child(
                    fluent_btn(t, false)
                        .id(SharedString::from(format!("st-open-{slot}")))
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(move |_, _, _| {
                            let _ = std::fs::create_dir_all(&open_path);
                            let _ = open::that(&open_path);
                        })
                        .child("Open"),
                ),
        )
    };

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
                            div().locate(app,t,"storage-cache")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(format!("Storage Usage  ·  {} total", fmt_bytes(total))),
                        )
                        .child(
                            fluent_btn(t, true)
                                .id("st-clean-caches")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.storage_chart.refreshed=None;
                                    let (logs_dir, cache_dir) = {
                                        let s = this.state.lock();
                                        (s.paths.logs_dir.clone(), s.paths.cache_dir.clone())
                                    };
                                    let _ = std::fs::remove_dir_all(&logs_dir);
                                    let _ = std::fs::create_dir_all(&logs_dir);
                                    let _ = std::fs::remove_dir_all(&cache_dir);
                                    let _ = std::fs::create_dir_all(&cache_dir);
                                    this.state.lock().set_notice(InfoSeverity::Success, "Cleaned safe log & temp caches.");
                                    cx.notify();
                                }))
                                .child("Clean Safe Caches"),
                        ),
                )
                .child(graph),
        )
        .child(setting_card(
            t,
            "storage",
            "App Base Data Directory",
            format!(
                "{} · Sub-folders follow this base directory unless overridden below",
                base_dir.display()
            ),
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    guarded_btn(
                        t,
                        "st-change-base",
                        true,
                        ActionGuard::ready("Choose a new base directory for SQLite DB, runtimes, models, hallucinations, exports, cache, and logs"),
                        cx.listener(|this, _, _, _| {
                            let st = this.state.clone();
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title("Choose Speech Translate Base Data Directory")
                                    .pick_folder()
                                {
                                    let mut s = st.lock();
                                    if let Err(e) = s.relocate_base_dir(dir) {
                                        s.set_notice(
                                            InfoSeverity::Error,
                                            format!("Failed to switch base dir: {e}"),
                                        );
                                    }
                                    s.notify_ui();
                                }
                            });
                        }),
                    )
                    .h(px(26.0))
                    .child("Change Base Dir..."),
                )
                .child(
                    fluent_btn(t, false)
                        .id("st-open-base")
                        .h(px(26.0))
                        .on_click(cx.listener(move |_, _, _, _| {
                            let _ = open::that(&base_dir);
                        }))
                        .child("Open"),
                ),
        ))
        .child(build_row("runtimes", "Managed Runtimes", paths.runtimes_dir.clone(), rt_bytes, is_custom_dir(&cfg.runtimes_dir), cx))
        .child(build_row("models", "AI Models & Weights", paths.models_dir.clone(), models_bytes, is_custom_dir(&cfg.models_dir), cx))
        .child(build_row("hallucinations", "Hallucination Packs", paths.hallucinations_dir.clone(), h_bytes, is_custom_dir(&cfg.hallucinations_dir), cx))
        .child(build_row("exports", "Subtitle & Audio Exports", paths.exports_dir.clone(), exports_bytes, is_custom_dir(&cfg.exports_dir), cx))
        .child(build_row("cache", "App & TTS Cache", paths.cache_dir.clone(), cache_bytes, is_custom_dir(&cfg.cache_dir), cx))
        .child(build_row("logs", "Application Logs", paths.logs_dir.clone(), logs_bytes, is_custom_dir(&cfg.logs_dir), cx))
        .child(storage_row(t, "Config & Profiles", c_dir.display().to_string(), fmt_bytes(config_bytes), "st-open-c", cx.listener(move |_, _, _, _| { let _ = open::that(&c_dir); })))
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
            .child(
                fluent_btn(t, false)
                    .id(id)
                    .h(px(26.0))
                    .on_click(on_open)
                    .child("Open"),
            ),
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
    let (snap, devs, dev_page) = {
        let s = app.state.lock();
        (
            s.telemetry_snapshot.clone(),
            s.audio_devices.clone(),
            s.audio_dev_page,
        )
    };

    let per_page = 12usize;
    let total_devs = devs.len();
    let total_pages = total_devs.div_ceil(per_page).max(1);
    let safe_page = dev_page.min(total_pages - 1);
    let start = safe_page * per_page;
    let end = (start + per_page).min(total_devs);

    let devices_cols = app.columns.table(
        "devices",
        1,
        [
            (30., 20.),
            (0., 150.),
            (120., 60.),
            (80., 55.),
            (60., 30.),
            (60., 40.),
        ],
    );
    let mut dev_rows = div().flex().flex_col();
    for (offset, d) in devs[start..end].iter().enumerate() {
        let i = start + offset;
        dev_rows = dev_rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .text_xs()
                .child(
                    div()
                        .w(devices_cols.width(0))
                        .flex_shrink_0()
                        .text_color(t.text_muted)
                        .child(format!("{}", i + 1)),
                )
                .child(
                    devices_cols
                        .cell(1)
                        .text_color(t.text_primary)
                        .child(d.name.clone()),
                )
                .child(
                    div()
                        .w(devices_cols.width(2))
                        .flex_shrink_0()
                        .text_color(t.accent)
                        .child(format!("{:?}", d.kind)),
                )
                .child(
                    div()
                        .w(devices_cols.width(3))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(
                            d.sample_rate
                                .map(|r| format!("{r} Hz"))
                                .unwrap_or_else(|| "—".into()),
                        ),
                )
                .child(
                    div()
                        .w(devices_cols.width(4))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(
                            d.channels
                                .map(|c| format!("{c} ch"))
                                .unwrap_or_else(|| "—".into()),
                        ),
                )
                .child(
                    div()
                        .w(devices_cols.width(5))
                        .flex_shrink_0()
                        .text_color(if d.is_default {
                            t.success
                        } else {
                            t.text_muted
                        })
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
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("GPU & Compute Verification"))
                        .child(
                            fluent_btn(t, false)
                                .id("hw-refresh")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::AppState::refresh_hardware(&this.state);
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
            group_box(t).locate(app,t,"audio-hardware")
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
                        .children(devices_cols.header(t,cx,["#".into(), "Connected Audio Device".into(), "Mode".into(), "Rate".into(), "Ch".into(), "Default".into()])),
                )
                .child(dev_rows)
                .child(fluent_pagination_bar(
                    t,
                    "hw-dev",
                    safe_page,
                    per_page,
                    total_devs,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().audio_dev_page = 0;
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.audio_dev_page = s.audio_dev_page.saturating_sub(1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.audio_dev_page = (s.audio_dev_page + 1).min(total_pages - 1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().audio_dev_page = total_pages - 1;
                        cx.notify();
                    }),
                )),
        )
}

// ---------------------------------------------------------------------------
// Remaining Clean Settings Sections (General, Appearance, AudioVad, Tts, Proxy, Hotkeys, Overlays, IPC)
// ---------------------------------------------------------------------------
fn render_general(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, paths) = {
        let s = app.state.lock();
        (s.config.clone(), s.paths.clone())
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("General"))
        .child(setting_card(
            t,
            "storage",
            "App Base Data Directory",
            format!(
                "{} · Sub-folders automatically follow {{base_dir}}/{{feature}}/{{sub}}",
                paths.base_dir.display()
            ),
            guarded_btn(
                t,
                "gen-change-base",
                true,
                ActionGuard::ready("Relocate the entire Speech Translate data directory"),
                cx.listener(|this, _, _, _| {
                    let st = this.state.clone();
                    std::thread::spawn(move || {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title("Choose Speech Translate Base Data Directory")
                            .pick_folder()
                        {
                            let mut s = st.lock();
                            if let Err(e) = s.relocate_base_dir(dir) {
                                s.set_notice(
                                    InfoSeverity::Error,
                                    format!("Failed to relocate base dir: {e}"),
                                );
                            }
                            s.notify_ui();
                        }
                    });
                }),
            )
            .child("Change Folder..."),
        ).locate(app,t,"app-base-data-directory"))
        .child(setting_card(
            t,
            "globe",
            "Show language flags",
            "Display country/language flags next to language names in dropdowns and toolbar triggers.",
            div()
                .id("gen-lang-flags")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.show_language_flags = !s.config.show_language_flags;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.show_language_flags)),
        ).locate(app,t,"show-language-flags"))
        .child(setting_card(
            t,
            "translate",
            "Show language codes",
            "Display ISO codes (such as [EN], [JA], [ID]) alongside language names in selectors.",
            div()
                .id("gen-lang-codes")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.show_language_codes = !s.config.show_language_codes;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.show_language_codes)),
        ).locate(app,t,"show-language-codes"))
        .child(setting_card(
            t,
            "layout",
            "Remember previous window size & state",
            "Restore the main window's last dimensions, position, maximized, and fullscreen state on launch.",
            div()
                .id("gen-rem-win")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.remember_window_size = !s.config.remember_window_size;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.remember_window_size)),
        ).locate(app,t,"remember-previous-window-size-state"))
        .child(setting_card(
            t,
            "overlay",
            "Initial Window Size",
            format!(
                "Default startup size ({:.0} x {:.0} px) when Remember Window Size is off or on first launch.",
                cfg.initial_window_width, cfg.initial_window_height
            ),
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    combo_trigger(
                        t,
                        format!(
                            "{:.0} x {:.0}",
                            cfg.initial_window_width, cfg.initial_window_height
                        ),
                        false,
                    )
                    .id("gen-init-size-cb")
                    .w(px(148.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let (cw, ch) = {
                                let s = this.state.lock();
                                (s.config.initial_window_width, s.config.initial_window_height)
                            };
                            let presets = [
                                ("1024x680", "1024 x 680 (Compact)"),
                                ("1240x760", "1240 x 760 (Default)"),
                                ("1440x860", "1440 x 860 (Wide)"),
                                ("1600x940", "1600 x 940 (Large)"),
                                ("1920x1080", "1920 x 1080 (Full HD)"),
                            ];
                            let cur_key = format!("{cw:.0}x{ch:.0}");
                            let opts = presets
                                .into_iter()
                                .map(|(k, lbl)| DropdownOption::simple(k, lbl, cur_key == k))
                                .collect();
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(win, ev.position, 210.0),
                                    width: 210.0,
                                    max_height: 220.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        if let Some((w_s, h_s)) = val.split_once('x') {
                                            if let (Ok(w), Ok(h)) = (w_s.parse::<f32>(), h_s.parse::<f32>()) {
                                                let mut s = st_cb.lock();
                                                s.config.initial_window_width = w.clamp(760.0, 3840.0);
                                                s.config.initial_window_height = h.clamp(520.0, 2160.0);
                                                s.save_all();
                                            }
                                        }
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-w-dn")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_width = (s.config.initial_window_width - 40.0).max(760.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("W-"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-w-up")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_width = (s.config.initial_window_width + 40.0).min(3840.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("W+"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-h-dn")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_height = (s.config.initial_window_height - 40.0).max(520.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("H-"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-init-h-up")
                        .h(px(28.0))
                        .px(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.initial_window_height = (s.config.initial_window_height + 40.0).min(2160.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("H+"),
                ),
        ).locate(app,t,"initial-window-size"))
        .child(setting_card(
            t,
            "overlay",
            "Close to system tray",
            "Keep Speech Translate running quietly in the system tray when clicking the window close button (X).",
            div()
                .id("gen-close-tray")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.close_to_tray = !s.config.close_to_tray;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.close_to_tray)),
        ).locate(app,t,"close-to-system-tray"))
        .child(setting_card(
            t,
            "info",
            "Notify when minimized to tray",
            "Show a notification when closing the window keeps Speech Translate running in the background.",
            div()
                .id("gen-notify-tray")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.notify_on_minimize_to_tray = !s.config.notify_on_minimize_to_tray;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.notify_on_minimize_to_tray)),
        ).locate(app,t,"notify-when-minimized-to-tray"))
        .child(setting_card(
            t,
            "sparkles",
            "Setup & Onboarding",
            "Re-open the guided setup wizard to review speech engines, runtimes, audio devices, and overlay modes.",
            fluent_btn(t, false)
                .id("gen-redo-onboard")
                .on_click(cx.listener(|this, _, _, cx| {
                    crate::general_modals::OnboardingWindow::open(this.state.clone(), cx);
                }))
                .child("Redo onboarding..."),
        ).locate(app,t,"setup-onboarding"))
        .child(setting_card(
            t,
            "terminal",
            "Release Notes & Changelog",
            "Browse Speech Translate version history, new features, and fixes in a timeline viewer.",
            fluent_btn(t, false)
                .id("gen-view-changelog")
                .on_click(cx.listener(|this, _, _, cx| {
                    crate::general_modals::ChangelogWindow::open(this.state.clone(), cx);
                }))
                .child("View Changelog..."),
        ).locate(app,t,"release-notes-changelog"))
        .child(setting_card(
            t,
            "download",
            "Check for updates on launch",
            "Automatically check GitHub Releases for newer Speech Translate versions when the app starts.",
            div()
                .id("gen-check-upd")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.check_updates_on_start = !s.config.check_updates_on_start;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.check_updates_on_start)),
        ).locate(app,t,"check-for-updates-on-launch"))
}

fn render_transcription(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, _paths, sync_rows, sync_words) = {
        let mut s = app.state.lock();
        (
            s.config.clone(),
            s.paths.clone(),
            s.pending_max_rows_input_sync.take(),
            s.pending_max_words_input_sync.take(),
        )
    };
    if let Some(n) = sync_rows {
        app.main_max_rows_input
            .update(cx, |i, cx| i.set_value(n.to_string(), cx));
    }
    if let Some(n) = sync_words {
        app.main_max_words_input
            .update(cx, |i, cx| i.set_value(n.to_string(), cx));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Transcription"))
        .child(setting_card(
            t,
            "mic-speaker",
            "Confirm before transcription",
            "Review devices, languages and processing options when starting from Transcribe, Quick Control or the overlay. Hotkeys and IPC start immediately.",
            div()
                .id("gen-confirm-capture")
                .on_click(cx.listener(|this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        s.config.confirm_transcription = !s.config.confirm_transcription;
                        s.mark_save_dirty();
                    }
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.confirm_transcription)),
        ).locate(app,t,"confirm-before-transcription"))
        .child(setting_card(
            t,
            "waveform",
            "Live output",
            "Preview speech before silence. The interval sets how often previews are requested. Changes take effect on the next recording. Trit and other external engines reload weights for each preview. Use a smaller model if inference takes longer.",
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    combo_trigger(t, format!("{} ms", cfg.streaming_interval_ms), false)
                        .id("gen-stream-int-cb")
                        .w(px(100.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.streaming_interval_ms;
                                let opts = [500u32, 850, 1200, 1800]
                                    .into_iter()
                                    .map(|ms| {
                                        DropdownOption::simple(
                                            ms.to_string(),
                                            format!("{ms} ms"),
                                            cur == ms,
                                        )
                                    })
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                        width: 130.0,
                                        max_height: 200.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            if let Ok(ms) = val.parse::<u32>() {
                                                let mut s = st_cb.lock();
                                                s.config.streaming_interval_ms = ms;
                                                s.sync_live_audio_preprocessing();
                                                s.save_all();
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(
                    div()
                        .id("gen-true-live")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.true_live_streaming = !s.config.true_live_streaming;
                            if !s.config.true_live_streaming {
                                s.partial(None, None, false);
                            }
                            s.sync_live_audio_preprocessing();
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, cfg.true_live_streaming)),
                ),
        ).locate(app,t,"live-output"))
        .child(setting_card(
            t,
            "zap",
            "Model warming",
            "Pre-load persistent local speech models (whisper.cpp and Kyutai) before opening audio capture so the first utterance starts without cold-start delay.",
            div()
                .id("gen-model-warming")
                .debug_selector(|| "gen-model-warming".into())
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.enable_model_warming = !s.config.enable_model_warming;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.enable_model_warming)),
        ).locate(app,t,"model-warming"))
        .child(setting_card(
            t,
            "list",
            "Max utterances shown in main window",
            "Limit how many recent transcript rows remain displayed in the main Transcribe view (0 = Unlimited; History still keeps everything).",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(74.0)).child(app.main_max_rows_input.clone()))
                .child(div().text_xs().text_color(t.text_muted).child("rows"))
                .child(
                    combo_trigger(t, "Presets", false)
                        .id("gen-main-max-rows-cb")
                        .debug_selector(|| "gen-main-max-rows-cb".into())
                        .w(px(86.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.main_max_visible_segments;
                                let opts = [10usize, 20, 30, 50, 100, 200, 0]
                                    .into_iter()
                                    .map(|n| {
                                        DropdownOption::simple(
                                            n.to_string(),
                                            if n == 0 {
                                                "Unlimited".into()
                                            } else {
                                                format!("{n} rows")
                                            },
                                            cur == n,
                                        )
                                    })
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                        width: 130.0,
                                        max_height: 240.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            if let Ok(n) = val.parse::<usize>() {
                                                let mut s = st_cb.lock();
                                                s.config.main_max_visible_segments = n;
                                                s.pending_max_rows_input_sync = Some(n);
                                                s.save_all();
                                                s.notify_ui();
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                ),
        ).locate(app,t,"max-utterances-shown-in-main-window"))
        .child(setting_card(
            t,
            "word-align",
            "Max words per line in main window",
            "Wrap transcript and translation rows after this many words (0 = Unlimited to keep the original wrapping).",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(74.0)).child(app.main_max_words_input.clone()))
                .child(div().text_xs().text_color(t.text_muted).child("words"))
                .child(
                    combo_trigger(t, "Presets", false)
                        .id("gen-main-max-words-cb")
                        .debug_selector(|| "gen-main-max-words-cb".into())
                        .w(px(86.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.main_max_words_per_line;
                                let opts = [5usize, 8, 10, 12, 15, 20, 30, 0]
                                    .into_iter()
                                    .map(|n| DropdownOption::simple(
                                        n.to_string(),
                                        if n == 0 { "Unlimited".into() } else { format!("{n} words") },
                                        cur == n,
                                    ))
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                        width: 130.0,
                                        max_height: 260.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            if let Ok(n) = val.parse::<usize>() {
                                                let mut s = st_cb.lock();
                                                s.config.main_max_words_per_line = n;
                                                s.pending_max_words_input_sync = Some(n);
                                                s.save_all();
                                                s.notify_ui();
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                ),
        ).locate(app,t,"max-words-per-line-in-main-window"))
        .child(setting_card(
            t,
            "gauge",
            "Auto-show Quick Control (PIP)",
            "Show Quick Control while transcribing when the main window is minimized or hidden in the tray.",
            div()
                .id("gen-auto-pip")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.auto_pip_quick_control = !s.config.auto_pip_quick_control;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.auto_pip_quick_control)),
        ).locate(app,t,"auto-show-quick-control-pip"))
        .child(setting_card(
            t,
            "shield",
            "Filters",
            "Filter silence hallucinations using per-model filter packs and deduplicate looped phrases.",
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    fluent_btn(t, false)
                        .id("gen-open-hal")
                        .h(px(26.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.navigate_to_settings_section(
                                SettingsSection::HallucinationFilters,
                                cx,
                            );
                        }))
                        .child("Manage filters"),
                )
                .child(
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
                ),
        ).locate(app,t,"transcription-filters"))
        // ---- Text Processing (Speech & Subtitle Cleanup) ----
        .child(div().pt(px(8.0)).text_sm().font_weight(FontWeight::BOLD).text_color(t.text_primary).child("Text Processing"))
        .child(setting_card(
            t,
            "swap",
            "Enable newline replacement",
            "Flatten multi-line speech segments before translation and display.",
            div()
                .id("gen-tp-nl")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.text_processing.enable_newline_replacement =
                        !s.config.text_processing.enable_newline_replacement;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.enable_newline_replacement)),
        ).locate(app,t,"enable-newline-replacement"))
        .child(setting_card(
            t,
            "edit",
            "Replace newlines with",
            "Character or text inserted wherever a line break is removed (default: single space).",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(140.0)).child(app.tp_newline_repl_input.clone()))
                .child(
                    fluent_btn(t, false)
                        .id("gen-tp-nl-save")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let val = this.tp_newline_repl_input.read(cx).value().to_string();
                            let mut s = this.state.lock();
                            s.config.text_processing.newline_replacement = val;
                            s.save_all();
                            s.set_notice(InfoSeverity::Success, "Saved newline replacement.");
                            cx.notify();
                        }))
                        .child("Apply"),
                ),
        ).locate(app,t,"replace-newlines-with"))
        .child(setting_card(
            t,
            "sliders",
            "Collapse repeated whitespace & normalize punctuation",
            "Trim extra spaces, strip space before punctuation (.,!?), and clean transcript spacing.",
            div()
                .id("gen-tp-norm")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    let next = !s.config.text_processing.collapse_whitespace;
                    s.config.text_processing.collapse_whitespace = next;
                    s.config.text_processing.normalize_punctuation = next;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.collapse_whitespace)),
        ).locate(app,t,"collapse-repeated-whitespace-normalize-punctuation"))
        .child(setting_card(
            t,
            "shield",
            "Strip non-speech bracket tags",
            "Remove tags like [Music], (laughter), (applause), and musical note symbols before translation.",
            div()
                .id("gen-tp-tags")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.text_processing.strip_bracket_tags =
                        !s.config.text_processing.strip_bracket_tags;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.strip_bracket_tags)),
        ).locate(app,t,"strip-non-speech-bracket-tags"))
        .child(setting_card(
            t,
            "word-align",
            "Auto-capitalize sentence start",
            "Capitalize the first character of every transcribed utterance before translation and export.",
            div()
                .id("gen-tp-cap")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.text_processing.auto_capitalize =
                        !s.config.text_processing.auto_capitalize;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.auto_capitalize)),
        ).locate(app,t,"auto-capitalize-sentence-start"))
}

fn render_logging(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, paths) = {
        let s = app.state.lock();
        (s.config.clone(), s.paths.clone())
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Logging"))
        .child(setting_card(
            t,
            "terminal",
            "Write log file to disk",
            "Store daily runtime logs on disk so bugs and audio/runtime errors can be inspected later (applies on restart).",
            div()
                .id("gen-log-disk")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.logging.write_to_disk = !s.config.logging.write_to_disk;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.logging.write_to_disk)),
        ).locate(app,t,"write-log-file-to-disk"))
        .child(setting_card(
            t,
            "folder",
            "Log directory",
            format!("Current: {}", paths.logs_dir.display()),
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-browse")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, _| {
                            let st = this.state.clone();
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title("Choose Log Directory")
                                    .pick_folder()
                                {
                                    let mut s = st.lock();
                                    s.set_dir_override("logs", Some(dir));
                                    s.notify_ui();
                                }
                            });
                        }))
                        .child("Browse..."),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-open")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, _| {
                            let d = this.state.lock().paths.logs_dir.clone();
                            let _ = open::that(d);
                        }))
                        .child("Open"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-reset")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().request_confirm(
                                "Reset Log Directory?",
                                "Reset the log directory back to the default subdirectory under your base storage location?",
                                "Reset Path",
                                false,
                                |s| {
                                    s.set_dir_override("logs", None);
                                    s.set_notice(InfoSeverity::Info, "Reset log directory back to default.");
                                },
                            );
                            cx.notify();
                        }))
                        .child("Reset"),
                ),
        ).locate(app,t,"log-directory"))
        .child(setting_card(
            t,
            "shield",
            "Suppress third-party loggers",
            "Reduce verbose log output from external libraries and HTTP dependencies.",
            div()
                .id("gen-log-suppress")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.logging.suppress_third_party = !s.config.logging.suppress_third_party;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.logging.suppress_third_party)),
        ).locate(app,t,"suppress-third-party-loggers"))
        .child(setting_card(
            t,
            "sliders",
            "Log level",
            "Choose how verbose the application log should be (takes effect on next launch).",
            combo_trigger(t, cfg.logging.log_level.clone(), false)
                .id("gen-log-level-cb")
                .w(px(120.0))
                .h(px(28.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let cur = this.state.lock().config.logging.log_level.clone();
                        let opts = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"]
                            .into_iter()
                            .map(|l| DropdownOption::simple(l, l, cur.eq_ignore_ascii_case(l)))
                            .collect();
                        let st = this.state.clone();
                        let st_cb = st.clone();
                        DropdownPopupWindow::open(
                            st,
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 140.0),
                                width: 140.0,
                                max_height: 200.0,
                                searchable: false,
                                options: opts,
                                on_select: Arc::new(move |val| {
                                    let mut s = st_cb.lock();
                                    s.config.logging.log_level = val;
                                    s.save_all();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        ).locate(app,t,"log-level"))
        .child(setting_card(
            t,
            "history",
            "Log rotation days",
            "Automatically delete log files older than this many days on launch.",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-rot-dn")
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.logging.rotation_days =
                                s.config.logging.rotation_days.saturating_sub(1).max(1);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("-"),
                )
                .child(
                    div()
                        .w(px(46.0))
                        .text_center()
                        .text_xs()
                        .text_color(t.text_primary)
                        .child(format!("{} d", cfg.logging.rotation_days)),
                )
                .child(
                    fluent_btn(t, false)
                        .id("gen-log-rot-up")
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.logging.rotation_days =
                                (s.config.logging.rotation_days + 1).min(90);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("+"),
                ),
        ).locate(app,t,"log-rotation-days"))
}

fn render_startup(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, _paths) = {
        let s = app.state.lock();
        (s.config.clone(), s.paths.clone())
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Startup & permissions"))
        .when(cfg!(windows), |d| d
        .child(div().pt(px(8.0)).text_sm().font_weight(FontWeight::BOLD).text_color(t.text_primary).child("Administrator mode"))
        .child({
            let elevation = crate::platform::windows_elevation();
            let is_admin = elevation == Some(true);
            setting_card(
                t,
                "shield",
                match elevation {
                    Some(true) => "Running as administrator",
                    Some(false) => "Running as a standard user",
                    None => "Could not check process privileges",
                },
                if is_admin {
                    "Elevated session active — global shortcuts also work over elevated apps."
                } else {
                    "Administrator mode can help global shortcuts work while an elevated Windows app has focus."
                },
                guarded_btn(
                    t,
                    "gen-admin-restart",
                    false,
                    ActionGuard::check(
                        cfg!(target_os = "windows") && !is_admin,
                        "Relaunch Speech Translate with Administrator privileges",
                        if !cfg!(target_os = "windows") {
                            "Administrator relaunch is only applicable on Windows"
                        } else {
                            "Already running as Administrator"
                        },
                    ),
                    cx.listener(|this, _, _, _| {
                        let state = this.state.clone();
                        std::thread::spawn(move || {
                            let result = crate::platform::restart_as_admin();
                            let mut s = state.lock();
                            match result {
                                Ok(()) => { let _ = s.ui_tx.send(crate::state::UiEvent::QuitApp); }
                                Err(e) => { s.set_notice(InfoSeverity::Warning, e); s.notify_ui(); }
                            }
                        });
                    }),
                )
                .child(if is_admin {
                    "Elevated"
                } else {
                    "Restart as administrator"
                }),
            ).locate(app,t,"administrator-mode")
        })
        .child(setting_card(
            t,
            "lock",
            "Always request administrator mode",
            "Prompt for elevation when launching Speech Translate (Windows only).",
            div()
                .id("gen-admin-always")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.admin.always_request_admin = !s.config.admin.always_request_admin;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.admin.always_request_admin)),
        ).locate(app,t,"always-request-administrator-mode"))
        .child(setting_card(
            t,
            "help",
            "Warn when an elevated app is active",
            "Show a notification when Windows UIPI may block global shortcuts.",
            div()
                .id("gen-admin-warn")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.admin.warn_elevated_app = !s.config.admin.warn_elevated_app;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.admin.warn_elevated_app)),
        ).locate(app,t,"warn-when-an-elevated-app-is-active"))
        )
        .when(cfg!(target_os = "macos"), |d| d.child(div().text_sm().child(
            "Manage Speech Translate in System Settings → General → Login Items."
        )))
        .when(cfg!(any(windows, target_os = "linux")), |d| d
        .child(div().pt(px(8.0)).text_sm().font_weight(FontWeight::BOLD).text_color(t.text_primary).child("System Integration"))
        .child(setting_card(
            t,
            "zap",
            "Run at system startup",
            "Automatically launch Speech Translate when you log into your computer.",
            div()
                .id("gen-sys-startup")
                .on_click(cx.listener(|this, _, _, cx| {
                    let (next, bg) = {
                        let mut s = this.state.lock();
                        s.config.system_integration.run_at_startup =
                            !s.config.system_integration.run_at_startup;
                        s.save_all();
                        (
                            s.config.system_integration.run_at_startup,
                            s.config.system_integration.start_in_background,
                        )
                    };
                    if let Err(e) = crate::platform::apply_system_startup(next, bg) {
                        this.state.lock().set_notice(InfoSeverity::Warning, e);
                    }
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.system_integration.run_at_startup)),
        ).locate(app,t,"run-at-system-startup"))
        .child(setting_card(
            t,
            "download",
            "Start in background on system startup",
            "When Run at system startup is enabled, launch silently in the system tray at login (--minimized).",
            div()
                .id("gen-sys-bg")
                .on_click(cx.listener(|this, _, _, cx| {
                    let (run, bg) = {
                        let mut s = this.state.lock();
                        s.config.system_integration.start_in_background =
                            !s.config.system_integration.start_in_background;
                        s.save_all();
                        (
                            s.config.system_integration.run_at_startup,
                            s.config.system_integration.start_in_background,
                        )
                    };
                    if run {
                        let _ = crate::platform::apply_system_startup(true, bg);
                    }
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.system_integration.start_in_background)),
        ).locate(app,t,"start-in-background"))
        )
        .when(cfg!(windows), |d| d.child(setting_card(
            t,
            "shield",
            "Run as administrator at system startup",
            "Launch elevated at Windows sign-in when global shortcuts must target elevated windows.",
            div()
                .id("gen-sys-admin-start")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.system_integration.run_admin_at_startup =
                        !s.config.system_integration.run_admin_at_startup;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.system_integration.run_admin_at_startup)),
        ).locate(app,t,"run-as-administrator-at-system-startup")))
}

fn render_appearance(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let cfg = app.state.lock().config.clone();
    let theme_lbl = match cfg.theme {
        ThemeMode::Dark => "Dark Charcoal",
        ThemeMode::Light => "Light Fluent",
        ThemeMode::System => "Follow System",
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .child("Appearance"),
        )
        .child(
            setting_card(
                t,
                "sliders",
                "Theme Mode",
                "Choose between Dark Charcoal, Light Fluent, or System theme.",
                combo_trigger(t, theme_lbl, false)
                    .id("app-theme-cb")
                    .w(px(160.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let cur = this.state.lock().config.theme;
                            let opts = vec![
                                DropdownOption::simple(
                                    "dark",
                                    "Dark Charcoal",
                                    cur == ThemeMode::Dark,
                                ),
                                DropdownOption::simple(
                                    "light",
                                    "Light Fluent",
                                    cur == ThemeMode::Light,
                                ),
                                DropdownOption::simple(
                                    "system",
                                    "Follow System",
                                    cur == ThemeMode::System,
                                ),
                            ];
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(
                                        win,
                                        ev.position,
                                        170.0,
                                    ),
                                    width: 170.0,
                                    max_height: 150.0,
                                    searchable: false,
                                    options: opts,
                                    on_select: Arc::new(move |val| {
                                        let mut s = st_cb.lock();
                                        s.config.theme = match val.as_str() {
                                            "light" => ThemeMode::Light,
                                            "system" => ThemeMode::System,
                                            _ => ThemeMode::Dark,
                                        };
                                        s.save_all();
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
            )
            .locate(app, t, "theme-mode"),
        )
        .child(
            setting_card(
                t,
                "edit",
                "Interface font",
                "Applies to app windows and menus. Missing fonts fall back to the system default.",
                combo_trigger(
                    t,
                    if cfg.ui_font_family.is_empty() {
                        "System default".to_string()
                    } else {
                        cfg.ui_font_family.clone()
                    },
                    false,
                )
                .id("app-font-cb")
                .debug_selector(|| "app-font-cb".into())
                .w(px(220.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let state = this.state.clone();
                        let current = state.lock().config.ui_font_family.clone();
                        let mut options = vec![DropdownOption::simple(
                            "",
                            "System default",
                            current.is_empty(),
                        )];
                        options.extend(
                            win.text_system()
                                .all_font_names()
                                .iter()
                                .filter(|name| {
                                    !name.starts_with(['.', '@']) && !name.trim().is_empty()
                                })
                                .map(|name| DropdownOption::simple(name, name, *name == current)),
                        );
                        DropdownPopupWindow::open(
                            state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 320.),
                                width: 320.,
                                max_height: 400.,
                                searchable: true,
                                options,
                                on_select: Arc::new(move |family| {
                                    let mut s = state.lock();
                                    s.config.ui_font_family = family;
                                    s.save_all();
                                    s.notify_ui();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
            )
            .locate(app, t, "interface-font"),
        )
        .when(cfg!(windows), |d| {
            d.child(
                setting_card(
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
                )
                .locate(app, t, "windows-11-mica-backdrop"),
            )
        })
}

fn render_audio_vad(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (vad, merge, recording) = {
        let s = app.state.lock();
        (
            s.config.audio.vad.clone(),
            s.config.merge_both_inputs,
            s.is_recording,
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Audio & VAD"))
        .child(setting_card(t, "mic-speaker", "Merge inputs in Both mode",
            if recording { "Stop capture to change how the two inputs are transcribed." }
            else if merge { "Mix microphone and speaker audio into one transcript. Turn off to recognize them separately." }
            else { "Label each line Mic or Speaker. Speaker identification runs separately for each input." },
            div().id("merge-both").debug_selector(|| "merge-both".into())
                .when(recording, |d| d.opacity(0.45))
                .when(!recording, |d| d.cursor_pointer().on_click(cx.listener(|a,_,_,cx| {
                    {
                        let mut s = a.state.lock();
                        if s.is_recording { return; }
                        s.config.merge_both_inputs = !s.config.merge_both_inputs;
                        s.mark_save_dirty();
                    }
                    cx.notify();
                }))).child(fluent_switch(t,merge))).locate(app,t,"merge-inputs-in-both-mode"))

        .child(setting_card(
            t,
            "mic",
            "Strict 512-Sample Framed VAD Gate",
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
        ).locate(app,t,"strict-512-sample-framed-vad-gate"))
}

fn render_hotkeys(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (hk, custom_tasks, selected_id, recording_id, page) = {
        let mut s = app.state.lock();
        if s.config.shortcuts.entries.is_empty() {
            s.config.shortcuts.entries = st_core::HotkeyTaskEntry::default_entries();
        }
        if s.selected_hotkey_id
            .as_ref()
            .map(|id| !s.config.shortcuts.entries.iter().any(|e| &e.id == id))
            .unwrap_or(true)
        {
            s.selected_hotkey_id = s.config.shortcuts.entries.first().map(|e| e.id.clone());
        }
        (
            s.config.shortcuts.clone(),
            s.custom_tasks.clone(),
            s.selected_hotkey_id.clone(),
            s.recording_hotkey_id.clone(),
            s.hotkeys_page,
        )
    };

    let entries = hk.entries.clone();
    let total_entries = entries.len();
    let active_count = entries
        .iter()
        .filter(|e| e.enabled && !e.hotkey.trim().is_empty())
        .count();
    let selected_idx = selected_id
        .as_ref()
        .and_then(|id| entries.iter().position(|e| &e.id == id));
    let has_sel = selected_idx.is_some();
    let can_move_up = selected_idx.map(|i| i > 0).unwrap_or(false);
    let can_move_dn = selected_idx.map(|i| i + 1 < total_entries).unwrap_or(false);

    let per_page = 10usize;
    let total_pages = total_entries.div_ceil(per_page).max(1);
    let safe_page = page.min(total_pages - 1);
    let start_i = safe_page * per_page;
    let end_i = (start_i + per_page).min(total_entries);

    let os_label = if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Desktop"
    };

    let defaults = st_core::HotkeyTaskEntry::default_entries();
    let hotkeys_cols = app.columns.table(
        "hotkeys",
        2,
        [
            (28., 24.),
            (200., 140.),
            (0., 110.),
            (100., 65.),
            (222., 195.),
            (88., 78.),
            (26., 26.),
        ],
    );
    let mut rows = div().flex().flex_col();
    for (rel_idx, entry) in entries[start_i..end_i].iter().enumerate() {
        let abs_idx = start_i + rel_idx;
        let original = defaults
            .iter()
            .find(|d| d.id == entry.id && d.task_id == entry.task_id)
            .map(|d| d.hotkey.clone())
            .unwrap_or_default();
        let changed = !original.is_empty() && entry.hotkey != original;
        let reset_id = entry.id.clone();
        let is_selected = selected_id.as_deref() == Some(entry.id.as_str());
        let is_recording = recording_id.as_deref() == Some(entry.id.as_str());
        let (resolved_lbl, resolved_ico) =
            st_core::resolve_hotkey_task_meta(&entry.task_id, &custom_tasks);
        let action_text = if entry.description.trim().is_empty() {
            resolved_lbl.clone()
        } else {
            entry.description.clone()
        };
        let icon_name = if entry.icon.is_empty() {
            resolved_ico
        } else {
            entry.icon.clone()
        };

        let mut task_opts: Vec<DropdownOption> = st_core::builtin_hotkey_tasks()
            .into_iter()
            .map(|(tid, lbl, ico)| DropdownOption::with_icon(tid, lbl, ico, entry.task_id == tid))
            .collect();
        for ct in &custom_tasks {
            let cid = format!("custom:{}", ct.id);
            task_opts.push(DropdownOption::with_icon(
                cid.clone(),
                format!("Custom: {}", ct.name),
                "star",
                entry.task_id == cid,
            ));
        }

        let eid_sel = entry.id.clone();
        let eid_on = entry.id.clone();
        let eid_task = entry.id.clone();
        let eid_edit = entry.id.clone();
        let eid_ipc = entry.effective_ipc_cli_name();
        let eid_rec = entry.id.clone();
        let eid_clr = entry.id.clone();
        let eid_up = entry.id.clone();
        let eid_dn = entry.id.clone();
        let eid_del = entry.id.clone();
        let ct_for_cb = custom_tasks.clone();

        rows = rows.child(
            div()
                .id(SharedString::from(format!("hk-row-{abs_idx}")))
                .relative()
                .px(px(10.0))
                .py(px(7.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(is_selected, |d| d.bg(t.bg_control))
                .when(!is_selected, |d| d.hover(move |s| s.bg(rgba(0xffffff06))))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().selected_hotkey_id = Some(eid_sel.clone());
                        cx.notify();
                    }),
                )
                .when(is_selected, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(1.0))
                            .top(px(7.0))
                            .w(px(3.0))
                            .h(px(22.0))
                            .rounded(px(999.0))
                            .bg(t.accent),
                    )
                })
                // On checkbox
                .child(
                    div()
                        .w(hotkeys_cols.width(0)).flex_shrink_0()
                        .flex_shrink_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id(SharedString::from(format!("hk-on-{abs_idx}")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(e) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter_mut()
                                        .find(|x| x.id == eid_on)
                                    {
                                        e.enabled = !e.enabled;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, entry.enabled, "")),
                        ),
                )
                // Task icon + ComboBox + Edit pencil (strictly clipped so long labels never overlap Action)
                .child(
                    div()
                        .w(hotkeys_cols.width(1)).flex_shrink_0()
                        .flex_shrink_0()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(fluent_icon(&icon_name, 14.0, t.text_secondary))
                        .child(
                            combo_trigger(t, resolved_lbl.clone(), false)
                                .id(SharedString::from(format!("hk-task-cb-{abs_idx}")))
                                .flex_1()
                                .min_w(px(0.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let target_id = eid_task.clone();
                                        let cts = ct_for_cb.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    260.0,
                                                ),
                                                width: 260.0,
                                                max_height: 300.0,
                                                searchable: true,
                                                options: task_opts.clone(),
                                                on_select: Arc::new(move |chosen| {
                                                    let (_, ico) = st_core::resolve_hotkey_task_meta(
                                                        &chosen, &cts,
                                                    );
                                                    let mut s = st_cb.lock();
                                                    if let Some(e) = s
                                                        .config
                                                        .shortcuts
                                                        .entries
                                                        .iter_mut()
                                                        .find(|x| x.id == target_id)
                                                    {
                                                        e.task_id = chosen;
                                                        e.icon = ico;
                                                    }
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                SharedString::from(format!("hk-pencil-{abs_idx}")),
                                "edit",
                                false,
                                ActionGuard::ready("Open Task Settings window for this hotkey"),
                                cx.listener(move |this, _, _, cx| {
                                    crate::task_editor_window::HotkeyTaskEditorWindow::open(
                                        this.state.clone(),
                                        Some(eid_edit.clone()),
                                        cx,
                                    );
                                }),
                            )
                            .flex_shrink_0()
                            .w(px(26.0))
                            .h(px(26.0)),
                        ),
                )
                // Action summary
                .child(
                    hotkeys_cols.cell(2)
                        .overflow_hidden()
                        .text_xs()
                        .text_color(t.text_primary)
                        .whitespace_nowrap()
                        .child(action_text),
                )
                // IPC Name box
                .child(
                    div()
                        .id(SharedString::from(format!("hk-ipc-{abs_idx}")))
                        .w(hotkeys_cols.width(3)).flex_shrink_0()
                        .flex_shrink_0()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(4.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(move |s| s.border_color(t.border_control))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                "stctl --action {eid_ipc}"
                            )));
                            this.state.lock().set_notice(
                                InfoSeverity::Info,
                                format!("Copied `stctl --action {eid_ipc}` to clipboard."),
                            );
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(if entry.ipc_name.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(entry.effective_ipc_display()),
                        ),
                )
                // Hotkey box + Record + Clear
                .child(
                    div()
                        .w(hotkeys_cols.width(4)).flex_shrink_0()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex_1()
                                .h(px(28.0))
                                .px(px(8.0))
                                .rounded(px(4.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(if is_recording {
                                    t.accent
                                } else {
                                    t.border_control
                                })
                                .flex()
                                .items_center()
                                .text_xs()
                                .text_color(if is_recording {
                                    t.accent
                                } else if entry.hotkey.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(if is_recording {
                                    "Press keys...".into()
                                } else if entry.hotkey.is_empty() {
                                    "None".into()
                                } else {
                                    entry.hotkey.clone()
                                }),
                        )
                        .child(
                            fluent_btn(t, is_recording)
                                .id(SharedString::from(format!("hk-rec-{abs_idx}")))
                                .debug_selector(move || format!("hk-rec-{abs_idx}"))
                                .h(px(28.0))
                                .px(px(8.0))
                                .on_click(cx.listener(move |this, _, win, cx| {
                                    let mut s = this.state.lock();
                                    if s.recording_hotkey_id.as_deref() == Some(eid_rec.as_str()) {
                                        s.recording_hotkey_id = None;
                                    } else {
                                        s.recording_hotkey_id = Some(eid_rec.clone());
                                        s.selected_hotkey_id = Some(eid_rec.clone());
                                    }
                                    drop(s);
                                    win.focus(&this.recorder_focus, cx);
                                    cx.stop_propagation();
                                    cx.notify();
                                }))
                                .child(if is_recording { "Stop" } else { "Record" }),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("hk-clr-{abs_idx}")))
                                .w(px(26.0))
                                .h(px(28.0))
                                .px(px(0.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(e) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter_mut()
                                        .find(|x| x.id == eid_clr)
                                    {
                                        e.hotkey.clear();
                                    }
                                    if s.recording_hotkey_id.as_deref() == Some(eid_clr.as_str()) {
                                        s.recording_hotkey_id = None;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_icon("clear", 12.0, t.text_secondary)),
                        )
                        .when(changed, |d| d.child(
                            guarded_icon_btn(t, SharedString::from(format!("hk-restore-{abs_idx}")), "refresh", false,
                                ActionGuard::ready(format!("Restore default shortcut ({original})")),
                                cx.listener(move |this, _, _, cx| {
                                    let key = original.clone();
                                    let id = reset_id.clone();
                                    let mut s = this.state.lock();
                                    s.recording_hotkey_id = None;
                                    s.request_confirm(
                                        "Restore default shortcut?",
                                        format!("Set this shortcut to {key}? Other shortcuts and task settings will stay unchanged."),
                                        "Restore", false, move |s| {
                                            if let Some(row) = s.config.shortcuts.entries.iter_mut().find(|r| r.id == id) {
                                                row.hotkey.clone_from(&key);
                                                s.save_all();
                                            }
                                        });
                                    drop(s);
                                    cx.notify();
                                })
                            ).w(px(26.)).h(px(28.))
                        )),
                )
                // Delay (ms) stepper
                .child(
                    div()
                        .w(hotkeys_cols.width(5)).flex_shrink_0()
                        .flex_shrink_0()
                        .h(px(28.0))
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_control)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(entry.delay_ms.to_string()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("hk-dup-{abs_idx}")))
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(3.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(t.bg_control_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(e) = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .iter_mut()
                                                .find(|x| x.id == eid_up)
                                            {
                                                e.delay_ms = (e.delay_ms + 100).min(30_000);
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("arrow-up", 10.0, t.text_secondary)),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("hk-ddn-{abs_idx}")))
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(3.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(t.bg_control_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(e) = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .iter_mut()
                                                .find(|x| x.id == eid_dn)
                                            {
                                                e.delay_ms = e.delay_ms.saturating_sub(100);
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("arrow-down", 10.0, t.text_secondary)),
                                ),
                        ),
                )
                // Row Trash icon
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("hk-trash-{abs_idx}")),
                        "trash",
                        false,
                        ActionGuard::ready("Remove this hotkey row"),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            let Some(entry) = s
                                .config
                                .shortcuts
                                .entries
                                .iter()
                                .find(|e| e.id == eid_del)
                                .cloned()
                            else {
                                return;
                            };
                            let (lbl, _) = st_core::resolve_hotkey_task_meta(
                                &entry.task_id,
                                &s.custom_tasks,
                            );
                            let disp_name = if entry.description.trim().is_empty() {
                                lbl
                            } else {
                                entry.description.clone()
                            };
                            let hk_str = if entry.hotkey.trim().is_empty() {
                                "unbound".to_string()
                            } else {
                                entry.hotkey.clone()
                            };
                            let tid = eid_del.clone();
                            s.request_confirm(
                                "Remove Hotkey?",
                                format!("Are you sure you want to remove '{disp_name}' ({hk_str})?"),
                                "Remove",
                                true,
                                move |s| {
                                    s.config.shortcuts.entries.retain(|e| e.id != tid);
                                    s.selected_hotkey_id = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .first()
                                        .map(|e| e.id.clone());
                                    s.save_all();
                                },
                            );
                            cx.notify();
                        }),
                    )
                    .w(hotkeys_cols.width(6)).flex_shrink_0()
                    .h(px(26.0)),
                ),
        );
    }

    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Header info card (Image #5)
        .child(
            group_box(t)
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .max_w(px(640.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("keyboard", 15.0, t.text_primary))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("Global Hotkeys ({os_label})")),
                                ),
                        )
                        .child(
                            div().locate(app,t,"keyboard-shortcuts")
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("System-wide shortcuts work in the background — even when Speech Translate is minimized or behind other apps. Enable any shortcut below to trigger capture, overlay, or custom tasks from anywhere. You can also trigger tasks from scripts or launchers with `stctl --action <name>`."),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!("{active_count} shortcuts selected · {}", if hk.enabled { "Global shortcuts on" } else { "Global shortcuts off" })),
                        ),
                )
                .child(
                    div()
                        .id("hk-enable")
                        .flex_shrink_0()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.shortcuts.enabled = !s.config.shortcuts.enabled;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, hk.enabled)),
                ),
        )
        // Action Toolbar (Image #5: + Add | Remove | Edit | Duplicate | ^ | v   ...   ☆ Custom Tasks | Reset)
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
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, false)
                                .id("hk-btn-add")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::task_editor_window::HotkeyTaskEditorWindow::open(
                                        this.state.clone(),
                                        None,
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("plus", 12.0, t.text_primary))
                                .child("Add"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hk-btn-remove",
                                false,
                                ActionGuard::check(
                                    has_sel,
                                    "Remove the selected hotkey row",
                                    "Select a hotkey row first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let Some(id) = s.selected_hotkey_id.clone() else {
                                        return;
                                    };
                                    let Some(entry) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter()
                                        .find(|e| e.id == id)
                                        .cloned()
                                    else {
                                        return;
                                    };
                                    let (lbl, _) = st_core::resolve_hotkey_task_meta(
                                        &entry.task_id,
                                        &s.custom_tasks,
                                    );
                                    let disp_name = if entry.description.trim().is_empty() {
                                        lbl
                                    } else {
                                        entry.description.clone()
                                    };
                                    let hk_str = if entry.hotkey.trim().is_empty() {
                                        "unbound".to_string()
                                    } else {
                                        entry.hotkey.clone()
                                    };
                                    s.request_confirm(
                                        "Remove Hotkey?",
                                        format!("Are you sure you want to remove '{disp_name}' ({hk_str})?"),
                                        "Remove",
                                        true,
                                        move |s| {
                                            s.config.shortcuts.entries.retain(|e| e.id != id);
                                            s.selected_hotkey_id = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .first()
                                                .map(|e| e.id.clone());
                                            s.save_all();
                                        },
                                    );
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("trash", 12.0, t.text_primary))
                            .child("Remove"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hk-btn-edit",
                                false,
                                ActionGuard::check(
                                    has_sel,
                                    "Open Task Settings window for the selected hotkey",
                                    "Select a hotkey row first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let sel = this.state.lock().selected_hotkey_id.clone();
                                    if let Some(id) = sel {
                                        crate::task_editor_window::HotkeyTaskEditorWindow::open(
                                            this.state.clone(),
                                            Some(id),
                                            cx,
                                        );
                                    }
                                }),
                            )
                            .child(fluent_icon("settings", 12.0, t.text_primary))
                            .child("Edit"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hk-btn-dup",
                                false,
                                ActionGuard::check(
                                    has_sel,
                                    "Duplicate the selected hotkey row",
                                    "Select a hotkey row first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let Some(id) = s.selected_hotkey_id.clone() else {
                                        return;
                                    };
                                    let Some(entry) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter()
                                        .find(|e| e.id == id)
                                        .cloned()
                                    else {
                                        return;
                                    };
                                    let (lbl, _) = st_core::resolve_hotkey_task_meta(
                                        &entry.task_id,
                                        &s.custom_tasks,
                                    );
                                    let disp_name = if entry.description.trim().is_empty() {
                                        lbl
                                    } else {
                                        entry.description.clone()
                                    };
                                    s.request_confirm(
                                        "Duplicate Hotkey?",
                                        format!("Create a copy of '{disp_name}' so you can customize it independently?"),
                                        "Duplicate",
                                        false,
                                        move |s| {
                                            if let Some(pos) = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .iter()
                                                .position(|e| e.id == id)
                                            {
                                                let mut copy = s.config.shortcuts.entries[pos].clone();
                                                let n = s.config.shortcuts.entries.len() + 1;
                                                copy.id = format!("{}_{n}", copy.id);
                                                copy.hotkey.clear();
                                                copy.ipc_name.clear();
                                                let new_id = copy.id.clone();
                                                s.config.shortcuts.entries.insert(pos + 1, copy);
                                                s.selected_hotkey_id = Some(new_id);
                                                s.save_all();
                                            }
                                        },
                                    );
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("copy", 12.0, t.text_primary))
                            .child("Duplicate"),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "hk-btn-up",
                                "arrow-up",
                                false,
                                ActionGuard::check(
                                    can_move_up,
                                    "Move selected hotkey up",
                                    "Select a row below the first entry",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(id) = s.selected_hotkey_id.clone() {
                                        if let Some(pos) = s
                                            .config
                                            .shortcuts
                                            .entries
                                            .iter()
                                            .position(|e| e.id == id)
                                        {
                                            if pos > 0 {
                                                s.config.shortcuts.entries.swap(pos, pos - 1);
                                                s.save_all();
                                            }
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .w(px(30.0))
                            .h(px(30.0)),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "hk-btn-dn",
                                "arrow-down",
                                false,
                                ActionGuard::check(
                                    can_move_dn,
                                    "Move selected hotkey down",
                                    "Already on the last row",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(id) = s.selected_hotkey_id.clone() {
                                        if let Some(pos) = s
                                            .config
                                            .shortcuts
                                            .entries
                                            .iter()
                                            .position(|e| e.id == id)
                                        {
                                            if pos + 1 < s.config.shortcuts.entries.len() {
                                                s.config.shortcuts.entries.swap(pos, pos + 1);
                                                s.save_all();
                                            }
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .w(px(30.0))
                            .h(px(30.0)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, false)
                                .id("hk-btn-custom-tasks")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::task_editor_window::CustomTasksManagerWindow::open(
                                        this.state.clone(),
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("star", 13.0, t.accent))
                                .child("Custom Tasks"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("hk-btn-reset")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().request_confirm(
                                        "Reset Global Hotkeys?",
                                        "Replace all hotkey rows (including custom bindings) with the default disabled hotkey list?",
                                        "Reset Hotkeys",
                                        true,
                                        |s| {
                                            s.recording_hotkey_id = None;
                                            s.hotkeys_page = 0;
                                            s.config.shortcuts.entries =
                                                st_core::HotkeyTaskEntry::default_entries();
                                            s.selected_hotkey_id = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .first()
                                                .map(|e| e.id.clone());
                                            s.save_all();
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                "Reset global hotkeys to default bindings.",
                                            );
                                        },
                                    );
                                    cx.notify();
                                }))
                                .child(fluent_icon("refresh", 12.0, t.text_primary))
                                .child("Reset all"),
                        ),
                ),
        )
        // Full Hotkeys Table (Image #5)
        .child(
            div()
                .min_w(px(860.0))
                .rounded(px(6.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_control)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .children(hotkeys_cols.header(t,cx,["On".into(), "Task".into(), "Action".into(), "IPC Name".into(), "Hotkey".into(), "Delay (ms)".into(), "".into()])),
                )
                .child(rows)
                .when(total_entries > per_page, |d| {
                    d.child(fluent_pagination_bar(
                        t,
                        "hk-tbl",
                        safe_page,
                        per_page,
                        total_entries,
                        cx.listener(|this, _, _, cx| {
                            this.state.lock().hotkeys_page = 0;
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.hotkeys_page = s.hotkeys_page.saturating_sub(1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.hotkeys_page = (s.hotkeys_page + 1).min(total_pages - 1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().hotkeys_page = total_pages - 1;
                            cx.notify();
                        }),
                    ))
                }),
        )
        // Bottom Tip + Notify checkbox (Image #5)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Tip: Supports Ctrl, Alt, Shift, and Win/Super (e.g. ctrl+alt+r). Click an IPC Name to copy its CLI trigger `stctl --action <ipc-name>`."),
                )
                .child(
                    div()
                        .id("hk-notify-not-ready")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.shortcuts.notify_when_not_ready =
                                !s.config.shortcuts.notify_when_not_ready;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(
                            t,
                            hk.notify_when_not_ready,
                            "Notify when ASR or language is not ready",
                        )),
                ),
        )
}

fn render_overlays(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (style_key, ov, yt_override) = {
        let s = app.state.lock();
        let k = s.settings_overlay_tab;
        (
            k,
            s.config.overlay.appearance_for(k),
            s.overlay_preview_yt_override,
        )
    };
    let preview_yt = yt_override.unwrap_or(ov.subtitle_style_enabled);

    let mode_tab = |target: st_core::OverlayStyleKey, cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, target.label(), style_key == target)
            .id(SharedString::from(format!("ov-mode-tab-{target:?}")))
            .on_click(cx.listener(move |this, _, _, cx| {
                let anim_cfg = {
                    let mut s = this.state.lock();
                    s.settings_overlay_tab = target;
                    s.config.animations.clone()
                };
                this.animator.trigger_tab_switch(&anim_cfg);
                cx.notify();
            }))
    };

    let preview_bg = parse_hex_color(&ov.background_hex, rgb(0x141414));
    let preview_bg_a = Rgba {
        a: if preview_yt {
            0.0
        } else {
            ov.opacity.clamp(0.0, 1.0)
        },
        ..preview_bg
    };
    let preview_border = Rgba {
        a: if preview_yt && ov.subtitle_hide_border_idle {
            0.12
        } else {
            ov.border_opacity.clamp(0.08, 1.0)
        },
        ..parse_hex_color(&ov.border_color_hex, t.accent)
    };
    let pill_bg = Rgba {
        a: ov.subtitle_pill_opacity.clamp(0.15, 1.0),
        ..parse_hex_color(&ov.subtitle_pill_bg_hex, rgb(0x080808))
    };
    let tc_col = parse_hex_color(&ov.text_color_hex, rgb(0xffffff));
    let tl_col = parse_hex_color(&ov.translated_color_hex, t.accent);
    let show_orig_prev = style_key != st_core::OverlayStyleKey::SeparateTranslated;
    let show_tl_prev = style_key != st_core::OverlayStyleKey::SeparateSource;

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Subtitle Overlay"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Configure appearance and behavior independently for Combined, Separate Captured, and Separate Translated windows."),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, true)
                                .id("ov-go-toolbar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to_settings_section(
                                        SettingsSection::OverlayToolbar,
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("layout", 13.0, t.accent_text))
                                .child("Customize Toolbar..."),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("ov-go-tasks")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::task_editor_window::CustomTasksManagerWindow::open(
                                        this.state.clone(),
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("star", 13.0, t.accent))
                                .child("Custom Tasks"),
                        ),
                ),
        )
        // Mode Selector Pivot Tabs: Combined | Separate: Captured | Separate: Translated
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(mode_tab(st_core::OverlayStyleKey::Combined, cx))
                        .child(mode_tab(st_core::OverlayStyleKey::SeparateSource, cx))
                        .child(mode_tab(st_core::OverlayStyleKey::SeparateTranslated, cx)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .pb(px(4.0))
                        .child(
                            fluent_btn(t, false)
                                .id("ov-copy-all")
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.copy_appearance_to_all(style_key);
                                    s.save_all();
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Copied {} style to all 3 overlay modes.", style_key.label()),
                                    );
                                    cx.notify();
                                }))
                                .child(fluent_icon("copy", 12.0, t.text_primary))
                                .child("Apply to All Modes"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("ov-reset-mode")
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.lock().request_confirm(
                                        format!("Reset {} Overlay?", style_key.label()),
                                        format!("Restore all appearance, font, border, and subtitle pill options for {} back to defaults?", style_key.label()),
                                        "Reset Mode",
                                        true,
                                        move |s| {
                                            s.config.overlay.reset_appearance(style_key);
                                            s.save_all();
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                format!("Reset {} overlay defaults.", style_key.label()),
                                            );
                                        },
                                    );
                                    cx.notify();
                                }))
                                .child(fluent_icon("refresh", 12.0, t.text_primary))
                                .child("Reset Mode"),
                        ),
                ),
        )
        // Live Mode Preview Banner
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
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("Preview · {}", style_key.label())),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(style_key.description()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    fluent_btn(t, !preview_yt)
                                        .id("ov-prev-glass")
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().overlay_preview_yt_override = Some(false);
                                            cx.notify();
                                        }))
                                        .child("Standard Glass"),
                                )
                                .child(
                                    fluent_btn(t, preview_yt)
                                        .id("ov-prev-yt")
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().overlay_preview_yt_override = Some(true);
                                            cx.notify();
                                        }))
                                        .child("YouTube Style"),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .min_h(px(74.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(preview_bg_a)
                        .border_2()
                        .border_color(preview_border)
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(4.0))
                        .map(|d| match ov.subtitle_text_align {
                            st_core::SubtitleTextAlign::Left => d.items_start(),
                            st_core::SubtitleTextAlign::Center => d.items_center(),
                            st_core::SubtitleTextAlign::Right => d.items_end(),
                        })
                        .when(show_orig_prev, |d| {
                            d.child(
                                div()
                                    .when(preview_yt, |p| {
                                        p.px(px(10.0))
                                            .py(px(2.0))
                                            .rounded(px(ov.subtitle_pill_radius))
                                            .bg(pill_bg)
                                    })
                                    .text_size(px((ov.font_size * 0.85).clamp(13.0, 26.0)))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tc_col)
                                    .child(st_core::wrap_words("Here is how the original speech will appear on screen.", ov.max_words_per_line)),
                            )
                        })
                        .when(show_tl_prev, |d| {
                            d.child(
                                div()
                                    .when(preview_yt, |p| {
                                        p.px(px(10.0))
                                            .py(px(2.0))
                                            .rounded(px(ov.subtitle_pill_radius))
                                            .bg(pill_bg)
                                    })
                                    .text_size(px((ov.font_size * 0.80).clamp(12.0, 24.0)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(tl_col)
                                    .child(st_core::wrap_words("This is how the translated subtitles will look.", ov.max_words_per_line)),
                            )
                        }),
                ),
        )
        // Per-Mode Window Behavior
        .child(setting_card(
            t,
            "pin",
            "Always On Top (Pinned Frameless)",
            format!("Keep the {} window above games and fullscreen media.", style_key.label()),
            div()
                .id("ov-set-top")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.always_on_top = !a.always_on_top;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.always_on_top)),
        ).locate(app,t,"always-on-top-pinned-frameless"))
        .child(setting_card(
            t,
            "overlay",
            "Show Floating Toolbar on Hover",
            "Automatically reveal the floating toolbar when hovering this window. Toolbar layout switches to compact mode automatically below 664 px width.",
            div()
                .id("ov-set-hover")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.show_controls_on_hover = !a.show_controls_on_hover;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.show_controls_on_hover)),
        ).locate(app,t,"show-floating-toolbar-on-hover"))
        .child(setting_card(
            t,
            "click-through",
            "Click-Through Overlay",
            "Let mouse clicks pass straight through this floating subtitle window.",
            div()
                .id("ov-set-ct")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.click_through = !a.click_through;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.click_through)),
        ).locate(app,t,"click-through-overlay"))
        .child(setting_card(
            t,
            "lock",
            "Lock Position & Size",
            "Prevent accidental dragging or resizing of this subtitle overlay window.",
            div()
                .id("ov-set-lock")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.lock_position = !a.lock_position;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.lock_position)),
        ).locate(app,t,"lock-position-size"))
        // Per-Mode Geometry, Opacity, Typography & Colors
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
                        .child(format!("Appearance & Typography ({})", style_key.label())),
                )
                .child(
                    div().locate(app,t,"idle-opacity")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Idle fill opacity:"))
                        .child(fluent_slider(
                            "ov-op-sl",
                            t,
                            ov.opacity.clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.opacity = (*v * 100.0).round() / 100.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", ov.opacity * 100.0))),
                )
                .child(
                    div().locate(app,t,"border-opacity")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Border opacity:"))
                        .child(fluent_slider(
                            "ov-border-op-sl",
                            t,
                            ov.border_opacity.clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.border_opacity = (*v * 100.0).round() / 100.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", ov.border_opacity * 100.0))),
                )
                .child(
                    div().locate(app,t,"font-size")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Base font size:"))
                        .child(fluent_slider(
                            "ov-font-sl",
                            t,
                            ((ov.font_size - 12.0) / 28.0).clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.font_size = (12.0 + *v * 28.0).round();
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} px", ov.font_size))),
                )
                .child(word_limit(t, "overlay-word-limit", ov.max_words_per_line,
                    cx.listener(move |this, words: &usize, _, cx| {
                        {
                            let mut s = this.state.lock();
                            s.config.overlay.update_appearance(style_key, |a| a.max_words_per_line = *words);
                            s.mark_save_dirty();
                        }
                        cx.notify();
                    })).locate(app,t,"overlay-word-limit"))
                .child(
                    div().locate(app,t,"visible-lines")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Visible lines & size:"))
                        .child(
                            combo_trigger(t, format!("{} lines", ov.max_visible_lines), false)
                                .id("ov-max-lines-cb")
                                .w(px(116.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts = [1usize, 2, 3, 4, 5, 6, 8, 12, 20]
                                            .into_iter()
                                            .map(|n| {
                                                DropdownOption::simple(
                                                    n.to_string(),
                                                    format!("{n} line{}", if n == 1 { "" } else { "s" }),
                                                    ov.max_visible_lines == n,
                                                )
                                            })
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                                width: 130.0,
                                                max_height: 240.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(n) = val.parse::<usize>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.overlay.update_appearance(style_key, |a| {
                                                            a.max_visible_lines = n;
                                                        });
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            combo_trigger(t, format!("{:.0} px wide", ov.width), false)
                                .id("ov-width-cb")
                                .w(px(126.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let presets = [
                                            ("520", "520 px (Compact TB)"),
                                            ("640", "640 px (Compact TB)"),
                                            ("720", "720 px (Wide TB)"),
                                            ("840", "840 px (Wide TB)"),
                                            ("1020", "1020 px (Ultrawide)"),
                                        ];
                                        let opts = presets
                                            .into_iter()
                                            .map(|(k, lbl)| {
                                                DropdownOption::simple(
                                                    k,
                                                    lbl,
                                                    (ov.width - k.parse::<f32>().unwrap_or(840.0)).abs() < 20.0,
                                                )
                                            })
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 190.0),
                                                width: 190.0,
                                                max_height: 220.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(w) = val.parse::<f32>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.overlay.update_appearance(style_key, |a| {
                                                            a.width = w;
                                                        });
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .id("ov-spk-badge-cb")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.show_speaker_badges = !a.show_speaker_badges;
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, ov.show_speaker_badges, "Speaker badges")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Background tint:"))
                        .children(["#141414", "#000000", "#0F172A", "#1E1B4B", "#064E3B"].into_iter().map(|hex| {
                            let is_cur = ov.background_hex.eq_ignore_ascii_case(hex);
                            div()
                                .id(SharedString::from(format!("ov-bg-sw-{hex}")))
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded(px(4.0))
                                .bg(parse_hex_color(hex, rgb(0x141414)))
                                .border_2()
                                .border_color(if is_cur { t.accent } else { t.border_control })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.background_hex = hex.to_string();
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                        }))
                        .child(div().w(px(16.0)))
                        .child(div().text_xs().text_color(t.text_secondary).child("Text accent:"))
                        .children(["#FFFFFF", "#22D3EE", "#FACC15", "#4ADE80", "#F472B6"].into_iter().map(|hex| {
                            let is_cur = if style_key == st_core::OverlayStyleKey::SeparateTranslated {
                                ov.translated_color_hex.eq_ignore_ascii_case(hex)
                            } else {
                                ov.text_color_hex.eq_ignore_ascii_case(hex)
                            };
                            div()
                                .id(SharedString::from(format!("ov-tx-sw-{hex}")))
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded(px(4.0))
                                .bg(parse_hex_color(hex, rgb(0xffffff)))
                                .border_2()
                                .border_color(if is_cur { t.accent } else { t.border_control })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        if style_key == st_core::OverlayStyleKey::SeparateTranslated {
                                            a.text_color_hex = hex.to_string();
                                            a.translated_color_hex = hex.to_string();
                                        } else {
                                            a.text_color_hex = hex.to_string();
                                        }
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                        })),
                ),
        )
        // Per-Mode YouTube Subtitle Style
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
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div().locate(app,t,"youtube")
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("YouTube Subtitle Style"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child("Frameless caption mode with rounded dark pills hugging each line (saved separately for this mode)."),
                                ),
                        )
                        .child(
                            div()
                                .id("ov-yt-style-sw")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.subtitle_style_enabled = !a.subtitle_style_enabled;
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_switch(t, ov.subtitle_style_enabled)),
                        ),
                )
                .child(
                    div().locate(app,t,"pill-opacity")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Caption pill opacity:"))
                        .child(fluent_slider(
                            "ov-yt-op-sl",
                            t,
                            ((ov.subtitle_pill_opacity - 0.15) / 0.85).clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.subtitle_pill_opacity =
                                        ((0.15 + *v * 0.85) * 100.0).round() / 100.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", ov.subtitle_pill_opacity * 100.0))),
                )
                .child(
                    div().locate(app,t,"pill-scale")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Caption font scale:"))
                        .child(fluent_slider(
                            "ov-yt-scale-sl",
                            t,
                            ((ov.subtitle_font_scale - 0.8) / 1.2).clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.subtitle_font_scale =
                                        ((0.8 + *v * 1.2) * 20.0).round() / 20.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", ov.subtitle_font_scale))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Pill corner radius:"))
                        .child(
                            combo_trigger(t, format!("{:.0} px", ov.subtitle_pill_radius), false)
                                .id("ov-yt-rad-cb")
                                .w(px(150.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this.state.lock().config.overlay.appearance_for(style_key).subtitle_pill_radius;
                                        let opts = [
                                            ("0", "0 px (Square)"),
                                            ("4", "4 px (Subtle)"),
                                            ("6", "6 px (YouTube)"),
                                            ("10", "10 px (Soft Pill)"),
                                            ("14", "14 px (Rounded)"),
                                        ]
                                        .into_iter()
                                        .map(|(k, lbl)| {
                                            DropdownOption::simple(
                                                k,
                                                lbl,
                                                (cur - k.parse::<f32>().unwrap_or(6.0)).abs() < 0.5,
                                            )
                                        })
                                        .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 180.0),
                                                width: 180.0,
                                                max_height: 200.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(r) = val.parse::<f32>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.overlay.update_appearance(style_key, |a| {
                                                            a.subtitle_pill_radius = r;
                                                        });
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div().locate(app,t,"pill-color")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Pill background color:"))
                        .child(
                            combo_trigger(t, ov.subtitle_pill_bg_hex.clone(), false)
                                .id("ov-yt-bg-cb")
                                .w(px(180.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this.state.lock().config.overlay.appearance_for(style_key).subtitle_pill_bg_hex;
                                        let opts = [
                                            ("#080808", "YouTube Black (#080808)"),
                                            ("#000000", "Pure Black (#000000)"),
                                            ("#18181B", "Charcoal (#18181B)"),
                                            ("#0F172A", "Midnight Navy (#0F172A)"),
                                        ]
                                        .into_iter()
                                        .map(|(k, lbl)| DropdownOption::simple(k, lbl, cur.eq_ignore_ascii_case(k)))
                                        .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 210.0),
                                                width: 210.0,
                                                max_height: 180.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    s.config.overlay.update_appearance(style_key, |a| {
                                                        a.subtitle_pill_bg_hex = val;
                                                    });
                                                    s.save_all();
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
                        .gap(px(18.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Text alignment:"))
                                .children([
                                    st_core::SubtitleTextAlign::Left,
                                    st_core::SubtitleTextAlign::Center,
                                    st_core::SubtitleTextAlign::Right,
                                ].into_iter().map(|al| {
                                    fluent_btn(t, ov.subtitle_text_align == al)
                                        .id(SharedString::from(format!("ov-align-{al:?}")))
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.overlay.update_appearance(style_key, |a| {
                                                a.subtitle_text_align = al;
                                                a.subtitle_center_align = al == st_core::SubtitleTextAlign::Center;
                                            });
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(al.label())
                                })),
                        )
                        .child(
                            div()
                                .id("ov-yt-border-cb")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.subtitle_hide_border_idle = !a.subtitle_hide_border_idle;
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(
                                    t,
                                    ov.subtitle_hide_border_idle,
                                    "Hide outer window border & shadow when idle",
                                )),
                        ),
                ),
        )
}

fn render_ipc(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (ipc, dbg) = {
        let s = app.state.lock();
        let snap = s
            .ipc_debug
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        (s.config.ipc.clone(), snap)
    };
    let obs_url = format!("http://127.0.0.1:{}/", ipc.obs_bridge_port);
    let obs_url_copy = obs_url.clone();
    let obs_css = "body { background-color: rgba(0, 0, 0, 0); margin: 0 auto; overflow: hidden; }"
        .to_string();
    let log_text: String = dbg
        .recent_events
        .iter()
        .map(|ev| format!("[{}] [{}] {}", ev.source, ev.level, ev.message))
        .collect::<Vec<_>>()
        .join("\n");
    let has_logs = !dbg.recent_events.is_empty();

    let stat_tile = |label: &str, value: String, accent_col: Rgba| {
        div()
            .flex_1()
            .min_w(px(130.0))
            .p(px(10.0))
            .rounded(px(6.0))
            .bg(t.bg_card)
            .border_1()
            .border_color(t.border_subtle)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(label.to_string()),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::BOLD)
                    .text_color(accent_col)
                    .child(value),
            )
    };

    let mut log_rows = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .font_family("Consolas")
        .text_size(px(11.0));
    if dbg.recent_events.is_empty() {
        log_rows = log_rows.child(
            div()
                .text_color(t.text_muted)
                .child("No IPC or OBS events recorded yet. Connect with `stctl status` or open the OBS Browser Source URL to inspect live activity."),
        );
    } else {
        for (idx, ev) in dbg.recent_events.iter().enumerate() {
            let line_col = match ev.level.as_str() {
                "ERROR" => t.danger,
                "WARN" => t.warning,
                "OK" | "TX" => t.success,
                _ => match ev.source.as_str() {
                    "OBS" => t.accent,
                    _ => t.text_secondary,
                },
            };
            let full_line = format!("[{}] [{}] {}", ev.source, ev.level, ev.message);
            let copy_line = full_line.clone();
            log_rows = log_rows.child(
                div()
                    .id(SharedString::from(format!("ipc-log-{idx}")))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgba(0xffffff0a)))
                    .text_color(line_col)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_line.clone()));
                        this.state
                            .lock()
                            .set_notice(InfoSeverity::Success, "Copied log line to clipboard.");
                    }))
                    .child(full_line),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(settings_page_header(
            t,
            "IPC & OBS Bridge",
            "Inspect local automation socket status, monitor live OBS Browser Source connections, send test captions, and review connection logs.",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("ipc-test-caption")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let s = this.state.lock();
                            let payload = serde_json::json!({
                                "text": "Test caption from Speech Translate v2",
                                "translated": "OBS Browser Source connection check",
                                "speaker": "System"
                            })
                            .to_string();
                            let _ = s.subtitle_broadcast.send(payload.clone());
                            if let Ok(mut d) = s.ipc_debug.lock() {
                                d.obs_broadcasts_total += 1;
                                d.obs_last_payload = payload;
                                d.push_event(
                                    "OBS",
                                    "TX",
                                    "Sent test caption broadcast to SSE clients.",
                                );
                            }
                            drop(s);
                            this.state.lock().set_notice(
                                InfoSeverity::Success,
                                "Sent test caption to OBS Browser Source.",
                            );
                            cx.notify();
                        }))
                        .child(fluent_icon("play", 12.0, t.accent))
                        .child("Send Test Caption"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("ipc-refresh-dbg")
                        .h(px(28.0))
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.notify();
                        }))
                        .child(fluent_icon("refresh", 12.0, t.text_primary))
                        .child("Refresh"),
                ),
        ))
        // Live Server Controls
        .child(setting_card(
            t,
            "terminal",
            "Local IPC Server (stctl CLI)",
            format!(
                "Socket: {} · Restart app after changing toggle or socket name.",
                ipc.socket_name
            ),
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(badge(
                    if dbg.ipc_listening { t.success_bg } else { t.bg_control },
                    if dbg.ipc_listening { t.success } else { t.text_muted },
                    if dbg.ipc_listening { "Listening" } else { "Stopped" },
                ))
                .child(
                    div()
                        .id("ipc-en")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.ipc.enabled = !s.config.ipc.enabled;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, ipc.enabled)),
                ),
        ).locate(app,t,"local-ipc-server-stctl-cli"))
        .child(setting_card(
            t,
            "overlay",
            "OBS Browser Source SSE Caption Bridge",
            format!("URL: {obs_url} · Restart app after changing toggle or port."),
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(badge(
                    if dbg.obs_listening { t.success_bg } else { t.bg_control },
                    if dbg.obs_listening { t.success } else { t.text_muted },
                    if dbg.obs_listening { "Active" } else { "Stopped" },
                ))
                .child(
                    fluent_btn(t, false)
                        .id("obs-copy-url")
                        .h(px(26.0))
                        .px(px(8.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(obs_url_copy.clone()));
                            this.state
                                .lock()
                                .set_notice(InfoSeverity::Success, "Copied OBS Browser Source URL.");
                        }))
                        .child(fluent_icon("copy", 11.0, t.text_primary))
                        .child("Copy URL"),
                )
                .child(
                    div()
                        .id("obs-en")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.ipc.enable_obs_http_bridge = !s.config.ipc.enable_obs_http_bridge;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, ipc.enable_obs_http_bridge)),
                ),
        ).locate(app,t,"obs-browser-source-sse-caption-bridge"))
        // Live Counters
        .child(
            div()
                .flex()
                .items_stretch()
                .gap(px(8.0))
                .flex_wrap()
                .child(stat_tile(
                    "ACTIVE OBS CLIENTS",
                    dbg.obs_active_clients.to_string(),
                    if dbg.obs_active_clients > 0 { t.success } else { t.text_primary },
                ))
                .child(stat_tile(
                    "TOTAL OBS CONNECTIONS",
                    dbg.obs_total_connections.to_string(),
                    t.text_primary,
                ))
                .child(stat_tile(
                    "CAPTIONS BROADCAST",
                    dbg.obs_broadcasts_total.to_string(),
                    t.accent,
                ))
                .child(stat_tile(
                    "IPC REQUESTS",
                    dbg.ipc_requests_total.to_string(),
                    t.text_primary,
                )),
        )
        .when(dbg.ipc_last_error.is_some() || dbg.obs_last_error.is_some(), |d| {
            let err_msg = dbg
                .obs_last_error
                .clone()
                .or(dbg.ipc_last_error.clone())
                .unwrap_or_default();
            d.child(
                div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(rgba(0xef444418))
                    .border_1()
                    .border_color(t.danger)
                    .text_xs()
                    .text_color(t.danger)
                    .child(format!("Last server error: {err_msg}")),
            )
        })
        // Scrollable Copyable Connection & Debug Log Console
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
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("terminal", 14.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Connection & Debug Log"),
                                )
                                .child(badge(
                                    t.bg_control,
                                    t.text_secondary,
                                    format!("{} events", dbg.recent_events.len()),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    guarded_btn(
                                        t,
                                        "ipc-log-copy",
                                        false,
                                        ActionGuard::check(
                                            has_logs,
                                            "Copy all IPC & OBS debug log lines",
                                            "No log events recorded yet",
                                        ),
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                log_text.clone(),
                                            ));
                                            this.state.lock().set_notice(
                                                InfoSeverity::Success,
                                                "Copied IPC & OBS debug log.",
                                            );
                                        }),
                                    )
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .child(fluent_icon("copy", 11.0, t.text_primary))
                                    .child("Copy All"),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "ipc-log-clear",
                                        false,
                                        ActionGuard::check(
                                            has_logs,
                                            "Clear the in-memory IPC & OBS debug log",
                                            "Log is already empty",
                                        ),
                                        cx.listener(|this, _, _, cx| {
                                            if let Ok(mut d) = this.state.lock().ipc_debug.lock() {
                                                d.recent_events.clear();
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .child("Clear"),
                                ),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .h(px(196.0))
                        .rounded(px(5.0))
                        .bg(if t.is_dark { rgb(0x141414) } else { t.bg_input })
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(8.0))
                        .pr(px(14.0))
                        .child(
                            div()
                                .id("ipc-log-scroll")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&app.ipc_log_scroll_handle)
                                .child(log_rows),
                        )
                        .child(fluent_v_scrollbar(t, &app.ipc_log_scroll_handle)),
                )
                .when(!dbg.obs_last_payload.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .font_family("Consolas")
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(format!("Last broadcast payload: {}", dbg.obs_last_payload)),
                    )
                }),
        )
        // How to Use in OBS Studio
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_icon("help", 14.0, t.accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("How to Use in OBS Studio"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("1. Enable 'OBS Browser Source SSE Caption Bridge' above (and restart Speech Translate if you just toggled it or changed the port).")
                        .child(format!("2. In OBS Studio, add a new Source -> Browser, and paste URL: {obs_url}"))
                        .child("3. Set Width to 1920 and Height to 200 (or match your scene width). Keep 'Shutdown source when not visible' unchecked if you want instant reconnection.")
                        .child("4. Click 'Send Test Caption' above to verify Active OBS Clients increments to 1 and the test line renders transparently over your scene.")
                        .child("5. Tip: For CLI automation or Stream Deck triggers, call `stctl status` or `stctl record toggle` via the Local IPC Server."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .p(px(8.0))
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .child(obs_css.clone()),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("obs-copy-css")
                                .h(px(24.0))
                                .px(px(8.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(obs_css.clone()));
                                    this.state
                                        .lock()
                                        .set_notice(InfoSeverity::Success, "Copied OBS transparent CSS snippet.");
                                }))
                                .child(fluent_icon("copy", 11.0, t.text_primary))
                                .child("Copy CSS"),
                        ),
                ),
        )
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
fn form_row(t: FluentTheme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .w(px(110.0))
                .text_xs()
                .text_color(t.text_secondary)
                .child(label.to_string()),
        )
        .child(div().flex_1().child(control))
}

fn form_row_top(t: FluentTheme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .child(
            div()
                .w(px(110.0))
                .pt(px(6.0))
                .text_xs()
                .text_color(t.text_secondary)
                .child(label.to_string()),
        )
        .child(div().flex_1().min_w(px(0.0)).child(control))
}

pub(crate) fn read_cached_listings(app: &SpeechTranslateApp) {
    let state = app.state.clone();
    let (dir, rt) = {
        let s = state.lock();
        (s.paths.cache_dir.clone(), s.tokio_rt.clone())
    };
    rt.spawn(async move {
        for tab in [AsrBackendTab::WhisperCpp, AsrBackendTab::OnnxLocal]
            .into_iter()
            .chain(AsrBackendTab::SPEECH_ENGINES)
        {
            let path = st_models::listing::file(&dir, tab);
            if let Ok(bytes) = tokio::fs::read(path).await
                && let Ok(listing) = serde_json::from_slice::<st_models::listing::Listing>(&bytes)
            {
                let mut s = state.lock();
                if s.paths.cache_dir != dir {
                    return;
                }
                if !s.catalog_status.contains_key(tab.default_model())
                    && !s.catalog_loading.contains(tab.default_model())
                {
                    listing.apply(&mut s.registry, tab);
                    s.catalog_status
                        .insert(tab.default_model().into(), catalog_date(listing.timestamp));
                    s.notify_ui();
                }
            }
        }
    });
}

fn catalog_date(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|d| {
            format!(
                "Checked {}",
                d.with_timezone(&chrono::Local).format("%b %d · %H:%M")
            )
        })
        .unwrap_or_else(|| "Cached".into())
}

pub(crate) fn refresh_listing(app: &SpeechTranslateApp, tab: AsrBackendTab, force: bool) {
    if !app.catalog_online || tab == AsrBackendTab::CloudOpenAi {
        return;
    }
    let state = app.state.clone();
    let key = tab.default_model();
    let (dir, rt, reg, proxy) = {
        let mut s = state.lock();
        if !s.catalog_loading.insert(key.into()) {
            return;
        }
        (
            s.paths.cache_dir.clone(),
            s.tokio_rt.clone(),
            s.registry.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
        )
    };
    rt.spawn(async move {
        use st_models::listing::{self, Listing};
        let path = listing::file(&dir, tab);
        let old = tokio::fs::read(&path)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Listing>(&bytes).ok());
        let fresh = old.as_ref().is_some_and(|cache| {
            (0..86400).contains(&(chrono::Utc::now().timestamp() - cache.timestamp))
        });
        let mut warning = None;
        let current = if fresh && !force {
            old
        } else {
            match listing::refresh(&reg, tab, proxy).await {
                Ok(mut data) => {
                    if let Some(old) = old {
                        data.merge_previous(old);
                    }
                    let tmp = path.with_extension("tmp");
                    let saved = if let Ok(bytes) = serde_json::to_vec(&data) {
                        tokio::fs::create_dir_all(&dir).await.is_ok()
                            && tokio::fs::write(&tmp, bytes).await.is_ok()
                            && crate::model_languages::replace_cache_file(tmp, path)
                                .await
                                .is_ok()
                    } else {
                        false
                    };
                    if !saved {
                        warning = Some("Updated for this session only".to_string());
                    }
                    Some(data)
                }
                Err(_) => {
                    warning = Some(if old.is_some() {
                        "Offline · cached list".into()
                    } else {
                        "Offline · built-in list".into()
                    });
                    old
                }
            }
        };
        let mut s = state.lock();
        s.catalog_loading.remove(key);
        if s.paths.cache_dir != dir {
            return;
        }
        if let Some(listing) = current {
            listing.apply(&mut s.registry, tab);
            s.catalog_status
                .insert(key.to_string(), catalog_date(listing.timestamp));
        }
        if let Some(msg) = warning {
            s.catalog_status.insert(key.to_string(), msg);
        }
        s.notify_ui();
    });
}

pub(super) fn switch_asr_tab(
    app: &mut SpeechTranslateApp,
    tab: AsrBackendTab,
    cx: &mut Context<SpeechTranslateApp>,
) {
    refresh_listing(app, tab, false);
    app.model_search_input
        .update(cx, |i, cx| i.set_value("", cx));
    let anim_cfg = {
        let mut s = app.state.lock();
        s.settings_asr_tab = tab;
        s.models_table_page = 0;
        s.model_lang_filter = "all".into();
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
        s.config.animations.clone()
    };
    app.animator.trigger_tab_switch(&anim_cfg);
    app.load_selected_settings_profiles_into_inputs(cx);
    cx.notify();
}

#[derive(Clone, Copy)]
enum ModelAction {
    Download,
    DeleteWeights,
    RemoveCustom,
}

fn confirm_model_action(app: &SpeechTranslateApp, model_id: &str, action: ModelAction) {
    let mut s = app.state.lock();
    let Some(spec) = s.registry.spec(model_id) else {
        return;
    };
    let name = spec.display_name.clone();
    let id = spec.id.clone();
    let (title, body, button, danger) = match action {
        ModelAction::Download => {
            let size = if spec.size_mb > 0 {
                format!(" (about {} MB)", spec.size_mb)
            } else {
                String::new()
            };
            (
                "Download model?",
                format!("Download {name}{size} to your models folder?"),
                "Download",
                false,
            )
        }
        ModelAction::DeleteWeights => (
            "Delete model files?",
            format!(
                "Delete the downloaded files for {name}? You can download them again from this list."
            ),
            "Delete",
            true,
        ),
        ModelAction::RemoveCustom => {
            let detail = if matches!(spec.source, ModelSource::LocalPath { .. }) {
                "Your original files will be kept."
            } else {
                "Any downloaded files for this model will also be deleted."
            };
            (
                "Delete custom model?",
                format!("Remove {name} from the catalog? {detail}"),
                "Delete",
                true,
            )
        }
    };
    let state = Arc::downgrade(&app.state);
    s.request_confirm(title, body, button, danger, move |s| {
        let Some(state) = state.upgrade() else { return };
        if s.download_cancels.contains_key(&id) {
            return;
        }
        let id = id.clone();
        let name = name.clone();
        if matches!(action, ModelAction::Download) {
            let Some(spec) = s.registry.spec(&id).cloned() else {
                return;
            };
            let dest_dir = s.registry.model_dir_for(&spec);
            let mirror = s.config.huggingface_mirror.clone();
            let cancel = CancellationToken::new();
            s.download_cancels.insert(id, cancel.clone());
            s.set_notice(InfoSeverity::Info, format!("Downloading {name}…"));
            s.tokio_rt
                .spawn(download_model(state, spec, dest_dir, mirror, cancel));
            return;
        }
        let registry = s.registry.clone();
        s.tokio_rt.spawn_blocking(move || {
            let result = registry.delete_downloaded_files(&id);
            let mut s = state.lock();
            let result = result.and_then(|_| {
                if matches!(action, ModelAction::RemoveCustom) {
                    s.registry.delete_custom_model(&id, false)?;
                    if s.editing_custom_model_id.as_deref() == Some(&id) {
                        s.editing_custom_model_id = None;
                        s.custom_model_modal_open = false;
                    }
                }
                Ok(())
            });
            match result {
                Ok(()) => s.set_notice(InfoSeverity::Info, format!("Deleted {name}.")),
                Err(err) => s.set_notice(
                    InfoSeverity::Error,
                    format!("Could not delete {name}. {err}"),
                ),
            }
        });
    });
}

pub(crate) async fn download_model(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    spec: st_core::ModelSpec,
    dest_dir: std::path::PathBuf,
    mirror: String,
    cancel: CancellationToken,
) {
    let downloader = ModelDownloader::new(mirror);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let state_rx = state.clone();
    let events = tokio::spawn(async move {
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
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Downloaded '{model_id}' → {}", path.display()),
                    );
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
    let result = downloader
        .download_model(&spec, &dest_dir, cancel, Some(tx))
        .await;
    let _ = events.await;
    if let Err(err) = result {
        let mut s = state.lock();
        if s.download_cancels.remove(&spec.id).is_some() {
            s.active_downloads.remove(&spec.id);
            s.set_notice(InfoSeverity::Error, format!("Download failed. {err}"));
        }
    }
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
                    let used = json
                        .get("character_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let limit = json
                        .get("character_limit")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(500_000)
                        .max(1);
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
            if e.file_type().is_ok_and(|ty| !ty.is_symlink()) {
                sum += dir_size(&e.path());
            }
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
