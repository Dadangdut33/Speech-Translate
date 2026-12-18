use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_audio::decode_file_to_16khz_mono;
use st_core::{
    ExportFormat, ExportOptions, Segment, Transcript, export_transcript_to_file, import_srt,
    import_vtt, subtitle::fmt_srt_ts,
};

/// Dedicated visual Subtitle Editor page:
/// Open .srt/.vtt/.json, attach audio/video for real waveform + synced playback,
/// edit selected cue original & translated text inline, nudge timings, split/merge, undo/redo, export.
pub fn render_subtitle_editor(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        transcript,
        peaks,
        duration_ms,
        playhead_ms,
        selected_idx,
        can_undo,
        can_redo,
        is_playing,
        audio_loaded,
    ) = {
        let s = app.state.lock();
        let pos = if s.editor.audio_loaded && s.editor.player.is_playing() {
            s.editor.player.position_ms()
        } else {
            s.editor.playhead_ms
        };
        (
            s.editor.transcript.clone(),
            s.editor.waveform_peaks.clone(),
            s.editor.duration_ms.max(1000),
            pos,
            s.editor.selected_index,
            !s.editor.undo_stack.is_empty(),
            !s.editor.redo_stack.is_empty(),
            s.editor.player.is_playing(),
            s.editor.audio_loaded,
        )
    };

    // Interactive Waveform Strip with Cue Overlay & Playhead
    let mut wave_bars = div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .h(px(64.0))
        .w_full()
        .px(px(6.0));
    let bar_count = peaks.len().min(100).max(1);
    let step = (peaks.len() / bar_count).max(1);
    for i in 0..bar_count {
        let amp = peaks.get(i * step).copied().unwrap_or(0.1);
        let bar_ms = (i as u64 * duration_ms) / bar_count as u64;
        let is_in_selected = selected_idx
            .and_then(|idx| transcript.segments.get(idx))
            .is_some_and(|seg| bar_ms >= seg.start_ms && bar_ms <= seg.end_ms);
        let is_playhead = bar_ms.abs_diff(playhead_ms) < (duration_ms / bar_count as u64).max(80);
        let color = if is_playhead {
            t.warning
        } else if is_in_selected {
            t.accent
        } else {
            rgba(0xffffff38)
        };
        let bar_h = (amp * 54.0).max(4.0);
        wave_bars = wave_bars.child(
            div()
                .id(SharedString::from(format!("wf-bar-{i}")))
                .flex_1()
                .h(px(bar_h))
                .rounded(px(2.0))
                .bg(color)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.editor.playhead_ms = bar_ms;
                    s.editor.player.seek_ms(bar_ms);
                    cx.notify();
                })),
        );
    }

    // Cue List
    let mut cue_rows = div().flex().flex_col().gap(px(6.0));
    for (idx, seg) in transcript.segments.iter().enumerate() {
        let is_selected = selected_idx == Some(idx);
        let cps = seg.chars_per_second();
        let cps_color = if cps > 22.0 {
            t.danger
        } else if cps > 17.0 {
            t.warning
        } else {
            t.success
        };
        let sp_label = seg
            .speaker_id
            .as_deref()
            .map(|id| transcript.speaker_display_name(id))
            .unwrap_or_else(|| "Unassigned".into());

        cue_rows = cue_rows.child(
            div()
                .id(SharedString::from(format!("ed-cue-{idx}")))
                .p(px(10.0))
                .rounded(px(8.0))
                .bg(if is_selected { t.bg_card_hover } else { t.bg_layer })
                .border_1()
                .border_color(if is_selected { t.accent } else { t.border_subtle })
                .flex()
                .flex_col()
                .gap(px(6.0))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let (txt, tl) = {
                        let mut s = this.state.lock();
                        s.editor.selected_index = Some(idx);
                        if let Some(seg) = s.editor.transcript.segments.get(idx) {
                            let start = seg.start_ms;
                            let t_orig = seg.text.clone();
                            let t_tl = seg.translated_text.clone().unwrap_or_default();
                            s.editor.playhead_ms = start;
                            s.editor.player.seek_ms(start);
                            (t_orig, t_tl)
                        } else {
                            (String::new(), String::new())
                        }
                    };
                    this.editor_text_input.update(cx, |inp, cx| inp.set_value(txt, cx));
                    this.editor_tl_input.update(cx, |inp, cx| inp.set_value(tl, cx));
                    cx.notify();
                }))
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
                                .gap(px(8.0))
                                .child(badge(t.bg_card, t.text_secondary, format!("#{}", idx + 1)))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("ed-sp-{idx}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.editor.push_undo();
                                            if s.editor.transcript.speakers.is_empty() {
                                                s.editor.transcript.ensure_speaker("SPEAKER_00");
                                                s.editor.transcript.ensure_speaker("SPEAKER_01");
                                            }
                                            let sp_ids: Vec<String> = s
                                                .editor
                                                .transcript
                                                .speakers
                                                .iter()
                                                .map(|sp| sp.id.clone())
                                                .collect();
                                            if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                                                let next = match &seg.speaker_id {
                                                    Some(cur) => {
                                                        let pos = sp_ids.iter().position(|x| x == cur).unwrap_or(0);
                                                        sp_ids.get((pos + 1) % sp_ids.len()).cloned()
                                                    }
                                                    None => sp_ids.first().cloned(),
                                                };
                                                seg.speaker_id = next;
                                            }
                                            cx.notify();
                                        }))
                                        .child(badge(rgba(0x4cc2ff24), t.accent, sp_label)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child(format!(
                                            "{} → {} ({:.1}s)",
                                            fmt_srt_ts(seg.start_ms),
                                            fmt_srt_ts(seg.end_ms),
                                            seg.duration_ms() as f32 / 1000.0
                                        )),
                                )
                                .child(badge(t.bg_card, cps_color, format!("{cps:.1} cps"))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("ed-s-m-{idx}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.editor.push_undo();
                                            if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                                                seg.start_ms = seg.start_ms.saturating_sub(100);
                                            }
                                            cx.notify();
                                        }))
                                        .child("S -100ms"),
                                )
                                .child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("ed-s-p-{idx}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.editor.push_undo();
                                            if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                                                seg.start_ms = (seg.start_ms + 100).min(seg.end_ms.saturating_sub(100));
                                            }
                                            cx.notify();
                                        }))
                                        .child("S +100ms"),
                                )
                                .child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("ed-e-m-{idx}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.editor.push_undo();
                                            if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                                                seg.end_ms = seg.end_ms.saturating_sub(100).max(seg.start_ms + 100);
                                            }
                                            cx.notify();
                                        }))
                                        .child("E -100ms"),
                                )
                                .child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("ed-e-p-{idx}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.editor.push_undo();
                                            if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                                                seg.end_ms = seg.end_ms.saturating_add(100);
                                            }
                                            cx.notify();
                                        }))
                                        .child("E +100ms"),
                                ),
                        ),
                )
                .child(div().text_sm().text_color(t.text_primary).child(seg.text.clone()))
                .when_some(seg.translated_text.clone(), |d, tl| {
                    d.child(div().text_xs().text_color(t.accent).child(tl))
                }),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .size_full()
        // Header + File / Transport Command Bar
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Subtitle Editor"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!(
                                    "{} • {} cues • Playhead {}",
                                    transcript.title,
                                    transcript.segments.len(),
                                    fmt_srt_ts(playhead_ms)
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_wrap()
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-open-sub")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .set_title("Open Subtitle or Transcript JSON")
                                        .add_filter("Subtitles & JSON", &["srt", "vtt", "json"])
                                        .pick_file()
                                    {
                                        if let Ok(raw) = std::fs::read_to_string(&path) {
                                            let ext = path
                                                .extension()
                                                .map(|e| e.to_string_lossy().to_lowercase())
                                                .unwrap_or_default();
                                            let title = path
                                                .file_stem()
                                                .map(|x| x.to_string_lossy().to_string())
                                                .unwrap_or_else(|| "Imported".into());
                                            let loaded = match ext.as_str() {
                                                "json" => Transcript::from_json_compat(&raw).ok(),
                                                "vtt" => Some(import_vtt(&raw, title)),
                                                _ => Some(import_srt(&raw, title)),
                                            };
                                            if let Some(tr) = loaded {
                                                let max_end = tr.segments.iter().map(|x| x.end_ms).max().unwrap_or(10_000);
                                                let first_txt = tr.segments.first().map(|x| x.text.clone()).unwrap_or_default();
                                                let first_tl = tr.segments.first().and_then(|x| x.translated_text.clone()).unwrap_or_default();
                                                {
                                                    let mut s = this.state.lock();
                                                    s.editor.push_undo();
                                                    s.editor.duration_ms = s.editor.duration_ms.max(max_end + 1000);
                                                    s.editor.transcript = tr;
                                                    s.editor.selected_index = Some(0);
                                                    s.set_notice(InfoSeverity::Success, format!("Loaded {}", path.display()));
                                                }
                                                this.editor_text_input.update(cx, |inp, cx| inp.set_value(first_txt, cx));
                                                this.editor_tl_input.update(cx, |inp, cx| inp.set_value(first_tl, cx));
                                                cx.notify();
                                            }
                                        }
                                    }
                                }))
                                .child("📂 Open Sub/JSON"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-attach-audio")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .set_title("Attach Audio or Video for Waveform & Playback")
                                        .add_filter(
                                            "Media",
                                            &["opus", "mp3", "wav", "flac", "ogg", "m4a", "mp4", "mkv", "webm"],
                                        )
                                        .pick_file()
                                    {
                                        match decode_file_to_16khz_mono(&path) {
                                            Ok(dec) => {
                                                let mut s = this.state.lock();
                                                let out_dev = s.config.audio.preferred_output_device.clone();
                                                let _ = s.editor.player.load_pcm(&dec.pcm_16khz, dec.sample_rate, out_dev.as_deref());
                                                s.editor.audio_loaded = true;
                                                s.editor.waveform_peaks = dec.peaks;
                                                s.editor.duration_ms = dec.duration_ms.max(1000);
                                                s.set_notice(
                                                    InfoSeverity::Success,
                                                    format!("Loaded waveform & audio ({:.1}s)", dec.duration_ms as f32 / 1000.0),
                                                );
                                            }
                                            Err(e) => {
                                                this.state.lock().set_notice(InfoSeverity::Error, format!("Decode failed: {e}"));
                                            }
                                        }
                                        cx.notify();
                                    }
                                }))
                                .child("🎵 Attach Audio"),
                        )
                        .child(
                            fluent_button_base(t, is_playing)
                                .id("ed-play-toggle")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if !s.editor.audio_loaded {
                                        s.set_notice(InfoSeverity::Warning, "Click 'Attach Audio' (or run a Batch file) to play synced audio.");
                                    } else if s.editor.player.is_playing() {
                                        s.editor.player.pause();
                                    } else {
                                        let pos = s.editor.playhead_ms;
                                        s.editor.player.seek_ms(pos);
                                        s.editor.player.play();
                                    }
                                    cx.notify();
                                }))
                                .child(if is_playing { "⏸ Pause" } else { "▶ Play" }),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-shift-back")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.editor.push_undo();
                                    s.editor.transcript.shift_all(-250);
                                    s.set_notice(InfoSeverity::Info, "Shifted all cues by -250ms");
                                    cx.notify();
                                }))
                                .child("⏪ -250ms"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-shift-fwd")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.editor.push_undo();
                                    s.editor.transcript.shift_all(250);
                                    s.set_notice(InfoSeverity::Info, "Shifted all cues by +250ms");
                                    cx.notify();
                                }))
                                .child("⏩ +250ms"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-split")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(idx) = s.editor.selected_index {
                                        if let Some(seg) = s.editor.transcript.segments.get(idx) {
                                            let mid = (seg.start_ms + seg.end_ms) / 2;
                                            s.editor.push_undo();
                                            s.editor.transcript.split_segment(idx, mid);
                                            s.set_notice(InfoSeverity::Info, format!("Split cue #{}", idx + 1));
                                        }
                                    }
                                    cx.notify();
                                }))
                                .child("✂ Split"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-merge")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(idx) = s.editor.selected_index {
                                        s.editor.push_undo();
                                        if s.editor.transcript.merge_with_next(idx) {
                                            s.set_notice(InfoSeverity::Info, format!("Merged cue #{} with next", idx + 1));
                                        }
                                    }
                                    cx.notify();
                                }))
                                .child("🔗 Merge"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-add-cue")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.editor.push_undo();
                                    let start = s.editor.transcript.segments.last().map(|x| x.end_ms + 200).unwrap_or(0);
                                    s.editor.transcript.segments.push(Segment::new(start, start + 2500, "New subtitle cue"));
                                    s.editor.duration_ms = s.editor.duration_ms.max(start + 3000);
                                    s.editor.selected_index = Some(s.editor.transcript.segments.len() - 1);
                                    cx.notify();
                                }))
                                .child("+ Cue"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-undo")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().editor.undo();
                                    cx.notify();
                                }))
                                .child(if can_undo { "↩ Undo" } else { "↩" }),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-redo")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().editor.redo();
                                    cx.notify();
                                }))
                                .child(if can_redo { "↪ Redo" } else { "↪" }),
                        )
                        .child(
                            fluent_button_base(t, true)
                                .id("ed-export-srt")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let dir = s.paths.exports_dir.clone();
                                    let tr = s.editor.transcript.clone();
                                    let stem = tr.title.replace(' ', "_");
                                    match export_transcript_to_file(&tr, &dir, &stem, ExportFormat::Srt, &ExportOptions::default()) {
                                        Ok(p) => s.set_notice(InfoSeverity::Success, format!("Exported SRT → {}", p.display())),
                                        Err(e) => s.set_notice(InfoSeverity::Error, format!("Export failed: {e}")),
                                    }
                                    cx.notify();
                                }))
                                .child("💾 .SRT"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-export-lrc")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let dir = s.paths.exports_dir.clone();
                                    let tr = s.editor.transcript.clone();
                                    let stem = tr.title.replace(' ', "_");
                                    match export_transcript_to_file(&tr, &dir, &stem, ExportFormat::Lrc, &ExportOptions::default()) {
                                        Ok(p) => s.set_notice(InfoSeverity::Success, format!("Exported LRC → {}", p.display())),
                                        Err(e) => s.set_notice(InfoSeverity::Error, format!("Export failed: {e}")),
                                    }
                                    cx.notify();
                                }))
                                .child("💾 .LRC"),
                        ),
                ),
        )
        // Waveform Timeline Card
        .child(
            fluent_card(t)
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
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_secondary)
                                .child(if audio_loaded {
                                    "AUDIO WAVEFORM TIMELINE (Real Decoded Peaks • Click to Seek)"
                                } else {
                                    "AUDIO WAVEFORM TIMELINE (Preview • Click 'Attach Audio' to load media)"
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!("{} / {}", fmt_srt_ts(playhead_ms), fmt_srt_ts(duration_ms))),
                        ),
                )
                .child(
                    div()
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .child(wave_bars),
                ),
        )
        // Inline Selected Cue Text & Translation Editor Card
        .child(
            fluent_card(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_secondary)
                        .child(match selected_idx {
                            Some(i) => format!("EDIT SELECTED CUE #{} (Type & press Enter or edit live)", i + 1),
                            None => "SELECT A CUE BELOW TO EDIT".into(),
                        }),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(div().text_xs().text_color(t.text_muted).child("Original Text"))
                                .child(app.editor_text_input.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(div().text_xs().text_color(t.text_muted).child("Translated Text"))
                                .child(app.editor_tl_input.clone()),
                        ),
                ),
        )
        // Cue List
        .child(fluent_card(t).flex_1().child(cue_rows))
}
