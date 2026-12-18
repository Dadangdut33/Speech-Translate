use crate::fluent::FluentTheme;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::ThemeMode;

#[derive(Debug, Clone)]
pub enum TextInputEvent {
    Changed(String),
    Submit(String),
}

/// Production-grade GPUI `Entity` text input supporting:
/// - Full cursor positioning (`Left`, `Right`, `Home`, `End`, `Ctrl+Left/Right` word jump)
/// - Visual text selection (`Ctrl+A`, `Shift+Arrows`, `Shift+Home/End`, double-click select all)
/// - Clipboard (`Ctrl+C`, `Ctrl+X`, `Ctrl+V` replacing selection at cursor)
/// - `Backspace` / `Delete` deleting active selection or single char
/// - Password masking for API keys
pub struct FluentTextInput {
    value: String,
    placeholder: SharedString,
    masked: bool,
    theme_mode: ThemeMode,
    focus_handle: FocusHandle,
    cursor: usize,
    selection_anchor: Option<usize>,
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
            theme_mode: ThemeMode::Dark,
            focus_handle: cx.focus_handle(),
            cursor: len,
            selection_anchor: None,
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        self.cursor = self.value.chars().count();
        self.selection_anchor = None;
        cx.notify();
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
    }

    fn char_len(&self) -> usize {
        self.value.chars().count()
    }

    fn byte_index_at(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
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

    fn delete_selection(&mut self) -> bool {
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
        self.delete_selection();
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
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
        let shift = ev.keystroke.modifiers.shift;

        if ctrl {
            match key {
                "a" => {
                    self.selection_anchor = Some(0);
                    self.cursor = self.char_len();
                    cx.notify();
                    return;
                }
                "c" => {
                    let txt = self.selected_text().unwrap_or_else(|| self.value.clone());
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    return;
                }
                "x" => {
                    let txt = self.selected_text().unwrap_or_else(|| self.value.clone());
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    if !self.delete_selection() && !self.value.is_empty() {
                        self.value.clear();
                        self.cursor = 0;
                    }
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                    return;
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(txt) = item.text() {
                            let clean = txt.replace(['\r', '\n'], " ");
                            self.insert_str(&clean);
                            cx.emit(TextInputEvent::Changed(self.value.clone()));
                            cx.notify();
                        }
                    }
                    return;
                }
                "u" => {
                    self.value.clear();
                    self.cursor = 0;
                    self.selection_anchor = None;
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                    return;
                }
                "left" => {
                    let next = self.prev_word_boundary(self.cursor);
                    self.move_cursor(next, shift);
                    cx.notify();
                    return;
                }
                "right" => {
                    let next = self.next_word_boundary(self.cursor);
                    self.move_cursor(next, shift);
                    cx.notify();
                    return;
                }
                "backspace" => {
                    if !self.delete_selection() && self.cursor > 0 {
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
                _ => {}
            }
        }

        match key {
            "left" => {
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
                self.move_cursor(0, shift);
                cx.notify();
            }
            "end" => {
                let end = self.char_len();
                self.move_cursor(end, shift);
                cx.notify();
            }
            "backspace" => {
                if self.delete_selection() {
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                } else if self.cursor > 0 {
                    let ba = self.byte_index_at(self.cursor - 1);
                    let bb = self.byte_index_at(self.cursor);
                    self.value.replace_range(ba..bb, "");
                    self.cursor -= 1;
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            }
            "delete" => {
                if self.delete_selection() {
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                } else if self.cursor < self.char_len() {
                    let ba = self.byte_index_at(self.cursor);
                    let bb = self.byte_index_at(self.cursor + 1);
                    self.value.replace_range(ba..bb, "");
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            }
            "enter" => {
                cx.emit(TextInputEvent::Submit(self.value.clone()));
            }
            "space" => {
                self.insert_str(" ");
                cx.emit(TextInputEvent::Changed(self.value.clone()));
                cx.notify();
            }
            _ => {
                if let Some(ch) = &ev.keystroke.key_char {
                    if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                        self.insert_str(ch);
                        cx.emit(TextInputEvent::Changed(self.value.clone()));
                        cx.notify();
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
        let display_chars: Vec<char> = if self.masked {
            vec!['•'; self.char_len()]
        } else {
            self.value.chars().collect()
        };
        let cursor = self.cursor.min(display_chars.len());
        let sel = self.selection_range().map(|(a, b)| (a.min(display_chars.len()), b.min(display_chars.len())));

        let content_el = if is_empty {
            div()
                .flex()
                .items_center()
                .text_xs()
                .text_color(t.text_muted)
                .when(focused, |d| {
                    d.child(div().mr(px(1.0)).w(px(1.5)).h(px(13.0)).bg(t.accent))
                })
                .child(self.placeholder.clone())
        } else if let Some((a, b)) = sel {
            let pre: String = display_chars[..a].iter().collect();
            let mid: String = display_chars[a..b].iter().collect();
            let post: String = display_chars[b..].iter().collect();
            div()
                .flex()
                .items_center()
                .text_xs()
                .text_color(t.text_primary)
                .whitespace_nowrap()
                .child(pre)
                .child(
                    div()
                        .rounded(px(2.0))
                        .bg(rgba(0x22d3ee4d))
                        .text_color(t.text_primary)
                        .child(mid),
                )
                .child(post)
        } else {
            let pre: String = display_chars[..cursor].iter().collect();
            let post: String = display_chars[cursor..].iter().collect();
            div()
                .flex()
                .items_center()
                .text_xs()
                .text_color(t.text_primary)
                .whitespace_nowrap()
                .child(pre)
                .when(focused, |d| {
                    d.child(div().w(px(1.5)).h(px(13.0)).bg(t.accent))
                })
                .child(post)
        };

        div()
            .id(SharedString::from(format!("input-{:?}", self.focus_handle)))
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle, cx);
                    if ev.click_count >= 2 {
                        this.selection_anchor = Some(0);
                        this.cursor = this.char_len();
                    } else {
                        this.selection_anchor = None;
                        this.cursor = this.char_len();
                    }
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::handle_key_down))
            .w_full()
            .min_w(px(0.0))
            .min_h(px(28.0))
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(t.bg_input)
            .border_1()
            .border_color(if focused { t.accent } else { t.border_control })
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_text()
            .child(content_el)
    }
}
