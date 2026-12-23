use crate::fluent::FluentTheme;
use gpui::*;
use st_core::ThemeMode;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub enum TextInputEvent {
    Changed(String),
    Submit(String),
}

struct PaintLayout {
    bounds: Bounds<Pixels>,
    shaped: ShapedLine,
    scroll_x: f32,
}

struct MultiLineLayout {
    bounds: Bounds<Pixels>,
    lines: Vec<(usize, usize, ShapedLine)>, // (start_char, len_chars, shaped)
    line_h: f32,
    scroll_y: f32,
}

/// Production-grade GPUI `Entity` text input using `window.text_system().shape_line(...)`:
/// - Supports both single-line inputs and true multiline textareas (zero newlines passed to `shape_line`)
/// - Pixel-exact caret rendering, click/drag selection across lines, double-click word, triple-click all
/// - Optional `read_only` mode for selectable/copyable output boxes (e.g. translation test result)
/// - Full Undo/Redo (`Ctrl+Z`, `Ctrl+Y`, `Ctrl+Shift+Z`) & clipboard (`Ctrl+A/C/X/V`)
pub struct FluentTextInput {
    value: String,
    placeholder: SharedString,
    masked: bool,
    multiline: bool,
    read_only: bool,
    min_height_px: f32,
    theme_mode: ThemeMode,
    focus_handle: FocusHandle,
    /// Character index (0..=self.char_len())
    cursor: usize,
    /// Optional selection anchor (character index)
    selection_anchor: Option<usize>,
    is_selecting: bool,
    scroll_x: f32,
    scroll_y: f32,
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,
    last_layout: Rc<RefCell<Option<PaintLayout>>>,
    last_ml_layout: Rc<RefCell<Option<MultiLineLayout>>>,
}

impl EventEmitter<TextInputEvent> for FluentTextInput {}

impl Focusable for FluentTextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl FluentTextInput {
    pub fn new(
        initial: impl Into<String>,
        placeholder: impl Into<SharedString>,
        masked: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = initial.into();
        let len = value.chars().count();
        Self {
            value,
            placeholder: placeholder.into(),
            masked,
            multiline: false,
            read_only: false,
            min_height_px: 30.0,
            theme_mode: ThemeMode::Dark,
            focus_handle: cx.focus_handle(),
            cursor: len,
            selection_anchor: None,
            is_selecting: false,
            scroll_x: 0.0,
            scroll_y: 0.0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_layout: Rc::new(RefCell::new(None)),
            last_ml_layout: Rc::new(RefCell::new(None)),
        }
    }

    pub fn new_multiline(
        initial: impl Into<String>,
        placeholder: impl Into<SharedString>,
        height_px: f32,
        read_only: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut inp = Self::new(initial, placeholder, false, cx);
        inp.multiline = true;
        inp.read_only = read_only;
        inp.min_height_px = height_px.max(56.0);
        inp.cursor = 0;
        inp
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        self.cursor = self.value.chars().count();
        self.selection_anchor = None;
        self.scroll_x = 0.0;
        self.undo_stack.clear();
        self.redo_stack.clear();
        cx.notify();
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection_anchor = Some(0);
        self.cursor = self.char_len();
        cx.notify();
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
    }

    fn char_len(&self) -> usize {
        self.value.chars().count()
    }

    fn push_undo(&mut self) {
        if self.undo_stack.last().map(|(s, _)| s.as_str()) != Some(self.value.as_str()) {
            self.undo_stack.push((self.value.clone(), self.cursor));
            if self.undo_stack.len() > 100 {
                self.undo_stack.remove(0);
            }
        }
        self.redo_stack.clear();
    }

    fn byte_index_at(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    pub(crate) fn sanitize_for_single_line(text: &str) -> String {
        text.chars()
            .map(|c| match c {
                '\n' => '↵',
                '\r' => ' ',
                _ => c,
            })
            .collect()
    }

    fn display_string(&self) -> String {
        if self.masked {
            "•".repeat(self.char_len())
        } else {
            Self::sanitize_for_single_line(&self.value)
        }
    }

    fn display_byte_index_at(&self, display: &str, char_idx: usize) -> usize {
        display
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(display.len())
    }

    fn display_char_index_for_byte(&self, display: &str, byte_idx: usize) -> usize {
        let clamped = byte_idx.min(display.len());
        display[..clamped].chars().count()
    }

    fn char_index_for_mouse_x(&self, mouse_x: Pixels) -> usize {
        let borrow = self.last_layout.borrow();
        let Some(layout) = borrow.as_ref() else {
            return self.char_len();
        };
        let rel_x = mouse_x - layout.bounds.origin.x + px(layout.scroll_x);
        let byte_idx = layout.shaped.closest_index_for_x(rel_x.max(px(0.0)));
        let disp = self.display_string();
        self.display_char_index_for_byte(&disp, byte_idx)
    }

    fn char_index_for_mouse_pos_ml(&self, pos: Point<Pixels>) -> usize {
        let borrow = self.last_ml_layout.borrow();
        let Some(layout) = borrow.as_ref() else {
            return self.char_len();
        };
        if layout.lines.is_empty() {
            return 0;
        }
        let rel_y = (f32::from(pos.y - layout.bounds.origin.y) + layout.scroll_y).max(0.0);
        let line_idx = ((rel_y / layout.line_h) as usize).min(layout.lines.len() - 1);
        let (start_char, line_len, ref shaped) = layout.lines[line_idx];
        let rel_x = (pos.x - layout.bounds.origin.x).max(px(0.0));
        let byte_idx = shaped.closest_index_for_x(rel_x);
        let line_str = self
            .value
            .chars()
            .skip(start_char)
            .take(line_len)
            .collect::<String>();
        let clean = Self::sanitize_for_single_line(&line_str);
        let local_char = self
            .display_char_index_for_byte(&clean, byte_idx)
            .min(line_len);
        (start_char + local_char).min(self.char_len())
    }

    fn line_bounds_for_char(&self, idx: usize) -> (usize, usize) {
        let chars: Vec<char> = self.value.chars().collect();
        let cur = idx.min(chars.len());
        let mut s = cur;
        while s > 0 && chars[s - 1] != '\n' {
            s -= 1;
        }
        let mut e = cur;
        while e < chars.len() && chars[e] != '\n' {
            e += 1;
        }
        (s, e)
    }

    fn move_vertical_ml(&mut self, delta: i32, extend: bool) {
        let chars: Vec<char> = self.value.chars().collect();
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        let mut start = 0usize;
        for (i, ch) in chars.iter().enumerate() {
            if *ch == '\n' {
                ranges.push((start, i));
                start = i + 1;
            }
        }
        ranges.push((start, chars.len()));
        let cur_line = ranges
            .iter()
            .position(|(s, e)| self.cursor >= *s && self.cursor <= *e)
            .unwrap_or(0);
        let col = self.cursor.saturating_sub(ranges[cur_line].0);
        let next_line =
            (cur_line as i32 + delta).clamp(0, ranges.len().saturating_sub(1) as i32) as usize;
        let (ns, ne) = ranges[next_line];
        let target = (ns + col).min(ne);
        self.move_cursor(target, extend);
    }

    fn selection_range(&self) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor?;
        if anchor == self.cursor {
            None
        } else if anchor < self.cursor {
            Some((anchor, self.cursor))
        } else {
            Some((self.cursor, anchor))
        }
    }

    fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection_range()?;
        let ba = self.byte_index_at(a);
        let bb = self.byte_index_at(b);
        Some(self.value[ba..bb].to_string())
    }

    fn delete_selection_no_undo(&mut self) -> bool {
        if let Some((a, b)) = self.selection_range() {
            let ba = self.byte_index_at(a);
            let bb = self.byte_index_at(b);
            self.value.replace_range(ba..bb, "");
            self.cursor = a;
            self.selection_anchor = None;
            true
        } else {
            false
        }
    }

    fn insert_str(&mut self, text: &str) {
        self.push_undo();
        self.delete_selection_no_undo();
        let bi = self.byte_index_at(self.cursor);
        self.value.insert_str(bi, text);
        self.cursor += text.chars().count();
    }

    fn prev_word_boundary(&self, from: usize) -> usize {
        let chars: Vec<char> = self.value.chars().collect();
        let mut i = from.min(chars.len());
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    }

    fn next_word_boundary(&self, from: usize) -> usize {
        let chars: Vec<char> = self.value.chars().collect();
        let mut i = from.min(chars.len());
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        i
    }

    fn select_word_at(&mut self, idx: usize) {
        let chars: Vec<char> = self.value.chars().collect();
        if chars.is_empty() {
            return;
        }
        let pos = idx.min(chars.len().saturating_sub(1));
        let is_ws = chars[pos].is_whitespace();
        let mut start = pos;
        while start > 0 && chars[start - 1].is_whitespace() == is_ws {
            start -= 1;
        }
        let mut end = pos + 1;
        while end < chars.len() && chars[end].is_whitespace() == is_ws {
            end += 1;
        }
        self.selection_anchor = Some(start);
        self.cursor = end;
    }

    fn move_cursor(&mut self, next: usize, extend_selection: bool) {
        let clamped = next.min(self.char_len());
        if extend_selection {
            if self.selection_anchor.is_none() {
                self.selection_anchor = Some(self.cursor);
            }
        } else {
            self.selection_anchor = None;
        }
        self.cursor = clamped;
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key_lower = ev.keystroke.key.to_ascii_lowercase();
        let key = key_lower.as_str();
        let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
        let alt = ev.keystroke.modifiers.alt;
        let shift = ev.keystroke.modifiers.shift;

        if ctrl && !alt {
            match key {
                "a" => {
                    cx.stop_propagation();
                    self.selection_anchor = Some(0);
                    self.cursor = self.char_len();
                    cx.notify();
                    return;
                }
                "c" => {
                    cx.stop_propagation();
                    if let Some(txt) = self.selected_text() {
                        cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    } else if !self.value.is_empty() && !self.masked {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                    }
                    return;
                }
                "x" => {
                    cx.stop_propagation();
                    if self.read_only {
                        return;
                    }
                    let cut_txt = self
                        .selected_text()
                        .or_else(|| (!self.value.is_empty()).then(|| self.value.clone()));
                    if let Some(txt) = cut_txt {
                        if !self.masked {
                            cx.write_to_clipboard(ClipboardItem::new_string(txt));
                        }
                        self.push_undo();
                        if !self.delete_selection_no_undo() {
                            self.value.clear();
                            self.cursor = 0;
                        }
                        cx.emit(TextInputEvent::Changed(self.value.clone()));
                        cx.notify();
                    }
                    return;
                }
                "v" => {
                    cx.stop_propagation();
                    if self.read_only {
                        return;
                    }
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(txt) = item.text() {
                            let clean = if self.multiline {
                                txt.replace("\r\n", "\n").replace('\r', "\n")
                            } else {
                                txt.replace(['\r', '\n'], " ")
                            };
                            self.insert_str(&clean);
                            cx.emit(TextInputEvent::Changed(self.value.clone()));
                            cx.notify();
                        }
                    }
                    return;
                }
                "z" if !shift => {
                    cx.stop_propagation();
                    if self.read_only {
                        return;
                    }
                    if let Some((prev_val, prev_cur)) = self.undo_stack.pop() {
                        self.redo_stack.push((self.value.clone(), self.cursor));
                        self.value = prev_val;
                        self.cursor = prev_cur.min(self.char_len());
                        self.selection_anchor = None;
                        cx.emit(TextInputEvent::Changed(self.value.clone()));
                        cx.notify();
                    }
                    return;
                }
                "y" | "z" => {
                    cx.stop_propagation();
                    if self.read_only {
                        return;
                    }
                    if let Some((next_val, next_cur)) = self.redo_stack.pop() {
                        self.undo_stack.push((self.value.clone(), self.cursor));
                        self.value = next_val;
                        self.cursor = next_cur.min(self.char_len());
                        self.selection_anchor = None;
                        cx.emit(TextInputEvent::Changed(self.value.clone()));
                        cx.notify();
                    }
                    return;
                }
                "u" => {
                    cx.stop_propagation();
                    if !self.value.is_empty() {
                        self.push_undo();
                        self.value.clear();
                        self.cursor = 0;
                        self.selection_anchor = None;
                        cx.emit(TextInputEvent::Changed(self.value.clone()));
                        cx.notify();
                    }
                    return;
                }
                "left" => {
                    cx.stop_propagation();
                    let next = self.prev_word_boundary(self.cursor);
                    self.move_cursor(next, shift);
                    cx.notify();
                    return;
                }
                "right" => {
                    cx.stop_propagation();
                    let next = self.next_word_boundary(self.cursor);
                    self.move_cursor(next, shift);
                    cx.notify();
                    return;
                }
                "backspace" => {
                    cx.stop_propagation();
                    self.push_undo();
                    if !self.delete_selection_no_undo() && self.cursor > 0 {
                        let prev = self.prev_word_boundary(self.cursor);
                        let ba = self.byte_index_at(prev);
                        let bb = self.byte_index_at(self.cursor);
                        self.value.replace_range(ba..bb, "");
                        self.cursor = prev;
                    }
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                    return;
                }
                "delete" => {
                    cx.stop_propagation();
                    self.push_undo();
                    if !self.delete_selection_no_undo() && self.cursor < self.char_len() {
                        let next = self.next_word_boundary(self.cursor);
                        let ba = self.byte_index_at(self.cursor);
                        let bb = self.byte_index_at(next);
                        self.value.replace_range(ba..bb, "");
                    }
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                    return;
                }
                _ => return,
            }
        }

        match key {
            "left" => {
                cx.stop_propagation();
                if !shift {
                    if let Some((a, _)) = self.selection_range() {
                        self.cursor = a;
                        self.selection_anchor = None;
                        cx.notify();
                        return;
                    }
                }
                self.move_cursor(self.cursor.saturating_sub(1), shift);
                cx.notify();
            }
            "right" => {
                cx.stop_propagation();
                if !shift {
                    if let Some((_, b)) = self.selection_range() {
                        self.cursor = b;
                        self.selection_anchor = None;
                        cx.notify();
                        return;
                    }
                }
                self.move_cursor(self.cursor + 1, shift);
                cx.notify();
            }
            "home" => {
                cx.stop_propagation();
                let target = if self.multiline {
                    self.line_bounds_for_char(self.cursor).0
                } else {
                    0
                };
                self.move_cursor(target, shift);
                cx.notify();
            }
            "end" => {
                cx.stop_propagation();
                let target = if self.multiline {
                    self.line_bounds_for_char(self.cursor).1
                } else {
                    self.char_len()
                };
                self.move_cursor(target, shift);
                cx.notify();
            }
            "up" if self.multiline => {
                cx.stop_propagation();
                self.move_vertical_ml(-1, shift);
                cx.notify();
            }
            "down" if self.multiline => {
                cx.stop_propagation();
                self.move_vertical_ml(1, shift);
                cx.notify();
            }
            "backspace" => {
                cx.stop_propagation();
                if self.read_only {
                    return;
                }
                if self.selection_range().is_some() {
                    self.push_undo();
                    self.delete_selection_no_undo();
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                } else if self.cursor > 0 {
                    self.push_undo();
                    let ba = self.byte_index_at(self.cursor - 1);
                    let bb = self.byte_index_at(self.cursor);
                    self.value.replace_range(ba..bb, "");
                    self.cursor -= 1;
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            }
            "delete" => {
                cx.stop_propagation();
                if self.read_only {
                    return;
                }
                if self.selection_range().is_some() {
                    self.push_undo();
                    self.delete_selection_no_undo();
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                } else if self.cursor < self.char_len() {
                    self.push_undo();
                    let ba = self.byte_index_at(self.cursor);
                    let bb = self.byte_index_at(self.cursor + 1);
                    self.value.replace_range(ba..bb, "");
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            }
            "enter" => {
                cx.stop_propagation();
                if self.multiline && !self.read_only {
                    self.insert_str("\n");
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                } else {
                    cx.emit(TextInputEvent::Submit(self.value.clone()));
                }
            }
            "space" => {
                cx.stop_propagation();
                if self.read_only {
                    return;
                }
                self.insert_str(" ");
                cx.emit(TextInputEvent::Changed(self.value.clone()));
                cx.notify();
            }
            "escape" | "tab" => {
                // Allow parent modal/dropdown/focus navigation to handle Escape and Tab
            }
            _ => {
                if !ctrl && !alt && !self.read_only {
                    if let Some(ch) = &ev.keystroke.key_char {
                        if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                            cx.stop_propagation();
                            self.insert_str(ch);
                            cx.emit(TextInputEvent::Changed(self.value.clone()));
                            cx.notify();
                        }
                    }
                }
            }
        }
    }
}

impl Render for FluentTextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = FluentTheme::from_mode(self.theme_mode);
        let focused = self.focus_handle.is_focused(window);
        let is_empty = self.value.is_empty();
        let display_text = self.display_string();
        let placeholder_text = self.placeholder.clone();
        let cursor_char = self.cursor.min(self.char_len());
        let sel_chars = self.selection_range();
        let cursor_byte = self.display_byte_index_at(&display_text, cursor_char);
        let sel_bytes = sel_chars.map(|(a, b)| {
            (
                self.display_byte_index_at(&display_text, a),
                self.display_byte_index_at(&display_text, b),
            )
        });
        let layout_store = self.last_layout.clone();
        let mut scroll_x = self.scroll_x;
        let text_col = if is_empty {
            t.text_muted
        } else {
            t.text_primary
        };
        let accent = t.accent;
        let font = window.text_style().font();

        if self.multiline {
            let line_h_f = 18.0_f32;
            let raw_lines: Vec<String> = if is_empty {
                placeholder_text
                    .split('\n')
                    .map(|l| FluentTextInput::sanitize_for_single_line(l))
                    .collect()
            } else {
                self.value
                    .split('\n')
                    .map(|l| FluentTextInput::sanitize_for_single_line(l))
                    .collect()
            };
            let mut offsets: Vec<(usize, usize)> = Vec::with_capacity(raw_lines.len());
            let mut acc = 0usize;
            for line in &raw_lines {
                let len = line.chars().count();
                offsets.push((acc, len));
                acc += len + 1;
            }
            let ml_store = self.last_ml_layout.clone();
            let mut cur_scroll_y = self.scroll_y;
            let caret_char = cursor_char;
            let ml_canvas = canvas(
                move |bounds, window, _cx| {
                    let mut shaped_lines = Vec::with_capacity(raw_lines.len());
                    let mut caret_line_idx = 0usize;
                    for (i, (line_str, (sc, len))) in
                        raw_lines.iter().zip(offsets.iter()).enumerate()
                    {
                        if !is_empty && caret_char >= *sc && caret_char <= sc + len {
                            caret_line_idx = i;
                        }
                        let run = TextRun {
                            len: line_str.len(),
                            font: font.clone(),
                            color: text_col.into(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let shaped = window.text_system().shape_line(
                            line_str.clone().into(),
                            px(12.0),
                            &[run],
                            None,
                        );
                        shaped_lines.push((*sc, *len, shaped));
                    }
                    let vh = f32::from(bounds.size.height).max(line_h_f);
                    let content_h = shaped_lines.len() as f32 * line_h_f;
                    let max_sy = (content_h - vh).max(0.0);
                    let caret_y = caret_line_idx as f32 * line_h_f;
                    if !is_empty {
                        if caret_y - cur_scroll_y > vh - line_h_f {
                            cur_scroll_y = (caret_y - vh + line_h_f).clamp(0.0, max_sy);
                        } else if caret_y - cur_scroll_y < 0.0 {
                            cur_scroll_y = caret_y.clamp(0.0, max_sy);
                        }
                    } else {
                        cur_scroll_y = 0.0;
                    }
                    cur_scroll_y = cur_scroll_y.clamp(0.0, max_sy);
                    (bounds, shaped_lines, cur_scroll_y)
                },
                move |bounds, (b, shaped_lines, sy), window, cx| {
                    let line_h = px(line_h_f);
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        for (i, (sc, len, shaped)) in shaped_lines.iter().enumerate() {
                            let y = b.origin.y + px(i as f32 * line_h_f - sy);
                            if f32::from(y + line_h) < f32::from(b.origin.y)
                                || f32::from(y) > f32::from(b.origin.y + b.size.height)
                            {
                                continue;
                            }
                            if !is_empty {
                                if let Some((sa, sb)) = sel_chars {
                                    let ls = *sc;
                                    let le = sc + len;
                                    if sb > ls && sa < le {
                                        let ca = sa.max(ls) - ls;
                                        let cb = sb.min(le) - ls;
                                        let line_text = shaped.text.as_ref();
                                        let ba = line_text
                                            .char_indices()
                                            .nth(ca)
                                            .map(|(bi, _)| bi)
                                            .unwrap_or(line_text.len());
                                        let bb = line_text
                                            .char_indices()
                                            .nth(cb)
                                            .map(|(bi, _)| bi)
                                            .unwrap_or(line_text.len());
                                        let x1 = f32::from(shaped.x_for_index(ba));
                                        let x2 = f32::from(shaped.x_for_index(bb));
                                        window.paint_quad(fill(
                                            Bounds::new(
                                                point(b.origin.x + px(x1), y + px(1.0)),
                                                size(px((x2 - x1).max(3.0)), px(16.0)),
                                            ),
                                            rgba(0x22d3ee4d),
                                        ));
                                    }
                                }
                            }
                            let _ = shaped.paint(
                                point(b.origin.x, y),
                                line_h,
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                            if focused
                                && (is_empty && i == 0
                                    || (!is_empty && caret_char >= *sc && caret_char <= sc + len))
                            {
                                let cx_px = if is_empty {
                                    0.0
                                } else {
                                    let local_c = caret_char - sc;
                                    let line_text = shaped.text.as_ref();
                                    let cb = line_text
                                        .char_indices()
                                        .nth(local_c)
                                        .map(|(bi, _)| bi)
                                        .unwrap_or(line_text.len());
                                    f32::from(shaped.x_for_index(cb))
                                };
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(b.origin.x + px(cx_px), y + px(2.0)),
                                        size(px(1.5), px(14.0)),
                                    ),
                                    accent,
                                ));
                            }
                        }
                    });
                    *ml_store.borrow_mut() = Some(MultiLineLayout {
                        bounds: b,
                        lines: shaped_lines,
                        line_h: line_h_f,
                        scroll_y: sy,
                    });
                },
            )
            .size_full();

            if let Some(prev) = self.last_ml_layout.borrow().as_ref() {
                self.scroll_y = prev.scroll_y;
            }

            return div()
                .id(SharedString::from(format!(
                    "input-ml-{:?}",
                    self.focus_handle
                )))
                .track_focus(&self.focus_handle)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        window.focus(&this.focus_handle, cx);
                        let idx = this.char_index_for_mouse_pos_ml(ev.position);
                        if ev.click_count >= 3 {
                            this.selection_anchor = Some(0);
                            this.cursor = this.char_len();
                            this.is_selecting = false;
                        } else if ev.click_count == 2 {
                            this.select_word_at(idx);
                            this.is_selecting = false;
                        } else {
                            this.move_cursor(idx, ev.modifiers.shift);
                            this.is_selecting = true;
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                    if this.is_selecting && ev.pressed_button == Some(MouseButton::Left) {
                        let idx = this.char_index_for_mouse_pos_ml(ev.position);
                        if this.selection_anchor.is_none() {
                            this.selection_anchor = Some(this.cursor);
                        }
                        if this.cursor != idx {
                            this.cursor = idx;
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseUpEvent, _window, _cx| {
                        this.is_selecting = false;
                    }),
                )
                .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                    let dy = match ev.delta {
                        ScrollDelta::Lines(l) => -l.y * 22.0,
                        ScrollDelta::Pixels(p) => -f32::from(p.y),
                    };
                    if dy.abs() > 0.1 {
                        let max_sy = this
                            .last_ml_layout
                            .borrow()
                            .as_ref()
                            .map(|l| {
                                (l.lines.len() as f32 * l.line_h - f32::from(l.bounds.size.height))
                                    .max(0.0)
                            })
                            .unwrap_or(0.0);
                        this.scroll_y = (this.scroll_y + dy).clamp(0.0, max_sy);
                        cx.notify();
                    }
                }))
                .on_key_down(cx.listener(Self::handle_key_down))
                .w_full()
                .min_w(px(0.0))
                .h(px(self.min_height_px))
                .px(px(10.0))
                .py(px(7.0))
                .rounded(px(5.0))
                .bg(t.bg_input)
                .border_1()
                .border_color(if focused { t.accent } else { t.border_control })
                .overflow_hidden()
                .cursor_text()
                .child(ml_canvas);
        }

        // Pixel-exact GPU text + selection + caret painter (single-line)
        let text_canvas = canvas(
            move |bounds, window, _cx| {
                let text_to_shape = if is_empty {
                    FluentTextInput::sanitize_for_single_line(placeholder_text.as_ref())
                } else {
                    FluentTextInput::sanitize_for_single_line(&display_text)
                };
                let safe_cursor_byte = cursor_byte.min(text_to_shape.len());
                let run = TextRun {
                    len: text_to_shape.len(),
                    font: font.clone(),
                    color: text_col.into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped =
                    window
                        .text_system()
                        .shape_line(text_to_shape.into(), px(12.0), &[run], None);
                let vw = f32::from(bounds.size.width).max(16.0);
                let caret_x = if is_empty {
                    0.0
                } else {
                    f32::from(shaped.x_for_index(safe_cursor_byte))
                };
                if caret_x - scroll_x > vw - 4.0 {
                    scroll_x = (caret_x - vw + 12.0).max(0.0);
                } else if caret_x - scroll_x < 0.0 {
                    scroll_x = (caret_x - 8.0).max(0.0);
                }
                if is_empty {
                    scroll_x = 0.0;
                }
                (bounds, shaped, scroll_x)
            },
            move |bounds, (b, shaped, sx), window, cx| {
                let line_h = px(18.0);
                let text_y = b.origin.y + (b.size.height - line_h) / 2.0;

                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    // Selection highlight behind text
                    if !is_empty {
                        if let Some((sb, eb)) = sel_bytes {
                            let x1 = f32::from(shaped.x_for_index(sb)) - sx;
                            let x2 = f32::from(shaped.x_for_index(eb)) - sx;
                            let left = b.origin.x + px(x1);
                            let width = px((x2 - x1).max(2.0));
                            window.paint_quad(fill(
                                Bounds::new(point(left, text_y + px(1.0)), size(width, px(16.0))),
                                rgba(0x22d3ee4d),
                            ));
                        }
                    }

                    // Crisp shaped text
                    let _ = shaped.paint(
                        point(b.origin.x - px(sx), text_y),
                        line_h,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );

                    // Pixel-exact caret when focused
                    if focused {
                        let cx_px = if is_empty {
                            0.0
                        } else {
                            f32::from(shaped.x_for_index(cursor_byte)) - sx
                        };
                        window.paint_quad(fill(
                            Bounds::new(
                                point(b.origin.x + px(cx_px), text_y + px(2.0)),
                                size(px(1.5), px(14.0)),
                            ),
                            accent,
                        ));
                    }
                });

                *layout_store.borrow_mut() = Some(PaintLayout {
                    bounds: b,
                    shaped,
                    scroll_x: sx,
                });
            },
        )
        .w_full()
        .h(px(20.0));

        // Persist updated scroll_x from previous frame so mouse hit-testing matches
        if let Some(prev) = self.last_layout.borrow().as_ref() {
            self.scroll_x = prev.scroll_x;
        }

        div()
            .id(SharedString::from(format!("input-{:?}", self.focus_handle)))
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle, cx);
                    let idx = this.char_index_for_mouse_x(ev.position.x);
                    if ev.click_count >= 3 {
                        this.selection_anchor = Some(0);
                        this.cursor = this.char_len();
                        this.is_selecting = false;
                    } else if ev.click_count == 2 {
                        this.select_word_at(idx);
                        this.is_selecting = false;
                    } else {
                        this.move_cursor(idx, ev.modifiers.shift);
                        this.is_selecting = true;
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                if this.is_selecting && ev.pressed_button == Some(MouseButton::Left) {
                    let idx = this.char_index_for_mouse_x(ev.position.x);
                    if this.selection_anchor.is_none() {
                        this.selection_anchor = Some(this.cursor);
                    }
                    if this.cursor != idx {
                        this.cursor = idx;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, _cx| {
                    this.is_selecting = false;
                }),
            )
            .on_key_down(cx.listener(Self::handle_key_down))
            .w_full()
            .min_w(px(0.0))
            .h(px(30.0))
            .px(px(10.0))
            .rounded(px(5.0))
            .bg(t.bg_input)
            .border_1()
            .border_color(if focused { t.accent } else { t.border_control })
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_text()
            .child(text_canvas)
    }
}

#[cfg(test)]
mod tests {
    use super::FluentTextInput;

    #[test]
    fn sanitize_single_line_strips_newlines_with_1_to_1_char_count() {
        let raw = "localhost\n127.0.0.1\r\n::1";
        let safe = FluentTextInput::sanitize_for_single_line(raw);
        assert!(!safe.contains('\n'));
        assert!(!safe.contains('\r'));
        assert_eq!(safe.chars().count(), raw.chars().count());
    }
}
