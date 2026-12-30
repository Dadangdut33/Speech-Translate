use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::settings_search::Locate;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{AsrBackendTab, resolve_language_key};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 2. ASR <-> TRANSLATOR LANGUAGE KEY OVERRIDE PAGE (Screen Translate Image #3)
// ---------------------------------------------------------------------------
pub fn render_key_overrides_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        asr_tab,
        asr_model_id,
        asr_models_for_tab,
        asr_langs,
        tl_prov,
        show_incompat,
        overrides,
        prov_langs,
        tl_entries,
        ko_page,
    ) = {
        let mut s = app.state.lock();
        let tab = s.key_override_asr_tab;

        // Ensure provider defaults to a valid entry from translator_combobox_entries()
        let tl_entries = s.translator_combobox_entries();
        if !tl_entries
            .iter()
            .any(|(id, _)| id == &s.key_override_provider)
        {
            if let Some((first_id, _)) = tl_entries.first() {
                s.key_override_provider = first_id.clone();
            }
        }

        // Collect models belonging to the selected ASR engine tab
        let tab_models: Vec<(String, String, st_core::ModelSpec)> = s
            .registry
            .list(Some(st_core::ModelKind::Asr))
            .into_iter()
            .filter(|m| match tab {
                AsrBackendTab::WhisperCpp => m.spec.runtime == st_core::ModelRuntime::WhisperCpp,
                AsrBackendTab::Qwen | AsrBackendTab::Trit | AsrBackendTab::Kyutai => {
                    matches!(m.spec.runtime, st_core::ModelRuntime::RustAsr(engine)
                        if tab.engine().is_some_and(|e| e.family() == engine.family()))
                }
                AsrBackendTab::OnnxLocal => m.spec.runtime.is_onnx_asr(),
                AsrBackendTab::CloudOpenAi => !m.spec.runtime.is_local(),
            })
            .map(|m| (m.spec.id.clone(), m.spec.display_name.clone(), m.spec))
            .collect();

        if !tab_models
            .iter()
            .any(|(id, _, _)| id == &s.key_override_asr_model_id)
        {
            s.key_override_asr_model_id = tab_models
                .first()
                .map(|(id, _, _)| id.clone())
                .unwrap_or_default();
        }

        // Primary rows are the selected speech model's languages (mapping Model -> Translation Method).
        let asr_langs = if let Some((_, _, spec)) = tab_models
            .iter()
            .find(|(id, _, _)| id == &s.key_override_asr_model_id)
        {
            st_core::languages_for_asr_model(spec, &s.lang_cache)
        } else {
            let rt = match tab {
                AsrBackendTab::WhisperCpp => st_core::ModelRuntime::WhisperCpp,
                AsrBackendTab::Qwen | AsrBackendTab::Trit | AsrBackendTab::Kyutai => {
                    st_core::ModelRuntime::RustAsr(
                        tab.engine().unwrap_or(st_core::RustEngine::Qwen),
                    )
                }
                AsrBackendTab::OnnxLocal => st_core::ModelRuntime::OnnxParakeet,
                AsrBackendTab::CloudOpenAi => st_core::ModelRuntime::CloudOpenAi,
            };
            st_core::languages_for_asr_runtime(&rt, &s.lang_cache)
        };

        // Fetch the selected Translation Method's real language list for the override dropdown options.
        let prov_langs = s.languages_for_translator_id(&s.key_override_provider);

        (
            tab,
            s.key_override_asr_model_id.clone(),
            tab_models
                .into_iter()
                .map(|(id, name, _)| (id, name))
                .collect::<Vec<_>>(),
            asr_langs,
            s.key_override_provider.clone(),
            s.key_override_show_incompat,
            s.config.language_key_overrides.clone(),
            prov_langs,
            tl_entries,
            s.key_override_page,
        )
    };

    let search = app
        .key_override_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let prov_opts: Vec<DropdownOption> = tl_entries
        .iter()
        .map(|(id, lbl)| DropdownOption::simple(id.clone(), lbl.clone(), *id == tl_prov))
        .collect();
    let model_opts: Vec<DropdownOption> = asr_models_for_tab
        .iter()
        .map(|(id, lbl)| DropdownOption::simple(id.clone(), lbl.clone(), *id == asr_model_id))
        .collect();

    let prov_codes: std::collections::HashSet<String> =
        prov_langs.iter().map(|l| l.code.to_lowercase()).collect();

    let asr_key = asr_tab.short_tag();
    let resolve_for_translator = |code: &str, ov_val: &str| -> (String, bool, bool) {
        let trimmed = ov_val.trim();
        if !trimmed.is_empty() {
            let valid = trimmed.eq_ignore_ascii_case("auto")
                || prov_codes.contains(&trimmed.to_lowercase());
            return (trimmed.to_string(), valid, true);
        }
        let lower = code.to_lowercase();
        if lower == "auto" || prov_codes.contains(&lower) {
            (
                resolve_language_key(&overrides, asr_key, &tl_prov, code),
                true,
                false,
            )
        } else {
            let base = lower.split(['-', '_']).next().unwrap_or(&lower);
            if let Some(near) = prov_langs
                .iter()
                .find(|p| p.code.to_lowercase().split(['-', '_']).next() == Some(base))
            {
                (format!("Unmapped (try {})", near.code), false, false)
            } else {
                ("[Incompatible]".into(), false, false)
            }
        }
    };

    let mut filtered: Vec<_> = asr_langs
        .iter()
        .filter(|entry| {
            let ov_map_key = format!("{asr_key}:{tl_prov}:{}", entry.code.to_lowercase());
            let ov_val = overrides.get(&ov_map_key).map(String::as_str).unwrap_or("");
            let (resolved, compatible, _) = resolve_for_translator(&entry.code, ov_val);
            let compat_ok = show_incompat || compatible;
            let search_ok = search.is_empty()
                || entry.code.to_lowercase().contains(&search)
                || entry.name.to_lowercase().contains(&search)
                || ov_val.to_lowercase().contains(&search)
                || resolved.to_lowercase().contains(&search);
            compat_ok && search_ok
        })
        .collect();
    let overrides_sort = app.state.lock().table_sorts.get("overrides").copied();
    if let Some((col, asc)) = overrides_sort {
        filtered.sort_by(|a, b| {
            let ov_a = overrides
                .get(&format!("{asr_key}:{tl_prov}:{}", a.code.to_lowercase()))
                .map(String::as_str)
                .unwrap_or("");
            let ov_b = overrides
                .get(&format!("{asr_key}:{tl_prov}:{}", b.code.to_lowercase()))
                .map(String::as_str)
                .unwrap_or("");
            let ord = match col {
                0 => crate::columns::cmp_ci(&a.code, &b.code),
                1 => crate::columns::cmp_ci(&a.name, &b.name),
                2 => ov_a
                    .trim()
                    .is_empty()
                    .cmp(&ov_b.trim().is_empty())
                    .then_with(|| crate::columns::cmp_ci(ov_a, ov_b)),
                3 => {
                    let (ra, _, _) = resolve_for_translator(&a.code, ov_a);
                    let (rb, _, _) = resolve_for_translator(&b.code, ov_b);
                    crate::columns::cmp_ci(&ra, &rb)
                }
                _ => std::cmp::Ordering::Equal,
            };
            crate::columns::apply_sort_dir(ord, asc)
                .then_with(|| crate::columns::cmp_ci(&a.name, &b.name))
        });
    }
    let per_page = 20usize;
    let total_ko = filtered.len();
    let total_ko_pages = total_ko.div_ceil(per_page).max(1);
    let safe_ko_page = ko_page.min(total_ko_pages - 1);
    let ko_start = safe_ko_page * per_page;
    let ko_end = (ko_start + per_page).min(total_ko);

    let prov_label = tl_entries
        .iter()
        .find(|(id, _)| id == &tl_prov)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| tl_prov.clone());
    let model_label = asr_models_for_tab
        .iter()
        .find(|(id, _)| id == &asr_model_id)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| asr_tab.label().to_string());

    let overrides_cols = app.columns.table(
        "overrides",
        1,
        [(84., 60.), (0., 130.), (230., 160.), (156., 100.)],
    );
    let mut rows = div().flex().flex_col();
    for entry in &filtered[ko_start..ko_end] {
        let ov_map_key = format!("{asr_key}:{tl_prov}:{}", entry.code.to_lowercase());
        let ov_val = overrides.get(&ov_map_key).cloned().unwrap_or_default();
        let has_override = !ov_val.trim().is_empty();
        let (resolved, compatible, is_overridden) = resolve_for_translator(&entry.code, &ov_val);

        let ov_trigger_label = if has_override {
            if let Some(pl) = prov_langs
                .iter()
                .find(|p| p.code.eq_ignore_ascii_case(ov_val.trim()))
            {
                format!("{} — {}", pl.code, pl.name)
            } else {
                ov_val.trim().to_string()
            }
        } else {
            format!("Default ({})", entry.code.to_lowercase())
        };

        let row_opts: Vec<DropdownOption> = {
            let mut opts = Vec::with_capacity(prov_langs.len() + 1);
            opts.push(DropdownOption::with_sub(
                "__clear__",
                format!("Default ({})", entry.code.to_lowercase()),
                "Send the model language code as-is",
                !has_override,
            ));
            for pl in &prov_langs {
                let is_exact = pl.code.eq_ignore_ascii_case(&entry.code);
                let is_sel = has_override && pl.code.eq_ignore_ascii_case(ov_val.trim());
                opts.push(DropdownOption::with_sub(
                    pl.code.clone(),
                    format!("{} — {}", pl.code, pl.name),
                    if is_exact {
                        "Exact match"
                    } else {
                        "Translation method key"
                    },
                    is_sel,
                ));
            }
            opts
        };

        let map_key_sel = ov_map_key.clone();
        let map_key_clr = ov_map_key.clone();
        let row_id = format!("ko-row-{}", entry.code);
        let dd_id = format!("ko-ov-cb-{}", entry.code);
        let clr_id = format!("ko-ov-clr-{}", entry.code);
        let dd_debug = format!("ko-ov-{}", entry.code);

        rows = rows.child(
            div()
                .id(SharedString::from(row_id))
                .px(px(10.0))
                .py(px(5.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .bg(if is_overridden {
                    if t.is_dark {
                        rgba(0x22c55e0d)
                    } else {
                        rgba(0x15803d0d)
                    }
                } else {
                    t.bg_input
                })
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .child(
                    div()
                        .w(overrides_cols.width(0))
                        .flex_shrink_0()
                        .text_color(t.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .child(entry.code.clone()),
                )
                .child(
                    overrides_cols
                        .cell(1)
                        .text_color(t.text_primary)
                        .child(entry.name.clone()),
                )
                .child(
                    div()
                        .w(overrides_cols.width(2))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div().flex_1().min_w(px(0.0)).child(
                                combo_trigger(t, ov_trigger_label, false)
                                    .id(SharedString::from(dd_id))
                                    .debug_selector(move || dd_debug.clone())
                                    .w_full()
                                    .h(px(26.0))
                                    .when(has_override, |el| el.border_color(t.success))
                                    .when(!has_override && !compatible, |el| {
                                        el.border_color(t.warning)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                            cx.stop_propagation();
                                            let st = this.state.clone();
                                            let st_cb = st.clone();
                                            let k_cb = map_key_sel.clone();
                                            DropdownPopupWindow::open(
                                                st,
                                                DropdownRequest {
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        300.0,
                                                    ),
                                                    width: 300.0,
                                                    max_height: 320.0,
                                                    searchable: true,
                                                    options: row_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        if val == "__clear__"
                                                            || val.trim().is_empty()
                                                        {
                                                            s.config
                                                                .language_key_overrides
                                                                .remove(&k_cb);
                                                        } else {
                                                            s.config
                                                                .language_key_overrides
                                                                .insert(k_cb.clone(), val);
                                                        }
                                                        s.save_all();
                                                        s.notify_ui();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            ),
                        )
                        .when(has_override, |el| {
                            el.child(
                                guarded_icon_btn(
                                    t,
                                    SharedString::from(clr_id),
                                    "clear",
                                    false,
                                    ActionGuard::ready("Reset back to default model key"),
                                    cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.language_key_overrides.remove(&map_key_clr);
                                        s.save_all();
                                        cx.notify();
                                    }),
                                )
                                .w(px(24.0))
                                .h(px(24.0)),
                            )
                        }),
                )
                .child(
                    div()
                        .w(overrides_cols.width(3))
                        .flex_shrink_0()
                        .text_size(px(11.0))
                        .text_color(if is_overridden && compatible {
                            t.success
                        } else if compatible {
                            t.accent
                        } else {
                            t.warning
                        })
                        .truncate()
                        .child(resolved),
                ),
        );
    }

    let asr_tab_btn = |target: AsrBackendTab, cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, target.short_tag(), asr_tab == target)
            .id(SharedString::from(format!("ko-tab-{target:?}")))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut s = this.state.lock();
                s.key_override_asr_tab = target;
                s.key_override_asr_model_id.clear();
                s.key_override_page = 0;
                cx.notify();
            }))
    };

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex().flex_wrap()
                .border_b_1()
                .border_color(t.border_subtle)
                .child(asr_tab_btn(AsrBackendTab::WhisperCpp, cx))
                .child(asr_tab_btn(AsrBackendTab::OnnxLocal, cx))
                .children(AsrBackendTab::SPEECH_ENGINES.map(|tab| asr_tab_btn(tab, cx)))
                .child(asr_tab_btn(AsrBackendTab::CloudOpenAi, cx)),
        )
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div().locate(app,t,"language-keys")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Speech Model -> Translation Method Key Overrides"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Each row is a language produced by the selected speech model. Choose a dropdown override to map that model key to the exact key expected by the selected translation method."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(135.0)).text_xs().text_color(t.text_secondary).child("Speech model:"))
                        .child(
                            div()
                                .w(px(300.0))
                                .child(
                                    combo_trigger(t, model_label, false)
                                        .id("ko-model-cb")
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
                                                        max_height: 300.0,
                                                        searchable: true,
                                                        options: model_opts.clone(),
                                                        on_select: Arc::new(move |mid| {
                                                            let mut s = st_cb.lock();
                                                            s.key_override_asr_model_id = mid;
                                                            s.key_override_page = 0;
                                                            s.notify_ui();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(135.0)).text_xs().text_color(t.text_secondary).child("Translation method:"))
                        .child(
                            div()
                                .w(px(300.0))
                                .child(
                                    combo_trigger(t, prov_label.clone(), false)
                                        .id("ko-prov-cb")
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
                                                        max_height: 340.0,
                                                        searchable: true,
                                                        options: prov_opts.clone(),
                                                        on_select: Arc::new(move |pid| {
                                                            let mut s = st_cb.lock();
                                                            s.key_override_provider = pid;
                                                            s.key_override_page = 0;
                                                            s.notify_ui();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(135.0)).text_xs().text_color(t.text_secondary).child("Search:"))
                        .child(div().flex_1().child(app.key_override_search_input.clone())),
                )
                .child(
                    div()
                        .id("ko-show-incompat")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.key_override_show_incompat = !s.key_override_show_incompat;
                            s.key_override_page = 0;
                            cx.notify();
                        }))
                        .child(fluent_checkbox(
                            t,
                            show_incompat,
                            "Show unmapped/incompatible languages (no exact key match in selected translation method)",
                        )),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!(
                            "Showing {total_ko} of {} model languages mapped to '{prov_label}' ({} keys available).",
                            asr_langs.len(),
                            prov_langs.len()
                        )),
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
                                .py(px(6.0))
                                .bg(t.bg_control)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .gap(px(10.0))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .children({
                                    let ov_hdr = format!("Override -> {prov_label}");
                                    crate::columns::sortable_header(
                                        &overrides_cols,
                                        "overrides",
                                        t,
                                        overrides_sort,
                                        [
                                            ("Model Key", true),
                                            ("Language", true),
                                            (ov_hdr.as_str(), true),
                                            ("Effective Key", true),
                                        ],
                                        |s| s.key_override_page = 0,
                                        cx,
                                    )
                                }),
                        )
                        .child(rows)
                        .child(fluent_pagination_bar(
                            t,
                            "ko",
                            safe_ko_page,
                            per_page,
                            total_ko,
                            cx.listener(|this, _, _, cx| {
                                this.state.lock().key_override_page = 0;
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.key_override_page = s.key_override_page.saturating_sub(1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.key_override_page =
                                    (s.key_override_page + 1).min(total_ko_pages - 1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                this.state.lock().key_override_page = total_ko_pages - 1;
                                cx.notify();
                            }),
                        )),
                ),
        )
}
