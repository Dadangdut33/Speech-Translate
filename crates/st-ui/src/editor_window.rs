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
mod confirm;
use confirm::Confirm;
mod studio;
mod style;
mod timecode;
mod tracks;
mod video;
use st_core::{
    ExportFormat, ExportOptions, Segment, Transcript, export_transcript_to_file, import_srt,
    import_vtt, subtitle::fmt_srt_ts,
};
use std::sync::Arc;
use std::time::Duration;
use studio::{Delivery, Panel};
use tracks::Lane;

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
    hub_search: Entity<FluentTextInput>,
    hub_filter: crate::state::MediaHubFilter,
    hub_sort: crate::state::MediaHubSort,
    hub_page: usize,
    hub_filter_req: Arc<Mutex<Option<crate::state::MediaHubFilter>>>,
    hub_sort_req: Arc<Mutex<Option<crate::state::MediaHubSort>>>,
    recent_scroll: ScrollHandle,
    recent_images: crate::pages::batch::Thumbnails,
    recent_ready: usize,
    cue_scroll: ScrollHandle,
    panel_scroll: ScrollHandle,
    drag_pending: bool,
    lane_scroll: ScrollHandle,
    timeline_scroll: ScrollHandle,
    timeline_bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    columns: crate::columns::Columns,
    drag_mode: Option<TimelineDrag>,
    snap_enabled: bool,
    snap_guide_ms: Option<u64>,
    focus: FocusHandle,
    confirm: Option<Confirm>,
    typing: Option<(usize, bool, u64)>,
    lane: Lane,
    track_request: Arc<Mutex<Option<(Lane, String)>>>,
    panel: Panel,
    previous_panel: Panel,
    preview_width: f32,
    timeline_height: f32,
    resizing: Option<bool>,
    revision: u64,
    cue_page: usize,
    track_input: Entity<FluentTextInput>,
    editing_duration: bool,
    duration_scrub: Option<timecode::Scrub>,
    duration_input: Entity<FluentTextInput>,
    shift_input: Entity<FluentTextInput>,
    video: video::Preview,
    delivery: Delivery,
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
        let handle = state.lock().editor_win;
        if let Some(existing) = handle {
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
                {
                    let mut s = state_clone.lock();
                    s.editor_win = Some(window.window_handle());
                    s.notify_ui();
                }
                let (is_dark, mica) = {
                    let s = state_clone.lock();
                    (
                        FluentTheme::from_mode(s.config.theme).is_dark,
                        s.config.enable_mica_backdrop,
                    )
                };
                apply_fluent_window_backdrop(window, is_dark, mica);
                AppState::check_editor_freshness(&state_clone);

                cx.new(|cx| {
                    crate::platform::guard_window_input(window, cx);
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    let close = state_clone.clone();
                    window.on_window_should_close(cx, move |_, _| {
                        let mut s = close.lock();
                        if s.editor.saving {
                            return false;
                        }
                        if !s.editor.dirty() {
                            return true;
                        }
                        s.editor.close_requested = true;
                        false
                    });
                    let st_close = Arc::clone(&state_clone);
                    cx.on_release(move |_, _| {
                        let mut s = st_close.lock();
                        s.editor_win = None;
                        s.notify_ui();
                        s.editor.opening_project = None;
                        s.editor.home = true;
                        s.editor.clock = None;
                        s.editor.player.pause();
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
                        FluentTextInput::new_multiline(t0, "Subtitle text...", 56., false, cx)
                    });
                    let tl_input = cx.new(|cx| {
                        FluentTextInput::new_multiline(
                            tl0,
                            "Translated subtitle text...",
                            56.,
                            false,
                            cx,
                        )
                    });

                    let duration_input =
                        cx.new(|cx| FluentTextInput::new("", "00:00:00.000", false, cx));
                    let hub_search = cx.new(|cx| {
                        FluentTextInput::new(
                            "",
                            "Search projects by title, tag, language, or engine...",
                            false,
                            cx,
                        )
                    });
                    let mut subs = Vec::new();
                    subs.push(cx.subscribe(
                        &hub_search,
                        |a: &mut SubtitleEditorWindow, _, ev: &TextInputEvent, cx| {
                            if matches!(ev, TextInputEvent::Changed(_)) {
                                a.hub_page = 0;
                                cx.notify();
                            }
                        },
                    ));
                    subs.push(cx.subscribe_in(
                        &duration_input,
                        window,
                        |a: &mut SubtitleEditorWindow, _, ev: &TextInputEvent, w, cx| {
                            if let TextInputEvent::Submit(value) = ev {
                                a.set_duration(value, cx);
                                w.focus(&a.focus, cx);
                            }
                        },
                    ));
                    subs.push(cx.on_blur(
                        &duration_input.read(cx).focus_handle(cx),
                        window,
                        |a: &mut SubtitleEditorWindow, _, cx| {
                            if a.editing_duration {
                                let value = a.duration_input.read(cx).value().to_owned();
                                a.set_duration(&value, cx);
                            }
                        },
                    ));
                    for (input, translated) in [(&text_input, false), (&tl_input, true)] {
                        subs.push(cx.subscribe(
                            input,
                            move |this: &mut SubtitleEditorWindow, _, ev: &TextInputEvent, cx| {
                                let TextInputEvent::Changed(v) = ev else {
                                    return;
                                };
                                if this.confirm.is_some() {
                                    return;
                                }
                                let mut s = this.state.lock();
                                let ed = &mut s.editor;
                                let Some(i) = ed
                                    .selected_index
                                    .filter(|&i| i < ed.transcript.segments.len())
                                else {
                                    return;
                                };
                                let key = (i, translated, ed.revision);
                                let locked = {
                                    let seg = &ed.transcript.segments[i];
                                    if translated {
                                        seg.translation_locked
                                    } else {
                                        seg.text_locked
                                    }
                                };
                                if locked {
                                    let restore = {
                                        let seg = &ed.transcript.segments[i];
                                        if translated {
                                            seg.translated_text.clone().unwrap_or_default()
                                        } else {
                                            seg.text.clone()
                                        }
                                    };
                                    ed.message = if translated {
                                        "Translation is locked. Click the lock icon to edit.".into()
                                    } else {
                                        "Transcribed text is locked. Click the lock icon to edit."
                                            .into()
                                    };
                                    ed.changed();
                                    drop(s);
                                    let target = if translated {
                                        this.tl_input.clone()
                                    } else {
                                        this.text_input.clone()
                                    };
                                    target.update(cx, |inp, cx| inp.set_value(restore, cx));
                                    cx.notify();
                                    return;
                                }
                                if this.typing != Some(key) {
                                    ed.push_undo();
                                    this.typing = Some(key);
                                }
                                let seg = &mut ed.transcript.segments[i];
                                if translated {
                                    seg.translated_text = (!v.trim().is_empty()).then(|| v.clone());
                                } else {
                                    seg.text = v.clone();
                                }
                                drop(s);
                                cx.notify();
                            },
                        ));
                    }

                    // Poll more frequently only for active original-rate playback.
                    cx.spawn(async move |weak, cx| {
                        let mut interval = 50;
                        loop {
                            cx.background_executor()
                                .timer(Duration::from_millis(interval))
                                .await;
                            let ok = weak
                                .update(cx, |this, cx| {
                                    this.poll_prompts(cx);
                                    let request = this.track_request.lock().take();
                                    if let Some((lane, action)) = request {
                                        this.track_action(lane, &action, cx);
                                    }
                                    let mut hub_changed = false;
                                    if let Some(next_filter) = this.hub_filter_req.lock().take() {
                                        this.hub_filter = next_filter;
                                        this.hub_page = 0;
                                        hub_changed = true;
                                    }
                                    if let Some(next_sort) = this.hub_sort_req.lock().take() {
                                        this.hub_sort = next_sort;
                                        this.hub_page = 0;
                                        hub_changed = true;
                                    }
                                    let (running, changed, repaint) = {
                                        let mut s = this.state.lock();
                                        let ed = &mut s.editor;
                                        let playing = ed.clock.is_some();
                                        ed.tick(std::time::Instant::now());
                                        let busy = ed.opening_project.is_some()
                                            || ed.audio_request.is_some()
                                            || ed.importing
                                            || this.video.loading_label().is_some();
                                        (
                                            playing,
                                            ed.revision != this.revision,
                                            (busy && s.config.animations.enabled)
                                                || s.config.video_preview != this.video.settings,
                                        )
                                    };
                                    interval = if running
                                        && this.video.settings.rate
                                            == st_core::config::PreviewRate::Original
                                    {
                                        8
                                    } else {
                                        50
                                    };
                                    if running && this.drag_mode.is_none() {
                                        this.follow_playhead();
                                    }
                                    if changed {
                                        this.refresh_inputs(cx);
                                    }
                                    let loaded = this.recent_images.ready_count();
                                    let previews_changed = this.recent_ready != loaded;
                                    this.recent_ready = loaded;
                                    if running
                                        || hub_changed
                                        || previews_changed
                                        || changed
                                        || repaint
                                        || this.video.pending()
                                        || this.delivery.needs_refresh()
                                    {
                                        cx.notify();
                                    }
                                })
                                .is_ok();
                            if !ok {
                                break;
                            }
                        }
                    })
                    .detach();

                    SubtitleEditorWindow {
                        state: state_clone,
                        text_input,
                        tl_input,
                        hub_search,
                        hub_filter: crate::state::MediaHubFilter::All,
                        hub_sort: crate::state::MediaHubSort::LastOpened,
                        hub_page: 0,
                        hub_filter_req: Default::default(),
                        hub_sort_req: Default::default(),
                        recent_scroll: ScrollHandle::new(),
                        recent_images: Default::default(),
                        recent_ready: 0,
                        cue_scroll: ScrollHandle::new(),
                        panel_scroll: ScrollHandle::new(),
                        drag_pending: false,
                        lane_scroll: ScrollHandle::new(),
                        timeline_scroll: ScrollHandle::new(),
                        timeline_bounds: Arc::new(Mutex::new(None)),
                        columns: Default::default(),
                        drag_mode: None,
                        snap_enabled: true,
                        snap_guide_ms: None,
                        focus,
                        confirm: None,
                        typing: None,
                        lane: Lane::Subtitle,
                        track_request: Default::default(),
                        panel: Panel::Edit,
                        previous_panel: Panel::Edit,
                        preview_width: 520.0,
                        timeline_height: 238.0,
                        resizing: None,
                        revision: u64::MAX,
                        cue_page: 0,
                        track_input: cx.new(|cx| FluentTextInput::new("", "Track name", false, cx)),
                        editing_duration: false,
                        duration_scrub: None,
                        duration_input,
                        shift_input: cx
                            .new(|cx| FluentTextInput::new("250", "Offset in ms", false, cx)),
                        video: video::Preview::default(),
                        delivery: Delivery::default(),
                        _subs: subs,
                    }
                })
            },
        )
        .detach();
    }

    fn snap_ms(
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

    fn select_cue_opt_seek(&mut self, idx: usize, seek: bool, cx: &mut Context<Self>) {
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

    fn select_cue(&mut self, idx: usize, cx: &mut Context<Self>) {
        if self.lane != Lane::Translation {
            self.lane = Lane::Subtitle;
        }
        self.select_cue_opt_seek(idx, true, cx);
    }
}

impl crate::columns::ColumnOwner for SubtitleEditorWindow {
    fn table_columns(&mut self) -> &mut crate::columns::Columns {
        &mut self.columns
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
            has_live_segs,
        ) = {
            let s = self.state.lock();
            let pos = s.editor.playhead_ms;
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
                s.editor.clock.is_some(),
                s.editor.audio_loaded && !s.editor.muted,
                s.editor.timeline_zoom,
                !s.live_transcript.segments.is_empty(),
            )
        };

        if self.tl_input.read(cx).focus_handle(cx).is_focused(window) {
            self.lane = Lane::Translation;
        }
        if self.text_input.read(cx).focus_handle(cx).is_focused(window) {
            self.lane = Lane::Subtitle;
        }
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);
        self.text_input
            .update(cx, |i, _| i.set_theme_mode(theme_mode));
        self.tl_input
            .update(cx, |i, _| i.set_theme_mode(theme_mode));

        for input in [
            &self.duration_input,
            &self.track_input,
            &self.shift_input,
            &self.hub_search,
        ] {
            input.update(cx, |i, _| i.set_theme_mode(theme_mode));
        }
        let (home, opening, preview, busy, animated) = {
            let s = self.state.lock();
            let busy = if s.editor.importing {
                Some("Reading subtitles…")
            } else if s.editor.audio_request.is_some() {
                Some("Preparing audio and waveform…")
            } else {
                None
            };
            (
                s.editor.home,
                s.editor.opening_project.is_some(),
                s.config.video_preview,
                busy,
                s.config.animations.enabled,
            )
        };
        if opening {
            return div()
                .size_full()
                .font_family(crate::fluent::interface_font(cx))
                .bg(t.bg_window)
                .flex()
                .items_center()
                .justify_center()
                .child(video::loading(t, "Opening subtitle project…", animated))
                .into_any_element();
        }
        let source = transcript
            .media_path
            .as_deref()
            .filter(|_| !home && self.panel != Panel::Deliver);
        if let Some(ms) = self.video.update(preview, source, playhead_ms, window) {
            let mut s = self.state.lock();
            s.editor.video_duration_ms = ms;
            s.editor.duration_ms = s.editor.duration_ms.max(ms);
            drop(s);
            cx.notify();
        }
        if home {
            return self
                .home_page(t, cx)
                .font_family(crate::fluent::interface_font(cx))
                .into_any_element();
        }
        if self.confirm.is_some() && !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let vw = f32::from(window.viewport_size().width);
        let vh = f32::from(window.viewport_size().height);
        let preview_width = self.preview_width.clamp(365.0, (vw - 425.0).max(365.0));
        let timeline_height = self.timeline_height.clamp(184.0, (vh - 466.0).max(184.0));
        let audio_label = {
            let s = self.state.lock();
            let ed = &s.editor;
            if ed.muted {
                format!("A{} · Muted", ed.audio_index + 1)
            } else if !ed.audio_loaded && ed.waveform_peaks.is_empty() && ed.streams.is_empty() {
                "Audio · Empty".into()
            } else {
                ed.streams
                    .get(ed.audio_index)
                    .cloned()
                    .unwrap_or_else(|| format!("A{} · Waveform", ed.audio_index + 1))
            }
        };
        let rows = tracks::rows(&transcript, false);
        let lanes_height = (timeline_height - 40.).max(82. + rows.len() as f32 * tracks::HEIGHT);
        let menu_rows = rows.clone();
        let click_rows = rows.clone();
        // Find active subtitle at current playhead for the Cinema Preview Stage
        let selected_cue = selected_idx.and_then(|i| transcript.segments.get(i));
        let active_cue = selected_cue
            .filter(|s| {
                !is_playing
                    && (self.panel == Panel::Style
                        || (s.start_ms <= playhead_ms && playhead_ms < s.end_ms))
            })
            .or_else(|| {
                transcript
                    .segments
                    .iter()
                    .find(|seg| playhead_ms >= seg.start_ms && playhead_ms < seg.end_ms)
            })
            .or_else(|| selected_cue.filter(|_| !is_playing && source.is_none()));

        if window.is_fullscreen() && self.panel != Panel::Deliver {
            return div()
                .size_full()
                .font_family(crate::fluent::interface_font(cx))
                .relative()
                .flex()
                .flex_col()
                .bg(rgb(0x101010))
                .track_focus(&self.focus)
                .on_mouse_move(|ev, w, cx| {
                    if !handle_scrollbar_drag_move(ev, w) {
                        handle_slider_drag_move(ev, w, cx);
                    }
                })
                .on_mouse_up(MouseButton::Left, |_, _, _| {
                    end_slider_drag();
                    end_scrollbar_drag();
                })
                .on_key_down(cx.listener(|a, ev: &KeyDownEvent, w, cx| {
                    if a.confirm.is_some() || ev.is_held {
                        return;
                    }
                    if ev.keystroke.key == "escape" && a.video.menu.take().is_some() {
                        cx.notify();
                        return;
                    }
                    match ev.keystroke.key.as_str() {
                        "f11" | "escape" => a.toggle_preview(w, cx),
                        "space" => a.transport("play", cx),
                        "s" => a.transport("stop", cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .child(
                    self.video
                        .stage(
                            t,
                            video::Stage {
                                fullscreen: Some(window.viewport_size()),
                                name: media_name,
                                pos: playhead_ms,
                                duration: duration_ms,
                                cue: active_cue,
                                width: vw,
                                busy,
                                animated,
                            },
                            cx,
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|a, e: &MouseDownEvent, w, cx| {
                                a.preview_menu(e.position, w, cx)
                            }),
                        ),
                )
                .when_some(self.video.menu, |el, pos| {
                    el.child(self.preview_controls(t, pos, window.viewport_size(), true, cx))
                })
                .when_some(self.confirm.clone(), |d, c| {
                    d.child(self.confirm_sheet(t, c, cx))
                })
                .into_any_element();
        }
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
                            .child("Import an audio/video file, open a subtitle file (.srt, .vtt, .json), or add a cue at the playhead."),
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
                                    s.editor.transcript = live;s.editor.changed();drop(s);
                                    cx.notify();
                                }))
                                .child("Load Current Live Session"),
                        )
                    }),
            );
        }
        let cues_cols = self.columns.table(
            "cues",
            4,
            [(28., 22.), (155., 90.), (52., 35.), (72., 45.), (0., 100.)],
        );
        let total = transcript.segments.len();
        self.cue_page = self.cue_page.min(total.saturating_sub(1) / 100);
        for (idx, seg) in transcript
            .segments
            .iter()
            .enumerate()
            .skip(self.cue_page * 100)
            .take(100)
        {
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
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                            this.lane = Lane::Subtitle;
                            this.select_cue_opt_seek(idx, false, cx);
                            this.context_menu(Some(idx), e.position, w, cx);
                        }),
                    )
                    .px(px(10.0))
                    .py(px(7.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .bg(if selected {
                        rgba(0x22d3ee18)
                    } else {
                        t.bg_input
                    })
                    .hover(move |s| s.bg(t.bg_control))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.select_cue(idx, cx);
                        this.follow_playhead();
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
                            .w(cues_cols.width(0))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(format!("{}", idx + 1)),
                    )
                    .child(
                        div()
                            .w(cues_cols.width(1))
                            .flex_shrink_0()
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
                            .w(cues_cols.width(2))
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .text_color(cps_color)
                            .child(format!("{cps:.1}")),
                    )
                    .child(
                        div()
                            .w(cues_cols.width(3))
                            .flex_shrink_0()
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
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .when(seg.text_locked, |d| {
                                        d.child(fluent_icon("lock", 11.0, t.warning))
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_xs()
                                            .text_color(t.text_primary)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(seg.text.clone()),
                                    ),
                            )
                            .when_some(seg.translated_text.clone(), |d, tl| {
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .when(seg.translation_locked, |r| {
                                            r.child(fluent_icon("lock", 10.0, t.warning))
                                        })
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .child(tl),
                                        ),
                                )
                            }),
                    ),
            );
        }

        // Multi-Track NLE Timeline: GPU canvas() drawing Audio Waveform + Subtitle Blocks + Grips + Snap + Playhead!
        let peaks_paint = peaks.clone();
        let painted = rows
            .iter()
            .map(|&lane| {
                let blocks = lane
                    .segments(&transcript)
                    .iter()
                    .filter(|seg| {
                        !lane.linked()
                            || seg
                                .translated_text
                                .as_ref()
                                .is_some_and(|t| !t.trim().is_empty())
                    })
                    .map(|seg| {
                        (
                            seg.start_ms,
                            seg.end_ms,
                            if lane.linked() {
                                seg.translation_locked
                            } else {
                                seg.text_locked
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                (lane, blocks)
            })
            .collect::<Vec<_>>();
        let focus_lane = self.lane;
        let dur_paint = duration_ms.max(1);
        let ph_paint = playhead_ms;
        let sel_paint = selected_cue.map(|seg| (seg.start_ms, seg.end_ms));
        let snap_paint = self.snap_guide_ms;
        let bounds_slot = Arc::clone(&self.timeline_bounds);
        let viewport = (vw - 186.0).max(1.0);
        let track_min_w = viewport * zoom;
        let visible_start = -f32::from(self.timeline_scroll.offset().x);
        let labels = timeline_labels(
            t,
            &transcript,
            track_min_w,
            duration_ms,
            visible_start,
            viewport,
        );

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
                let ms_to_x =
                    |ms: u64| -> f32 { ox + ((ms as f32 / dur_paint as f32).clamp(0.0, 1.0) * w) };

                let ruler_h = tracks::RULER;
                let wf_y = ruler_h + painted.len() as f32 * tracks::HEIGHT;
                let wf_h = (h - wf_y - 6.0).max(24.0);
                for (row, (lane, blocks)) in painted.iter().enumerate() {
                    let y = origin.y + px(ruler_h + row as f32 * tracks::HEIGHT);
                    let focus = *lane == focus_lane;
                    let color = if lane.linked() { t.success } else { t.accent };
                    if focus {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(origin.x, y),
                                size(bounds.size.width, px(tracks::HEIGHT)),
                            ),
                            color.opacity(0.055),
                        ));
                    }
                    window.paint_quad(fill(
                        Bounds::new(point(origin.x, y), size(bounds.size.width, px(1.))),
                        t.border_subtle,
                    ));
                    for &(start, end, locked) in blocks {
                        let x = ms_to_x(start);
                        let bw = (ms_to_x(end) - x).max(6.);
                        if x + bw < ox + visible_start || x > ox + visible_start + viewport {
                            continue;
                        }
                        let selected = lane.other().is_none()
                            && sel_paint.is_some_and(|pair| pair == (start, end));
                        let emphasized = selected && focus;
                        window.paint_quad(quad(
                            Bounds::new(point(px(x), y + px(3.)), size(px(bw), px(33.))),
                            px(4.),
                            color.opacity(if emphasized {
                                0.34
                            } else if selected {
                                0.23
                            } else {
                                0.12
                            }),
                            px(if emphasized { 1.5 } else { 1. }),
                            if locked {
                                rgb(0xf59e0b).opacity(0.95)
                            } else {
                                color.opacity(if emphasized { 1. } else { 0.58 })
                            },
                            BorderStyle::Solid,
                        ));
                        if locked {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(x + 1.), y + px(3.)),
                                    size(px((bw - 2.).max(2.)), px(2.5)),
                                ),
                                rgb(0xf59e0b),
                            ));
                        }
                        if bw >= 14. && focus && !lane.linked() {
                            for grip in [x + 2., x + bw - 5.] {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(px(grip), y + px(10.)),
                                        size(px(3.), px(19.)),
                                    ),
                                    t.text_primary.opacity(if emphasized { 0.95 } else { 0.45 }),
                                ));
                            }
                        }
                    }
                }

                // Ruler ticks (scaled cleanly with zoom so ticks stay crisp)
                let minor = ruler_step(w / dur_paint as f32) / 4;
                let first = (visible_start / w * dur_paint as f32) as u64 / minor;
                let last = (((visible_start + viewport) / w * dur_paint as f32) as u64 / minor)
                    .min(dur_paint / minor);
                for i in first..=last {
                    let x = ms_to_x(i * minor);
                    let is_major = i % 4 == 0;
                    let tick_h = if is_major { 11.0 } else { 3.0 };
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(x), px(f32::from(origin.y) + ruler_h - tick_h)),
                            size(px(1.0), px(tick_h)),
                        ),
                        if is_major {
                            rgb(0x707070)
                        } else {
                            rgb(0x4a4a4a)
                        },
                    ));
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
            .relative()
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|a, _, w, cx| w.focus(&a.focus, cx)),
            )
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key=="escape" && this.video.menu.take().is_some(){cx.notify();return;}
                if this.editing_duration && e.keystroke.key=="escape" {
                    this.editing_duration=false;
                    this.refresh_inputs(cx);
                    w.focus(&this.focus,cx);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.confirm.is_some() {
                    if e.keystroke.key == "escape" && !matches!(this.confirm, Some(Confirm::Saving))
                    {
                        this.confirm = None;
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                if (e.keystroke.modifiers.control || e.keystroke.modifiers.platform)
                    && e.keystroke.key == "s"
                {
                    this.prompt(Confirm::Save, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.panel == Panel::Deliver || !this.focus.is_focused(w) {
                    return;
                }
                let k = &e.keystroke;
                if k.modifiers.control || k.modifiers.platform {
                    let zoom = this.state.lock().editor.timeline_zoom;
                    match k.key.as_str() {
                        "+" | "=" | "add" => this.zoom_to(zoom + 0.2, None),
                        "-" | "subtract" => this.zoom_to(zoom - 0.2, None),
                        "0" => this.zoom_to(1., None),
                        "b" | "m" if !e.is_held => {
                            studio::apply(
                                &mut this.state.lock().editor,
                                if k.key == "b" { "split" } else { "merge" },
                                None,
                            );
                            this.refresh_inputs(cx);
                        }
                        "z" | "y" => {
                            if k.modifiers.shift || k.key == "y" {
                                this.state.lock().editor.redo();
                            } else {
                                this.state.lock().editor.undo();
                            }
                            this.refresh_inputs(cx);
                        }
                        _ => return,
                    }
                } else if !k.modifiers.alt {
                    match k.key.as_str() {
                        "f11" if !e.is_held && this.panel != Panel::Deliver => this.toggle_preview(w,cx),
                        "space" if !e.is_held => this.transport("play", cx),
                        "s" | "escape" => this.transport("stop", cx),
                        "home" => this.transport("home", cx),
                        "end" => this.transport("end", cx),
                        "left" => {
                            this.transport(if k.modifiers.shift { "prev" } else { "back" }, cx)
                        }
                        "right" => {
                            this.transport(if k.modifiers.shift { "next" } else { "forward" }, cx)
                        }
                        "i" | "o" => studio::apply(
                            &mut this.state.lock().editor,
                            if k.key == "i" { "in" } else { "out" },
                            None,
                        ),
                        "[" => nudge_selected(this, if k.modifiers.shift { 100 } else { -100 }, 0),
                        "]" => nudge_selected(this, 0, if k.modifiers.shift { -100 } else { 100 }),
                        _ => return,
                    }
                } else {
                    return;
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .size_full().font_family(crate::fluent::interface_font(cx))
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                if this.columns.move_to(ev) { cx.notify(); return; }
                if handle_slider_drag_move(ev, window, cx) {
                    return;
                }
                if this.duration_scrub.is_some(){
                    this.scrub_duration(ev,cx);
                    return;
                }
                if let Some(vertical) = this.resizing {
                    if !ev.dragging() {
                        this.resizing = None;
                        return;
                    }
                    if vertical {
                        this.preview_width = f32::from(ev.position.x) - 12.0;
                    } else {
                        this.timeline_height =
                            f32::from(window.viewport_size().height - ev.position.y) - 52.0;
                    }
                    cx.notify();
                } else if this.drag_mode.is_some() {
                    if ev.dragging() {
                        this.apply_timeline_drag(f32::from(ev.position.x), cx);
                    } else {
                        this.drag_mode = None;
                        this.snap_guide_ms = None;
                        this.drag_pending = false;
                        cx.notify();
                    }
                } else {
                    handle_scrollbar_drag_move(ev, window);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.columns.release();
                    this.finish_duration(w,cx);
                    this.resizing = None;
                    this.drag_pending = false;
                    end_slider_drag();
                    end_scrollbar_drag();
                    if this.drag_mode.take().is_some() {
                        this.refresh_inputs(cx);
                        this.snap_guide_ms = None;
                        cx.notify();
                    }
                }),
            )
            .child(self.commands(t, can_undo, can_redo, cx))
            .when(self.panel == Panel::Deliver, |d| {
                d.child(self.delivery_page(t, cx))
            })
            .when(self.panel != Panel::Deliver, |d| {
                d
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
                                    .w(px(preview_width))
                                    .flex_shrink_0()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .child(self.video.stage(t, video::Stage {
                                        fullscreen: None,
                                        name: media_name,
                                        pos: playhead_ms,
                                        duration: duration_ms,
                                        cue: active_cue,
                                        width: preview_width,
                                        busy,
                                        animated,
                                    }, cx)
                                        .on_mouse_down(MouseButton::Right,cx.listener(|this, ev: &MouseDownEvent, w, cx| {
                                            this.preview_menu(ev.position, w, cx);
                                        })))
                                    .child(self.transport_bar(t, is_playing, audio_loaded, cx))
                                    // Selected Cue Inspector
                                    .child(
                                        group_box(t)
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .child(
                                                self.trim_controls(
                                                    t,
                                                    selected_idx
                                                        .and_then(|i| transcript.segments.get(i)),
                                                    cx,
                                                ),
                                            )
                                            .children([(Lane::Subtitle,"editor",self.text_input.clone(),selected_cue.is_some_and(|s| s.text_locked),"lock-text"),(Lane::Translation,"translate",self.tl_input.clone(),selected_cue.is_some_and(|s| s.translation_locked),"lock-tl")]
                                                .into_iter().map(|(lane, icon, input, is_locked, lock_action)| div().flex().items_center().gap(px(7.))
                                                .child(fluent_icon(icon,15.,if self.lane==lane {t.accent}else{t.text_secondary}))
                                                .child(div().flex_1().min_w(px(0.)).when(is_locked, |d| d.opacity(0.8)).child(input))
                                                .child(
                                                    guarded_icon_btn(
                                                        t,
                                                        SharedString::from(format!("inspector-{lock_action}")),
                                                        if is_locked { "lock" } else { "unlock" },
                                                        is_locked,
                                                        ActionGuard::check(
                                                            selected_cue.is_some(),
                                                            if is_locked {
                                                                "Unlock this field to allow editing and reprocessing"
                                                            } else {
                                                                "Lock this field to protect your edit during batch reprocess"
                                                            },
                                                            "Select a cue first",
                                                        ),
                                                        cx.listener(move |this, _, _, cx| {
                                                            studio::apply(&mut this.state.lock().editor, lock_action, None);
                                                            this.refresh_inputs(cx);
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .debug_selector(move || format!("editor-{lock_action}"))
                                                    .w(px(28.))
                                                    .h(px(28.)),
                                                ))),

                                    ),
                            )
                            .child(self.splitter(t, true, cx))
                            // Right: Dense Fluent Cue Table
                            .child(
                                group_box(t)
                                    .flex_1()
                                    .h_full()
                                    .p(px(0.0))
                                    .flex()
                                    .flex_col()
                                    .overflow_hidden()
                                    .child(self.workspace_tabs(t, cx))
                                    .when(self.panel != Panel::Edit, |d| {
                                        d.child(self.workspace_panel(t, &transcript, cx))
                                    })
                                    .when(self.panel == Panel::Edit, |d| {
                                        d.child(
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
                                                        .children(cues_cols.header(t,cx,["#".into(), "Timecode".into(), "CPS".into(), "Speaker".into(), "Subtitle / Translation".into()])),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .when(!transcript.segments.is_empty(), |d| {
                                                            let lock_cnt = transcript
                                                                .segments
                                                                .iter()
                                                                .filter(|seg| seg.text_locked || seg.translation_locked)
                                                                .count();
                                                            let any_locked = lock_cnt > 0;
                                                            d.when(any_locked, |r| {
                                                                r.child(badge(
                                                                    rgba(0xf59e0b1f),
                                                                    t.warning,
                                                                    format!("{lock_cnt} locked"),
                                                                ))
                                                            })
                                                            .child(
                                                                guarded_btn(
                                                                    t,
                                                                    "nle-toggle-lock-all",
                                                                    false,
                                                                    ActionGuard::ready(if any_locked {
                                                                        "Unlock all cues (text and translations)"
                                                                    } else {
                                                                        "Lock all existing translations to preserve them during reprocess"
                                                                    }),
                                                                    cx.listener(move |this, _, _, cx| {
                                                                        let mut s = this.state.lock();
                                                                        let ed = &mut s.editor;
                                                                        ed.push_undo();
                                                                        if any_locked {
                                                                            for seg in &mut ed.transcript.segments {
                                                                                seg.text_locked = false;
                                                                                seg.translation_locked = false;
                                                                            }
                                                                            ed.message = "Unlocked all cues.".into();
                                                                        } else {
                                                                            let mut count = 0usize;
                                                                            for seg in &mut ed.transcript.segments {
                                                                                if seg.translated_text.as_deref().is_some_and(|x| !x.trim().is_empty()) {
                                                                                    seg.translation_locked = true;
                                                                                    count += 1;
                                                                                }
                                                                            }
                                                                            ed.message = format!("Locked {count} translation(s).");
                                                                        }
                                                                        ed.changed();
                                                                        drop(s);
                                                                        this.refresh_inputs(cx);
                                                                        cx.notify();
                                                                    }),
                                                                )
                                                                .h(px(24.0))
                                                                .px(px(8.0))
                                                                .child(fluent_icon(
                                                                    if any_locked { "unlock" } else { "lock" },
                                                                    11.0,
                                                                    if any_locked { t.warning } else { t.text_secondary },
                                                                ))
                                                                .child(if any_locked { "Unlock all" } else { "Lock TL" }),
                                                            )
                                                        })
                                                        .child(
                                                            fluent_btn(t, false)
                                                                .id("nle-add-cue")
                                                                .h(px(24.0))
                                                                .px(px(8.0))
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    studio::apply(
                                                                        &mut this.state.lock().editor,
                                                                        "insert",
                                                                        None,
                                                                    );
                                                                    this.lane = Lane::Subtitle;
                                                                    this.refresh_inputs(cx);
                                                                    cx.notify();
                                                                }))
                                                                .child(fluent_icon(
                                                                    "plus",
                                                                    12.0,
                                                                    t.text_primary,
                                                                ))
                                                                .child("Add Cue"),
                                                        ),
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
                                        )
                                        .when(
                                            total > 100,
                                            |d| {
                                                d.child(fluent_pagination_bar(
                                                    t,
                                                    "cues",
                                                    self.cue_page,
                                                    100,
                                                    total,
                                                    cx.listener(|a, _, _, cx| {
                                                        a.cue_page = 0;
                                                        cx.notify();
                                                    }),
                                                    cx.listener(|a, _, _, cx| {
                                                        a.cue_page = a.cue_page.saturating_sub(1);
                                                        cx.notify();
                                                    }),
                                                    cx.listener(|a, _, _, cx| {
                                                        a.cue_page += 1;
                                                        cx.notify();
                                                    }),
                                                    cx.listener(move |a, _, _, cx| {
                                                        a.cue_page = total.saturating_sub(1) / 100;
                                                        cx.notify();
                                                    }),
                                                ))
                                            },
                                        )
                                    }),
                            ),
                    )
                    .child(self.splitter(t, false, cx))
                    .child(self.timeline_bar(t, zoom, playhead_ms, cx))
                    // Bottom Full-Width Multi-Track NLE Timeline (GPU canvas())
                    .child(
                        div()
                            .h(px(timeline_height - 38.0))
                            .flex_shrink_0()
                            .mx(px(10.0))
                            .mb(px(10.0))
                            .rounded(px(6.0))
                            .bg(t.bg_canvas)
                            .border_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .overflow_hidden()
                            .relative()
                            .child(div().id("timeline-lanes").size_full().overflow_y_scroll().track_scroll(&self.lane_scroll)
                            .child(div().w_full().h(px(lanes_height)).flex()
                            // Headers and canvas scroll together vertically.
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
                                            .text_size(px(11.0))
                                            .text_color(t.text_secondary)
                                            .child("Tracks"),
                                    )
                                    .children(rows.iter().map(|&lane| {
                                        self.track_header(t,lane,lane.name(&transcript),tracks::HEIGHT,cx)
                                    }))
                                    .child(self.track_header(t, Lane::Audio, audio_label, 0., cx)),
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
                                            .on_scroll(cx.listener(
                                                |this, e: &ScrollEvent, _, cx| {
                                                    if e.modifiers.control || e.modifiers.platform {
                                                        let delta = f32::from(
                                                            e.delta.pixel_delta(px(16.)).y,
                                                        );
                                                        if delta == 0. {
                                                            return;
                                                        }
                                                        let zoom =
                                                            this.state.lock().editor.timeline_zoom;
                                                        this.zoom_to(
                                                            zoom + delta.signum() * 0.2,
                                                            Some(e.position.x),
                                                        );
                                                        cx.stop_propagation();
                                                        cx.notify();
                                                    }
                                                },
                                            ))
                                            .on_mouse_down(
                                                MouseButton::Right,
                                                cx.listener(
                                                    move |this, e: &MouseDownEvent, w, cx| {
                                                        this.timeline_menu(
                                                            e.position,
                                                            &menu_rows,
                                                            w,
                                                            cx,
                                                        );
                                                    },
                                                ),
                                            )
                                            .size_full()
                                            .overflow_x_scroll()
                                            .track_scroll(&self.timeline_scroll)
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(
                                                    move |this, ev: &MouseDownEvent, window, cx| {
                                                        window.focus(&this.focus, cx);
                                                        let Some(bounds) =
                                                            *this.timeline_bounds.lock()
                                                        else {
                                                            return;
                                                        };
                                                        let ox = f32::from(bounds.origin.x);
                                                        let oy = f32::from(bounds.origin.y);
                                                        let w =
                                                            f32::from(bounds.size.width).max(1.0);
                                                        let local_x = f32::from(ev.position.x) - ox;
                                                        let local_y = f32::from(ev.position.y) - oy;
                                                        let rel = (local_x / w).clamp(0.0, 1.0);
                                                        let dur = this
                                                            .state
                                                            .lock()
                                                            .editor
                                                            .duration_ms
                                                            .max(1000);
                                                        let target_ms =
                                                            (rel * dur as f32).round() as u64;

                                                        let hit_lane = tracks::at(local_y,&click_rows);
                                                        if let Some(lane) = hit_lane {
                                                            if lane.other().is_some() {
                                                                this.track_action(lane,"focus",cx);
                                                            }
                                                            this.lane = lane.active();
                                                        }
                                                        // Translations share the parent timing. A click selects
                                                        // the paired line, without accidentally trimming its source.
                                                        if hit_lane.is_some_and(Lane::linked) {
                                                            let idx = this.state.lock().editor.transcript.segments.iter()
                                                                .position(|seg|seg.start_ms<=target_ms && target_ms<seg.end_ms);
                                                            if let Some(idx)=idx {
                                                                this.select_cue_opt_seek(idx,true,cx);
                                                                window.focus(&this.tl_input.read(cx).focus_handle(cx),cx);
                                                                return;
                                                            }
                                                        }
                                                        let drag = {
                                                            let s = this.state.lock();
                                                            hit_test(
                                                                &s.editor.transcript.segments,
                                                                local_x,
                                                                if hit_lane.is_some_and(|l|l.active()==Lane::Subtitle) {40.} else {0.},
                                                                w,
                                                                dur,
                                                                target_ms,
                                                                s.editor.selected_index,
                                                            )
                                                        };
                                                        if let Some((i, mode)) = drag {
                                                            {
                                                                let mut s = this.state.lock();
                                                                if s.editor.clock.is_some() {
                                                                    s.editor.toggle_playback();
                                                                }
                                                            }
                                                            this.drag_pending = true;
                                                            this.drag_mode = Some(mode);
                                                            this.select_cue_opt_seek(i, false, cx);
                                                        } else {
                                                            this.drag_pending = false;
                                                            this.drag_mode =
                                                                Some(TimelineDrag::ScrubPlayhead);
                                                            this.apply_timeline_drag(
                                                                f32::from(ev.position.x),
                                                                cx,
                                                            );
                                                        }
                                                    },
                                                ),
                                            )
                                            .child(
                                                div()
                                                    .relative()
                                                    .w(px(track_min_w))
                                                    .h_full()
                                                    .flex_shrink_0()
                                                    .child(timeline_canvas)
                                                    .children(labels),
                                            ),
                                    )
                                    .child(fluent_h_scrollbar(t, &self.timeline_scroll)),
                            )))
                            .child(fluent_v_scrollbar(t,&self.lane_scroll)),
                    )
            })
            .child(self.workspace_switch(t, cx))
            .when_some(self.video.menu, |el,pos|el.child(self.preview_controls(t,pos,window.viewport_size(),false,cx)))
            .when_some(self.confirm.clone(), |d, c| {
                d.child(self.confirm_sheet(t, c, cx))
            })
            .into_any_element()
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
            let end = seg.end_ms;
            s.editor.duration_ms = s.editor.duration_ms.max(end.saturating_add(500));
            s.editor.changed();
        }
    }
}

fn hit_test(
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

fn ruler_step(scale: f32) -> u64 {
    [
        100, 250, 500, 1000, 2000, 5000, 10000, 15000, 30000, 60000, 120000, 300000, 600000,
        1800000, 3600000,
    ]
    .into_iter()
    .find(|v| *v as f32 * scale >= 86.)
    .unwrap_or(3600000)
}

fn timeline_labels(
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

fn zoom_offset(old: f32, new: f32, offset: f32, pointer: f32, viewport: f32) -> f32 {
    (pointer - (pointer - offset) * new / old).clamp(-viewport * (new - 1.), 0.)
}

impl SubtitleEditorWindow {
    fn zoom_to(&mut self, target: f32, pointer: Option<Pixels>) {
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

    fn transport(&mut self, cmd: &str, cx: &mut Context<Self>) {
        let selected = {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            let pos = ed.playhead_ms;
            let mut pick = None;
            let next = match cmd {
                "play" => {
                    ed.toggle_playback();
                    None
                }
                "stop" => {
                    ed.clock = None;
                    ed.player.pause();
                    Some(0)
                }
                "home" => Some(0),
                "end" => Some(ed.duration_ms),
                "back" => Some(pos.saturating_sub(100)),
                "forward" => Some(pos.saturating_add(100).min(ed.duration_ms)),
                "prev" | "next" => {
                    pick = ed
                        .transcript
                        .segments
                        .iter()
                        .enumerate()
                        .filter(|(_, seg)| {
                            if cmd == "prev" {
                                seg.start_ms < pos
                            } else {
                                seg.start_ms > pos
                            }
                        })
                        .min_by_key(|(_, seg)| seg.start_ms.abs_diff(pos))
                        .map(|(i, _)| i);
                    pick.map(|i| ed.transcript.segments[i].start_ms)
                }
                _ => None,
            };
            if let Some(time) = next {
                ed.playhead_ms = time;
                ed.player.seek_ms(time);
                if ed.clock.is_some() {
                    ed.clock = Some(std::time::Instant::now());
                }
            }
            pick
        };
        if let Some(i) = selected {
            self.select_cue_opt_seek(i, false, cx);
        }
        self.follow_playhead();
        cx.notify();
    }

    fn follow_playhead(&self) {
        let bounds = self.timeline_scroll.bounds();
        let width = f32::from(bounds.size.width);
        let x = {
            let s = self.state.lock();
            let ed = &s.editor;
            ed.playhead_ms as f32 / ed.duration_ms.max(1) as f32 * width * ed.timeline_zoom
        };
        let left = -f32::from(self.timeline_scroll.offset().x);
        if x < left || x > left + width {
            self.timeline_scroll
                .set_offset(point(px(-(x - width * 0.15).max(0.)), px(0.)));
        }
    }

    fn transport_bar(
        &self,
        t: FluentTheme,
        playing: bool,
        audio: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        group_box(t)
            .py(px(6.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(5.))
            .child(fluent_icon(
                if audio { "speaker" } else { "editor" },
                14.,
                t.text_secondary,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_xs()
                    .text_color(t.text_secondary)
                    .child(if audio {
                        "Audio synced"
                    } else {
                        "Silent preview"
                    }),
            )
            .children(
                [
                    ("prev", "chevrons-left", "Previous cue  ·  Shift+Left"),
                    ("back", "step-back", "Back 100 ms  ·  Left"),
                    ("stop", "stop", "Stop and rewind  ·  S"),
                    (
                        "play",
                        if playing { "pause" } else { "play" },
                        if playing {
                            "Pause  ·  Space"
                        } else {
                            "Play  ·  Space"
                        },
                    ),
                    ("forward", "step-forward", "Forward 100 ms  ·  Right"),
                    ("next", "chevrons-right", "Next cue  ·  Shift+Right"),
                ]
                .into_iter()
                .map(|(id, icon, tip)| {
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("transport-{id}")),
                        icon,
                        id == "play",
                        ActionGuard::ready(tip),
                        cx.listener(move |a, _, w, cx| {
                            w.focus(&a.focus, cx);
                            a.transport(id, cx);
                        }),
                    )
                }),
            )
    }

    fn trim_controls(&self, t: FluentTheme, seg: Option<&Segment>, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_xs()
            .flex_wrap()
            .child(div().text_color(t.text_secondary).child("Duration"))
            .child(self.duration_control(t, seg, cx))
            .child(div().flex_1())
            .children(
                [
                    ("In −", -100, 0, "Extend start  ·  ["),
                    ("In +", 100, 0, "Trim start  ·  Shift+["),
                    ("Out −", 0, -100, "Trim end  ·  Shift+]"),
                    ("Out +", 0, 100, "Extend end  ·  ]"),
                ]
                .into_iter()
                .map(|(label, a, b, tip)| {
                    guarded_btn(
                        t,
                        label,
                        false,
                        ActionGuard::check(seg.is_some(), tip, "Select a cue first"),
                        cx.listener(move |this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            nudge_selected(this, a, b);
                            cx.notify();
                        }),
                    )
                    .h(px(24.))
                    .px(px(8.))
                    .child(label)
                }),
            )
    }

    fn timeline_bar(&self, t: FluentTheme, zoom: f32, pos: u64, cx: &mut Context<Self>) -> Div {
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

#[cfg(test)]
mod interaction_tests {
    use super::{Segment, TimelineDrag, hit_test, zoom_offset};

    #[test]
    fn short_cues_and_shared_edges_are_resizable() {
        let cues = [Segment::new(100, 200, "A"), Segment::new(200, 500, "B")];
        let hit = |x, y, i| hit_test(&cues, x, y, 100., 1000, 0, Some(i));
        assert!(matches!(
            hit(10., 40., 0),
            Some((0, TimelineDrag::TrimStart { .. }))
        ));
        assert!(matches!(
            hit(15., 40., 0),
            Some((0, TimelineDrag::MoveCue { .. }))
        ));
        assert!(matches!(
            hit(20., 40., 0),
            Some((0, TimelineDrag::TrimEnd { .. }))
        ));
        assert!(matches!(
            hit(20., 40., 1),
            Some((1, TimelineDrag::TrimStart { .. }))
        ));
        assert!(hit(15., 75., 0).is_none());
    }

    #[test]
    fn zoom_keeps_the_time_under_the_pointer() {
        let offset = zoom_offset(2., 4., -250., 300., 1000.);
        assert_eq!((300. - offset) / 4., (300. + 250.) / 2.);
        assert_eq!(zoom_offset(4., 1., offset, 300., 1000.), 0.);
    }
}
