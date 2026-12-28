mod actions;
mod engines;
mod kokoro_ui;
mod languages;
mod models;
mod phonemizer_ui;
mod piper_ui;
mod pocket;
mod preview;

pub(crate) use actions::{read_cached_tts_listings, refresh_tts_listing};
use engines::{EngineContext, render_engine_body};
pub use languages::effective_languages_for_tts_profile;
use models::render_tts_models_card;
pub(in crate::pages) use preview::{
    effective_preview_lang, render_voice_preview_lang_picker, sync_preview_text,
};

use super::proxy::prx_row;
use super::{preview_button_for, render_voice_preview_transport};
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::settings_search::Locate;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;
pub(super) fn mutate_selected_tts(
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
    s.invalidate_voice_preview();
}

pub(super) fn selected_tts_profile_snapshot(
    s: &crate::state::AppState,
) -> Option<st_core::TtsProfile> {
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
    let reload_tts_inputs = {
        let mut s = app.state.lock();
        std::mem::take(&mut s.pending_tts_profile_inputs_reload)
    };
    if reload_tts_inputs {
        app.load_selected_settings_profiles_into_inputs(cx);
    }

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
        let kokoro_sel_id = sel_opt
            .as_ref()
            .filter(|p| p.engine == st_core::TtsBackendTab::Kokoro && !p.model_id.trim().is_empty())
            .map(|p| p.model_id.as_str())
            .unwrap_or(st_core::TtsBackendTab::Kokoro.default_model_id());
        let kokoro_ok = s
            .registry
            .get(kokoro_sel_id)
            .map(|m| m.state.is_ready())
            .unwrap_or(false)
            || s.registry
                .list_matching(|spec| {
                    spec.kind == st_core::ModelKind::Tts
                        && spec.runtime == st_core::ModelRuntime::OnnxKokoroTts
                })
                .iter()
                .any(|m| m.state.is_ready());
        let piper_sel_id = sel_opt
            .as_ref()
            .filter(|p| p.engine == st_core::TtsBackendTab::Piper && !p.model_id.trim().is_empty())
            .map(|p| p.model_id.as_str())
            .unwrap_or(st_core::TtsBackendTab::Piper.default_model_id());
        let piper_ok = s
            .registry
            .get(piper_sel_id)
            .map(|m| m.state.is_ready())
            .unwrap_or(false)
            || s.registry
                .list_matching(|spec| {
                    spec.kind == st_core::ModelKind::Tts
                        && spec.runtime == st_core::ModelRuntime::OnnxPiperTts
                })
                .iter()
                .any(|m| m.state.is_ready());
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
                refresh_tts_listing(this, target, false);
                this.tts_model_search_input
                    .update(cx, |i, cx| i.set_value("", cx));
                this.tts_model_lang_search_input
                    .update(cx, |i, cx| i.set_value("", cx));
                let anim_cfg = {
                    let mut s = this.state.lock();
                    s.settings_tts_tab = target;
                    s.tts_models_table_page = 0;
                    s.tts_model_lang_page = 0;
                    s.tts_model_lang_filter = "all".into();
                    s.tts_preview_lang = "auto".into();
                    s.invalidate_voice_preview();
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
    sync_preview_text(app, &tts, tab, selected_prof_opt.as_ref(), cx);
    let preview_lang_picker =
        render_voice_preview_lang_picker(app, t, tab, selected_prof_opt.as_ref(), cx);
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
    let bound_model_id = selected_prof_opt
        .as_ref()
        .map(|p| p.model_id.as_str())
        .filter(|id| !id.trim().is_empty())
        .unwrap_or("");
    let (bound_model_label, bound_model_ready) = {
        let s = app.state.lock();
        let found = if !bound_model_id.is_empty() {
            s.registry.get(bound_model_id)
        } else if has_tab_profile && tab == st_core::TtsBackendTab::Pocket {
            s.registry.get(&format!("pocket-{}", tts.pocket_model))
        } else {
            None
        };
        match found {
            Some(m) => (m.spec.display_name.clone(), m.state.is_ready()),
            None if !bound_model_id.is_empty() => (bound_model_id.to_string(), false),
            None => (String::new(), false),
        }
    };
    let (vp_running, vp_playing, vp_rem_ms) = {
        let s = app.state.lock();
        let dur = if s.voice_preview.duration_ms > 0 {
            s.voice_preview.duration_ms
        } else {
            s.voice_preview.player.duration_ms()
        };
        let pos = s.voice_preview.player.position_ms().min(dur);
        (
            s.voice_preview_running,
            s.voice_preview.player.is_playing(),
            dur.saturating_sub(pos),
        )
    };
    let preview_badge_bg = if vp_running || vp_playing {
        rgba(0x22d3ee22)
    } else if preview_ready {
        t.success_bg
    } else {
        t.bg_control
    };
    let preview_badge_fg = if vp_running || vp_playing {
        t.accent
    } else if preview_ready {
        t.success
    } else {
        t.text_muted
    };
    let preview_badge_label = if vp_running {
        "Synthesizing…".to_string()
    } else if vp_playing {
        format!("Playing · {:.1}s left", vp_rem_ms as f64 / 1000.0)
    } else if preview_ready {
        "Ready to test".to_string()
    } else {
        "Unavailable".to_string()
    };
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
        "kokoro" => {
            if !onnx_ready {
                Some("Install ONNX Runtime above before testing Kokoro-ONNX.")
            } else if !bound_model_ready && !kokoro_ready {
                Some("Download a Kokoro-ONNX model in Models & Weights above before testing.")
            } else {
                None
            }
        }
        "piper" => {
            if !onnx_ready {
                Some("Install ONNX Runtime above before testing Piper-TTS.")
            } else if !bound_model_ready {
                Some("Download the selected Piper voice in Models & Weights above before testing.")
            } else {
                None
            }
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
                    preview_badge_bg,
                    preview_badge_fg,
                    preview_badge_label,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .flex_wrap()
                .when_some(preview_lang_picker, |row, picker| row.child(picker))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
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
                        .child(if vp_running {
                            "Synthesizing…"
                        } else {
                            "Test voice"
                        }),
                ),
        )
        .child(render_voice_preview_transport(app, t, true, cx))
        .when_some(preview_note, |d, note| {
            d.child(div().text_xs().text_color(t.text_muted).child(note))
        });
    actions::request_voice_info(app, bound_model_id, bound_model_ready);
    let (runtime_body, voice_body) = render_engine_body(
        app,
        t,
        EngineContext {
            engine,
            tts: &tts,
            selected_prof: selected_prof_opt.as_ref(),
            has_tab_profile,
            bound_model_id,
            onnx_ready,
            kokoro_ready,
            piper_ready,
            has_el_key,
            has_oai_key,
        },
        cx,
    );
    let models_card = render_tts_models_card(app, t, tab, has_tab_profile, bound_model_id, cx);
    let languages_card =
        languages::render_tts_languages_card(app, t, tab, selected_prof_opt.as_ref(), cx);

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
                                                            s.tts_model_lang_page = 0;
                                                            s.tts_preview_lang = "auto".into();
                                                            s.invalidate_voice_preview();
                                                            s.pending_tts_profile_inputs_reload =
                                                                true;
                                                            let _ = s.profiles.set_active_tts(&pid);
                                                            s.sync_active_tts_to_config();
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
                    .when(
                        matches!(
                            tab,
                            st_core::TtsBackendTab::Pocket
                                | st_core::TtsBackendTab::Kokoro
                                | st_core::TtsBackendTab::Piper
                        ),
                        |d| {
                            let has_model = !bound_model_label.is_empty();
                            let disp = if has_model {
                                bound_model_label.clone()
                            } else {
                                "No model selected — choose one in Models & Weights below".into()
                            };
                            d.child(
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
                                            .child("Selected model:"),
                                    )
                                    .child(
                                        div()
                                            .debug_selector(|| "tts-prof-selected-model".into())
                                            .px(px(10.0))
                                            .py(px(5.0))
                                            .rounded(px(5.0))
                                            .bg(t.bg_input)
                                            .border_1()
                                            .border_color(t.border_subtle)
                                            .text_xs()
                                            .text_color(if has_model {
                                                t.text_primary
                                            } else {
                                                t.text_muted
                                            })
                                            .child(disp),
                                    )
                                    .child(if !has_model {
                                        badge(t.bg_control, t.text_muted, "Unselected")
                                    } else if bound_model_ready {
                                        badge(t.success_bg, t.success, "Installed")
                                    } else {
                                        badge(rgba(0xf59e0b24), t.warning, "Not downloaded")
                                    }),
                            )
                        },
                    )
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
        // Local TTS Models & Weights downloader (Pocket, Kokoro-ONNX & Piper-TTS — matching STT)
        .when_some(models_card, |d, card| d.child(card))
        // Per-profile supported languages table (matching STT)
        .child(languages_card)
        // Selected engine's voice & synthesis parameters (directly above Voice Preview)
        .child(voice_body)
        // Consistent Voice Preview anchored at the very bottom beneath the active tab's voice settings
        .child(shared_preview_card)
}
