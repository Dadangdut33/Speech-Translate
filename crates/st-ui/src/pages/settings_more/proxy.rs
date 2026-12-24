use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::settings_search::Locate;
use gpui::*;
use st_core::ProxyCollection;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 3. FULL-BLOWN PROXY SETTINGS PAGE (Screen Translate Image #4)
// ---------------------------------------------------------------------------
pub fn render_proxy_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (proxy, hf_mirror) = {
        let s = app.state.lock();
        (s.config.proxy.clone(), s.config.huggingface_mirror.clone())
    };
    let active_col = proxy
        .collections
        .iter()
        .find(|c| c.id == proxy.active_collection_id)
        .cloned()
        .unwrap_or_default();

    let col_opts: Vec<DropdownOption> = proxy
        .collections
        .iter()
        .map(|c| DropdownOption::simple(c.id.clone(), c.name.clone(), c.id == active_col.id))
        .collect();

    let route_label = |val: &str, cols: &[ProxyCollection]| -> String {
        match val {
            "use_tl_default" => "Use Translation Default".into(),
            "use_asr_default" => "Use ASR Default".into(),
            "direct" => "Direct (No Proxy)".into(),
            id => cols
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "Default".into()),
        }
    };

    let build_route_opts =
        |cur: &str, cols: &[ProxyCollection], default_id: &str| -> Vec<DropdownOption> {
            let mut opts = Vec::new();
            if default_id == "use_tl_default" {
                opts.push(DropdownOption::simple(
                    "use_tl_default",
                    "Use Translation Default",
                    cur == "use_tl_default",
                ));
            } else if default_id == "use_asr_default" {
                opts.push(DropdownOption::simple(
                    "use_asr_default",
                    "Use ASR Default",
                    cur == "use_asr_default",
                ));
            }
            opts.push(DropdownOption::simple(
                "direct",
                "Direct (No Proxy)",
                cur == "direct",
            ));
            for c in cols {
                opts.push(DropdownOption::simple(
                    c.id.clone(),
                    c.name.clone(),
                    cur == c.id,
                ));
            }
            opts
        };

    let routing_combo = |id: &'static str,
                         label: &str,
                         cur_val: &str,
                         default_id: &'static str,
                         setter: Arc<dyn Fn(&mut st_core::ProxySettings, String) + Send + Sync>,
                         cx: &mut Context<SpeechTranslateApp>| {
        let val_disp = route_label(cur_val, &proxy.collections);
        let opts = build_route_opts(cur_val, &proxy.collections, default_id);
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .w(px(210.0))
                    .text_xs()
                    .text_color(t.text_secondary)
                    .child(label.to_string()),
            )
            .child(
                combo_trigger(t, val_disp, false)
                    .id(id)
                    .w(px(240.0))
                    .h(px(28.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            let st = this.state.clone();
                            let st_cb = st.clone();
                            let set_fn = setter.clone();
                            DropdownPopupWindow::open(
                                st,
                                DropdownRequest {
                                    screen_origin: popup_anchor_below_click(
                                        win,
                                        ev.position,
                                        250.0,
                                    ),
                                    width: 250.0,
                                    max_height: 240.0,
                                    searchable: false,
                                    options: opts.clone(),
                                    on_select: Arc::new(move |chosen| {
                                        let mut s = st_cb.lock();
                                        set_fn(&mut s.config.proxy, chosen);
                                        s.save_all();
                                    }),
                                },
                                cx,
                            );
                        }),
                    ),
            )
    };

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Proxy"))
        .child(setting_card(
            t,
            "globe",
            "Enable proxy routing",
            "Route Translation, Cloud ASR, and model downloads through the configured proxy collections below.",
            div()
                .id("prx-enable-sw")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.proxy.enabled = !s.config.proxy.enabled;
                    s.config.translator.enable_proxy = s.config.proxy.enabled;
                    if let Some(u) = s.config.proxy.first_proxy_url(&s.config.proxy.active_collection_id) {
                        s.config.translator.http_proxy = u;
                    }
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, proxy.enabled)),
        ).locate(app,t,"enable-proxy-routing"))
        // Proxy Collections Card (Image #4)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div().locate(app,t,"proxy-collections")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Proxy Collections"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Create named proxy collections. Enter proxy URLs (comma or newline separated) and NO_PROXY hosts that connect directly."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("Active collection:"))
                        .child(
                            div()
                                .flex_1()
                                .child(
                                    combo_trigger(t, active_col.name.clone(), false)
                                        .id("prx-active-cb")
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
                                                            260.0,
                                                        ),
                                                        width: 260.0,
                                                        max_height: 220.0,
                                                        searchable: false,
                                                        options: col_opts.clone(),
                                                        on_select: Arc::new(move |cid| {
                                                            let mut s = st_cb.lock();
                                                            s.config.proxy.active_collection_id = cid;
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
                                .id("prx-add-col")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        let n = s.config.proxy.collections.len() + 1;
                                        let id = format!("proxy-{n}");
                                        s.config.proxy.collections.push(ProxyCollection {
                                            id: id.clone(),
                                            name: format!("Collection {n}"),
                                            ..Default::default()
                                        });
                                        s.config.proxy.active_collection_id = id;
                                        s.save_all();
                                    }
                                    this.load_active_proxy_collection_into_inputs(cx);
                                    cx.notify();
                                }))
                                .child("+ Add Collection"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "prx-del-col",
                                false,
                                ActionGuard::check(
                                    proxy.collections.len() > 1,
                                    "Delete the active proxy collection",
                                    "Cannot delete the last proxy collection",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        let aid = s.config.proxy.active_collection_id.clone();
                                        s.config.proxy.collections.retain(|c| c.id != aid);
                                        if let Some(first) = s.config.proxy.collections.first() {
                                            s.config.proxy.active_collection_id = first.id.clone();
                                        }
                                        s.save_all();
                                    }
                                    this.load_active_proxy_collection_into_inputs(cx);
                                    cx.notify();
                                }),
                            )
                            .child("Delete"),
                        ),
                )
                .child(prx_row(t, "Collection name:", app.proxy_col_name_input.clone()))
                .child(prx_row(t, "HTTP proxy:", app.proxy_http_input.clone()))
                .child(prx_row(t, "HTTPS proxy:", app.proxy_https_input.clone()))
                .child(prx_row(t, "NO_PROXY:", app.proxy_no_proxy_input.clone()))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .child(
                            fluent_btn(t, true)
                                .id("prx-save-col")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_active_proxy_collection_from_inputs(cx);
                                    cx.notify();
                                }))
                                .child("Save Collection"),
                        ),
                ),
        )
        // Translation Method Routing (Real ComboBoxes)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Translation Method Routing"))
                .child(routing_combo("prx-r-tldef", "Default for Translation:", &proxy.tl_default, "default", Arc::new(|p, v| p.tl_default = v), cx))
                .child(routing_combo("prx-r-tlweb", "Translators (Google, Bing, etc.):", &proxy.tl_web_translators, "use_tl_default", Arc::new(|p, v| p.tl_web_translators = v), cx))
                .child(routing_combo("prx-r-deepl", "DeepL (Official API):", &proxy.tl_deepl, "use_tl_default", Arc::new(|p, v| p.tl_deepl = v), cx))
                .child(routing_combo("prx-r-libre", "LibreTranslate:", &proxy.tl_libre, "use_tl_default", Arc::new(|p, v| p.tl_libre = v), cx))
                .child(routing_combo("prx-r-or", "OpenRouter:", &proxy.tl_openrouter, "use_tl_default", Arc::new(|p, v| p.tl_openrouter = v), cx))
                .child(routing_combo("prx-r-oai", "OpenAI-compatible:", &proxy.tl_openai_compat, "use_tl_default", Arc::new(|p, v| p.tl_openai_compat = v), cx)),
        )
        // ASR Method Routing (Real ComboBoxes)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("ASR & Downloads Method Routing"))
                .child(routing_combo("prx-r-asrdef", "Default for ASR:", &proxy.asr_default, "default", Arc::new(|p, v| p.asr_default = v), cx))
                .child(routing_combo("prx-r-asrcloud", "Cloud / OpenAI-Compatible ASR:", &proxy.asr_cloud, "use_asr_default", Arc::new(|p, v| p.asr_cloud = v), cx))
                .child(routing_combo("prx-r-asrdl", "Model & Runtime Downloads:", &proxy.asr_downloads, "use_asr_default", Arc::new(|p, v| p.asr_downloads = v), cx)),
        )
        // HF Mirror Card (Real ComboBox)
        .child(setting_card(
            t,
            "globe",
            "HuggingFace Download Mirror",
            format!("Current mirror: {hf_mirror}"),
            combo_trigger(
                t,
                if hf_mirror.contains("hf-mirror") {
                    "hf-mirror.com (China Mirror)"
                } else {
                    "huggingface.co (Official)"
                },
                false,
            )
            .id("prx-mirror-cb")
            .w(px(210.0))
            .h(px(28.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                    cx.stop_propagation();
                    let cur = this.state.lock().config.huggingface_mirror.clone();
                    let opts = vec![
                        DropdownOption::simple("https://huggingface.co", "huggingface.co (Official)", !cur.contains("hf-mirror")),
                        DropdownOption::simple("https://hf-mirror.com", "hf-mirror.com (China Mirror)", cur.contains("hf-mirror")),
                    ];
                    let st = this.state.clone();
                    let st_cb = st.clone();
                    DropdownPopupWindow::open(
                        st,
                        DropdownRequest {
                            screen_origin: popup_anchor_below_click(win, ev.position, 230.0),
                            width: 230.0,
                            max_height: 120.0,
                            searchable: false,
                            options: opts,
                            on_select: Arc::new(move |url| {
                                let mut s = st_cb.lock();
                                s.config.huggingface_mirror = url;
                                s.save_all();
                            }),
                        },
                        cx,
                    );
                }),
            ),
        ).locate(app,t,"huggingface-download-mirror"))
}

pub(super) fn prx_row(t: FluentTheme, label: &str, ctrl: impl IntoElement) -> Div {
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
        .child(div().flex_1().min_w(px(0.0)).child(ctrl))
}

// ---------------------------------------------------------------------------
// 4. PER-ENGINE TTS & SPEECH-TO-SPEECH SETTINGS
// Each tab renders strictly the real controls belonging to that engine!
