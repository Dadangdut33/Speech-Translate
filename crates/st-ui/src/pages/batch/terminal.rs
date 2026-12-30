//! Run-local events stay out of the persistent app and installer logs.
use super::*;
use crate::pages::log::{Line, terminal};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const CAPACITY: usize = 300;

#[derive(Clone)]
struct Event {
    elapsed: Duration,
    stage: String,
    detail: String,
}

impl Event {
    fn timestamp(&self) -> String {
        let secs = self.elapsed.as_secs();
        format!(
            "{:02}:{:02}.{:03}",
            secs / 60,
            secs % 60,
            self.elapsed.subsec_millis()
        )
    }

    fn line(&self, t: FluentTheme) -> Line {
        let timestamp = self.timestamp();
        Line {
            copy: format!("{timestamp}  {}  {}", self.stage, self.detail),
            timestamp,
            label: self.stage.clone(),
            color: match self.stage.as_str() {
                "Error" => t.danger,
                "Warning" | "Cancelled" => t.warning,
                "Saved" | "Complete" => t.success,
                _ => t.accent,
            },
            message: self.detail.clone(),
        }
    }
}

#[derive(Default)]
pub(crate) struct BatchLog {
    start: Option<Instant>,
    events: VecDeque<Event>,
    revision: u64,
}

impl BatchLog {
    pub(super) fn begin(&mut self, files: usize) {
        self.events.clear();
        self.start = Some(Instant::now());
        self.push(
            "Queue",
            format!(
                "Starting {files} pending file{}",
                if files == 1 { "" } else { "s" }
            ),
        );
    }

    pub(super) fn push(&mut self, stage: &str, detail: impl Into<String>) {
        self.record(self.elapsed(), stage.to_owned(), detail.into());
    }

    pub(super) fn elapsed(&self) -> Duration {
        self.start.map_or(Duration::ZERO, |t| t.elapsed())
    }

    fn record(&mut self, elapsed: Duration, stage: String, detail: String) {
        if self.events.len() == CAPACITY {
            self.events.pop_front();
        }
        self.events.push_back(Event {
            elapsed,
            stage,
            detail,
        });
        self.revision = self.revision.wrapping_add(1);
    }
}

/// Computes a weighted completion fraction in `0.0..=0.98` from real `BatchProgress` events.
pub(super) fn stage_progress(
    stage: &str,
    idx: usize,
    total: usize,
    detail: &str,
    translate: bool,
    has_exports: bool,
) -> f32 {
    let ratio = if total > 0 {
        (idx as f32 / total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let transcribe_end = match (translate, has_exports) {
        (true, true) => 0.72,
        (true, false) => 0.76,
        (false, true) => 0.90,
        (false, false) => 0.96,
    };
    let translate_end = if has_exports { 0.92 } else { 0.96 };
    let export_start = if translate { 0.92 } else { 0.90 };

    match stage {
        "Decoding" => {
            if detail.starts_with("Audio ready") {
                0.08
            } else {
                0.03
            }
        }
        "Preparing" => {
            if detail.contains("Recognition chunks") {
                0.15
            } else if total > 0 {
                0.08 + ratio * 0.07
            } else {
                0.10
            }
        }
        "Transcribing" => 0.15 + ratio * (transcribe_end - 0.15),
        "Translating" => transcribe_end + ratio * (translate_end - transcribe_end),
        "Exporting" => export_start + ratio * (0.98 - export_start),
        "Copying" | "Saving" => 0.98,
        _ => 0.0,
    }
}

/// Drain independently of synchronous decoding, alignment and export work.
/// The queue waits for this reader before committing the terminal file status.
pub(super) async fn listen(
    state: Arc<Mutex<AppState>>,
    idx: usize,
    offset: Duration,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<st_asr::BatchProgress>,
) {
    while let Some(p) = rx.recv().await {
        let mut s = state.lock();
        let status = if p.total_chunks == 0 {
            p.stage.clone()
        } else {
            format!("{} {}/{}", p.stage, p.chunk_index, p.total_chunks)
        };
        if let Some(item) = s.batch_queue.get_mut(idx) {
            let pct = stage_progress(
                &p.stage,
                p.chunk_index,
                p.total_chunks,
                &p.detail,
                item.options.translate,
                !item.options.formats.is_empty(),
            );
            item.progress = item.progress.max(pct);
            item.progress_detail.clone_from(&p.detail);
            item.status.clone_from(&status);
        }
        s.batch_log.record(offset + p.elapsed, status, p.detail);
        s.notify_ui();
    }
}

#[derive(Default)]
pub(crate) struct BatchTerminal {
    scroll: ScrollHandle,
    pub(super) open: bool,
    paused: bool,
    seen: Option<u64>,
}

pub(super) fn render(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let pane = &mut app.batch_terminal;
    let open = pane.open;
    let paused = pane.paused;
    let (latest, events, revision, running, elapsed) = {
        let s = app.state.lock();
        let log = &s.batch_log;
        (
            log.events.back().cloned(),
            open.then(|| log.events.clone()),
            log.revision,
            s.batch_running,
            log.elapsed(),
        )
    };
    let summary = latest.map_or_else(
        || "Run the queue to see processing details".into(),
        |e| format!("{}   ·   {}", e.stage, e.detail),
    );
    let palette = terminal::palette(t);
    let mut header = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(36.))
        .px(px(10.))
        .flex_shrink_0()
        .child(
            div()
                .id("batch-terminal-toggle")
                .debug_selector(|| "batch-terminal-toggle".into())
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(fluent_icon(
                    if open { "chevron-down" } else { "chevron-up" },
                    12.,
                    t.text_secondary,
                ))
                .child(fluent_icon("terminal", 15., t.accent))
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Batch log"),
                )
                .when(running, |d| {
                    d.child(div().size(px(6.)).rounded_full().bg(t.success))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(t.accent)
                                .child(super::fmt_duration_mmss(elapsed.as_millis() as u64)),
                        )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_color(t.text_secondary)
                        .child(summary),
                )
                .on_click(cx.listener(move |a, _, _, cx| {
                    a.batch_terminal.open = !open;
                    a.batch_terminal.seen = None;
                    cx.notify();
                })),
        );
    let mut frame = div()
        .w_full()
        .border_1()
        .border_color(t.border_subtle)
        .rounded(px(7.))
        .bg(t.bg_card)
        .overflow_hidden()
        .flex()
        .flex_col()
        .text_xs()
        .flex_shrink_0();
    if let Some(events) = events {
        if !paused && pane.seen != Some(revision) {
            pane.scroll.scroll_to_bottom();
            pane.seen = Some(revision);
        }
        let lines: Vec<_> = events.iter().map(|e| e.line(palette)).collect();
        let count = lines.len();
        header = header
            .child(
                div()
                    .id("batch-follow")
                    .cursor_pointer()
                    .child(fluent_checkbox(t, !paused, "Auto-scroll"))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        a.batch_terminal.paused = !paused;
                        a.batch_terminal.seen = None;
                        cx.notify();
                    })),
            )
            .when(count > 0, |d| {
                d.child(
                    fluent_btn(t, false)
                        .id("batch-copy")
                        .child("Copy log")
                        .on_click(move |_, _, cx| {
                            let text = events
                                .iter()
                                .map(|e| e.line(palette).copy)
                                .collect::<Vec<_>>()
                                .join("\n");
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }),
                )
            });
        frame = frame
            .h(relative(0.36))
            .min_h(px(108.))
            .max_h(px(290.))
            .child(header)
            .child(terminal::render(
                palette,
                "batch-terminal",
                &pane.scroll,
                true,
                lines,
                false,
                "Waiting for a batch run.",
            ));
    } else {
        frame = frame.child(header);
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::{BatchLog, CAPACITY};
    #[test]
    fn drains_export_completion_before_the_file_is_marked_saved() {
        use super::{AppState, BatchQueueItem, Duration, listen};
        let dir = std::env::temp_dir().join(format!("st-terminal-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        state.lock().batch_queue.push(BatchQueueItem::default());
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        for done in 0..=2 {
            tx.send(st_asr::BatchProgress {
                file_path: "example.wav".into(),
                stage: "Exporting".into(),
                detail: format!("Completed {done}"),
                chunk_index: done,
                total_chunks: 2,
                elapsed: Duration::from_millis(10 * done as u64),
            })
            .unwrap();
        }
        drop(tx);
        rt.block_on(listen(state.clone(), 0, Duration::from_secs(1), rx));
        let mut s = state.lock();
        assert_eq!(s.batch_queue[0].status, "Exporting 2/2");
        assert!(s.batch_queue[0].progress >= 0.97);
        assert_eq!(s.batch_queue[0].progress_detail, "Completed 2");
        s.batch_log.push("Saved", "example");
        assert_eq!(s.batch_log.events[2].timestamp(), "00:01.020");
        assert_eq!(s.batch_log.events[2].detail, "Completed 2");
        s.db.take();
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stage_progress_advances_monotonically_across_pipeline() {
        let steps = [
            super::stage_progress("Decoding", 0, 0, "Converting media", true, true),
            super::stage_progress("Decoding", 0, 0, "Audio ready · 00:01:00", true, true),
            super::stage_progress(
                "Preparing",
                0,
                0,
                "Audio regions 4 · Recognition chunks 4",
                true,
                true,
            ),
            super::stage_progress("Transcribing", 1, 4, "Chunk 1", true, true),
            super::stage_progress("Transcribing", 4, 4, "Chunk 4", true, true),
            super::stage_progress("Translating", 2, 4, "Translated 2", true, true),
            super::stage_progress("Translating", 4, 4, "Matched", true, true),
            super::stage_progress("Exporting", 1, 2, "Saved SRT", true, true),
            super::stage_progress("Exporting", 2, 2, "Saved VTT", true, true),
            super::stage_progress("Saving", 0, 0, "Saving", true, true),
        ];
        for pair in steps.windows(2) {
            assert!(
                pair[1] >= pair[0],
                "progress regressed: {} -> {}",
                pair[0],
                pair[1]
            );
        }
        assert!(steps[0] > 0.0 && *steps.last().unwrap() <= 0.99);
    }

    #[test]
    fn bounded_run_log_keeps_the_last_event_and_resets_for_new_jobs() {
        let mut log = BatchLog::default();
        log.begin(1);
        for n in 0..=CAPACITY {
            log.push("Transcribing", n.to_string());
        }
        assert_eq!(log.events.len(), CAPACITY);
        assert_eq!(log.events.back().unwrap().detail, CAPACITY.to_string());
        log.begin(2);
        assert_eq!(log.events.len(), 1);
        assert_eq!(log.events[0].stage, "Queue");
    }
}
