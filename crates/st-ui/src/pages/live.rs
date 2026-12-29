mod drawer;
mod meter;

use drawer::{DrawerCtx, render_live_drawer};
use meter::{MeterCtx, render_audio_meter};

use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::state::SettingsSection;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::AudioCaptureMode;
use std::sync::Arc;

/// Primary Transcribe workspace:
/// - True OS-window searchable ComboBox popups (`DropdownPopupWindow`, never clipped!)
/// - Per-method languages: From = active ASR model's supported languages; To = active Translator's supported languages
/// - Draggable top/bottom split-pane resizer persisted in SQLite
/// - Precondition `ActionGuard` disabled states & explanatory tooltips
pub fn render_transcribe_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        is_recording,
        is_warming_model,
        is_paused,
        is_monitoring,
        meter_expanded,
        live_stage,
        live_queue_depth,
        live_last_inf_ms,
        capture_mode,
        active_asr,
        ready_asr_profiles,
        active_tl_id,
        active_tl_label,
        tl_entries,
        src_langs,
        tgt_langs,
        src_lang,
        tgt_lang,
        src_disp,
        tgt_disp,
        show_flags,
        show_codes,
        mic_dev_lbl,
        mic_dev_opts,
        spk_dev_lbl,
        spk_dev_opts,
        segments,
        partial_text,
        partial_tl,
        translate_predictions,
        max_visible_segs,
        max_words_per_line,
        true_live_on,
        stream_interval_ms,
        speakers,
        editing_speaker_id,
        enable_translate,
        s2s_on,
        s2s_source,
        s2s_prof_label,
        s2s_prof_opts,
        s2s_voice,
        s2s_dest,
        s2s_out_opts,
        s2s_status,
        vad_on,
        vad_overridden,
        align_on,
        align_overridden,
        diarize_on,
        diarize_overridden,
        any_rt_override,
        split_ratio,
        capture_guards,
        mut metrics,
        meter_source_name,
        meter_src_opts,
        meter_mode,
    ) = {
        let s = app.state.lock();
        let active_h = s.capture_handle.as_ref().or(s.monitor_handle.as_ref());
        let m = active_h.map(|h| *h.metrics.lock()).unwrap_or_default();
        let eff_meter_mode = s
            .meter_source_override
            .as_ref()
            .map(|(mode, _)| *mode)
            .unwrap_or(s.config.capture_mode);
        let meter_src = active_h.map(|h| h.device_name.clone()).unwrap_or_else(|| {
            if let Some((_, ref name)) = s.meter_source_override {
                name.clone()
            } else {
                match s.config.capture_mode {
                    AudioCaptureMode::Both => "Mic + Speaker".into(),
                    AudioCaptureMode::Microphone => s
                        .config
                        .audio
                        .preferred_mic_device
                        .clone()
                        .unwrap_or_else(|| "Follow capture (Mic)".into()),
                    AudioCaptureMode::SystemLoopback => s
                        .config
                        .audio
                        .preferred_loopback_device
                        .clone()
                        .unwrap_or_else(|| "Follow capture (Speaker)".into()),
                }
            }
        });
        let mut meter_opts = vec![DropdownOption::with_icon(
            "__follow__",
            "Follow active capture source",
            "refresh",
            s.meter_source_override.is_none(),
        )];
        for d in &s.audio_devices {
            let (dm, icon, tag) = match d.kind {
                st_audio::AudioDeviceKind::Microphone => {
                    (AudioCaptureMode::Microphone, "mic", "Mic")
                }
                st_audio::AudioDeviceKind::SystemLoopback => {
                    (AudioCaptureMode::SystemLoopback, "speaker", "Speaker")
                }
                st_audio::AudioDeviceKind::Output => continue,
            };
            let key = format!("{tag}::{}", d.name);
            let selected = s
                .meter_source_override
                .as_ref()
                .map(|(m, n)| *m == dm && n == &d.name)
                .unwrap_or(false);
            meter_opts.push(DropdownOption::with_icon(
                key,
                format!("[{tag}] {}", d.name),
                icon,
                selected,
            ));
        }
        let (mic_lbl, mic_opts) = s.audio_device_dropdown(AudioCaptureMode::Microphone);
        let (spk_lbl, spk_opts) = s.audio_device_dropdown(AudioCaptureMode::SystemLoopback);
        let active_tts = s.profiles.active_tts();
        let tts_prof_lbl = active_tts
            .map(|p| p.dropdown_label())
            .unwrap_or_else(|| "No TTS profile".into());
        let tts_voice = active_tts
            .map(|p| p.active_voice().to_string())
            .unwrap_or_else(|| "None".into());
        let tts_opts: Vec<DropdownOption> = if s.profiles.tts_profiles.is_empty() {
            vec![DropdownOption::simple(
                "__open_tts_settings__",
                "Open Settings -> TTS / S2S to add a profile",
                false,
            )]
        } else {
            let aid = active_tts.map(|p| p.id.as_str()).unwrap_or("");
            s.profiles
                .tts_profiles
                .iter()
                .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == aid))
                .collect()
        };
        let tts_dest = s
            .config
            .s2s
            .output_device
            .clone()
            .unwrap_or_else(|| "System Default Output".into());
        let mut tts_out_opts = vec![DropdownOption::with_icon(
            "__default__",
            "System Default Output",
            "speaker",
            s.config.s2s.output_device.is_none(),
        )];
        for d in &s.audio_devices {
            if d.kind == st_audio::AudioDeviceKind::Output {
                tts_out_opts.push(DropdownOption::with_icon(
                    d.name.clone(),
                    d.name.clone(),
                    "speaker",
                    s.config.s2s.output_device.as_deref() == Some(d.name.as_str()),
                ));
            }
        }
        (
            s.is_recording,
            s.is_warming_model,
            s.is_paused,
            s.is_monitoring,
            s.config.audio_meter_expanded,
            s.live_stage.clone(),
            s.live_queue_depth,
            s.live_last_inference_ms,
            s.config.capture_mode,
            s.profiles.active_asr().cloned(),
            s.ready_asr_profiles(),
            s.profiles.active_translator_profile_id.clone(),
            s.active_translator_display(),
            s.translator_combobox_entries(),
            s.source_languages_for_active_asr(),
            s.target_languages_for_active_translator(),
            s.config.source_language.clone(),
            s.config.target_language.clone(),
            s.language_display(&s.config.source_language),
            s.language_display(&s.config.target_language),
            s.config.show_language_flags,
            s.config.show_language_codes,
            mic_lbl,
            mic_opts,
            spk_lbl,
            spk_opts,
            s.live_transcript.segments.clone(),
            s.live_partial_text.clone(),
            s.live_partial_translated.clone(),
            s.config.translate_predictions,
            s.config.main_max_visible_segments,
            s.config.main_max_words_per_line,
            s.config.true_live_streaming,
            st_core::config::stream_interval_ms(s.config.streaming_interval_ms),
            s.live_transcript.speakers.clone(),
            s.editing_speaker_id.clone(),
            s.config.enable_translate,
            s.config.s2s.enabled,
            s.config.s2s.speak_source,
            tts_prof_lbl,
            tts_opts,
            tts_voice,
            tts_dest,
            tts_out_opts,
            s.last_s2s_status.clone(),
            s.effective_vad(),
            s.runtime_asr_overrides.enable_vad.is_some(),
            s.effective_word_alignment(),
            s.runtime_asr_overrides.enable_forced_alignment.is_some(),
            s.effective_diarization(),
            s.runtime_asr_overrides.enable_diarization.is_some(),
            s.runtime_asr_overrides.has_any(),
            s.config.transcribe_split_ratio.clamp(0.20, 0.80),
            s.capture_guards(),
            m,
            meter_src,
            meter_opts,
            if s.is_recording {
                s.config.capture_mode
            } else {
                eff_meter_mode
            },
        )
    };

    let indicator = crate::overlay::SubtitleIndicator::current(&app.state.lock());
    let meter_active = is_recording || is_monitoring;
    if !meter_active && meter_mode == AudioCaptureMode::Both {
        metrics.input_db = Some([-90.; 2]);
    }
    let pp_cfg = active_asr
        .as_ref()
        .map(|a| a.preprocessing.clone())
        .unwrap_or_default();
    let (meter_status_lbl, meter_status_col) = audio_signal_status(
        metrics.rms_db,
        metrics.noise_floor_db,
        metrics.is_speech,
        is_paused,
        meter_active,
        t,
    );

    let asr_trigger_label = if ready_asr_profiles.is_empty() {
        "No ASR profile — open Settings".to_string()
    } else if let Some(ref active) = active_asr
        && ready_asr_profiles.iter().any(|p| p.id == active.id)
    {
        active.dropdown_label()
    } else {
        ready_asr_profiles[0].dropdown_label()
    };

    // Build option lists for OS-window ComboBox popups
    let asr_opts: Vec<DropdownOption> = if ready_asr_profiles.is_empty() {
        vec![DropdownOption::simple(
            "__open_asr_settings__",
            "Open Settings -> STT / ASR to add a profile",
            false,
        )]
    } else {
        let active_id = active_asr.as_ref().map(|a| a.id.as_str()).unwrap_or("");
        ready_asr_profiles
            .iter()
            .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == active_id))
            .collect()
    };
    let tl_opts: Vec<DropdownOption> = tl_entries
        .iter()
        .map(|(id, lbl)| DropdownOption::simple(id.clone(), lbl.clone(), *id == active_tl_id))
        .collect();
    let src_opts: Vec<DropdownOption> = src_langs
        .iter()
        .map(|l| {
            DropdownOption::language(
                l.code.clone(),
                l.name.clone(),
                show_flags,
                show_codes,
                src_lang.eq_ignore_ascii_case(&l.code),
            )
        })
        .collect();
    let tgt_opts: Vec<DropdownOption> = tgt_langs
        .iter()
        .map(|l| {
            DropdownOption::language(
                l.code.clone(),
                l.name.clone(),
                show_flags,
                show_codes,
                tgt_lang.eq_ignore_ascii_case(&l.code),
            )
        })
        .collect();

    let src_count = src_langs.iter().filter(|l| l.code != "auto").count();
    let tgt_count = tgt_opts.len();

    // ---- Action Guards ----
    let [mic_guard, spk_guard, both_guard] = capture_guards;
    let run_guard = match capture_mode {
        AudioCaptureMode::Microphone => mic_guard,
        AudioCaptureMode::SystemLoopback => spk_guard,
        AudioCaptureMode::Both => both_guard,
    };

    let clear_guard = ActionGuard::check(
        !segments.is_empty() || partial_text.is_some(),
        "Clear current live transcript & subtitles",
        "Transcript is already empty",
    );

    let swap_guard = ActionGuard::check(
        enable_translate
            && src_lang != "auto"
            && src_langs
                .iter()
                .any(|l| l.code.eq_ignore_ascii_case(&tgt_lang))
            && tgt_langs
                .iter()
                .any(|l| l.code.eq_ignore_ascii_case(&src_lang)),
        "Swap Source and Target languages",
        if !enable_translate {
            "Translation is off (ASR-only mode)"
        } else if src_lang == "auto" {
            "Select a source language to swap"
        } else {
            "The model or translator does not support this language pair in reverse"
        },
    );

    // ---- Top & Bottom text panels (chronological: oldest top -> newest bottom, live prediction at very bottom!) ----
    // A new source row must not push the last completed translation off screen.
    let source_start = if max_visible_segs == 0 {
        0
    } else {
        segments.len().saturating_sub(max_visible_segs)
    };
    let translated_count = segments
        .iter()
        .filter(|seg| seg.translated_text.is_some())
        .count();
    let translation_start = if max_visible_segs == 0 || !enable_translate {
        source_start
    } else {
        segments
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, seg)| seg.translated_text.is_some())
            .take(max_visible_segs)
            .last()
            .map_or(source_start, |(i, _)| i)
    };
    let start = source_start.min(translation_start);
    let visible_slice = &segments[start..];
    let scroll_sig = (
        segments.len(),
        translated_count,
        partial_text.as_ref().map(|x| x.len()).unwrap_or(0),
        partial_tl.as_ref().map(|x| x.len()).unwrap_or(0),
    );
    if scroll_sig != app.live_last_scroll_sig {
        app.live_last_scroll_sig = scroll_sig;
        app.live_orig_scroll_handle.scroll_to_bottom();
        app.live_tl_scroll_handle.scroll_to_bottom();
    }

    let mut orig_content = div().flex().flex_col().gap(px(6.0));
    let mut tl_content = div().flex().flex_col().gap(px(6.0));

    if visible_slice.is_empty() && partial_text.is_none() {
        orig_content = orig_content.child(div().text_xs().text_color(t.text_muted).child(
            if is_recording {
                "Waiting for speech…"
            } else {
                "Choose the microphone, speaker or Both to start transcription."
            },
        ));
        tl_content = tl_content.child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child("Translation result will appear here..."),
        );
    } else {
        for (index, seg) in visible_slice.iter().enumerate() {
            let index = start + index;
            if index < source_start && seg.translated_text.is_none() {
                continue;
            }
            let speaker_meta = seg.speaker_id.as_ref().map(|sid| {
                let sp = speakers.iter().find(|x| &x.id == sid);
                let name = sp
                    .map(|x| x.display_name.clone())
                    .unwrap_or_else(|| sid.clone());
                let col = sp
                    .map(|x| parse_hex_color(&x.color_hex, t.accent))
                    .unwrap_or(t.accent);
                (name, col)
            });

            let source_badge = |row: Div| {
                row.when_some(seg.input_label(), |d, name| {
                    let col = if name == "Mic" { t.accent } else { t.success };
                    d.child(badge(col.opacity(0.14), col, name))
                })
            };
            let mut orig_row = source_badge(div())
                .flex()
                .items_start()
                .gap(px(8.0))
                .when_some(speaker_meta.as_ref(), |d, (_, col)| {
                    d.pl(px(8.0)).border_l_2().border_color(*col)
                });
            if let Some((ref name, col)) = speaker_meta {
                orig_row = orig_row.child(badge(Rgba { a: 0.20, ..col }, col, name.clone()));
            }
            orig_row = orig_row.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_sm()
                    .text_color(t.text_primary)
                    .child(st_core::wrap_words(&seg.text, max_words_per_line)),
            );
            if index >= source_start {
                orig_content = orig_content.child(orig_row);
            }

            if index >= translation_start
                && let Some(tl) = &seg.translated_text
            {
                let mut tl_row = source_badge(div())
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .when_some(speaker_meta.as_ref(), |d, (_, col)| {
                        d.pl(px(8.0)).border_l_2().border_color(*col)
                    });
                if let Some((name, col)) = speaker_meta {
                    tl_row = tl_row.child(badge(Rgba { a: 0.20, ..col }, col, name));
                }
                tl_row = tl_row.child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_sm()
                        .text_color(t.accent)
                        .child(st_core::wrap_words(tl, max_words_per_line)),
                );
                tl_content = tl_content.child(tl_row);
            }
        }
        if let Some(ref p_txt) = partial_text {
            orig_content = orig_content.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .pl(px(8.0))
                    .border_l_2()
                    .border_color(t.accent)
                    .child(badge(rgba(0x22d3ee22), t.accent, "LIVE"))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_sm()
                            .italic()
                            .text_color(t.text_secondary)
                            .child(st_core::wrap_words(p_txt, max_words_per_line)),
                    ),
            );
            if enable_translate {
                tl_content = tl_content.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .pl(px(8.0))
                        .border_l_2()
                        .border_color(rgba(0x22d3ee66))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_sm()
                                .italic()
                                .text_color(t.text_muted)
                                .child(st_core::wrap_words(
                                    partial_tl.as_deref().unwrap_or(if translate_predictions {
                                        "Waiting for a translation preview…"
                                    } else {
                                        "Translation follows the completed utterance."
                                    }),
                                    max_words_per_line,
                                )),
                        ),
                );
            }
        }
    }

    let top_weight = split_ratio;
    let bot_weight = (1.0 - split_ratio).max(0.20);
    let dragging_split = app.dragging_split;
    let drawer_pinned = app.live_drawer_pinned;
    let side_drawer = render_live_drawer(
        app,
        t,
        DrawerCtx {
            align_on,
            align_overridden,
            any_rt_override,
            diarize_on,
            diarize_overridden,
            editing_speaker_id: &editing_speaker_id,
            enable_translate,
            live_last_inf_ms,
            s2s_dest: &s2s_dest,
            s2s_on,
            s2s_out_opts: &s2s_out_opts,
            s2s_prof_label: &s2s_prof_label,
            s2s_prof_opts: &s2s_prof_opts,
            s2s_source,
            s2s_status: &s2s_status,
            s2s_voice: &s2s_voice,
            segments: &segments,
            speakers: &speakers,
            stream_interval_ms,
            tgt_lang: &tgt_lang,
            true_live_on,
            vad_on,
            vad_overridden,
        },
        cx,
    );
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        // Row 1: Compact icon toolbar + ASR ComboBox + Translator ComboBox + Refresh
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().flex().items_center().flex_shrink_0().bg(t.bg_input).rounded(px(7.))
                    .border_1().border_color(t.border_subtle).p(px(2.)).gap(px(2.))
                    .children([
                        ("tb-mic","mic","Mic",AudioCaptureMode::Microphone),
                        ("tb-spk","speaker","Speaker",AudioCaptureMode::SystemLoopback),
                        ("tb-both","mic-speaker","Both",AudioCaptureMode::Both),
                    ].into_iter().map(|(id,icon,label,mode)| {
                        let active = capture_mode == mode;
                        let guard = ActionGuard::check(!is_recording || active,
                            format!("Select {label} as the input, then press Start"),
                            "Stop transcription before changing inputs");
                        let color=if active {t.accent_text} else if guard.enabled {t.text_primary} else {t.text_muted};
                        guarded_btn(t,id,active,guard,cx.listener(move |a,_,_,cx| {
                            let mut s = a.state.lock();
                            if s.is_recording {return;}
                            s.config.capture_mode = mode;
                            s.mark_save_dirty();
                            s.notify_ui();
                            drop(s);
                            cx.notify();
                        }))
                            .debug_selector(move || id.into())
                            .h(px(28.)).px(px(8.)).gap(px(5.)).border_0()
                            .when(!active,|el|el.bg(gpui::transparent_black()))
                            .child(fluent_icon(icon,15.,color))
                            .child(label)
                    })))
                .child(guarded_btn(t,"tb-run",true,run_guard,
                    cx.listener(move |a,_,_,cx|a.request_capture(capture_mode,cx)))
                    .gap(px(5.)).child(fluent_icon(if is_recording {"stop"} else {"play"},15.,t.accent_text))
                    .child(if is_warming_model { "Cancel" } else if is_recording { "Stop" } else { "Start" }))
                .child(guarded_icon_btn(
                    t,
                    "tb-pause",
                    if is_paused { "play" } else { "pause" },
                    is_paused,
                    ActionGuard::check(
                        is_recording && !is_warming_model,
                        if is_paused {
                            "Resume live capture (keep current session)"
                        } else {
                            "Pause live capture without ending session"
                        },
                        if is_warming_model {
                            "Wait for model warm-up to finish"
                        } else {
                            "Start transcription before pausing"
                        },
                    ),
                    cx.listener(|this, _, _, cx| {
                        this.toggle_live_pause(cx);
                    }),
                ))
                .child(crate::dictation::controls(t,&app.state,false))
                .child(guarded_icon_btn(
                    t,
                    "tb-overlay",
                    "overlay",
                    indicator.open,
                    ActionGuard::ready(format!("{} floating subtitles · {}",if indicator.open {"Focus"} else {"Open"},indicator.label)),
                    cx.listener(|this, _, _, cx| {
                        let mode = this.state.lock().config.overlay_mode;
                        SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                    }),
                ).relative().child(indicator.badge(t)))
                .child(guarded_icon_btn(
                    t,
                    "tb-editor-win",
                    "editor",
                    false,
                    ActionGuard::ready("Open Subtitle Editor window"),
                    cx.listener(|this, _, _, cx| {
                        SubtitleEditorWindow::open(this.state.clone(), cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-clear",
                    "clear",
                    false,
                    clear_guard,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().clear_live_subtitles();
                        cx.notify();
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-toggle-translate",
                    "translate",
                    enable_translate,
                    ActionGuard::ready(if enable_translate {
                        "Translate Mode: ON — click to switch to ASR-only transcription"
                    } else {
                        "ASR-Only Mode (Translation OFF) — click to enable translation"
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.toggle_translation();
                        let on = s.config.enable_translate;
                        s.save_all();
                        s.set_notice(
                            crate::state::InfoSeverity::Info,
                            if on {
                                "Translation enabled (Transcribe + Translate)."
                            } else {
                                "Translation disabled — running in ASR-only mode."
                            },
                        );
                        cx.notify();
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-settings",
                    "settings",
                    false,
                    ActionGuard::ready("Configure ASR & Translation settings"),
                    cx.listener(|this, _, _, cx| {
                        this.navigate_to_settings_section(SettingsSection::SpeechAsr, cx);
                    }),
                ))
                .child(
                    div()
                        .w(px(270.0))
                        .min_w(px(140.0))
                        .child(
                            combo_trigger(t, asr_trigger_label, false)
                                .id("cb-asr-profile")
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
                                                    320.0,
                                                ),
                                                width: 320.0,
                                                max_height: 340.0,
                                                searchable: true,
                                                options: asr_opts.clone(),
                                                on_select: Arc::new(move |pid| {
                                                    let mut s = st_cb.lock();
                                                    if pid == "__open_asr_settings__" {
                                                        let _ = s.ui_tx.send(
                                                            crate::state::UiEvent::OpenSettingsSection(
                                                                SettingsSection::SpeechAsr,
                                                            ),
                                                        );
                                                    } else {
                                                        let _ = s.profiles.set_active_asr(&pid);
                                                        s.runtime_asr_overrides.clear();
                                                        s.ensure_source_language();
                                                        s.save_all();
                                                    }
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
                        .flex_1()
                        .min_w(px(140.0))
                        .when(!enable_translate, |d| d.opacity(0.45))
                        .child(
                            combo_trigger(
                                t,
                                if enable_translate {
                                    active_tl_label
                                } else {
                                    "Translation off (ASR Only)".into()
                                },
                                false,
                            )
                                .id("cb-tl-profile")
                                .w_full()
                                .when(enable_translate, |d| {
                                    d.on_mouse_down(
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
                                                        340.0,
                                                    ),
                                                    width: 340.0,
                                                    max_height: 380.0,
                                                    searchable: true,
                                                    options: tl_opts.clone(),
                                                    on_select: Arc::new(move |pid| {
                                                        let mut s = st_cb.lock();
                                                        s.profiles.active_translator_profile_id = pid;
                                                        s.apply_active_nmt_pair();
                                                        let valid_tgt = s.target_languages_for_active_translator();
                                                        if !valid_tgt.iter().any(|l| {
                                                            l.code.eq_ignore_ascii_case(&s.config.target_language)
                                                        }) {
                                                            if let Some(first) = valid_tgt.first() {
                                                                s.config.target_language = first.code.clone();
                                                            }
                                                        }
                                                        s.save_all();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    )
                                }),
                        ),
                )
                .child(guarded_icon_btn(
                    t,
                    "tb-refresh",
                    "refresh",
                    false,
                    ActionGuard::ready("Refresh audio devices, languages cache, GPU telemetry & models"),
                    cx.listener(|this, _, _, cx| {
                        crate::AppState::refresh_hardware(&this.state);
                        this.refresh_dynamic_languages_cache();
                        cx.notify();
                    }),
                )),
        )
        // Row 2 (clean left -> right): [Mic / Speaker devices] | [From / Swap / To languages]
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(110.0))
                        .child(
                            combo_trigger_with_leading(
                                t,
                                Some(
                                    fluent_icon(
                                        "mic",
                                        13.0,
                                        if matches!(capture_mode, AudioCaptureMode::Microphone | AudioCaptureMode::Both) {
                                            t.accent
                                        } else {
                                            t.text_secondary
                                        },
                                    )
                                    .into_any_element(),
                                ),
                                mic_dev_lbl,
                                false,
                            )
                            .id("cb-mic-device")
                            .h(px(30.0))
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
                                                280.0,
                                            ),
                                            width: 280.0,
                                            max_height: 280.0,
                                            searchable: true,
                                            options: mic_dev_opts.clone(),
                                            on_select: Arc::new(move |dev| {
                                                st_cb.lock().set_preferred_audio_device(
                                                    AudioCaptureMode::Microphone,
                                                    &dev,
                                                );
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
                        .flex_1()
                        .min_w(px(110.0))
                        .child(
                            combo_trigger_with_leading(
                                t,
                                Some(
                                    fluent_icon(
                                        "speaker",
                                        13.0,
                                        if matches!(capture_mode, AudioCaptureMode::SystemLoopback | AudioCaptureMode::Both) {
                                            t.accent
                                        } else {
                                            t.text_secondary
                                        },
                                    )
                                    .into_any_element(),
                                ),
                                spk_dev_lbl,
                                false,
                            )
                            .id("cb-spk-device")
                            .h(px(30.0))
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
                                                280.0,
                                            ),
                                            width: 280.0,
                                            max_height: 280.0,
                                            searchable: true,
                                            options: spk_dev_opts.clone(),
                                            on_select: Arc::new(move |dev| {
                                                st_cb.lock().set_preferred_audio_device(
                                                    AudioCaptureMode::SystemLoopback,
                                                    &dev,
                                                );
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                        ),
                )
                .child(div().w(px(1.0)).h(px(18.0)).mx(px(2.0)).flex_shrink_0().bg(t.border_subtle))
                .child(div().flex_shrink_0().text_xs().text_color(t.text_secondary).child(if src_count == 0 { "From".to_string() } else { format!("From ({src_count})") }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(108.0))
                        .child(
                            combo_trigger_with_flag(
                                t,
                                if show_flags { Some(src_lang.as_str()) } else { None },
                                src_disp,
                                false,
                            )
                            .id("cb-src-lang")
                            .h(px(30.0))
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
                                                250.0,
                                            ),
                                            width: 250.0,
                                            max_height: 340.0,
                                            searchable: true,
                                            options: src_opts.clone(),
                                            on_select: Arc::new(move |code| {
                                                let mut s = st_cb.lock();
                                                s.config.source_language = code;
                                                s.save_all();
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                        ),
                )
                .child(guarded_icon_btn(
                    t,
                    "tb-lang-swap",
                    "swap",
                    false,
                    swap_guard,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().swap_languages();
                        cx.notify();
                    }),
                ))
                .child(div().flex_shrink_0().text_xs().text_color(if enable_translate { t.text_secondary } else { t.text_muted }).child(format!("To ({tgt_count}):")))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(108.0))
                        .when(!enable_translate, |d| d.opacity(0.45))
                        .child(
                            combo_trigger_with_flag(
                                t,
                                if show_flags { Some(tgt_lang.as_str()) } else { None },
                                tgt_disp,
                                false,
                            )
                            .id("cb-tgt-lang")
                            .h(px(30.0))
                            .w_full()
                            .when(enable_translate, |d| {
                                d.on_mouse_down(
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
                                                    250.0,
                                                ),
                                                width: 250.0,
                                                max_height: 340.0,
                                                searchable: true,
                                                options: tgt_opts.clone(),
                                                on_select: Arc::new(move |code| {
                                                    let mut s = st_cb.lock();
                                                    s.config.target_language = code;
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                )
                            }),
                        ),
                ),
        )
        .when(is_recording || live_stage.is_some(), |d| {
            let stage_txt = live_stage
                .clone()
                .unwrap_or_else(|| {
                    if is_warming_model {
                        "Warming up model…".into()
                    } else if is_paused {
                        "Paused — click Resume to continue".into()
                    } else if metrics.is_speech {
                        "Speech detected...".into()
                    } else {
                        "Listening...".into()
                    }
                });
            let dot_col = if is_paused {
                t.warning
            } else if is_warming_model
                || stage_txt.contains("Warming")
                || stage_txt.contains("Loading")
                || stage_txt.contains("Transcribing")
                || stage_txt.contains("Translating")
                || stage_txt.contains("Speaking")
            {
                t.accent
            } else if metrics.is_speech {
                t.success
            } else {
                t.text_muted
            };
            let warm_card = is_warming_model.then(|| {
                let phase = ((std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
                    % 1400) as f32)
                    / 1400.0;
                div()
                    .id("live-model-warming-banner")
                    .debug_selector(|| "live-model-warming-banner".into())
                    .w_full()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .bg(if t.is_dark {
                        rgba(0x22d3ee14)
                    } else {
                        rgba(0x0078d412)
                    })
                    .border_1()
                    .border_color(if t.is_dark {
                        rgba(0x22d3ee40)
                    } else {
                        rgba(0x0078d440)
                    })
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(fluent_icon("zap", 13.0, t.accent))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(stage_txt.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_secondary)
                                            .child("Pre-loading model into memory before starting capture so the first utterance responds immediately."),
                                    ),
                            )
                            .child(
                                badge(
                                    rgba(0x22d3ee22),
                                    t.accent,
                                    "Warming",
                                ),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(3.0))
                            .rounded(px(999.0))
                            .bg(t.bg_control)
                            .overflow_hidden()
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(relative(phase * 0.68))
                                    .w(relative(0.32))
                                    .rounded(px(999.0))
                                    .bg(t.accent),
                            ),
                    )
            });
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .when_some(warm_card, |el, card| el.child(card))
                    .when(!is_warming_model, |el| {
                        el.child(
                            div()
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(t.bg_card)
                                .border_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(7.0))
                                        .child(div().w(px(7.0)).h(px(7.0)).rounded(px(999.0)).bg(dot_col))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(t.text_primary)
                                                .child(stage_txt),
                                        )
                                        .when(live_queue_depth > 0, |r| {
                                            r.child(badge(
                                                rgba(0xfacc1520),
                                                t.warning,
                                                format!("{live_queue_depth} queued"),
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .when_some(live_last_inf_ms, |r, ms| {
                                            r.child(format!("Last inference: {ms} ms"))
                                        }),
                                ),
                        )
                    }),
            )
        })
        // Float on hover to avoid rewrapping every line of the transcript on every frame.
        .child(
            div().relative().pr(px(if drawer_pinned {272.} else {44.}))
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .gap(px(8.0))
                .child(if enable_translate {
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .relative()
                                .flex_grow(top_weight)
                                .flex_basis(px(0.0))
                                .min_h(px(90.0))
                                .rounded(px(6.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(t.border_subtle)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .id("panel-orig-scroll")
                                        .track_scroll(&app.live_orig_scroll_handle)
                                        .size_full()
                                        .p(px(12.0))
                                        .pr(px(16.0))
                                        .overflow_y_scroll()
                                        .child(orig_content),
                                )
                                .child(fluent_v_scrollbar(t, &app.live_orig_scroll_handle)),
                        )
                        .child(
                            with_fluent_tooltip(
                                div()
                                    .id("transcribe-split-handle")
                                    .h(px(14.0))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor(CursorStyle::ResizeUpDown)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                            if ev.click_count >= 2 {
                                                let mut s = this.state.lock();
                                                s.config.transcribe_split_ratio = 0.50;
                                                s.save_all();
                                                this.dragging_split = false;
                                                cx.notify();
                                                return;
                                            }
                                            this.dragging_split = true;
                                            this.split_drag_start_y = f32::from(ev.position.y);
                                            this.split_drag_start_ratio =
                                                this.state.lock().config.transcribe_split_ratio;
                                            let win_h = f32::from(window.viewport_size().height);
                                            this.split_drag_avail_h = (win_h - 170.0).max(200.0);
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .w(if dragging_split { px(56.0) } else { px(38.0) })
                                            .h(px(4.0))
                                            .rounded(px(999.0))
                                            .bg(if dragging_split {
                                                t.accent
                                            } else {
                                                t.border_control
                                            }),
                                    ),
                                t,
                                "Drag to resize panels · Double-click to reset 50/50",
                                false,
                            ),
                        )
                        .child(
                            div()
                                .relative()
                                .flex_grow(bot_weight)
                                .flex_basis(px(0.0))
                                .min_h(px(90.0))
                                .rounded(px(6.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(t.border_subtle)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .id("panel-tl-scroll")
                                        .track_scroll(&app.live_tl_scroll_handle)
                                        .size_full()
                                        .p(px(12.0))
                                        .pr(px(16.0))
                                        .overflow_y_scroll()
                                        .child(tl_content),
                                )
                                .child(fluent_v_scrollbar(t, &app.live_tl_scroll_handle)),
                        )
                } else {
                    div()
                        .relative()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(120.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .id("panel-orig-scroll")
                                .track_scroll(&app.live_orig_scroll_handle)
                                .size_full()
                                .p(px(12.0))
                                .pr(px(16.0))
                                .overflow_y_scroll()
                                .child(orig_content),
                        )
                        .child(fluent_v_scrollbar(t, &app.live_orig_scroll_handle))
                })
                .child(side_drawer),
        )
        .child(render_audio_meter(
            app,
            t,
            MeterCtx {
                is_recording,
                is_paused,
                is_monitoring,
                meter_active,
                meter_expanded,
                meter_mode,
                meter_source_name: &meter_source_name,
                meter_src_opts: &meter_src_opts,
                meter_status_lbl: &meter_status_lbl,
                meter_status_col,
                metrics,
                pp_cfg: &pp_cfg,
            },
            cx,
        ))
}
