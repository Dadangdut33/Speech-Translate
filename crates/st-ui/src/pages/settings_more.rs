use super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_audio::{BUILTIN_SOUNDS, play_sound_cue, sound_label};
use st_core::{
    AsrBackendTab, ModelRuntime, ProxyCollection, default_sound_actions, resolve_language_key,
};
use st_translate::translate_texts;
use std::sync::Arc;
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

    let sounds_cols = app
        .columns
        .table("sounds", 1, [(36., 32.), (0., 120.), (246., 200.)]);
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
                        .w(sounds_cols.width(0))
                        .flex_shrink_0()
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
                    sounds_cols
                        .cell(1)
                        .text_color(t.text_primary)
                        .child(act.label.clone()),
                )
                .child({
                    let cur_snd = snd_id.clone();
                    combo_trigger(t, display_snd, false)
                        .id(SharedString::from(format!("snd-pick-{idx}")))
                        .w(sounds_cols.width(2) - px(76.))
                        .flex_shrink_0()
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let opts: Vec<DropdownOption> = BUILTIN_SOUNDS
                                    .iter()
                                    .map(|b| DropdownOption::simple(b.id, b.label, b.id == cur_snd))
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            190.0,
                                        ),
                                        width: 190.0,
                                        max_height: 280.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |chosen| {
                                            let vol_now = {
                                                let mut s = st_cb.lock();
                                                let v = s.config.sound.volume;
                                                if let Some(a) = s.config.sound.actions.get_mut(idx)
                                                {
                                                    a.custom_path.clear();
                                                    a.sound_id = chosen.clone();
                                                }
                                                s.save_all();
                                                v
                                            };
                                            play_sound_cue(&chosen, "", vol_now);
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        )
                })
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("snd-browse-{idx}")),
                        "folder",
                        false,
                        ActionGuard::ready("Choose a custom .wav file for this action"),
                        cx.listener(move |this, _, _, _| {
                            let st = this.state.clone();
                            std::thread::spawn(move || {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("Choose Custom Feedback Sound (.wav)")
                                    .add_filter("WAV Audio", &["wav"])
                                    .pick_file()
                                {
                                    let mut s = st.lock();
                                    if let Some(a) = s.config.sound.actions.get_mut(idx) {
                                        a.custom_path = path.display().to_string();
                                    }
                                    s.save_all();
                                    s.notify_ui();
                                }
                            });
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
            group_box(t).locate(app,t,"sound-feedback")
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
                                            this.state.lock().request_confirm(
                                                "Reset Sound Defaults?",
                                                "Restore sound master toggle, volume (80%), and all action cue assignments back to defaults?",
                                                "Reset Defaults",
                                                true,
                                                |s| {
                                                    s.config.sound.enabled = true;
                                                    s.config.sound.volume = 0.80;
                                                    s.config.sound.actions = default_sound_actions();
                                                    s.save_all();
                                                    s.set_notice(InfoSeverity::Info, "Sound settings reset to defaults.");
                                                },
                                            );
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
                // Real Interactive Fluent Volume Slider (click anywhere or drag smoothly)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().text_xs().text_color(t.text_secondary).child("Volume:"))
                        .child(fluent_icon(
                            if sound.volume <= 0.01 { "clear" } else { "speaker" },
                            14.0,
                            t.text_secondary,
                        ))
                        .child(fluent_slider(
                            "snd-vol-slider",
                            t,
                            sound.volume,
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.sound.volume = (*v * 100.0).round() / 100.0;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(40.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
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
                        .children(sounds_cols.header(t,cx,["Play".into(), "Action".into(), "Sound".into()])),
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

    let filtered: Vec<_> = asr_langs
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
                                .children(overrides_cols.header(
                                    t,
                                    cx,
                                    [
                                        "Model Key".into(),
                                        "Language".into(),
                                        format!("Override -> {prov_label}").into(),
                                        "Effective Key".into(),
                                    ],
                                )),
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

fn prx_row(t: FluentTheme, label: &str, ctrl: impl IntoElement) -> Div {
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
// ---------------------------------------------------------------------------
fn preview_sentence(tts: &st_core::TtsStudioSettings, target: &str) -> &'static str {
    let language = match tts.active_engine.as_str() {
        "pocket" => tts.pocket_model.as_str(),
        "piper" => tts.piper_voice_model.as_str(),
        "system" => tts
            .system_voice
            .rsplit_once('(')
            .map_or(target, |(_, locale)| locale),
        "kokoro" if !tts.phonemizer_lang.starts_with("Automatic") => &tts.phonemizer_lang,
        "kokoro" => match tts.default_voice.chars().next() {
            Some('j') => "ja",
            Some('z') => "zh",
            Some('e') => "es",
            Some('f') => "fr",
            _ => "en",
        },
        // Multilingual cloud voices and the system default have no fixed locale.
        _ => target,
    };
    let code = language
        .split(['-', '_', ' ', ')'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match code.as_str() {
        "dutch" | "nl" => "Hallo! Zo klinkt mijn stem. Hoe gaat het vandaag?",
        "french" | "fr" | "fra" => "Bonjour ! Voici un exemple de ma voix. Comment allez-vous ?",
        "german" | "de" => "Hallo! So klingt meine Stimme. Wie geht es Ihnen heute?",
        "italian" | "it" => "Ciao! Questa è la mia voce. Come stai oggi?",
        "portuguese" | "pt" => "Olá! Esta é a minha voz. Como você está hoje?",
        "spanish" | "es" | "spa" => "¡Hola! Así suena mi voz. ¿Cómo estás hoy?",
        "japanese" | "ja" | "jp" => "こんにちは。私の声はこのように聞こえます。いかがですか？",
        "chinese" | "zh" | "cht" => "你好！这是我的声音。你觉得听起来怎么样？",
        "ko" | "kor" => "안녕하세요. 제 목소리는 이렇게 들립니다. 어떠세요?",
        "id" => "Halo! Begini suara saya. Apa kabar hari ini?",
        "ru" => "Здравствуйте! Так звучит мой голос. Как у вас дела?",
        "ar" | "ara" => "مرحبًا! هذا مثال على صوتي. كيف حالك اليوم؟",
        "hi" => "नमस्ते! यह मेरी आवाज़ है। आज आप कैसे हैं?",
        "tr" => "Merhaba! Sesim böyle geliyor. Bugün nasılsınız?",
        "vi" => "Xin chào! Đây là giọng của tôi. Hôm nay bạn thế nào?",
        "th" => "สวัสดี นี่คือตัวอย่างเสียงของฉัน วันนี้เป็นอย่างไรบ้าง",
        "pl" => "Dzień dobry! Tak brzmi mój głos. Jak się masz?",
        "uk" => "Вітаю! Так звучить мій голос. Як ваші справи?",
        "sv" => "Hej! Så här låter min röst. Hur mår du idag?",
        "nb" | "no" | "nn" => "Hei! Slik høres stemmen min ut. Hvordan har du det i dag?",
        "da" | "dan" => "Hej! Sådan lyder min stemme. Hvordan har du det i dag?",
        "fi" => "Hei! Tältä ääneni kuulostaa. Mitä sinulle kuuluu?",
        "el" => "Γεια σας! Έτσι ακούγεται η φωνή μου. Πώς είστε σήμερα;",
        "cs" => "Dobrý den! Takhle zní můj hlas. Jak se dnes máte?",
        "ro" => "Bună! Așa sună vocea mea. Ce faci astăzi?",
        "hu" => "Szia! Így hangzik a hangom. Hogy vagy ma?",
        "ms" => "Hai! Ini contoh suara saya. Apa khabar hari ini?",
        "fil" | "tl" => "Kumusta! Ganito ang tunog ng boses ko. Kumusta ka ngayon?",
        "yue" => "你好！呢個係我嘅聲音，你覺得點呀？",
        "bn" => "নমস্কার! এটি আমার কণ্ঠের নমুনা। আজ আপনি কেমন আছেন?",
        "fa" => "سلام! این نمونه‌ای از صدای من است. امروز چطورید؟",
        "he" => "שלום! כך נשמע הקול שלי. מה שלומך היום?",
        "bg" | "bul" => "Здравейте! Така звучи гласът ми. Как сте днес?",
        "hr" => "Pozdrav! Ovako zvuči moj glas. Kako ste danas?",
        "sk" => "Dobrý deň! Takto znie môj hlas. Ako sa dnes máte?",
        "ta" => "வணக்கம்! இது என் குரலின் மாதிரி. இன்று எப்படி இருக்கிறீர்கள்?",
        _ => "Hello! This is what my voice sounds like. How are you today?",
    }
}

pub(super) fn sync_preview_text(
    app: &mut SpeechTranslateApp,
    tts: &st_core::TtsStudioSettings,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let next = {
        let s = app.state.lock();
        let spoken = if s.config.s2s.speak_source == st_core::S2sSpeakSource::Original
            && !matches!(s.config.source_language.as_str(), "" | "auto")
        {
            &s.config.source_language
        } else {
            &s.config.target_language
        };
        preview_sentence(tts, spoken)
    };
    if next != app.s2s_default_preview {
        let current = app.s2s_test_input.read(cx).value();
        if current.is_empty() || current == app.s2s_default_preview {
            app.s2s_test_input
                .update(cx, |input, cx| input.set_value(next, cx));
        }
        app.s2s_default_preview = next;
    }
}

fn pocket_controls(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    tts: &st_core::TtsStudioSettings,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Div, Div) {
    use st_tts::pocket::{MODELS, VOICES, default_voice};

    let models: Vec<_> = MODELS
        .iter()
        .map(|&(id, name)| DropdownOption::simple(id, name, tts.pocket_model == id))
        .collect();
    let label = MODELS
        .iter()
        .find(|(id, _)| *id == tts.pocket_model)
        .map_or("Choose a model", |(_, name)| *name);
    let model_dir = app
        .state
        .lock()
        .paths
        .models_dir
        .join("tts")
        .join("pocket-tts");
    let recommended = default_voice(&tts.pocket_model);
    let voice_options: Vec<_> = VOICES
        .iter()
        .map(|&id| {
            DropdownOption::simple(
                id,
                if id == recommended {
                    format!("{id} (default)")
                } else {
                    id.into()
                },
                tts.pocket_voice == id,
            )
        })
        .collect();

    let model = combo_trigger(t, label, false)
        .id("pocket-model")
        .debug_selector(|| "pocket-model".into())
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                        width: 240.0,
                        max_height: 320.0,
                        searchable: true,
                        options: models.clone(),
                        on_select: Arc::new(move |value| {
                            let mut s = state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                if tts.pocket_voice == default_voice(&tts.pocket_model)
                                    || !VOICES.contains(&tts.pocket_voice.as_str())
                                {
                                    tts.pocket_voice = default_voice(&value).into();
                                }
                                tts.pocket_model = value;
                            });
                            s.save_all();
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        );
    let voice = combo_trigger(t, tts.pocket_voice.clone(), false)
        .id("pocket-voice")
        .debug_selector(|| "pocket-voice".into())
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 220.0),
                        width: 220.0,
                        max_height: 320.0,
                        searchable: voice_options.len() > 5,
                        options: voice_options.clone(),
                        on_select: Arc::new(move |value| {
                            let mut s = state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                tts.pocket_voice = value;
                            });
                            s.save_all();
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        );
    let field = |name: &'static str| {
        div()
            .flex_1()
            .min_w(px(130.))
            .flex()
            .flex_col()
            .gap_1()
            .text_xs()
            .text_color(t.text_secondary)
            .child(name)
    };
    let link = |label: &'static str, url: &'static str| {
        fluent_btn(t, false)
            .id(label)
            .child(label)
            .on_click(move |_, _, _| {
                let _ = open::that(url);
            })
    };
    let rt_div = super::runtimes_ui::render_runtime_packs_section(
        app,
        t,
        Some("pocket-tts"),
        "pocket",
        false,
        cx,
    );
    let voice_div = group_box(t)
        .flex()
        .flex_col()
        .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(field("Spoken language and model").child(model))
                        .child(field("Voice").child(voice))
                        .when(st_tts::pocket::supports_int8(&tts.pocket_model), |row| {
                            row.child(
                                field("Reduce memory use").child(
                                    div()
                                        .id("pocket-quantize")
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .h(px(30.0))
                                        .child(fluent_switch(t, tts.pocket_quantize))
                                        .child("INT8")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            mutate_selected_tts(&mut s, |tts| {
                                                tts.pocket_quantize = !tts.pocket_quantize;
                                            });
                                            s.save_all();
                                            drop(s);
                                            cx.notify();
                                        })),
                                ),
                            )
                        }),
                )
                .child(
                    div().text_xs().text_color(t.text_secondary).child(
                        "Choose the language of the text to read aloud. The first preview downloads weights and voice data from Hugging Face. Speech runs locally on CPU.",
                    ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            fluent_btn(t, false)
                                .id("pocket-open-models")
                                .child(fluent_icon("folder", 12.0, t.text_primary))
                                .child("Model folder")
                                .on_click(cx.listener(move |this, _, _, _| {
                                    let path = model_dir.clone();
                                    let state = this.state.clone();
                                    std::thread::spawn(move || {
                                        if let Err(err) =
                                            std::fs::create_dir_all(&path).and_then(|_| open::that(&path))
                                        {
                                            let mut s = state.lock();
                                            s.set_notice(
                                                InfoSeverity::Error,
                                                format!("Cannot open Pocket TTS models. {err}"),
                                            );
                                            s.notify_ui();
                                        }
                                    });
                                })),
                        )
                        .child(link("Model details", "https://huggingface.co/kyutai/pocket-tts"))
                        .child(link("Voice licenses", "https://huggingface.co/kyutai/tts-voices")),
                );
    (rt_div, voice_div)
}

fn mutate_selected_tts(
    s: &mut crate::state::AppState,
    f: impl FnOnce(&mut st_core::TtsStudioSettings),
) {
    let sel_id = s.settings_selected_tts_profile_id.clone();
    if let Some(prof) = s.profiles.tts_profiles.iter_mut().find(|p| p.id == sel_id) {
        let mut cur = prof.to_studio_settings();
        f(&mut cur);
        prof.sync_from_settings(&cur);
        if s.profiles.active_tts_profile_id == sel_id {
            s.config.tts_studio = cur;
        }
    } else {
        f(&mut s.config.tts_studio);
    }
}

fn selected_tts_profile_snapshot(s: &crate::state::AppState) -> Option<st_core::TtsProfile> {
    let tab = s.settings_tts_tab;
    s.profiles
        .tts_profiles
        .iter()
        .find(|p| p.id == s.settings_selected_tts_profile_id && p.engine == tab)
        .or_else(|| s.profiles.tts_profiles.iter().find(|p| p.engine == tab))
        .cloned()
}

pub fn render_tts_studio_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        tab,
        tab_profiles,
        selected_prof_opt,
        tts,
        s2s,
        paths,
        onnx_ready,
        _onnx_cpu_ready,
        _onnx_gpu_ready,
        kokoro_ready,
        piper_ready,
        out_devices,
        has_el_key,
        has_oai_key,
        active_tts_label,
    ) = {
        let mut s = app.state.lock();
        let tab = s.settings_tts_tab;
        let matching: Vec<_> = s
            .profiles
            .tts_profiles
            .iter()
            .filter(|p| p.engine == tab)
            .cloned()
            .collect();
        let sel_opt = matching
            .iter()
            .find(|p| p.id == s.settings_selected_tts_profile_id)
            .cloned()
            .or_else(|| matching.first().cloned());
        if let Some(ref p) = sel_opt {
            if s.settings_selected_tts_profile_id != p.id {
                s.settings_selected_tts_profile_id = p.id.clone();
            }
        }
        let eff_tts = sel_opt
            .as_ref()
            .map(|p| p.to_studio_settings())
            .unwrap_or_else(|| {
                let mut fallback = st_core::TtsStudioSettings::default();
                fallback.active_engine = tab.engine_id().into();
                fallback
            });
        let onnx_ok = s.onnx_runtime_ready();
        let onnx_cpu_ok = st_asr::ONNX_ENABLED
            || s.runtime_packs
                .iter()
                .any(|p| p.backend == "onnx" && p.ready);
        let onnx_gpu_ok = s
            .runtime_packs
            .iter()
            .any(|p| p.id == "onnx-gpu" && p.ready);
        let kokoro_ok = s
            .registry
            .get("kokoro-82m-onnx")
            .map(|m| m.state.is_ready())
            .unwrap_or(false);
        let piper_ok = s
            .registry
            .get("piper-en-us-lessac")
            .map(|m| m.state.is_ready())
            .unwrap_or(false);
        let outs: Vec<String> = s
            .audio_devices
            .iter()
            .filter(|d| d.kind == st_audio::AudioDeviceKind::Output)
            .map(|d| d.name.clone())
            .collect();
        let prof_key_ok = sel_opt
            .as_ref()
            .is_some_and(|p| !p.api_key.trim().is_empty());
        let el_key = prof_key_ok
            || s.config
                .translator
                .cloud_api_keys
                .get("elevenlabs_api_key")
                .is_some_and(|k| !k.trim().is_empty());
        let oai_key = prof_key_ok
            || s.config
                .translator
                .cloud_api_keys
                .get("openai_api_key")
                .is_some_and(|k| !k.trim().is_empty());
        let active_lbl = s
            .profiles
            .active_tts()
            .map(|p| p.dropdown_label())
            .unwrap_or_else(|| "No active TTS profile".into());
        (
            tab,
            matching,
            sel_opt,
            eff_tts,
            s.config.s2s.clone(),
            s.paths.clone(),
            onnx_ok,
            onnx_cpu_ok,
            onnx_gpu_ok,
            kokoro_ok,
            piper_ok,
            outs,
            el_key,
            oai_key,
            active_lbl,
        )
    };
    let has_tab_profile = selected_prof_opt.is_some();

    let tts_tab = |target: st_core::TtsBackendTab, cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, target.label(), tab == target)
            .id(SharedString::from(format!("ttstab-{}", target.engine_id())))
            .on_click(cx.listener(move |this, _, _, cx| {
                let anim_cfg = {
                    let mut s = this.state.lock();
                    s.settings_tts_tab = target;
                    if let Some(first) = s
                        .profiles
                        .tts_profiles
                        .iter()
                        .find(|p| p.engine == target)
                        .map(|p| p.id.clone())
                    {
                        s.settings_selected_tts_profile_id = first.clone();
                        let _ = s.profiles.set_active_tts(&first);
                        s.sync_active_tts_to_config();
                    } else {
                        s.config.tts_studio.active_engine = target.engine_id().into();
                    }
                    s.save_all();
                    s.config.animations.clone()
                };
                this.load_selected_settings_profiles_into_inputs(cx);
                this.animator.trigger_tab_switch(&anim_cfg);
                cx.notify();
            }))
    };

    let tts_prof_opts: Vec<DropdownOption> = {
        let sel_id = selected_prof_opt
            .as_ref()
            .map(|p| p.id.as_str())
            .unwrap_or("");
        tab_profiles
            .iter()
            .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == sel_id))
            .collect()
    };

    let cache_dir = paths.cache_dir.join("tts");
    let cache_dir_open = cache_dir.clone();
    let rt_dir = paths.runtimes_dir.join("onnx");
    let mdl_dir = paths.models_dir.join("tts");
    let rt_dir_open = rt_dir.clone();
    let mdl_dir_open = mdl_dir.clone();
    let mdl_dir_piper = mdl_dir.clone();

    let mut out_opts = vec![DropdownOption::with_icon(
        "__default__",
        "System Default Playback Device",
        "speaker",
        s2s.output_device.is_none(),
    )];
    for dev in &out_devices {
        out_opts.push(DropdownOption::with_icon(
            dev.clone(),
            dev.clone(),
            "speaker",
            s2s.output_device.as_deref() == Some(dev.as_str()),
        ));
    }
    let out_dev_lbl = s2s
        .output_device
        .as_deref()
        .unwrap_or("System Default Playback Device")
        .to_string();

    let engine = tab.engine_id();

    // Engine-specific body card(s)
    sync_preview_text(app, &tts, cx);
    let (preview_btn, preview_ready) = preview_button_for(app, t, true, true, cx);
    let active_target_label = selected_prof_opt
        .as_ref()
        .map(|p| p.dropdown_label())
        .unwrap_or_else(|| match engine {
            "pocket" => format!("Pocket TTS · {} · {}", tts.pocket_model, tts.pocket_voice),
            "system" => format!("System · {}", tts.system_voice),
            "piper" => format!("Piper-TTS · {}", tts.piper_voice_model),
            "cloud" => format!(
                "Cloud · {} · {}",
                if tts.cloud_provider == "elevenlabs" {
                    "ElevenLabs"
                } else {
                    "OpenAI"
                },
                tts.cloud_voice
            ),
            _ => format!("Kokoro-ONNX · {}", tts.default_voice),
        });
    let preview_note: Option<&'static str> = match engine {
        "pocket" => {
            if st_models::inspect_runtime_packs_with_mode(
                &paths.runtimes_dir,
                app.state.lock().config.runtime_resolution_mode,
            )
            .iter()
            .any(|p| p.id == "pocket-tts" && p.ready)
            {
                None
            } else {
                Some("Install Pocket TTS above before testing voice output.")
            }
        }
        "cloud" if !has_el_key && tts.cloud_provider == "elevenlabs" => {
            Some("Add your ElevenLabs API key in this profile or global keys before testing.")
        }
        "cloud" if tts.cloud_provider != "elevenlabs" && !has_oai_key => {
            Some("Add your OpenAI API key in this profile or global keys before testing.")
        }
        "kokoro" | "piper" => {
            Some("Synthesis backend for this engine is not yet enabled in this build.")
        }
        _ => None,
    };
    let shared_preview_card = group_box(t)
        .debug_selector(|| "tts-voice-preview".into())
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
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Voice Preview"),
                        )
                        .child(badge(t.bg_control, t.text_secondary, active_target_label)),
                )
                .child(badge(
                    if preview_ready {
                        t.success_bg
                    } else {
                        t.bg_control
                    },
                    if preview_ready {
                        t.success
                    } else {
                        t.text_muted
                    },
                    if preview_ready {
                        "Ready to test"
                    } else {
                        "Unavailable"
                    },
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(app.s2s_test_input.clone()),
                )
                .child(
                    preview_btn
                        .flex_shrink_0()
                        .child(fluent_icon(
                            "play",
                            12.,
                            if preview_ready {
                                t.accent_text
                            } else {
                                t.text_muted
                            },
                        ))
                        .child(if app.state.lock().voice_preview_running {
                            "Previewing…"
                        } else {
                            "Test voice"
                        }),
                ),
        )
        .when_some(preview_note, |d, note| {
            d.child(div().text_xs().text_color(t.text_muted).child(note))
        });
    let (runtime_body, voice_body): (Option<Div>, Div) = match engine {
        "pocket" => {
            let (rt, vc) = pocket_controls(app, t, &tts, cx);
            (Some(rt), vc)
        }
        "system" => {
            const SYS_VOICES: &[&str] = &[
                "OS Default Speech Voice",
                #[cfg(target_os = "windows")]
                "Microsoft David Desktop (EN-US)",
                #[cfg(target_os = "windows")]
                "Microsoft Zira Desktop (EN-US)",
                #[cfg(target_os = "windows")]
                "Microsoft Haruka Desktop (JA-JP)",
                #[cfg(target_os = "macos")]
                "macOS Samantha / Siri",
                #[cfg(target_os = "linux")]
                "Linux speech-dispatcher / espeak-ng",
            ];
            let sys_opts: Vec<DropdownOption> = SYS_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.system_voice == *v))
                .collect();
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "speaker",
                    "Operating System Speech Engine",
                    "Uses built-in OS speech synthesis (Windows SAPI / macOS AVSpeech / Linux speech-dispatcher). Zero model downloads or API keys required.",
                    badge(t.success_bg, t.success, "Built-in · Ready"),
                ))
                .child(
                    group_box(t)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("System voice:"))
                                .child(
                                    combo_trigger(t, tts.system_voice.clone(), false)
                                        .id("tts-sys-voice-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(win, ev.position, 320.0),
                                                        width: 320.0,
                                                        max_height: 240.0,
                                                        searchable: true,
                                                        options: sys_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            mutate_selected_tts(&mut s, |tts| {
                                                                tts.system_voice = val;
                                                            });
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
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Speaking rate:"))
                                .child(fluent_slider(
                                    "tts-sys-rate-sl",
                                    t,
                                    ((tts.system_rate - 0.5) / 1.5).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let r = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.system_rate = r;
                                        });
                                        s.config.s2s.speed = r;
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", tts.system_rate))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Voice pitch:"))
                                .child(fluent_slider(
                                    "tts-sys-pitch-sl",
                                    t,
                                    ((tts.system_pitch - 0.5) / 1.0).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let p = ((0.5 + *v * 1.0) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.system_pitch = p;
                                        });
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", tts.system_pitch))),
                        ),
                );
            (None, voice_sec)
        }
        "piper" => {
            const PIPER_VOICES: &[&str] = &[
                "en_US-lessac-medium",
                "en_US-amy-medium",
                "en_GB-alan-medium",
                "de_DE-thorsten-medium",
                "fr_FR-siwis-medium",
                "es_ES-davefx-medium",
                "ru_RU-dmitri-medium",
                "zh_CN-huayan-medium",
            ];
            let piper_opts: Vec<DropdownOption> = PIPER_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.piper_voice_model == *v))
                .collect();
            let rt_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setup_flow_banner(
                    t,
                    vec![
                        SetupFlowStep {
                            number: 1,
                            title: "ONNX Runtime".into(),
                            subtitle: if onnx_ready {
                                "Runtime ready".into()
                            } else {
                                "Install below".into()
                            },
                            status: if onnx_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Active
                            },
                        },
                        SetupFlowStep {
                            number: 2,
                            title: "Voice Model".into(),
                            subtitle: if piper_ready {
                                "Piper weights ready".into()
                            } else {
                                "Not downloaded".into()
                            },
                            status: if piper_ready {
                                SetupStepStatus::Done
                            } else if onnx_ready {
                                SetupStepStatus::Active
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                        SetupFlowStep {
                            number: 3,
                            title: "Model setup".into(),
                            subtitle: if onnx_ready && piper_ready {
                                "Installed. Preview unavailable in this build.".into()
                            } else {
                                "Complete steps 1 & 2".into()
                            },
                            status: if onnx_ready && piper_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                    ],
                ))
                .child(crate::pages::runtimes_ui::render_runtime_packs_section(
                    app,
                    t,
                    Some("onnx"),
                    "tts-piper-rt",
                    true,
                    cx,
                ));
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "cpu",
                    "Piper-TTS Local Neural Voices (ONNX)",
                    format!(
                        "Lightweight offline VITS neural voices stored in {}. Each voice needs an `.onnx` + `.onnx.json` pair.",
                        mdl_dir.display()
                    ),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(badge(
                            if piper_ready { t.success_bg } else { t.bg_control },
                            if piper_ready { t.success } else { t.text_muted },
                            if piper_ready { "Installed" } else { "Not downloaded" },
                        ))
                        .child(
                            fluent_btn(t, false)
                                .id("tts-piper-open-dir")
                                .h(px(26.0))
                                .on_click(move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&mdl_dir_piper);
                                    let _ = open::that(&mdl_dir_piper);
                                })
                                .child("Open folder"),
                        ),
                ))
                .child(
                    group_box(t)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Piper voice model:"))
                                .child(
                                    combo_trigger(t, tts.piper_voice_model.clone(), false)
                                        .id("tts-piper-voice-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(win, ev.position, 300.0),
                                                        width: 300.0,
                                                        max_height: 260.0,
                                                        searchable: true,
                                                        options: piper_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            mutate_selected_tts(&mut s, |tts| {
                                                                tts.piper_voice_model = val;
                                                            });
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
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Length scale (pace):"))
                                .child(fluent_slider(
                                    "tts-piper-len-sl",
                                    t,
                                    ((tts.piper_length_scale - 0.5) / 1.5).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let l = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.piper_length_scale = l;
                                        });
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", tts.piper_length_scale))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Noise scale (prosody):"))
                                .child(fluent_slider(
                                    "tts-piper-noise-sl",
                                    t,
                                    tts.piper_noise_scale.clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let n = (*v * 100.0).round() / 100.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.piper_noise_scale = n;
                                        });
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", tts.piper_noise_scale))),
                        ),
                );
            (Some(rt_sec), voice_sec)
        }
        "cloud" => {
            let is_el = tts.cloud_provider == "elevenlabs";
            let prov_lbl = if is_el {
                "ElevenLabs API"
            } else {
                "OpenAI / Compatible TTS API"
            };
            let model_opts: Vec<DropdownOption> = if is_el {
                [
                    "eleven_multilingual_v2",
                    "eleven_flash_v2_5",
                    "eleven_turbo_v2_5",
                ]
                .into_iter()
                .map(|m| DropdownOption::simple(m, m, tts.cloud_model == m))
                .collect()
            } else {
                ["gpt-4o-mini-tts", "tts-1", "tts-1-hd"]
                    .into_iter()
                    .map(|m| DropdownOption::simple(m, m, tts.cloud_model == m))
                    .collect()
            };
            let voice_opts: Vec<DropdownOption> = if is_el {
                [
                    "Rachel (21m00Tcm4TlvDq8ikWAM)",
                    "Domi (AZnzlk1XvdvUeBnXmlld)",
                    "Bella (EXAVITQu4vr4xnSDxMaL)",
                    "Antoni (ErXwobaYiN019PkySvjV)",
                    "Josh (TxGEqnHWrfWFTfGW9XjX)",
                ]
                .into_iter()
                .map(|v| DropdownOption::simple(v, v, tts.cloud_voice == v))
                .collect()
            } else {
                [
                    "alloy", "ash", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer",
                ]
                .into_iter()
                .map(|v| DropdownOption::simple(v, v, tts.cloud_voice == v))
                .collect()
            };

            let mut card = group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Cloud provider:"),
                        )
                        .child(
                            combo_trigger(t, prov_lbl, false)
                                .id("tts-cloud-prov-cb")
                                .flex_1()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this
                                            .state
                                            .lock()
                                            .config
                                            .tts_studio
                                            .cloud_provider
                                            .clone();
                                        let opts = vec![
                                            DropdownOption::simple(
                                                "elevenlabs",
                                                "ElevenLabs API",
                                                cur == "elevenlabs",
                                            ),
                                            DropdownOption::simple(
                                                "openai_tts",
                                                "OpenAI / Compatible TTS API",
                                                cur != "elevenlabs",
                                            ),
                                        ];
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 140.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_provider = val.clone();
                                                        if val == "elevenlabs" {
                                                            tts.cloud_model =
                                                                "eleven_multilingual_v2".into();
                                                            tts.cloud_voice =
                                                                "Rachel (21m00Tcm4TlvDq8ikWAM)"
                                                                    .into();
                                                        } else {
                                                            tts.cloud_model =
                                                                "gpt-4o-mini-tts".into();
                                                            tts.cloud_voice = "alloy".into();
                                                        }
                                                    });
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
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Model:"),
                        )
                        .child(
                            combo_trigger(t, tts.cloud_model.clone(), false)
                                .id("tts-cloud-model-cb")
                                .flex_1()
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
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 180.0,
                                                searchable: false,
                                                options: model_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_model = val;
                                                    });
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
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Voice:"),
                        )
                        .child(
                            combo_trigger(t, tts.cloud_voice.clone(), false)
                                .id("tts-cloud-voice-cb")
                                .flex_1()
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
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 240.0,
                                                searchable: true,
                                                options: voice_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_voice = val;
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                );

            if is_el {
                card = card
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(140.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Voice stability:"),
                            )
                            .child(fluent_slider(
                                "tts-cloud-stab-sl",
                                t,
                                tts.cloud_stability.clamp(0.0, 1.0),
                                cx.listener(|this, v: &f32, _, cx| {
                                    let mut s = this.state.lock();
                                    let val = (*v * 100.0).round() / 100.0;
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.cloud_stability = val;
                                    });
                                    s.mark_save_dirty();
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .child(format!("{:.0}%", tts.cloud_stability * 100.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(140.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Similarity boost:"),
                            )
                            .child(fluent_slider(
                                "tts-cloud-sim-sl",
                                t,
                                tts.cloud_similarity.clamp(0.0, 1.0),
                                cx.listener(|this, v: &f32, _, cx| {
                                    let mut s = this.state.lock();
                                    let val = (*v * 100.0).round() / 100.0;
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.cloud_similarity = val;
                                    });
                                    s.mark_save_dirty();
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .child(format!("{:.0}%", tts.cloud_similarity * 100.0)),
                            ),
                    );
            } else {
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Speaking speed:"),
                        )
                        .child(fluent_slider(
                            "tts-cloud-spd-sl",
                            t,
                            ((tts.speaking_speed - 0.5) / 1.5).clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                let spd = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                mutate_selected_tts(&mut s, |tts| {
                                    tts.speaking_speed = spd;
                                });
                                s.config.s2s.speed = spd;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(format!("{:.2}x", tts.speaking_speed)),
                        ),
                );
            }

            let key_ok = if is_el { has_el_key } else { has_oai_key };
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "globe",
                    "Cloud TTS API Credentials",
                    if is_el {
                        "Uses this profile's API key override, or falls back to `elevenlabs_api_key` in global cloud keys."
                    } else {
                        "Uses this profile's API key override, or falls back to `openai_api_key` for `/audio/speech` synthesis."
                    },
                    badge(
                        if key_ok { t.success_bg } else { rgba(0xf59e0b22) },
                        if key_ok { t.success } else { t.warning },
                        if key_ok { "API Key Set" } else { "API Key Required" },
                    ),
                ))
                .child(card);
            (None, voice_sec)
        }
        // Default: Kokoro-ONNX (Local)
        _ => {
            const KOKORO_VOICES: &[&str] = &[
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
            let voice_opts: Vec<DropdownOption> = KOKORO_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.default_voice == *v))
                .collect();

            let rt_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setup_flow_banner(
                    t,
                    vec![
                        SetupFlowStep {
                            number: 1,
                            title: "ONNX Runtime".into(),
                            subtitle: if onnx_ready {
                                "Runtime ready".into()
                            } else {
                                "Install below".into()
                            },
                            status: if onnx_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Active
                            },
                        },
                        SetupFlowStep {
                            number: 2,
                            title: "Kokoro Weights".into(),
                            subtitle: if kokoro_ready {
                                "Weights ready".into()
                            } else {
                                "Not downloaded".into()
                            },
                            status: if kokoro_ready {
                                SetupStepStatus::Done
                            } else if onnx_ready {
                                SetupStepStatus::Active
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                        SetupFlowStep {
                            number: 3,
                            title: "Model setup".into(),
                            subtitle: if onnx_ready && kokoro_ready {
                                "Installed. Preview unavailable in this build.".into()
                            } else {
                                "Complete steps 1 & 2".into()
                            },
                            status: if onnx_ready && kokoro_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                    ],
                ))
                .child(crate::pages::runtimes_ui::render_runtime_packs_section(
                    app,
                    t,
                    Some("onnx"),
                    "tts-kokoro-rt",
                    true,
                    cx,
                ));
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    group_box(t)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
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
                                        .child("Local ONNX Runtime & Kokoro Weights"),
                                )
                                .child(badge(
                                    if kokoro_ready && onnx_ready {
                                        t.success_bg
                                    } else {
                                        t.bg_control
                                    },
                                    if kokoro_ready && onnx_ready {
                                        t.success
                                    } else {
                                        t.text_muted
                                    },
                                    if kokoro_ready {
                                        "Weights Ready"
                                    } else {
                                        "Not Downloaded"
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(t.text_secondary)
                                        .child(format!("Runtime folder: {}", rt_dir.display())),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("tts-open-rt")
                                        .h(px(26.0))
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&rt_dir_open);
                                        })
                                        .child("Open folder"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(t.text_secondary)
                                        .child(format!("Model folder: {}", mdl_dir.display())),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("tts-open-mdl")
                                        .h(px(26.0))
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&mdl_dir_open);
                                        })
                                        .child("Open folder"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Kokoro model variant:"),
                                )
                                .child(
                                    combo_trigger(t, tts.kokoro_variant.clone(), false)
                                        .id("tts-variant-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let cur = this
                                                        .state
                                                        .lock()
                                                        .config
                                                        .tts_studio
                                                        .kokoro_variant
                                                        .clone();
                                                    let opts = [
                                                    "Kokoro v1.0 (FP32 · Full Quality) (~310 MB)",
                                                    "Kokoro v1.0 (FP16 · Balanced) (~169 MB)",
                                                    "Kokoro v1.0 (INT8 · Compact) (~88 MB)",
                                                ]
                                                .into_iter()
                                                .map(|v| DropdownOption::simple(v, v, cur == v))
                                                .collect();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                320.0,
                                                            ),
                                                            width: 320.0,
                                                            max_height: 160.0,
                                                            searchable: false,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.kokoro_variant = val;
                                                                    },
                                                                );
                                                                s.save_all();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
                                        ),
                                ),
                        ),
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
                                .child("Kokoro Voice & Synthesis"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Kokoro voice:"),
                                )
                                .child(
                                    combo_trigger(t, tts.default_voice.clone(), false)
                                        .id("tts-voice-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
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
                                                            max_height: 280.0,
                                                            searchable: true,
                                                            options: voice_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.default_voice = val;
                                                                    },
                                                                );
                                                                s.save_all();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Phonemizer language:"),
                                )
                                .child(
                                    combo_trigger(t, tts.phonemizer_lang.clone(), false)
                                        .id("tts-phon-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let cur = this
                                                        .state
                                                        .lock()
                                                        .config
                                                        .tts_studio
                                                        .phonemizer_lang
                                                        .clone();
                                                    let opts = [
                                                        "Automatic (match text and voice)",
                                                        "English (US)",
                                                        "English (UK)",
                                                        "Japanese",
                                                        "Chinese (Mandarin)",
                                                        "Spanish",
                                                        "French",
                                                    ]
                                                    .into_iter()
                                                    .map(|v| DropdownOption::simple(v, v, cur == v))
                                                    .collect();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                280.0,
                                                            ),
                                                            width: 280.0,
                                                            max_height: 240.0,
                                                            searchable: false,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.phonemizer_lang = val;
                                                                    },
                                                                );
                                                                s.save_all();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Speaking speed:"),
                                )
                                .child(fluent_slider(
                                    "tts-kokoro-spd-sl",
                                    t,
                                    ((tts.speaking_speed - 0.5) / 1.5).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let spd = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.speaking_speed = spd;
                                        });
                                        s.config.s2s.speed = spd;
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .w(px(44.0))
                                        .text_xs()
                                        .text_color(t.text_primary)
                                        .child(format!("{:.2}x", tts.speaking_speed)),
                                ),
                        ),
                );
            (Some(rt_sec), voice_sec)
        }
    };

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(settings_page_header(
            t,
            "Text-to-Speech & Speech-to-Speech",
            "Choose a voice and where to play speech. The selected engine is also used for voice previews.",
            fluent_btn(t, false)
                .id("tts-reset-def")
                .h(px(28.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.lock().request_confirm(
                        "Reset TTS & S2S Defaults?",
                        "Reset active TTS engine, selected voices, speaking speed, and cloud tuning parameters back to defaults?",
                        "Reset Defaults",
                        true,
                        |s| {
                            let tab = s.settings_tts_tab;
                            let sel_id = s.settings_selected_tts_profile_id.clone();
                            if let Some(p) = s.profiles.tts_profiles.iter_mut().find(|x| x.id == sel_id) {
                                let fresh = st_core::TtsProfile::from_engine(p.id.clone(), p.name.clone(), tab);
                                p.settings = fresh.settings;
                                p.voice = fresh.voice;
                                p.compute_device = fresh.compute_device;
                                p.speed = fresh.speed;
                            }
                            s.sync_active_tts_to_config();
                            s.config.s2s.speed = 1.0;
                            s.save_all();
                            s.set_notice(InfoSeverity::Info, "TTS & S2S settings reset to defaults.");
                        },
                    );
                    cx.notify();
                }))
                .child("Reset Defaults"),
        ))
        // Shared output settings (apply across all TTS engines)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Speech-to-Speech Output"))
                .child(setting_card(
                    t,
                    "headphones",
                    "Live Speech-to-Speech Dubbing",
                    "Automatically speak live translated subtitles through the chosen playback device.",
                    div()
                        .id("tts-s2s-sw")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.s2s.enabled = !s.config.s2s.enabled;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, s2s.enabled)),
                ).locate(app,t,"live-speech-to-speech-dubbing"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Playback device:"))
                        .child(
                            combo_trigger_with_leading(
                                t,
                                Some(fluent_icon("speaker", 13.0, t.accent).into_any_element()),
                                out_dev_lbl,
                                false,
                            )
                            .id("tts-out-dev-cb")
                            .flex_1()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 320.0),
                                            width: 320.0,
                                            max_height: 240.0,
                                            searchable: true,
                                            options: out_opts.clone(),
                                            on_select: Arc::new(move |val| {
                                                let mut s = st_cb.lock();
                                                s.config.s2s.output_device = if val == "__default__" {
                                                    None
                                                } else {
                                                    Some(val)
                                                };
                                                s.save_all();
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                        ),
                ),
        )
        // Saved Speech Audio Cache Bar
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
                            this.state
                                .lock()
                                .set_notice(InfoSeverity::Info, "Cleared TTS audio cache.");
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
        ).locate(app,t,"saved-speech-audio-cache"))
        // Horizontal Engine Tabs (distinct voice settings per engine)
        .child(
            div().locate(app,t,"voice-engine")
                .flex()
                .border_b_1()
                .border_color(t.border_subtle)
                .flex_wrap()
                .child(tts_tab(st_core::TtsBackendTab::System, cx))
                .child(tts_tab(st_core::TtsBackendTab::Pocket, cx))
                .child(tts_tab(st_core::TtsBackendTab::Kokoro, cx))
                .child(tts_tab(st_core::TtsBackendTab::Piper, cx))
                .child(tts_tab(st_core::TtsBackendTab::Cloud, cx)),
        )
        // Selected engine's runtime setup (before profile card)
        .when_some(runtime_body, |d, rt| d.child(rt))
        // Per-Engine TTS / S2S Profile Chooser Card (located after runtime settings)
        .child({
            let sel_id_dup = selected_prof_opt
                .as_ref()
                .map(|p| p.id.clone())
                .unwrap_or_default();
            let sel_id_del = sel_id_dup.clone();
            let sel_id_rt = sel_id_dup.clone();
            let delete_name = selected_prof_opt
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let sel_label = selected_prof_opt
                .as_ref()
                .map(|p| p.dropdown_label())
                .unwrap_or_else(|| format!("No {} profile", tab.label()));
            let cur_cur_tab = tab;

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
                        .flex_wrap()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(format!("{} profiles", tab.label())),
                        )
                        .child(badge(
                            t.bg_control,
                            t.text_secondary,
                            format!("Active: {active_tts_label}"),
                        )),
                )
                .when(!has_tab_profile, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(200.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child(format!(
                                        "No {} profiles yet. Add one to save voice settings and select it in Live Transcribe & S2S.",
                                        tab.label()
                                    )),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("s-tts-prof-add-empty")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        {
                                            let mut s = this.state.lock();
                                            let n = s.profiles.tts_profiles.len() + 1;
                                            let id = format!("tts-profile-{n}");
                                            let mut prof = st_core::TtsProfile::from_engine(
                                                id.clone(),
                                                format!("{} {n}", cur_cur_tab.short_tag()),
                                                cur_cur_tab,
                                            );
                                            if cur_cur_tab != st_core::TtsBackendTab::Cloud {
                                                prof.runtime_pack_id.clear();
                                            }
                                            s.profiles.add_tts_profile(prof);
                                            s.settings_selected_tts_profile_id = id;
                                            s.sync_active_tts_to_config();
                                            s.save_all();
                                        }
                                        this.load_selected_settings_profiles_into_inputs(cx);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("plus", 12.0, t.accent_text))
                                    .child(format!("Add {} profile", tab.short_tag())),
                            ),
                    )
                })
                .when(has_tab_profile, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div().flex_1().child(
                                    combo_trigger(t, sel_label, false)
                                        .id("s-tts-prof-cb")
                                        .debug_selector(|| "s-tts-prof-cb".into())
                                        .w_full()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                let opts = tts_prof_opts.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            300.0,
                                                        ),
                                                        width: 300.0,
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: opts,
                                                        on_select: Arc::new(move |pid| {
                                                            let mut s = st_cb.lock();
                                                            s.settings_selected_tts_profile_id =
                                                                pid.clone();
                                                            let _ = s.profiles.set_active_tts(&pid);
                                                            s.sync_active_tts_to_config();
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
                                    .id("s-tts-prof-add")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        {
                                            let mut s = this.state.lock();
                                            let n = s.profiles.tts_profiles.len() + 1;
                                            let id = format!("tts-profile-{n}");
                                            let mut prof = st_core::TtsProfile::from_engine(
                                                id.clone(),
                                                format!("Custom {} {n}", cur_cur_tab.short_tag()),
                                                cur_cur_tab,
                                            );
                                            if cur_cur_tab != st_core::TtsBackendTab::Cloud {
                                                prof.runtime_pack_id.clear();
                                            }
                                            s.profiles.add_tts_profile(prof);
                                            s.settings_selected_tts_profile_id = id;
                                            s.sync_active_tts_to_config();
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
                                "s-tts-prof-dup",
                                "copy",
                                false,
                                ActionGuard::ready("Duplicate selected TTS profile"),
                                cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        if let Ok(copy) =
                                            s.profiles.duplicate_tts_profile(&sel_id_dup)
                                        {
                                            s.settings_selected_tts_profile_id = copy.id.clone();
                                            let _ = s.profiles.set_active_tts(&copy.id);
                                            s.sync_active_tts_to_config();
                                            s.save_all();
                                        }
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t,
                                "s-tts-prof-del",
                                "trash",
                                false,
                                ActionGuard::ready("Delete selected TTS profile"),
                                cx.listener(move |this, _, _, cx| {
                                    let del_id = sel_id_del.clone();
                                    let tab_del = cur_cur_tab;
                                    this.state.lock().request_confirm(
                                        "Delete TTS profile?",
                                        format!("Delete the profile “{delete_name}”? Downloaded runtimes and models will be kept."),
                                        "Delete",
                                        true,
                                        move |s| {
                                            if let Err(e) = s.profiles.delete_tts_profile(&del_id) {
                                                s.set_notice(InfoSeverity::Warning, e.to_string());
                                            } else {
                                                s.settings_selected_tts_profile_id = s
                                                    .profiles
                                                    .tts_profiles
                                                    .iter()
                                                    .find(|p| p.engine == tab_del)
                                                    .or_else(|| s.profiles.tts_profiles.first())
                                                    .map(|p| p.id.clone())
                                                    .unwrap_or_default();
                                                s.sync_active_tts_to_config();
                                                s.save_all();
                                            }
                                        },
                                    );
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(prx_row(t, "Profile name:", app.tts_prof_name_input.clone()))
                    .child({
                        let cur_rt = selected_prof_opt
                            .as_ref()
                            .map(|p| p.runtime_pack_id.clone())
                            .unwrap_or_default();
                        let rt_options = app.state.lock().tts_profile_runtime_options(tab);
                        let selected_rt = rt_options.iter().find(|(id, _, _, _)| id == &cur_rt);
                        let rt_missing = tab != st_core::TtsBackendTab::Cloud
                            && (cur_rt.trim().is_empty() || selected_rt.is_none());
                        let rt_ready = selected_rt.is_some_and(|(_, _, _, ok)| *ok);
                        let rt_label = selected_rt
                            .map(|(_, lbl, _, _)| lbl.clone())
                            .unwrap_or_else(|| "Select runtime (required)…".into());
                        let rt_dropdown_opts: Vec<DropdownOption> = rt_options
                            .iter()
                            .map(|(id, lbl, _, ok)| {
                                DropdownOption::with_sub(
                                    id.clone(),
                                    lbl.clone(),
                                    if *ok { "Ready" } else { "Not installed" },
                                    id == &cur_rt,
                                )
                            })
                            .collect();
                        let rt_lookup = rt_options.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .w(px(110.0))
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(t.text_secondary)
                                            .child("Runtime (required):"),
                                    )
                                    .child(
                                        combo_trigger(t, rt_label, false)
                                            .id("tts-prof-runtime-cb")
                                            .debug_selector(|| "tts-prof-runtime-cb".into())
                                            .w(px(280.0))
                                            .h(px(28.0))
                                            .when(rt_missing, |el| el.border_color(t.warning))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    let pid_cb = sel_id_rt.clone();
                                                    let lookup = rt_lookup.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                310.0,
                                                            ),
                                                            width: 310.0,
                                                            max_height: 240.0,
                                                            searchable: false,
                                                            options: rt_dropdown_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                if let Some(p) = s
                                                                    .profiles
                                                                    .tts_profiles
                                                                    .iter_mut()
                                                                    .find(|x| x.id == pid_cb)
                                                                {
                                                                    p.runtime_pack_id = val.clone();
                                                                    if let Some((_, _, dev, _)) =
                                                                        lookup.iter().find(|(id, _, _, _)| id == &val)
                                                                    {
                                                                        p.compute_device = dev.clone();
                                                                        p.settings.compute_device = dev.clone();
                                                                    }
                                                                }
                                                                s.sync_active_tts_to_config();
                                                                s.save_all();
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    )
                                    .child(if rt_missing {
                                        badge(rgba(0xf59e0b24), t.warning, "Required")
                                    } else if rt_ready {
                                        badge(t.success_bg, t.success, "Ready")
                                    } else {
                                        badge(rgba(0xf59e0b24), t.warning, "Not installed")
                                    }),
                            )
                            .when(rt_missing, |col| {
                                col.child(
                                    div()
                                        .pl(px(120.0))
                                        .text_size(px(11.0))
                                        .text_color(t.warning)
                                        .child("Choose a runtime above before using this TTS profile."),
                                )
                            })
                            .when(!rt_missing && !rt_ready, |col| {
                                col.child(
                                    div()
                                        .pl(px(120.0))
                                        .text_size(px(11.0))
                                        .text_color(t.warning)
                                        .child("This runtime is not ready yet. Install or verify it below."),
                                )
                            })
                    })
                    .when(tab == st_core::TtsBackendTab::Cloud, |d| {
                        d.child(prx_row(t, "Base URL:", app.tts_prof_url_input.clone()))
                            .child(prx_row(t, "API Key:", app.tts_prof_key_input.clone()))
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .child(
                                fluent_btn(t, true)
                                    .id("s-tts-prof-save")
                                    .h(px(26.0))
                                    .px(px(12.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_tts_profile_inputs(cx);
                                        cx.notify();
                                    }))
                                    .child("Save Profile"),
                            ),
                    )
                })
        })
        // Selected engine's model & voice settings (directly above Voice Preview)
        .child(voice_body)
        // Consistent Voice Preview anchored at the very bottom beneath the active tab's voice settings
        .child(shared_preview_card)
}

// ---------------------------------------------------------------------------
// 5. ADD CUSTOM MODEL MODAL WITH HUGGINGFACE / GITHUB FETCH INFO (Image #6)
// ---------------------------------------------------------------------------
pub fn render_custom_model_modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (tab, base, options) = {
        let s = app.state.lock();
        let tab = s.settings_asr_tab;
        let mut templates = s.registry.templates(tab);
        let base = templates
            .find(|spec| spec.id == s.model_template)
            .or_else(|| s.registry.templates(tab).next())
            .cloned();
        let opts = s
            .registry
            .templates(tab)
            .map(|spec| {
                DropdownOption::simple(
                    spec.id.clone(),
                    spec.display_name.clone(),
                    spec.id == s.model_template,
                )
            })
            .collect::<Vec<_>>();
        (tab, base, opts)
    };
    let Some(base) = base else {
        return div().child("Choose a local speech method first.");
    };
    let folder = matches!(base.runtime, ModelRuntime::RustAsr(_)) || base.runtime.is_onnx_asr();
    let state = app.state.clone();
    let (fetch_status, editing_id) = {
        let s = app.state.lock();
        (
            s.custom_model_fetch_status.clone(),
            s.editing_custom_model_id.clone(),
        )
    };
    let is_editing = editing_id.is_some();
    let url_empty = app
        .custom_model_url_input
        .read(cx)
        .value()
        .trim()
        .is_empty();
    let name_empty = app
        .custom_model_name_input
        .read(cx)
        .value()
        .trim()
        .is_empty();

    div().flex().flex_col().gap_3().text_color(t.text_primary)
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(format!("{} model · {}",if is_editing{"Edit"}else{"Add"},tab.label())))
        .child(div().text_xs().text_color(t.text_secondary).child("Choose the architecture your weights use. A repository inherits its template’s filenames unless you specify them below."))
        .child(combo_trigger(t,base.display_name.clone(),false).id("model-template").w_full().on_mouse_down(MouseButton::Left,
            cx.listener(move|this,ev:&MouseDownEvent,win,cx|{
                cx.stop_propagation();
                let out=state.clone();
                DropdownPopupWindow::open(this.state.clone(),DropdownRequest{
                    screen_origin:popup_anchor_below_click(win,ev.position,410.),width:410.,max_height:360.,searchable:true,
                    options:options.clone(),on_select:Arc::new(move|v|{let mut s=out.lock();s.model_template=v;s.notify_ui();})
                },cx)
            })))
        .child(div().text_xs().child("Hugging Face repository, file URL or local path"))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(app.custom_model_url_input.clone()))
                .child(
                    guarded_btn(
                        t,
                        "cm-fetch-info",
                        false,
                        ActionGuard::check(
                            !url_empty,
                            "Fetch model metadata and exact filename from HuggingFace or GitHub",
                            "Paste a HuggingFace repo/file URL or GitHub URL first",
                        ),
                        cx.listener(|this, _, _, cx| {
                            this.fetch_custom_model_metadata(cx);
                        }),
                    )
                    .child(fluent_icon("download", 12.0, t.text_primary))
                    .child("Fetch info"),
                ),
        )
        .child(fluent_btn(t,false).id("model-browse-local").child(fluent_icon("folder",14.,t.text_primary))
            .child(if folder{"Choose model folder…"}else{"Choose local weights…"})
            .on_click(cx.listener(move|_,_,_,cx|{
                let (send,receive)=tokio::sync::oneshot::channel();
                std::thread::spawn(move||{
                    let dialog=rfd::FileDialog::new();
                    let path=if folder {dialog.pick_folder()}else if tab==AsrBackendTab::WhisperCpp{dialog.add_filter("GGML",&["bin"]).pick_file()}else{dialog.add_filter("ONNX",&["onnx"]).pick_file()};
                    let _=send.send(path);
                });
                cx.spawn(async move|weak,cx|{
                    if let Ok(Some(path))=receive.await {
                        let _=weak.update(cx,|this,cx|{
                            if !this.state.lock().custom_model_modal_open {return;}
                            this.custom_model_url_input.update(cx,|i,cx|i.set_value(path.display().to_string(),cx));
                            let name=path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                            this.custom_model_name_input.update(cx,|i,cx|i.set_value(name,cx));
                            this.custom_model_file_input.update(cx,|i,cx|i.set_value("",cx));
                            this.custom_model_docs_input.update(cx,|i,cx|i.set_value("",cx));
                        });
                    }
                }).detach();
            })))
        .child(prx_row(t, "Display name:", app.custom_model_name_input.clone()))
        .child(prx_row(t, "Weight file(s):", app.custom_model_file_input.clone()))
        .when(base.runtime.is_onnx_asr(),|d|d.child(div().text_xs().text_color(t.text_secondary)
            .child("Use a Sherpa ONNX export matching the template. Include tokens.txt and one file per graph. Leave blank for the template filenames.")))
        .child(prx_row(t, "Original / Docs URL:", app.custom_model_docs_input.clone()))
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
                            let mut s = this.state.lock();
                            s.custom_model_modal_open = false;
                            s.editing_custom_model_id = None;
                            drop(s);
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
                            if is_editing {
                                "Update this custom model in user_models.json"
                            } else {
                                "Save this custom model into user_models.json"
                            },
                            "Fill in both URL/Model ID and Display name",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let raw_url = this.custom_model_url_input.read(cx).value().trim().to_string();
                            let name = this.custom_model_name_input.read(cx).value().trim().to_string();
                            let file_in = this.custom_model_file_input.read(cx).value().trim().to_string();
                            let docs_in = this.custom_model_docs_input.read(cx).value().trim().to_string();
                            let notes = this.custom_model_notes_input.read(cx).value().trim().to_string();

                            let (rt,editing,template)={
                                let s=this.state.lock();
                                (s.tokio_rt.clone(),s.editing_custom_model_id.clone(),s.model_template.clone())
                            };
                            let base=base.clone();
                            let model_name=name.clone();
                            let task=rt.spawn_blocking(move|| st_models::custom::custom_model(
                                &base, &model_name, &raw_url, &file_in, &docs_in, &notes,
                            ));
                            cx.spawn(async move|weak,cx|{
                            let model=task.await.unwrap_or_else(|_|Err("Could not validate the model files.".into()));
                            let _=weak.update(cx,|this,cx|{
                            let mut s = this.state.lock();
                            if !s.custom_model_modal_open || s.editing_custom_model_id!=editing || s.model_template!=template || s.settings_asr_tab!=tab {return;}
                            let result = model.and_then(|mut spec| {
                                if let Some(id) = s.editing_custom_model_id.clone() {
                                    spec.id = id;
                                    s.registry.update_model(spec)
                                } else {
                                    s.registry.add_custom_model(spec)
                                }.map_err(|e| e.to_string())
                            });
                            let saved = result.is_ok();
                            match result {
                                Ok(()) => {
                                    s.custom_model_modal_open = false;
                                    s.editing_custom_model_id = None;
                                    s.models_table_page = 0;
                                    s.set_notice(InfoSeverity::Success, format!("Saved {name} in {}.", tab.label()));
                                }
                                Err(error) => s.custom_model_fetch_status = error,
                            }
                            drop(s);
                            if saved {
                                this.model_search_input.update(cx, |i, cx| i.set_value(name, cx));
                            }
                            cx.notify();
                            });
                            }).detach();
                        }),
                    )
                    .child(if is_editing { "Save Changes" } else { "Save" }),
                ),
        )
}

// ---------------------------------------------------------------------------
// 6. INTERACTIVE TRANSLATOR TESTER CARD (Point #23)
// ---------------------------------------------------------------------------
fn translator_test_sample(code: &str) -> &'static str {
    let norm = code
        .split(['-', '_', ' '])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match norm.as_str() {
        "nl" => "Hallo, hoe gaat het vandaag?",
        "fr" | "fra" => "Bonjour, comment allez-vous aujourd'hui ?",
        "de" => "Hallo, wie geht es Ihnen heute?",
        "it" => "Ciao, come stai oggi?",
        "pt" => "Olá, como você está hoje?",
        "es" | "spa" => "Hola, ¿cómo estás hoy?",
        "ja" | "jp" => "こんにちは、今日はお元気ですか？",
        "zh" | "cht" => "你好，你今天过得怎么样？",
        "yue" => "你好，你今日過得點呀？",
        "ko" | "kor" => "안녕하세요, 오늘 기분이 어떠세요?",
        "id" => "Halo, apa kabar hari ini?",
        "ms" => "Hai, apa khabar hari ini?",
        "ru" => "Привет, как у тебя сегодня дела?",
        "uk" => "Привіт, як у тебе сьогодні справи?",
        "ar" | "ara" => "مرحبًا، كيف حالك اليوم؟",
        "hi" => "नमस्ते, आज आप कैसे हैं?",
        "tr" => "Merhaba, bugün nasılsınız?",
        "vi" => "Xin chào, hôm nay bạn thế nào?",
        "th" => "สวัสดี วันนี้คุณเป็นอย่างไรบ้าง",
        "pl" => "Cześć, jak się dzisiaj masz?",
        "sv" => "Hej, hur mår du idag?",
        "nb" | "no" | "nn" => "Hei, hvordan har du det i dag?",
        "da" | "dan" => "Hej, hvordan har du det i dag?",
        "fi" => "Hei, mitä sinulle kuuluu tänään?",
        "el" => "Γεια σας, πώς είστε σήμερα;",
        "cs" => "Ahoj, jak se dnes máš?",
        "ro" => "Bună, ce mai faci astăzi?",
        "hu" => "Szia, hogy vagy ma?",
        "fil" | "tl" => "Kumusta, kumusta ka ngayon?",
        "he" => "שלום, מה שלומך היום?",
        "fa" => "سلام، امروز حالتان چطور است؟",
        _ => "Hello, how are you today?",
    }
}

fn is_default_tl_sample(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.is_empty()
        || matches!(
            trimmed,
            "Hello, how are you today?"
                | "Hallo, hoe gaat het vandaag?"
                | "Bonjour, comment allez-vous aujourd'hui ?"
                | "Hallo, wie geht es Ihnen heute?"
                | "Ciao, come stai oggi?"
                | "Olá, como você está hoje?"
                | "Hola, ¿cómo estás hoy?"
                | "こんにちは、今日はお元気ですか？"
                | "你好，你今天过得怎么样？"
                | "你好，你今日過得點呀？"
                | "안녕하세요, 오늘 기분이 어떠세요?"
                | "Halo, apa kabar hari ini?"
                | "Hai, apa khabar hari ini?"
                | "Привет, как у тебя сегодня дела?"
                | "Привіт, як у тебе сьогодні справи?"
                | "مرحبًا، كيف حالك اليوم؟"
                | "नमस्ते, आज आप कैसे हैं?"
                | "Merhaba, bugün nasılsınız?"
                | "Xin chào, hôm nay bạn thế nào?"
                | "สวัสดี วันนี้คุณเป็นอย่างไรบ้าง"
                | "Cześć, jak się dzisiaj masz?"
                | "Hej, hur mår du idag?"
                | "Hei, hvordan har du det i dag?"
                | "Hej, hvordan har du det i dag?"
                | "Hei, mitä sinulle kuuluu tänään?"
                | "Γεια σας, πώς είστε σήμερα;"
                | "Ahoj, jak se dnes máš?"
                | "Bună, ce mai faci astăzi?"
                | "Szia, hogy vagy ma?"
                | "Kumusta, kumusta ka ngayon?"
                | "שלום, מה שלומך היום?"
                | "سلام، امروز حالتان چطور است؟"
        )
}

pub fn render_translator_tester_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (eng_id, from_code, to_code, from_disp, to_disp, output, latency, entries, langs) = {
        let s = app.state.lock();
        let method_langs = s.languages_for_translator_id(&s.tl_test_engine);
        (
            s.tl_test_engine.clone(),
            s.tl_test_from.clone(),
            s.tl_test_to.clone(),
            s.language_display(&s.tl_test_from),
            s.language_display(&s.tl_test_to),
            s.tl_test_output.clone(),
            s.tl_test_latency_ms,
            s.translator_combobox_entries(),
            method_langs,
        )
    };

    let eng_label = entries
        .iter()
        .find(|(id, _)| id == &eng_id)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| eng_id.clone());

    let eng_opts: Vec<DropdownOption> = entries
        .iter()
        .map(|(id, lbl)| DropdownOption::simple(id.clone(), lbl.clone(), *id == eng_id))
        .collect();
    let from_opts: Vec<DropdownOption> = langs
        .iter()
        .map(|l| {
            DropdownOption::simple(
                l.code.clone(),
                l.display_label(),
                l.code.eq_ignore_ascii_case(&from_code),
            )
        })
        .collect();
    let to_opts: Vec<DropdownOption> = langs
        .iter()
        .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
        .map(|l| {
            DropdownOption::simple(
                l.code.clone(),
                l.display_label(),
                l.code.eq_ignore_ascii_case(&to_code),
            )
        })
        .collect();

    let pending_sample = app.state.lock().pending_tl_test_sample_sync.take();
    if let Some(sample) = pending_sample {
        let cur = app.tl_test_input.read(cx).value().to_string();
        if is_default_tl_sample(&cur) {
            app.tl_test_input
                .update(cx, |i, cx| i.set_value(sample, cx));
        }
    }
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
                    combo_trigger(t, eng_label, false)
                        .id("tlt-eng-cb")
                        .w(px(230.0))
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
                                        options: eng_opts.clone(),
                                        on_select: Arc::new(move |pid| {
                                            let mut s = st_cb.lock();
                                            s.tl_test_engine = pid.clone();
                                            let supported = s.languages_for_translator_id(&pid);
                                            if !supported
                                                .iter()
                                                .any(|l| l.code.eq_ignore_ascii_case(&s.tl_test_to))
                                            {
                                                if let Some(first) = supported
                                                    .iter()
                                                    .find(|l| !l.code.eq_ignore_ascii_case("auto"))
                                                {
                                                    s.tl_test_to = first.code.clone();
                                                }
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(
                    combo_trigger(t, from_disp, false)
                        .id("tlt-from-cb")
                        .w(px(160.0))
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
                                        max_height: 300.0,
                                        searchable: true,
                                        options: from_opts.clone(),
                                        on_select: Arc::new(move |code| {
                                            let mut s = st_cb.lock();
                                            s.tl_test_from = code.clone();
                                            s.pending_tl_test_sample_sync =
                                                Some(translator_test_sample(&code).to_string());
                                            s.notify_ui();
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(div().text_xs().text_color(t.text_muted).child("->"))
                .child(
                    combo_trigger(t, to_disp, false)
                        .id("tlt-to-cb")
                        .w(px(160.0))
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
                                        max_height: 300.0,
                                        searchable: true,
                                        options: to_opts.clone(),
                                        on_select: Arc::new(move |code| {
                                            st_cb.lock().tl_test_to = code;
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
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
                                let res =
                                    translate_texts(&kind, &cfg, &[sample], &f, &to, prompt).await;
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
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child("Result (selectable & copyable)"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tlt-copy-output",
                                false,
                                ActionGuard::check(
                                    !output.trim().is_empty(),
                                    "Copy translation output to clipboard",
                                    "Run a test translation first",
                                ),
                                cx.listener(move |this, _, _, cx| {
                                    let txt =
                                        this.tl_test_output_input.read(cx).value().to_string();
                                    if !txt.is_empty() {
                                        cx.write_to_clipboard(ClipboardItem::new_string(txt));
                                        this.state.lock().set_notice(
                                            InfoSeverity::Success,
                                            "Copied translation test output.",
                                        );
                                    }
                                    cx.notify();
                                }),
                            )
                            .h(px(24.0))
                            .px(px(8.0))
                            .child(fluent_icon("copy", 11.0, t.text_primary))
                            .child("Copy"),
                        ),
                )
                .child(app.tl_test_output_input.clone()),
        )
}
pub(super) fn preview_button_for(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    primary: bool,
    use_selected: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Stateful<Div>, bool) {
    let (tts, s2s, prof_key, pocket, previewing) = {
        let s = app.state.lock();
        let prof = if use_selected {
            selected_tts_profile_snapshot(&s)
        } else {
            s.profiles.active_tts().cloned()
        };
        let eff_tts = prof
            .as_ref()
            .map(|p| p.to_studio_settings())
            .unwrap_or_else(|| {
                let mut fb = s.config.tts_studio.clone();
                if use_selected {
                    fb.active_engine = s.settings_tts_tab.engine_id().into();
                }
                fb
            });
        let p_key = prof.as_ref().map(|p| p.api_key.clone()).unwrap_or_default();
        (
            eff_tts.clone(),
            s.config.s2s.clone(),
            p_key,
            super::s2s::pocket_tts_for(&s, &eff_tts).map(Arc::new),
            s.voice_preview_running,
        )
    };
    let engine = tts.active_engine.as_str();
    let provider = match engine {
        "pocket" => "Pocket TTS",
        "cloud" if tts.cloud_provider == "elevenlabs" => "elevenlabs",
        "cloud" => "openai",
        "system" => "system",
        _ => "unavailable",
    };
    let preview_key = if !prof_key.trim().is_empty() {
        prof_key
    } else {
        app.state
            .lock()
            .config
            .translator
            .cloud_api_keys
            .get(&format!("{provider}_api_key"))
            .cloned()
            .unwrap_or_default()
    };
    let preview_guard = match provider {
        _ if previewing => ActionGuard::disabled("Wait for the current preview to finish"),
        "Pocket TTS" if pocket.as_ref().is_none_or(|p| p.validate().is_err()) => {
            ActionGuard::disabled("Set up Pocket TTS and choose a matching voice first")
        }
        "unavailable" => {
            ActionGuard::disabled("This engine has no synthesis backend in this build")
        }
        "openai" | "elevenlabs" if preview_key.trim().is_empty() => {
            ActionGuard::disabled(format!("Set the {provider} API key first"))
        }
        "openai" | "elevenlabs"
            if tts.cloud_voice.trim().is_empty() || tts.cloud_model.trim().is_empty() =>
        {
            ActionGuard::disabled("Choose a model and voice first")
        }
        _ => ActionGuard::check(
            !app.s2s_test_input.read(cx).value().trim().is_empty(),
            format!("Preview with {provider}"),
            "Enter a preview sentence first",
        ),
    };
    let preview_voice = if provider == "system" {
        tts.system_voice.clone()
    } else if provider == "elevenlabs" {
        tts.cloud_voice
            .split_once('(')
            .map(|(_, id)| id.trim_end_matches(')'))
            .unwrap_or(&tts.cloud_voice)
            .to_owned()
    } else {
        tts.cloud_voice.clone()
    };
    let preview_model = tts.cloud_model.clone();
    let speed = if primary || pocket.is_some() {
        s2s.speed
    } else {
        tts.speaking_speed
    };
    let device = s2s.output_device.clone();
    let ready = preview_guard.enabled;
    (
        guarded_btn(
            t,
            "tts-test-voice",
            primary,
            preview_guard,
            cx.listener(move |this, _, _, cx| {
                let phrase = this.s2s_test_input.read(cx).value().to_string();
                let st = this.state.clone();
                let rt = {
                    let mut s = st.lock();
                    if s.voice_preview_running {
                        return;
                    }
                    s.voice_preview_running = true;
                    s.last_s2s_spoken = Some(phrase.clone());
                    s.last_s2s_status = format!("Previewing {provider}...");
                    s.notify_ui();
                    s.tokio_rt.clone()
                };
                let (key, voice, model, out_dev) = (
                    preview_key.clone(),
                    preview_voice.clone(),
                    preview_model.clone(),
                    device.clone(),
                );
                let eng_label = provider;
                let pocket = pocket.clone();
                rt.spawn(async move {
                    let result = if let Some(pocket) = pocket {
                        pocket.speak(&phrase, speed, out_dev).await
                    } else {
                        st_tts::preview_voice(
                            provider, &key, &phrase, &voice, &model, speed, out_dev,
                        )
                        .await
                    };
                    let mut s = st.lock();
                    s.voice_preview_running = false;
                    match result {
                        Ok(()) => {
                            s.last_s2s_status = "Preview finished".into();
                            s.set_notice(
                                InfoSeverity::Success,
                                format!("Voice preview finished ({eng_label})."),
                            );
                            s.notify_ui();
                        }
                        Err(e) => {
                            s.last_s2s_status = "Preview failed".into();
                            s.set_notice(
                                InfoSeverity::Error,
                                format!("Voice preview failed ({eng_label}): {e}"),
                            );
                            s.notify_ui();
                        }
                    }
                });
                cx.notify();
            }),
        ),
        ready,
    )
}
