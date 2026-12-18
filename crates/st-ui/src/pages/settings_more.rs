use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::{InfoSeverity, OpenDropdown};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_audio::{next_builtin_sound_id, play_sound_cue, sound_label};
use st_core::{
    AsrBackendTab, ComputeDevice, ModelInferenceParams, ModelKind, ModelRuntime, ModelSource,
    ModelSpec, ProxyCollection, Quantization, default_sound_actions, resolve_language_key,
};
use st_translate::translate_texts;
use std::time::Instant;

// ---------------------------------------------------------------------------
// 1. SOUND FEEDBACK PAGE (Screen Translate Image #10)
// ---------------------------------------------------------------------------
pub fn render_sound_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let sound = app.state.lock().config.sound.clone();

    let mut action_rows = div().flex().flex_col();
    for (idx, act) in sound.actions.iter().enumerate() {
        let snd_id = act.sound_id.clone();
        let custom_p = act.custom_path.clone();
        let vol = sound.volume;
        let display_snd = if !custom_p.trim().is_empty() {
            std::path::Path::new(&custom_p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| custom_p.clone())
        } else {
            sound_label(&snd_id)
        };

        action_rows = action_rows.child(
            div()
                .px(px(12.0))
                .py(px(7.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .child(
                    div()
                        .id(SharedString::from(format!("snd-en-{idx}")))
                        .w(px(36.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(a) = s.config.sound.actions.get_mut(idx) {
                                a.enabled = !a.enabled;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, act.enabled, "")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_color(t.text_primary)
                        .child(act.label.clone()),
                )
                .child(
                    with_fluent_tooltip(
                        combo_trigger(t, display_snd, false)
                            .id(SharedString::from(format!("snd-pick-{idx}")))
                            .w(px(170.0))
                            .h(px(28.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let (next_id, v) = {
                                    let mut s = this.state.lock();
                                    let v = s.config.sound.volume;
                                    let next_id = if let Some(a) = s.config.sound.actions.get_mut(idx) {
                                        a.custom_path.clear();
                                        a.sound_id = next_builtin_sound_id(&a.sound_id);
                                        a.sound_id.clone()
                                    } else {
                                        "soft_chime".into()
                                    };
                                    s.save_all();
                                    (next_id, v)
                                };
                                play_sound_cue(&next_id, "", v);
                                cx.notify();
                            })),
                        t,
                        "Click to cycle through built-in sounds",
                        false,
                    ),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("snd-browse-{idx}")),
                        "folder",
                        false,
                        ActionGuard::ready("Choose a custom .wav file for this action"),
                        cx.listener(move |this, _, _, cx| {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_title("Choose Custom Feedback Sound (.wav)")
                                .add_filter("WAV Audio", &["wav"])
                                .pick_file()
                            {
                                let mut s = this.state.lock();
                                if let Some(a) = s.config.sound.actions.get_mut(idx) {
                                    a.custom_path = path.display().to_string();
                                }
                                s.save_all();
                                cx.notify();
                            }
                        }),
                    )
                    .w(px(28.0))
                    .h(px(28.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("snd-play-{idx}")),
                        "play",
                        false,
                        ActionGuard::ready("Preview this action's sound"),
                        move |_, _, _| {
                            play_sound_cue(&snd_id, &custom_p, vol);
                        },
                    )
                    .w(px(28.0))
                    .h(px(28.0)),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Sound Feedback"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Configure audio cues across capture, transcription, translation, clipboard, overlays, and errors."),
                ),
        )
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
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("snd-master-cb")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.sound.enabled = !s.config.sound.enabled;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, sound.enabled, "Enable sound feedback")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    fluent_btn(t, false)
                                        .id("snd-reset")
                                        .h(px(28.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.sound.enabled = true;
                                            s.config.sound.volume = 0.80;
                                            s.config.sound.actions = default_sound_actions();
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("refresh", 12.0, t.text_primary))
                                        .child("Reset Defaults"),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("snd-preview-chime")
                                        .h(px(28.0))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            let vol = this.state.lock().config.sound.volume;
                                            play_sound_cue("soft_chime", "", vol);
                                        }))
                                        .child(fluent_icon("speaker", 12.0, t.accent))
                                        .child("Preview Chime"),
                                ),
                        ),
                )
                // Volume Bar + Steppers
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().text_xs().text_color(t.text_secondary).child("Volume:"))
                        .child(
                            fluent_btn(t, false)
                                .id("snd-vol-dn")
                                .h(px(24.0))
                                .px(px(8.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.sound.volume = (s.config.sound.volume - 0.1).max(0.0);
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("-"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(5.0))
                                .rounded(px(999.0))
                                .bg(t.bg_input)
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(sound.volume.clamp(0.0, 1.0)))
                                        .rounded(px(999.0))
                                        .bg(t.accent),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("snd-vol-up")
                                .h(px(24.0))
                                .px(px(8.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.sound.volume = (s.config.sound.volume + 0.1).min(1.0);
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("+"),
                        )
                        .child(
                            div()
                                .w(px(36.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(format!("{:.0}%", sound.volume * 100.0)),
                        ),
                ),
        )
        // Action -> Sound Mapping Table
        .child(
            group_box(t)
                .p(px(0.0))
                .overflow_hidden()
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(7.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .gap(px(10.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child(div().w(px(36.0)).child("Play"))
                        .child(div().flex_1().child("Action"))
                        .child(div().w(px(246.0)).child("Sound")),
                )
                .child(action_rows),
        )
}

// ---------------------------------------------------------------------------
// 2. ASR <-> TRANSLATOR LANGUAGE KEY OVERRIDE PAGE (Screen Translate Image #3)
// ---------------------------------------------------------------------------
pub fn render_key_overrides_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (asr_tab, tl_prov, show_incompat, editing_code, overrides, langs, tl_entries, open_dd) = {
        let s = app.state.lock();
        (
            s.key_override_asr_tab,
            s.key_override_provider.clone(),
            s.key_override_show_incompat,
            s.key_override_editing_code.clone(),
            s.config.language_key_overrides.clone(),
            s.lang_cache.for_provider("default").to_vec(),
            s.translator_combobox_entries(),
            s.open_dropdown,
        )
    };

    let search = app.key_override_search_input.read(cx).value().trim().to_lowercase();
    let popup_p = app.animator.popup_enter.value();
    let dd_q = app.dropdown_search_input.read(cx).value().trim().to_lowercase();

    let prov_dd = if open_dd == Some(OpenDropdown::KeyOverrideProvider) {
        let items: Vec<AnyElement> = tl_entries
            .iter()
            .filter(|(id, lbl)| {
                dd_q.is_empty()
                    || lbl.to_lowercase().contains(&dd_q)
                    || id.to_lowercase().contains(&dd_q)
            })
            .map(|(id, lbl)| {
                let pid = id.clone();
                let sel = pid == tl_prov;
                div()
                    .id(SharedString::from(format!("ko-prov-{pid}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .when(sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.key_override_provider = pid.clone();
                        s.open_dropdown = None;
                        cx.notify();
                    }))
                    .text_xs()
                    .text_color(t.text_primary)
                    .child(lbl.clone())
                    .into_any_element()
            })
            .collect();
        Some(searchable_floating_dropdown(
            t,
            "ko-prov-scroll",
            280.0,
            280.0,
            popup_p,
            Some(app.dropdown_search_input.clone().into_any_element()),
            items,
        ))
    } else {
        None
    };

    let asr_key = asr_tab.short_tag();
    let mut rows = div().flex().flex_col();
    let mut shown = 0usize;
    for entry in &langs {
        let ov_map_key = format!("{asr_key}:{tl_prov}:{}", entry.code.to_lowercase());
        let ov_val = overrides.get(&ov_map_key).cloned().unwrap_or_default();
        let resolved = resolve_language_key(&overrides, asr_key, &tl_prov, &entry.code);
        if !search.is_empty()
            && !entry.code.to_lowercase().contains(&search)
            && !entry.name.to_lowercase().contains(&search)
            && !ov_val.to_lowercase().contains(&search)
        {
            continue;
        }
        if shown >= 80 {
            break;
        }
        shown += 1;

        let code_edit = entry.code.clone();
        let is_editing = editing_code.as_deref() == Some(entry.code.as_str());
        let cur_ov_for_input = ov_val.clone();
        rows = rows.child(
            div()
                .id(SharedString::from(format!("ko-row-{}", entry.code)))
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .bg(if is_editing { rgba(0x22d3ee14) } else { t.bg_input })
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .cursor_pointer()
                .hover(move |s| s.bg(rgba(0xffffff08)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.lock().key_override_editing_code = Some(code_edit.clone());
                    this.key_override_value_input
                        .update(cx, |i, cx| i.set_value(cur_ov_for_input.clone(), cx));
                    cx.notify();
                }))
                .child(div().w(px(64.0)).text_color(t.text_secondary).child(entry.code.to_uppercase()))
                .child(div().flex_1().text_color(t.text_primary).child(entry.name.clone()))
                .child(div().w(px(110.0)).text_color(t.accent).child(resolved))
                .child(
                    div()
                        .w(px(160.0))
                        .text_color(if ov_val.is_empty() { t.text_muted } else { t.success })
                        .child(if ov_val.is_empty() { "(none)".into() } else { ov_val }),
                ),
        );
    }

    let prov_label = tl_entries
        .iter()
        .find(|(id, _)| id == &tl_prov)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| tl_prov.clone());

    let asr_tab_btn = |target: AsrBackendTab, cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, target.label(), asr_tab == target)
            .id(SharedString::from(format!("ko-tab-{target:?}")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.lock().key_override_asr_tab = target;
                cx.notify();
            }))
    };

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .border_b_1()
                .border_color(t.border_subtle)
                .child(asr_tab_btn(AsrBackendTab::WhisperCpp, cx))
                .child(asr_tab_btn(AsrBackendTab::OnnxLocal, cx))
                .child(asr_tab_btn(AsrBackendTab::CloudOpenAi, cx)),
        )
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("ASR & Translation Language Key Overrides"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Each speech engine and translation provider uses its own language keys. Setting an override here takes priority over automatic language matching."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(130.0)).text_xs().text_color(t.text_secondary).child("Translation provider:"))
                        .child(
                            div()
                                .relative()
                                .w(px(260.0))
                                .child(
                                    combo_trigger(
                                        t,
                                        prov_label,
                                        open_dd == Some(OpenDropdown::KeyOverrideProvider),
                                    )
                                    .id("ko-prov-cb")
                                    .w_full()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_dropdown(OpenDropdown::KeyOverrideProvider, cx);
                                    })),
                                )
                                .when_some(prov_dd, |d, p| d.child(p)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(130.0)).text_xs().text_color(t.text_secondary).child("Search:"))
                        .child(div().flex_1().child(app.key_override_search_input.clone())),
                )
                .child(
                    div()
                        .id("ko-show-incompat")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.key_override_show_incompat = !s.key_override_show_incompat;
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, show_incompat, "Show all cached languages")),
                )
                // Inline editor bar when a language row is clicked
                .when_some(editing_code, |d, code| {
                    let map_key_save = format!("{asr_key}:{tl_prov}:{}", code.to_lowercase());
                    let map_key_clr = map_key_save.clone();
                    d.child(
                        div()
                            .p(px(8.0))
                            .rounded(px(5.0))
                            .bg(t.bg_input)
                            .border_1()
                            .border_color(t.accent)
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.accent)
                                    .child(format!("Override for [{}]:", code.to_uppercase())),
                            )
                            .child(div().flex_1().child(app.key_override_value_input.clone()))
                            .child(
                                fluent_btn(t, true)
                                    .id("ko-save-ov")
                                    .h(px(28.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let v = this.key_override_value_input.read(cx).value().trim().to_string();
                                        let mut s = this.state.lock();
                                        if v.is_empty() {
                                            s.config.language_key_overrides.remove(&map_key_save);
                                        } else {
                                            s.config.language_key_overrides.insert(map_key_save.clone(), v);
                                        }
                                        s.key_override_editing_code = None;
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child("Save Override"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("ko-clr-ov")
                                    .h(px(28.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.language_key_overrides.remove(&map_key_clr);
                                        s.key_override_editing_code = None;
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child("Clear"),
                            ),
                    )
                })
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!(
                            "{} language mappings cached. Click any row below to edit its key override.",
                            langs.len()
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
                                .child(div().w(px(64.0)).child("Code"))
                                .child(div().flex_1().child("Name"))
                                .child(div().w(px(110.0)).child("Resolved"))
                                .child(div().w(px(160.0)).child(format!("{asr_key} Key Override"))),
                        )
                        .child(rows),
                ),
        )
}

// ---------------------------------------------------------------------------
// 3. FULL-BLOWN PROXY SETTINGS PAGE (Screen Translate Image #4)
// ---------------------------------------------------------------------------
pub fn render_proxy_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (proxy, hf_mirror, open_dd) = {
        let s = app.state.lock();
        (
            s.config.proxy.clone(),
            s.config.huggingface_mirror.clone(),
            s.open_dropdown,
        )
    };
    let active_col = proxy
        .collections
        .iter()
        .find(|c| c.id == proxy.active_collection_id)
        .cloned()
        .unwrap_or_default();

    let popup_p = app.animator.popup_enter.value();
    let col_dd = if open_dd == Some(OpenDropdown::ProxyCollection) {
        let items: Vec<AnyElement> = proxy
            .collections
            .iter()
            .map(|c| {
                let cid = c.id.clone();
                let sel = cid == active_col.id;
                div()
                    .id(SharedString::from(format!("prx-col-{cid}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .when(sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        {
                            let mut s = this.state.lock();
                            s.config.proxy.active_collection_id = cid.clone();
                            s.open_dropdown = None;
                        }
                        this.load_active_proxy_collection_into_inputs(cx);
                        cx.notify();
                    }))
                    .text_xs()
                    .text_color(t.text_primary)
                    .child(c.name.clone())
                    .into_any_element()
            })
            .collect();
        Some(floating_dropdown(t, "prx-col-scroll", 240.0, 220.0, popup_p, items))
    } else {
        None
    };

    let cycle_route = |cur: &str, cols: &[ProxyCollection], default_label: &str| -> String {
        let mut opts: Vec<String> = vec![default_label.to_string(), "direct".into()];
        for c in cols {
            opts.push(c.id.clone());
        }
        let idx = opts
            .iter()
            .position(|o| o == cur)
            .map(|i| (i + 1) % opts.len())
            .unwrap_or(0);
        opts[idx].clone()
    };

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

    let routing_row = |id: &'static str,
                       label: &str,
                       val: String,
                       on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>| {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().w(px(210.0)).text_xs().text_color(t.text_secondary).child(label.to_string()))
            .child(
                combo_trigger(t, val, false)
                    .id(id)
                    .w(px(230.0))
                    .h(px(28.0))
                    .on_click(move |ev, w, a| on_click(ev, w, a)),
            )
    };

    let cols_c1 = proxy.collections.clone();
    let cols_c2 = proxy.collections.clone();
    let cols_c3 = proxy.collections.clone();
    let cols_c4 = proxy.collections.clone();
    let cols_c5 = proxy.collections.clone();
    let cols_c6 = proxy.collections.clone();
    let cols_c7 = proxy.collections.clone();
    let cols_c8 = proxy.collections.clone();
    let cols_c9 = proxy.collections.clone();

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
        ))
        // Proxy Collections Card (Image #4)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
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
                                .relative()
                                .flex_1()
                                .child(
                                    combo_trigger(
                                        t,
                                        active_col.name.clone(),
                                        open_dd == Some(OpenDropdown::ProxyCollection),
                                    )
                                    .id("prx-active-cb")
                                    .w_full()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_dropdown(OpenDropdown::ProxyCollection, cx);
                                    })),
                                )
                                .when_some(col_dd, |d, p| d.child(p)),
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
        // Translation Method Routing (Image #4)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Translation Method Routing"))
                .child(routing_row(
                    "prx-r-tldef",
                    "Default for Translation:",
                    route_label(&proxy.tl_default, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.tl_default = cycle_route(&s.config.proxy.tl_default, &cols_c1, "default");
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(routing_row(
                    "prx-r-tlweb",
                    "Translators (Google, Bing, etc.):",
                    route_label(&proxy.tl_web_translators, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.tl_web_translators =
                            cycle_route(&s.config.proxy.tl_web_translators, &cols_c2, "use_tl_default");
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(routing_row(
                    "prx-r-deepl",
                    "DeepL (Official API):",
                    route_label(&proxy.tl_deepl, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.tl_deepl = cycle_route(&s.config.proxy.tl_deepl, &cols_c3, "use_tl_default");
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(routing_row(
                    "prx-r-libre",
                    "LibreTranslate:",
                    route_label(&proxy.tl_libre, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.tl_libre = cycle_route(&s.config.proxy.tl_libre, &cols_c4, "use_tl_default");
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(routing_row(
                    "prx-r-or",
                    "OpenRouter:",
                    route_label(&proxy.tl_openrouter, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.tl_openrouter =
                            cycle_route(&s.config.proxy.tl_openrouter, &cols_c5, "use_tl_default");
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(routing_row(
                    "prx-r-oai",
                    "OpenAI-compatible:",
                    route_label(&proxy.tl_openai_compat, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.tl_openai_compat =
                            cycle_route(&s.config.proxy.tl_openai_compat, &cols_c6, "use_tl_default");
                        s.save_all();
                        cx.notify();
                    })),
                )),
        )
        // ASR Method Routing (Image #4)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("ASR & Downloads Method Routing"))
                .child(routing_row(
                    "prx-r-asrdef",
                    "Default for ASR:",
                    route_label(&proxy.asr_default, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.asr_default = cycle_route(&s.config.proxy.asr_default, &cols_c7, "default");
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(routing_row(
                    "prx-r-asrcloud",
                    "Cloud / OpenAI-Compatible ASR:",
                    route_label(&proxy.asr_cloud, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.asr_cloud = cycle_route(&s.config.proxy.asr_cloud, &cols_c8, "use_asr_default");
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(routing_row(
                    "prx-r-asrdl",
                    "Model & Runtime Downloads:",
                    route_label(&proxy.asr_downloads, &proxy.collections),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.proxy.asr_downloads =
                            cycle_route(&s.config.proxy.asr_downloads, &cols_c9, "use_asr_default");
                        s.save_all();
                        cx.notify();
                    })),
                )),
        )
        // HF Mirror Card
        .child(setting_card(
            t,
            "globe",
            "HuggingFace Download Mirror",
            format!("Current mirror: {hf_mirror}"),
            fluent_btn(t, false)
                .id("prx-mirror-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.huggingface_mirror = if s.config.huggingface_mirror.contains("hf-mirror") {
                        "https://huggingface.co".into()
                    } else {
                        "https://hf-mirror.com".into()
                    };
                    s.save_all();
                    cx.notify();
                }))
                .child("Toggle HF Mirror"),
        ))
}

fn prx_row(t: FluentTheme, label: &str, ctrl: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child(label.to_string()))
        .child(div().flex_1().min_w(px(0.0)).child(ctrl))
}

// ---------------------------------------------------------------------------
// 4. CUSTOMIZABLE TTS SETTINGS (Screen Translate Images #8 & #9)
// ---------------------------------------------------------------------------
pub fn render_tts_studio_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (tts, s2s, paths, open_dd, onnx_ready, kokoro_ready) = {
        let s = app.state.lock();
        let onnx_ok = s.runtime_packs.iter().any(|r| r.id == "onnxruntime-pack" && r.installed);
        let kokoro_ok = s
            .registry
            .get("kokoro-82m-onnx")
            .map(|m| m.state.is_ready())
            .unwrap_or(false);
        (
            s.config.tts_studio.clone(),
            s.config.s2s.clone(),
            s.paths.clone(),
            s.open_dropdown,
            onnx_ok,
            kokoro_ok,
        )
    };

    const VOICES: &[&str] = &[
        "af_heart (English US Female)",
        "af_bella (English US Female)",
        "am_michael (English US Male)",
        "bf_emma (English UK Female)",
        "jf_alpha (Japanese Female)",
        "jf_gongitsune (Japanese Female)",
        "jm_kumo (Japanese Male)",
        "zf_xiaobei (Chinese Female)",
        "ef_dora (Spanish Female)",
        "ff_siwis (French Female)",
    ];
    let popup_p = app.animator.popup_enter.value();
    let voice_dd = if open_dd == Some(OpenDropdown::TtsVoice) {
        let q = app.dropdown_search_input.read(cx).value().trim().to_lowercase();
        let items: Vec<AnyElement> = VOICES
            .iter()
            .filter(|v| q.is_empty() || v.to_lowercase().contains(&q))
            .map(|v| {
                let v_str = (*v).to_string();
                let sel = tts.default_voice == v_str;
                div()
                    .id(SharedString::from(format!("tts-v-{v}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .when(sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.tts_studio.default_voice = v_str.clone();
                        s.open_dropdown = None;
                        s.save_all();
                        cx.notify();
                    }))
                    .text_xs()
                    .text_color(t.text_primary)
                    .child(*v)
                    .into_any_element()
            })
            .collect();
        Some(searchable_floating_dropdown(
            t,
            "tts-v-scroll",
            280.0,
            240.0,
            popup_p,
            Some(app.dropdown_search_input.clone().into_any_element()),
            items,
        ))
    } else {
        None
    };

    let tts_tab = |id: &'static str, label: &'static str, cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, label, tts.active_engine == id)
            .id(SharedString::from(format!("ttstab-{id}")))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut s = this.state.lock();
                s.config.tts_studio.active_engine = id.into();
                s.save_all();
                cx.notify();
            }))
    };

    let is_gpu = !matches!(tts.compute_device, ComputeDevice::Cpu);
    let cache_dir = paths.cache_dir.join("tts");
    let cache_dir_open = cache_dir.clone();
    let rt_dir = paths.runtimes_dir.join("onnx");
    let mdl_dir = paths.models_dir.join("tts");
    let rt_dir_open = rt_dir.clone();
    let mdl_dir_open = mdl_dir.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Saved Speech Audio Cache Bar (Image #8 top)
        .child(setting_card(
            t,
            "storage",
            "Saved speech audio cache",
            format!("Cached WAV clips stored under {}", cache_dir.display()),
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("tts-clear-cache")
                        .h(px(26.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = std::fs::remove_dir_all(&cache_dir);
                            let _ = std::fs::create_dir_all(&cache_dir);
                            this.state.lock().set_notice(InfoSeverity::Info, "Cleared TTS audio cache.");
                            cx.notify();
                        }))
                        .child("Clear cache"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("tts-open-cache")
                        .h(px(26.0))
                        .on_click(move |_, _, _| {
                            let _ = std::fs::create_dir_all(&cache_dir_open);
                            let _ = open::that(&cache_dir_open);
                        })
                        .child(fluent_icon("folder", 12.0, t.text_primary)),
                ),
        ))
        // Horizontal Engine Tabs (System OS Speech / Kokoro-ONNX / Piper-TTS / Cloud TTS)
        .child(
            div()
                .flex()
                .border_b_1()
                .border_color(t.border_subtle)
                .child(tts_tab("system", "System OS Speech", cx))
                .child(tts_tab("kokoro", "Kokoro-ONNX", cx))
                .child(tts_tab("piper", "Piper-TTS", cx))
                .child(tts_tab("cloud", "Cloud TTS", cx)),
        )
        // Voice Preview Card (Image #8)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Voice preview"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.s2s_test_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "tts-test-voice",
                                false,
                                ActionGuard::check(
                                    !app.s2s_test_input.read(cx).value().trim().is_empty(),
                                    "Synthesize preview sentence with the active voice",
                                    "Enter a preview sentence first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let phrase = this.s2s_test_input.read(cx).value().to_string();
                                    let (spec_opt, voice, speed, out_dev, rt) = {
                                        let s = this.state.lock();
                                        let tts_p = s.profiles.active_tts();
                                        (
                                            s.registry.get(&tts_p.model_id).map(|m| m.spec),
                                            s.config.tts_studio.default_voice.clone(),
                                            s.config.tts_studio.speaking_speed,
                                            s.config.s2s.output_device.clone(),
                                            s.tokio_rt.clone(),
                                        )
                                    };
                                    if let Some(spec) = spec_opt {
                                        rt.spawn(async move {
                                            let _ = st_tts::speak_to_device(
                                                &spec,
                                                None,
                                                &phrase,
                                                Some(&voice),
                                                speed,
                                                out_dev,
                                            )
                                            .await;
                                        });
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("play", 12.0, t.text_primary))
                            .child("Test voice"),
                        ),
                ),
        )
        // 3-Step Readiness Stepper (Image #8)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(stepper_step(
                    t,
                    "1",
                    "Runtime",
                    if onnx_ready || tts.active_engine == "system" { "Ready" } else { "Optional pack" },
                    onnx_ready || tts.active_engine == "system",
                    !onnx_ready,
                ))
                .child(stepper_step(
                    t,
                    "2",
                    "Voice files",
                    if kokoro_ready || tts.active_engine == "system" { "Installed" } else { "Not downloaded" },
                    kokoro_ready || tts.active_engine == "system",
                    !kokoro_ready,
                ))
                .child(stepper_step(t, "3", "Preview", "Test voice", false, kokoro_ready)),
        )
        // Compute Device Toggle (CPU / GPU)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Compute Device"))
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, !is_gpu)
                                .id("tts-dev-cpu")
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.tts_studio.compute_device = ComputeDevice::Cpu;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("CPU"),
                        )
                        .child(
                            fluent_btn(t, is_gpu)
                                .id("tts-dev-gpu")
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.tts_studio.compute_device = ComputeDevice::Auto;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("GPU (CUDA / DirectML)"),
                        ),
                ),
        )
        // Step 1 & Step 2 Paths (Image #8 & #9)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Step 1 & 2: Managed Runtime & Model Weights"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(t.text_secondary).child(format!("Runtime folder: {}", rt_dir.display())))
                        .child(
                            fluent_btn(t, false)
                                .id("tts-open-rt")
                                .h(px(26.0))
                                .on_click(move |_, _, _| { let _ = open::that(&rt_dir_open); })
                                .child("Open folder"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(t.text_secondary).child(format!("Model folder: {}", mdl_dir.display())))
                        .child(
                            fluent_btn(t, false)
                                .id("tts-open-mdl")
                                .h(px(26.0))
                                .on_click(move |_, _, _| { let _ = open::that(&mdl_dir_open); })
                                .child("Open folder"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(120.0)).text_xs().text_color(t.text_secondary).child("Model variant:"))
                        .child(
                            combo_trigger(t, tts.kokoro_variant.clone(), false)
                                .id("tts-variant-cycle")
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.tts_studio.kokoro_variant =
                                        if s.config.tts_studio.kokoro_variant.contains("FP32") {
                                            "Kokoro v1.0 (INT8 · Compact) (~88 MB)".into()
                                        } else {
                                            "Kokoro v1.0 (FP32 · Full Quality) (~310 MB)".into()
                                        };
                                    s.save_all();
                                    cx.notify();
                                })),
                        ),
                ),
        )
        // Voice & Synthesis Settings (Image #9 bottom)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Voice & Synthesis Settings"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Default voice:"))
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .child(
                                    combo_trigger(
                                        t,
                                        tts.default_voice.clone(),
                                        open_dd == Some(OpenDropdown::TtsVoice),
                                    )
                                    .id("tts-voice-cb")
                                    .w_full()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_dropdown(OpenDropdown::TtsVoice, cx);
                                    })),
                                )
                                .when_some(voice_dd, |d, p| d.child(p)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Phonemizer language:"))
                        .child(
                            combo_trigger(t, tts.phonemizer_lang.clone(), false)
                                .id("tts-phon-cycle")
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.tts_studio.phonemizer_lang = match s.config.tts_studio.phonemizer_lang.as_str() {
                                        "Automatic (match text and voice)" => "English (US)".into(),
                                        "English (US)" => "Japanese".into(),
                                        "Japanese" => "Chinese (Mandarin)".into(),
                                        _ => "Automatic (match text and voice)".into(),
                                    };
                                    s.save_all();
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Speaking speed:"))
                        .child(
                            fluent_btn(t, false)
                                .id("tts-spd-dn")
                                .h(px(26.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = (s.config.tts_studio.speaking_speed - 0.1).max(0.5);
                                    s.config.tts_studio.speaking_speed = next;
                                    s.config.s2s.speed = next;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("-0.1x"),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(format!("{:.2}x", tts.speaking_speed)),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("tts-spd-up")
                                .h(px(26.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = (s.config.tts_studio.speaking_speed + 0.1).min(2.0);
                                    s.config.tts_studio.speaking_speed = next;
                                    s.config.s2s.speed = next;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("+0.1x"),
                        )
                        .child(div().flex_1())
                        .child(
                            fluent_btn(t, false)
                                .id("tts-reset-def")
                                .h(px(26.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.tts_studio = Default::default();
                                    s.config.s2s.speed = 1.0;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("Reset defaults"),
                        ),
                )
                .child(setting_card(
                    t,
                    "headphones",
                    "Live Speech-to-Speech Dubbing",
                    format!(
                        "Automatically speak live translations on {}",
                        s2s.output_device.as_deref().unwrap_or("System Default Output")
                    ),
                    div()
                        .id("tts-s2s-sw")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.s2s.enabled = !s.config.s2s.enabled;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, s2s.enabled)),
                )),
        )
}

// ---------------------------------------------------------------------------
// 5. ADD CUSTOM MODEL MODAL WITH HUGGINGFACE / GITHUB FETCH INFO (Image #6)
// ---------------------------------------------------------------------------
pub fn render_custom_model_modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let fetch_status = app.state.lock().custom_model_fetch_status.clone();
    let url_empty = app.custom_model_url_input.read(cx).value().trim().is_empty();
    let name_empty = app.custom_model_name_input.read(cx).value().trim().is_empty();

    group_box(t)
        .border_color(t.accent)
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
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Add Custom ASR Model"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Paste a HuggingFace repo/file URL, GitHub repo URL, or direct .bin/.onnx link and click Fetch info."),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child("URL or Model ID:"))
                .child(div().flex_1().child(app.custom_model_url_input.clone()))
                .child(
                    guarded_btn(
                        t,
                        "cm-fetch-info",
                        false,
                        ActionGuard::check(
                            !url_empty,
                            "Fetch model metadata and filenames from HuggingFace or GitHub",
                            "Paste a HuggingFace repo ID, HuggingFace URL, or GitHub URL first",
                        ),
                        cx.listener(|this, _, _, cx| {
                            this.fetch_custom_model_metadata(cx);
                        }),
                    )
                    .child(fluent_icon("download", 12.0, t.text_primary))
                    .child("Fetch info"),
                ),
        )
        .child(prx_row(t, "Display name:", app.custom_model_name_input.clone()))
        .child(prx_row(t, "Weight file(s):", app.custom_model_file_input.clone()))
        .child(prx_row(t, "Docs / Repo URL:", app.custom_model_docs_input.clone()))
        .child(prx_row(t, "Notes:", app.custom_model_notes_input.clone()))
        .when(!fetch_status.is_empty(), |d| {
            d.child(div().text_size(px(11.0)).text_color(t.accent).child(fetch_status))
        })
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(
                    fluent_btn(t, false)
                        .id("cm-cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().custom_model_modal_open = false;
                            cx.notify();
                        }))
                        .child("Cancel"),
                )
                .child(
                    guarded_btn(
                        t,
                        "cm-save",
                        true,
                        ActionGuard::check(
                            !name_empty && !url_empty,
                            "Save this custom model into user_models.json",
                            "Fill in both URL/Model ID and Display name",
                        ),
                        cx.listener(|this, _, _, cx| {
                            let raw_url = this.custom_model_url_input.read(cx).value().trim().to_string();
                            let name = this.custom_model_name_input.read(cx).value().trim().to_string();
                            let file = this.custom_model_file_input.read(cx).value().trim().to_string();
                            let notes = this.custom_model_notes_input.read(cx).value().trim().to_string();
                            let runtime = if file.ends_with(".onnx") || raw_url.contains("onnx") {
                                ModelRuntime::OnnxSenseVoice
                            } else {
                                ModelRuntime::WhisperCpp
                            };
                            let source = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                                if raw_url.contains("huggingface.co/") && !raw_url.contains("/resolve/") {
                                    let repo = raw_url
                                        .split("huggingface.co/")
                                        .nth(1)
                                        .unwrap_or(&raw_url)
                                        .trim_matches('/')
                                        .split('/')
                                        .take(2)
                                        .collect::<Vec<_>>()
                                        .join("/");
                                    ModelSource::HuggingFace {
                                        repo_id: repo,
                                        revision: "main".into(),
                                        files: if file.is_empty() {
                                            vec!["model.bin".into()]
                                        } else {
                                            file.split(',').map(|x| x.trim().to_string()).collect()
                                        },
                                    }
                                } else {
                                    ModelSource::DirectUrl {
                                        url: raw_url.clone(),
                                        filename: if file.is_empty() {
                                            raw_url.rsplit('/').next().unwrap_or("model.bin").to_string()
                                        } else {
                                            file
                                        },
                                    }
                                }
                            } else {
                                ModelSource::HuggingFace {
                                    repo_id: raw_url,
                                    revision: "main".into(),
                                    files: if file.is_empty() {
                                        vec!["model.bin".into()]
                                    } else {
                                        file.split(',').map(|x| x.trim().to_string()).collect()
                                    },
                                }
                            };
                            let id = format!("custom-{}", name.to_lowercase().replace(' ', "-"));
                            let spec = ModelSpec {
                                id: id.clone(),
                                display_name: name,
                                description: if notes.is_empty() {
                                    "Custom user-added ASR model".into()
                                } else {
                                    notes
                                },
                                kind: ModelKind::Asr,
                                runtime,
                                quantization: Quantization::Custom("Custom".into()),
                                source,
                                sha256: None,
                                size_mb: 0,
                                vram_mb: 0,
                                languages: vec!["multilingual".into()],
                                supports_translate_to_en: true,
                                supports_word_timestamps: true,
                                supports_streaming: false,
                                params: ModelInferenceParams::default(),
                                is_user_defined: true,
                                is_modified: false,
                                tags: vec!["custom".into()],
                            };
                            let mut s = this.state.lock();
                            let _ = s.registry.add_custom_model(spec);
                            s.custom_model_modal_open = false;
                            s.set_notice(InfoSeverity::Success, format!("Added custom model '{id}'."));
                            cx.notify();
                        }),
                    )
                    .child("Save"),
                ),
        )
}

// ---------------------------------------------------------------------------
// 6. INTERACTIVE TRANSLATOR TESTER CARD (Point #23)
// ---------------------------------------------------------------------------
pub fn render_translator_tester_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (eng_id, from_code, to_code, from_disp, to_disp, output, latency, entries, langs, open_dd) = {
        let s = app.state.lock();
        (
            s.tl_test_engine.clone(),
            s.tl_test_from.clone(),
            s.tl_test_to.clone(),
            s.language_display(&s.tl_test_from),
            s.language_display(&s.tl_test_to),
            s.tl_test_output.clone(),
            s.tl_test_latency_ms,
            s.translator_combobox_entries(),
            s.lang_cache.for_provider("default").to_vec(),
            s.open_dropdown,
        )
    };

    let popup_p = app.animator.popup_enter.value();
    let q = app.dropdown_search_input.read(cx).value().trim().to_lowercase();
    let eng_label = entries
        .iter()
        .find(|(id, _)| id == &eng_id)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| eng_id.clone());

    let eng_dd = if open_dd == Some(OpenDropdown::TranslatorTestEngine) {
        let items: Vec<AnyElement> = entries
            .iter()
            .filter(|(id, lbl)| {
                q.is_empty() || lbl.to_lowercase().contains(&q) || id.to_lowercase().contains(&q)
            })
            .map(|(id, lbl)| {
                let pid = id.clone();
                let sel = pid == eng_id;
                div()
                    .id(SharedString::from(format!("tlt-eng-{pid}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .when(sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.tl_test_engine = pid.clone();
                        s.open_dropdown = None;
                        cx.notify();
                    }))
                    .text_xs()
                    .text_color(t.text_primary)
                    .child(lbl.clone())
                    .into_any_element()
            })
            .collect();
        Some(searchable_floating_dropdown(
            t,
            "tlt-eng-scroll",
            280.0,
            260.0,
            popup_p,
            Some(app.dropdown_search_input.clone().into_any_element()),
            items,
        ))
    } else {
        None
    };

    let make_lang_dd = |is_from: bool, cx: &mut Context<SpeechTranslateApp>| {
        let items: Vec<AnyElement> = langs
            .iter()
            .filter(|l| is_from || !l.code.eq_ignore_ascii_case("auto"))
            .filter(|l| {
                q.is_empty()
                    || l.code.to_lowercase().contains(&q)
                    || l.name.to_lowercase().contains(&q)
            })
            .map(|l| {
                let code = l.code.clone();
                div()
                    .id(SharedString::from(format!("tlt-l-{is_from}-{code}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        if is_from {
                            s.tl_test_from = code.clone();
                        } else {
                            s.tl_test_to = code.clone();
                        }
                        s.open_dropdown = None;
                        cx.notify();
                    }))
                    .text_xs()
                    .text_color(t.text_primary)
                    .child(l.display_label())
                    .into_any_element()
            })
            .collect();
        searchable_floating_dropdown(
            t,
            if is_from { "tlt-from-scroll" } else { "tlt-to-scroll" },
            220.0,
            240.0,
            popup_p,
            Some(app.dropdown_search_input.clone().into_any_element()),
            items,
        )
    };

    let from_dd =
        (open_dd == Some(OpenDropdown::TranslatorTestFrom)).then(|| make_lang_dd(true, cx));
    let to_dd = (open_dd == Some(OpenDropdown::TranslatorTestTo)).then(|| make_lang_dd(false, cx));

    let text_empty = app.tl_test_input.read(cx).value().trim().is_empty();
    let eng_for_send = eng_id.clone();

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
                        .child("Test Translator"),
                )
                .when_some(latency, |d, ms| {
                    d.child(badge(t.bg_control, t.accent, format!("{ms} ms")))
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .relative()
                        .w(px(230.0))
                        .child(
                            combo_trigger(
                                t,
                                eng_label,
                                open_dd == Some(OpenDropdown::TranslatorTestEngine),
                            )
                            .id("tlt-eng-cb")
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_dropdown(OpenDropdown::TranslatorTestEngine, cx);
                            })),
                        )
                        .when_some(eng_dd, |d, p| d.child(p)),
                )
                .child(
                    div()
                        .relative()
                        .w(px(160.0))
                        .child(
                            combo_trigger(
                                t,
                                from_disp,
                                open_dd == Some(OpenDropdown::TranslatorTestFrom),
                            )
                            .id("tlt-from-cb")
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_dropdown(OpenDropdown::TranslatorTestFrom, cx);
                            })),
                        )
                        .when_some(from_dd, |d, p| d.child(p)),
                )
                .child(div().text_xs().text_color(t.text_muted).child("->"))
                .child(
                    div()
                        .relative()
                        .w(px(160.0))
                        .child(
                            combo_trigger(
                                t,
                                to_disp,
                                open_dd == Some(OpenDropdown::TranslatorTestTo),
                            )
                            .id("tlt-to-cb")
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_dropdown(OpenDropdown::TranslatorTestTo, cx);
                            })),
                        )
                        .when_some(to_dd, |d, p| d.child(p)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(app.tl_test_input.clone()))
                .child(
                    guarded_btn(
                        t,
                        "tlt-send-btn",
                        true,
                        ActionGuard::check(
                            !text_empty,
                            "Translate test text using the selected engine and languages",
                            "Type a sentence to test first",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let sample = this.tl_test_input.read(cx).value().to_string();
                            let (kind, prof, cfg, rt) = {
                                let mut s = this.state.lock();
                                s.tl_test_output = "Translating...".into();
                                s.tl_test_latency_ms = None;
                                let (k, p) = s.resolve_translator_by_id(&eng_for_send);
                                let c = crate::app_view::build_translator_config_from_profile(
                                    &s.config.translator,
                                    &p,
                                );
                                (k, p, c, s.tokio_rt.clone())
                            };
                            let st = this.state.clone();
                            let f = from_code.clone();
                            let to = to_code.clone();
                            rt.spawn(async move {
                                let t0 = Instant::now();
                                let prompt = (!prof.system_template.is_empty())
                                    .then_some(prof.system_template.as_str());
                                let res = translate_texts(&kind, &cfg, &[sample], &f, &to, prompt).await;
                                let elapsed = t0.elapsed().as_millis();
                                let mut s = st.lock();
                                s.tl_test_latency_ms = Some(elapsed);
                                match res {
                                    Ok(out) => {
                                        s.tl_test_output = out.join("\n");
                                        s.play_sound("translation_complete");
                                    }
                                    Err(e) => {
                                        s.tl_test_output = format!("Error: {e}");
                                    }
                                }
                                s.notify_ui();
                            });
                            cx.notify();
                        }),
                    )
                    .child("Translate"),
                ),
        )
        .child(
            div()
                .min_h(px(46.0))
                .rounded(px(5.0))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_subtle)
                .p(px(10.0))
                .text_xs()
                .text_color(if output.is_empty() { t.text_muted } else { t.accent })
                .child(if output.is_empty() {
                    "Translation test output will appear here...".into()
                } else {
                    output
                }),
        )
}
