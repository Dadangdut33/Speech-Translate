use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::state::{InfoSeverity, NavPage, SettingsSection};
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
            s.config.main_max_visible_segments,
            s.config.main_max_words_per_line,
            s.config.true_live_streaming,
            s.config.streaming_interval_ms,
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
    let visible_slice: &[st_core::Segment] = if max_visible_segs > 0 {
        &segments[segments.len().saturating_sub(max_visible_segs)..]
    } else {
        &segments[..]
    };
    let scroll_sig = (
        segments.len(),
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
        for seg in visible_slice.iter() {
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
            orig_content = orig_content.child(orig_row);

            if let Some(tl) = &seg.translated_text {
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
                                    partial_tl
                                        .as_deref()
                                        .unwrap_or("Translating when pause detected..."),
                                    max_words_per_line,
                                )),
                        ),
                );
            }
        }
    }

    // Build interactive speaker management rows for the Live Controls drawer
    let show_speaker_strip = diarize_on || !speakers.is_empty();
    let mut speaker_chips = div().flex().flex_col().gap(px(6.0));
    if show_speaker_strip {
        if speakers.is_empty() {
            speaker_chips = speaker_chips.child(
                div()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(fluent_icon("users", 12.0, t.accent))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Listening for distinct speakers"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child("Auto-tags utterances by voice signature (best on System Audio / calls). Once detected, click the edit icon on any speaker row to rename them live."),
                    ),
            );
        } else {
            speaker_chips = speaker_chips.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child("Click a speaker's edit button to rename them across the live transcript and exports."),
            );
            for sp in &speakers {
                let sid = sp.id.clone();
                let cur_name = sp.display_name.clone();
                let col = parse_hex_color(&sp.color_hex, t.accent);
                let count = segments
                    .iter()
                    .filter(|seg| seg.speaker_id.as_deref() == Some(sid.as_str()))
                    .count();
                let is_renaming = editing_speaker_id.as_deref() == Some(sid.as_str());
                if is_renaming {
                    let sid_save = sid.clone();
                    speaker_chips = speaker_chips.child(
                        div()
                            .p(px(6.0))
                            .rounded(px(6.0))
                            .bg(t.bg_control)
                            .border_1()
                            .border_color(col)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(div().w(px(10.0)).h(px(10.0)).rounded(px(999.0)).bg(col))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_secondary)
                                            .child("Rename speaker"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .child(app.speaker_rename_input.clone()),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "spk-rename-save",
                                            "check",
                                            true,
                                            ActionGuard::ready("Save speaker name"),
                                            cx.listener(move |this, _, _, cx| {
                                                let next_name = this
                                                    .speaker_rename_input
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                this.state
                                                    .lock()
                                                    .rename_live_speaker(&sid_save, &next_name);
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(26.0))
                                        .h(px(26.0)),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "spk-rename-cancel",
                                            "clear",
                                            false,
                                            ActionGuard::ready("Cancel rename"),
                                            cx.listener(|this, _, _, cx| {
                                                this.state.lock().editing_speaker_id = None;
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(26.0))
                                        .h(px(26.0)),
                                    ),
                            ),
                    );
                } else {
                    let sid_edit = sid.clone();
                    let name_edit = cur_name.clone();
                    speaker_chips = speaker_chips.child(
                        div()
                            .id(SharedString::from(format!("spk-chip-{sid}")))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(Rgba { a: 0.12, ..col })
                            .border_1()
                            .border_color(Rgba { a: 0.40, ..col })
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .hover(move |s| s.bg(Rgba { a: 0.22, ..col }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(px(12.0))
                                            .h(px(12.0))
                                            .flex_shrink_0()
                                            .rounded(px(999.0))
                                            .bg(col)
                                            .border_1()
                                            .border_color(rgba(0xffffff44)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(sp.display_name.clone()),
                                    )
                                    .child(badge(
                                        t.bg_control,
                                        t.text_secondary,
                                        format!("{count}"),
                                    )),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("spk-edit-{sid}")),
                                    false,
                                    ActionGuard::ready("Rename this speaker live"),
                                    cx.listener(move |this, _, _, cx| {
                                        this.state.lock().editing_speaker_id =
                                            Some(sid_edit.clone());
                                        this.speaker_rename_input.update(cx, |inp, cx| {
                                            inp.set_value(name_edit.clone(), cx)
                                        });
                                        cx.notify();
                                    }),
                                )
                                .h(px(22.0))
                                .px(px(6.0))
                                .child(fluent_icon("edit", 11.0, t.accent))
                                .child("Rename"),
                            ),
                    );
                }
            }
            speaker_chips = speaker_chips.child(
                div()
                    .pt(px(2.0))
                    .flex()
                    .justify_end()
                    .child(
                        fluent_btn(t, false)
                            .id("spk-reset-btn")
                            .h(px(24.0))
                            .px(px(8.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.lock().request_confirm(
                                    "Reset Speakers?",
                                    "Clear all detected speaker names and voice clusters for the current live session?",
                                    "Reset Speakers",
                                    true,
                                    |s| {
                                        s.reset_live_speakers();
                                        s.set_notice(InfoSeverity::Info, "Reset live speaker clusters.");
                                    },
                                );
                                cx.notify();
                            }))
                            .child(fluent_icon("refresh", 11.0, t.text_secondary))
                            .child("Reset Speakers"),
                    ),
            );
        }
    }

    let s2s_what_text = match s2s_source {
        st_core::S2sSpeakSource::Original => "Original transcript".to_string(),
        st_core::S2sSpeakSource::Translated => {
            if enable_translate {
                format!("Translated -> {}", tgt_lang.to_uppercase())
            } else {
                "Original (Translate is Off)".to_string()
            }
        }
    };

    let top_weight = split_ratio;
    let bot_weight = (1.0 - split_ratio).max(0.20);
    let dragging_split = app.dragging_split;
    let reveal = app.animator.live_drawer.value();
    let drawer_pinned = app.live_drawer_pinned;

    let drawer_rail_icon = |icon: &'static str, active: bool, overridden: bool| {
        div()
            .relative()
            .w(px(24.0))
            .h(px(24.0))
            .rounded(px(5.0))
            .bg(if active {
                rgba(0x22d3ee1e)
            } else {
                rgba(0x00000000)
            })
            .flex()
            .items_center()
            .justify_center()
            .child(fluent_icon(
                icon,
                13.0,
                if active { t.accent } else { t.text_muted },
            ))
            .when(active || overridden, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .right(px(2.0))
                        .w(px(4.5))
                        .h(px(4.5))
                        .rounded(px(999.0))
                        .bg(if overridden { t.warning } else { t.accent }),
                )
            })
    };

    let drawer_toggle_row =
        |id: &'static str,
         icon: &'static str,
         label: &'static str,
         sub: String,
         active: bool,
         overridden: bool,
         on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>| {
            div()
                .id(id)
                .w_full()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(5.0))
                .bg(if active {
                    rgba(0x22d3ee12)
                } else {
                    t.bg_control
                })
                .border_1()
                .border_color(if overridden {
                    t.warning
                } else if active {
                    rgba(0x22d3ee55)
                } else {
                    t.border_subtle
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg_control_hover))
                .on_click(move |ev, win, app| on_click(ev, win, app))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(fluent_icon(
                            icon,
                            13.0,
                            if active { t.accent } else { t.text_secondary },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text_primary)
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(sub),
                                ),
                        ),
                )
                .child(fluent_switch(t, active))
        };

    let side_drawer = div()
        .id("live-features-drawer")
        .debug_selector(|| "live-features-drawer".into())
        .absolute()
        .top_0()
        .right_0()
        .occlude()
        .flex_shrink_0()
        .h_full()
        .w(px(36.0 + 228.0 * reveal))
        .rounded(px(6.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .overflow_hidden()
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            if this.live_drawer_hovered != *hovered {
                this.live_drawer_hovered = *hovered;
                cx.notify();
            }
        }))
        .child(if reveal <= 0.001 {
            div()
                .size_full()
                .py(px(8.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(fluent_icon("sliders", 13.0, t.text_secondary))
                .child(div().w(px(18.0)).h(px(1.0)).bg(t.border_subtle))
                .child(drawer_rail_icon("zap", true_live_on, false))
                .child(drawer_rail_icon("waveform", vad_on, vad_overridden))
                .child(drawer_rail_icon("word-align", align_on, align_overridden))
                .child(drawer_rail_icon("users", diarize_on, diarize_overridden))
                .child(drawer_rail_icon("headphones", s2s_on, false))
                .into_any_element()
        } else {
            div()
                .id("live-drawer-scroll")
                .track_scroll(&app.live_drawer_scroll)
                .w(px(262.0))
                .h_full()
                .flex_shrink_0()
                .opacity((reveal * 2.).min(1.))
                .p(px(9.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(fluent_icon("sliders", 13.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Live Features"),
                                ),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "drawer-pin",
                                "pin",
                                drawer_pinned,
                                ActionGuard::ready(if drawer_pinned {
                                    "Unpin drawer (collapse on mouse leave)"
                                } else {
                                    "Pin Live Features drawer open"
                                }),
                                cx.listener(|this, _, _, cx| {
                                    this.live_drawer_pinned = !this.live_drawer_pinned;
                                    cx.notify();
                                }),
                            )
                            .w(px(22.0))
                            .h(px(22.0)),
                        ),
                )
                .child(drawer_toggle_row(
                    "drw-live-stream",
                    "zap",
                    "Live output",
                    match live_last_inf_ms {
                        Some(ms) => {
                            format!("Target {stream_interval_ms} ms · Last inference {ms} ms")
                        }
                        None => format!("Preview interval · {stream_interval_ms} ms"),
                    },
                    true_live_on,
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.true_live_streaming = !s.config.true_live_streaming;
                        if !s.config.true_live_streaming {
                            s.partial(None, None, false);
                        }
                        s.sync_live_audio_preprocessing();
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-vad",
                    "waveform",
                    "Silero VAD Chunking",
                    if vad_overridden {
                        "Session override active".into()
                    } else {
                        "Follows active profile default".into()
                    },
                    vad_on,
                    vad_overridden,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.effective_vad();
                        let prof_def = s.profiles.active_asr().is_none_or(|a| a.enable_vad);
                        s.runtime_asr_overrides.enable_vad =
                            if next == prof_def { None } else { Some(next) };
                        s.sync_live_audio_preprocessing();
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-align",
                    "word-align",
                    "Word Alignment",
                    if align_overridden {
                        "Session override active".into()
                    } else {
                        "Word-level timestamps".into()
                    },
                    align_on,
                    align_overridden,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.effective_word_alignment();
                        let prof_def = s
                            .profiles
                            .active_asr()
                            .is_some_and(|a| a.enable_forced_alignment);
                        s.runtime_asr_overrides.enable_forced_alignment =
                            if next == prof_def { None } else { Some(next) };
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-diar",
                    "users",
                    "Speaker Diarization",
                    if diarize_overridden {
                        "Session override active".into()
                    } else {
                        format!("{} speaker(s) tagged", speakers.len())
                    },
                    diarize_on,
                    diarize_overridden,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.effective_diarization();
                        let prof_def = s
                            .profiles
                            .active_asr()
                            .is_some_and(|a| a.enable_diarization);
                        s.runtime_asr_overrides.enable_diarization =
                            if next == prof_def { None } else { Some(next) };
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-s2s",
                    "headphones",
                    "TTS / S2S Dubbing",
                    format!("{s2s_what_text} · {s2s_voice}"),
                    s2s_on,
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.s2s.enabled = !s.config.s2s.enabled;
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .when(any_rt_override, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id("rt-reset-ov")
                            .h(px(24.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.runtime_asr_overrides.clear();
                                s.sync_live_audio_preprocessing();
                                cx.notify();
                            }))
                            .child(fluent_icon("undo", 11.0, t.text_secondary))
                            .child("Reset overrides to profile"),
                    )
                })
                .when(show_speaker_strip, |d| {
                    d.child(div().my(px(2.0)).h(px(1.0)).bg(t.border_subtle))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_muted)
                                .child("ACTIVE SPEAKERS"),
                        )
                        .child(speaker_chips)
                })
                .when(s2s_on, |d| {
                    d.child(div().my(px(2.0)).h(px(1.0)).bg(t.border_subtle))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_muted)
                                        .child("TTS / STS PROFILE"),
                                )
                                .child(
                                    combo_trigger(t, s2s_prof_label.clone(), false)
                                        .id("drw-tts-profile")
                                        .w_full()
                                        .h(px(26.0))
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
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: s2s_prof_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            if val == "__open_tts_settings__" {
                                                                let _ = s.ui_tx.send(
                                                                    crate::state::UiEvent::OpenSettingsSection(
                                                                        SettingsSection::TtsS2s,
                                                                    ),
                                                                );
                                                            } else if s.profiles.set_active_tts(&val).is_ok() {
                                                                s.settings_selected_tts_profile_id = val;
                                                                if let Some(eng) = s.profiles.active_tts().map(|p| p.engine) {
                                                                    s.settings_tts_tab = eng;
                                                                }
                                                                s.sync_active_tts_to_config();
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
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_muted)
                                        .child("OUTPUT / VIRTUAL MIC"),
                                )
                                .child(
                                    combo_trigger_with_leading(
                                        t,
                                        Some(fluent_icon("speaker", 12.0, t.accent).into_any_element()),
                                        s2s_dest.clone(),
                                        false,
                                    )
                                    .id("drw-tts-output")
                                    .w_full()
                                    .h(px(26.0))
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
                                                    max_height: 260.0,
                                                    searchable: true,
                                                    options: s2s_out_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.s2s.output_device =
                                                            if val == "__default__" {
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
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!("Status: {s2s_status}")),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("drw-open-s2s")
                                .h(px(24.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to_page(NavPage::SpeechToSpeech, cx);
                                }))
                                .child("Configure TTS / S2S..."),
                        )
                })
                .into_any_element()
        })
        .when(reveal > 0.99, |d| {
            d.child(fluent_v_scrollbar(t, &app.live_drawer_scroll))
        });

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
                    false,
                    ActionGuard::ready("Open floating Subtitle Overlay window"),
                    cx.listener(|this, _, _, cx| {
                        let mode = this.state.lock().config.overlay_mode;
                        SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                    }),
                ))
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
                        s.config.enable_translate = !s.config.enable_translate;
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
        // Bottom Collapsible Audio Source dB Meter & Noise Indicator
        .child(
            div()
                .flex_shrink_0()
                .w_full()
                .rounded(px(6.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .px(px(10.0))
                .py(px(if meter_expanded { 7.0 } else { 5.0 }))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .child(
                                    div()
                                        .id("live-meter-toggle")
                                        .debug_selector(|| "live-meter-toggle".into())
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .px(px(2.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(t.bg_control_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.audio_meter_expanded = !s.config.audio_meter_expanded;
                                            s.save_all();
                                            drop(s);
                                            cx.notify();
                                        }))
                                        .child(fluent_icon(
                                            if meter_expanded { "chevron-down" } else { "chevron-right" },
                                            12.0,
                                            t.text_muted,
                                        ))
                                        .child(fluent_icon(
                                            match meter_mode {
                                                AudioCaptureMode::Both => "mic-speaker",
                                                AudioCaptureMode::SystemLoopback => "speaker",
                                                AudioCaptureMode::Microphone => "mic",
                                            },
                                            12.0,
                                            if meter_active { t.accent } else { t.text_secondary },
                                        )),
                                )
                                .when(is_recording, |r| {
                                    r.child(
                                        div()
                                            .max_w(px(260.0))
                                            .truncate()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(meter_source_name.clone()),
                                    )
                                })
                                .when(!is_recording, |r| {
                                    r.child(
                                        combo_trigger(t, meter_source_name.clone(), false)
                                            .id("live-meter-src-cb")
                                            .max_w(px(260.0))
                                            .h(px(24.0))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    let opts = meter_src_opts.clone();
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
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                if val == "__follow__" {
                                                                    s.meter_source_override = None;
                                                                } else if let Some((tag, name)) = val.split_once("::") {
                                                                    let mode = if tag == "Speaker" {
                                                                        AudioCaptureMode::SystemLoopback
                                                                    } else {
                                                                        AudioCaptureMode::Microphone
                                                                    };
                                                                    s.meter_source_override = Some((mode, name.to_string()));
                                                                }
                                                                let was_mon = s.is_monitoring && !s.is_recording;
                                                                if was_mon {
                                                                    let _ = s.ui_tx.send(crate::state::UiEvent::ToggleMonitor);
                                                                    let _ = s.ui_tx.send(crate::state::UiEvent::ToggleMonitor);
                                                                }
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    )
                                })
                                .child(badge(
                                    Rgba { a: 0.16, ..meter_status_col },
                                    meter_status_col,
                                    meter_status_lbl,
                                ))
                                .when(!meter_expanded && metrics.input_db.is_none(), |r| {
                                    r.child(
                                        div()
                                            .flex_1()
                                            .min_w(px(90.0))
                                            .max_w(px(220.0))
                                            .child(audio_db_meter_canvas(
                                                t,
                                                metrics.rms_db,
                                                metrics.peak_hold_db,
                                                metrics.noise_floor_db,
                                                pp_cfg.voice_threshold_db,
                                                metrics.is_speech,
                                                is_paused,
                                                meter_active,
                                                8.0,
                                            )),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(if let Some([mic, speaker]) = metrics.input_db && !meter_expanded {
                                            if meter_active {
                                                format!("Mic {mic:.0} dB  ·  Speaker {speaker:.0} dB")
                                            } else {
                                                "Mic — dB  ·  Speaker — dB".into()
                                            }
                                        } else if metrics.input_db.is_some() {
                                            if app.state.lock().config.merge_both_inputs { "Merged inputs".to_owned() } else { "Separate inputs".to_owned() }
                                        } else if meter_active {
                                            format!(
                                                "{:.0} dB · Floor {:.0} dB",
                                                metrics.rms_db, metrics.noise_floor_db
                                            )
                                        } else {
                                            format!("Gate {:.0} dB", pp_cfg.voice_threshold_db)
                                        }),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "live-meter-monitor",
                                        is_monitoring,
                                        ActionGuard::check(
                                            !is_recording,
                                            if is_monitoring {
                                                "Stop live dB level monitor"
                                            } else {
                                                "Monitor audio dB & noise floor without running ASR"
                                            },
                                            "Meter is already live during active capture",
                                        ),
                                        cx.listener(|this, _, _, cx| {
                                            this.toggle_audio_monitor(cx);
                                        }),
                                    )
                                    .h(px(22.0))
                                    .px(px(8.0))
                                    .child(if is_monitoring { "Stop Meter" } else { "Test Level" }),
                                ),
                        ),
                )
                .when_some(metrics.input_db.filter(|_| meter_expanded), |d, levels| d.child(
                    dual_input_meter(t, levels, pp_cfg.voice_threshold_db, is_paused, meter_active, true)
                        .debug_selector(|| "live-dual-meter".into())))
                .when(meter_expanded && metrics.input_db.is_none(), |d| {
                    d.child(audio_db_meter_canvas(
                        t,
                        metrics.rms_db,
                        metrics.peak_hold_db,
                        metrics.noise_floor_db,
                        pp_cfg.voice_threshold_db,
                        metrics.is_speech,
                        is_paused,
                        meter_active,
                        14.0,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child("-70 dB        -60        -40        -20        -10        0 dB")
                            .child(format!(
                                "Gate: {:.0} dB  ·  Peak: {}  ·  AGC: {}  ·  NS: {}",
                                pp_cfg.voice_threshold_db,
                                if meter_active {
                                    format!("{:.0} dB", metrics.peak_hold_db)
                                } else {
                                    "--".into()
                                },
                                if pp_cfg.enabled && pp_cfg.auto_gain_enabled {
                                    format!("{:+.1} dB", metrics.gain_applied_db)
                                } else {
                                    "Off".into()
                                },
                                if pp_cfg.enabled && pp_cfg.noise_suppression_enabled {
                                    format!("{:.0}%", pp_cfg.noise_suppression_strength * 100.0)
                                } else {
                                    "Off".into()
                                },
                            )),
                    )
                }),
        )
}
