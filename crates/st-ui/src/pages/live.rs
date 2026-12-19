use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::quick_control_window::QuickControlWindow;
use crate::state::{NavPage, SettingsSection};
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
        is_paused,
        is_monitoring,
        meter_expanded,
        qc_open,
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
        speakers,
        editing_speaker_id,
        enable_translate,
        s2s_on,
        s2s_source,
        s2s_voice,
        s2s_dest,
        s2s_status,
        vad_on,
        vad_overridden,
        align_on,
        align_overridden,
        diarize_on,
        diarize_overridden,
        any_rt_override,
        split_ratio,
        mic_reason,
        spk_reason,
        metrics,
        meter_source_name,
    ) = {
        let s = app.state.lock();
        let active_h = s.capture_handle.as_ref().or(s.monitor_handle.as_ref());
        let m = active_h
            .map(|h| *h.metrics.lock())
            .unwrap_or_default();
        let meter_src = active_h
            .map(|h| h.device_name.clone())
            .unwrap_or_else(|| match s.config.capture_mode {
                AudioCaptureMode::Microphone => s
                    .config
                    .audio
                    .preferred_mic_device
                    .clone()
                    .unwrap_or_else(|| "Default Microphone".into()),
                AudioCaptureMode::SystemLoopback => s
                    .config
                    .audio
                    .preferred_loopback_device
                    .clone()
                    .unwrap_or_else(|| "Default System Output".into()),
            });
        let (mic_lbl, mic_opts) = s.audio_device_dropdown(AudioCaptureMode::Microphone);
        let (spk_lbl, spk_opts) = s.audio_device_dropdown(AudioCaptureMode::SystemLoopback);
        let tts_voice = s.profiles.active_tts().voice.clone();
        let tts_dest = s
            .config
            .s2s
            .output_device
            .clone()
            .unwrap_or_else(|| "System Default Output".into());
        (
            s.is_recording,
            s.is_paused,
            s.is_monitoring,
            s.config.audio_meter_expanded,
            s.quick_control_win.is_some(),
            s.live_stage.clone(),
            s.live_queue_depth,
            s.live_last_inference_ms,
            s.config.capture_mode,
            s.profiles.active_asr().clone(),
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
            s.live_transcript.speakers.clone(),
            s.editing_speaker_id.clone(),
            s.config.enable_translate,
            s.config.s2s.enabled,
            s.config.s2s.speak_source,
            tts_voice,
            tts_dest,
            s.last_s2s_status.clone(),
            s.effective_vad(),
            s.runtime_asr_overrides.enable_vad.is_some(),
            s.effective_word_alignment(),
            s.runtime_asr_overrides.enable_forced_alignment.is_some(),
            s.effective_diarization(),
            s.runtime_asr_overrides.enable_diarization.is_some(),
            s.runtime_asr_overrides.has_any(),
            s.config.transcribe_split_ratio.clamp(0.20, 0.80),
            s.capture_readiness_reason(AudioCaptureMode::Microphone),
            s.capture_readiness_reason(AudioCaptureMode::SystemLoopback),
            m,
            meter_src,
        )
    };

    let meter_active = is_recording || is_monitoring;
    let pp_cfg = active_asr.preprocessing.clone();
    let (meter_status_lbl, meter_status_col) = audio_signal_status(
        metrics.rms_db,
        metrics.noise_floor_db,
        metrics.is_speech,
        is_paused,
        meter_active,
        t,
    );

    let asr_trigger_label = if ready_asr_profiles.is_empty() {
        "No ASR model downloaded — open Settings".to_string()
    } else if ready_asr_profiles.iter().any(|p| p.id == active_asr.id) {
        active_asr.dropdown_label()
    } else {
        ready_asr_profiles[0].dropdown_label()
    };

    // Build option lists for OS-window ComboBox popups
    let asr_opts: Vec<DropdownOption> = if ready_asr_profiles.is_empty() {
        vec![DropdownOption::simple(
            "__open_asr_settings__",
            "Open Settings -> Speech & ASR to download a model",
            false,
        )]
    } else {
        ready_asr_profiles
            .iter()
            .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == active_asr.id))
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

    let src_count = src_opts.len();
    let tgt_count = tgt_opts.len();

    // ---- Action Guards ----
    let mic_guard = if is_recording && capture_mode == AudioCaptureMode::Microphone {
        ActionGuard::ready("Stop Microphone capture")
    } else if let Some(reason) = mic_reason {
        ActionGuard::disabled(reason)
    } else {
        ActionGuard::ready("Start live Microphone transcription")
    };

    let spk_guard = if is_recording && capture_mode == AudioCaptureMode::SystemLoopback {
        ActionGuard::ready("Stop System Audio capture")
    } else if let Some(reason) = spk_reason {
        ActionGuard::disabled(reason)
    } else {
        ActionGuard::ready("Start live System Audio transcription")
    };

    let clear_guard = ActionGuard::check(
        !segments.is_empty(),
        "Clear current live transcript & subtitles",
        "Transcript is already empty",
    );

    let swap_guard = ActionGuard::check(
        enable_translate && src_lang != "auto",
        "Swap Source and Target languages",
        if !enable_translate {
            "Translation is off (ASR-only mode)"
        } else {
            "Cannot swap languages while Source is set to Auto Detect"
        },
    );

    // ---- Top & Bottom text panels ----
    let mut orig_content = div().flex().flex_col().gap(px(6.0));
    let mut tl_content = div().flex().flex_col().gap(px(6.0));

    if segments.is_empty() {
        orig_content = orig_content.child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child("Start Mic or Speaker capture to transcribe speech here..."),
        );
        tl_content = tl_content.child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child("Translation result will appear here..."),
        );
    } else {
        for seg in segments.iter().rev() {
            let speaker_meta = seg.speaker_id.as_ref().map(|sid| {
                let sp = speakers.iter().find(|x| &x.id == sid);
                let name = sp.map(|x| x.display_name.clone()).unwrap_or_else(|| sid.clone());
                let col = sp
                    .map(|x| parse_hex_color(&x.color_hex, t.accent))
                    .unwrap_or(t.accent);
                (name, col)
            });

            let mut orig_row = div()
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
                    .child(seg.text.clone()),
            );
            orig_content = orig_content.child(orig_row);

            if let Some(tl) = &seg.translated_text {
                let mut tl_row = div()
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
                        .child(tl.clone()),
                );
                tl_content = tl_content.child(tl_row);
            }
        }
    }

    // Build contextual Speaker Legend & TTS Summary bar (shown only when Diarization/S2S is ON or speakers exist)
    let show_speaker_strip = diarize_on || !speakers.is_empty();
    let show_ctx_strip = show_speaker_strip || s2s_on;
    let mut speaker_chips = div().flex().items_center().gap(px(6.0)).flex_wrap();
    if show_speaker_strip {
        if speakers.is_empty() {
            speaker_chips = speaker_chips.child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child("Diarization ON · Tags each utterance by voice signature (best on System Audio / meetings / multi-speaker media)."),
            );
        } else {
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
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .p(px(2.0))
                            .rounded(px(5.0))
                            .bg(t.bg_control)
                            .border_1()
                            .border_color(col)
                            .child(div().w(px(140.0)).child(app.speaker_rename_input.clone()))
                            .child(
                                fluent_btn(t, true)
                                    .id("spk-rename-save")
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next_name =
                                            this.speaker_rename_input.read(cx).value().to_string();
                                        this.state
                                            .lock()
                                            .rename_live_speaker(&sid_save, &next_name);
                                        cx.notify();
                                    }))
                                    .child("Save"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("spk-rename-cancel")
                                    .h(px(24.0))
                                    .px(px(6.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.lock().editing_speaker_id = None;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            ),
                    );
                } else {
                    speaker_chips = speaker_chips.child(with_fluent_tooltip(
                        div()
                            .id(SharedString::from(format!("spk-chip-{sid}")))
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(999.0))
                            .bg(Rgba { a: 0.16, ..col })
                            .border_1()
                            .border_color(Rgba { a: 0.45, ..col })
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(Rgba { a: 0.28, ..col }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.lock().editing_speaker_id = Some(sid.clone());
                                this.speaker_rename_input
                                    .update(cx, |inp, cx| inp.set_value(cur_name.clone(), cx));
                                cx.notify();
                            }))
                            .child(div().w(px(7.0)).h(px(7.0)).rounded(px(999.0)).bg(col))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_primary)
                                    .child(format!("{} ({count})", sp.display_name)),
                            ),
                        t,
                        "Click to rename this speaker live",
                        false,
                    ));
                }
            }
            speaker_chips = speaker_chips.child(
                fluent_btn(t, false)
                    .id("spk-reset-btn")
                    .h(px(24.0))
                    .px(px(8.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.lock().reset_live_speakers();
                        cx.notify();
                    }))
                    .child(fluent_icon("refresh", 11.0, t.text_secondary))
                    .child("Reset Speakers"),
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
                .child(guarded_icon_btn(
                    t,
                    "tb-mic",
                    "mic",
                    is_recording && capture_mode == AudioCaptureMode::Microphone,
                    mic_guard,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().config.capture_mode = AudioCaptureMode::Microphone;
                        this.toggle_live_recording(cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-spk",
                    "speaker",
                    is_recording && capture_mode == AudioCaptureMode::SystemLoopback,
                    spk_guard,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().config.capture_mode = AudioCaptureMode::SystemLoopback;
                        this.toggle_live_recording(cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-pause",
                    if is_paused { "play" } else { "pause" },
                    is_paused,
                    ActionGuard::check(
                        is_recording,
                        if is_paused {
                            "Resume live capture (keep current session)"
                        } else {
                            "Pause live capture without ending session"
                        },
                        "Start Mic or Speaker capture first to pause",
                    ),
                    cx.listener(|this, _, _, cx| {
                        this.toggle_live_pause(cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-quick-control",
                    "gauge",
                    qc_open,
                    ActionGuard::ready(if qc_open {
                        "Close floating Quick Control window"
                    } else {
                        "Open floating Quick Control window with dB meter"
                    }),
                    cx.listener(|this, _, _, cx| {
                        QuickControlWindow::toggle(this.state.clone(), cx);
                    }),
                ))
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
                                                        let valid_src = s.source_languages_for_active_asr();
                                                        if !valid_src.iter().any(|l| {
                                                            l.code.eq_ignore_ascii_case(&s.config.source_language)
                                                        }) {
                                                            if let Some(first) = valid_src.first() {
                                                                s.config.source_language = first.code.clone();
                                                            }
                                                        }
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
                        this.state.lock().refresh_hardware();
                        this.refresh_dynamic_languages_cache();
                        cx.notify();
                    }),
                )),
        )
        // Row 2 (left -> right): [Session toggle icons] | [Mic / Speaker devices] | [From / Swap / To languages]
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(runtime_icon_toggle(
                            t,
                            "rt-vad",
                            "waveform",
                            vad_on,
                            vad_overridden,
                            if vad_overridden {
                                format!(
                                    "Silero VAD Chunking: {} (session override — saved profile default unchanged)",
                                    if vad_on { "On" } else { "Off" }
                                )
                            } else {
                                format!(
                                    "Silero VAD Chunking: {} (click to override for this session only)",
                                    if vad_on { "On" } else { "Off" }
                                )
                            },
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                let next = !s.effective_vad();
                                let prof_def = s.profiles.active_asr().enable_vad;
                                s.runtime_asr_overrides.enable_vad =
                                    if next == prof_def { None } else { Some(next) };
                                cx.notify();
                            }),
                        ))
                        .child(runtime_icon_toggle(
                            t,
                            "rt-align",
                            "word-align",
                            align_on,
                            align_overridden,
                            if align_overridden {
                                format!(
                                    "WhisperX Word Alignment: {} (session override — saved profile default unchanged)",
                                    if align_on { "On" } else { "Off" }
                                )
                            } else {
                                format!(
                                    "WhisperX Word Alignment: {} (click to override for this session only)",
                                    if align_on { "On" } else { "Off" }
                                )
                            },
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                let next = !s.effective_word_alignment();
                                let prof_def = s.profiles.active_asr().enable_forced_alignment;
                                s.runtime_asr_overrides.enable_forced_alignment =
                                    if next == prof_def { None } else { Some(next) };
                                cx.notify();
                            }),
                        ))
                        .child(runtime_icon_toggle(
                            t,
                            "rt-diar",
                            "users",
                            diarize_on,
                            diarize_overridden,
                            if diarize_overridden {
                                format!(
                                    "Speaker Diarization: {} (session override — saved profile default unchanged)",
                                    if diarize_on { "On" } else { "Off" }
                                )
                            } else {
                                format!(
                                    "Speaker Diarization: {} (click to override for this session only)",
                                    if diarize_on { "On" } else { "Off" }
                                )
                            },
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                let next = !s.effective_diarization();
                                let prof_def = s.profiles.active_asr().enable_diarization;
                                s.runtime_asr_overrides.enable_diarization =
                                    if next == prof_def { None } else { Some(next) };
                                cx.notify();
                            }),
                        ))
                        .child(runtime_icon_toggle(
                            t,
                            "tb-toggle-s2s",
                            "headphones",
                            s2s_on,
                            false,
                            format!(
                                "Speech-to-Speech TTS Dubbing: {}",
                                if s2s_on { "On" } else { "Off" }
                            ),
                            cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.s2s.enabled = !s.config.s2s.enabled;
                                s.save_all();
                                cx.notify();
                            }),
                        ))
                        .when(any_rt_override, |d| {
                            d.child(
                                guarded_icon_btn(
                                    t,
                                    "rt-reset-ov",
                                    "undo",
                                    false,
                                    ActionGuard::ready(
                                        "Reset VAD, Word Alignment, and Diarization back to saved profile defaults",
                                    ),
                                    cx.listener(|this, _, _, cx| {
                                        this.state.lock().runtime_asr_overrides.clear();
                                        cx.notify();
                                    }),
                                )
                                .w(px(26.0))
                                .h(px(30.0)),
                            )
                        }),
                )
                .child(div().w(px(1.0)).h(px(18.0)).mx(px(2.0)).flex_shrink_0().bg(t.border_subtle))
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
                                        if capture_mode == AudioCaptureMode::Microphone {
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
                                        if capture_mode == AudioCaptureMode::SystemLoopback {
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
                .child(div().flex_shrink_0().text_xs().text_color(t.text_secondary).child(format!("From ({src_count}):")))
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
                        let mut s = this.state.lock();
                        if s.config.source_language != "auto" {
                            let cfg = &mut s.config;
                            std::mem::swap(&mut cfg.source_language, &mut cfg.target_language);
                            s.save_all();
                        }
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
        // Contextual Live Strip (shown ONLY when Speaker Diarization or TTS Dubbing is active!)
        .when(show_ctx_strip, |d| {
            d.child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .bg(t.bg_card)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .flex_wrap()
                    .when(show_speaker_strip, |row| {
                        row.child(
                            div()
                                .flex_1()
                                .min_w(px(220.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(fluent_icon("users", 12.0, t.accent))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child("Speakers:"),
                                        ),
                                )
                                .child(speaker_chips),
                        )
                    })
                    .when(s2s_on, |row| {
                        row.child(with_fluent_tooltip(
                            div()
                                .id("live-tts-pill")
                                .flex_shrink_0()
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(999.0))
                                .bg(rgba(0x22d3ee1a))
                                .border_1()
                                .border_color(rgba(0x22d3ee55))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgba(0x22d3ee2c)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to_page(NavPage::SpeechToSpeech, cx);
                                }))
                                .child(fluent_icon("headphones", 12.0, t.accent))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .child(format!(
                                            "TTS ON · Speaks {s2s_what_text} · {s2s_voice} -> {s2s_dest}"
                                        )),
                                ),
                            t,
                            format!("Status: {s2s_status}. Click to configure what TTS speaks and where audio plays."),
                            false,
                        ))
                    }),
            )
        })
        .when(is_recording || live_stage.is_some(), |d| {
            let stage_txt = live_stage
                .clone()
                .unwrap_or_else(|| {
                    if is_paused {
                        "Paused — click Resume to continue".into()
                    } else if metrics.is_speech {
                        "Speech detected...".into()
                    } else {
                        "Listening...".into()
                    }
                });
            let dot_col = if is_paused {
                t.warning
            } else if stage_txt.contains("Loading")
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
            d.child(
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
        })
        // Resizable Top / Bottom Split Pane (or full-height ASR-only panel when translation is off)
        .child(if enable_translate {
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("panel-orig-scroll")
                        .flex_grow(top_weight)
                        .flex_basis(px(0.0))
                        .min_h(px(90.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(12.0))
                        .overflow_y_scroll()
                        .child(orig_content),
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
                        .id("panel-tl-scroll")
                        .flex_grow(bot_weight)
                        .flex_basis(px(0.0))
                        .min_h(px(90.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(12.0))
                        .overflow_y_scroll()
                        .child(tl_content),
                )
        } else {
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .id("panel-orig-scroll")
                        .flex_1()
                        .min_h(px(120.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(12.0))
                        .overflow_y_scroll()
                        .child(orig_content),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .bg(t.bg_card)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("ASR-only mode · Translation is turned off."),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("live-re-enable-tl")
                                .h(px(24.0))
                                .px(px(9.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.enable_translate = true;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("Enable Translation"),
                        ),
                )
        })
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
                        .gap(px(10.0))
                        .child(
                            div()
                                .id("live-meter-toggle")
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.audio_meter_expanded = !s.config.audio_meter_expanded;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_icon(
                                    if meter_expanded { "chevron-down" } else { "chevron-right" },
                                    12.0,
                                    t.text_muted,
                                ))
                                .child(fluent_icon(
                                    if capture_mode == AudioCaptureMode::Microphone {
                                        "mic"
                                    } else {
                                        "speaker"
                                    },
                                    12.0,
                                    if meter_active { t.accent } else { t.text_secondary },
                                ))
                                .child(
                                    div()
                                        .max_w(px(260.0))
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(meter_source_name),
                                )
                                .child(badge(
                                    Rgba { a: 0.16, ..meter_status_col },
                                    meter_status_col,
                                    meter_status_lbl,
                                ))
                                .when(!meter_expanded, |r| {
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
                                        .child(if meter_active {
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
                .when(meter_expanded, |d| {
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

fn runtime_icon_toggle(
    t: FluentTheme,
    id: &'static str,
    icon_name: &'static str,
    active: bool,
    overridden: bool,
    tooltip: String,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let btn = div()
        .id(id)
        .relative()
        .w(px(30.0))
        .h(px(30.0))
        .flex_shrink_0()
        .rounded(px(5.0))
        .border_1()
        .border_color(if overridden {
            t.accent
        } else if active {
            rgba(0x22d3ee77)
        } else {
            t.border_control
        })
        .bg(if active {
            rgba(0x22d3ee24)
        } else {
            t.bg_control
        })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| {
            s.bg(if active {
                rgba(0x22d3ee33)
            } else {
                t.bg_control_hover
            })
        })
        .on_click(on_click)
        .child(fluent_icon(
            icon_name,
            14.0,
            if active { t.accent } else { t.text_secondary },
        ))
        .when(overridden, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .right(px(3.0))
                    .w(px(5.0))
                    .h(px(5.0))
                    .rounded(px(999.0))
                    .bg(t.accent),
            )
        });
    with_fluent_tooltip(btn, t, tooltip, false)
}
