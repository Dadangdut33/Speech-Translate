use super::super::settings_search::Locate;
use super::super::settings_more;
use super::{form_row, form_row_top};
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{
    ComputeDevice, TranslatorKind, TranslatorProfile, TranslatorTab, languages_for_translator,
};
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
                                            .child("Attribution"),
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
                            .child("This Free web translation method are inspired from uliontse/translators."),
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
