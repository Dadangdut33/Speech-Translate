use super::*;

impl SubtitleEditorWindow {
    pub(super) fn snap_ms(
        &self,
        candidate: u64,
        skip_idx: usize,
        duration_ms: u64,
        playhead_ms: u64,
        segs: &[Segment],
    ) -> (u64, Option<u64>) {
        if !self.snap_enabled {
            return (candidate.min(duration_ms), None);
        }
        // A fixed time threshold makes snapping unusable at both zoom extremes.
        let width = self
            .timeline_bounds
            .lock()
            .as_ref()
            .map_or(1.0, |b| f32::from(b.size.width));
        let threshold = (duration_ms as f32 * 8.0 / width.max(1.0))
            .round()
            .clamp(1., 1000.) as u64;
        if candidate.abs_diff(playhead_ms) <= threshold {
            return (playhead_ms, Some(playhead_ms));
        }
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

        for (i, seg) in segs.iter().enumerate() {
            if i == skip_idx {
                continue;
            }
            check(seg.start_ms);
            check(seg.end_ms);
        }
        (best_ms.min(duration_ms), snapped_to)
    }

    pub(super) fn apply_timeline_drag(&mut self, mouse_x: f32, cx: &mut Context<Self>) {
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

        if self.drag_pending {
            self.state.lock().editor.push_undo();
            self.drag_pending = false;
        }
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
                let mut s = self.state.lock();
                let (segs, ph) = (&s.editor.transcript.segments, s.editor.playhead_ms);
                let (snapped_s, guide_s) = self.snap_ms(raw_start, idx, dur_ms, ph, segs);
                let (snapped_e, guide_e) =
                    self.snap_ms(raw_start.saturating_add(cue_len_ms), idx, dur_ms, ph, segs);
                let (final_start, guide) = if guide_s.is_some()
                    && (guide_e != Some(ph)
                        || (guide_s == Some(ph)
                            && ph.abs_diff(raw_start) <= ph.abs_diff(raw_start + cue_len_ms)))
                {
                    (snapped_s.min(max_start), guide_s)
                } else if guide_e.is_some() {
                    (snapped_e.saturating_sub(cue_len_ms).min(max_start), guide_e)
                } else {
                    (raw_start, None)
                };
                self.snap_guide_ms = guide;
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    let delta = final_start as i64 - seg.start_ms as i64;
                    for word in &mut seg.words {
                        word.start_ms = word.start_ms.saturating_add_signed(delta);
                        word.end_ms = word.end_ms.saturating_add_signed(delta);
                    }
                    seg.start_ms = final_start;
                    seg.end_ms = final_start.saturating_add(cue_len_ms);
                }
            }
            TimelineDrag::TrimStart { idx } => {
                let mut s = self.state.lock();
                let (segs, ph) = (&s.editor.transcript.segments, s.editor.playhead_ms);
                let (snapped, guide) = self.snap_ms(target_ms, idx, dur_ms, ph, segs);
                self.snap_guide_ms = guide;
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    seg.start_ms = snapped.min(seg.end_ms.saturating_sub(100));
                }
            }
            TimelineDrag::TrimEnd { idx } => {
                let mut s = self.state.lock();
                let (segs, ph) = (&s.editor.transcript.segments, s.editor.playhead_ms);
                let (snapped, guide) = self.snap_ms(target_ms, idx, dur_ms, ph, segs);
                self.snap_guide_ms = guide;
                if let Some(seg) = s.editor.transcript.segments.get_mut(idx) {
                    seg.end_ms = snapped.max(seg.start_ms.saturating_add(100)).min(dur_ms);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn select_cue_opt_seek(&mut self, idx: usize, seek: bool, cx: &mut Context<Self>) {
        self.cue_page = idx / 100;
        {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            ed.selected_index = Some(idx);
            if seek && let Some(seg) = ed.transcript.segments.get(idx) {
                ed.playhead_ms = seg.start_ms;
                ed.player.seek_ms(ed.playhead_ms);
            }
        }
        self.refresh_inputs(cx);
        cx.notify();
    }

    pub(super) fn select_cue(&mut self, idx: usize, cx: &mut Context<Self>) {
        if self.lane != Lane::Translation {
            self.lane = Lane::Subtitle;
        }
        self.select_cue_opt_seek(idx, true, cx);
    }
}

pub(super) fn nudge_selected(win: &SubtitleEditorWindow, start_delta: i64, end_delta: i64) {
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
            let end = seg.end_ms;
            s.editor.duration_ms = s.editor.duration_ms.max(end.saturating_add(500));
            s.editor.changed();
        }
    }
}

pub(super) fn hit_test(
    segs: &[Segment],
    x: f32,
    y: f32,
    width: f32,
    duration: u64,
    time: u64,
    selected: Option<usize>,
) -> Option<(usize, TimelineDrag)> {
    let translated = (64.0..96.0).contains(&y);
    if !translated && !(26.0..60.0).contains(&y) {
        return None;
    }
    let mut best = None;
    let mut score = f32::INFINITY;
    for (idx, s) in segs.iter().enumerate() {
        if translated && s.translated_text.as_deref().unwrap_or("").is_empty() {
            continue;
        }
        let left = s.start_ms as f32 / duration as f32 * width;
        let right = (s.end_ms as f32 / duration as f32 * width).max(left + 6.);
        if x < left - 4. || x > right + 4. {
            continue;
        }
        let edge = ((right - left) * 0.3).min(8.);
        let mode = if x <= left + edge {
            TimelineDrag::TrimStart { idx }
        } else if x >= right - edge {
            TimelineDrag::TrimEnd { idx }
        } else {
            TimelineDrag::MoveCue {
                idx,
                grab_offset_ms: time as i64 - s.start_ms as i64,
                cue_len_ms: s.duration_ms().max(100),
            }
        };
        let distance = if x >= left && x <= right {
            0.
        } else {
            (x - left).abs().min((x - right).abs())
        };
        if distance < score || (distance == score && selected == Some(idx)) {
            best = Some((idx, mode));
            score = distance;
        }
    }
    best
}

pub(super) fn ruler_step(scale: f32) -> u64 {
    [
        100, 250, 500, 1000, 2000, 5000, 10000, 15000, 30000, 60000, 120000, 300000, 600000,
        1800000, 3600000,
    ]
    .into_iter()
    .find(|v| *v as f32 * scale >= 86.)
    .unwrap_or(3600000)
}

pub(super) fn timeline_labels(
    t: FluentTheme,
    tr: &Transcript,
    width: f32,
    dur: u64,
    scroll: f32,
    viewport: f32,
) -> Vec<Div> {
    let mut labels = vec![];
    let scale = width / dur.max(1) as f32;
    let step = ruler_step(scale);
    let first = (scroll / scale) as u64 / step * step;
    let last = dur.min(((scroll + viewport) / scale) as u64);
    for time in (first..=last).step_by(step as usize) {
        let sec = time / 1000;
        let text = if step < 1000 {
            format!("{:02}:{:02}.{:02}", sec / 60, sec % 60, time % 1000 / 10)
        } else {
            format!("{:02}:{:02}", sec / 60, sec % 60)
        };
        labels.push(
            div()
                .absolute()
                .left(px(time as f32 * scale + 5.))
                .top(px(0.))
                .text_size(px(10.))
                .text_color(t.text_secondary)
                .child(text),
        );
    }
    for (row, lane) in tracks::rows(tr, false).into_iter().enumerate() {
        for seg in lane.segments(tr) {
            let start = seg.start_ms as f32 * scale;
            let w = (seg.duration_ms() as f32 * scale).max(6.);
            if start > scroll + viewport || start + w < scroll {
                continue;
            }
            let y = tracks::RULER + row as f32 * tracks::HEIGHT + 3.;
            let value = if lane.linked() {
                seg.translated_text.as_deref()
            } else {
                Some(seg.text.as_str())
            };
            let Some(value) = value else { continue };
            if w > 32. {
                labels.push(
                    div()
                        .absolute()
                        .left(px(start + 9.))
                        .top(px(y + 7.))
                        .w(px(w - 18.))
                        .truncate()
                        .text_xs()
                        .text_color(t.text_primary)
                        .child(value.replace(['\n', '\r'], " ")),
                );
            }
            if lane.linked() {
                continue;
            }
            for x in [start, start + w - (w * 0.3).min(8.)] {
                labels.push(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px((w * 0.3).min(8.)))
                        .h(px(32.))
                        .cursor(CursorStyle::ResizeLeftRight),
                );
            }
        }
    }
    labels
}

pub(super) fn zoom_offset(old: f32, new: f32, offset: f32, pointer: f32, viewport: f32) -> f32 {
    (pointer - (pointer - offset) * new / old).clamp(-viewport * (new - 1.), 0.)
}

impl SubtitleEditorWindow {
    pub(super) fn zoom_to(&mut self, target: f32, pointer: Option<Pixels>) {
        let bounds = self.timeline_scroll.bounds();
        let width = f32::from(bounds.size.width).max(1.);
        let offset = f32::from(self.timeline_scroll.offset().x);
        let (old, new, playhead) = {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            let old = ed.timeline_zoom;
            ed.timeline_zoom = (target.clamp(1., 128.) * 5.).round() / 5.;
            (
                old,
                ed.timeline_zoom,
                ed.playhead_ms as f32 / ed.duration_ms.max(1) as f32 * width * old + offset,
            )
        };
        let anchor = pointer
            .map(|x| f32::from(x - bounds.origin.x))
            .unwrap_or_else(|| {
                if (0.0..=width).contains(&playhead) {
                    playhead
                } else {
                    width / 2.
                }
            });
        self.timeline_scroll.set_offset(point(
            px(zoom_offset(old, new, offset, anchor, width)),
            px(0.),
        ));
    }
}

impl SubtitleEditorWindow {
    pub(super) fn timeline_bar(
        &self,
        t: FluentTheme,
        zoom: f32,
        pos: u64,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .h(px(38.))
            .flex_shrink_0()
            .mx(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_xs()
            .child(fluent_icon("waveform", 14., t.accent))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Timeline"))
            .child(div().text_color(t.accent).child(fmt_srt_ts(pos)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_color(t.text_muted)
                    .child("Ctrl/Cmd+B split   ·   Ctrl/Cmd+M merge   ·   Ctrl/Cmd+wheel zoom"),
            )
            .child(
                fluent_btn(t, self.snap_enabled)
                    .id("snap")
                    .h(px(26.))
                    .child("Snap")
                    .on_click(cx.listener(|a, _, w, cx| {
                        a.snap_enabled = !a.snap_enabled;
                        w.focus(&a.focus, cx);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_color(t.text_secondary)
                    .child(format!("{zoom:.1}×")),
            )
            .child(
                div().flex().w(px(170.)).child(
                    fluent_slider(
                        "timeline-zoom",
                        t,
                        zoom.log2() / 7.,
                        cx.listener(|a, v: &f32, w, cx| {
                            w.focus(&a.focus, cx);
                            a.zoom_to(2_f32.powf(*v * 7.), None);
                            cx.notify();
                        }),
                    )
                    .debug_selector(|| "timeline-zoom".into()),
                ),
            )
            .child(
                fluent_btn(t, false)
                    .id("fit")
                    .h(px(26.))
                    .child("Fit")
                    .on_click(cx.listener(|a, _, w, cx| {
                        w.focus(&a.focus, cx);
                        a.zoom_to(1., None);
                        cx.notify();
                    })),
            )
    }
}
