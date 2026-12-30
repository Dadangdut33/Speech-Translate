//! Dedicated Regroup Subtitles page: preview and apply a single undoable split/merge edit
//! to the active subtitle track without re-transcribing.
use super::*;
use crate::state::EditorState;
use st_core::regroup::{Limits, Preview};

pub(super) struct Controls {
    pub(super) words: Entity<FluentTextInput>,
    pub(super) seconds: Entity<FluentTextInput>,
    pub(super) gap: Entity<FluentTextInput>,
    join: bool,
    selected_only: bool,
    preview: Option<Plan>,
    pending: Option<Task<()>>,
    error: Option<String>,
}

struct Plan {
    original: Vec<Segment>,
    limits: Limits,
    selected: Option<usize>,
    result: Preview,
}

impl Controls {
    pub(super) fn new(cx: &mut Context<SubtitleEditorWindow>) -> Self {
        Self {
            words: cx.new(|cx| FluentTextInput::new("10", "Words", false, cx)),
            seconds: cx.new(|cx| FluentTextInput::new("6", "Seconds", false, cx)),
            gap: cx.new(|cx| FluentTextInput::new("250", "Pause", false, cx)),
            join: false,
            selected_only: false,
            preview: None,
            pending: None,
            error: None,
        }
    }

    fn limits(&self, cx: &App) -> Result<Limits, &'static str> {
        let number = |field: &Entity<FluentTextInput>, min, max| {
            field
                .read(cx)
                .value()
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|n| (min..=max).contains(n))
        };
        Ok(Limits {
            words: number(&self.words, 1, 500).ok_or("Enter 1–500 words per cue.")? as usize,
            duration_ms: number(&self.seconds, 1, 300).ok_or("Enter 1–300 seconds per cue.")?
                * 1000,
            join_gap_ms: if self.join && !self.selected_only {
                Some(number(&self.gap, 0, 5000).ok_or("Enter a pause of 0–5000 ms.")?)
            } else {
                None
            },
        })
    }
}

fn scope(tr: &Transcript, selected: Option<usize>) -> &[Segment] {
    match selected {
        Some(i) => tr
            .segments
            .get(i)
            .map(std::slice::from_ref)
            .unwrap_or_default(),
        None => &tr.segments,
    }
}

impl Plan {
    fn apply(self, ed: &mut EditorState, limits: Limits) -> Result<(), &'static str> {
        if self.limits != limits
            || (self.selected.is_some() && self.selected != ed.selected_index)
            || scope(&ed.transcript, self.selected) != self.original
        {
            return Err("The track or settings changed. Preview again before applying.");
        }
        let Some(first) = self.result.first_change else {
            return Ok(());
        };
        ed.push_undo();
        let start = self.selected.unwrap_or(0);
        ed.transcript
            .segments
            .splice(start..start + self.original.len(), self.result.cues);
        ed.selected_index = Some(start + first);
        ed.message = format!(
            "Regrouped subtitles · {} cues. Undo restores the previous timing.",
            ed.transcript.segments.len()
        );
        ed.changed();
        Ok(())
    }
}

impl SubtitleEditorWindow {
    fn preview_regroup(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        let controls = &mut self.regroup;
        controls.preview = None;
        controls.pending = None;
        let limits = controls.limits(cx)?;
        let (selected, original) = {
            let state = self.state.lock();
            let ed = &state.editor;
            let selected = if controls.selected_only {
                Some(ed.selected_index.ok_or("Select a cue first.")?)
            } else {
                None
            };
            (selected, scope(&ed.transcript, selected).to_vec())
        };
        if original.is_empty() {
            return Err("There are no cues to regroup.");
        }
        controls.pending = Some(cx.spawn_in(w, async move |weak, cx| {
            let plan = cx
                .background_executor()
                .spawn(async move {
                    let result = limits.preview(&original);
                    Plan {
                        original,
                        limits,
                        selected,
                        result,
                    }
                })
                .await;
            let _ = weak.update_in(cx, |a, _, cx| {
                a.regroup.preview = Some(plan);
                a.regroup.pending = None;
                cx.notify();
            });
        }));
        Ok(())
    }

    pub(super) fn regroup_panel(
        &self,
        content: Div,
        t: FluentTheme,
        tr: &Transcript,
        cx: &mut Context<Self>,
    ) -> Div {
        let selected = self.state.lock().editor.selected_index;
        let controls = &self.regroup;
        let only = controls.selected_only;
        let join = controls.join;
        let locked_count = tr
            .segments
            .iter()
            .filter(|s| s.text_locked || s.translation_locked)
            .count();

        let rule_row = |title: &'static str,
                        desc: &'static str,
                        unit: &'static str,
                        input: &Entity<FluentTextInput>| {
            div()
                .py(px(7.0))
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
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .whitespace_normal()
                                .child(desc),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_shrink_0()
                        .child(div().w(px(68.0)).child(input.clone()))
                        .child(
                            div()
                                .w(px(34.0))
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(unit),
                        ),
                )
        };

        let preview = controls.preview.as_ref();
        let ready = preview.is_some_and(|p| {
            p.result.first_change.is_some()
                && controls.limits(cx).ok() == Some(p.limits)
                && (!only || p.selected == selected)
                && scope(tr, p.selected) == p.original
        });

        let preview_btn = fluent_btn(t, false)
            .id("regroup-preview")
            .h(px(30.0))
            .child(fluent_icon("wand", 13.0, t.accent))
            .child(if controls.pending.is_some() {
                "Preparing preview…"
            } else {
                "Preview changes"
            })
            .on_click(cx.listener(|a, _, w, cx| {
                a.regroup.error = a.preview_regroup(w, cx).err().map(String::from);
                w.focus(&a.focus, cx);
                cx.notify();
            }));

        let guard = ActionGuard::check(
            ready,
            "Apply as one undoable edit",
            "Preview changes to the current cues first",
        );
        let apply_btn = guarded_btn(
            t,
            "regroup-apply",
            true,
            guard,
            cx.listener(|a, _, w, cx| {
                let Some(plan) = a.regroup.preview.take() else {
                    return;
                };
                let result = a
                    .regroup
                    .limits(cx)
                    .and_then(|limits| plan.apply(&mut a.state.lock().editor, limits));
                a.regroup.error = result.err().map(String::from);
                a.refresh_inputs(cx);
                w.focus(&a.focus, cx);
                cx.notify();
            }),
        )
        .h(px(30.0))
        .child(if only {
            "Apply to selected cue"
        } else {
            "Apply to track"
        });

        let scope_btn = |id: &'static str,
                         label: String,
                         active: bool,
                         select_only: bool,
                         cx: &mut Context<Self>| {
            fluent_btn(t, false)
                .id(id)
                .flex_1()
                .h(px(30.0))
                .when(active, |el| {
                    el.bg(t.accent.opacity(0.14))
                        .border_color(t.accent)
                        .text_color(t.accent)
                })
                .child(label)
                .on_click(cx.listener(move |a, _, _, cx| {
                    let c = &mut a.regroup;
                    if c.selected_only != select_only {
                        c.selected_only = select_only;
                        c.preview = None;
                        c.pending = None;
                        c.error = None;
                        cx.notify();
                    }
                }))
        };

        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(
                        div()
                            .w(px(30.0))
                            .h(px(30.0))
                            .flex_shrink_0()
                            .rounded(px(7.0))
                            .bg(t.accent.opacity(0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(fluent_icon("wand", 15.0, t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Regroup Subtitles"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .whitespace_normal()
                                    .child("Re-split overly long blocks or join short cues using existing word timings — no re-transcription needed."),
                            ),
                    ),
            )
            .child(badge(t.bg_control, t.text_secondary, tr.track_name.clone()));

        let scope_card = group_box(t)
            .bg(t.bg_input)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(scope_btn(
                        "regroup-scope-track",
                        format!("Entire track ({} cues)", tr.segments.len()),
                        !only,
                        false,
                        cx,
                    ))
                    .child(scope_btn(
                        "regroup-one",
                        match selected {
                            Some(i) => format!("Selected cue (#{})", i + 1),
                            None => "Selected cue only".into(),
                        },
                        only,
                        true,
                        cx,
                    )),
            )
            .when(locked_count > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(fluent_icon("lock", 12.0, t.warning))
                        .child(format!(
                            "{locked_count} locked cue(s) on this track will remain untouched."
                        )),
                )
            });

        let rules_card = group_box(t)
            .bg(t.bg_input)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(rule_row(
                "Max words per cue",
                "Breaks cues with too many words at natural punctuation or word boundaries.",
                "words",
                &controls.words,
            ))
            .child(rule_row(
                "Target cue duration",
                "Splits long stretches into shorter, easier-to-read subtitle blocks.",
                "sec",
                &controls.seconds,
            ))
            .when(!only, |d| {
                d.child(
                    div()
                        .py(px(8.0))
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .bg(t.bg_card)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("regroup-join")
                                .cursor_pointer()
                                .child(fluent_checkbox(t, join, "Join adjacent short cues"))
                                .on_click(cx.listener(move |a, _, _, cx| {
                                    let c = &mut a.regroup;
                                    c.join = !join;
                                    c.preview = None;
                                    c.pending = None;
                                    c.error = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .whitespace_normal()
                                .child("Combines consecutive short cues separated by a brief pause while preserving speaker changes and locked cues."),
                        )
                        .when(join, |box_d| {
                            box_d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_color(t.text_secondary)
                                            .child("Maximum pause between cues"),
                                    )
                                    .child(div().w(px(72.0)).child(controls.gap.clone()))
                                    .child(div().text_color(t.text_muted).child("ms")),
                            )
                        }),
                )
            });

        let preview_card = group_box(t)
            .bg(t.bg_input)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(preview_btn)
                    .child(apply_btn)
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child("Undo restores original cues in 1 step"),
                    ),
            )
            .when_some(controls.error.clone(), |d, msg| {
                d.child(
                    div()
                        .p(px(8.0))
                        .rounded(px(5.0))
                        .bg(rgba(0xf59e0b18))
                        .border_1()
                        .border_color(rgba(0xf59e0b44))
                        .text_color(t.warning)
                        .child(msg),
                )
            })
            .when_some(preview, |d, p| d.child(p.summary(t, ready)))
            .when(preview.is_none() && controls.error.is_none(), |d| {
                d.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Click Preview changes to inspect split boundaries and cue counts before applying."),
                )
            });

        content
            .child(header)
            .child(section_label(t, "TARGET SCOPE"))
            .child(scope_card)
            .child(section_label(t, "SPLIT & MERGE RULES"))
            .child(rules_card)
            .child(section_label(t, "PREVIEW & APPLY"))
            .child(preview_card)
    }
}

impl Plan {
    fn summary(&self, t: FluentTheme, ready: bool) -> Div {
        let result = &self.result;
        let mut details = div().flex().flex_col().gap(px(8.0)).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(badge(
                    t.accent.opacity(0.14),
                    t.accent,
                    format!("{} → {} cues", self.original.len(), result.cues.len()),
                ))
                .child(badge(
                    t.bg_control,
                    t.text_secondary,
                    format!("{} splits", result.splits),
                ))
                .child(badge(
                    t.bg_control,
                    t.text_secondary,
                    format!("{} joins", result.joins),
                ))
                .when(result.locked > 0, |d| {
                    d.child(badge(
                        rgba(0xf59e0b1f),
                        t.warning,
                        format!("{} locked kept", result.locked),
                    ))
                }),
        );
        let Some(first) = result.first_change else {
            return details.child(
                div()
                    .text_color(t.text_secondary)
                    .child("No changes needed — all cues already fit these limits."),
            );
        };
        if !ready {
            return details.child(
                div()
                    .text_color(t.warning)
                    .child("Preview again to match your current settings and cues."),
            );
        }
        if result.estimated > 0 {
            let msg = format!(
                "{} source cue(s) lacked word timestamps; boundaries were estimated proportionally. Review their timing.",
                result.estimated
            );
            details = details.child(
                div()
                    .p(px(8.0))
                    .rounded(px(5.0))
                    .bg(rgba(0xf59e0b14))
                    .border_1()
                    .border_color(rgba(0xf59e0b38))
                    .text_size(px(11.0))
                    .text_color(t.warning)
                    .whitespace_normal()
                    .child(msg),
            );
        }
        if result.bilingual > 0 {
            let msg = "Translations were divided proportionally across split cues. Review their phrasing after applying.";
            details = details.child(
                div()
                    .p(px(8.0))
                    .rounded(px(5.0))
                    .bg(rgba(0xf59e0b14))
                    .border_1()
                    .border_color(rgba(0xf59e0b38))
                    .text_size(px(11.0))
                    .text_color(t.warning)
                    .whitespace_normal()
                    .child(msg),
            );
        }
        for cue in result.cues.iter().skip(first).take(3) {
            let time = format!("{} → {}", fmt_srt_ts(cue.start_ms), fmt_srt_ts(cue.end_ms));
            details = details.child(
                div()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(t.bg_card)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(div().text_size(px(10.5)).text_color(t.accent).child(time))
                    .child(
                        div()
                            .whitespace_normal()
                            .text_color(t.text_primary)
                            .child(cue.text.clone()),
                    )
                    .when_some(cue.translated_text.clone(), |d, tl| {
                        d.child(
                            div()
                                .whitespace_normal()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(tl),
                        )
                    }),
            );
        }
        details
    }
}

#[cfg(test)]
mod tests {
    use super::{EditorState, Limits, Plan, Segment};

    #[gpui::test]
    fn background_preview_leaves_track_unchanged(cx: &mut gpui::TestAppContext) {
        use super::{AppState, Panel, SubtitleEditorWindow};
        let dir = std::env::temp_dir().join(format!("st-regroup-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let (_view, _vcx) =
            cx.add_window_view(|_, cx| crate::SpeechTranslateApp::new_headless(state.clone(), cx));
        cx.update(|app| SubtitleEditorWindow::open(state.clone(), app));
        cx.run_until_parked();
        let handle = state
            .lock()
            .editor_win
            .unwrap()
            .downcast::<SubtitleEditorWindow>()
            .unwrap();
        let cue = Segment::new(
            0,
            9000,
            "one two three four five six seven eight nine ten eleven",
        );
        {
            let mut s = state.lock();
            s.editor.home = false;
            s.editor.transcript.segments = vec![cue.clone()];
            s.editor.selected_index = Some(0);
            s.editor.changed();
        }
        handle
            .update(cx, |a, w, cx| {
                a.panel = Panel::Regroup;
                a.preview_regroup(w, cx).unwrap();
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        cx.refresh().unwrap();
        handle
            .update(cx, |a, _, _| {
                let preview = a.regroup.preview.as_ref().unwrap();
                assert_eq!(preview.result.cues.len(), 2);
                assert!(a.regroup.pending.is_none());
            })
            .unwrap();
        assert_eq!(state.lock().editor.transcript.segments, [cue]);
        state.lock().db.take();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn regroup_only_selected_is_undoable_and_rejects_stale_preview() {
        let mut ed = EditorState {
            selected_index: Some(1),
            ..Default::default()
        };
        ed.transcript.segments = vec![
            Segment::new(0, 2000, "leave this cue alone"),
            Segment::new(3000, 7000, "one two three four"),
        ];
        let before = ed.transcript.clone();
        let limits = Limits {
            words: 2,
            duration_ms: 5000,
            join_gap_ms: None,
        };
        let plan = || {
            let original = vec![before.segments[1].clone()];
            Plan {
                result: limits.preview(&original),
                original,
                limits,
                selected: Some(1),
            }
        };
        plan().apply(&mut ed, limits).unwrap();
        assert_eq!(ed.transcript.segments.len(), 3);
        assert_eq!(ed.transcript.segments[0], before.segments[0]);
        assert!(ed.undo());
        assert_eq!(ed.transcript, before);
        ed.transcript.segments[1].text_locked = true;
        assert!(plan().apply(&mut ed, limits).is_err());
        assert!(ed.undo_stack.is_empty());
    }
}
