use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::{AppState, InfoSeverity};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{LanguageCache, LanguageEntry};
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LangPickerFilter {
    #[default]
    All,
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, Default)]
pub struct LangPickerState {
    pub open: bool,
    pub filter: LangPickerFilter,
    pub page: usize,
    pub custom_open: bool,
    pub show_all_chips: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangTarget {
    Model,
    Translator,
}

impl LangTarget {
    fn id(self) -> &'static str {
        match self {
            Self::Model => "ml",
            Self::Translator => "tl",
        }
    }
}

fn preset_list(
    preset_id: &str,
    cache: &LanguageCache,
) -> Option<(&'static str, Vec<LanguageEntry>)> {
    let pick_codes = |codes: &[&str]| -> Vec<LanguageEntry> {
        codes
            .iter()
            .map(|c| LanguageEntry {
                code: (*c).to_string(),
                name: cache.name_for(c),
            })
            .collect()
    };
    let out = match preset_id {
        "en_only" => ("English only", pick_codes(&["en"])),
        "cjk_en" => (
            "CJK + English",
            pick_codes(&["auto", "en", "zh", "zh-TW", "ja", "ko", "yue"]),
        ),
        "eu_core" => (
            "European Core",
            pick_codes(&[
                "auto", "en", "de", "fr", "es", "it", "pt", "nl", "pl", "ru", "uk",
            ]),
        ),
        "whisper_99" => ("Whisper (99 langs)", cache.for_provider("whisper").to_vec()),
        "whisper_v3" => {
            let mut list = cache.for_provider("whisper").to_vec();
            if !list.iter().any(|l| l.code.eq_ignore_ascii_case("yue")) {
                list.push(LanguageEntry {
                    code: "yue".into(),
                    name: "Cantonese".into(),
                });
            }
            ("Whisper Large-v3 (+Cantonese)", list)
        }
        "default_all" => ("Full Catalog (100+ langs)", st_core::builtin_languages()),
        "deepl" => ("DeepL (33 keys)", st_core::lang_cache::deepl_languages()),
        "papago" => ("Papago (15 keys)", st_core::lang_cache::papago_languages()),
        "baidu" => ("Baidu (28 keys)", st_core::lang_cache::baidu_languages()),
        "reverso" => (
            "Reverso (26 keys)",
            st_core::lang_cache::reverso_languages(),
        ),
        "libre" => (
            "LibreTranslate Default (43 keys)",
            st_core::lang_cache::libre_default_languages(),
        ),
        "nmt" => (
            "Offline NMT Default (38 keys)",
            st_core::lang_cache::nmt_default_languages(),
        ),
        _ => return None,
    };
    Some(out)
}

fn preset_options() -> Vec<DropdownOption> {
    [
        ("en_only", "English only", "en"),
        ("cjk_en", "CJK + English", "en, zh, zh-TW, ja, ko, yue"),
        ("eu_core", "European Core", "10 major European languages"),
        (
            "whisper_99",
            "Whisper (99 langs)",
            "Standard multilingual Whisper",
        ),
        ("whisper_v3", "Whisper Large-v3", "Adds Cantonese (yue)"),
        ("default_all", "Full Catalog", "All 100+ standard languages"),
        ("deepl", "DeepL Keys", "33 official target keys"),
        ("papago", "Papago Keys", "15 keys (zh-CN, zh-TW, …)"),
        ("baidu", "Baidu Keys", "28 keys (jp, kor, cht, …)"),
        ("reverso", "Reverso Keys", "26 keys"),
        ("libre", "LibreTranslate Default", "43 keys (includes zt)"),
        ("nmt", "Offline NMT Default", "38 keys"),
    ]
    .into_iter()
    .map(|(id, lbl, sub)| DropdownOption::with_sub(id, lbl, sub, false))
    .collect()
}

fn picker_mut(s: &mut AppState, target: LangTarget) -> &mut LangPickerState {
    match target {
        LangTarget::Model => &mut s.model_lang_picker,
        LangTarget::Translator => &mut s.tl_lang_picker,
    }
}

fn save_override_list(
    s: &mut AppState,
    target: LangTarget,
    key: &str,
    mut langs: Vec<LanguageEntry>,
) {
    // Keep Auto Detect pinned first if present; deduplicate by lowercase code.
    let mut seen = HashSet::new();
    let mut cleaned = Vec::with_capacity(langs.len());
    for entry in langs.drain(..) {
        let lower = entry.code.to_lowercase();
        if seen.insert(lower) {
            cleaned.push(entry);
        }
    }
    if let Some(pos) = cleaned
        .iter()
        .position(|e| e.code.eq_ignore_ascii_case("auto"))
    {
        let auto = cleaned.remove(pos);
        cleaned.insert(0, auto);
    }
    if cleaned.is_empty() {
        cleaned.push(LanguageEntry {
            code: "auto".into(),
            name: "Auto Detect".into(),
        });
    }
    match target {
        LangTarget::Model => {
            s.lang_cache
                .set_manual_model_languages(key.to_string(), cleaned);
            s.model_lang_page = 0;
            s.save_lang_cache();
            s.ensure_source_language();
        }
        LangTarget::Translator => {
            s.lang_cache.set_manual_provider(key.to_string(), cleaned);
            s.save_lang_cache();
        }
    }
}

/// Builds the merged catalog of selectable languages (builtin 100+ union any active/proprietary codes).
fn merged_catalog(effective: &[LanguageEntry]) -> Vec<LanguageEntry> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for entry in effective.iter().chain(st_core::builtin_languages().iter()) {
        let low = entry.code.to_lowercase();
        if seen.insert(low) {
            out.push(entry.clone());
        }
    }
    out.sort_by(|a, b| {
        let a_auto = a.code.eq_ignore_ascii_case("auto");
        let b_auto = b.code.eq_ignore_ascii_case("auto");
        match (a_auto, b_auto) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });
    out
}

/// Renders a zero-typing visual Fluent language list override editor (active chips with ×,
/// instant checkbox toggle grid, filter tabs, preset copy dropdown, and optional custom code input).
#[allow(clippy::too_many_arguments)]
pub fn render_visual_lang_picker(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    target: LangTarget,
    storage_key: String,
    effective: Vec<LanguageEntry>,
    is_manual: bool,
    search_input: Entity<FluentTextInput>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let prefix = target.id();
    let picker = {
        let s = app.state.lock();
        match target {
            LangTarget::Model => s.model_lang_picker.clone(),
            LangTarget::Translator => s.tl_lang_picker.clone(),
        }
    };
    let catalog = merged_catalog(&effective);
    let enabled_codes: HashSet<String> = effective.iter().map(|e| e.code.to_lowercase()).collect();
    let enabled_count = effective.len();
    let disabled_count = catalog.len().saturating_sub(enabled_count);

    // Selected language chips (capped at 16 by default unless expanded)
    let chip_limit = if picker.show_all_chips {
        effective.len()
    } else {
        16
    };
    let mut chips = div().flex().items_center().gap(px(5.0)).flex_wrap();
    for (idx, entry) in effective.iter().take(chip_limit).enumerate() {
        let code_rm = entry.code.clone();
        let key_rm = storage_key.clone();
        let eff_rm = effective.clone();
        chips = chips.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .pl(px(8.0))
                .pr(px(4.0))
                .py(px(2.0))
                .rounded(px(999.0))
                .bg(if t.is_dark {
                    rgba(0x22d3ee18)
                } else {
                    rgba(0x0078d414)
                })
                .border_1()
                .border_color(if t.is_dark {
                    rgba(0x22d3ee40)
                } else {
                    rgba(0x0078d440)
                })
                .text_size(px(11.0))
                .child(div().text_color(t.text_primary).child(entry.name.clone()))
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .child(entry.code.to_uppercase()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("{prefix}-chip-rm-{idx}")))
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded(px(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |d| d.bg(t.bg_control_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut next: Vec<LanguageEntry> = eff_rm
                                .iter()
                                .filter(|e| !e.code.eq_ignore_ascii_case(&code_rm))
                                .cloned()
                                .collect();
                            let mut s = this.state.lock();
                            if next.is_empty() {
                                next.push(LanguageEntry {
                                    code: "auto".into(),
                                    name: "Auto Detect".into(),
                                });
                            }
                            save_override_list(&mut s, target, &key_rm, next);
                            drop(s);
                            cx.notify();
                        }))
                        .child(fluent_icon("clear", 9.0, t.text_secondary)),
                ),
        );
    }
    if effective.len() > 16 {
        let hidden = effective.len() - 16;
        chips = chips.child(
            div()
                .id(SharedString::from(format!("{prefix}-chips-more")))
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(999.0))
                .bg(t.bg_control)
                .text_size(px(10.5))
                .text_color(t.accent)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    let p = picker_mut(&mut s, target);
                    p.show_all_chips = !p.show_all_chips;
                    drop(s);
                    cx.notify();
                }))
                .child(if picker.show_all_chips {
                    "Show fewer".into()
                } else {
                    format!("+{hidden} more")
                }),
        );
    }

    let query = search_input.read(cx).value().trim().to_lowercase();
    let filtered: Vec<&LanguageEntry> = catalog
        .iter()
        .filter(|e| {
            let is_on = enabled_codes.contains(&e.code.to_lowercase());
            let tab_ok = match picker.filter {
                LangPickerFilter::All => true,
                LangPickerFilter::Enabled => is_on,
                LangPickerFilter::Disabled => !is_on,
            };
            let q_ok = query.is_empty()
                || e.name.to_lowercase().contains(&query)
                || e.code.to_lowercase().contains(&query);
            tab_ok && q_ok
        })
        .collect();

    let per_page = 24usize;
    let total = filtered.len();
    let total_pages = total.div_ceil(per_page).max(1);
    let safe_page = picker.page.min(total_pages - 1);
    let start = safe_page * per_page;
    let end = (start + per_page).min(total);

    let mut grid = div().flex().flex_wrap().gap(px(6.0));
    for (idx, entry) in filtered[start..end].iter().enumerate() {
        let is_on = enabled_codes.contains(&entry.code.to_lowercase());
        let entry_cl = (*entry).clone();
        let key_tog = storage_key.clone();
        let eff_tog = effective.clone();
        let tile_code = entry.code.clone();
        grid = grid.child(
            div()
                .id(SharedString::from(format!("{prefix}-tile-{idx}")))
                .debug_selector(move || format!("{prefix}-tile-{tile_code}"))
                .w(px(192.0))
                .px(px(9.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .bg(if is_on {
                    if t.is_dark {
                        rgba(0x22d3ee14)
                    } else {
                        rgba(0x0078d412)
                    }
                } else {
                    t.bg_input
                })
                .border_1()
                .border_color(if is_on { t.accent } else { t.border_subtle })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .cursor_pointer()
                .hover(move |d| d.bg(t.bg_control_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut next = eff_tog.clone();
                    if is_on {
                        next.retain(|e| !e.code.eq_ignore_ascii_case(&entry_cl.code));
                    } else {
                        next.push(entry_cl.clone());
                    }
                    let mut s = this.state.lock();
                    save_override_list(&mut s, target, &key_tog, next);
                    drop(s);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w(px(0.0))
                        .flex_1()
                        .child(fluent_checkbox(t, is_on, ""))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if is_on {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_on {
                                    t.text_primary
                                } else {
                                    t.text_secondary
                                })
                                .truncate()
                                .child(entry.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(10.0))
                        .text_color(if is_on { t.accent } else { t.text_muted })
                        .child(entry.code.to_uppercase()),
                ),
        );
    }

    let filter_btn = |f: LangPickerFilter, lbl: String, cx: &mut Context<SpeechTranslateApp>| {
        fluent_btn(t, picker.filter == f)
            .id(SharedString::from(format!("{prefix}-flt-{f:?}")))
            .h(px(25.0))
            .px(px(9.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut s = this.state.lock();
                let p = picker_mut(&mut s, target);
                p.filter = f;
                p.page = 0;
                drop(s);
                cx.notify();
            }))
            .child(lbl)
    };

    let key_all = storage_key.clone();
    let key_clr = storage_key.clone();
    let key_reset = storage_key.clone();
    let key_preset = storage_key.clone();
    let key_custom = storage_key.clone();
    let catalog_all = catalog.clone();
    let eff_custom = effective.clone();

    div()
        .p(px(12.0))
        .rounded(px(7.0))
        .bg(if t.is_dark {
            rgba(0x00000024)
        } else {
            rgba(0x00000006)
        })
        .border_1()
        .border_color(if is_manual {
            t.accent.opacity(0.65)
        } else {
            t.border_subtle
        })
        .flex()
        .flex_col()
        .gap(px(10.0))
        // Row 1: active language chips
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "Enabled languages ({enabled_count}) — click × on any pill or toggle boxes below"
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child("Changes save automatically to languages.json"),
                        ),
                )
                .child(chips),
        )
        .child(fluent_divider(t))
        // Row 2: filter tabs + search + presets + bulk actions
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
                        .gap(px(4.0))
                        .flex_wrap()
                        .child(filter_btn(
                            LangPickerFilter::All,
                            format!("All ({})", catalog.len()),
                            cx,
                        ))
                        .child(filter_btn(
                            LangPickerFilter::Enabled,
                            format!("Enabled ({enabled_count})"),
                            cx,
                        ))
                        .child(filter_btn(
                            LangPickerFilter::Disabled,
                            format!("Not enabled ({disabled_count})"),
                            cx,
                        )),
                )
                .child(
                    div()
                        .w(px(210.0))
                        .flex_shrink_0()
                        .child(search_input.clone()),
                ),
        )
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
                        .gap(px(6.0))
                        .flex_wrap()
                        .child(
                            combo_trigger(t, "Copy preset…", false)
                                .id(SharedString::from(format!("{prefix}-preset-cb")))
                                .w(px(160.0))
                                .h(px(26.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let key_cb = key_preset.clone();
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
                                                searchable: true,
                                                options: preset_options(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    if let Some((name, list)) =
                                                        preset_list(&val, &s.lang_cache)
                                                    {
                                                        let cnt = list.len();
                                                        save_override_list(&mut s, target, &key_cb, list);
                                                        s.set_notice(
                                                            InfoSeverity::Success,
                                                            format!("Applied preset '{name}' ({cnt} languages)."),
                                                        );
                                                        s.notify_ui();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("{prefix}-enable-all")))
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    save_override_list(&mut s, target, &key_all, catalog_all.clone());
                                    drop(s);
                                    cx.notify();
                                }))
                                .child("Enable all"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("{prefix}-clear-auto")))
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    save_override_list(
                                        &mut s,
                                        target,
                                        &key_clr,
                                        vec![LanguageEntry {
                                            code: "auto".into(),
                                            name: "Auto Detect".into(),
                                        }],
                                    );
                                    drop(s);
                                    cx.notify();
                                }))
                                .child("Only Auto"),
                        )
                        .child(
                            fluent_btn(t, picker.custom_open)
                                .id(SharedString::from(format!("{prefix}-custom-toggle")))
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let p = picker_mut(&mut s, target);
                                    p.custom_open = !p.custom_open;
                                    drop(s);
                                    cx.notify();
                                }))
                                .child(fluent_icon("plus", 11.0, t.text_primary))
                                .child("Custom code"),
                        ),
                )
                .child(
                    guarded_btn(
                        t,
                        SharedString::from(format!("{prefix}-reset-auto")),
                        false,
                        ActionGuard::check(
                            is_manual,
                            "Remove manual override and restore automatic/default list",
                            "Already using automatic/default language list",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            match target {
                                LangTarget::Model => {
                                    s.lang_cache.clear_model_languages(&key_reset);
                                    s.save_lang_cache();
                                    s.model_lang_page = 0;
                                    s.ensure_source_language();
                                }
                                LangTarget::Translator => {
                                    s.lang_cache.clear_manual_provider(&key_reset);
                                    s.save_lang_cache();
                                }
                            }
                            s.set_notice(
                                InfoSeverity::Info,
                                "Reset language list back to automatic/default.",
                            );
                            drop(s);
                            cx.notify();
                        }),
                    )
                    .h(px(26.0))
                    .px(px(9.0))
                    .child("Reset to Auto"),
                ),
        )
        // Optional rare/proprietary key input (hidden by default!)
        .when(picker.custom_open, |d| {
            d.child(
                div()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .child("Provider key:"),
                    )
                    .child(div().w(px(130.0)).child(app.lang_custom_code_input.clone()))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .child("Label:"),
                    )
                    .child(div().w(px(190.0)).child(app.lang_custom_name_input.clone()))
                    .child(
                        fluent_btn(t, true)
                            .id(SharedString::from(format!("{prefix}-custom-add")))
                            .debug_selector(move || format!("{prefix}-custom-add"))
                            .h(px(26.0))
                            .px(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let raw_code = this
                                    .lang_custom_code_input
                                    .read(cx)
                                    .value()
                                    .trim()
                                    .to_string();
                                let raw_name = this
                                    .lang_custom_name_input
                                    .read(cx)
                                    .value()
                                    .trim()
                                    .to_string();
                                let expr = if raw_name.is_empty() {
                                    raw_code.clone()
                                } else {
                                    format!("{raw_code}={raw_name}")
                                };
                                let mut s = this.state.lock();
                                let parsed = st_core::parse_manual_language_list(&expr, &s.lang_cache);
                                if let Some(entry) = parsed.into_iter().next() {
                                    let mut next = eff_custom.clone();
                                    let lbl = entry.name.clone();
                                    let code_lbl = entry.code.clone();
                                    next.push(entry);
                                    save_override_list(&mut s, target, &key_custom, next);
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Added custom language '{lbl}' ({code_lbl})."),
                                    );
                                    drop(s);
                                    this.lang_custom_code_input
                                        .update(cx, |i, cx| i.set_value("", cx));
                                    this.lang_custom_name_input
                                        .update(cx, |i, cx| i.set_value("", cx));
                                } else {
                                    s.set_notice(
                                        InfoSeverity::Warning,
                                        "Enter a valid code (letters, digits, '-' or '_').",
                                    );
                                }
                                cx.notify();
                            }))
                            .child("Add"),
                    ),
            )
        })
        // Visual toggle grid
        .when(total == 0, |d| {
            d.child(
                div()
                    .py(px(14.0))
                    .text_xs()
                    .text_color(t.text_muted)
                    .child("No languages match your filter."),
            )
        })
        .when(total > 0, |d| d.child(grid))
        .when(total_pages > 1, |d| {
            d.child(fluent_pagination_bar(
                t,
                prefix,
                safe_page,
                per_page,
                total,
                cx.listener(move |this, _, _, cx| {
                    picker_mut(&mut this.state.lock(), target).page = 0;
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    let p = picker_mut(&mut s, target);
                    p.page = p.page.saturating_sub(1);
                    drop(s);
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    let p = picker_mut(&mut s, target);
                    p.page = (p.page + 1).min(total_pages - 1);
                    drop(s);
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    picker_mut(&mut this.state.lock(), target).page = total_pages - 1;
                    cx.notify();
                }),
            ))
        })
}
