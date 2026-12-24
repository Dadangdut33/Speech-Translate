mod custom_task_editor;
mod custom_tasks_manager;
mod hotkey_editor;
mod toolbar_item_editor;

pub use custom_task_editor::CustomTaskEditorWindow;
pub use custom_tasks_manager::CustomTasksManagerWindow;
pub use hotkey_editor::HotkeyTaskEditorWindow;
pub use toolbar_item_editor::ToolbarItemEditorWindow;

use crate::fluent::FluentTheme;
use gpui::*;

pub(super) const TASK_ICONS: &[(&str, &str)] = &[
    ("star", "star"),
    ("mic", "mic"),
    ("speaker", "speaker"),
    ("overlay", "overlay"),
    ("translate", "translate"),
    ("headphones", "headphones"),
    ("copy", "copy"),
    ("trash", "trash"),
    ("lock", "lock"),
    ("click-through", "click-through"),
    ("batch", "batch"),
    ("library", "library"),
    ("editor", "editor"),
    ("layout", "layout"),
    ("zap", "zap"),
    ("settings", "settings"),
];

pub(super) const SOUND_CUES: &[(&str, &str)] = &[
    ("start", "Start Capture"),
    ("stop", "Stop Capture"),
    ("done", "Default (Custom Task)"),
    ("alert", "Notification Alert"),
];

pub fn format_recorded_keystroke(ev: &KeyDownEvent) -> Option<String> {
    let key_raw = ev.keystroke.key.to_ascii_lowercase();
    if matches!(
        key_raw.as_str(),
        "control" | "alt" | "shift" | "super" | "meta" | "platform" | "escape"
    ) {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if ev.keystroke.modifiers.control {
        parts.push("ctrl".into());
    }
    if ev.keystroke.modifiers.shift {
        parts.push("shift".into());
    }
    if ev.keystroke.modifiers.alt {
        parts.push("alt".into());
    }
    if ev.keystroke.modifiers.platform {
        parts.push("super".into());
    }
    parts.push(match key_raw.as_str() {
        "return" => "enter".into(),
        "page-up" => "pageup".into(),
        "page-down" => "pagedown".into(),
        "+" => "equal".into(),
        _ => key_raw,
    });
    Some(parts.join("+"))
}


pub(super) fn editor_row(t: FluentTheme, label: &str, control: impl IntoElement) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .w(px(145.0))
                .flex_shrink_0()
                .text_xs()
                .text_color(t.text_secondary)
                .child(label.to_string()),
        )
        .child(div().flex_1().min_w(px(0.0)).child(control))
}
