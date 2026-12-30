use super::*;
use crate::state::EditorState;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Lane {
    Subtitle,
    Translation,
    Other(usize),
    OtherTranslation(usize),
    Audio,
}

pub(super) const HEIGHT: f32 = 39.;
pub(super) const RULER: f32 = 23.;

impl Lane {
    pub(super) fn linked(self) -> bool {
        matches!(self, Self::Translation | Self::OtherTranslation(_))
    }
    pub(super) fn other(self) -> Option<usize> {
        match self {
            Self::Other(i) | Self::OtherTranslation(i) => Some(i),
            _ => None,
        }
    }
    pub(super) fn active(self) -> Self {
        if self.linked() {
            Self::Translation
        } else if self == Self::Audio {
            Self::Audio
        } else {
            Self::Subtitle
        }
    }
    pub(super) fn segments(self, tr: &Transcript) -> &[Segment] {
        self.other()
            .and_then(|i| tr.other_tracks.get(i))
            .map_or(&tr.segments, |t| &t.segments)
    }
    pub(super) fn name(self, tr: &Transcript) -> String {
        let (main, translation) = self
            .other()
            .and_then(|i| tr.other_tracks.get(i))
            .map_or((&tr.track_name, &tr.translation_name), |t| {
                (&t.name, &t.translation_name)
            });
        if self.linked() {
            translation.clone()
        } else {
            main.clone()
        }
    }
}

/// Distinct NLE track color shared across the timeline blocks, track headers, and cinema preview.
pub(super) fn track_accent(t: FluentTheme, lane: Lane, tr: &Transcript) -> Rgba {
    if lane == Lane::Audio {
        return t.accent;
    }
    if lane.linked() {
        return match lane {
            Lane::Translation => rgb(0x34d399),
            _ => rgb(0x2dd4bf),
        };
    }
    let active = tr.track_index();
    let pos = match lane.other() {
        None => active,
        Some(i) => i + usize::from(i >= active),
    };
    match pos {
        0 => t.accent,
        1 => rgb(0xa78bfa),
        2 => rgb(0xf59e0b),
        3 => rgb(0xf472b6),
        4 => rgb(0x38bdf8),
        _ => rgb(0xfb923c),
    }
}

pub(super) fn rows(tr: &Transcript, include_empty: bool) -> Vec<Lane> {
    let mut rows = Vec::new();
    let active = tr.track_index();
    for pos in 0..=tr.other_tracks.len() {
        let i = pos.saturating_sub(usize::from(pos > active));
        let (main, linked) = if pos == active {
            (Lane::Subtitle, Lane::Translation)
        } else {
            (Lane::Other(i), Lane::OtherTranslation(i))
        };
        rows.push(main);
        if include_empty
            || main.segments(tr).iter().any(|s| {
                s.translated_text
                    .as_ref()
                    .is_some_and(|t| !t.trim().is_empty())
            })
        {
            rows.push(linked);
        }
    }
    rows
}

pub(super) fn at(y: f32, rows: &[Lane]) -> Option<Lane> {
    if y < RULER {
        return None;
    }
    Some(
        rows.get(((y - RULER) / HEIGHT) as usize)
            .copied()
            .unwrap_or(Lane::Audio),
    )
}

pub(super) fn edit_track(ed: &mut EditorState, lane: Lane, action: &str) {
    if action == "mute" {
        ed.muted = !ed.muted;
        if ed.muted {
            ed.player.pause();
        } else if ed.audio_loaded && ed.clock.is_some() {
            ed.player.seek_ms(ed.playhead_ms);
            ed.player.play();
        }
        ed.changed();
        return;
    }
    if let Some(i) = lane.other()
        && i >= ed.transcript.other_tracks.len()
    {
        return;
    }
    if action == "remove" && ed.transcript.other_tracks.is_empty() {
        return;
    }
    if action != "focus" && action != "manage" {
        if action == "extract"
            && !lane.segments(&ed.transcript).iter().any(|s| {
                s.translated_text
                    .as_deref()
                    .is_some_and(|x| !x.trim().is_empty())
            })
        {
            ed.message = "Add a translation before copying this track.".into();
            ed.changed();
            return;
        }
        ed.push_undo();
    }
    let tr = &mut ed.transcript;
    if let Some(i) = lane.other() {
        if matches!(action, "focus" | "manage")
            && !ed.checkpoint.as_ref().is_some_and(|saved| saved != tr)
        {
            ed.checkpoint = None;
        }
        tr.activate_track(i);
    }
    match action {
        "remove" => {
            tr.remove_active_track();
        }
        "copy-track" => {
            let name = tr.translation_name.clone();
            tr.add_track(format!("{} copy", tr.track_name), tr.segments.clone());
            tr.translation_name = name;
        }
        "new-track" => tr.add_track(format!("Track {}", tr.other_tracks.len() + 2), vec![]),
        "extract" => {
            let segs = tr
                .segments
                .iter()
                .filter_map(|s| {
                    let mut c = s.clone();
                    c.text = c.translated_text.take().filter(|s| !s.trim().is_empty())?;
                    c.words.clear();
                    Some(c)
                })
                .collect();
            tr.add_track(format!("{} · {}", tr.track_name, tr.translation_name), segs);
        }
        _ => {}
    }
    ed.selected_index = tr
        .segments
        .iter()
        .position(|s| s.start_ms <= ed.playhead_ms && ed.playhead_ms < s.end_ms)
        .or_else(|| (!tr.segments.is_empty()).then_some(0));
    ed.changed();
}

impl SubtitleEditorWindow {
    pub(super) fn pick_media(&self) {
        let st = self.state.clone();
        let id = st.lock().editor.transcript.id;
        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "Media",
                    &[
                        "mp4", "mkv", "webm", "mov", "avi", "mp3", "wav", "flac", "m4a", "ogg",
                        "opus",
                    ],
                )
                .pick_file()
                && st.lock().editor.transcript.id == id
            {
                AppState::attach_audio(st, path, 0);
            }
        });
    }

    pub(super) fn track_action(&mut self, lane: Lane, action: &str, cx: &mut Context<Self>) {
        if action == "remove" {
            self.prompt(Confirm::Remove(lane), cx);
            return;
        }
        self.lane = match lane {
            Lane::Audio => Lane::Audio,
            Lane::Translation | Lane::OtherTranslation(_) if action != "extract" => {
                Lane::Translation
            }
            _ => Lane::Subtitle,
        };
        if action == "attach" {
            self.pick_media();
        } else if let Some(index) = action
            .strip_prefix("audio-")
            .and_then(|s| s.parse::<usize>().ok())
        {
            let path = self.state.lock().editor.transcript.media_path.clone();
            if let Some(path) = path {
                AppState::attach_audio(self.state.clone(), path.into(), index);
            }
        } else {
            if action == "manage" {
                self.panel = Panel::Tracks;
            }
            edit_track(&mut self.state.lock().editor, lane, action);
            self.refresh_inputs(cx);
        }
        cx.notify();
    }

    pub(super) fn track_header(
        &self,
        t: FluentTheme,
        tr: &Transcript,
        lane: Lane,
        label: String,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = self.lane == lane;
        let accent = track_accent(t, lane, tr);
        div()
            .id(SharedString::from(format!("lane-{lane:?}")))
            .debug_selector(move || format!("lane-{lane:?}"))
            .when(height > 0., |d| d.h(px(height)).flex_shrink_0())
            .when(height == 0., |d| d.flex_1())
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .when(lane.linked(), |d| {
                d.pl(px(20.)).child(fluent_icon("translate", 13., accent))
            })
            .when(!lane.linked() && lane != Lane::Audio, |d| {
                d.child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(accent))
            })
            .overflow_hidden()
            .cursor_pointer()
            .hover(move |d| d.bg(t.bg_control_hover))
            .border_b_1()
            .border_color(t.border_subtle)
            .when(selected, |d| d.bg(accent.opacity(0.12)))
            .child(
                div()
                    .w(px(3.))
                    .h(relative(0.64))
                    .rounded_full()
                    .when(selected, |d| d.bg(accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_xs()
                    .text_color(if selected { accent } else { t.text_secondary })
                    .child(label),
            )
            .when(selected, |d| d.child(fluent_icon("check", 12., accent)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                    a.track_menu(lane, e.position, w, cx)
                }),
            )
            .on_click(cx.listener(move |a, _, w, cx| {
                match lane {
                    Lane::Other(_) | Lane::OtherTranslation(_) => a.track_action(lane, "focus", cx),
                    Lane::Audio => {
                        a.lane = lane;
                        a.panel = Panel::Tracks;
                    }
                    _ => {
                        a.lane = lane;
                        a.refresh_inputs(cx);
                    }
                }
                w.focus(&a.focus, cx);
                cx.notify();
            }))
    }

    pub(super) fn track_menu(
        &self,
        lane: Lane,
        pos: Point<Pixels>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let mut options = Vec::new();
        {
            let s = self.state.lock();
            let ed = &s.editor;
            let mut add =
                |id: &str, name: &str, on: bool| options.push(DropdownOption::simple(id, name, on));
            if lane == Lane::Audio {
                add("attach", "Attach media…", false);
                if ed.audio_loaded {
                    add(
                        "mute",
                        if ed.muted {
                            "Unmute playback"
                        } else {
                            "Mute playback"
                        },
                        false,
                    );
                }
                for (i, label) in ed.streams.iter().enumerate() {
                    add(&format!("audio-{i}"), label, i == ed.audio_index);
                }
            } else if lane.linked() {
                add("focus", "Focus translation", self.lane == lane);
                add("manage", "Manage translation…", false);
                add("extract", "Copy to independent track", false);
            } else {
                add("focus", "Focus track", lane == self.lane);
                add("manage", "Rename in Tracks…", false);
                add("copy-track", "Duplicate track", false);
                add("new-track", "New subtitle track", false);
                if !ed.transcript.other_tracks.is_empty() {
                    add("remove", "Remove track…", false);
                }
            }
        }
        let pending = self.track_request.clone();
        DropdownPopupWindow::open(
            self.state.clone(),
            DropdownRequest {
                screen_origin: crate::dropdown_window::popup_at_pointer(w, pos),
                width: 255.,
                max_height: 300.,
                searchable: false,
                options,
                on_select: Arc::new(move |id| *pending.lock() = Some((lane, id))),
            },
            cx,
        );
    }

    pub(super) fn audio_rows(&self, t: FluentTheme, cx: &mut Context<Self>) -> Div {
        let (mut streams, index, muted, loaded, name) = {
            let s = self.state.lock();
            let ed = &s.editor;
            (
                ed.streams.clone(),
                ed.audio_index,
                ed.muted,
                ed.audio_loaded,
                ed.media_filename.clone(),
            )
        };
        if streams.is_empty() && loaded {
            streams.push(name.unwrap_or_else(|| "Audio".into()));
        }
        let total = streams.len();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(section_label(t, "AUDIO"))
                    .child(div().flex_1())
                    .child(
                        fluent_btn(t, false)
                            .id("attach-audio")
                            .child("Attach media…")
                            .on_click(cx.listener(|a, _, _, _| a.pick_media())),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "audio-mute",
                            muted,
                            ActionGuard::check(
                                loaded,
                                "Toggle audio playback",
                                "Attach playable audio first",
                            ),
                            cx.listener(|a, _, _, cx| a.track_action(Lane::Audio, "mute", cx)),
                        )
                        .child(if muted { "Unmute" } else { "Mute" }),
                    ),
            )
            .when(total == 0, |d| {
                d.child(
                    div()
                        .text_color(t.text_secondary)
                        .child("Attach audio or video to see its audio streams."),
                )
            })
            .children(streams.into_iter().enumerate().map(|(i, label)| {
                div()
                    .id(("stream", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(5.))
                    .p(px(10.))
                    .bg(t.bg_input)
                    .cursor_pointer()
                    .hover(move |d| d.bg(t.bg_control_hover))
                    .child(fluent_icon(
                        "waveform",
                        16.,
                        if i == index {
                            t.accent
                        } else {
                            t.text_secondary
                        },
                    ))
                    .child(div().flex_1().min_w(px(0.)).truncate().child(label))
                    .child(div().text_color(t.accent).child(if i != index {
                        "Select"
                    } else if muted {
                        "Muted"
                    } else {
                        "Selected"
                    }))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        a.lane = Lane::Audio;
                        if i != index {
                            a.track_action(Lane::Audio, &format!("audio-{i}"), cx);
                        }
                        cx.notify();
                    }))
            }))
    }
}
#[cfg(test)]
mod tests {
    use super::{EditorState, Lane, Segment, edit_track};
    #[test]
    fn selection_keeps_siblings_and_linked_rows_in_order() {
        let mut tr = super::Transcript::default();
        tr.add_track("A".into(), vec![]);
        tr.add_track("B".into(), vec![]);
        for idx in [0, 1, 0, 0, 1] {
            tr.activate_track(idx);
            let names = super::rows(&tr, false)
                .into_iter()
                .map(|row| row.name(&tr))
                .collect::<Vec<_>>();
            assert_eq!(names, ["Original", "A", "B"]);
            let managed = super::rows(&tr, true);
            assert_eq!(managed.len(), 6);
            assert!(
                managed
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|pair| !pair[0].linked()
                        && pair[1].linked()
                        && pair[0].other() == pair[1].other())
            );
        }
        tr.remove_active_track();
        assert_eq!(tr.other_tracks.len(), 1);
    }
    #[test]
    fn translated_copy_and_audio_focus() {
        let mut ed = EditorState::default();
        let mut seg = Segment::new(120, 630, "one");
        seg.translated_text = Some("uno".into());
        ed.transcript.translation_name = "Spanish".into();
        ed.transcript.segments.push(seg);
        edit_track(&mut ed, Lane::Translation, "extract");
        assert_eq!(ed.transcript.segments[0].text, "uno");
        assert_eq!(ed.transcript.track_name, "Original · Spanish");
        assert_eq!(ed.transcript.other_tracks[0].translation_name, "Spanish");
        assert_eq!(ed.transcript.other_tracks[0].segments[0].text, "one");
        let lanes = super::rows(&ed.transcript, false);
        assert_eq!(
            lanes,
            [Lane::Other(0), Lane::OtherTranslation(0), Lane::Subtitle]
        );
        assert_eq!(super::at(75., &lanes), Some(Lane::OtherTranslation(0)));
        assert_eq!(super::at(144., &lanes), Some(Lane::Audio));
        edit_track(&mut ed, Lane::Audio, "mute");
        assert!(ed.muted);
        assert!(ed.undo());
        assert_eq!(ed.transcript.segments[0].text, "one");
        assert!(ed.transcript.other_tracks.is_empty());
    }
}
