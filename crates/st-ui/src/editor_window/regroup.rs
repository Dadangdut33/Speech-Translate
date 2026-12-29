//! Preview and apply a single undoable edit to the active subtitle track.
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
        t: FluentTheme,
        tr: &Transcript,
        selected: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Div {
        let controls = &self.regroup;
        let only = controls.selected_only;
        let join = controls.join;
        let field = |label: &'static str, input: &Entity<FluentTextInput>| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(label)
                .child(div().w(px(66.)).child(input.clone()))
        };
        let row = || div().flex().items_center().flex_wrap().gap(px(10.));
        let check = |id: &'static str, label: &'static str, on: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .cursor_pointer()
                .child(fluent_checkbox(t, on, label))
                .on_click(cx.listener(move |a, _, _, cx| {
                    let c = &mut a.regroup;
                    if id == "regroup-one" {
                        c.selected_only = !on;
                    } else {
                        c.join = !on;
                    }
                    c.preview = None;
                    c.pending = None;
                    c.error = None;
                    cx.notify();
                }))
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
        .child(if only {
            "Apply to cue"
        } else {
            "Apply to track"
        });
        let hint = "Split existing text at word boundaries, near punctuation when possible. Locked cues stay unchanged.";
        let body = group_box(t)
            .bg(t.bg_input)
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().text_color(t.text_secondary).child(hint))
            .child(
                row()
                    .child(field("Max words", &controls.words))
                    .child(field("Target seconds", &controls.seconds)),
            )
            .child(
                row()
                    .child(check("regroup-one", "Selected cue only", only, cx))
                    .when(!only, |r| {
                        r.child(check("regroup-join", "Join short cues", join, cx))
                    })
                    .when(!only && join, |r| {
                        r.child(field("Max pause (ms)", &controls.gap))
                    }),
            )
            .child(row().child(preview_btn).child(apply_btn))
            .when_some(controls.error.clone(), |d, msg| {
                d.child(div().text_color(t.warning).child(msg))
            })
            .when_some(preview, |d, p| d.child(p.summary(t, ready)));
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(section_label(t, "REGROUP SUBTITLES"))
            .child(body)
    }
}

impl Plan {
    fn summary(&self, t: FluentTheme, ready: bool) -> Div {
        let result = &self.result;
        let counts = format!(
            "{} → {} cues   ·   {} splits   ·   {} joins   ·   {} locked",
            self.original.len(),
            result.cues.len(),
            result.splits,
            result.joins,
            result.locked
        );
        let mut details = div().flex().flex_col().gap(px(8.)).child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.accent)
                .child(counts),
        );
        let Some(first) = result.first_change else {
            return details.child("No changes needed for these settings.");
        };
        if !ready {
            return details.child(
                div()
                    .text_color(t.warning)
                    .child("Preview again to use the current settings and cues."),
            );
        }
        if result.estimated > 0 {
            let msg = format!(
                "Source cues with estimated timing · {}. Check the new boundaries.",
                result.estimated
            );
            details = details.child(div().text_color(t.warning).child(msg));
        }
        if result.bilingual > 0 {
            let msg =
                "Translations are divided proportionally. Review their phrasing after splitting.";
            details = details.child(div().text_color(t.warning).child(msg));
        }
        for cue in result.cues.iter().skip(first).take(3) {
            let time = format!(
                "{}   →   {}",
                fmt_srt_ts(cue.start_ms),
                fmt_srt_ts(cue.end_ms)
            );
            details = details.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_color(t.text_muted).child(time))
                    .child(div().whitespace_normal().child(cue.text.clone()))
                    .when_some(cue.translated_text.clone(), |d, tl| {
                        d.child(
                            div()
                                .whitespace_normal()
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
                a.panel = Panel::Tools;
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
