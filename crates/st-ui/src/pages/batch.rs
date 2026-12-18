use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::{InfoSeverity, NavPage};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{ExportFormat, ExportOptions, export_transcript_to_file};

pub fn render_batch_files(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (queue, formats, enable_align, enable_diar, exports_dir) = {
        let s = app.state.lock();
        let p = s.profiles.active();
        (
            s.batch_queue.clone(),
            s.config.export_formats.clone(),
            p.enable_forced_alignment,
            p.enable_diarization,
            s.paths.exports_dir.display().to_string(),
        )
    };

    let mut fmt_bar = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for fmt in ExportFormat::all() {
        let selected = formats.contains(fmt);
        let fmt_val = *fmt;
        fmt_bar = fmt_bar.child(
            div()
                .id(SharedString::from(format!("batch-fmt-{}", fmt.extension())))
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(selected, |d| d.bg(t.accent).text_color(t.accent_text))
                .when(!selected, |d| {
                    d.bg(t.bg_layer)
                        .border_1()
                        .border_color(t.border_subtle)
                        .text_color(t.text_secondary)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    if let Some(pos) = s.config.export_formats.iter().position(|f| *f == fmt_val) {
                        if s.config.export_formats.len() > 1 {
                            s.config.export_formats.remove(pos);
                        }
                    } else {
                        s.config.export_formats.push(fmt_val);
                    }
                    s.save_all();
                    cx.notify();
                }))
                .child(format!(".{}", fmt.extension())),
        );
    }

    let mut queue_list = div().flex().flex_col().gap(px(6.0));
    if queue.is_empty() {
        queue_list = queue_list.child(
            div()
                .p(px(16.0))
                .rounded(px(6.0))
                .bg(t.bg_layer)
                .text_sm()
                .text_color(t.text_muted)
                .child("No files queued yet. Supports .opus (#70), .mp3, .wav, .flac, .ogg, .m4a, .mp4, .mkv, .webm."),
        );
    } else {
        for item in &queue {
            queue_list = queue_list.child(
                div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_layer)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().text_color(t.text_primary).child(item.path.clone()))
                    .child(badge(rgba(0x4cc2ff22), t.accent, item.status.clone())),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .size_full()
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
                                .child("Batch & Files Pipeline"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("VAD-chunked transcription, WhisperX alignment (#38), diarization (#72), native OPUS (#70) & atomic multi-format export (.lrc #89)"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            fluent_button_base(t, false)
                                .id("batch-open-exports")
                                .on_click(cx.listener(|this, _, _, _| {
                                    let dir = this.state.lock().paths.exports_dir.clone();
                                    let _ = open::that(dir);
                                }))
                                .child("📁 Open Exports"),
                        )
                        .child(
                            fluent_button_base(t, true)
                                .id("batch-export-current")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let transcript = if !s.live_transcript.segments.is_empty() {
                                        s.live_transcript.clone()
                                    } else {
                                        s.editor.transcript.clone()
                                    };
                                    let dir = s.paths.exports_dir.clone();
                                    let formats = s.config.export_formats.clone();
                                    let mut count = 0usize;
                                    for fmt in formats {
                                        if export_transcript_to_file(
                                            &transcript,
                                            &dir,
                                            "speech_translate_export",
                                            fmt,
                                            &ExportOptions::default(),
                                        )
                                        .is_ok()
                                        {
                                            count += 1;
                                        }
                                    }
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Exported {count} subtitle file(s) to {}", dir.display()),
                                    );
                                    cx.notify();
                                }))
                                .child("💾 Export Selected Formats"),
                        ),
                ),
        )
        .child(
            fluent_card(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_secondary)
                        .child("EXPORT FORMATS (Atomic Writer — Fixes #83, Includes .LRC #89)"),
                )
                .child(fmt_bar)
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(format!("Output Directory: {exports_dir}")),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(setting_card(
                    t,
                    "🎯",
                    "WhisperX Phoneme Forced Alignment (#38, #86)",
                    "Snaps word timestamps using Wav2Vec2 / CTC ONNX alignment after VAD-chunked ASR.",
                    div()
                        .id("batch-toggle-align")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            let v = !s.profiles.active().enable_forced_alignment;
                            s.profiles.active_mut().enable_forced_alignment = v;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch_visual(t, enable_align)),
                ))
                .child(setting_card(
                    t,
                    "👥",
                    "Speaker Diarization (#72, #94)",
                    "Automatically labels Speaker 1, Speaker 2… across multi-speaker interviews and podcasts.",
                    div()
                        .id("batch-toggle-diar")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            let v = !s.profiles.active().enable_diarization;
                            s.profiles.active_mut().enable_diarization = v;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch_visual(t, enable_diar)),
                )),
        )
        .child(
            fluent_card(t)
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
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_secondary)
                                .child("BATCH QUEUE"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("batch-open-editor")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_page = NavPage::SubtitleEditor;
                                    cx.notify();
                                }))
                                .child("🎬 Open Subtitle Editor"),
                        ),
                )
                .child(queue_list),
        )
}
