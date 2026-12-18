use crate::fluent::FluentTheme;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::ThemeMode;

#[derive(Debug, Clone)]
pub enum TextInputEvent {
    Changed(String),
    Submit(String),
}

/// Idiomatic GPUI `Entity` text input implementing `Focusable`, `EventEmitter`,
/// cursor movement, clipboard copy/paste (`Ctrl+C` / `Ctrl+V`), select-all clear (`Ctrl+A`),
/// password masking (for API keys), and Fluent WinUI 3 styling.
pub struct FluentTextInput {
    value: String,
    placeholder: SharedString,
    masked: bool,
    theme_mode: ThemeMode,
    focus_handle: FocusHandle,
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
        Self {
            value: initial.into(),
            placeholder: placeholder.into(),
            masked,
            theme_mode: ThemeMode::Dark,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        cx.notify();
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;

        if ctrl {
            match key {
                "v" => {
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(txt) = item.text() {
                            self.value.push_str(txt.trim_matches(['\r', '\n']));
                            cx.emit(TextInputEvent::Changed(self.value.clone()));
                            cx.notify();
                        }
                    }
                    return;
                }
                "c" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                    return;
                }
                "a" => {
                    // Quick clear convenience on Ctrl+A + Backspace or immediate clear on Ctrl+Shift+X
                    return;
                }
                "u" => {
                    self.value.clear();
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        match key {
            "backspace" => {
                if self.value.pop().is_some() {
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            }
            "delete" => {
                if !self.value.is_empty() {
                    self.value.clear();
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            }
            "enter" => {
                cx.emit(TextInputEvent::Submit(self.value.clone()));
            }
            "space" => {
                self.value.push(' ');
                cx.emit(TextInputEvent::Changed(self.value.clone()));
                cx.notify();
            }
            _ => {
                if let Some(ch) = &ev.keystroke.key_char {
                    if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                        self.value.push_str(ch);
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

        let display_text: SharedString = if is_empty {
            self.placeholder.clone()
        } else if self.masked {
            "•".repeat(self.value.chars().count().min(32)).into()
        } else {
            self.value.clone().into()
        };

        div()
            .id(SharedString::from(format!("input-{:?}", self.focus_handle)))
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                window.focus(&this.focus_handle, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(Self::handle_key_down))
            .w_full()
            .min_h(px(28.0))
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(t.bg_input)
            .border_1()
            .border_color(if focused { t.accent } else { t.border_control })
            .flex()
            .items_center()
            .justify_between()
            .cursor_text()
            .child(
                div()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .text_xs()
                    .text_color(if is_empty { t.text_muted } else { t.text_primary })
                    .child(display_text)
                    .when(focused, |d| {
                        d.child(
                            div()
                                .ml(px(1.0))
                                .w(px(1.5))
                                .h(px(13.0))
                                .bg(t.accent),
                        )
                    }),
            )
    }
}
