use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::{InfoSeverity, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;

pub(super) fn render_transcription(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, _paths, sync_rows, sync_words) = {
        let mut s = app.state.lock();
        (
            s.config.clone(),
            s.paths.clone(),
            s.pending_max_rows_input_sync.take(),
            s.pending_max_words_input_sync.take(),
        )
    };
    let interval = st_core::config::stream_interval_ms(cfg.streaming_interval_ms) as f64;
    if app.stream_interval_spin.read(cx).value() != interval {
        app.stream_interval_spin
            .update(cx, |spin, cx| spin.set_value(interval, cx));
    }
    if let Some(n) = sync_rows {
        app.main_max_rows_input
            .update(cx, |i, cx| i.set_value(n.to_string(), cx));
    }
    if let Some(n) = sync_words {
        app.main_max_words_input
            .update(cx, |i, cx| i.set_value(n.to_string(), cx));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Transcription"))
        .child(setting_card(
            t,
            "mic-speaker",
            "Confirm before transcription",
            "Review devices, languages and processing options when starting from Transcribe, Quick Control or the overlay. Hotkeys and IPC start immediately.",
            div()
                .id("gen-confirm-capture")
                .on_click(cx.listener(|this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        s.config.confirm_transcription = !s.config.confirm_transcription;
                        s.mark_save_dirty();
                    }
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.confirm_transcription)),
        ).locate(app,t,"confirm-before-transcription"))
        .child(setting_card(
            t,
            "waveform",
            "Live output",
            "Type a preview interval from 100 to 2500 ms. Changes apply while recording. Speech detection and model speed can delay previews. Short intervals increase processing and API usage.",
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div().debug_selector(|| "stream-interval-spin".into()).child(app.stream_interval_spin.clone()),
                )
                .child(
                    combo_trigger(t, "Presets", false)
                        .id("gen-stream-int-cb")
                        .w(px(100.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.streaming_interval_ms;
                                let opts = [100u32, 200, 350, 500, 850, 1200, 1800, 2500]
                                    .into_iter()
                                    .map(|ms| {
                                        DropdownOption::simple(
                                            ms.to_string(),
                                            format!("{ms} ms"),
                                            cur == ms,
                                        )
                                    })
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                        width: 130.0,
                                        max_height: 200.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            if let Ok(ms) = val.parse::<u32>() {
                                                st_cb.lock().set_stream_interval(ms);
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(
                    div()
                        .id("gen-true-live")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.true_live_streaming = !s.config.true_live_streaming;
                            if !s.config.true_live_streaming {
                                s.partial(None, None, false);
                            }
                            s.sync_live_audio_preprocessing();
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, cfg.true_live_streaming)),
                ),
        ).locate(app,t,"live-output"))
        .child(setting_card(
            t, "translate", "Translate live predictions",
            "Send unfinished speech to the selected translator during live output. This can increase API usage. Final text takes priority. Whisper’s built-in English translation runs inside the speech model.",
            div().id("gen-translate-predictions").debug_selector(|| "gen-translate-predictions".into())
                .cursor_pointer().on_click(cx.listener(|this,_,_,cx| {
                    {
                        let mut s=this.state.lock();
                        s.config.translate_predictions = !s.config.translate_predictions;
                        if !s.config.translate_predictions { s.stop_prediction_translations(); }
                        s.mark_save_dirty();
                    }
                    cx.notify();
                })).child(fluent_switch(t,cfg.translate_predictions))
        ).locate(app,t,"translate-live-predictions"))
        .child(setting_card(
            t,
            "zap",
            "Model warming",
            "Pre-load persistent local speech models (whisper.cpp and Kyutai) before opening audio capture so the first utterance starts without cold-start delay.",
            div()
                .id("gen-model-warming")
                .debug_selector(|| "gen-model-warming".into())
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.enable_model_warming = !s.config.enable_model_warming;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.enable_model_warming)),
        ).locate(app,t,"model-warming"))
        .child(setting_card(
            t, "translate", "Warm up local translation",
            "Load Offline NMT or Argos before recording when translation is on. With automatic source detection, Argos loads the language pack after detecting speech.",
            div().id("warm-local-translation").debug_selector(|| "warm-local-translation".into())
                .cursor_pointer().on_click(cx.listener(|this,_,_,cx| {
                    {
                        let mut s = this.state.lock();
                        s.config.warm_local_translation = !s.config.warm_local_translation;
                        s.mark_save_dirty();
                    }
                    cx.notify();
                })).child(fluent_switch(t,cfg.warm_local_translation))
        ).locate(app,t,"warm-local-translation"))
        .child(setting_card(
            t,
            "list",
            "Max utterances shown in main window",
            "Limit how many recent transcript rows remain displayed in the main Transcribe view (0 = Unlimited; History still keeps everything).",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(74.0)).child(app.main_max_rows_input.clone()))
                .child(div().text_xs().text_color(t.text_muted).child("rows"))
                .child(
                    combo_trigger(t, "Presets", false)
                        .id("gen-main-max-rows-cb")
                        .debug_selector(|| "gen-main-max-rows-cb".into())
                        .w(px(86.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.main_max_visible_segments;
                                let opts = [10usize, 20, 30, 50, 100, 200, 0]
                                    .into_iter()
                                    .map(|n| {
                                        DropdownOption::simple(
                                            n.to_string(),
                                            if n == 0 {
                                                "Unlimited".into()
                                            } else {
                                                format!("{n} rows")
                                            },
                                            cur == n,
                                        )
                                    })
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                        width: 130.0,
                                        max_height: 240.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            if let Ok(n) = val.parse::<usize>() {
                                                let mut s = st_cb.lock();
                                                s.config.main_max_visible_segments = n;
                                                s.pending_max_rows_input_sync = Some(n);
                                                s.save_all();
                                                s.notify_ui();
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                ),
        ).locate(app,t,"max-utterances-shown-in-main-window"))
        .child(setting_card(
            t,
            "word-align",
            "Max words per line in main window",
            "Wrap transcript and translation rows after this many words (0 = Unlimited to keep the original wrapping).",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(74.0)).child(app.main_max_words_input.clone()))
                .child(div().text_xs().text_color(t.text_muted).child("words"))
                .child(
                    combo_trigger(t, "Presets", false)
                        .id("gen-main-max-words-cb")
                        .debug_selector(|| "gen-main-max-words-cb".into())
                        .w(px(86.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.main_max_words_per_line;
                                let opts = [5usize, 8, 10, 12, 15, 20, 30, 0]
                                    .into_iter()
                                    .map(|n| DropdownOption::simple(
                                        n.to_string(),
                                        if n == 0 { "Unlimited".into() } else { format!("{n} words") },
                                        cur == n,
                                    ))
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                        width: 130.0,
                                        max_height: 260.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            if let Ok(n) = val.parse::<usize>() {
                                                let mut s = st_cb.lock();
                                                s.config.main_max_words_per_line = n;
                                                s.pending_max_words_input_sync = Some(n);
                                                s.save_all();
                                                s.notify_ui();
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                ),
        ).locate(app,t,"max-words-per-line-in-main-window"))
        .child(setting_card(
            t,
            "gauge",
            "Auto-show Quick Control (PIP)",
            "Show Quick Control while transcribing when the main window is minimized or hidden in the tray.",
            div()
                .id("gen-auto-pip")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.auto_pip_quick_control = !s.config.auto_pip_quick_control;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.auto_pip_quick_control)),
        ).locate(app,t,"auto-show-quick-control-pip"))
        .child(setting_card(
            t,
            "shield",
            "Filters",
            "Filter silence hallucinations using per-model filter packs and deduplicate looped phrases.",
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    fluent_btn(t, false)
                        .id("gen-open-hal")
                        .h(px(26.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.navigate_to_settings_section(
                                SettingsSection::HallucinationFilters,
                                cx,
                            );
                        }))
                        .child("Manage filters"),
                )
                .child(
                    div()
                        .id("gen-halluc")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.enable_hallucination_filter = !s.config.enable_hallucination_filter;
                            s.config.enable_repetition_removal = s.config.enable_hallucination_filter;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, cfg.enable_hallucination_filter)),
                ),
        ).locate(app,t,"transcription-filters"))
        // ---- Text Processing (Speech & Subtitle Cleanup) ----
        .child(div().pt(px(8.0)).text_sm().font_weight(FontWeight::BOLD).text_color(t.text_primary).child("Text Processing"))
        .child(setting_card(
            t,
            "swap",
            "Enable newline replacement",
            "Flatten multi-line speech segments before translation and display.",
            div()
                .id("gen-tp-nl")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.text_processing.enable_newline_replacement =
                        !s.config.text_processing.enable_newline_replacement;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.enable_newline_replacement)),
        ).locate(app,t,"enable-newline-replacement"))
        .child(setting_card(
            t,
            "edit",
            "Replace newlines with",
            "Character or text inserted wherever a line break is removed (default: single space).",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(140.0)).child(app.tp_newline_repl_input.clone()))
                .child(
                    fluent_btn(t, false)
                        .id("gen-tp-nl-save")
                        .h(px(28.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let val = this.tp_newline_repl_input.read(cx).value().to_string();
                            let mut s = this.state.lock();
                            s.config.text_processing.newline_replacement = val;
                            s.save_all();
                            s.set_notice(InfoSeverity::Success, "Saved newline replacement.");
                            cx.notify();
                        }))
                        .child("Apply"),
                ),
        ).locate(app,t,"replace-newlines-with"))
        .child(setting_card(
            t,
            "sliders",
            "Collapse repeated whitespace & normalize punctuation",
            "Trim extra spaces, strip space before punctuation (.,!?), and clean transcript spacing.",
            div()
                .id("gen-tp-norm")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    let next = !s.config.text_processing.collapse_whitespace;
                    s.config.text_processing.collapse_whitespace = next;
                    s.config.text_processing.normalize_punctuation = next;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.collapse_whitespace)),
        ).locate(app,t,"collapse-repeated-whitespace-normalize-punctuation"))
        .child(setting_card(
            t,
            "shield",
            "Strip non-speech bracket tags",
            "Remove tags like [Music], (laughter), (applause), and musical note symbols before translation.",
            div()
                .id("gen-tp-tags")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.text_processing.strip_bracket_tags =
                        !s.config.text_processing.strip_bracket_tags;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.strip_bracket_tags)),
        ).locate(app,t,"strip-non-speech-bracket-tags"))
        .child(setting_card(
            t,
            "word-align",
            "Auto-capitalize sentence start",
            "Capitalize the first character of every transcribed utterance before translation and export.",
            div()
                .id("gen-tp-cap")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.text_processing.auto_capitalize =
                        !s.config.text_processing.auto_capitalize;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, cfg.text_processing.auto_capitalize)),
        ).locate(app,t,"auto-capitalize-sentence-start"))
}

pub(super) fn render_audio_vad(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (vad, merge, recording) = {
        let s = app.state.lock();
        (
            s.config.audio.vad.clone(),
            s.config.merge_both_inputs,
            s.is_recording,
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Audio & VAD"))
        .child(setting_card(t, "mic-speaker", "Merge inputs in Both mode",
            if recording { "Stop capture to change how the two inputs are transcribed." }
            else if merge { "Mix microphone and speaker audio into one transcript. Turn off to recognize them separately." }
            else { "Label each line Mic or Speaker. Speaker identification runs separately for each input." },
            div().id("merge-both").debug_selector(|| "merge-both".into())
                .when(recording, |d| d.opacity(0.45))
                .when(!recording, |d| d.cursor_pointer().on_click(cx.listener(|a,_,_,cx| {
                    {
                        let mut s = a.state.lock();
                        if s.is_recording { return; }
                        s.config.merge_both_inputs = !s.config.merge_both_inputs;
                        s.mark_save_dirty();
                    }
                    cx.notify();
                }))).child(fluent_switch(t,merge))).locate(app,t,"merge-inputs-in-both-mode"))

        .child(setting_card(
            t,
            "mic",
            "Strict 512-Sample Framed VAD Gate",
            format!(
                "Threshold: {:.2} • Energy gate: {:.0} dB • Max segment: {}s",
                vad.threshold, vad.energy_gate_db, vad.max_segment_secs
            ),
            div()
                .id("aud-vad-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.audio.vad.enabled = !s.config.audio.vad.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, vad.enabled)),
        ).locate(app,t,"strict-512-sample-framed-vad-gate"))
}
