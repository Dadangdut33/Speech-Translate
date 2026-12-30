//! Self-explanatory Timing tools tab for selected-cue trimming, track shifting, and overlap cleanup.
use super::*;

impl SubtitleEditorWindow {
    pub(super) fn timing_panel(
        &self,
        content: Div,
        t: FluentTheme,
        tr: &Transcript,
        cx: &mut Context<Self>,
    ) -> Div {
        let (selected, pos) = {
            let s = self.state.lock();
            (s.editor.selected_index, s.editor.playhead_ms)
        };
        let current = selected.and_then(|i| tr.segments.get(i));
        let overlaps = tr
            .segments
            .windows(2)
            .filter(|p| p[0].end_ms > p[1].start_ms)
            .count();

        let action_btn = |id: &'static str,
                          label: &'static str,
                          enabled: bool,
                          disabled_tip: &'static str,
                          cx: &mut Context<Self>| {
            guarded_btn(
                t,
                id,
                false,
                ActionGuard::check(enabled, label, disabled_tip),
                cx.listener(move |a, _, w, cx| {
                    let offset = a.shift_input.read(cx).value().trim().parse::<u32>().ok();
                    studio::apply(&mut a.state.lock().editor, id, offset);
                    a.refresh_inputs(cx);
                    w.focus(&a.focus, cx);
                    cx.notify();
                }),
            )
            .h(px(28.0))
            .px(px(10.0))
            .flex_shrink_0()
            .child(label)
        };

        let tool_row = |icon: &'static str,
                        title: &'static str,
                        shortcut: Option<&'static str>,
                        desc: &'static str,
                        btn: Stateful<Div>| {
            div()
                .py(px(8.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(28.0))
                        .h(px(28.0))
                        .flex_shrink_0()
                        .rounded(px(6.0))
                        .bg(t.bg_control)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(fluent_icon(icon, 14.0, t.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(title),
                                )
                                .when_some(shortcut, |d, key| {
                                    d.child(
                                        div()
                                            .px(px(5.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(t.bg_input)
                                            .border_1()
                                            .border_color(t.border_control)
                                            .text_size(px(10.0))
                                            .text_color(t.text_secondary)
                                            .child(key),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .whitespace_normal()
                                .child(desc),
                        ),
                )
                .child(btn)
        };

        let in_ready = current.is_some_and(|s| pos.saturating_add(100) <= s.end_ms);
        let out_ready = current.is_some_and(|s| pos >= s.start_ms.saturating_add(100));
        let split_at_playhead = current.is_some_and(|s| s.start_ms < pos && pos < s.end_ms);
        let can_merge = selected.is_some_and(|i| i + 1 < tr.segments.len());

        let selected_card = group_box(t)
            .bg(t.bg_input)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_card)
                    .border_1()
                    .border_color(if current.is_some() {
                        t.accent.opacity(0.35)
                    } else {
                        t.border_subtle
                    })
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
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
                                    .gap(px(6.0))
                                    .when_some(selected, |d, idx| {
                                        d.child(badge(
                                            t.accent.opacity(0.14),
                                            t.accent,
                                            format!("Cue #{}", idx + 1),
                                        ))
                                    })
                                    .when_some(current, |d, s| {
                                        d.child(
                                            div().text_size(px(11.0)).text_color(t.accent).child(
                                                format!(
                                                    "{} → {}",
                                                    fmt_srt_ts(s.start_ms),
                                                    fmt_srt_ts(s.end_ms)
                                                ),
                                            ),
                                        )
                                    })
                                    .when(current.is_none(), |d| {
                                        d.child(
                                            div().text_color(t.text_muted).child("No cue selected"),
                                        )
                                    }),
                            )
                            .when_some(current, |d, s| {
                                d.child(badge(
                                    t.bg_control,
                                    t.text_secondary,
                                    format!("{:.2} s", s.duration_ms() as f32 / 1000.0),
                                ))
                            }),
                    )
                    .child(
                        div()
                            .whitespace_normal()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if current.is_some() {
                                t.text_primary
                            } else {
                                t.text_muted
                            })
                            .child(current.map(|s| s.text.clone()).unwrap_or_else(|| {
                                "Select a cue in Cues or the timeline to use cue timing actions."
                                    .into()
                            })),
                    ),
            )
            .child(tool_row(
                "step-back",
                "Set Start to Playhead",
                Some("I"),
                "Moves this cue's in-point to the current playhead timestamp.",
                action_btn(
                    "in",
                    "Set start",
                    in_ready,
                    "Place the playhead at least 100 ms before the cue end",
                    cx,
                ),
            ))
            .child(tool_row(
                "step-forward",
                "Set End to Playhead",
                Some("O"),
                "Moves this cue's out-point to the current playhead timestamp.",
                action_btn(
                    "out",
                    "Set end",
                    out_ready,
                    "Place the playhead at least 100 ms after the cue start",
                    cx,
                ),
            ))
            .child(tool_row(
                "play",
                "Snap Cue to Playhead",
                None,
                "Shifts this cue to start at the playhead while preserving its duration.",
                action_btn(
                    "align",
                    "Move here",
                    current.is_some(),
                    "Select a cue first",
                    cx,
                ),
            ))
            .child(tool_row(
                "edit",
                "Split Cue",
                Some("Ctrl+B"),
                if split_at_playhead {
                    "Splits the selected cue cleanly at the playhead position."
                } else {
                    "Playhead is outside this cue — splits it evenly in half."
                },
                action_btn(
                    "split",
                    if split_at_playhead {
                        "Split at playhead"
                    } else {
                        "Split in half"
                    },
                    current.is_some(),
                    "Select a cue first",
                    cx,
                ),
            ))
            .child(tool_row(
                "plus",
                "Merge with Next Cue",
                Some("Ctrl+M"),
                "Combines this cue and the next cue (text, translations, and word timings).",
                action_btn(
                    "merge",
                    "Merge next",
                    can_merge,
                    "Select a cue that has a following cue",
                    cx,
                ),
            ));

        let shift_card = group_box(t)
            .bg(t.bg_input)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(t.text_secondary)
                    .whitespace_normal()
                    .child("Shift every cue on this track earlier or later by a fixed millisecond offset to correct audio sync drift."),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().text_color(t.text_secondary).child("Offset"))
                    .child(div().w(px(96.0)).child(self.shift_input.clone()))
                    .child(div().text_color(t.text_secondary).child("ms"))
                    .child(action_btn(
                        "earlier",
                        "Shift earlier (−)",
                        !tr.segments.is_empty(),
                        "Add at least one cue first",
                        cx,
                    ))
                    .child(action_btn(
                        "later",
                        "Shift later (+)",
                        !tr.segments.is_empty(),
                        "Add at least one cue first",
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child("Presets:"),
                    )
                    .children(["100", "250", "500", "1000"].into_iter().map(|ms| {
                        fluent_btn(t, false)
                            .id(SharedString::from(format!("shift-preset-{ms}")))
                            .h(px(23.0))
                            .px(px(8.0))
                            .child(format!("{ms} ms"))
                            .on_click(cx.listener(move |a, _, _, cx| {
                                a.shift_input.update(cx, |i, cx| i.set_value(ms, cx));
                                cx.notify();
                            }))
                    })),
            );

        let cleanup_card = group_box(t)
            .bg(t.bg_input)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(tool_row(
                "list",
                "Sort Chronologically",
                None,
                "Orders every cue on this track by ascending start timestamp.",
                action_btn(
                    "sort",
                    "Sort by time",
                    tr.segments.len() > 1,
                    "Requires at least 2 cues",
                    cx,
                ),
            ))
            .child(tool_row(
                "check",
                "Trim Overlaps",
                None,
                "Shortens cue end times wherever consecutive cues collide on the timeline.",
                action_btn(
                    "overlap",
                    if overlaps > 0 {
                        "Fix overlaps"
                    } else {
                        "No overlaps"
                    },
                    overlaps > 0,
                    "Track has no overlapping cues",
                    cx,
                ),
            ));

        let regroup_promo = div()
            .p(px(12.0))
            .rounded(px(7.0))
            .bg(t.accent.opacity(0.08))
            .border_1()
            .border_color(t.accent.opacity(0.32))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(fluent_icon("wand", 15.0, t.accent))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Re-split long blocks or join tiny cues?"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child("Use the dedicated Regroup tab with live preview and one-step undo."),
                            ),
                    ),
            )
            .child(
                fluent_btn(t, false)
                    .id("timing-open-regroup")
                    .h(px(28.0))
                    .flex_shrink_0()
                    .child("Open Regroup")
                    .child(fluent_icon("chevron-right", 13.0, t.text_primary))
                    .on_click(cx.listener(|a, _, w, cx| {
                        a.panel = Panel::Regroup;
                        w.focus(&a.focus, cx);
                        cx.notify();
                    })),
            );

        content
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_label(t, "SELECTED CUE TIMING"))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(format!("Playhead  {}", fmt_srt_ts(pos))),
                    ),
            )
            .child(selected_card)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_label(t, "SHIFT ENTIRE TRACK"))
                    .child(badge(t.bg_control, t.text_secondary, tr.track_name.clone())),
            )
            .child(shift_card)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_label(t, "TRACK CLEANUP"))
                    .child(badge(
                        if overlaps > 0 {
                            rgba(0xf59e0b1f)
                        } else {
                            t.success_bg
                        },
                        if overlaps > 0 { t.warning } else { t.success },
                        if overlaps == 0 {
                            "0 overlaps".into()
                        } else if overlaps == 1 {
                            "1 overlap".into()
                        } else {
                            format!("{overlaps} overlaps")
                        },
                    )),
            )
            .child(cleanup_card)
            .child(regroup_promo)
    }
}
