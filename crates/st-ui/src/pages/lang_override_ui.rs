use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::{AppState, InfoSeverity};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LangTarget {
    Model { model_id: String, label: String },
    Translator { cache_key: String, label: String },
}

impl LangTarget {
    fn prefix(&self) -> &'static str {
        match self {
            Self::Model { .. } => "ml",
            Self::Translator { .. } => "tl",
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::Model { label, .. } | Self::Translator { label, .. } => label,
        }
    }

    fn storage_key(&self) -> &str {
        match self {
            Self::Model { model_id, .. } => model_id,
            Self::Translator { cache_key, .. } => cache_key,
        }
    }

    fn load_effective(&self, s: &AppState) -> (Vec<LanguageEntry>, bool) {
        match self {
            Self::Model { model_id, .. } => {
                let manual = s.lang_cache.has_manual_model_languages(model_id);
                let langs = if let Some(prof_id) = model_id.strip_prefix("tts-profile:") {
                    let prof = s.profiles.tts_profiles.iter().find(|p| p.id == prof_id);
                    let tab = prof.map(|p| p.engine).unwrap_or(s.settings_tts_tab);
                    crate::pages::settings_more::effective_languages_for_tts_profile(s, tab, prof).0
                } else if let Some(spec) = s.registry.spec(model_id) {
                    st_core::languages_for_asr_model(spec, &s.lang_cache)
                } else {
                    vec![LanguageEntry {
                        code: "auto".into(),
                        name: "Auto Detect".into(),
                    }]
                };
                (langs, manual)
            }
            Self::Translator { cache_key, .. } => {
                let manual = s.lang_cache.has_manual_provider(cache_key);
                let langs = if let Some(list) = s.lang_cache.manual_providers.get(cache_key)
                    && !list.is_empty()
                {
                    list.clone()
                } else {
                    s.lang_cache.for_provider(cache_key).to_vec()
                };
                (langs, manual)
            }
        }
    }

    fn save_list(&self, s: &mut AppState, mut langs: Vec<LanguageEntry>) {
        let mut seen = HashSet::new();
        let mut cleaned = Vec::with_capacity(langs.len());
        for entry in langs.drain(..) {
            if seen.insert(entry.code.to_lowercase()) {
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
        match self {
            Self::Model { model_id, .. } => {
                s.lang_cache
                    .set_manual_model_languages(model_id.clone(), cleaned);
                s.model_lang_page = 0;
                s.tts_model_lang_page = 0;
                s.save_lang_cache();
                s.ensure_source_language();
            }
            Self::Translator { cache_key, .. } => {
                s.lang_cache.set_manual_provider(cache_key.clone(), cleaned);
                s.save_lang_cache();
            }
        }
        s.notify_ui();
    }

    fn reset_to_auto(&self, s: &mut AppState) {
        match self {
            Self::Model { model_id, .. } => {
                s.lang_cache.clear_model_languages(model_id);
                s.model_lang_page = 0;
                s.tts_model_lang_page = 0;
                s.save_lang_cache();
                s.ensure_source_language();
            }
            Self::Translator { cache_key, .. } => {
                s.lang_cache.clear_manual_provider(cache_key);
                s.save_lang_cache();
            }
        }
        s.set_notice(
            InfoSeverity::Info,
            "Reset language list back to automatic/default.",
        );
        s.notify_ui();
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

fn merged_catalog(effective: &[LanguageEntry]) -> Vec<LanguageEntry> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for entry in effective.iter().chain(st_core::builtin_languages().iter()) {
        if seen.insert(entry.code.to_lowercase()) {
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

/// Single-instance modal dialog for visually toggling a model's or translator's supported languages
/// without duplicating an enabled-pills strip above the checkbox grid.
pub struct LangPickerWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
    target: LangTarget,
    filter: LangPickerFilter,
    custom_open: bool,
    search_input: Entity<FluentTextInput>,
    custom_code_input: Entity<FluentTextInput>,
    custom_name_input: Entity<FluentTextInput>,
    scroll_handle: ScrollHandle,
    focus_handle: FocusHandle,
}

impl LangPickerWindow {
    pub fn open(state: Arc<Mutex<AppState>>, target: LangTarget, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, target, cx);
        });
    }

    pub fn toggle(state: Arc<Mutex<AppState>>, target: LangTarget, cx: &mut App) {
        cx.defer(move |cx| {
            let close_existing = {
                let s = state.lock();
                s.lang_picker_win.is_some() && s.lang_picker_target.as_ref() == Some(&target)
            };
            if close_existing {
                let win_opt = {
                    let mut s = state.lock();
                    s.lang_picker_target = None;
                    s.lang_picker_win.take()
                };
                if let Some(existing) = win_opt {
                    let _ = existing.update(cx, |_, win, _| win.remove_window());
                }
                state.lock().notify_ui();
                return;
            }
            Self::open_now(state, target, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, target: LangTarget, cx: &mut App) {
        if let Some(existing) = state.lock().lang_picker_win.take() {
            let _ = existing.update(cx, |_, win, _| win.remove_window());
        }
        let bounds = Bounds::centered(None, size(px(760.0), px(580.0)), cx);
        let st = Arc::clone(&state);
        let target_for_state = target.clone();
        let title = format!("Customize languages — {}", target.label());
        let (opts, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    title,
                    WindowBounds::Windowed(bounds),
                    Some(size(px(560.0), px(420.0))),
                    true,
                    true,
                ),
                s.config.custom_window_frame,
            )
        };
        cx.open_window(opts, move |window, cx| {
            {
                let mut s = st.lock();
                s.lang_picker_win = Some(window.window_handle());
                s.lang_picker_target = Some(target_for_state);
                s.notify_ui();
            }
            let t = {
                let s = st.lock();
                resolve_app_theme(&s.config, window)
            };
            apply_app_window_backdrop(window, t);
            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    let mut s = st_drop.lock();
                    s.lang_picker_win = None;
                    s.lang_picker_target = None;
                    s.notify_ui();
                })
                .detach();
                let search_input =
                    cx.new(|cx| FluentTextInput::new("", "Filter by name or code...", false, cx));
                let custom_code_input =
                    cx.new(|cx| FluentTextInput::new("", "e.g. jp, zh-HANS", false, cx));
                let custom_name_input =
                    cx.new(|cx| FluentTextInput::new("", "Display name (optional)", false, cx));
                let focus_handle = cx.focus_handle();
                window.focus(&focus_handle, cx);
                LangPickerWindow {
                    state: st,
                    frameless,
                    last_theme_sync: None,
                    target,
                    filter: LangPickerFilter::All,
                    custom_open: false,
                    search_input,
                    custom_code_input,
                    custom_name_input,
                    scroll_handle: ScrollHandle::new(),
                    focus_handle,
                }
            })
        })
        .detach();
    }
}

impl Render for LangPickerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, sync_key, effective, is_manual) = {
            let s = self.state.lock();
            let (eff, man) = self.target.load_effective(&s);
            let t = resolve_app_theme(&s.config, window);
            let k = ThemeSyncKey::from_config(&s.config, t.is_dark);
            (t, k, eff, man)
        };
        apply_app_window_backdrop(window, t);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for inp in [
                &self.search_input,
                &self.custom_code_input,
                &self.custom_name_input,
            ] {
                inp.update(cx, |i, cx| i.set_theme(t, cx));
            }
        }

        let prefix = self.target.prefix();
        let catalog = merged_catalog(&effective);
        let enabled_codes: HashSet<String> =
            effective.iter().map(|e| e.code.to_lowercase()).collect();
        let enabled_count = effective.len();
        let disabled_count = catalog.len().saturating_sub(enabled_count);

        let query = self.search_input.read(cx).value().trim().to_lowercase();
        let filtered: Vec<&LanguageEntry> = catalog
            .iter()
            .filter(|e| {
                let is_on = enabled_codes.contains(&e.code.to_lowercase());
                let tab_ok = match self.filter {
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

        let mut grid = div().flex().flex_wrap().gap(px(6.0)).pr(px(12.0));
        for (idx, entry) in filtered.iter().enumerate() {
            let is_on = enabled_codes.contains(&entry.code.to_lowercase());
            let entry_cl = (*entry).clone();
            let eff_tog = effective.clone();
            let tile_code = entry.code.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("{prefix}-tile-{idx}")))
                    .debug_selector(move || format!("{prefix}-tile-{tile_code}"))
                    .w(px(218.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .bg(if is_on {
                        if t.is_dark {
                            rgba(0x22d3ee14)
                        } else {
                            rgba(0x0078d412)
                        }
                    } else {
                        t.bg_card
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
                        this.target.save_list(&mut s, next);
                        drop(s);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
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

        let filter_btn = |f: LangPickerFilter, lbl: String, cx: &mut Context<Self>| {
            fluent_btn(t, self.filter == f)
                .id(SharedString::from(format!("{prefix}-flt-{f:?}")))
                .h(px(26.0))
                .px(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filter = f;
                    this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                    cx.notify();
                }))
                .child(lbl)
        };

        let catalog_all = catalog.clone();
        let eff_custom = effective.clone();
        let target_preset = self.target.clone();
        let subtitle = match &self.target {
            LangTarget::Model { .. } => {
                "Toggle which languages appear in this speech model's selector."
            }
            LangTarget::Translator { .. } => {
                "Toggle which language keys appear for this translator."
            }
        };

        let body = div()
            .id("lp-root")
            .debug_selector(|| "lang-picker-modal".into())
            .track_focus(&self.focus_handle)
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .text_color(t.text_primary)
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .on_key_down(|ev: &KeyDownEvent, win, _| {
                if ev.keystroke.key == "escape" {
                    win.remove_window();
                }
            })
            .on_mouse_move(|ev: &MouseMoveEvent, window, _| {
                handle_scrollbar_drag_move(ev, window);
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_scrollbar_drag();
            })
            // Header
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.text_primary)
                                            .child(self.target.label().to_string()),
                                    )
                                    .child(badge(
                                        if is_manual {
                                            rgba(0xf59e0b22)
                                        } else {
                                            t.bg_control
                                        },
                                        if is_manual {
                                            t.warning
                                        } else {
                                            t.text_secondary
                                        },
                                        if is_manual {
                                            "Manual override"
                                        } else {
                                            "Automatic / default"
                                        },
                                    ))
                                    .child(badge(
                                        if t.is_dark {
                                            rgba(0x22d3ee1c)
                                        } else {
                                            rgba(0x0078d416)
                                        },
                                        t.accent,
                                        format!("{enabled_count} enabled"),
                                    )),
                            )
                            .child(div().text_xs().text_color(t.text_muted).child(subtitle)),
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
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                this.target.reset_to_auto(&mut s);
                                drop(s);
                                cx.notify();
                            }),
                        )
                        .h(px(28.0))
                        .px(px(10.0))
                        .child("Reset to Auto"),
                    ),
            )
            // Filter tabs + Search
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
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
                    .child(div().w(px(240.0)).child(self.search_input.clone())),
            )
            // Presets + Bulk actions
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(
                        combo_trigger(t, "Copy preset…", false)
                            .id(SharedString::from(format!("{prefix}-preset-cb")))
                            .w(px(170.0))
                            .h(px(26.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    let tgt_cb = target_preset.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                270.0,
                                            ),
                                            width: 270.0,
                                            max_height: 320.0,
                                            searchable: true,
                                            options: preset_options(),
                                            on_select: Arc::new(move |val| {
                                                let mut s = st_cb.lock();
                                                if let Some((name, list)) =
                                                    preset_list(&val, &s.lang_cache)
                                                {
                                                    let cnt = list.len();
                                                    tgt_cb.save_list(&mut s, list);
                                                    s.set_notice(
                                                        InfoSeverity::Success,
                                                        format!(
                                                            "Applied '{name}' ({cnt} languages)."
                                                        ),
                                                    );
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
                                this.target.save_list(&mut s, catalog_all.clone());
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
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                this.target.save_list(
                                    &mut s,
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
                        fluent_btn(t, self.custom_open)
                            .id(SharedString::from(format!("{prefix}-custom-toggle")))
                            .h(px(26.0))
                            .px(px(9.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.custom_open = !this.custom_open;
                                cx.notify();
                            }))
                            .child(fluent_icon("plus", 11.0, t.text_primary))
                            .child("Custom code"),
                    ),
            )
            .when(self.custom_open, |d| {
                d.child(
                    div()
                        .p(px(9.0))
                        .rounded(px(6.0))
                        .bg(t.bg_card)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(div().text_xs().text_color(t.text_secondary).child("Key:"))
                        .child(div().w(px(140.0)).child(self.custom_code_input.clone()))
                        .child(div().text_xs().text_color(t.text_secondary).child("Label:"))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(160.0))
                                .child(self.custom_name_input.clone()),
                        )
                        .child(
                            fluent_btn(t, true)
                                .id(SharedString::from(format!("{prefix}-custom-add")))
                                .debug_selector(move || format!("{prefix}-custom-add"))
                                .h(px(26.0))
                                .px(px(12.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let raw_code =
                                        this.custom_code_input.read(cx).value().trim().to_string();
                                    let raw_name =
                                        this.custom_name_input.read(cx).value().trim().to_string();
                                    let expr = if raw_name.is_empty() {
                                        raw_code
                                    } else {
                                        format!("{raw_code}={raw_name}")
                                    };
                                    let mut s = this.state.lock();
                                    let parsed =
                                        st_core::parse_manual_language_list(&expr, &s.lang_cache);
                                    if let Some(entry) = parsed.into_iter().next() {
                                        let mut next = eff_custom.clone();
                                        next.push(entry);
                                        this.target.save_list(&mut s, next);
                                        drop(s);
                                        this.custom_code_input
                                            .update(cx, |i, cx| i.set_value("", cx));
                                        this.custom_name_input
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
            // Single scrollable checkbox grid (no duplicate chip strip!)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        div()
                            .id("lp-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .when(filtered.is_empty(), |d| {
                                d.child(
                                    div()
                                        .py(px(18.0))
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child("No languages match your filter."),
                                )
                            })
                            .when(!filtered.is_empty(), |d| d.child(grid)),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll_handle)),
            )
            // Footer
            .child(
                div()
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(format!(
                                "Key: {} · Changes save automatically to languages.json",
                                self.target.storage_key()
                            )),
                    )
                    .child(
                        fluent_btn(t, true)
                            .id("lp-done")
                            .h(px(28.0))
                            .px(px(14.0))
                            .on_click(|_, win, _| win.remove_window())
                            .child(fluent_icon("check", 12.0, t.accent_text))
                            .child("Done"),
                    ),
            );
        wrap_secondary_window(
            t,
            window,
            self.frameless,
            "globe",
            format!("Customize languages — {}", self.target.label()),
            body,
        )
    }
}
