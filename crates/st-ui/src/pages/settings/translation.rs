mod api_tab;
mod argos_tab;
mod local_table;
mod nmt_tab;
mod web_tab;

use api_tab::render_api_tab;
use nmt_tab::render_nmt_tab;
use web_tab::render_web_tab;

use super::super::settings_more;
use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{TranslatorProfile, TranslatorTab};
use st_translate::FREE_WEB_PROVIDERS;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// TRANSLATION (Images #8, #9, #10): Horizontal Tabs + Per-Provider Profiles
// (DeepL multi-account + quota bar, OpenRouter/OpenAI prompt templates, Web, Libre, NMT)
// ---------------------------------------------------------------------------
pub(super) fn render_translation(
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
                            TranslatorTab::Argos => "Local Argos Translate. Install a runtime and directional language packs for offline use without a LibreTranslate server.",
                            TranslatorTab::LibreTranslate => "Self-hosted or public LibreTranslate REST endpoint.",
                            TranslatorTab::OfflineOnnxNmt => "Install ONNX Runtime, choose model weights and configure a profile for live or batch translation.",
                            TranslatorTab::WebTranslators => "Built-in web translators (39 engines) available directly in the main Translator dropdown. Configure shared request behavior below.",
                        }),
                ),
        )
        .when(tab == TranslatorTab::OfflineOnnxNmt, |d| {
            d.child(render_nmt_tab(app, t, &selected_prof, &tab_profiles, cx))
        })
        .when(tab == TranslatorTab::Argos, |d| d.child(argos_tab::render(app,t,cx)))
        // Translator Language List & Manual Override Card (synced to active Translation tab!)
        .child({
            let (tab_targets, target_id, target_label, cache_key, eff_count, is_manual_tl, is_dynamic_tl, refreshing_tl) = {
                let mut s = app.state.lock();
                let targets = tl_lang_targets_for_tab(&s, tab);
                if !targets.iter().any(|(id, _, _)| id == &s.tl_lang_override_target) {
                    if let Some((first_id, _, _)) = targets.first() {
                        s.tl_lang_override_target = first_id.clone();
                    }
                }
                let (tid, tlbl, ckey) = targets
                    .iter()
                    .find(|(id, _, _)| id == &s.tl_lang_override_target)
                    .cloned()
                    .or_else(|| targets.first().cloned())
                    .unwrap_or_else(|| ("web:google".into(), "Google (Web)".into(), "web:google".into()));
                let manual = s.lang_cache.has_manual_provider(&ckey);
                let dynamic = st_core::translator_has_dynamic_source(&ckey);
                let langs = if let Some(list) = s.lang_cache.manual_providers.get(&ckey)
                    && !list.is_empty()
                {
                    list.clone()
                } else {
                    s.lang_cache.for_provider(&ckey).to_vec()
                };
                let count = langs.iter().filter(|l| l.code != "auto").count();
                (targets, tid, tlbl, ckey, count, manual, dynamic, s.language_refresh)
            };
            let tl_dd_opts: Vec<DropdownOption> = tab_targets
                .iter()
                .map(|(id, lbl, _)| DropdownOption::simple(id.clone(), lbl.clone(), id == &target_id))
                .collect();
            let has_multiple = tab_targets.len() > 1;
            let modal_key = cache_key.clone();
            let modal_lbl = target_label.clone();

            group_box(t)
                .locate(app, t, "translator-language-list")
                .debug_selector(|| "tl-lang-override-card".into())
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
                                .flex_wrap()
                                .child(fluent_icon("globe", 14.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("Languages · {target_label}")),
                                )
                                .child(badge(
                                    if is_manual_tl {
                                        rgba(0xf59e0b22)
                                    } else {
                                        t.bg_control
                                    },
                                    if is_manual_tl {
                                        t.warning
                                    } else {
                                        t.text_secondary
                                    },
                                    if is_manual_tl {
                                        "Manual override"
                                    } else {
                                        "Default list"
                                    },
                                ))
                                .child(badge(
                                    t.bg_control,
                                    t.text_secondary,
                                    format!("{eff_count} languages"),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_wrap()
                                .when(is_dynamic_tl, |row| {
                                    row.child(
                                        guarded_btn(
                                            t,
                                            "tl-lang-refresh-ov",
                                            false,
                                            ActionGuard::check(
                                                !refreshing_tl,
                                                "Fetch the latest language list for this translator",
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
                                    )
                                })
                                .child({
                                    let target_obj =
                                        crate::pages::lang_override_ui::LangTarget::Translator {
                                            cache_key: modal_key,
                                            label: modal_lbl,
                                        };
                                    let is_open = {
                                        let s = app.state.lock();
                                        s.lang_picker_win.is_some()
                                            && s.lang_picker_target.as_ref() == Some(&target_obj)
                                    };
                                    fluent_btn(t, is_open)
                                        .id("tl-lang-edit-btn")
                                        .debug_selector(|| "tl-lang-edit-btn".into())
                                        .h(px(26.0))
                                        .px(px(10.0))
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
                                            if is_open {
                                                t.accent_text
                                            } else {
                                                t.text_primary
                                            },
                                        ))
                                        .child("Customize languages")
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .when(has_multiple, |row| {
                            row.child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child(if tab == TranslatorTab::WebTranslators {
                                        "Web engine:"
                                    } else {
                                        "Profile:"
                                    }),
                            )
                            .child(
                                combo_trigger(t, target_label.clone(), false)
                                    .id("tl-lang-ov-cb")
                                    .debug_selector(|| "tl-lang-ov-cb".into())
                                    .w(px(240.0))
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
                                                        260.0,
                                                    ),
                                                    width: 260.0,
                                                    max_height: 320.0,
                                                    searchable: opts.len() > 6,
                                                    options: opts,
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.tl_lang_override_target = val;
                                                        s.notify_ui();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(if is_manual_tl {
                                    "Custom override saved in languages.json. Click Customize languages to edit or reset."
                                } else {
                                    "Click Customize languages to change which languages appear for this translator."
                                }),
                        ),
                )
        })
        .when(tab == TranslatorTab::WebTranslators, |d| {
            d.child(render_web_tab(
                app,
                t,
                web_tab::WebTabCtx {
                    web_page,
                    web_params: &web_params,
                    free_fallback_on,
                    active_tl_id: &active_tl_id,
                    lang_cache: &lang_cache,
                },
                cx,
            ))
        })
        .when(
            !matches!(tab, TranslatorTab::WebTranslators | TranslatorTab::OfflineOnnxNmt | TranslatorTab::Argos),
            |d| {
                d.child(render_api_tab(
                    app,
                    t,
                    api_tab::ApiTabCtx {
                        tab,
                        selected_prof: &selected_prof,
                        tab_profiles: &tab_profiles,
                        tl_prof_opts: &tl_prof_opts,
                        sel_id_dup: &sel_id_dup,
                        sel_id_del: &sel_id_del,
                        delete_name: &delete_name,
                        pool_mode: &pool_mode,
                        auto_switch,
                        deepl_status: &deepl_status,
                        deepl_frac,
                    },
                    cx,
                ))
            },
        )
        // Interactive Translator Tester
        .child(settings_more::render_translator_tester_card(app, t, cx))
}

pub(super) fn header(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let tab = app.state.lock().settings_tl_tab;
    div()
        .debug_selector(|| "translation-frozen-header".into())
        .w_full()
        .min_w(px(0.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(6.))
        .pt(px(12.))
        .pl(px(16.))
        .pr(px(22.))
        // Horizontal Translation Provider Tabs
        .child(
            div()
                .flex()
                .flex_wrap()
                .border_b_1()
                .border_color(t.border_subtle)
                .child(tl_tab_btn(t, tab, TranslatorTab::WebTranslators, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::OfflineOnnxNmt, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::Argos, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::LibreTranslate, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::OpenRouter, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::OpenAiCompatible, cx))
                .child(tl_tab_btn(t, tab, TranslatorTab::DeepL, cx)),
        )
        .when(tab == TranslatorTab::OfflineOnnxNmt, |d| {
            d.child(nmt_tab::steps(app, t))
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
        .debug_selector(move || format!("tltab-{target:?}"))
        .on_click(cx.listener(move |this, _, _, cx| {
            switch_translation_tab(this, target, cx);
        }))
}

fn tl_lang_targets_for_tab(
    s: &crate::state::AppState,
    tab: TranslatorTab,
) -> Vec<(String, String, String)> {
    match tab {
        TranslatorTab::WebTranslators => FREE_WEB_PROVIDERS
            .iter()
            .map(|p| {
                let id = format!("web:{}", p.id);
                (id.clone(), format!("{} (Web)", p.display_name), id)
            })
            .collect(),
        TranslatorTab::Argos => vec![(
            "argos-local".into(),
            "Argos Translate".into(),
            "argos".into(),
        )],
        TranslatorTab::OfflineOnnxNmt => {
            vec![("nmt".into(), "Offline ONNX NMT".into(), "nmt".into())]
        }
        TranslatorTab::LibreTranslate => {
            let profs: Vec<_> = s
                .profiles
                .translator_profiles
                .iter()
                .filter(|p| p.tab == tab)
                .map(|p| (p.id.clone(), p.dropdown_label(), "libre".into()))
                .collect();
            if profs.is_empty() {
                vec![("libre".into(), "LibreTranslate".into(), "libre".into())]
            } else {
                profs
            }
        }
        TranslatorTab::OpenRouter | TranslatorTab::OpenAiCompatible => {
            let profs: Vec<_> = s
                .profiles
                .translator_profiles
                .iter()
                .filter(|p| p.tab == tab)
                .map(|p| (p.id.clone(), p.dropdown_label(), "llm".into()))
                .collect();
            if profs.is_empty() {
                vec![("llm".into(), tab.label().into(), "llm".into())]
            } else {
                profs
            }
        }
        TranslatorTab::DeepL => {
            let profs: Vec<_> = s
                .profiles
                .translator_profiles
                .iter()
                .filter(|p| p.tab == tab)
                .map(|p| (p.id.clone(), p.dropdown_label(), "deepl".into()))
                .collect();
            if profs.is_empty() {
                vec![("deepl".into(), "DeepL API".into(), "deepl".into())]
            } else {
                profs
            }
        }
    }
}

pub(in crate::pages) fn switch_translation_tab(
    this: &mut SpeechTranslateApp,
    target: TranslatorTab,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let anim_cfg = {
        let mut s = this.state.lock();
        s.settings_tl_tab = target;
        this.last_api_profile.clear();
        this.last_nmt_profile.clear();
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
        if target == TranslatorTab::OfflineOnnxNmt {
            s.nmt_files = None;
            let id = s.profiles.active_translator_profile_id.clone();
            if s.profiles
                .translator_profiles
                .iter()
                .any(|p| p.id == id && p.tab == target)
            {
                s.settings_selected_tl_profile_id = id;
            }
            nmt_tab::sync_tester(&mut s, false);
        } else if target == TranslatorTab::Argos {
            let pack = s
                .argos_catalog
                .packs
                .iter()
                .find(|p| !p.incompatible && p.id() == s.argos_pair)
                .cloned();
            select_local(
                &mut s,
                target,
                pack.as_ref()
                    .map(|p| (p.from_code.as_str(), p.to_code.as_str())),
                false,
            );
        }
        // Keep the Translator Language List card synced with the active tab.
        let targets = tl_lang_targets_for_tab(&s, target);
        if target == TranslatorTab::WebTranslators
            && s.profiles.active_translator_profile_id.starts_with("web:")
        {
            s.tl_lang_override_target = s.profiles.active_translator_profile_id.clone();
        } else if let Some((first_id, _, _)) = targets.first() {
            s.tl_lang_override_target = first_id.clone();
        }
        s.config.animations.clone()
    };
    this.settings_scroll_handle
        .set_offset(point(px(0.), px(0.)));
    this.animator.trigger_tab_switch(&anim_cfg);
    this.load_selected_settings_profiles_into_inputs(cx);
    cx.notify();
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

fn select_local(
    s: &mut crate::state::AppState,
    tab: TranslatorTab,
    pair: Option<(&str, &str)>,
    activate: bool,
) {
    if let Some(p) = s
        .profiles
        .translator_profiles
        .iter()
        .filter(|p| p.tab == tab)
        .max_by_key(|p| p.id == s.settings_selected_tl_profile_id)
    {
        s.tl_test_engine = p.id.clone();
        if activate {
            s.profiles.active_translator_profile_id = p.id.clone();
        }
    }
    if let Some((from, to)) = pair {
        s.tl_test_from = from.to_string();
        s.tl_test_to = to.to_string();
        s.pending_tl_test_sample_sync = Some(settings_more::translator_test_sample(from).into());
        if activate {
            s.config.target_language = to.to_string();
            s.config.source_language = from.to_string();
            s.ensure_source_language();
        }
    }
    s.tl_test_output.clear();
    s.tl_test_latency_ms = None;
    if activate {
        s.mark_save_dirty();
    }
    s.notify_ui();
}
