//! Bridge native input methods (UTF-16) and the editor's byte offsets.
use super::*;

fn byte_at(text: &str, utf16: usize) -> usize {
    let mut offset = 0;
    for (i, c) in text.char_indices() {
        offset += c.len_utf16();
        if offset > utf16 {
            return i;
        }
    }
    text.len()
}

fn bytes(text: &str, range: Range<usize>) -> Range<usize> {
    byte_at(text, range.start)..byte_at(text, range.end.max(range.start))
}

impl CueInput {
    fn to_native(&self, r: Range<usize>) -> Range<usize> {
        let units = |i| self.value()[..i].encode_utf16().count();
        units(r.start)..units(r.end)
    }

    fn replacement(&self, r: Option<Range<usize>>) -> Range<usize> {
        r.map(|r| bytes(self.value(), r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.buffer.selection())
    }
}

impl EntityInputHandler for CueInput {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = bytes(self.value(), r);
        *actual = Some(self.to_native(r.clone()));
        Some(self.value()[r].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.to_native(self.buffer.selection()),
            reversed: self.buffer.anchor > self.buffer.cursor,
        })
    }

    fn set_selected_text_range(&mut self, r: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        let r = bytes(self.value(), r);
        self.buffer.anchor = r.start;
        self.move_to(r.end, true, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.value().encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|r| self.to_native(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(self.replacement(r), text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.replacement(r);
        let start = range.start;
        self.replace(range, text, cx);
        self.marked = (!text.is_empty()).then_some(start..start + text.len());
        if let Some(selection) = selection {
            let selection = bytes(text, selection);
            self.buffer.anchor = start + selection.start;
            self.buffer.cursor = start + selection.end;
        }
    }

    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.borrow();
        let layout = layout.as_ref()?;
        let r = bytes(self.value(), r);
        let start = layout.position_for_index(r.start)?;
        let end = layout.position_for_index(r.end)?;
        Some(Bounds::new(
            start,
            size(
                (end.x - start.x).max(px(1.)),
                layout.line_height() + end.y - start.y,
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        pos: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.buffer.hit(self.layout.borrow().as_ref()?, pos);
        Some(self.value()[..at].encode_utf16().count())
    }
}

#[cfg(test)]
mod tests {
    use super::{Buffer, bytes};
    #[test]
    fn native_ime_ranges_and_deletion_do_not_split_graphemes() {
        let mut b = Buffer {
            text: "𠮷田e\u{301}\n".into(),
            ..Default::default()
        };
        assert_eq!(&b.text[bytes(&b.text, 0..2)], "𠮷");
        assert_eq!(&b.text[bytes(&b.text, 2..3)], "田");
        b.cursor = "𠮷田".len();
        let next = b.next(false);
        assert_eq!(&b.text[b.cursor..next], "e\u{301}");
        b.cursor = next;
        assert_eq!(b.previous(false), "𠮷田".len());
    }
}
