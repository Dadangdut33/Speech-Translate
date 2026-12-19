use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, InfoSeverity};
use crate::text_input::{FluentTextInput, TextInputEvent};
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_audio::decode_file_to_16khz_mono;
use st_core::{
    ExportFormat, ExportOptions, Segment, Transcript, export_transcript_to_file, import_srt,
    import_vtt, subtitle::fmt_srt_ts,
};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
enum TimelineDrag {
    ScrubPlayhead,
    MoveCue {
        idx: usize,
        grab_offset_ms: i64,
        cue_len_ms: u64,
    },
    TrimStart {
        idx: usize,
    },
    TrimEnd {
        idx: usize,
    },
}

/// Dedicated video-editor-style Subtitle Editor Window (`SubtitleEditorWindow`).
/// Strictly focused on pairing imported audio/video media with imported subtitle files or
/// batch outputs, previewing subtitles over a cinema stage, editing cues, and realigning on a
/// multi-track GPU `canvas()` NLE timeline.
pub struct SubtitleEditorWindow {
    state: Arc<Mutex<AppState>>,
    text_input: Entity<FluentTextInput>,
    tl_input: Entity<FluentTextInput>,
    cue_scroll: ScrollHandle,
    timeline_scroll: ScrollHandle,
    timeline_bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    drag_mode: Option<TimelineDrag>,
    snap_enabled: bool,
    snap_guide_ms: Option<u64>,
    _subs: Vec<Subscription>,
}

impl SubtitleEditorWindow {
    /// Enforces strictly 1 Subtitle Editor window: focuses the existing window if already open.
    pub fn open(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, cx: &mut App) {
        if let Some(existing) = state.lock().editor_win {
            if existing
                .update(cx, |_, win, _| crate::platform::focus_window_async(win))
                .is_ok()
            {
                return;
            }
            state.lock().editor_win = None;
        }

        let bounds = Bounds::centered(None, size(px(1380.0), px(840.0)), cx);
        let state_clone = Arc::clone(&state);

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Speech Translate — Subtitle Editor".into()),
                    ..Default::default()
                }),
                show: true,
                focus: true,
                ..Default::default()
            },
            move |window, cx| {
                state_clone.lock().editor_win = Some(window.window_handle());
                let (is_dark, mica) = {
                    let s = state_clone.lock();
                    (
                        FluentTheme::from_mode(s.config.theme).is_dark,
                        s.config.enable_mica_backdrop,
                    )
                };
                apply_fluent_window_backdrop(window, is_dark, mica);

                cx.new(|cx| {
                    let st_close = Arc::clone(&state_clone);
                    cx.on_release(move |_, _| {
                        st_close.lock().editor_win = None;
                    })
                    .detach();
                    let (t0, tl0) = {
                        let s = state_clone.lock();
                        let idx = s.editor.selected_index.unwrap_or(0);
                        let seg = s.editor.transcript.segments.get(idx);
                        (
                            seg.map(|x| x.text.clone()).unwrap_or_default(),
                            seg.and_then(|x| x.translated_text.clone())
                                .unwrap_or_default(),
                        )
                    };

                    let text_input = cx.new(|cx| {
                        FluentTextInput::new(t0, "Original subtitle text...", false, cx)
                    });
                    let tl_input = cx.new(|cx| {
                        FluentTextInput::new(tl0, "Translated subtitle text...", false, cx)
                    });

                    let mut subs = Vec::new();
                    subs.push(cx.subscribe(
                        &text_input,
                        |this: &mut SubtitleEditorWindow, _, ev: &TextInputEvent, cx| {
                            let (TextInputEvent::Changed(v) | TextInputEvent::Submit(v)) = ev;
                            let mut s = this.state.lock();
                            if let Some(i) = s.editor.selected_index {
                                if let Some(seg) = s.editor.transcript.segments.get_mut(i) {
                                    seg.text = v.clone();
                                }
                            }
                            cx.notify();
                        },
                    ));
                    subs.push(cx.subscribe(
                        &tl_input,
                        |this: &mut SubtitleEditorWindow, _, ev: &TextInputEvent, cx| {
                            let (TextInputEvent::Changed(v) | TextInputEvent::Submit(v)) = ev;
                            let mut s = this.state.lock();
                            if let Some(i) = s.editor.selected_index {
                                if let Some(seg) = s.editor.transcript.segments.get_mut(i) {
                                    seg.translated_text = if v.trim().is_empty() {
                                        None
                                    } else {
                                        Some(v.clone())
                                    };
                                }
                            }
                            cx.notify();
                        },
                    ));

                    // Smooth playhead animation while audio is playing
                    cx.spawn(async move |weak, cx| loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(50))
                            .await;
                        let ok = weak
                            .update(cx, |this, cx| {
                                if this.state.lock().editor.player.is_playing() {
                                    cx.notify();
                                }
                            })
                            .is_ok();
                        if !ok {
                            break;
                        }
                    })
                    .detach();

                    SubtitleEditorWindow {
                        state: state_clone,
                        text_input,
                        tl_input,
                        cue_scroll: ScrollHandle::new(),
                        timeline_scroll: ScrollHandle::new(),
                        timeline_bounds: Arc::new(Mutex::new(None)),
                        drag_mode: None,
                        snap_enabled: true,
                        snap_guide_ms: None,
                        _subs: subs,
                    }
                })
            },
        )
        .detach();
    }

    fn snap_ms(&self, candidate: u64, skip_idx: usize, duration_ms: u64, playhead_ms: u64, segs: &[Segment]) -> (u64, Option<u64>) {
        if !self.snap_enabled {
            return (candidate.min(duration_ms), None);
        }
        let threshold: u64 = 100;
        let mut best_ms = candidate;
        let mut best_dist = threshold + 1;
        let mut snapped_to: Option<u64> = None;

        let mut check = |target: u64| {
            let dist = candidate.abs_diff(target);
            if dist <= threshold && dist < best_dist {
                best_dist = dist;
                best_ms = target;
                snapped_to = Some(target);
            }
        };

        check(0);
        check(playhead_ms);
        for (i, seg) in segs.iter().enumerate() {
            if i == skip_idx {
                continue;
            }
            check(seg.start_ms);
            check(seg.end_ms);
        }
        (best_ms.min(duration_ms), snapped_to)
    }

    fn apply_timeline_drag(&mut self, mouse_x: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.drag_mode else {
            return;
        };
        let Some(bounds) = *self.timeline_bounds.lock() else {
            return;
        };
        let ox = f32::from(bounds.origin.x);
        let w = f32::from(bounds.size.width).max(1.0);
        let rel = ((mouse_x - ox) / w).clamp(0.0, 1.0);

        let dur_ms = self.state.lock().editor.duration_ms.max(1000);
        let target_ms = (rel * dur_ms as f32).round() as u64;

        match drag {
            TimelineDrag::ScrubPlayhead => {
                let mut s = self.state.lock();
                s.editor.playhead_ms = target_ms;
                s.editor.player.seek_ms(target_ms);
                self.snap_guide_ms = None;
            }
            TimelineDrag::MoveCue {
                idx,
                grab_offset_ms,
                cue_len_ms,
            } => {
                let raw_start = (target_ms as i64 - grab_offset_ms).max(0) as u64;
                let max_start = dur_ms.saturating_sub(cue_len_ms);
                let raw_start = raw_start.min(max_start);
                let (segs, ph) = {
                    let s = self.state.lock();
                    (s.editor.transcript.segments.clone(), s.editor.playhead_ms)
                };
                let (snapped_s, guide_s) = self.snap_ms(raw_start, idx, dur_ms, ph, &segs);
                let (snapped_e, guide_e) =
                    self.snap_ms(raw_start.saturating_add(cue_len_ms), idx, dur_ms, ph, &segs);
                let (final_start, guide) = if guide_s.is_some() {
                    (snapped_s.min(max_start), guide_s)
                } else if guide_e.is_some() {
                    (snapped_e.saturating_sub(cue_len_ms).min(max_start), guide_e)
                } else {
                    (raw_start, None)
                };
                self.snap_guide_ms = guide;
                let mut s = self.state.lock();
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    seg.start_ms = final_start;
                    seg.end_ms = final_start.saturating_add(cue_len_ms);
                }
            }
            TimelineDrag::TrimStart { idx } => {
                let (segs, ph) = {
                    let s = self.state.lock();
                    (s.editor.transcript.segments.clone(), s.editor.playhead_ms)
                };
                let (snapped, guide) = self.snap_ms(target_ms, idx, dur_ms, ph, &segs);
                self.snap_guide_ms = guide;
                let mut s = self.state.lock();
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    seg.start_ms = snapped.min(seg.end_ms.saturating_sub(100));
                }
            }
            TimelineDrag::TrimEnd { idx } => {
                let (segs, ph) = {
                    let s = self.state.lock();
                    (s.editor.transcript.segments.clone(), s.editor.playhead_ms)
                };
                let (snapped, guide) = self.snap_ms(target_ms, idx, dur_ms, ph, &segs);
                self.snap_guide_ms = guide;
                let mut s = self.state.lock();
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    seg.end_ms = snapped.max(seg.start_ms.saturating_add(100)).min(dur_ms);
                }
            }
        }
        cx.notify();
    }

    fn select_cue_opt_seek(&mut self, idx: usize, seek: bool, cx: &mut Context<Self>) {
        let (orig, tl) = {
            let mut s = self.state.lock();
            s.editor.selected_index = Some(idx);
            if let Some(seg) = s.editor.transcript.segments.get(idx) {
                let start = seg.start_ms;
                let a = seg.text.clone();
                let b = seg.translated_text.clone().unwrap_or_default();
                if seek {
                    s.editor.playhead_ms = start;
                    s.editor.player.seek_ms(start);
                }
                (a, b)
            } else {
                (String::new(), String::new())
            }
        };
        self.text_input.update(cx, |inp, cx| inp.set_value(orig, cx));
        self.tl_input.update(cx, |inp, cx| inp.set_value(tl, cx));
        cx.notify();
    }

    fn select_cue(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.select_cue_opt_seek(idx, true, cx);
    }
}

impl Render for SubtitleEditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            mica,
            transcript,
            media_name,
            peaks,
            duration_ms,
            playhead_ms,
            selected_idx,
            can_undo,
            can_redo,
            is_playing,
            audio_loaded,
            zoom,
            batch_opts,
            has_live_segs,
        ) = {
            let s = self.state.lock();
            let pos = if s.editor.audio_loaded && s.editor.player.is_playing() {
                s.editor.player.position_ms()
            } else {
                s.editor.playhead_ms
            };
            let b_opts: Vec<DropdownOption> = s
                .batch_queue
                .iter()
                .enumerate()
                .filter(|(_, item)| item.transcript.is_some())
                .map(|(i, item)| {
                    let fname = std::path::Path::new(&item.path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| item.path.clone());
                    DropdownOption::with_sub(
                        i.to_string(),
                        fname,
                        format!("{} cues", item.segments_count),
                        s.editor.media_filename.as_deref()
                            == std::path::Path::new(&item.path)
                                .file_name()
                                .and_then(|n| n.to_str()),
                    )
                })
                .collect();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.editor.transcript.clone(),
                s.editor.media_filename.clone(),
                s.editor.waveform_peaks.clone(),
                s.editor.duration_ms.max(1000),
                pos,
                s.editor.selected_index,
                !s.editor.undo_stack.is_empty(),
                !s.editor.redo_stack.is_empty(),
                s.editor.player.is_playing(),
                s.editor.audio_loaded,
                s.editor.timeline_zoom,
                b_opts,
                !s.live_transcript.segments.is_empty(),
            )
        };

        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);
        self.text_input
            .update(cx, |i, _| i.set_theme_mode(theme_mode));
        self.tl_input
            .update(cx, |i, _| i.set_theme_mode(theme_mode));

        // Find active subtitle at current playhead for the Cinema Preview Stage
        let active_cue = transcript
            .segments
            .iter()
            .find(|seg| playhead_ms >= seg.start_ms && playhead_ms <= seg.end_ms)
            .or_else(|| selected_idx.and_then(|i| transcript.segments.get(i)));

        // Dense Fluent Cue Table (Right pane)
        let mut table_rows = div().flex().flex_col();
        if transcript.segments.is_empty() {
            table_rows = table_rows.child(
                div()
                    .p(px(28.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(fluent_icon("editor", 24.0, t.text_muted))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("No subtitle cues loaded"),
                    )
                    .child(
                        div()
                            .max_w(px(380.0))
                            .text_xs()
                            .text_color(t.text_muted)
                            .child("Import an audio/video file, open a subtitle file (.srt, .vtt, .json), or choose a finished file from Batch Process."),
                    )
                    .when(has_live_segs, |d| {
                        d.child(
                            fluent_btn(t, false)
                                .id("nle-empty-load-live")
                                .h(px(28.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let live = s.live_transcript.clone();
                                    let max_end = live
                                        .segments
                                        .iter()
                                        .map(|x| x.end_ms)
                                        .max()
                                        .unwrap_or(0);
                                    s.editor.push_undo();
                                    s.editor.duration_ms = max_end + 1000;
                                    s.editor.selected_index = if live.segments.is_empty() {
                                        None
                                    } else {
                                        Some(0)
                                    };
                                    s.editor.transcript = live;
                                    cx.notify();
                                }))
                                .child("Load Current Live Session"),
                        )
                    }),
            );
        }
        for (idx, seg) in transcript.segments.iter().enumerate() {
            let selected = selected_idx == Some(idx);
            let cps = seg.chars_per_second();
            let cps_color = if cps > 22.0 {
                t.danger
            } else if cps > 17.0 {
                t.warning
            } else {
                t.success
            };
            let sp_name = seg
                .speaker_id
                .as_deref()
                .map(|id| transcript.speaker_display_name(id))
                .unwrap_or_else(|| "—".into());

            table_rows = table_rows.child(
                div()
                    .id(SharedString::from(format!("nle-row-{idx}")))
                    .px(px(10.0))
                    .py(px(7.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .bg(if selected { rgba(0x22d3ee18) } else { t.bg_input })
                    .hover(move |s| s.bg(t.bg_control))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_cue(idx, cx);
                    }))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(22.0))
                            .rounded(px(999.0))
                            .bg(if selected { t.accent } else { rgba(0x00000000) }),
                    )
                    .child(
                        div()
                            .w(px(28.0))
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(format!("{}", idx + 1)),
                    )
                    .child(
                        div()
                            .w(px(155.0))
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .child(format!(
                                "{} → {}",
                                fmt_srt_ts(seg.start_ms),
                                fmt_srt_ts(seg.end_ms)
                            )),
                    )
                    .child(
                        div()
                            .w(px(52.0))
                            .text_size(px(11.0))
                            .text_color(cps_color)
                            .child(format!("{cps:.1}")),
                    )
                    .child(
                        div()
                            .w(px(72.0))
                            .text_size(px(11.0))
                            .text_color(t.accent)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(sp_name),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(seg.text.clone()),
                            )
                            .when_some(seg.translated_text.clone(), |d, tl| {
                                d.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(tl),
                                )
                            }),
                    ),
            );
        }

        // Multi-Track NLE Timeline: GPU canvas() drawing Audio Waveform + Subtitle Blocks + Grips + Snap + Playhead!
        let peaks_paint = peaks.clone();
        let segs_paint = transcript.segments.clone();
        let dur_paint = duration_ms.max(1);
        let ph_paint = playhead_ms;
        let sel_paint = selected_idx;
        let snap_paint = self.snap_guide_ms;
        let bounds_slot = Arc::clone(&self.timeline_bounds);
        let track_min_w = (f32::from(window.viewport_size().width) - 160.0).max(600.0) * zoom.clamp(1.0, 12.0);
        let timeline_canvas = canvas(
            move |bounds, _window, _cx| {
                *bounds_slot.lock() = Some(bounds);
                bounds
            },
            move |bounds, _, window, _cx| {
                let origin = bounds.origin;
                let w = f32::from(bounds.size.width).max(1.0);
                let h = f32::from(bounds.size.height).max(1.0);
                let ox = f32::from(origin.x);
                let ms_to_x = |ms: u64| -> f32 {
                    ox + ((ms as f32 / dur_paint as f32).clamp(0.0, 1.0) * w)
                };

                // Track backgrounds: Ruler (0..22), Orig Sub (26..60), TL Sub (64..96), Waveform (102..h)
                let ruler_h = 22.0;
                let t1_y = 26.0;
                let t1_h = 34.0;
                let t2_y = 64.0;
                let t2_h = 32.0;
                let wf_y = 102.0;
                let wf_h = (h - wf_y - 6.0).max(24.0);

                // Track lane dividers
                for y in [ruler_h, t1_y + t1_h + 2.0, t2_y + t2_h + 3.0] {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(origin.x, px(f32::from(origin.y) + y)),
                            size(bounds.size.width, px(1.0)),
                        ),
                        if t.is_dark { rgb(0x323232) } else { rgb(0xd8d8d8) },
                    ));
                }

                // Ruler ticks (scaled cleanly with zoom so ticks stay crisp)
                let tick_count = (20.0 * zoom.clamp(1.0, 8.0)).round() as usize;
                for i in 0..=tick_count {
                    let x = ox + (i as f32 / tick_count.max(1) as f32) * w;
                    let is_major = i % 2 == 0;
                    let tick_h = if is_major { 11.0 } else { 5.0 };
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(x), px(f32::from(origin.y) + ruler_h - tick_h)),
                            size(px(1.0), px(tick_h)),
                        ),
                        if is_major { rgb(0x707070) } else { rgb(0x4a4a4a) },
                    ));
                }

                // Track 1 (Original Subtitles) & Track 2 (Translated Subtitles) blocks with trim grips
                for (idx, seg) in segs_paint.iter().enumerate() {
                    let x1 = ms_to_x(seg.start_ms);
                    let x2 = ms_to_x(seg.end_ms).max(x1 + 6.0);
                    let bw = x2 - x1;
                    let is_sel = sel_paint == Some(idx);

                    window.paint_quad(quad(
                        Bounds::new(
                            point(px(x1), px(f32::from(origin.y) + t1_y)),
                            size(px(bw), px(t1_h)),
                        ),
                        px(4.0),
                        if is_sel { rgba(0x22d3ee5c) } else { rgba(0x3b82f644) },
                        px(if is_sel { 1.5 } else { 1.0 }),
                        if is_sel { rgb(0x22d3ee) } else { rgb(0x60a5fa) },
                        BorderStyle::Solid,
                    ));

                    // Visible left/right edge trim handles for selected or wide cues
                    if bw >= 16.0 {
                        let grip_col = if is_sel { rgb(0xffffff) } else { rgba(0xffffff66) };
                        let gw = if is_sel { 4.0 } else { 2.5 };
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(x1 + 2.0), px(f32::from(origin.y) + t1_y + 7.0)),
                                size(px(gw), px(t1_h - 14.0)),
                            ),
                            grip_col,
                        ));
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(x2 - 2.0 - gw), px(f32::from(origin.y) + t1_y + 7.0)),
                                size(px(gw), px(t1_h - 14.0)),
                            ),
                            grip_col,
                        ));
                    }

                    if seg.translated_text.as_deref().is_some_and(|s| !s.is_empty()) {
                        window.paint_quad(quad(
                            Bounds::new(
                                point(px(x1), px(f32::from(origin.y) + t2_y)),
                                size(px(bw), px(t2_h)),
                            ),
                            px(4.0),
                            if is_sel { rgba(0x4ade804c) } else { rgba(0x22c55e30) },
                            px(if is_sel { 1.5 } else { 1.0 }),
                            if is_sel { rgb(0x4ade80) } else { rgba(0x4ade8088) },
                            BorderStyle::Solid,
                        ));
                    }
                }

                // Track 3: GPU Audio Waveform peaks
                let n = peaks_paint.len().max(1);
                let bar_w = (w / n as f32).max(1.5);
                let wf_mid = f32::from(origin.y) + wf_y + wf_h * 0.5;
                for (i, &amp) in peaks_paint.iter().enumerate() {
                    let bx = ox + (i as f32 / n as f32) * w;
                    let bh = (amp * wf_h * 0.9).max(2.0);
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(bx), px(wf_mid - bh * 0.5)),
                            size(px((bar_w - 0.6).max(1.0)), px(bh)),
                        ),
                        rgba(0x22d3ee88),
                    ));
                }

                // Amber Snap Guide Line when snapping to playhead or neighbor cue edge
                if let Some(s_ms) = snap_paint {
                    let sx = ms_to_x(s_ms);
                    window.paint_quad(fill(
                        Bounds::new(point(px(sx), origin.y), size(px(1.5), bounds.size.height)),
                        rgb(0xf59e0b),
                    ));
                }

                // Cyan Playhead Needle + small cap on ruler
                let ph_x = ms_to_x(ph_paint);
                window.paint_quad(fill(
                    Bounds::new(point(px(ph_x - 4.0), origin.y), size(px(10.0), px(7.0))),
                    rgb(0x22d3ee),
                ));
                window.paint_quad(fill(
                    Bounds::new(point(px(ph_x), origin.y), size(px(2.0), bounds.size.height)),
                    rgb(0x22d3ee),
                ));
            },
        )
        .w(px(track_min_w))
        .h_full();

        div()
            .id("nle-root")
            .size_full()
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                if this.drag_mode.is_some() {
                    this.apply_timeline_drag(f32::from(ev.position.x), cx);
                } else {
                    handle_scrollbar_drag_move(ev, window);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    end_scrollbar_drag();
                    if this.drag_mode.take().is_some() {
                        this.snap_guide_ms = None;
                        cx.notify();
                    }
                }),
            )
            // Top NLE Command Bar
            .child(
                div()
                    .h(px(44.0))
                    .px(px(12.0))
                    .bg(t.bg_window)
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                fluent_btn(t, true)
                                    .id("nle-import-media")
                                    .on_click(cx.listener(|this, _, _, _| {
                                        let st = this.state.clone();
                                        std::thread::spawn(move || {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .set_title("Import Audio or Video File")
                                                .add_filter(
                                                    "Audio & Video",
                                                    &[
                                                        "mp4", "mkv", "webm", "avi", "mov", "opus",
                                                        "mp3", "wav", "flac", "ogg", "m4a",
                                                    ],
                                                )
                                                .pick_file()
                                            {
                                                match decode_file_to_16khz_mono(&path) {
                                                    Ok(dec) => {
                                                        let mut s = st.lock();
                                                        let out_dev = s
                                                            .config
                                                            .audio
                                                            .preferred_output_device
                                                            .clone();
                                                        let _ = s.editor.player.load_pcm(
                                                            &dec.pcm_16khz,
                                                            dec.sample_rate,
                                                            out_dev.as_deref(),
                                                        );
                                                        s.editor.audio_loaded = true;
                                                        s.editor.waveform_peaks = dec.peaks;
                                                        s.editor.duration_ms =
                                                            dec.duration_ms.max(1000);
                                                        s.editor.media_filename = path
                                                            .file_name()
                                                            .map(|f| {
                                                                f.to_string_lossy().to_string()
                                                            });
                                                        s.set_notice(
                                                            InfoSeverity::Success,
                                                            format!(
                                                                "Loaded media {}",
                                                                path.display()
                                                            ),
                                                        );
                                                        s.notify_ui();
                                                    }
                                                    Err(e) => {
                                                        let mut s = st.lock();
                                                        s.set_notice(
                                                            InfoSeverity::Error,
                                                            format!("Media decode failed: {e}"),
                                                        );
                                                        s.notify_ui();
                                                    }
                                                }
                                            }
                                        });
                                    }))
                                    .child(fluent_icon("waveform", 14.0, t.accent_text))
                                    .child("Import Audio / Video"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-import-sub")
                                    .on_click(cx.listener(|this, _, _, _| {
                                        let st = this.state.clone();
                                        std::thread::spawn(move || {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .set_title(
                                                    "Import Subtitle File (.srt, .vtt, .json)",
                                                )
                                                .add_filter(
                                                    "Subtitles & JSON",
                                                    &["srt", "vtt", "json"],
                                                )
                                                .pick_file()
                                            {
                                                if let Ok(raw) = std::fs::read_to_string(&path) {
                                                    let ext = path
                                                        .extension()
                                                        .map(|e| {
                                                            e.to_string_lossy().to_lowercase()
                                                        })
                                                        .unwrap_or_default();
                                                    let title = path
                                                        .file_stem()
                                                        .map(|x| x.to_string_lossy().to_string())
                                                        .unwrap_or_else(|| "Imported".into());
                                                    let loaded = match ext.as_str() {
                                                        "json" => {
                                                            Transcript::from_json_compat(&raw).ok()
                                                        }
                                                        "vtt" => Some(import_vtt(&raw, title)),
                                                        _ => Some(import_srt(&raw, title)),
                                                    };
                                                    if let Some(tr) = loaded {
                                                        let max_end = tr
                                                            .segments
                                                            .iter()
                                                            .map(|x| x.end_ms)
                                                            .max()
                                                            .unwrap_or(10_000);
                                                        let mut s = st.lock();
                                                        s.editor.push_undo();
                                                        s.editor.duration_ms = s
                                                            .editor
                                                            .duration_ms
                                                            .max(max_end + 1000);
                                                        s.editor.transcript = tr;
                                                        s.editor.selected_index = Some(0);
                                                        s.notify_ui();
                                                    }
                                                }
                                            }
                                        });
                                    }))
                                    .child(fluent_icon("folder", 14.0, t.text_primary))
                                    .child("Import Subtitle"),
                            )
                            .child({
                                let has_batch = !batch_opts.is_empty();
                                let b_lbl = if has_batch {
                                    format!("Batch Results ({})", batch_opts.len())
                                } else {
                                    "Batch Results (0)".into()
                                };
                                let b_opts_click = batch_opts.clone();
                                let trig = combo_trigger_with_leading(
                                    t,
                                    Some(
                                        fluent_icon(
                                            "batch",
                                            13.0,
                                            if has_batch { t.accent } else { t.text_muted },
                                        )
                                        .into_any_element(),
                                    ),
                                    b_lbl,
                                    false,
                                )
                                .id("nle-batch-cb")
                                .w(px(164.0))
                                .h(px(30.0))
                                .when(!has_batch, |d| d.opacity(0.55).cursor_default())
                                .when(has_batch, |d| {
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
                                                        280.0,
                                                    ),
                                                    width: 280.0,
                                                    max_height: 280.0,
                                                    searchable: true,
                                                    options: b_opts_click.clone(),
                                                    on_select: Arc::new(move |idx_str| {
                                                        if let Ok(idx) = idx_str.parse::<usize>() {
                                                            st_cb
                                                                .lock()
                                                                .load_batch_item_into_editor(idx);
                                                        }
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    )
                                });
                                with_fluent_tooltip(
                                    trig,
                                    t,
                                    if has_batch {
                                        "Load a completed Batch Process file directly into the Subtitle Editor"
                                    } else {
                                        "No completed batch files yet — run files on the Batch Process page first"
                                    },
                                    !has_batch,
                                )
                            })
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-shift-minus")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.editor.push_undo();
                                        s.editor.transcript.shift_all(-250);
                                        cx.notify();
                                    }))
                                    .child("Shift -250ms"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-shift-plus")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.editor.push_undo();
                                        s.editor.transcript.shift_all(250);
                                        cx.notify();
                                    }))
                                    .child("Shift +250ms"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-split")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(idx) = s.editor.selected_index {
                                            if let Some(seg) = s.editor.transcript.segments.get(idx) {
                                                let mid = (seg.start_ms + seg.end_ms) / 2;
                                                s.editor.push_undo();
                                                s.editor.transcript.split_segment(idx, mid);
                                            }
                                        }
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("split", 13.0, t.text_primary))
                                    .child("Split"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-merge")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(idx) = s.editor.selected_index {
                                            s.editor.push_undo();
                                            s.editor.transcript.merge_with_next(idx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("merge", 13.0, t.text_primary))
                                    .child("Merge"),
                            )
                            .child(
                                toolbar_icon_btn(t, "undo", false)
                                    .id("nle-undo")
                                    .opacity(if can_undo { 1.0 } else { 0.45 })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.lock().editor.undo();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                toolbar_icon_btn(t, "redo", false)
                                    .id("nle-redo")
                                    .opacity(if can_redo { 1.0 } else { 0.45 })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.lock().editor.redo();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-exp-srt")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        export_from_editor(this, ExportFormat::Srt);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("export", 13.0, t.text_primary))
                                    .child("SRT"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-exp-vtt")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        export_from_editor(this, ExportFormat::Vtt);
                                        cx.notify();
                                    }))
                                    .child("VTT"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-exp-ass")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        export_from_editor(this, ExportFormat::Ass);
                                        cx.notify();
                                    }))
                                    .child("ASS"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("nle-exp-lrc")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        export_from_editor(this, ExportFormat::Lrc);
                                        cx.notify();
                                    }))
                                    .child("LRC"),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("nle-exp-json")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        export_from_editor(this, ExportFormat::Json);
                                        cx.notify();
                                    }))
                                    .child("Save Project"),
                            ),
                    ),
            )
            // Upper Split Workspace: Left Cinema Preview & Inspector | Right Cue Table
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .gap(px(10.0))
                    .p(px(10.0))
                    // Left: Cinema Stage + Transport + Selected Cue Inspector
                    .child(
                        div()
                            .w(px(520.0))
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            // Cinema Preview Viewport with Burned-In Subtitle Preview
                            .child(
                                div()
                                    .flex_1()
                                    .min_h(px(210.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(0x111111))
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .p(px(16.0))
                                    .flex()
                                    .flex_col()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .text_size(px(11.0))
                                            .text_color(t.text_muted)
                                            .child(
                                                media_name.unwrap_or_else(|| {
                                                    "No media attached — click Import Audio / Video".into()
                                                }),
                                            )
                                            .child(format!(
                                                "{} / {}",
                                                fmt_srt_ts(playhead_ms),
                                                fmt_srt_ts(duration_ms)
                                            )),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap(px(4.0))
                                            .when_some(active_cue, |d, cue| {
                                                d.child(
                                                    div()
                                                        .px(px(14.0))
                                                        .py(px(6.0))
                                                        .rounded(px(4.0))
                                                        .bg(rgba(0x000000b8))
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(0xffffff))
                                                        .child(cue.text.clone()),
                                                )
                                                .when_some(cue.translated_text.clone(), |d2, tl| {
                                                    d2.child(
                                                        div()
                                                            .px(px(12.0))
                                                            .py(px(4.0))
                                                            .rounded(px(4.0))
                                                            .bg(rgba(0x000000a0))
                                                            .text_xs()
                                                            .text_color(t.accent)
                                                            .child(tl),
                                                    )
                                                })
                                            }),
                                    ),
                            )
                            // Transport Bar
                            .child(
                                group_box(t)
                                    .py(px(8.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                fluent_btn(t, is_playing)
                                                    .id("nle-play")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        let s = this.state.lock();
                                                        if s.editor.audio_loaded {
                                                            if s.editor.player.is_playing() {
                                                                s.editor.player.pause();
                                                            } else {
                                                                let pos = s.editor.playhead_ms;
                                                                s.editor.player.seek_ms(pos);
                                                                s.editor.player.play();
                                                            }
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(fluent_icon(
                                                        if is_playing { "pause" } else { "play" },
                                                        13.0,
                                                        if is_playing { t.accent_text } else { t.text_primary },
                                                    ))
                                                    .child(if is_playing { "Pause" } else { "Play" }),
                                            )
                                            .child(
                                                fluent_btn(t, false)
                                                    .id("nle-prev-cue")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        let cur = this.state.lock().editor.selected_index.unwrap_or(0);
                                                        if cur > 0 {
                                                            this.select_cue(cur - 1, cx);
                                                        }
                                                    }))
                                                    .child("Prev Cue"),
                                            )
                                            .child(
                                                fluent_btn(t, false)
                                                    .id("nle-next-cue")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        let (cur, len) = {
                                                            let s = this.state.lock();
                                                            (s.editor.selected_index.unwrap_or(0), s.editor.transcript.segments.len())
                                                        };
                                                        if cur + 1 < len {
                                                            this.select_cue(cur + 1, cx);
                                                        }
                                                    }))
                                                    .child("Next Cue"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(if audio_loaded { t.success } else { t.text_muted })
                                            .child(if audio_loaded { "Audio synced" } else { "No audio loaded" }),
                                    ),
                            )
                            // Selected Cue Inspector
                            .child(
                                group_box(t)
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(t.text_secondary)
                                                    .child(match selected_idx {
                                                        Some(i) => format!("Cue #{} Inspector", i + 1),
                                                        None => "Cue Inspector".into(),
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .gap(px(4.0))
                                                    .child(
                                                        fluent_btn(t, false)
                                                            .id("nle-s-m")
                                                            .h(px(24.0))
                                                            .px(px(7.0))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                nudge_selected(this, -100, 0);
                                                                cx.notify();
                                                            }))
                                                            .child("Start -0.1s"),
                                                    )
                                                    .child(
                                                        fluent_btn(t, false)
                                                            .id("nle-s-p")
                                                            .h(px(24.0))
                                                            .px(px(7.0))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                nudge_selected(this, 100, 0);
                                                                cx.notify();
                                                            }))
                                                            .child("Start +0.1s"),
                                                    )
                                                    .child(
                                                        fluent_btn(t, false)
                                                            .id("nle-e-m")
                                                            .h(px(24.0))
                                                            .px(px(7.0))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                nudge_selected(this, 0, -100);
                                                                cx.notify();
                                                            }))
                                                            .child("End -0.1s"),
                                                    )
                                                    .child(
                                                        fluent_btn(t, false)
                                                            .id("nle-e-p")
                                                            .h(px(24.0))
                                                            .px(px(7.0))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                nudge_selected(this, 0, 100);
                                                                cx.notify();
                                                            }))
                                                            .child("End +0.1s"),
                                                    ),
                                            ),
                                    )
                                    .child(self.text_input.clone())
                                    .child(self.tl_input.clone()),
                            ),
                    )
                    // Right: Dense Fluent Cue Table
                    .child(
                        group_box(t)
                            .flex_1()
                            .h_full()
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
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_secondary)
                                            .child(div().w(px(30.0)).child("#"))
                                            .child(div().w(px(155.0)).child("Timecode"))
                                            .child(div().w(px(52.0)).child("CPS"))
                                            .child(div().w(px(72.0)).child("Speaker"))
                                            .child("Subtitle / Translation"),
                                    )
                                    .child(
                                        fluent_btn(t, false)
                                            .id("nle-add-cue")
                                            .h(px(24.0))
                                            .px(px(8.0))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let new_idx = {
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
                                                    s.editor.duration_ms =
                                                        s.editor.duration_ms.max(start + 3000);
                                                    s.editor.transcript.segments.len() - 1
                                                };
                                                this.select_cue(new_idx, cx);
                                            }))
                                            .child(fluent_icon("plus", 12.0, t.text_primary))
                                            .child("Add Cue"),
                                    ),
                            )
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .child(
                                        div()
                                            .id("nle-cue-scroll")
                                            .size_full()
                                            .overflow_y_scroll()
                                            .track_scroll(&self.cue_scroll)
                                            .child(table_rows),
                                    )
                                    .child(fluent_v_scrollbar(t, &self.cue_scroll)),
                            ),
                    ),
            )
            // Bottom Full-Width Multi-Track NLE Timeline (GPU canvas())
            .child(
                div()
                    .h(px(205.0))
                    .mx(px(10.0))
                    .mb(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_canvas)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .overflow_hidden()
                    // Track Headers Column (with Zoom & Snap Controls)
                    .child(
                        div()
                            .w(px(164.0))
                            .flex_shrink_0()
                            .h_full()
                            .bg(t.bg_card)
                            .border_r_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .h(px(23.0))
                                    .px(px(6.0))
                                    .border_b_1()
                                    .border_color(t.border_subtle)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_muted)
                                            .child(format!("{zoom:.1}x")),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .id("nle-zoom-out")
                                                    .w(px(18.0))
                                                    .h(px(17.0))
                                                    .rounded(px(3.0))
                                                    .bg(t.bg_control)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(11.0))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        let mut s = this.state.lock();
                                                        s.editor.timeline_zoom =
                                                            (s.editor.timeline_zoom / 1.5).max(1.0);
                                                        cx.notify();
                                                    }))
                                                    .child("-"),
                                            )
                                            .child(
                                                div()
                                                    .id("nle-zoom-in")
                                                    .w(px(18.0))
                                                    .h(px(17.0))
                                                    .rounded(px(3.0))
                                                    .bg(t.bg_control)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(11.0))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        let mut s = this.state.lock();
                                                        s.editor.timeline_zoom =
                                                            (s.editor.timeline_zoom * 1.5).min(12.0);
                                                        cx.notify();
                                                    }))
                                                    .child("+"),
                                            )
                                            .child(
                                                div()
                                                    .id("nle-zoom-fit")
                                                    .h(px(17.0))
                                                    .px(px(4.0))
                                                    .rounded(px(3.0))
                                                    .bg(t.bg_control)
                                                    .flex()
                                                    .items_center()
                                                    .text_size(px(9.5))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.state.lock().editor.timeline_zoom = 1.0;
                                                        cx.notify();
                                                    }))
                                                    .child("Fit"),
                                            )
                                            .child(
                                                div()
                                                    .id("nle-snap-tgl")
                                                    .h(px(17.0))
                                                    .px(px(4.0))
                                                    .rounded(px(3.0))
                                                    .bg(if self.snap_enabled { rgba(0x22d3ee2e) } else { t.bg_control })
                                                    .border_1()
                                                    .border_color(if self.snap_enabled { t.accent } else { t.border_subtle })
                                                    .flex()
                                                    .items_center()
                                                    .text_size(px(9.5))
                                                    .text_color(if self.snap_enabled { t.accent } else { t.text_muted })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.snap_enabled = !this.snap_enabled;
                                                        cx.notify();
                                                    }))
                                                    .child("Snap"),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(38.0))
                                    .px(px(10.0))
                                    .border_b_1()
                                    .border_color(t.border_subtle)
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("S1 · Original (drag)"),
                            )
                            .child(
                                div()
                                    .h(px(36.0))
                                    .px(px(10.0))
                                    .border_b_1()
                                    .border_color(t.border_subtle)
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .text_color(t.accent)
                                    .child("S2 · Translated"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .px(px(10.0))
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("A1 · Waveform"),
                            ),
                    )
                    // Interactive Zoomable/Scrollable GPU Canvas Track Area
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .bg(t.bg_input)
                            .child(
                                div()
                                    .id("nle-timeline-area")
                                    .size_full()
                                    .overflow_x_scroll()
                                    .track_scroll(&self.timeline_scroll)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                            let Some(bounds) = *this.timeline_bounds.lock() else {
                                                return;
                                            };
                                            let ox = f32::from(bounds.origin.x);
                                            let oy = f32::from(bounds.origin.y);
                                            let w = f32::from(bounds.size.width).max(1.0);
                                            let local_x = f32::from(ev.position.x) - ox;
                                            let local_y = f32::from(ev.position.y) - oy;
                                            let rel = (local_x / w).clamp(0.0, 1.0);
                                            let dur = this.state.lock().editor.duration_ms.max(1000);
                                            let target_ms = (rel * dur as f32).round() as u64;

                                            // Check hit on S1 (26..60) or S2 (64..96) cue lanes for move / trim
                                            let on_cue_lane = (24.0..=62.0).contains(&local_y)
                                                || (62.0..=98.0).contains(&local_y);
                                            let mut select_idx = None;
                                            let mut new_drag = TimelineDrag::ScrubPlayhead;
                                            if on_cue_lane {
                                                let segs = this
                                                    .state
                                                    .lock()
                                                    .editor
                                                    .transcript
                                                    .segments
                                                    .clone();
                                                let edge_px = 7.0;
                                                for (idx, seg) in segs.iter().enumerate() {
                                                    let x1 = (seg.start_ms as f32 / dur as f32) * w;
                                                    let x2 = ((seg.end_ms as f32 / dur as f32) * w)
                                                        .max(x1 + 6.0);
                                                    if local_x >= x1 - edge_px
                                                        && local_x <= x2 + edge_px
                                                    {
                                                        select_idx = Some(idx);
                                                        if (local_x - x1).abs() <= edge_px
                                                            && (x2 - x1) > 12.0
                                                        {
                                                            new_drag = TimelineDrag::TrimStart { idx };
                                                        } else if (local_x - x2).abs() <= edge_px
                                                            && (x2 - x1) > 12.0
                                                        {
                                                            new_drag = TimelineDrag::TrimEnd { idx };
                                                        } else {
                                                            new_drag = TimelineDrag::MoveCue {
                                                                idx,
                                                                grab_offset_ms: target_ms as i64
                                                                    - seg.start_ms as i64,
                                                                cue_len_ms: seg
                                                                    .end_ms
                                                                    .saturating_sub(seg.start_ms)
                                                                    .max(100),
                                                            };
                                                        }
                                                        break;
                                                    }
                                                }
                                            }

                                            this.drag_mode = Some(new_drag);
                                            if let Some(i) = select_idx {
                                                // Push ONE undo snapshot for the entire drag gesture
                                                this.state.lock().editor.push_undo();
                                                this.select_cue_opt_seek(i, false, cx);
                                            } else {
                                                let mut s = this.state.lock();
                                                s.editor.playhead_ms = target_ms;
                                                s.editor.player.seek_ms(target_ms);
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child(timeline_canvas),
                            )
                            .child(fluent_h_scrollbar(t, &self.timeline_scroll)),
                    ),
            )
    }
}

fn nudge_selected(win: &SubtitleEditorWindow, start_delta: i64, end_delta: i64) {
    let mut s = win.state.lock();
    if let Some(idx) = s.editor.selected_index {
        s.editor.push_undo();
        if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
            if start_delta < 0 {
                seg.start_ms = seg.start_ms.saturating_sub(start_delta.unsigned_abs());
            } else {
                seg.start_ms = seg
                    .start_ms
                    .saturating_add(start_delta as u64)
                    .min(seg.end_ms.saturating_sub(100));
            }
            if end_delta < 0 {
                seg.end_ms = seg
                    .end_ms
                    .saturating_sub(end_delta.unsigned_abs())
                    .max(seg.start_ms + 100);
            } else {
                seg.end_ms = seg.end_ms.saturating_add(end_delta as u64);
            }
        }
    }
}

fn export_from_editor(win: &SubtitleEditorWindow, fmt: ExportFormat) {
    let mut s = win.state.lock();
    if fmt == ExportFormat::Json {
        s.sync_editor_to_active_project();
    }
    let dir = s.paths.exports_dir.clone();
    let tr = s.editor.transcript.clone();
    let stem = tr.title.replace([' ', '/', '\\', ':'], "_");
    match export_transcript_to_file(&tr, &dir, &stem, fmt, &ExportOptions::default()) {
        Ok(p) => s.set_notice(InfoSeverity::Success, format!("Exported -> {}", p.display())),
        Err(e) => s.set_notice(InfoSeverity::Error, format!("Export failed: {e}")),
    }
}
