use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{ExportFormat, ExportOptions, Segment, export_transcript_to_file, subtitle::fmt_srt_ts};

/// Dedicated visual Subtitle Editor page for manual timing realignment, split/merge,
/// speaker assignment, waveform timeline inspection, undo/redo, and direct export.
pub fn render_subtitle_editor(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (transcript, peaks, duration_ms, playhead_ms, selected_idx, can_undo, can_redo) = {
        let s = app.state.lock();
        (
            s.editor.transcript.clone(),
            s.editor.waveform_peaks.clone(),
            s.editor.duration_ms.max(1000),
            s.editor.playhead_ms,
            s.editor.selected_index,
            !s.editor.undo_stack.is_empty(),
            !s.editor.redo_stack.is_empty(),
        )
    };

    // Interactive Waveform Strip with Cue Overlay & Playhead
    let mut wave_bars = div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .h(px(68.0))
        .w_full()
        .px(px(6.0));
    let total_bins = peaks.len().max(1);
    for (i, amp) in peaks.iter().take(90).enumerate() {
        let bar_ms = (i as u64 * duration_ms) / total_bins.min(90) as u64;
        let is_in_selected = selected_idx
            .and_then(|idx| transcript.segments.get(idx))
            .is_some_and(|seg| bar_ms >= seg.start_ms && bar_ms <= seg.end_ms);
        let is_playhead = bar_ms.abs_diff(playhead_ms) < (duration_ms / 90).max(80);
        let color = if is_playhead {
            t.warning
        } else if is_in_selected {
            t.accent
        } else {
            rgba(0xffffff38)
        };
        let bar_h = (amp * 56.0).max(4.0);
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

    // Cue Table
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
                    let mut s = this.state.lock();
                    s.editor.selected_index = Some(idx);
                    if let Some(seg) = s.editor.transcript.segments.get(idx) {
                        s.editor.playhead_ms = seg.start_ms;
                    }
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
                                .child(badge(
                                    t.bg_card,
                                    cps_color,
                                    format!("{cps:.1} cps"),
                                )),
                        )
                        // Manual Nudge Controls per cue
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("ed-start-minus-{idx}")))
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
                                        .id(SharedString::from(format!("ed-start-plus-{idx}")))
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
                                        .id(SharedString::from(format!("ed-end-minus-{idx}")))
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
                                        .id(SharedString::from(format!("ed-end-plus-{idx}")))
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
        // Header + Command Bar
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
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
                                .id("ed-shift-back")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.editor.push_undo();
                                    s.editor.transcript.shift_all(-250);
                                    s.set_notice(InfoSeverity::Info, "Shifted all cues by -250ms");
                                    cx.notify();
                                }))
                                .child("⏪ Shift All -250ms"),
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
                                .child("⏩ Shift All +250ms"),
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
                                .child("✂ Split Cue"),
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
                                .child("🔗 Merge Next"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("ed-add-cue")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.editor.push_undo();
                                    let start = s
                                        .editor
                                        .transcript
                                        .segments
                                        .last()
                                        .map(|x| x.end_ms + 200)
                                        .unwrap_or(0);
                                    s.editor.transcript.segments.push(Segment::new(
                                        start,
                                        start + 2500,
                                        "New subtitle cue",
                                    ));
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
                                    match export_transcript_to_file(
                                        &tr,
                                        &dir,
                                        "edited_subtitles",
                                        ExportFormat::Srt,
                                        &ExportOptions::default(),
                                    ) {
                                        Ok(p) => s.set_notice(
                                            InfoSeverity::Success,
                                            format!("Saved SRT → {}", p.display()),
                                        ),
                                        Err(e) => s.set_notice(InfoSeverity::Error, format!("Export failed: {e}")),
                                    }
                                    cx.notify();
                                }))
                                .child("💾 Export .SRT"),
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
                                .child("AUDIO WAVEFORM TIMELINE (Click any bar to seek)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!(
                                    "{} / {}",
                                    fmt_srt_ts(playhead_ms),
                                    fmt_srt_ts(duration_ms)
                                )),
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
        // Cue List
        .child(fluent_card(t).flex_1().child(cue_rows))
}
