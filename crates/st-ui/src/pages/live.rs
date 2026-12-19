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
        s2s_on,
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
    ) = {
        let s = app.state.lock();
        let m = s
            .capture_handle
            .as_ref()
            .map(|h| h.metrics.lock().clone())
            .unwrap_or_default();
        let (mic_lbl, mic_opts) = s.audio_device_dropdown(AudioCaptureMode::Microphone);
        let (spk_lbl, spk_opts) = s.audio_device_dropdown(AudioCaptureMode::SystemLoopback);
        (
            s.is_recording,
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
            s.config.s2s.enabled,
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
        )
    };

    let meter_pct = ((metrics.rms_db + 70.0) / 70.0).clamp(0.0, 1.0);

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
        src_lang != "auto",
        "Swap Source and Target languages",
        "Cannot swap languages while Source is set to Auto Detect",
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

            let mut orig_row = div().flex().items_center().gap(px(8.0));
            if let Some((ref name, col)) = speaker_meta {
                orig_row = orig_row.child(badge(Rgba { a: 0.20, ..col }, col, name.clone()));
            }
            orig_row = orig_row.child(
                div()
                    .text_sm()
                    .text_color(t.text_primary)
                    .child(seg.text.clone()),
            );
            orig_content = orig_content.child(orig_row);

            if let Some(tl) = &seg.translated_text {
                let mut tl_row = div().flex().items_center().gap(px(8.0));
                if let Some((name, col)) = speaker_meta {
                    tl_row = tl_row.child(badge(Rgba { a: 0.20, ..col }, col, name));
                }
                tl_row = tl_row.child(div().text_sm().text_color(t.accent).child(tl.clone()));
                tl_content = tl_content.child(tl_row);
            }
        }
    }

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
                        .child(
                            combo_trigger(t, active_tl_label, false)
                                .id("cb-tl-profile")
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
                                ),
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
                .child(div().flex_shrink_0().text_xs().text_color(t.text_secondary).child(format!("To ({tgt_count}):")))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(108.0))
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
                            ),
                        ),
                ),
        )
        .when(is_recording, |d| {
            d.child(
                div()
                    .h(px(4.0))
                    .w_full()
                    .rounded(px(999.0))
                    .bg(t.bg_input)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(meter_pct))
                            .bg(if metrics.is_speech {
                                t.accent
                            } else {
                                t.text_muted
                            }),
                    ),
            )
        })
        // Resizable Top / Bottom Split Pane
        .child(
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
                ),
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
