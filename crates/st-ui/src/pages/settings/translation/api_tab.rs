use super::super::super::settings_search::Locate;
use super::super::form_row;
use super::super::form_row_top;
use super::check_deepl_quota;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{TranslatorKind, TranslatorProfile, TranslatorTab};
use std::sync::Arc;

pub(super) struct ApiTabCtx<'a> {
    pub tab: TranslatorTab,
    pub selected_prof: &'a TranslatorProfile,
    pub tab_profiles: &'a [TranslatorProfile],
    pub tl_prof_opts: &'a [DropdownOption],
    pub sel_id_dup: &'a str,
    pub sel_id_del: &'a str,
    pub delete_name: &'a str,
    pub pool_mode: &'a str,
    pub auto_switch: bool,
    pub deepl_status: &'a str,
    pub deepl_frac: f32,
}

pub(super) fn render_api_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    ctx: ApiTabCtx<'_>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let ApiTabCtx {
        tab,
        selected_prof,
        tab_profiles,
        tl_prof_opts,
        sel_id_dup,
        sel_id_del,
        delete_name,
        pool_mode,
        auto_switch,
        deepl_status,
        deepl_frac,
    } = ctx;
    let sel_id_dup = sel_id_dup.to_string();
    let sel_id_del = sel_id_del.to_string();
    let delete_name = delete_name.to_string();
    let pool_mode = pool_mode.to_string();
    let deepl_status = deepl_status.to_string();
    let tl_prof_opts = tl_prof_opts.to_vec();
    div().flex().flex_col().gap(px(10.0))
        // ---- API PROVIDERS ONLY (LibreTranslate, OpenRouter, OpenAI-Compatible, DeepL) ----
        .when(true, |d| {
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
                                                    nmt: None,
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
}
