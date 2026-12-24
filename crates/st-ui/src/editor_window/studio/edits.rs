use super::*;
use crate::state::EditorState;

pub(in crate::editor_window) fn apply(ed: &mut EditorState, action: &str, offset: Option<u32>) {
    let index = ed
        .selected_index
        .filter(|&i| i < ed.transcript.segments.len());
    let pos = ed.playhead_ms;
    match action {
        "play" => {
            ed.toggle_playback();
            ed.changed();
            return;
        }
        "fit" => {
            ed.timeline_zoom = 1.0;
            ed.changed();
            return;
        }
        "duration" if !offset.is_some_and(|n| n >= 100) || index.is_none() => {
            ed.message = "Select a cue and enter a duration of 100 ms or more.".into();
            ed.changed();
            return;
        }
        "merge" if index.is_none_or(|i| i + 1 >= ed.transcript.segments.len()) => {
            ed.message = "Select a cue with a following cue to merge.".into();
            ed.changed();
            return;
        }
        "earlier" | "later" if offset.is_none() => {
            ed.message = "Enter a positive offset in milliseconds.".into();
            ed.changed();
            return;
        }
        "in" | "out"
            if !index.is_some_and(|i| {
                let seg = &ed.transcript.segments[i];
                if action == "in" {
                    pos.saturating_add(100) <= seg.end_ms
                } else {
                    pos >= seg.start_ms.saturating_add(100)
                }
            }) =>
        {
            ed.message = "Select a cue and allow at least 100 ms between in and out.".into();
            ed.changed();
            return;
        }
        "clear-translation" | "align" | "delete" | "split" | "merge" | "duplicate"
            if index.is_none() =>
        {
            ed.message = "Select a cue first.".into();
            ed.changed();
            return;
        }
        _ => {}
    }
    ed.push_undo();
    ed.message.clear();
    let tr = &mut ed.transcript;
    let i = index.unwrap_or(0);
    match action {
        "duration" => {
            tr.segments[i].end_ms = tr.segments[i]
                .start_ms
                .saturating_add(u64::from(offset.unwrap_or_default()))
        }
        "in" => tr.segments[i].start_ms = pos,
        "out" => tr.segments[i].end_ms = pos,
        "earlier" | "later" => {
            let delta = i64::from(offset.unwrap_or_default());
            let start = tr.segments.iter().map(|s| s.start_ms).min().unwrap_or(0);
            tr.shift_all(if action == "earlier" {
                -delta.min(start as i64)
            } else {
                delta
            });
        }
        "sort" | "overlap" => {
            tr.sort_by_time();
            if action == "overlap" {
                for i in 1..tr.segments.len() {
                    let next = tr.segments[i].start_ms;
                    let prev = &mut tr.segments[i - 1];
                    if next >= prev.start_ms + 100 {
                        prev.end_ms = prev.end_ms.min(next);
                    }
                }
            }
        }
        "insert" => {
            let end = tr
                .segments
                .iter()
                .map(|seg| seg.start_ms)
                .filter(|&t| t >= pos.saturating_add(100))
                .min()
                .unwrap_or(u64::MAX)
                .min(pos.saturating_add(2000));
            let cue = Segment::new(pos, end, "New cue");
            let id = cue.id;
            tr.segments.push(cue);
            tr.sort_by_time();
            ed.selected_index = tr.segments.iter().position(|s| s.id == id);
        }
        "align" | "duplicate" => {
            let mut seg = tr.segments[i].clone();
            let start = if action == "align" { pos } else { seg.end_ms };
            let delta = start as i64 - seg.start_ms as i64;
            seg.end_ms = start + seg.duration_ms();
            seg.start_ms = start;
            for word in &mut seg.words {
                word.start_ms = word.start_ms.saturating_add_signed(delta);
                word.end_ms = word.end_ms.saturating_add_signed(delta);
            }
            if action == "align" {
                tr.segments[i] = seg;
            } else {
                tr.segments.insert(i + 1, seg);
                ed.selected_index = Some(i + 1);
            }
        }
        "clear-translation" => {
            if tr.segments[i].translation_locked {
                ed.message = "Unlock translation before clearing it.".into();
                ed.changed();
                return;
            }
            tr.segments[i].translated_text = None;
        }
        "lock-text" => {
            tr.segments[i].text_locked = !tr.segments[i].text_locked;
            ed.message = if tr.segments[i].text_locked {
                "Transcribed text locked — protected during reprocess.".into()
            } else {
                "Transcribed text unlocked.".into()
            };
        }
        "lock-tl" => {
            tr.segments[i].translation_locked = !tr.segments[i].translation_locked;
            ed.message = if tr.segments[i].translation_locked {
                "Translation locked — protected during reprocess.".into()
            } else {
                "Translation unlocked.".into()
            };
        }
        "delete" => {
            tr.segments.remove(i);
        }
        "merge" => {
            tr.merge_with_next(i);
        }
        "split" => {
            let seg = &tr.segments[i];
            let at = if pos > seg.start_ms && pos < seg.end_ms {
                pos
            } else {
                seg.start_ms + seg.duration_ms() / 2
            };
            tr.split_segment(i, at);
        }
        _ => {}
    }
    ed.changed();
}
