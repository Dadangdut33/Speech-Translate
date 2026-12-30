//! Text editing for a timed cue. Layout tracks soft wraps in pixels while
//! selection, editing and saved content always use the original UTF-8 bytes.
mod native;

use crate::fluent::{FluentTheme, fluent_v_scrollbar};
use crate::text_input::TextInputEvent;
use gpui::*;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default, Clone)]
struct Buffer {
    text: String,
    anchor: usize,
    cursor: usize,
}

impl Buffer {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn previous(&self, word: bool) -> usize {
        if word {
            let left = self.text[..self.cursor].trim_end();
            return left.rfind(char::is_whitespace).map_or(0, |i| {
                i + left[i..].chars().next().map_or(0, char::len_utf8)
            });
        }
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self, word: bool) -> usize {
        if word {
            let right = &self.text[self.cursor..];
            let start = right.find(char::is_whitespace).unwrap_or(right.len());
            return self.text.len() - right[start..].trim_start().len();
        }
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    fn hit(&self, layout: &TextLayout, pos: Point<Pixels>) -> usize {
        let ix = layout.index_for_position(pos).unwrap_or_else(|i| i);
        self.text.floor_char_boundary(ix.min(self.text.len()))
    }
}

pub(super) struct CueInput {
    buffer: Buffer,
    placeholder: &'static str,
    focus: FocusHandle,
    scroll: ScrollHandle,
    theme: Option<FluentTheme>,
    layout: Rc<RefCell<Option<TextLayout>>>,
    reveal: bool,
    dragging: bool,
    marked: Option<Range<usize>>,
    undo: Vec<Buffer>,
    redo: Vec<Buffer>,
}

impl EventEmitter<TextInputEvent> for CueInput {}

impl Focusable for CueInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl CueInput {
    pub(super) fn new(text: String, placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        Self {
            buffer: Buffer {
                text,
                ..Default::default()
            },
            placeholder,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            theme: None,
            layout: Default::default(),
            reveal: false,
            dragging: false,
            marked: None,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub(super) fn set_theme(&mut self, theme: FluentTheme, cx: &mut Context<Self>) {
        self.theme = Some(theme);
        cx.notify();
    }

    pub(super) fn value(&self) -> &str {
        &self.buffer.text
    }

    pub(super) fn set_value(&mut self, text: String, cx: &mut Context<Self>) {
        self.buffer = Buffer {
            text,
            ..Default::default()
        };
        self.marked = None;
        self.undo.clear();
        self.redo.clear();
        self.scroll.set_offset(Point::default());
        self.layout.take();
        self.reveal = false;
        self.dragging = false;
        cx.notify();
    }

    fn move_to(&mut self, index: usize, extend: bool, cx: &mut Context<Self>) {
        self.buffer.cursor = index;
        if !extend {
            self.buffer.anchor = index;
        }
        self.reveal = true;
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.reveal = true;
        cx.emit(TextInputEvent::Changed(self.buffer.text.clone()));
        cx.notify();
    }

    fn replace(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        if self.marked.take().is_none() {
            if self.undo.len() >= 128 {
                self.undo.remove(0);
            }
            self.undo.push(self.buffer.clone());
        }
        self.redo.clear();
        self.buffer.cursor = range.start + text.len();
        self.buffer.anchor = self.buffer.cursor;
        self.buffer.text.replace_range(range, text);
        self.changed(cx);
    }

    fn pointer(&mut self, pos: Point<Pixels>, extend: bool, clicks: usize, cx: &mut Context<Self>) {
        let Some(layout) = self.layout.borrow().clone() else {
            return;
        };
        let at = self.buffer.hit(&layout, pos);
        self.dragging = clicks == 1;
        if clicks >= 3 {
            self.buffer.anchor = 0;
            self.move_to(self.buffer.text.len(), true, cx);
        } else if clicks == 2 {
            if let Some((i, word)) = self
                .buffer
                .text
                .split_word_bound_indices()
                .find(|(i, w)| at < i + w.len())
            {
                self.buffer.anchor = i;
                self.move_to(i + word.len(), true, cx);
            }
        } else {
            self.move_to(at, extend, cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let shift = k.modifiers.shift;
        let command = k.modifiers.control || k.modifiers.platform;
        let range = self.buffer.selection();
        if self.marked.is_some() {
            return;
        }
        match (command, k.key.as_str()) {
            (true, "a") => {
                self.buffer.anchor = 0;
                self.move_to(self.buffer.text.len(), true, cx);
            }
            (true, "c" | "x") => {
                if !range.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.buffer.text[range.clone()].to_owned(),
                    ));
                    if k.key == "x" {
                        self.replace(range, "", cx);
                    }
                }
            }
            (true, "v") => {
                if let Some(text) = cx.read_from_clipboard().and_then(|clip| clip.text()) {
                    self.replace(range, &text.replace("\r\n", "\n").replace('\r', "\n"), cx);
                }
            }
            (true, "z" | "y") => {
                let (source, dest) = if shift || k.key == "y" {
                    (&mut self.redo, &mut self.undo)
                } else {
                    (&mut self.undo, &mut self.redo)
                };
                if let Some(value) = source.pop() {
                    dest.push(std::mem::replace(&mut self.buffer, value));
                    self.changed(cx);
                }
            }
            (false, "enter") => self.replace(range, "\n", cx),
            (_, "backspace" | "delete") => {
                let mut r = range;
                if r.is_empty() {
                    if k.key == "backspace" {
                        r.start = self.buffer.previous(command);
                    } else {
                        r.end = self.buffer.next(command);
                    }
                }
                if !r.is_empty() {
                    self.replace(r, "", cx);
                }
            }
            (_, "left" | "right") => {
                let next = match (k.key.as_str(), !shift && !range.is_empty()) {
                    ("left", true) => range.start,
                    ("left", false) => self.buffer.previous(command),
                    (_, true) => range.end,
                    (_, false) => self.buffer.next(command),
                };
                self.move_to(next, shift, cx);
            }
            (true, "home") => self.move_to(0, shift, cx),
            (true, "end") => self.move_to(self.buffer.text.len(), shift, cx),
            (false, "up" | "down" | "home" | "end") => {
                let Some(layout) = self.layout.borrow().clone() else {
                    return;
                };
                let Some(mut pos) = layout.position_for_index(self.buffer.cursor) else {
                    return;
                };
                let h = layout.line_height();
                pos.y += h * 0.5;
                match k.key.as_str() {
                    "up" => pos.y -= h,
                    "down" => pos.y += h,
                    "home" => pos.x = layout.bounds().left() - px(1.),
                    _ => pos.x = layout.bounds().right() + px(1.),
                }
                self.move_to(self.buffer.hit(&layout, pos), shift, cx);
            }
            // Printable characters and IME composition go through EntityInputHandler.
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for CueInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(t) = self.theme else {
            return div();
        };
        let focused = self.focus.is_focused(window);
        let empty = self.buffer.text.is_empty();
        let mut selection = self.buffer.selection();
        if let Some(mark) = self.marked.clone() {
            selection = mark;
        }
        let text = if empty {
            self.placeholder.to_owned()
        } else {
            self.buffer.text.replace('\r', " ")
        };
        let styled =
            StyledText::new(text).with_highlights((focused && !selection.is_empty()).then_some((
                selection,
                HighlightStyle {
                    background_color: Some(Hsla::from(t.accent).opacity(0.28)),
                    ..Default::default()
                },
            )));
        let layout = styled.layout().clone();
        let saved = self.layout.clone();
        let cursor = self.buffer.cursor;
        let focus = self.focus.clone();
        let input = cx.entity();
        let scroll = self.scroll.clone();
        let reveal = std::mem::take(&mut self.reveal);
        let caret = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                *saved.borrow_mut() = Some(layout.clone());
                w.handle_input(&focus, ElementInputHandler::new(bounds, input), cx);
                if !focused {
                    return;
                }
                let Some(pos) = layout.position_for_index(cursor) else {
                    return;
                };
                let h = layout.line_height();
                if reveal && bounds.size.height >= h {
                    let delta = pos.y.clamp(bounds.top(), bounds.bottom() - h) - pos.y;
                    if delta.abs() > px(0.5) {
                        scroll.set_offset(scroll.offset() + point(px(0.), delta));
                        w.request_animation_frame();
                    }
                }
                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                    w.paint_quad(fill(
                        Bounds::new(pos + point(px(0.), px(2.)), size(px(1.5), h - px(4.))),
                        t.accent,
                    ));
                });
            },
        )
        .absolute()
        .inset_0();
        div()
            .relative()
            .w_full()
            .h(px(56.))
            .rounded(px(5.))
            .bg(t.bg_input)
            .border_1()
            .border_color(if focused { t.accent } else { t.border_control })
            .px(px(9.))
            .py(px(6.))
            .cursor_text()
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(
                        div()
                            .id("cue-input-body")
                            .track_focus(&self.focus)
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|s, ev: &MouseDownEvent, w, cx| {
                                    w.focus(&s.focus, cx);
                                    s.pointer(ev.position, ev.modifiers.shift, ev.click_count, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .on_mouse_move(cx.listener(|s, ev: &MouseMoveEvent, _, cx| {
                                if s.dragging && ev.pressed_button == Some(MouseButton::Left) {
                                    s.pointer(ev.position, true, 1, cx);
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|s, _, _, _| s.dragging = false),
                            )
                            .on_key_down(cx.listener(Self::key))
                            .child(
                                div()
                                    .w_full()
                                    .pr(px(2.))
                                    .whitespace_normal()
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .text_color(if empty { t.text_muted } else { t.text_primary })
                                    .child(styled),
                            ),
                    )
                    .child(caret),
            )
            .child(fluent_v_scrollbar(t, &self.scroll))
    }
}

#[cfg(test)]
mod tests {
    use super::{CueInput, FluentTheme};
    use gpui::TestAppContext;
    #[gpui::test]
    fn visual_wrapping_preserves_text_and_explicit_breaks(cx: &mut TestAppContext) {
        let original = "An unusually long subtitle with many words. ".repeat(50);
        let (input, vcx) = cx.add_window_view(|w, cx| {
            let mut field = CueInput::new(original.clone(), "Text", cx);
            field.set_theme(FluentTheme::dark(), cx);
            w.focus(&field.focus, cx);
            field
        });
        vcx.refresh().unwrap();
        input.read_with(vcx, |i, _| {
            let layout = i.layout.borrow();
            let layout = layout.as_ref().unwrap();
            assert!(layout.wrapped_text().contains('\n'));
            assert_eq!(i.value(), original);
        });
        vcx.simulate_keystrokes("ctrl-a h i enter t h e r e");
        assert_eq!(
            input.read_with(vcx, |i, _| i.value().to_owned()),
            "hi\nthere"
        );
        vcx.simulate_keystrokes("ctrl-backspace");
        assert_eq!(input.read_with(vcx, |i, _| i.value().to_owned()), "hi\n");
        vcx.simulate_keystrokes("ctrl-z");
        assert_eq!(
            input.read_with(vcx, |i, _| i.value().to_owned()),
            "hi\nthere"
        );
    }
}
