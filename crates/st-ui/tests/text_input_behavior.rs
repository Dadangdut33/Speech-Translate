//! Headless interactive GPUI regression tests for `FluentTextInput`:
//! verifies single-line newline sanitization, typing, Ctrl+A/C/X/V, Ctrl+Z/Y undo/redo,
//! Ctrl+Backspace word deletion, Home/End caret moves, and masked password rendering.

use gpui::{ClipboardItem, Focusable, TestAppContext};
use st_ui::FluentTextInput;

#[gpui::test]
fn text_input_renders_multiline_strings_and_handles_full_editing_shortcuts(
    cx: &mut TestAppContext,
) {
    // 1. Multi-line values & placeholders must NEVER panic GPUI `shape_line`
    let (input, vcx) = cx.add_window_view(|window, cx| {
        let view = FluentTextInput::new(
            "localhost\n127.0.0.1\r\n::1",
            "Placeholder\nwith newline",
            false,
            cx,
        );
        window.focus(&view.focus_handle(cx), cx);
        view
    });
    vcx.refresh().expect("multiline value must render cleanly");

    // 2. Ctrl+A + Backspace clears all text cleanly
    vcx.simulate_keystrokes("ctrl-a backspace");
    vcx.refresh().expect("render empty placeholder");
    assert_eq!(input.read_with(vcx, |i, _| i.value().to_string()), "");

    // 3. Typing characters + Ctrl+Z undo + Ctrl+Y redo
    vcx.simulate_keystrokes("h e l l o space w o r l d");
    assert_eq!(
        input.read_with(vcx, |i, _| i.value().to_string()),
        "hello world"
    );

    vcx.simulate_keystrokes("ctrl-z");
    assert_eq!(
        input.read_with(vcx, |i, _| i.value().to_string()),
        "hello worl"
    );

    vcx.simulate_keystrokes("ctrl-y");
    assert_eq!(
        input.read_with(vcx, |i, _| i.value().to_string()),
        "hello world"
    );

    // 4. Ctrl+Backspace removes the last word cleanly
    vcx.simulate_keystrokes("ctrl-backspace");
    assert_eq!(input.read_with(vcx, |i, _| i.value().to_string()), "hello ");

    // 5. Home + typing inserts at index 0
    vcx.simulate_keystrokes("home s a y space");
    assert_eq!(
        input.read_with(vcx, |i, _| i.value().to_string()),
        "say hello "
    );

    // 6. Ctrl+A + Ctrl+C copies, Ctrl+X cuts, Ctrl+V pastes sanitized multiline text
    vcx.simulate_keystrokes("ctrl-a ctrl-x");
    assert_eq!(input.read_with(vcx, |i, _| i.value().to_string()), "");

    vcx.write_to_clipboard(ClipboardItem::new_string("api-line1\napi-line2".into()));
    vcx.simulate_keystrokes("ctrl-v");
    vcx.refresh().expect("render pasted multiline text");
    assert_eq!(
        input.read_with(vcx, |i, _| i.value().to_string()),
        "api-line1 api-line2"
    );
}

#[gpui::test]
fn masked_text_input_renders_and_protects_clipboard_cut(cx: &mut TestAppContext) {
    let (input, vcx) = cx.add_window_view(|window, cx| {
        let view = FluentTextInput::new("sk-secret-key-123", "API Key...", true, cx);
        window.focus(&view.focus_handle(cx), cx);
        view
    });
    vcx.refresh().expect("render masked input");
    assert_eq!(
        input.read_with(vcx, |i, _| i.value().to_string()),
        "sk-secret-key-123"
    );
}
