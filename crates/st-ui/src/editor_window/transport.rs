use super::*;

impl SubtitleEditorWindow {
    pub(super) fn transport(&mut self, cmd: &str, cx: &mut Context<Self>) {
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

    pub(super) fn follow_playhead(&self) {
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

    pub(super) fn transport_bar(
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

    pub(super) fn trim_controls(
        &self,
        t: FluentTheme,
        seg: Option<&Segment>,
        cx: &mut Context<Self>,
    ) -> Div {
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
}
