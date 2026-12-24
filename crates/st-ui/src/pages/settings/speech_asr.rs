use super::super::settings_search::Locate;
use super::form_row;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{
    AsrBackendTab, AsrEngineProfile, ComputeDevice, ModelInferenceParams, ModelKind, ModelRuntime,
    ModelSource, VoicePreprocessingConfig, VoicePreprocessingPreset, languages_for_asr_model,
    languages_for_asr_runtime,
};
use st_models::{DownloadEvent, InstalledState, ModelDownloader};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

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

pub(super) fn render_speech_asr(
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
        } else if let Some(gb) = crate::pages::recommendations::whisper_reference(&spec.id) {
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
    let (refreshing_languages, is_manual_model_langs) = {
        let s = app.state.lock();
        let manual = bound_spec
            .as_ref()
            .is_some_and(|sp| s.lang_cache.has_manual_model_languages(&sp.id));
        (s.language_refresh, manual)
    };
    let refresh_id = selected_prof.model_id.clone();
    let manual_model_id = bound_spec.as_ref().map(|sp| sp.id.clone());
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
                        .when_some(manual_model_id.clone(), |row, mid| {
                            let lbl_for_modal = bound_label.clone();
                            let target_obj = crate::pages::lang_override_ui::LangTarget::Model {
                                model_id: mid,
                                label: lbl_for_modal,
                            };
                            let is_open = {
                                let s = app.state.lock();
                                s.lang_picker_win.is_some()
                                    && s.lang_picker_target.as_ref() == Some(&target_obj)
                            };
                            row.child(
                                fluent_btn(t, is_open)
                                    .id("model-lang-edit-btn")
                                    .debug_selector(|| "model-lang-edit-btn".into())
                                    .h(px(26.0))
                                    .px(px(9.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        crate::pages::lang_override_ui::LangPickerWindow::toggle(
                                            this.state.clone(),
                                            target_obj.clone(),
                                            cx,
                                        );
                                    }))
                                    .child(fluent_icon(
                                        "sliders",
                                        11.0,
                                        if is_open { t.accent_text } else { t.text_primary },
                                    ))
                                    .child("Customize languages"),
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

pub(in crate::pages) fn switch_asr_tab(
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
