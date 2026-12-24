use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::settings_search::Locate;
use crate::state::InfoSeverity;
use gpui::*;
use st_core::{HallucinationFilterPack, HallucinationMatchMode, HallucinationRule};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// HALLUCINATION FILTERS MANAGER (Real base_hallucination_filter.json + Custom Tags)
// ---------------------------------------------------------------------------
pub fn render_hallucination_filters_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (packs, sel_pack_id, lang_filter, asr_profiles, global_on, hal_page) = {
        let s = app.state.lock();
        (
            s.hallucination_packs.clone(),
            s.selected_hallucination_pack_id.clone(),
            s.hal_lang_filter.clone(),
            s.profiles.asr_profiles.clone(),
            s.config.enable_hallucination_filter,
            s.hal_page,
        )
    };

    let profiles_tab = app.state.lock().filter_profiles_tab;
    let header = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(setting_card(
            t,
            "shield",
            "Filters",
            "Suppress matching phrases in live and batch transcripts. Choose lists for each speech profile in Profiles.",
            div()
                .id("hal-global-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.enable_hallucination_filter = !s.config.enable_hallucination_filter;
                    s.save_all();
                    drop(s);
                    cx.notify();
                }))
                .child(fluent_switch(t, global_on)),
        ).locate(app,t,"filters"))
        .child(div().flex().gap(px(8.)).children([(false,"Filter lists"),(true,"Profiles")].into_iter().map(|(profiles,label)|{
            pivot_tab(t,label,profiles_tab==profiles).id(("filters-tab",profiles as usize))
                .on_click(cx.listener(move|a,_,_,cx|{
                    let cfg={let mut s=a.state.lock();s.filter_profiles_tab=profiles;s.config.animations.clone()};
                    a.animator.trigger_tab_switch(&cfg);
                    cx.notify();
                }))
        })));
    if profiles_tab {
        // Per-Model / Profile Multi-Filter Assignment Matrix
        let mut assign_rows = div().flex().flex_col().gap(px(8.0));
        for prof in &asr_profiles {
            let prof_id = prof.id.clone();
            let mut checks = div().flex().items_center().gap(px(10.0)).flex_wrap();
            for pk in &packs {
                let pk_id = pk.id.clone();
                let prof_id_c = prof_id.clone();
                let attached = prof.hallucination_pack_ids.iter().any(|x| x == &pk_id);
                checks = checks.child(
                    div()
                        .id(SharedString::from(format!("hal-map-{prof_id_c}-{pk_id}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(ap) = s
                                .profiles
                                .asr_profiles
                                .iter_mut()
                                .find(|p| p.id == prof_id_c)
                            {
                                if let Some(pos) =
                                    ap.hallucination_pack_ids.iter().position(|x| x == &pk_id)
                                {
                                    ap.hallucination_pack_ids.remove(pos);
                                } else {
                                    ap.hallucination_pack_ids.push(pk_id.clone());
                                }
                                s.save_all();
                            }
                            drop(s);
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, attached, pk.name.clone())),
                );
            }
            assign_rows = assign_rows.child(
                div()
                    .p(px(10.0))
                    .rounded(px(5.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child(prof.dropdown_label()),
                    )
                    .child(div().text_xs().text_color(t.text_secondary).child(format!(
                            "{}  ·  {} lists selected",
                            prof.model_id,
                            packs
                                .iter()
                                .filter(|p| prof.hallucination_pack_ids.contains(&p.id))
                                .count()
                        )))
                    .child(checks),
            );
        }

        return header.child(group_box(t).flex().flex_col().gap(px(10.))
            .child(section_label(t,"SPEECH PROFILES"))
            .child(div().text_xs().text_color(t.text_secondary).child(if global_on {
                "Select one or more lists per profile. Clear every check to leave a profile unfiltered."
            }else{"Filters are off. Your assignments will apply when you turn filters back on."}))
            .child(assign_rows));
    }
    let selected_pack = packs
        .iter()
        .find(|p| p.id == sel_pack_id)
        .cloned()
        .or_else(|| packs.first().cloned())
        .unwrap_or_else(HallucinationFilterPack::default_base_pack);

    let pack_name_empty = app.hal_pack_name_input.read(cx).value().trim().is_empty();
    let rule_pat_empty = app
        .hal_rule_pattern_input
        .read(cx)
        .value()
        .trim()
        .is_empty();
    let tag_empty = app.hal_tag_input.read(cx).value().trim().is_empty();
    let rule_search = app
        .hal_rule_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();

    let mut pack_tabs = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for p in &packs {
        let pid = p.id.clone();
        let active = pid == selected_pack.id;
        pack_tabs = pack_tabs.child(
            fluent_btn(t, active)
                .id(SharedString::from(format!("hal-pack-{pid}")))
                .h(px(28.0))
                .px(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.lock().selected_hallucination_pack_id = pid.clone();
                    cx.notify();
                }))
                .child(format!("{} ({})", p.name, p.rules.len())),
        );
    }

    let sel_pid = selected_pack.id.clone();
    let del_pack_guard = ActionGuard::check(
        !selected_pack.builtin && packs.len() > 1,
        "Delete this custom filter list",
        if selected_pack.builtin {
            "The built-in Whisper list can be edited or disabled."
        } else {
            "Cannot delete the last remaining filter list"
        },
    );

    // Customizable Tags bar
    let mut tags_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for (ti, tag) in selected_pack.tags.iter().enumerate() {
        let pid_t = sel_pid.clone();
        let tag_lbl = tag.clone();
        tags_row = tags_row.child(with_fluent_tooltip(
            div()
                .id(SharedString::from(format!("hal-rmtag-{ti}")))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    if let Some(pk) = s.hallucination_packs.iter_mut().find(|p| p.id == pid_t) {
                        pk.tags.retain(|x| x != &tag_lbl);
                    }
                    s.save_all();
                    cx.notify();
                }))
                .child(badge(rgba(0x22d3ee1f), t.accent, format!("#{tag} ×"))),
            t,
            "Click to remove tag",
            false,
        ));
    }

    // Searchable Language Filter ComboBox (replaces huge pill wall)
    let pack_langs = selected_pack.languages();
    let mut lang_opts = vec![DropdownOption::simple(
        "all",
        format!("All Languages ({})", selected_pack.rules.len()),
        lang_filter == "all",
    )];
    for l in &pack_langs {
        let cnt = selected_pack
            .rules
            .iter()
            .filter(|r| r.language.eq_ignore_ascii_case(l))
            .count();
        lang_opts.push(DropdownOption::with_sub(
            l.clone(),
            l.clone(),
            format!("{cnt}"),
            lang_filter.eq_ignore_ascii_case(l),
        ));
    }
    let lang_filter_lbl = if lang_filter == "all" {
        format!("All Languages ({})", selected_pack.rules.len())
    } else {
        lang_filter.clone()
    };

    // Filtered + Paginated Rules Table (25 per page)
    let matched_indices: Vec<usize> = selected_pack
        .rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| {
            let lang_ok = lang_filter == "all" || rule.language.eq_ignore_ascii_case(&lang_filter);
            let search_ok = rule_search.is_empty()
                || rule.pattern.to_lowercase().contains(&rule_search)
                || rule.language.to_lowercase().contains(&rule_search);
            lang_ok && search_ok
        })
        .map(|(idx, _)| idx)
        .collect();
    let hal_per_page = 25usize;
    let matched_total = matched_indices.len();
    let total_hal_pages = matched_total.div_ceil(hal_per_page).max(1);
    let safe_hal_page = hal_page.min(total_hal_pages - 1);
    let h_start = safe_hal_page * hal_per_page;
    let h_end = (h_start + hal_per_page).min(matched_total);

    let mut rule_rows = div().flex().flex_col();
    for &idx in &matched_indices[h_start..h_end] {
        let rule = &selected_pack.rules[idx];
        let pid_t = sel_pid.clone();
        let pid_m = sel_pid.clone();
        let pid_d = sel_pid.clone();
        rule_rows = rule_rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_xs()
                .child(
                    div()
                        .id(SharedString::from(format!("hal-ren-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(pk) =
                                s.hallucination_packs.iter_mut().find(|p| p.id == pid_t)
                            {
                                if let Some(r) = pk.rules.get_mut(idx) {
                                    r.enabled = !r.enabled;
                                }
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, rule.enabled, "")),
                )
                .child(badge(t.bg_control, t.text_secondary, rule.language.clone()))
                .child(
                    div()
                        .id(SharedString::from(format!("hal-rmode-{idx}")))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(pk) =
                                s.hallucination_packs.iter_mut().find(|p| p.id == pid_m)
                            {
                                if let Some(r) = pk.rules.get_mut(idx) {
                                    r.match_mode = r.match_mode.cycle();
                                }
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(badge(rgba(0x22d3ee1f), t.accent, rule.match_mode.label())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_color(if rule.enabled {
                            t.text_primary
                        } else {
                            t.text_muted
                        })
                        .child(rule.pattern.clone()),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("hal-rdel-{idx}")),
                        "trash",
                        false,
                        ActionGuard::ready("Remove this hallucination rule"),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(pk) =
                                s.hallucination_packs.iter_mut().find(|p| p.id == pid_d)
                            {
                                if idx < pk.rules.len() {
                                    pk.rules.remove(idx);
                                }
                            }
                            s.save_all();
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                ),
        );
    }
    if matched_total == 0 {
        rule_rows = rule_rows.child(
            div()
                .p(px(12.0))
                .text_xs()
                .text_color(t.text_muted)
                .child("No rules match the current language or search filter."),
        );
    }

    let sel_pid_add = sel_pid.clone();
    let sel_pid_del = sel_pid.clone();
    let sel_pid_exp = sel_pid.clone();
    let sel_pid_tag = sel_pid.clone();

    header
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
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Filter Lists"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    guarded_btn(
                                        t,
                                        "hal-import",
                                        false,
                                        ActionGuard::ready("Import a filter pack or base_hallucination_filter.json map"),
                                        cx.listener(|this, _, _, _| {
                                            let st = this.state.clone();
                                            std::thread::spawn(move || {
                                                if let Some(path) = rfd::FileDialog::new()
                                                    .set_title("Import Hallucination Filter (.json)")
                                                    .add_filter("JSON", &["json"])
                                                    .pick_file()
                                                {
                                                    match HallucinationFilterPack::import_from_file(&path) {
                                                        Ok(mut pk) => {
                                                            pk.builtin = false;
                                                            let mut s = st.lock();
                                                            let pid = pk.id.clone();
                                                            s.hallucination_packs.push(pk);
                                                            s.selected_hallucination_pack_id = pid;
                                                            s.save_all();
                                                            s.set_notice(InfoSeverity::Success, "Imported filter list.");
                                                            s.notify_ui();
                                                        }
                                                        Err(e) => {
                                                            let mut s = st.lock();
                                                            s.set_notice(
                                                                InfoSeverity::Error,
                                                                format!("Import error: {e}"),
                                                            );
                                                            s.notify_ui();
                                                        }
                                                    }
                                                }
                                            });
                                        }),
                                    )
                                    .h(px(26.0))
                                    .child("Import JSON"),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "hal-export",
                                        false,
                                        ActionGuard::ready("Export the selected filter list to {base_dir}/hallucinations/"),
                                        cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(pk) = s
                                                .hallucination_packs
                                                .iter()
                                                .find(|p| p.id == sel_pid_exp)
                                                .cloned()
                                            {
                                                let dst = s
                                                    .paths
                                                    .hallucinations_dir
                                                    .join(format!("{}.json", pk.id));
                                                match pk.export_to_file(&dst) {
                                                    Ok(_) => s.set_notice(
                                                        InfoSeverity::Success,
                                                        format!("Exported filter list to {}", dst.display()),
                                                    ),
                                                    Err(e) => s.set_notice(
                                                        InfoSeverity::Error,
                                                        format!("Export failed: {e}"),
                                                    ),
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .child("Export"),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "hal-del-pack",
                                        false,
                                        del_pack_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.hallucination_packs.retain(|p| p.id != sel_pid_del);
                                            for profile in &mut s.profiles.asr_profiles {
                                                profile.hallucination_pack_ids.retain(|id|id!=&sel_pid_del);
                                            }
                                            if let Some(first) = s.hallucination_packs.first() {
                                                s.selected_hallucination_pack_id = first.id.clone();
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .child("Delete"),
                                ),
                        ),
                )
                .child(pack_tabs)
                // Customizable Tags Editor
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(div().text_xs().text_color(t.text_secondary).child("Tags:"))
                        .child(tags_row)
                        .child(div().w(px(140.0)).child(app.hal_tag_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "hal-add-tag",
                                false,
                                ActionGuard::check(
                                    !tag_empty,
                                    "Attach a custom tag to this filter list",
                                    "Type a tag name first",
                                ),
                                cx.listener(move |this, _, _, cx| {
                                    let tg = this.hal_tag_input.read(cx).value().trim().to_string();
                                    if !tg.is_empty() {
                                        let mut s = this.state.lock();
                                        if let Some(pk) = s
                                            .hallucination_packs
                                            .iter_mut()
                                            .find(|p| p.id == sel_pid_tag)
                                        {
                                            if !pk.tags.contains(&tg) {
                                                pk.tags.push(tg);
                                            }
                                        }
                                        s.save_all();
                                        drop(s);
                                        this.hal_tag_input.update(cx, |i, cx| i.set_value("", cx));
                                        cx.notify();
                                    }
                                }),
                            )
                            .h(px(26.0))
                            .child("+ Tag"),
                        ),
                )
                // Create new custom list row
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.hal_pack_name_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "hal-new-pack",
                                true,
                                ActionGuard::check(
                                    !pack_name_empty,
                                    "Create a new custom hallucination filter list",
                                    "Enter a name for the new filter list first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let name = this.hal_pack_name_input.read(cx).value().trim().to_string();
                                    if name.is_empty() {
                                        return;
                                    }
                                    let id = format!(
                                        "filter-{}",
                                        name.to_lowercase().replace(' ', "-")
                                    );
                                    {
                                        let mut s = this.state.lock();
                                        s.hallucination_packs.push(HallucinationFilterPack {
                                            id: id.clone(),
                                            name,
                                            description: "Custom filter list".into(),
                                            tags: vec!["custom".into()],
                                            enabled: true,
                                            builtin: false,
                                            case_sensitive: false,
                                            similarity_threshold: 0.84,
                                            ignore_punctuations: "\"',.?!~-…♪♫[]()".into(),
                                            rules: Vec::new(),
                                        });
                                        s.selected_hallucination_pack_id = id;
                                        s.hal_lang_filter = "all".into();
                                        s.save_all();
                                    }
                                    this.hal_pack_name_input.update(cx, |i, cx| i.set_value("", cx));
                                    cx.notify();
                                }),
                            )
                            .h(px(28.0))
                            .child("+ New List"),
                        ),
                )
                // Search + Language Filter ComboBox
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.hal_rule_search_input.clone()))
                        .child(
                            combo_trigger(t, lang_filter_lbl, false)
                                .id("hal-lang-cb")
                                .w(px(220.0))
                                .h(px(30.0))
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
                                                    240.0,
                                                ),
                                                width: 240.0,
                                                max_height: 320.0,
                                                searchable: true,
                                                options: lang_opts.clone(),
                                                on_select: Arc::new(move |lang| {
                                                    let mut s = st_cb.lock();
                                                    s.hal_lang_filter = lang;
                                                    s.hal_page = 0;
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                // Paginated Rules Table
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
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "Rules in '{}' ({} total · {} languages)",
                                    selected_pack.name,
                                    selected_pack.rules.len(),
                                    pack_langs.len()
                                )),
                        )
                        .child(rule_rows)
                        .child(fluent_pagination_bar(
                            t,
                            "hal-rules",
                            safe_hal_page,
                            hal_per_page,
                            matched_total,
                            cx.listener(|this, _, _, cx| {
                                this.state.lock().hal_page = 0;
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.hal_page = s.hal_page.saturating_sub(1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.hal_page = (s.hal_page + 1).min(total_hal_pages - 1);
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                this.state.lock().hal_page = total_hal_pages - 1;
                                cx.notify();
                            }),
                        )),
                )
                // Add Rule Row
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(120.0)).child(app.hal_rule_lang_input.clone()))
                        .child(div().flex_1().child(app.hal_rule_pattern_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "hal-add-rule",
                                true,
                                ActionGuard::check(
                                    !rule_pat_empty,
                                    "Add rule to the selected filter list",
                                    "Type a phrase or regex pattern first",
                                ),
                                cx.listener(move |this, _, _, cx| {
                                    let lang = this.hal_rule_lang_input.read(cx).value().trim().to_string();
                                    let pat = this.hal_rule_pattern_input.read(cx).value().trim().to_string();
                                    if pat.is_empty() {
                                        return;
                                    }
                                    {
                                        let mut s = this.state.lock();
                                        if let Some(pk) = s
                                            .hallucination_packs
                                            .iter_mut()
                                            .find(|p| p.id == sel_pid_add)
                                        {
                                            let n = pk.rules.len() + 1;
                                            pk.rules.push(HallucinationRule {
                                                id: format!("r-{n}"),
                                                language: if lang.is_empty() { "*".into() } else { lang },
                                                pattern: pat,
                                                match_mode: HallucinationMatchMode::Fuzzy,
                                                enabled: true,
                                            });
                                        }
                                        s.save_all();
                                    }
                                    this.hal_rule_pattern_input.update(cx, |i, cx| i.set_value("", cx));
                                    cx.notify();
                                }),
                            )
                            .h(px(28.0))
                            .child("+ Add Rule"),
                        ),
                ),
        )
}
