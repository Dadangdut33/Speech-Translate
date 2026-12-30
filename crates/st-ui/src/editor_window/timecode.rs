use super::*;
use st_core::subtitle::fmt_vtt_ts;

pub(super) struct Scrub {
    x: f32,
    initial: u64,
    unit: i64,
    moved: bool,
    index: usize,
    revision: u64,
}

fn parse_duration(text: &str) -> Option<u32> {
    let text = text.trim();
    if !text.contains(':') {
        return text.parse().ok();
    }
    let mut parts = text.split(':');
    let hours = parts.next()?.parse::<u32>().ok()?;
    let minutes = parts.next()?.parse::<u32>().ok()?;
    let last = parts.next()?;
    let (seconds, fraction) = last.split_once(['.', ',']).unwrap_or((last, ""));
    let seconds = seconds.parse::<u32>().ok()?;
    if parts.next().is_some()
        || minutes >= 60
        || seconds >= 60
        || fraction.len() > 3
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let ms = format!("{fraction:0<3}").parse::<u32>().ok()?;
    hours
        .checked_mul(3_600_000)?
        .checked_add(minutes * 60_000 + seconds * 1000 + ms)
}

impl SubtitleEditorWindow {
    pub(super) fn set_duration(&mut self, value: &str, cx: &mut Context<Self>) {
        self.editing_duration = false;
        let duration = parse_duration(value);
        {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            if !ed
                .selected_index
                .and_then(|i| ed.transcript.segments.get(i))
                .is_some_and(|seg| Some(seg.duration_ms()) == duration.map(u64::from))
            {
                studio::apply(ed, "duration", duration);
            }
        }
        self.refresh_inputs(cx);
        cx.notify();
    }

    pub(super) fn scrub_duration(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(scrub) = self.duration_scrub.as_mut() else {
            return;
        };
        if !ev.dragging() {
            self.duration_scrub = None;
            return;
        }
        let dx = f32::from(ev.position.x) - scrub.x;
        let delta = (dx / 4.).trunc() as i64 * scrub.unit;
        let ms = scrub
            .initial
            .saturating_add_signed(delta)
            .clamp(100, u32::MAX as u64);
        let mut s = self.state.lock();
        let ed = &mut s.editor;
        if ed.selected_index != Some(scrub.index) || ed.revision != scrub.revision {
            self.duration_scrub = None;
            return;
        }
        let Some(seg) = ed.transcript.segments.get(scrub.index) else {
            return;
        };
        if ms == seg.duration_ms() {
            return;
        }
        if !scrub.moved {
            ed.push_undo();
            scrub.moved = true;
        }
        let seg = &mut ed.transcript.segments[scrub.index];
        seg.end_ms = seg.start_ms.saturating_add(ms);
        ed.duration_ms = ed.duration_ms.max(seg.end_ms.saturating_add(500));
        drop(s);
        cx.notify();
    }

    pub(super) fn finish_duration(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(scrub) = self.duration_scrub.take() {
            self.refresh_inputs(cx);
            if !scrub.moved {
                self.editing_duration = true;
                let focus = self.duration_input.update(cx, |input, cx| {
                    input.select_all(cx);
                    input.focus_handle(cx)
                });
                window.focus(&focus, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn duration_control(
        &self,
        t: FluentTheme,
        seg: Option<&Segment>,
        cx: &mut Context<Self>,
    ) -> Div {
        let base = div().w(px(134.)).h(px(30.)).flex_shrink_0();
        if self.editing_duration {
            return base.child(self.duration_input.clone());
        }
        let Some(seg) = seg else {
            return base
                .flex()
                .items_center()
                .text_color(t.text_muted)
                .child("—");
        };
        let duration = seg.duration_ms();
        let time = fmt_vtt_ts(duration);
        base.flex()
            .items_center()
            .justify_center()
            .bg(t.bg_input)
            .rounded(px(5.))
            .border_1()
            .border_color(t.border_control)
            .children(time.split([':', '.']).enumerate().map(|(i, digits)| {
                let unit = [3_600_000, 60_000, 1000, 1][i];
                let name = ["hours", "minutes", "seconds", "milliseconds"][i];
                div()
                    .flex()
                    .items_center()
                    .when(i > 0, |d| d.child(if i == 3 { "." } else { ":" }))
                    .child(with_fluent_tooltip(
                        div()
                            .id(("duration-unit", i))
                            .debug_selector(|| format!("duration-{name}"))
                            .cursor(CursorStyle::ResizeLeftRight)
                            .px(px(3.))
                            .py(px(3.))
                            .rounded(px(3.))
                            .text_color(t.accent)
                            .hover(move |d| d.bg(t.bg_control_hover))
                            .child(digits.to_owned())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |a, ev: &MouseDownEvent, w, cx| {
                                    w.focus(&a.focus, cx);
                                    let s = a.state.lock();
                                    if let Some(index) = s.editor.selected_index {
                                        a.duration_scrub = Some(Scrub {
                                            x: f32::from(ev.position.x),
                                            initial: duration,
                                            unit,
                                            moved: false,
                                            index,
                                            revision: s.editor.revision,
                                        });
                                    }
                                    cx.stop_propagation();
                                }),
                            ),
                        t,
                        format!("Drag to adjust {name} or click to type a timecode"),
                        false,
                    ))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_duration;
    #[test]
    fn parse_precise_timecode() {
        assert_eq!(parse_duration("00:01:02.345"), Some(62345));
        assert_eq!(parse_duration("01:00:02,5"), Some(3602500));
        assert_eq!(parse_duration("00:02:00"), Some(120000));
        assert_eq!(parse_duration("1379"), Some(1379));
        for bad in ["01:70:05", "00:00:02.3456", "4294967295:00:00", "00:60"] {
            assert_eq!(parse_duration(bad), None);
        }
    }
}
