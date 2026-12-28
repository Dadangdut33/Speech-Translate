use super::actions::{confirm_tts_model_action, refresh_tts_listing, tts_catalog_key};
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::settings::{ModelAction, model_language_summary};
use crate::pages::settings_search::Locate;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{ModelKind, ModelRuntime, ModelSource, TtsBackendTab};
use st_models::{InstalledState, ModelRegistry};
use std::sync::Arc;

fn tts_model_search_url(tab: TtsBackendTab) -> Option<&'static str> {
    match tab {
        TtsBackendTab::Pocket => Some("https://huggingface.co/models?search=pocket-tts"),
        TtsBackendTab::Kokoro => Some("https://huggingface.co/models?search=Kokoro-82M+onnx"),
        TtsBackendTab::Piper => Some("https://huggingface.co/rhasspy/piper-voices"),
        _ => None,
    }
}

pub(super) fn sync_profile_from_selected_model(
    profile: &mut st_core::TtsProfile,
    tab: TtsBackendTab,
    spec: &st_core::ModelSpec,
    discovered_voices: Option<&[String]>,
) {
    let model_id = &spec.id;
    profile.model_id = model_id.clone();
    match tab {
        TtsBackendTab::Pocket => {
            if let Some(lang) = ModelRegistry::pocket_lang_key(spec) {
                let changed_lang = profile.settings.pocket_model != lang;
                let prev_default = st_tts::pocket::default_voice(&profile.settings.pocket_model);
                if changed_lang
                    || profile.settings.pocket_voice == prev_default
                    || !st_tts::pocket::VOICES.contains(&profile.settings.pocket_voice.as_str())
                {
                    let next_voice = st_tts::pocket::default_voice(lang).to_string();
                    profile.settings.pocket_voice = next_voice.clone();
                    profile.voice = next_voice;
                }
                profile.settings.pocket_model = lang.to_string();
            } else if let Some(first_repo_voice) = discovered_voices.and_then(|v| v.first()) {
                profile.settings.pocket_voice = first_repo_voice.clone();
                profile.voice = st_tts::pocket::voice_display_label(first_repo_voice);
            } else if st_tts::pocket::predefined_voice_audio_url(&profile.settings.pocket_voice)
                .is_none()
                && !profile.settings.pocket_voice.starts_with("hf://")
                && !profile.settings.pocket_voice.starts_with("http")
            {
                profile.settings.pocket_voice = "alba".into();
                profile.voice = "alba".into();
            }
        }
        TtsBackendTab::Kokoro => {
            profile.settings.kokoro_variant = spec.display_name.clone();
            let valid_voices =
                st_tts::kokoro::voices_for_kokoro_model(discovered_voices, &spec.languages, None);
            let cur_id = st_tts::kokoro::kokoro_voice_id(&profile.settings.default_voice);
            if !valid_voices.iter().any(|v| v == cur_id)
                && let Some(first) = valid_voices.first()
            {
                let lbl = st_tts::kokoro::kokoro_voice_label(first);
                profile.settings.default_voice = lbl.clone();
                profile.voice = lbl;
            }
        }
        TtsBackendTab::Piper => {
            let voice_from_tag = spec
                .tags
                .iter()
                .find_map(|tag| tag.strip_prefix("piper-voice:"));
            let voice = voice_from_tag
                .map(|v| v.to_string())
                .or_else(|| {
                    match model_id.as_str() {
                        "piper-en-us-lessac" => Some("en_US-lessac-medium"),
                        "piper-en-amy" => Some("en_US-amy-medium"),
                        "piper-en-gb-alan" => Some("en_GB-alan-medium"),
                        "piper-de-thorsten" => Some("de_DE-thorsten-medium"),
                        "piper-fr-siwis" => Some("fr_FR-siwis-medium"),
                        "piper-es-davefx" => Some("es_ES-davefx-medium"),
                        "piper-ru-dmitri" => Some("ru_RU-dmitri-medium"),
                        "piper-zh-huayan" => Some("zh_CN-huayan-medium"),
                        _ => None,
                    }
                    .map(str::to_string)
                })
                .unwrap_or_else(|| spec.display_name.clone());
            profile.settings.piper_voice_model = voice.clone();
            profile.settings.piper_speaker.clear();
            profile.settings.piper_use_model_defaults = true;
            profile.voice = voice;
        }
        _ => {}
    }
}

pub(super) fn render_tts_models_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    tab: TtsBackendTab,
    has_tab_profile: bool,
    bound_model_id: &str,
    cx: &mut Context<SpeechTranslateApp>,
) -> Option<Div> {
    let expected_runtime = match tab {
        TtsBackendTab::Pocket => ModelRuntime::PocketTts,
        TtsBackendTab::Kokoro => ModelRuntime::OnnxKokoroTts,
        TtsBackendTab::Piper => ModelRuntime::OnnxPiperTts,
        _ => return None,
    };

    let (
        models,
        downloads,
        models_dir,
        lang_cache,
        models_page,
        model_scope,
        model_lang_filter,
        refreshing,
        catalog_label,
        pocket_rt_ready,
    ) = {
        let s = app.state.lock();
        let list = s
            .registry
            .list_matching(|spec| spec.kind == ModelKind::Tts && spec.runtime == expected_runtime);
        let key = tts_catalog_key(tab);
        let pocket_rt = s
            .runtime_packs
            .iter()
            .any(|p| p.id == "pocket-tts" && p.ready);
        (
            list,
            s.active_downloads.clone(),
            s.paths.models_dir.clone(),
            s.lang_cache.clone(),
            s.tts_models_table_page,
            s.tts_model_list_scope,
            s.tts_model_lang_filter.clone(),
            s.catalog_loading.contains(&key),
            s.catalog_status
                .get(&key)
                .cloned()
                .unwrap_or_else(|| "Built-in list".to_owned()),
            pocket_rt,
        )
    };

    // Build searchable Language filter options from all models on this TTS tab
    let mut available_lang_codes = std::collections::BTreeSet::<String>::new();
    let mut has_multilingual = false;
    for item in &models {
        for tag in &item.spec.languages {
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

    // Filter & paginate models (10 per page — matching STT)
    let models_per_page = 10usize;
    let search = app.tts_model_search_query.clone();
    let query = search.as_str();
    let mut matches: Vec<_> = models
        .iter()
        .filter(|item| {
            let spec = &item.spec;
            let scope_ok = match model_scope {
                crate::state::ModelListScope::All => true,
                crate::state::ModelListScope::Recommended => {
                    spec.tags.iter().any(|t| t == "recommended")
                        || spec.id == bound_model_id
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
                let tags = &spec.languages;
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
            spec.id.to_lowercase().contains(query)
                || spec.display_name.to_lowercase().contains(query)
                || lang_short.to_lowercase().contains(query)
                || lang_full.to_lowercase().contains(query)
                || matches!(&spec.source, ModelSource::HuggingFace { repo_id, .. } if repo_id.to_lowercase().contains(query))
        })
        .collect();
    let tts_models_sort = app.state.lock().table_sorts.get("tts-models").copied();
    if let Some((col, asc)) = tts_models_sort {
        let status_key = |state: &InstalledState, id: &str| -> (u8, String) {
            if state.is_ready() {
                (0, state.badge_label())
            } else if downloads.contains_key(id) {
                (1, String::new())
            } else {
                (2, state.badge_label())
            }
        };
        matches.sort_by(|a, b| {
            let ord = match col {
                0 => (has_tab_profile && !bound_model_id.is_empty() && bound_model_id == b.spec.id)
                    .cmp(
                        &(has_tab_profile
                            && !bound_model_id.is_empty()
                            && bound_model_id == a.spec.id),
                    ),
                1 => crate::columns::cmp_ci(&a.spec.display_name, &b.spec.display_name),
                2 => {
                    let (la, _) = model_language_summary(&a.spec, &lang_cache);
                    let (lb, _) = model_language_summary(&b.spec, &lang_cache);
                    crate::columns::cmp_ci(&la, &lb)
                }
                3 => crate::columns::cmp_ci(
                    &a.spec.quantization.label(),
                    &b.spec.quantization.label(),
                ),
                4 => a.spec.size_mb.cmp(&b.spec.size_mb),
                5 => a.spec.vram_mb.cmp(&b.spec.vram_mb),
                6 => status_key(&a.state, &a.spec.id).cmp(&status_key(&b.state, &b.spec.id)),
                _ => std::cmp::Ordering::Equal,
            };
            crate::columns::apply_sort_dir(ord, asc)
                .then_with(|| crate::columns::cmp_ci(&a.spec.display_name, &b.spec.display_name))
        });
    }

    let total_models = matches.len();
    let total_model_pages = total_models.div_ceil(models_per_page).max(1);
    let safe_models_page = models_page.min(total_model_pages - 1);
    let m_start = safe_models_page * models_per_page;
    let m_end = (m_start + models_per_page).min(total_models);

    let models_cols = app.columns.table(
        "tts-models",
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
        let is_bound = has_tab_profile && !bound_model_id.is_empty() && bound_model_id == spec.id;
        let dl = downloads.get(&spec.id).cloned();
        let vram_note = if spec.runtime == ModelRuntime::PocketTts {
            "CPU only".to_owned()
        } else if spec.vram_mb > 0 {
            format!("~{} MB", spec.vram_mb)
        } else {
            "—".to_string()
        };

        let mid_use = mid.clone();
        let mid_dl = mid.clone();
        let mid_cancel = mid.clone();
        let mid_del = mid.clone();
        let mid_edit = mid.clone();
        let mid_rm = mid.clone();
        let is_custom = spec.is_user_defined;
        let needs_pocket_rt = spec.runtime == ModelRuntime::PocketTts
            && ModelRegistry::pocket_lang_key(spec).is_some()
            && !pocket_rt_ready;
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
        let row_langs = st_core::languages_for_asr_model(spec, &lang_cache);
        let row_concrete_langs = row_langs.iter().filter(|l| l.code != "auto").count();
        let row_is_multi_lang = row_concrete_langs > 1;
        let lang_modal_title = spec.display_name.clone();
        let lang_modal_sub = source_sub_lbl.clone();
        let spec_for_use = spec.clone();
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
                        .id(SharedString::from(format!("tts-m-use-{mid_use}")))
                        .w(models_cols.width(0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            let discovered = s
                                .registry
                                .discovered_tts_voices(&spec_for_use)
                                .map(|v| v.to_vec());
                            s.local_voice_info = Default::default();
                            let sel_id = s.settings_selected_tts_profile_id.clone();
                            if let Some(p) = s
                                .profiles
                                .tts_profiles
                                .iter_mut()
                                .find(|x| x.id == sel_id && x.engine == tab)
                            {
                                sync_profile_from_selected_model(
                                    p,
                                    tab,
                                    &spec_for_use,
                                    discovered.as_deref(),
                                );
                                s.tts_model_lang_page = 0;
                                s.tts_preview_lang = "auto".into();
                                s.invalidate_voice_preview();
                                s.sync_active_tts_to_config();
                                s.save_all();
                            } else {
                                s.set_notice(
                                    InfoSeverity::Info,
                                    format!(
                                        "Click Add under {} profiles first to select a model.",
                                        tab.label()
                                    ),
                                );
                            }
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, has_tab_profile && is_bound, "Use")),
                )
                .child(
                    models_cols
                        .cell(1)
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
                                        .font_weight(if is_bound {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .child(spec.display_name.clone()),
                                )
                                .when(is_custom, |d| {
                                    d.child(badge(rgba(0x22d3ee1f), t.accent, "Custom"))
                                }),
                        )
                        .child(match source_url_opt {
                            Some(url) => {
                                let url_open = url.clone();
                                let row_id = SharedString::from(format!("tts-m-url-{mid}"));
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
                .child({
                    let lang_cell_id = format!("tts-m-lang-{mid}");
                    let lang_dbg_id = lang_cell_id.clone();
                    let tip = if row_is_multi_lang {
                        format!("{lang_full} — Click to view all {row_concrete_langs} languages")
                    } else {
                        lang_full
                    };
                    let cell = div()
                        .id(SharedString::from(lang_cell_id))
                        .debug_selector(move || lang_dbg_id.clone())
                        .w(models_cols.width(2))
                        .flex_shrink_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(if row_is_multi_lang {
                            t.accent
                        } else if lang_short == "—" {
                            t.text_muted
                        } else {
                            t.text_secondary
                        })
                        .when(row_is_multi_lang, |d| {
                            d.cursor_pointer()
                                .hover(move |s| s.text_color(t.accent_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    crate::app_view::open_model_languages_modal(
                                        this,
                                        lang_modal_title.clone(),
                                        lang_modal_sub.clone(),
                                        row_langs.clone(),
                                        cx,
                                    );
                                }))
                        })
                        .child(lang_short);
                    with_fluent_tooltip(cell, t, tip, false)
                })
                .child(
                    div()
                        .w(models_cols.width(3))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(spec.quantization.label()),
                )
                .child(
                    div()
                        .w(models_cols.width(4))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(if spec.size_mb == 0 {
                            "—".to_owned()
                        } else {
                            format!("{} MB", spec.size_mb)
                        }),
                )
                .child(
                    div()
                        .w(models_cols.width(5))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .child(vram_note),
                )
                .child(
                    div()
                        .w(models_cols.width(6))
                        .flex_shrink_0()
                        .text_color(if item.state.is_ready() {
                            t.success
                        } else {
                            t.text_muted
                        })
                        .child(if let Some(p) = &dl {
                            format!("{:.0}%", p.fraction() * 100.0)
                        } else {
                            item.state.badge_label()
                        }),
                )
                .child(
                    div()
                        .w(models_cols.width(7))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .items_center()
                        .gap(px(4.0))
                        .when(dl.is_some(), |d| {
                            d.child(
                                fluent_btn(t, false)
                                    .id(SharedString::from(format!("tts-m-can-{mid_cancel}")))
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
                        .when(
                            dl.is_none() && matches!(item.state, InstalledState::NotDownloaded),
                            |d| {
                                let dl_sel = format!("tts-m-dl-{mid_dl}");
                                d.child(
                                    guarded_btn(
                                        t,
                                        SharedString::from(dl_sel.clone()),
                                        false,
                                        ActionGuard::check(
                                            !needs_pocket_rt,
                                            "Download model weights to local storage",
                                            "Install the Pocket TTS runtime above first to download weights",
                                        ),
                                        cx.listener(move |this, _, _, cx| {
                                            confirm_tts_model_action(
                                                this,
                                                &mid_dl,
                                                ModelAction::Download,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .debug_selector(move || dl_sel.clone())
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .child(fluent_icon(
                                        "download",
                                        12.0,
                                        if needs_pocket_rt {
                                            t.text_muted
                                        } else {
                                            t.text_primary
                                        },
                                    ))
                                    .child("Get"),
                                )
                            },
                        )
                        .when(is_custom && dl.is_none(), |d| {
                            d.child(
                                guarded_icon_btn(
                                    t,
                                    SharedString::from(format!("tts-m-edit-{mid_edit}")),
                                    "edit",
                                    false,
                                    ActionGuard::ready("Edit custom model details"),
                                    cx.listener(move |this, _, _, cx| {
                                        let src_url = match &spec_for_edit.source {
                                            ModelSource::LocalPath { path } => path.clone(),
                                            ModelSource::DirectUrl { url, .. } => url.clone(),
                                            ModelSource::HuggingFace {
                                                repo_id,
                                                revision,
                                                files,
                                            } if revision != "main" && !files.is_empty() => {
                                                format!(
                                                    "https://huggingface.co/{repo_id}/resolve/{revision}/{}",
                                                    files[0]
                                                )
                                            }
                                            ModelSource::HuggingFace { repo_id, .. } => {
                                                repo_id.clone()
                                            }
                                            _ => String::new(),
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
                                        s.custom_model_target_tts = Some(tab);
                                        s.model_template = spec_for_edit
                                            .tags
                                            .iter()
                                            .find_map(|tag| tag.strip_prefix("template:"))
                                            .unwrap_or(tab.default_model_id())
                                            .to_string();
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
                                    SharedString::from(format!("tts-m-rm-{mid_rm}")),
                                    "trash",
                                    false,
                                    ActionGuard::ready(
                                        "Delete this custom model from catalog (and remove downloaded files)",
                                    ),
                                    cx.listener(move |this, _, _, cx| {
                                        confirm_tts_model_action(
                                            this,
                                            &mid_rm,
                                            ModelAction::RemoveCustom,
                                        );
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
                                        SharedString::from(format!("tts-m-del-{mid_del}")),
                                        "trash",
                                        false,
                                        ActionGuard::ready("Delete downloaded model weights"),
                                        cx.listener(move |this, _, _, cx| {
                                            confirm_tts_model_action(
                                                this,
                                                &mid_del,
                                                ModelAction::DeleteWeights,
                                            );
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

    // Active download progress cards for TTS models on this tab
    let mut dl_cards = div().flex().flex_col().gap(px(6.0));
    let mut has_tab_downloads = false;
    for (mid, prog) in &downloads {
        let Some(model) = models.iter().find(|m| &m.spec.id == mid) else {
            continue;
        };
        has_tab_downloads = true;
        let m_name = model.spec.display_name.clone();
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

    let location_dir = if tab == TtsBackendTab::Pocket {
        models_dir.join("tts").join("pocket-tts")
    } else {
        models_dir.clone()
    };
    let models_dir_open = location_dir.clone();

    Some(
        group_box(t)
            .locate(app, t, "tts-models")
            .debug_selector(|| "tts-models-card".into())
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
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .flex_wrap()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Models & Weights"),
                            )
                            .when_some(tts_model_search_url(tab), |d, url| {
                                d.child(
                                    div()
                                        .id("tts-hf-search")
                                        .debug_selector(|| "tts-hf-search".into())
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .text_xs()
                                        .text_color(t.accent)
                                        .cursor_pointer()
                                        .hover(move |style| style.text_color(t.accent_hover))
                                        .on_click(move |_, _, cx| cx.open_url(url))
                                        .child(fluent_icon("globe", 12.0, t.accent))
                                        .child("Search Hugging Face"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                fluent_btn(t, true)
                                    .id("tts-add-custom-modal")
                                    .debug_selector(|| "tts-add-custom-modal".into())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.settings_dialog_scroll = ScrollHandle::new();
                                        this.custom_model_url_input
                                            .update(cx, |i, cx| i.set_value("", cx));
                                        this.custom_model_name_input
                                            .update(cx, |i, cx| i.set_value("", cx));
                                        this.custom_model_file_input
                                            .update(cx, |i, cx| i.set_value("", cx));
                                        this.custom_model_docs_input
                                            .update(cx, |i, cx| i.set_value("", cx));
                                        this.custom_model_notes_input
                                            .update(cx, |i, cx| i.set_value("", cx));
                                        let mut s = this.state.lock();
                                        s.custom_model_target_tts = Some(tab);
                                        s.editing_custom_model_id = None;
                                        s.model_template = tab.default_model_id().into();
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
                                    .id("tts-browse-dir")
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
                                    .id("tts-open-dir")
                                    .on_click(move |_, _, _| {
                                        let _ = std::fs::create_dir_all(&models_dir_open);
                                        let _ = open::that(&models_dir_open);
                                    })
                                    .child("Open folder"),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(format!("Location: {}", location_dir.display())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .id("tts-search-row")
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(180.))
                                    .child(app.tts_model_search_input.clone()),
                            )
                            .child(
                                combo_trigger(t, model_scope.label(), false)
                                    .id("tts-scope-filter")
                                    .debug_selector(|| "tts-scope-filter".into())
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
                                                        s.tts_model_list_scope =
                                                            crate::state::ModelListScope::from_id(
                                                                &val,
                                                            );
                                                        s.tts_models_table_page = 0;
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                            .child(
                                combo_trigger(t, model_lang_filter_label.clone(), false)
                                    .id("tts-lang-filter")
                                    .debug_selector(|| "tts-lang-filter".into())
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
                                                        s.tts_model_lang_filter = val;
                                                        s.tts_models_table_page = 0;
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "tts-refresh-default-models",
                                    false,
                                    ActionGuard::check(
                                        !refreshing,
                                        "Refresh model list, sizes, and language metadata from Hugging Face and cache it locally",
                                        "Already refreshing",
                                    ),
                                    cx.listener(move |this, _, _, cx| {
                                        refresh_tts_listing(this, tab, true);
                                        cx.notify();
                                    }),
                                )
                                .debug_selector(|| "tts-refresh-default-models".into())
                                .child("Refresh"),
                            )
                            .when(!query.is_empty() || model_lang_filter != "all", |d| {
                                d.child(
                                    fluent_btn(t, false)
                                        .id("tts-clear-filter")
                                        .child("Clear")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.tts_model_search_input
                                                .update(cx, |input, cx| input.set_value("", cx));
                                            let mut s = this.state.lock();
                                            s.tts_model_lang_filter = "all".into();
                                            s.tts_models_table_page = 0;
                                            drop(s);
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(div().text_xs().text_color(t.text_muted).child(
                                if refreshing {
                                    "Checking catalog & Hugging Face…".into()
                                } else {
                                    catalog_label
                                },
                            ))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child(format!("{total_models} of {}", models.len())),
                            ),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(t.text_muted)
                    .child("Recommended models are shown by default. Switch to All models after Refresh to browse additional Hugging Face models. VRAM estimates are model references."),
            )
            .when(has_tab_downloads, |d| d.child(dl_cards))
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
                            .children(crate::columns::sortable_header(
                                &models_cols,
                                "tts-models",
                                t,
                                tts_models_sort,
                                [
                                    ("Active", true),
                                    ("Model", true),
                                    ("Languages", true),
                                    ("Quant", true),
                                    ("Download", true),
                                    ("VRAM est.", true),
                                    ("Status", true),
                                    ("Action", false),
                                ],
                                |s| s.tts_models_table_page = 0,
                                cx,
                            )),
                    )
                    .when(total_models == 0, |d| {
                        d.child(
                            div()
                                .p_3()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("No models match your filters."),
                        )
                    })
                    .child(model_rows)
                    .child(fluent_pagination_bar(
                        t,
                        "tts-mdl",
                        safe_models_page,
                        models_per_page,
                        total_models,
                        cx.listener(|this, _, _, cx| {
                            this.state.lock().tts_models_table_page = 0;
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.tts_models_table_page = s.tts_models_table_page.saturating_sub(1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.tts_models_table_page =
                                (s.tts_models_table_page + 1).min(total_model_pages - 1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().tts_models_table_page = total_model_pages - 1;
                            cx.notify();
                        }),
                    )),
            ),
    )
}
