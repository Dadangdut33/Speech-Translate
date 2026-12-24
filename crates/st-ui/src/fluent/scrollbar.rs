use super::theme::FluentTheme;
use gpui::*;

#[derive(Clone)]
struct ActiveScrollDrag {
    handle: ScrollHandle,
    vertical: bool,
    grab_offset: f32,
}

thread_local! {
    static ACTIVE_SCROLL_DRAG: std::cell::RefCell<Option<ActiveScrollDrag>> =
        const { std::cell::RefCell::new(None) };
}

// Popup entrance animation can temporarily make the track smaller than the
// normal thumb minimum. Leave some travel even on these short tracks.
fn scroll_thumb(track: f32, fraction: f32, minimum: f32) -> f32 {
    let track = track.max(0.);
    (track * fraction).max(minimum.min(track * 0.8)).min(track)
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn scroll_thumb_fits_short_popup_tracks() {
    for minimum in [24., 28.] {
        for track in [0., 1., 20., 24., 28., 100.] {
            let thumb = scroll_thumb(track, 0.1, minimum);
            assert!((0.0..=track).contains(&thumb));
            if track > 0. {
                assert!(thumb < track);
            }
        }
        assert_eq!(scroll_thumb(100., 0.1, minimum), minimum);
    }
}

fn apply_v_scroll_at(h: &ScrollHandle, ev_y: f32, grab_offset: Option<f32>) {
    let max_y = f32::from(h.max_offset().y);
    if max_y <= 1.0 {
        return;
    }
    let b = h.bounds();
    let view_h = f32::from(b.size.height).max(1.0);
    let track_h = (view_h - 16.0).max(20.0);
    let frac = (view_h / (view_h + max_y)).clamp(0.08, 1.0);
    let thumb_h = scroll_thumb(track_h, frac, 24.0);
    let usable = (track_h - thumb_h).max(1.0);
    let top_y = f32::from(b.origin.y) + 4.0;
    let target_thumb_y = if let Some(grab) = grab_offset {
        (ev_y - top_y - grab).clamp(0.0, usable)
    } else {
        (ev_y - top_y - thumb_h * 0.5).clamp(0.0, usable)
    };
    let next_y = (target_thumb_y / usable) * max_y;
    let cur = h.offset();
    h.set_offset(point(cur.x, px(-next_y)));
}

fn apply_h_scroll_at(h: &ScrollHandle, ev_x: f32, grab_offset: Option<f32>) {
    let max_x = f32::from(h.max_offset().x);
    if max_x <= 1.0 {
        return;
    }
    let b = h.bounds();
    let view_w = f32::from(b.size.width).max(1.0);
    let track_w = (view_w - 16.0).max(20.0);
    let frac = (view_w / (view_w + max_x)).clamp(0.08, 1.0);
    let thumb_w = scroll_thumb(track_w, frac, 28.0);
    let usable = (track_w - thumb_w).max(1.0);
    let left_x = f32::from(b.origin.x) + 4.0;
    let target_thumb_x = if let Some(grab) = grab_offset {
        (ev_x - left_x - grab).clamp(0.0, usable)
    } else {
        (ev_x - left_x - thumb_w * 0.5).clamp(0.0, usable)
    };
    let next_x = (target_thumb_x / usable) * max_x;
    let cur = h.offset();
    h.set_offset(point(px(-next_x), cur.y));
}

/// Called from the root window's `on_mouse_move` so dragging any Fluent scrollbar stays smooth
/// even when the cursor drifts outside the narrow scrollbar track.
pub fn handle_scrollbar_drag_move(ev: &MouseMoveEvent, window: &mut Window) -> bool {
    let active = ACTIVE_SCROLL_DRAG.with(|c| c.borrow().clone());
    let Some(drag) = active else {
        return false;
    };
    if ev.pressed_button != Some(MouseButton::Left) {
        ACTIVE_SCROLL_DRAG.with(|c| *c.borrow_mut() = None);
        return false;
    }
    if drag.vertical {
        apply_v_scroll_at(
            &drag.handle,
            f32::from(ev.position.y),
            Some(drag.grab_offset),
        );
    } else {
        apply_h_scroll_at(
            &drag.handle,
            f32::from(ev.position.x),
            Some(drag.grab_offset),
        );
    }
    window.refresh();
    true
}

/// Ends any active Fluent scrollbar thumb drag on mouse release.
pub fn end_scrollbar_drag() -> bool {
    ACTIVE_SCROLL_DRAG.with(|c| c.borrow_mut().take().is_some())
}

/// Visible Fluent vertical scrollbar overlay paired with a GPUI `ScrollHandle`.
/// Auto-hides when content fits vertically and supports both click-to-jump and thumb dragging.
pub fn fluent_v_scrollbar(t: FluentTheme, handle: &ScrollHandle) -> Div {
    let h_paint = handle.clone();
    let h_down = handle.clone();
    let thumb_col = if t.is_dark {
        rgba(0xffffff64)
    } else {
        rgba(0x00000050)
    };
    let track_col = if t.is_dark {
        rgba(0xffffff14)
    } else {
        rgba(0x00000014)
    };

    div()
        .absolute()
        .top(px(4.0))
        .bottom(px(12.0))
        .right(px(1.0))
        .w(px(12.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            let max_y = f32::from(h_down.max_offset().y);
            if max_y <= 1.0 {
                return;
            }
            cx.stop_propagation();
            let b = h_down.bounds();
            let view_h = f32::from(b.size.height).max(1.0);
            let track_h = (view_h - 16.0).max(20.0);
            let frac = (view_h / (view_h + max_y)).clamp(0.08, 1.0);
            let thumb_h = scroll_thumb(track_h, frac, 24.0);
            let cur_y = (-f32::from(h_down.offset().y)).clamp(0.0, max_y);
            let usable = (track_h - thumb_h).max(1.0);
            let top_y = f32::from(b.origin.y) + 4.0;
            let thumb_top = top_y + (cur_y / max_y) * usable;
            let my = f32::from(ev.position.y);

            let grab = if my >= thumb_top && my <= thumb_top + thumb_h {
                my - thumb_top
            } else {
                apply_v_scroll_at(&h_down, my, None);
                thumb_h * 0.5
            };
            ACTIVE_SCROLL_DRAG.with(|c| {
                *c.borrow_mut() = Some(ActiveScrollDrag {
                    handle: h_down.clone(),
                    vertical: true,
                    grab_offset: grab,
                });
            });
            window.refresh();
        })
        .on_mouse_up(MouseButton::Left, |_, _, _| {
            end_scrollbar_drag();
        })
        .child(
            canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _, window, _cx| {
                    let max_y = f32::from(h_paint.max_offset().y);
                    if max_y <= 1.0 {
                        return;
                    }
                    let view_h = f32::from(h_paint.bounds().size.height).max(1.0);
                    let track_h = f32::from(bounds.size.height).max(20.0);
                    let cur_y = (-f32::from(h_paint.offset().y)).clamp(0.0, max_y);
                    let frac = (view_h / (view_h + max_y)).clamp(0.08, 1.0);
                    let thumb_h = scroll_thumb(track_h, frac, 24.0);
                    let thumb_y = (cur_y / max_y) * (track_h - thumb_h);

                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(3.0), bounds.origin.y),
                            size(px(6.0), bounds.size.height),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: track_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(3.0), bounds.origin.y + px(thumb_y)),
                            size(px(6.0), px(thumb_h)),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: thumb_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}

/// Visible Fluent horizontal scrollbar overlay paired with a GPUI `ScrollHandle`.
/// Auto-hides when content fits horizontally and supports both click-to-jump and thumb dragging.
pub fn fluent_h_scrollbar(t: FluentTheme, handle: &ScrollHandle) -> Div {
    let h_paint = handle.clone();
    let h_down = handle.clone();
    let thumb_col = if t.is_dark {
        rgba(0xffffff64)
    } else {
        rgba(0x00000050)
    };
    let track_col = if t.is_dark {
        rgba(0xffffff14)
    } else {
        rgba(0x00000014)
    };

    div()
        .absolute()
        .left(px(4.0))
        .right(px(12.0))
        .bottom(px(1.0))
        .h(px(12.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            let max_x = f32::from(h_down.max_offset().x);
            if max_x <= 1.0 {
                return;
            }
            cx.stop_propagation();
            let b = h_down.bounds();
            let view_w = f32::from(b.size.width).max(1.0);
            let track_w = (view_w - 16.0).max(20.0);
            let frac = (view_w / (view_w + max_x)).clamp(0.08, 1.0);
            let thumb_w = scroll_thumb(track_w, frac, 28.0);
            let cur_x = (-f32::from(h_down.offset().x)).clamp(0.0, max_x);
            let usable = (track_w - thumb_w).max(1.0);
            let left_x = f32::from(b.origin.x) + 4.0;
            let thumb_left = left_x + (cur_x / max_x) * usable;
            let mx = f32::from(ev.position.x);

            let grab = if mx >= thumb_left && mx <= thumb_left + thumb_w {
                mx - thumb_left
            } else {
                apply_h_scroll_at(&h_down, mx, None);
                thumb_w * 0.5
            };
            ACTIVE_SCROLL_DRAG.with(|c| {
                *c.borrow_mut() = Some(ActiveScrollDrag {
                    handle: h_down.clone(),
                    vertical: false,
                    grab_offset: grab,
                });
            });
            window.refresh();
        })
        .on_mouse_up(MouseButton::Left, |_, _, _| {
            end_scrollbar_drag();
        })
        .child(
            canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _, window, _cx| {
                    let max_x = f32::from(h_paint.max_offset().x);
                    if max_x <= 1.0 {
                        return;
                    }
                    let view_w = f32::from(h_paint.bounds().size.width).max(1.0);
                    let track_w = f32::from(bounds.size.width).max(20.0);
                    let cur_x = (-f32::from(h_paint.offset().x)).clamp(0.0, max_x);
                    let frac = (view_w / (view_w + max_x)).clamp(0.08, 1.0);
                    let thumb_w = scroll_thumb(track_w, frac, 28.0);
                    let thumb_x = (cur_x / max_x) * (track_w - thumb_w);

                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x, bounds.origin.y + px(3.0)),
                            size(bounds.size.width, px(6.0)),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: track_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(thumb_x), bounds.origin.y + px(3.0)),
                            size(px(thumb_w), px(6.0)),
                        ),
                        corner_radii: Corners::all(px(3.0)),
                        background: thumb_col.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}
