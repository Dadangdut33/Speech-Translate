use super::super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{AsrEngineProfile, VoicePreprocessingConfig, VoicePreprocessingPreset};
use std::sync::Arc;

pub(super) fn render_preprocessing_and_diarization(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    has_tab_profile: bool,
    selected_prof: &AsrEngineProfile,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Per-ASR Profile Voice Preprocessing Card (applies live & in batch!)
        .when(has_tab_profile, |outer| outer.child({
            let pp = selected_prof.preprocessing.clone();
            let sel_pp_id = selected_prof.id.clone();
            let sel_pp_name = selected_prof.name.clone();
            let mut preset_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
            for preset in VoicePreprocessingPreset::all() {
                let p_val = *preset;
                let preset_id = sel_pp_id.clone();
                let is_match = pp == VoicePreprocessingConfig::from_preset(p_val);
                preset_row = preset_row.child(
                    fluent_btn(t, is_match)
                        .id(SharedString::from(format!("asr-pp-preset-{p_val:?}")))
                        .h(px(24.0))
                        .px(px(9.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == preset_id) {
                                p.preprocessing = VoicePreprocessingConfig::from_preset(p_val);
                            }
                            s.sync_live_audio_preprocessing();
                            s.save_all();
                            cx.notify();
                        }))
                        .child(p_val.label()),
                );
            }
            let pp_id_en = sel_pp_id.clone();
            let pp_id_hp = sel_pp_id.clone();
            let pp_id_ns = sel_pp_id.clone();
            let pp_id_agc = sel_pp_id.clone();
            let pp_id_gain = sel_pp_id.clone();
            let pp_id_hphz = sel_pp_id.clone();
            let pp_id_nss = sel_pp_id.clone();
            let pp_id_thr = sel_pp_id.clone();
            let pp_id_vadp = sel_pp_id.clone();
            let pp_id_tgt = sel_pp_id.clone();
            let pp_id_ms = sel_pp_id.clone();
            let pp_id_sil = sel_pp_id.clone();
            let pp_id_max = sel_pp_id.clone();

            group_box(t).locate(app,t,"preprocessing")
                .flex()
                .flex_col()
                .gap(px(9.0))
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
                                .gap(px(7.0))
                                .child(fluent_icon("waveform", 14.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("Voice Preprocessing · {sel_pp_name}")),
                                ),
                        )
                        .child(
                            div()
                                .id("asr-pp-enable")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_en) {
                                        p.preprocessing.enabled = !p.preprocessing.enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_switch(t, pp.enabled)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Saved independently per ASR profile. Cleans mic rumble, background noise, and loudness before VAD and transcription (changes apply immediately to live monitoring and capture)."),
                )
                .child(preset_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .flex_wrap()
                        .when(!pp.enabled, |d| d.opacity(0.45))
                        .child(
                            div()
                                .id("asr-pp-hp-cb")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_hp) {
                                        p.preprocessing.high_pass_enabled = !p.preprocessing.high_pass_enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, pp.high_pass_enabled, "High-pass rumble filter")),
                        )
                        .child(
                            div()
                                .id("asr-pp-ns-cb")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_ns) {
                                        p.preprocessing.noise_suppression_enabled = !p.preprocessing.noise_suppression_enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, pp.noise_suppression_enabled, "Auto noise removal")),
                        )
                        .child(
                            div()
                                .id("asr-pp-agc-cb")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_agc) {
                                        p.preprocessing.auto_gain_enabled = !p.preprocessing.auto_gain_enabled;
                                    }
                                    s.sync_live_audio_preprocessing();
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, pp.auto_gain_enabled, "Auto gain (AGC)")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .when(!pp.enabled, |d| d.opacity(0.45))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Voice threshold (gate):"))
                                .child(fluent_slider(
                                    "asr-pp-thr-sl",
                                    t,
                                    ((pp.voice_threshold_db + 65.0) / 50.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_thr) {
                                            p.preprocessing.voice_threshold_db = (-65.0 + *v * 50.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} dB", pp.voice_threshold_db))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Noise removal strength:"))
                                .child(fluent_slider(
                                    "asr-pp-ns-sl",
                                    t,
                                    pp.noise_suppression_strength.clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_nss) {
                                            p.preprocessing.noise_suppression_strength = (*v * 100.0).round() / 100.0;
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", pp.noise_suppression_strength * 100.0))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Input preamp gain:"))
                                .child(fluent_slider(
                                    "asr-pp-gain-sl",
                                    t,
                                    ((pp.input_gain_db + 12.0) / 30.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_gain) {
                                            p.preprocessing.input_gain_db = (-12.0 + *v * 30.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:+.0} dB", pp.input_gain_db))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("High-pass cutoff:"))
                                .child(fluent_slider(
                                    "asr-pp-hp-sl",
                                    t,
                                    ((pp.high_pass_hz - 40.0) / 210.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_hphz) {
                                            p.preprocessing.high_pass_hz = (40.0 + *v * 210.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} Hz", pp.high_pass_hz))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("VAD sensitivity:"))
                                .child(fluent_slider(
                                    "asr-pp-vadp-sl",
                                    t,
                                    ((pp.vad_threshold - 0.15) / 0.80).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_vadp) {
                                            p.preprocessing.vad_threshold = ((0.15 + *v * 0.80) * 100.0).round() / 100.0;
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", pp.vad_threshold))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("AGC target level:"))
                                .child(fluent_slider(
                                    "asr-pp-tgt-sl",
                                    t,
                                    ((pp.target_rms_db + 32.0) / 20.0).clamp(0.0, 1.0),
                                    cx.listener(move |this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pp_id_tgt) {
                                            p.preprocessing.target_rms_db = (-32.0 + *v * 20.0).round();
                                        }
                                        s.sync_live_audio_preprocessing();
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(52.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} dB", pp.target_rms_db))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Min speech:"))
                                .child(combo_trigger(t, format!("{} ms", pp.min_speech_ms), false)
                                    .id("asr-pp-ms-cb")
                                    .w(px(94.0))
                                    .h(px(26.0))
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = pp.min_speech_ms;
                                        let opts = [120u32, 180, 220, 250, 300, 400, 600]
                                            .into_iter()
                                            .map(|v| DropdownOption::simple(v.to_string(), format!("{v} ms"), v == cur))
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let pid = pp_id_ms.clone();
                                        DropdownPopupWindow::open(st, DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                            width: 130.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(ms) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid) {
                                                        p.preprocessing.min_speech_ms = ms;
                                                    }
                                                    s.sync_live_audio_preprocessing();
                                                    s.save_all();
                                                }
                                            }),
                                        }, cx);
                                    }))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("End silence:"))
                                .child(combo_trigger(t, format!("{} ms", pp.min_silence_ms), false)
                                    .id("asr-pp-sil-cb")
                                    .w(px(94.0))
                                    .h(px(26.0))
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = pp.min_silence_ms;
                                        let opts = [200u32, 280, 340, 380, 450, 600, 850]
                                            .into_iter()
                                            .map(|v| DropdownOption::simple(v.to_string(), format!("{v} ms"), v == cur))
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let pid = pp_id_sil.clone();
                                        DropdownPopupWindow::open(st, DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                            width: 130.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(ms) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid) {
                                                        p.preprocessing.min_silence_ms = ms;
                                                    }
                                                    s.sync_live_audio_preprocessing();
                                                    s.save_all();
                                                }
                                            }),
                                        }, cx);
                                    }))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Max live chunk:"))
                                .child(combo_trigger(t, format!("{} s", pp.max_segment_secs), false)
                                    .id("asr-pp-max-cb")
                                    .w(px(80.0))
                                    .h(px(26.0))
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = pp.max_segment_secs;
                                        let opts = [2u32, 3, 4, 5, 6, 8, 10]
                                            .into_iter()
                                            .map(|v| DropdownOption::simple(v.to_string(), format!("{v} s"), v == cur))
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let pid = pp_id_max.clone();
                                        DropdownPopupWindow::open(st, DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 110.0),
                                            width: 110.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(sec) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == pid) {
                                                        p.preprocessing.max_segment_secs = sec;
                                                    }
                                                    s.sync_live_audio_preprocessing();
                                                    s.save_all();
                                                }
                                            }),
                                        }, cx);
                                    }))),
                        ),
                )
        })
        // Per-ASR Profile Speaker Diarization Tuning Card (applies live & in batch!)
        .when(has_tab_profile, |outer| outer.child({
            let diar_cfg = selected_prof.diarization.clone();
            let diar_enabled = selected_prof.enable_diarization;
            let diar_prof_id_en = selected_prof.id.clone();
            let diar_prof_id_method = selected_prof.id.clone();
            let diar_prof_id_exp = selected_prof.id.clone();
            let diar_prof_name = selected_prof.name.clone();
            let pyannote_ready = {
                let s = app.state.lock();
                s.onnx_runtime_ready()
                    && st_asr::helpers::has_helper_model(&s.registry, st_asr::helpers::PYANNOTE)
            };
            let method_hint = match diar_cfg.method {
                st_core::DiarizationMethod::Auto if pyannote_ready => {
                    "Pyannote neural turn detection + Formant & Pitch voiceprint (Pyannote ready)."
                }
                st_core::DiarizationMethod::Auto => {
                    "Formant & Pitch voiceprint active now. Automatically adds Pyannote turns if installed above."
                }
                other => other.description(),
            };
            group_box(t).locate(app,t,"speaker-diarization")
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
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .child(fluent_icon("users", 14.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Speaker Diarization (Live & Batch)"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(badge(
                                    t.bg_control,
                                    t.text_secondary,
                                    format!("Profile: {diar_prof_name}"),
                                ))
                                .child(
                                    div()
                                        .id("asr-diar-enable-sw")
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(p) = s
                                                .profiles
                                                .asr_profiles
                                                .iter_mut()
                                                .find(|x| x.id == diar_prof_id_en)
                                            {
                                                p.enable_diarization = !p.enable_diarization;
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(fluent_switch(t, diar_enabled)),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Tags each transcription segment by voice signature for this ASR profile."),
                )
                .child(
                    div()
                        .debug_selector(|| "asr-diar-method-toggle".into())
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
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Method:"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .p(px(2.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_input)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .children(st_core::DiarizationMethod::ALL.into_iter().map(
                                            |method| {
                                                let active = diar_cfg.method == method;
                                                let pid = diar_prof_id_method.clone();
                                                with_fluent_tooltip(
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "asr-diar-method-{}",
                                                            method.short_label().to_lowercase()
                                                        )))
                                                        .px(px(10.0))
                                                        .py(px(4.0))
                                                        .rounded(px(4.5))
                                                        .cursor_pointer()
                                                        .text_xs()
                                                        .font_weight(if active {
                                                            FontWeight::SEMIBOLD
                                                        } else {
                                                            FontWeight::NORMAL
                                                        })
                                                        .bg(if active {
                                                            t.accent.opacity(0.16)
                                                        } else {
                                                            rgba(0x00000000)
                                                        })
                                                        .border_1()
                                                        .border_color(if active {
                                                            t.accent.opacity(0.55)
                                                        } else {
                                                            rgba(0x00000000)
                                                        })
                                                        .text_color(if active {
                                                            t.accent
                                                        } else {
                                                            t.text_secondary
                                                        })
                                                        .hover(move |s| {
                                                            if active {
                                                                s
                                                            } else {
                                                                s.bg(t.bg_control_hover)
                                                                    .text_color(t.text_primary)
                                                            }
                                                        })
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            let mut s = this.state.lock();
                                                            if let Some(p) = s
                                                                .profiles
                                                                .asr_profiles
                                                                .iter_mut()
                                                                .find(|x| x.id == pid)
                                                            {
                                                                p.diarization.method = method;
                                                            }
                                                            s.save_all();
                                                            cx.notify();
                                                        }))
                                                        .child(method.label()),
                                                    t,
                                                    method.description(),
                                                    false,
                                                )
                                            },
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(method_hint),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(t.text_secondary)
                                                .child("Max speakers:"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .child(format!(
                                                    "Min {} · Max {}",
                                                    st_core::DiarizationConfig::MIN_MAX_SPEAKERS,
                                                    st_core::DiarizationConfig::MAX_MAX_SPEAKERS
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .debug_selector(|| "asr-diar-max-spin".into())
                                        .child(app.asr_diar_max_speakers_spin.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(t.text_secondary)
                                                .child("Sensitivity:"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .child(format!(
                                                    "Min {:.2} · Max {:.2}",
                                                    st_core::DiarizationConfig::MIN_SENSITIVITY,
                                                    st_core::DiarizationConfig::MAX_SENSITIVITY
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .debug_selector(|| "asr-diar-sens-spin".into())
                                        .child(app.asr_diar_sensitivity_spin.clone()),
                                ),
                        )
                        .child(
                            div()
                                .id("asr-diar-export-lbl")
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(p) = s
                                        .profiles
                                        .asr_profiles
                                        .iter_mut()
                                        .find(|x| x.id == diar_prof_id_exp)
                                    {
                                        p.diarization.include_labels_in_export =
                                            !p.diarization.include_labels_in_export;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(
                                    t,
                                    diar_cfg.include_labels_in_export,
                                    "Include speaker labels in exports",
                                )),
                        ),
                )
        })))
}
