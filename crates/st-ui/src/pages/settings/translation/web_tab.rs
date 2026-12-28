use super::super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{TranslatorKind, languages_for_translator};
use st_translate::FREE_WEB_PROVIDERS;
use std::sync::Arc;

pub(super) struct WebTabCtx<'a> {
    pub web_page: usize,
    pub web_params: &'a st_core::WebTranslatorsParams,
    pub free_fallback_on: bool,
    pub active_tl_id: &'a str,
    pub lang_cache: &'a st_core::LanguageCache,
}

pub(super) fn render_web_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    ctx: WebTabCtx<'_>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let WebTabCtx {
        web_page,
        web_params,
        free_fallback_on,
        active_tl_id,
        lang_cache,
    } = ctx;
    div().flex().flex_col().gap(px(10.0))
        // ---- TAB 1: WEB TRANSLATORS (Clean Setting Cards + Real ComboBoxes + Paginated 39-Engine Table) ----
        .when(true, |d| {
            let web_per_page = 10usize;
            let mut providers: Vec<_> = FREE_WEB_PROVIDERS
                .iter()
                .map(|prov| {
                    let langs = languages_for_translator(
                        &TranslatorKind::WebFree {
                            provider: prov.id.into(),
                        },
                        lang_cache,
                    );
                    (prov, langs)
                })
                .collect();
            let web_sort = app.state.lock().table_sorts.get("translators").copied();
            if let Some((col, asc)) = web_sort {
                providers.sort_by(|(pa, la), (pb, lb)| {
                    let ord = match col {
                        0 => crate::columns::cmp_ci(pa.display_name, pb.display_name),
                        1 => crate::columns::cmp_ci(pa.region, pb.region),
                        2 => la.len().cmp(&lb.len()),
                        _ => std::cmp::Ordering::Equal,
                    };
                    crate::columns::apply_sort_dir(ord, asc)
                        .then_with(|| crate::columns::cmp_ci(pa.display_name, pb.display_name))
                });
            }
            let total_web = providers.len();
            let total_web_pages = total_web.div_ceil(web_per_page).max(1);
            let safe_wp = web_page.min(total_web_pages - 1);
            let w_start = safe_wp * web_per_page;
            let w_end = (w_start + web_per_page).min(total_web);

            let translators_cols=app.columns.table("translators",0,[(0.,155.),(90.,56.),(90.,70.),(140.,130.)]);
            let mut web_rows = div().flex().flex_col();
            for (prov, prov_langs) in &providers[w_start..w_end] {
                let pid = format!("web:{}", prov.id);
                let is_active = active_tl_id == pid;
                let lang_cnt = prov_langs.len();
                let concrete_cnt = prov_langs.iter().filter(|l| l.code != "auto").count();
                let is_multi_lang = concrete_cnt > 1;
                let pid_use = pid.clone();
                let pid_test = pid.clone();
                let disp = prov.display_name;
                let modal_title = disp.to_string();
                let modal_sub = format!("Built-in Web Translator · {}", prov.region);
                let modal_langs = prov_langs.clone();
                let lang_cell_id = format!("web-lang-{}", prov.id);
                let lang_dbg_id = lang_cell_id.clone();
                let lang_cell = div()
                    .id(SharedString::from(lang_cell_id))
                    .debug_selector(move || lang_dbg_id.clone())
                    .w(translators_cols.width(2))
                    .flex_shrink_0()
                    .text_color(if is_multi_lang { t.accent } else { t.text_muted })
                    .when(is_multi_lang, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.text_color(t.accent_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                crate::app_view::open_model_languages_modal(
                                    this,
                                    modal_title.clone(),
                                    modal_sub.clone(),
                                    modal_langs.clone(),
                                    cx,
                                );
                            }))
                    })
                    .child(format!("{lang_cnt} langs"));
                let lang_el = if is_multi_lang {
                    with_fluent_tooltip(
                        lang_cell,
                        t,
                        format!("Click to view all {concrete_cnt} supported languages"),
                        false,
                    )
                    .into_any_element()
                } else {
                    lang_cell.into_any_element()
                };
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
                        .child(lang_el)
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
                            .children(crate::columns::sortable_header(
                                &translators_cols,
                                "translators",
                                t,
                                web_sort,
                                [
                                    ("Engine", true),
                                    ("Region", true),
                                    ("Languages", true),
                                    ("Action", false),
                                ],
                                |s| s.web_tl_page = 0,
                                cx,
                            )),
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
}
