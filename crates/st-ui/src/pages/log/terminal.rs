//! The output pane uses a dark terminal palette even inside a light Fluent frame.
use super::*;

pub(super) fn palette(shell: FluentTheme) -> FluentTheme {
    FluentTheme {
        motion: shell.motion,
        scroll: shell.scroll,
        bg_canvas: rgb(0x101923),
        bg_input: rgb(0x090e15),
        bg_control_hover: rgb(0x203143),
        text_primary: rgb(0xe0eaf3),
        text_secondary: rgb(0xc9d9e9),
        text_muted: rgb(0x8ca4ba),
        success: rgb(0x60e3ae),
        warning: rgb(0xffca72),
        danger: rgb(0xff828d),
        ..FluentTheme::dark()
    }
}

pub(super) fn render(
    t: FluentTheme,
    surface: Surface,
    tab: Tab,
    scroll: &ScrollHandle,
    wrap: bool,
    lines: Vec<Line>,
    count: usize,
) -> Div {
    let mut rows = div()
        .id(surface.id("rows"))
        .track_scroll(scroll)
        .debug_selector(move || surface.id("rows").to_string())
        .size_full()
        .flex()
        .flex_col()
        .p(px(8.))
        .pr(px(18.))
        .pb(px(16.))
        .when(wrap, |d| d.overflow_y_scroll())
        .when(!wrap, |d| {
            d.overflow_scroll().whitespace_nowrap().items_start()
        })
        .font_family(if cfg!(windows) {
            "Consolas"
        } else if cfg!(target_os = "macos") {
            "Menlo"
        } else {
            "monospace"
        })
        .text_size(px(12.));
    if lines.is_empty() {
        rows = rows.child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(t.text_muted)
                .child(match tab {
                    Tab::Setup => "No model or runtime setup activity yet.",
                    Tab::App if count > 0 => "No entries match this level.",
                    Tab::App => "No app activity yet.",
                }),
        );
    }
    for (index, line) in lines.into_iter().enumerate() {
        rows = rows.child(
            div()
                .id((surface.id("line"), index))
                .debug_selector(move || surface.id(&format!("line-{index}")).to_string())
                .flex()
                .flex_shrink_0()
                .items_start()
                .gap(px(9.))
                .px(px(5.))
                .py(px(3.))
                .rounded(px(3.))
                .when(wrap, |d| d.w_full())
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg_control_hover))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(line.copy.clone()))
                })
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(t.text_muted)
                        .child(line.timestamp),
                )
                .child(div().flex_shrink_0().text_color(t.success).child(">"))
                .when(!line.label.is_empty(), |d| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .text_color(line.color)
                            .child(line.label),
                    )
                })
                .child(
                    div()
                        .when(wrap, |d| d.flex_1().min_w(px(0.)))
                        .text_color(if tab == Tab::Setup {
                            line.color
                        } else {
                            t.text_primary
                        })
                        .child(line.message),
                ),
        );
    }
    div()
        .relative()
        .flex_1()
        .min_h(px(0.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(t.bg_canvas, 0.),
            linear_color_stop(t.bg_input, 1.),
        ))
        .child(rows)
        .child(fluent_v_scrollbar(t, scroll))
        .when(!wrap, |d| d.child(fluent_h_scrollbar(t, scroll)))
}
