use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::pages::lang_override_ui::{LangPickerWindow, LangTarget};
use crate::pages::settings_search::Locate;
use crate::state::AppState;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{LanguageEntry, TtsBackendTab, TtsProfile, languages_for_asr_model};

const CLOUD_TTS_LANGS: &[&str] = &[
    "en", "ja", "zh", "ko", "es", "fr", "de", "it", "pt", "nl", "ru", "ar", "hi", "id", "pl", "tr",
    "vi", "sv", "da", "fi", "el", "cs", "ro", "hu", "uk", "th", "ms", "fil",
];

pub(crate) fn tts_profile_lang_key(profile_id: &str) -> String {
    format!("tts-profile:{profile_id}")
}

fn extract_locale_code(voice_label: &str) -> Option<String> {
    let (_, rest) = voice_label.rsplit_once('(')?;
    let raw = rest.trim_end_matches(')').trim();
    let base = raw.split(['-', '_']).next()?;
    st_core::lang_cache::normalized_language_code(base)
}

pub(crate) fn default_languages_for_tts_profile(
    s: &AppState,
    tab: TtsBackendTab,
    prof: Option<&TtsProfile>,
) -> Vec<LanguageEntry> {
    match tab {
        TtsBackendTab::Pocket | TtsBackendTab::Kokoro | TtsBackendTab::Piper => {
            let Some(p) = prof else {
                return Vec::new();
            };
            let model_id = if !p.model_id.trim().is_empty() {
                p.model_id.clone()
            } else if tab == TtsBackendTab::Pocket && !p.settings.pocket_model.trim().is_empty() {
                format!("pocket-{}", p.settings.pocket_model)
            } else {
                tab.default_model_id().to_string()
            };
            if let Some(spec) = s.registry.spec(&model_id) {
                return languages_for_asr_model(spec, &s.lang_cache);
            }
            vec![LanguageEntry {
                code: "auto".into(),
                name: "Auto Detect".into(),
            }]
        }
        TtsBackendTab::System => {
            let mut codes = Vec::new();
            let chosen = prof
                .map(|p| p.settings.system_voice.as_str())
                .unwrap_or("OS Default Speech Voice");
            if chosen != "OS Default Speech Voice"
                && let Some(c) = extract_locale_code(chosen)
            {
                codes.push(c);
            } else {
                for v in &s.system_tts_voices {
                    if let Some(c) = extract_locale_code(v)
                        && !codes.contains(&c)
                    {
                        codes.push(c);
                    }
                }
            }
            if codes.is_empty() {
                codes.push("en".into());
            }
            let mut list: Vec<LanguageEntry> = codes
                .into_iter()
                .map(|code| LanguageEntry {
                    name: s.lang_cache.name_for(&code),
                    code,
                })
                .collect();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            if list.len() > 1 {
                list.insert(
                    0,
                    LanguageEntry {
                        code: "auto".into(),
                        name: "Auto Detect".into(),
                    },
                );
            }
            list
        }
        TtsBackendTab::Cloud => {
            let mut list: Vec<LanguageEntry> = CLOUD_TTS_LANGS
                .iter()
                .map(|&code| LanguageEntry {
                    code: code.to_string(),
                    name: s.lang_cache.name_for(code),
                })
                .collect();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            list.insert(
                0,
                LanguageEntry {
                    code: "auto".into(),
                    name: "Auto Detect".into(),
                },
            );
            list
        }
    }
}

pub fn effective_languages_for_tts_profile(
    s: &AppState,
    tab: TtsBackendTab,
    prof: Option<&TtsProfile>,
) -> (Vec<LanguageEntry>, bool) {
    if let Some(p) = prof {
        let key = tts_profile_lang_key(&p.id);
        if let Some(record) = s.lang_cache.asr_models.get(&key)
            && record.is_manual()
            && !record.languages.is_empty()
        {
            return (record.languages.clone(), true);
        }
    }
    (default_languages_for_tts_profile(s, tab, prof), false)
}

pub(super) fn render_tts_languages_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    tab: TtsBackendTab,
    selected_prof: Option<&TtsProfile>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        model_langs,
        is_manual_profile_langs,
        bound_spec,
        lang_cache,
        lang_page,
        refreshing_languages,
        lang_picker_open_for_key,
    ) = {
        let s = app.state.lock();
        let (langs, manual) = effective_languages_for_tts_profile(&s, tab, selected_prof);
        let spec = selected_prof
            .and_then(|p| {
                (!p.model_id.trim().is_empty()).then(|| s.registry.spec(&p.model_id).cloned())
            })
            .flatten();
        let open_key = s.lang_picker_win.is_some().then(|| {
            s.lang_picker_target.as_ref().map(|tgt| match tgt {
                LangTarget::Model { model_id, .. } => model_id.clone(),
                LangTarget::Translator { cache_key, .. } => cache_key.clone(),
            })
        });
        (
            langs,
            manual,
            spec,
            s.lang_cache.clone(),
            s.tts_model_lang_page,
            s.language_refresh,
            open_key.flatten(),
        )
    };

    let bound_label = match (selected_prof, bound_spec.as_ref()) {
        (Some(p), Some(sp)) => format!("{} · {}", p.name, sp.display_name),
        (Some(p), None) => p.name.clone(),
        (None, Some(sp)) => sp.display_name.clone(),
        (None, None) => tab.label().to_string(),
    };

    let refresh_source = bound_spec
        .as_ref()
        .and_then(st_core::lang_cache::model_language_source);
    let lang_count = model_langs.iter().filter(|l| l.code != "auto").count();

    let manual_key = selected_prof.map(|p| tts_profile_lang_key(&p.id));
    let refresh_id = bound_spec
        .as_ref()
        .map(|sp| sp.id.clone())
        .unwrap_or_default();

    let language_info = if let Some(ref key) = manual_key
        && let Some(record) = lang_cache.asr_models.get(key)
        && record.is_manual()
    {
        format!(
            "Manual override · Saved {}",
            record
                .checked
                .with_timezone(&chrono::Local)
                .format("%b %d, %H:%M")
        )
    } else if let Some(record) = bound_spec
        .as_ref()
        .and_then(|spec| lang_cache.cached_model_languages(spec))
    {
        if record.is_manual() {
            format!(
                "Model override · Saved {}",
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
    } else if selected_prof.is_none() {
        format!(
            "Add a {} profile above to customize languages per profile.",
            tab.label()
        )
    } else if lang_count == 0 {
        "This profile does not list individual language options.".to_string()
    } else if refresh_source.is_none() {
        "Bundled engine specification · No online language list".to_string()
    } else {
        "Bundled model specification".to_string()
    };

    let lang_q = app
        .tts_model_lang_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let mut filtered_langs: Vec<_> = model_langs
        .iter()
        .filter(|l| {
            lang_q.is_empty()
                || l.code.to_lowercase().contains(&lang_q)
                || l.name.to_lowercase().contains(&lang_q)
        })
        .collect();
    let tts_langs_sort = app.state.lock().table_sorts.get("tts-languages").copied();
    if let Some((col, asc)) = tts_langs_sort {
        filtered_langs.sort_by(|a, b| {
            let ord = match col {
                0 => crate::columns::cmp_ci(&a.code, &b.code),
                1 => crate::columns::cmp_ci(&a.name, &b.name),
                2 => (a.code != "auto")
                    .cmp(&(b.code != "auto"))
                    .then_with(|| crate::columns::cmp_ci(&a.name, &b.name)),
                _ => std::cmp::Ordering::Equal,
            };
            crate::columns::apply_sort_dir(ord, asc)
                .then_with(|| crate::columns::cmp_ci(&a.name, &b.name))
        });
    }
    let langs_per_page = 12usize;
    let total_langs = filtered_langs.len();
    let total_lang_pages = total_langs.div_ceil(langs_per_page).max(1);
    let safe_lang_page = lang_page.min(total_lang_pages - 1);
    let l_start = safe_lang_page * langs_per_page;
    let l_end = (l_start + langs_per_page).min(total_langs);

    let languages_cols =
        app.columns
            .table("tts-languages", 1, [(60., 45.), (0., 110.), (90., 60.)]);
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

    group_box(t)
        .locate(app, t, "tts-languages")
        .debug_selector(|| "tts-languages-card".into())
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
                        .child(format!("Languages · {bound_label} ({lang_count})")),
                )
                .child(
                    div()
                        .w(px(220.0))
                        .child(app.tts_model_lang_search_input.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .child(badge(
                    if is_manual_profile_langs {
                        rgba(0xf59e0b22)
                    } else if refresh_source.is_some() {
                        rgba(0x22d3ee1f)
                    } else {
                        t.bg_control
                    },
                    if is_manual_profile_langs {
                        t.warning
                    } else if refresh_source.is_some() {
                        t.accent
                    } else {
                        t.text_secondary
                    },
                    if is_manual_profile_langs {
                        "Manual override"
                    } else if refresh_source.is_some() {
                        "Online metadata"
                    } else {
                        "Bundled default"
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(language_info),
                )
                .when_some(manual_key, |row, key| {
                    let lbl_for_modal = bound_label.clone();
                    let target_obj = LangTarget::Model {
                        model_id: key.clone(),
                        label: lbl_for_modal,
                    };
                    let is_open = lang_picker_open_for_key.as_deref() == Some(key.as_str());
                    row.child(
                        fluent_btn(t, is_open)
                            .id("tts-model-lang-edit-btn")
                            .debug_selector(|| "tts-model-lang-edit-btn".into())
                            .h(px(26.0))
                            .px(px(9.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                LangPickerWindow::toggle(
                                    this.state.clone(),
                                    target_obj.clone(),
                                    cx,
                                );
                            }))
                            .child(fluent_icon(
                                "sliders",
                                11.0,
                                if is_open {
                                    t.accent_text
                                } else {
                                    t.text_primary
                                },
                            ))
                            .child("Customize languages"),
                    )
                })
                .when_some(refresh_source, |row, url| {
                    row.child(
                        fluent_btn(t, false)
                            .id("tts-model-language-source")
                            .h(px(26.0))
                            .child("Source")
                            .on_click(move |_, _, _| {
                                let _ = open::that(&url);
                            }),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "tts-model-language-refresh",
                            false,
                            ActionGuard::check(
                                !refreshing_languages && !is_manual_profile_langs,
                                "Read language support from this checkpoint’s metadata",
                                if is_manual_profile_langs {
                                    "Reset the manual override first to refresh from upstream metadata"
                                } else {
                                    "Language refresh in progress"
                                },
                            ),
                            cx.listener(move |this, _, _, cx| {
                                crate::model_languages::refresh(
                                    this,
                                    Some(refresh_id.clone()),
                                    false,
                                );
                                cx.notify();
                            }),
                        )
                        .h(px(26.0))
                        .child(fluent_icon("refresh", 12.0, t.text_primary))
                        .child(if refreshing_languages {
                            "Checking…"
                        } else {
                            "Refresh languages"
                        }),
                    )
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
                        .children(crate::columns::sortable_header(
                            &languages_cols,
                            "tts-languages",
                            t,
                            tts_langs_sort,
                            [("Code", true), ("Language", true), ("Type", true)],
                            |s| s.tts_model_lang_page = 0,
                            cx,
                        )),
                )
                .when(total_langs == 0, |d| {
                    let empty_msg = if selected_prof.is_none() && lang_q.is_empty() {
                        "Add a profile above and select a model in Models & Weights to view or customize its languages."
                    } else {
                        "No languages match your filter."
                    };
                    d.child(
                        div()
                            .p_3()
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child(empty_msg),
                    )
                })
                .child(lang_rows)
                .child(fluent_pagination_bar(
                    t,
                    "tts-lang",
                    safe_lang_page,
                    langs_per_page,
                    total_langs,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().tts_model_lang_page = 0;
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.tts_model_lang_page = s.tts_model_lang_page.saturating_sub(1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.tts_model_lang_page =
                            (s.tts_model_lang_page + 1).min(total_lang_pages - 1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().tts_model_lang_page = total_lang_pages - 1;
                        cx.notify();
                    }),
                )),
        )
}
