use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::{BatchQueueItem, InfoSeverity, NavPage};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_asr::process_media_file;
use st_core::{ExportFormat, ExportOptions, export_transcript_to_file};
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

pub fn render_batch_files(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (queue, batch_running, formats, enable_align, enable_diar, exports_dir) = {
        let s = app.state.lock();
        let p = s.profiles.active();
        (
            s.batch_queue.clone(),
            s.batch_running,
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
                .child("Click \"+ Add Audio / Video Files\" to queue .opus (#70), .mp3, .wav, .flac, .ogg, .m4a, .mp4, .mkv, or .webm files."),
        );
    } else {
        for (idx, item) in queue.iter().enumerate() {
            queue_list = queue_list.child(
                div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_layer)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(div().text_xs().text_color(t.text_primary).child(item.path.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(badge(rgba(0x4cc2ff22), t.accent, item.status.clone()))
                            .when(!batch_running, |d| {
                                d.child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("batch-rm-{idx}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if idx < s.batch_queue.len() {
                                                s.batch_queue.remove(idx);
                                            }
                                            cx.notify();
                                        }))
                                        .child("✕"),
                                )
                            }),
                    ),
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
                                .child("VAD-chunked transcription (#38), native OPUS (#70), diarization (#72), multi-format export (.lrc #89) & Editor handoff"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            fluent_button_base(t, false)
                                .id("batch-add-files")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let picked = rfd::FileDialog::new()
                                        .set_title("Select Audio or Video Files")
                                        .add_filter(
                                            "Audio & Video",
                                            &[
                                                "opus", "mp3", "wav", "flac", "ogg", "m4a", "aac",
                                                "wma", "mp4", "mkv", "webm", "avi", "mov",
                                            ],
                                        )
                                        .pick_files();
                                    if let Some(files) = picked {
                                        let mut s = this.state.lock();
                                        for f in files {
                                            s.batch_queue.push(BatchQueueItem {
                                                path: f.display().to_string(),
                                                status: "Queued".into(),
                                                segments_count: 0,
                                            });
                                        }
                                        let qlen = s.batch_queue.len();
                                        s.set_notice(
                                            InfoSeverity::Info,
                                            format!("Queued {qlen} file(s) for batch transcription"),
                                        );
                                        cx.notify();
                                    }
                                }))
                                .child("+ Add Audio / Video Files"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("batch-open-exports")
                                .on_click(cx.listener(|this, _, _, _| {
                                    let dir = this.state.lock().paths.exports_dir.clone();
                                    let _ = open::that(dir);
                                }))
                                .child("📁 Open Exports"),
                        )
                        .when(!batch_running, |d| {
                            d.child(
                                fluent_button_base(t, true)
                                    .id("batch-run-queue")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        start_batch_processing(this);
                                        cx.notify();
                                    }))
                                    .child("▶ Process Queue"),
                            )
                        })
                        .when(batch_running, |d| {
                            d.child(
                                div()
                                    .id("batch-cancel")
                                    .px(px(14.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(t.danger)
                                    .text_color(rgb(0xffffff))
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(tok) = s.batch_cancel.take() {
                                            tok.cancel();
                                        }
                                        s.batch_running = false;
                                        s.set_notice(InfoSeverity::Warning, "Batch processing cancelled.");
                                        cx.notify();
                                    }))
                                    .child("⏹ Cancel Batch"),
                            )
                        }),
                ),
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
                                .child("EXPORT FORMATS (Atomic Writer — Fixes #83, Includes .LRC #89)"),
                        )
                        .child(
                            fluent_button_base(t, false)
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
                                        format!("Exported {count} file(s) to {}", dir.display()),
                                    );
                                    cx.notify();
                                }))
                                .child("💾 Export Current Session"),
                        ),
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
                    "Splits audio cleanly on VAD silence boundaries and refines word timestamps.",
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
                                .child(format!("BATCH QUEUE ({} file(s))", queue.len())),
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

fn start_batch_processing(app: &SpeechTranslateApp) {
    let (paths_list, profile, config, registry, filter, rt, cancel) = {
        let mut s = app.state.lock();
        if s.batch_queue.is_empty() {
            s.set_notice(InfoSeverity::Warning, "Add at least one audio/video file first.");
            return;
        }
        let cancel = CancellationToken::new();
        s.batch_running = true;
        s.batch_cancel = Some(cancel.clone());
        let list: Vec<String> = s.batch_queue.iter().map(|i| i.path.clone()).collect();
        (
            list,
            s.profiles.active().clone(),
            s.config.clone(),
            s.registry.clone(),
            s.hallucination_filter.clone(),
            s.tokio_rt.clone(),
            cancel,
        )
    };

    let state = app.state.clone();
    rt.spawn(async move {
        for (idx, file_path) in paths_list.into_iter().enumerate() {
            if cancel.is_cancelled() {
                break;
            }
            let (prog_tx, mut prog_rx) =
                tokio::sync::mpsc::unbounded_channel::<st_asr::BatchProgress>();
            let st_prog = state.clone();
            tokio::spawn(async move {
                while let Some(p) = prog_rx.recv().await {
                    let mut s = st_prog.lock();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("{} ({}/{})", p.stage, p.chunk_index, p.total_chunks);
                    }
                    s.notify_ui();
                }
            });

            match process_media_file(
                &PathBuf::from(&file_path),
                &profile,
                &config,
                &registry,
                &filter,
                cancel.clone(),
                Some(prog_tx),
            )
            .await
            {
                Ok(res) => {
                    let mut s = state.lock();
                    let cue_count = res.transcript.segments.len();
                    let exp_count = res.exported_paths.len();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("✓ Done ({cue_count} cues, {exp_count} exports)");
                        item.segments_count = cue_count;
                    }
                    // Load the latest result & real decoded waveform straight into the Subtitle Editor!
                    let out_dev = s.config.audio.preferred_output_device.clone();
                    let _ = s.editor.player.load_pcm(
                        &res.decoded_audio.pcm_16khz,
                        res.decoded_audio.sample_rate,
                        out_dev.as_deref(),
                    );
                    s.editor.audio_loaded = true;
                    s.editor.waveform_peaks = res.decoded_audio.peaks;
                    s.editor.duration_ms = res.decoded_audio.duration_ms.max(1000);
                    s.editor.transcript = res.transcript;
                    s.editor.selected_index = Some(0);
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Finished '{file_path}' ({cue_count} cues) — loaded into Subtitle Editor!"),
                    );
                }
                Err(e) => {
                    let mut s = state.lock();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("✕ Error: {e}");
                    }
                    s.set_notice(InfoSeverity::Error, format!("Batch error: {e}"));
                }
            }
        }
        let mut s = state.lock();
        s.batch_running = false;
        s.batch_cancel = None;
        s.notify_ui();
    });
}
