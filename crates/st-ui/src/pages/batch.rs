use crate::app_view::SpeechTranslateApp;
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::state::{BatchQueueItem, InfoSeverity};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_asr::process_media_file;
use st_core::ExportFormat;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

pub fn render_batch_files(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (queue, batch_running, formats, asr_label, tl_label, exports_dir, asr_reason) = {
        let s = app.state.lock();
        (
            s.batch_queue.clone(),
            s.batch_running,
            s.config.export_formats.clone(),
            s.profiles.active_asr().dropdown_label(),
            s.profiles.active_translator().dropdown_label(),
            s.paths.exports_dir.display().to_string(),
            s.asr_readiness_reason(),
        )
    };

    let run_guard = if queue.is_empty() {
        ActionGuard::disabled("Import at least one audio or video file before running batch transcription")
    } else if let Some(reason) = asr_reason {
        ActionGuard::disabled(reason)
    } else {
        ActionGuard::ready("Transcribe and export all queued files")
    };

    let mut fmt_row = div().flex().items_center().gap(px(14.0)).flex_wrap();
    for fmt in ExportFormat::all() {
        let checked = formats.contains(fmt);
        let fmt_val = *fmt;
        fmt_row = fmt_row.child(
            div()
                .id(SharedString::from(format!("b-fmt-{}", fmt.extension())))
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
                .child(fluent_checkbox(t, checked, format!(".{}", fmt.extension()))),
        );
    }

    let mut rows = div().flex().flex_col();
    if queue.is_empty() {
        rows = rows.child(
            div()
                .p(px(18.0))
                .text_xs()
                .text_color(t.text_muted)
                .child("No audio or video files queued. Supports .opus, .mp3, .wav, .flac, .ogg, .m4a, .mp4, .mkv, and .webm."),
        );
    } else {
        for (idx, item) in queue.iter().enumerate() {
            let has_result = item.transcript.is_some();
            rows = rows.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(div().flex_1().min_w(px(0.0)).overflow_hidden().whitespace_nowrap().text_xs().text_color(t.text_primary).child(item.path.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(badge(rgba(0x22d3ee1f), t.accent, item.status.clone()))
                            .when(has_result, |d| {
                                d.child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!("b-edit-{idx}")))
                                        .h(px(26.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.state.lock().load_batch_item_into_editor(idx);
                                            SubtitleEditorWindow::open(this.state.clone(), cx);
                                        }))
                                        .child(fluent_icon("editor", 12.0, t.accent))
                                        .child("Edit Subtitles"),
                                )
                            })
                            .when(!batch_running, |d| {
                                d.child(
                                    guarded_icon_btn(
                                        t,
                                        SharedString::from(format!("b-rm-{idx}")),
                                        "trash",
                                        false,
                                        ActionGuard::ready("Remove file from batch queue"),
                                        cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if idx < s.batch_queue.len() {
                                                s.batch_queue.remove(idx);
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .w(px(26.0))
                                    .h(px(26.0)),
                                )
                            }),
                    ),
            );
        }
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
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
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Batch Process"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!("Active pipeline: {asr_label}  ->  {tl_label}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            guarded_btn(
                                t,
                                "b-add-files",
                                false,
                                ActionGuard::ready("Select one or more audio or video files to transcribe"),
                                cx.listener(|this, _, _, _| {
                                    let st = this.state.clone();
                                    std::thread::spawn(move || {
                                        if let Some(files) = rfd::FileDialog::new()
                                            .set_title("Import Audio / Video Files")
                                            .add_filter(
                                                "Audio & Video",
                                                &[
                                                    "opus", "mp3", "wav", "flac", "ogg", "m4a",
                                                    "aac", "wma", "mp4", "mkv", "webm", "avi",
                                                    "mov",
                                                ],
                                            )
                                            .pick_files()
                                        {
                                            let mut s = st.lock();
                                            for f in files {
                                                s.batch_queue.push(BatchQueueItem {
                                                    path: f.display().to_string(),
                                                    status: "Queued".into(),
                                                    segments_count: 0,
                                                    transcript: None,
                                                    waveform_peaks: Vec::new(),
                                                    pcm_16khz: None,
                                                    sample_rate: 16_000,
                                                    duration_ms: 0,
                                                });
                                            }
                                            let qlen = s.batch_queue.len();
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                format!("Queued {qlen} file(s)"),
                                            );
                                            s.notify_ui();
                                        }
                                    });
                                }),
                            )
                            .child(fluent_icon("plus", 13.0, t.text_primary))
                            .child("Import Files..."),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "b-open-nle",
                                false,
                                ActionGuard::ready("Launch dedicated Subtitle Editor window for fine alignment"),
                                cx.listener(|this, _, _, cx| {
                                    SubtitleEditorWindow::open(this.state.clone(), cx);
                                }),
                            )
                            .child(fluent_icon("editor", 13.0, t.text_primary))
                            .child("Open Subtitle Editor"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "b-open-dir",
                                false,
                                ActionGuard::ready("Open the exports directory in your file manager"),
                                cx.listener(|this, _, _, _| {
                                    let dir = this.state.lock().paths.exports_dir.clone();
                                    let _ = open::that(dir);
                                }),
                            )
                            .child(fluent_icon("folder", 13.0, t.text_primary))
                            .child("Exports"),
                        )
                        .when(!batch_running, |d| {
                            d.child(
                                guarded_btn(
                                    t,
                                    "b-run",
                                    true,
                                    run_guard,
                                    cx.listener(|this, _, _, cx| {
                                        start_batch(this);
                                        cx.notify();
                                    }),
                                )
                                .child(fluent_icon("play", 13.0, t.accent_text))
                                .child("Run Batch"),
                            )
                        })
                        .when(batch_running, |d| {
                            d.child(
                                div()
                                    .id("b-cancel")
                                    .h(px(30.0))
                                    .px(px(14.0))
                                    .rounded(px(5.0))
                                    .bg(t.danger)
                                    .text_color(rgb(0xffffff))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(tok) = s.batch_cancel.take() {
                                            tok.cancel();
                                        }
                                        s.batch_running = false;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            )
                        }),
                ),
        )
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child("Output Formats (Atomic Export · SRT / VTT / ASS / LRC / TXT / CSV / TSV / JSON)"),
                )
                .child(fmt_row)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!("Export folder: {exports_dir}")),
                ),
        )
        .child(
            group_box(t)
                .flex_1()
                .p(px(0.0))
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child(format!("File Queue ({})", queue.len())),
                )
                .child(div().id("batch-queue-scroll").flex_1().overflow_y_scroll().child(rows)),
        )
}

fn start_batch(app: &SpeechTranslateApp) {
    let (paths_list, asr_p, tl_p, config, registry, filter, rt, cancel) = {
        let mut s = app.state.lock();
        if s.batch_queue.is_empty() {
            s.set_notice(InfoSeverity::Warning, "Import at least one audio or video file first.");
            return;
        }
        let cancel = CancellationToken::new();
        s.batch_running = true;
        s.batch_cancel = Some(cancel.clone());
        let list: Vec<String> = s.batch_queue.iter().map(|i| i.path.clone()).collect();
        let mut asr_p = s.profiles.active_asr().clone();
        asr_p.enable_vad = s.effective_vad();
        asr_p.enable_forced_alignment = s.effective_word_alignment();
        asr_p.enable_diarization = s.effective_diarization();
        asr_p.params.word_timestamps = asr_p.enable_forced_alignment;
        let mut cfg = s.config.clone();
        cfg.audio.vad.enabled = asr_p.enable_vad;
        (
            list,
            asr_p,
            s.profiles.active_translator().clone(),
            cfg,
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
                &asr_p,
                &tl_p,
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
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("Done ({cue_count} cues)");
                        item.segments_count = cue_count;
                        item.transcript = Some(res.transcript.clone());
                        item.waveform_peaks = res.decoded_audio.peaks.clone();
                        item.pcm_16khz = Some(std::sync::Arc::new(res.decoded_audio.pcm_16khz.clone()));
                        item.sample_rate = res.decoded_audio.sample_rate;
                        item.duration_ms = res.decoded_audio.duration_ms;
                    }
                    s.load_batch_item_into_editor(idx);
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Finished ({cue_count} cues) — click 'Edit Subtitles' or pick it inside Subtitle Editor."),
                    );
                }
                Err(e) => {
                    let mut s = state.lock();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("Error: {e}");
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
