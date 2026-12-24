use super::theme::FluentTheme;
use gpui::*;

#[derive(Clone)]
struct ActiveSliderDrag {
    window: AnyWindowHandle,
    bounds: std::sync::Arc<parking_lot::Mutex<Option<Bounds<Pixels>>>>,
    on_change: std::sync::Arc<dyn Fn(&f32, &mut Window, &mut App) + 'static>,
}

thread_local! {
    static ACTIVE_SLIDER_DRAG: std::cell::RefCell<Option<ActiveSliderDrag>> = const { std::cell::RefCell::new(None) };
}

fn slider_value_at(b: Option<Bounds<Pixels>>, x: Pixels) -> Option<f32> {
    let b = b?;
    let pad = 8.0_f32;
    let usable = (f32::from(b.size.width) - pad * 2.0).max(1.0);
    let rel = (f32::from(x - b.origin.x) - pad) / usable;
    Some(rel.clamp(0.0, 1.0))
}

/// Called from the root window's `on_mouse_move` so dragging any Fluent slider stays smooth
/// even when the cursor drifts vertically outside the 24px rail.
pub fn handle_slider_drag_move(ev: &MouseMoveEvent, window: &mut Window, cx: &mut App) -> bool {
    let active = ACTIVE_SLIDER_DRAG.with(|c| c.borrow().clone());
    let Some(drag) = active else {
        return false;
    };
    if drag.window.window_id() != window.window_handle().window_id() {
        return false;
    }
    if ev.pressed_button != Some(MouseButton::Left) {
        ACTIVE_SLIDER_DRAG.with(|c| *c.borrow_mut() = None);
        return false;
    }
    let value = slider_value_at(*drag.bounds.lock(), ev.position.x);
    if let Some(v) = value {
        // The root mouse listener may already hold the entity that owns on_change.
        // Release that lease before dispatching another GPUI listener.
        window.defer(cx, move |window, cx| {
            (drag.on_change)(&v, window, cx);
            window.refresh();
        });
    }
    true
}

/// Ends any active Fluent slider drag on mouse release. Returns `true` if a drag ended.
pub fn end_slider_drag() -> bool {
    ACTIVE_SLIDER_DRAG.with(|c| c.borrow_mut().take().is_some())
}

/// Interactive Fluent horizontal slider supporting click-anywhere AND smooth root-captured dragging
/// along the track with a recessed rail, cyan active fill, and circular Fluent thumb knob.
pub fn fluent_slider(
    id: impl Into<ElementId>,
    t: FluentTheme,
    value_0_1: f32,
    on_change: impl Fn(&f32, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let clamped = value_0_1.clamp(0.0, 1.0);
    let bounds_slot: std::sync::Arc<parking_lot::Mutex<Option<Bounds<Pixels>>>> =
        std::sync::Arc::new(parking_lot::Mutex::new(None));
    let b_paint = std::sync::Arc::clone(&bounds_slot);
    let b_down = std::sync::Arc::clone(&bounds_slot);
    let b_drag = std::sync::Arc::clone(&bounds_slot);
    let cb: std::sync::Arc<dyn Fn(&f32, &mut Window, &mut App) + 'static> =
        std::sync::Arc::new(on_change);
    let cb_drag = std::sync::Arc::clone(&cb);

    let rail_bg = if t.is_dark {
        rgba(0xffffff26)
    } else {
        rgba(0x00000026)
    };
    let thumb_outer = if t.is_dark {
        rgb(0x3a3a3d)
    } else {
        rgb(0xffffff)
    };
    let thumb_border = if t.is_dark {
        rgba(0xffffff38)
    } else {
        rgba(0x00000028)
    };

    div()
        .id(id)
        .relative()
        .flex_1()
        .min_w(px(120.0))
        .h(px(24.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, win, cx| {
            cx.stop_propagation();
            ACTIVE_SLIDER_DRAG.with(|c| {
                *c.borrow_mut() = Some(ActiveSliderDrag {
                    window: win.window_handle(),
                    bounds: std::sync::Arc::clone(&b_drag),
                    on_change: std::sync::Arc::clone(&cb_drag),
                });
            });
            if let Some(v) = slider_value_at(*b_down.lock(), ev.position.x) {
                cb(&v, win, cx);
            }
        })
        .child(
            canvas(
                move |bounds, _win, _cx| {
                    *b_paint.lock() = Some(bounds);
                    bounds
                },
                move |bounds, _, window, _cx| {
                    let pad = 8.0_f32;
                    let w = f32::from(bounds.size.width);
                    let usable = (w - pad * 2.0).max(1.0);
                    let cy = bounds.origin.y + bounds.size.height * 0.5;
                    let track_h = 4.0_f32;
                    let fill_w = usable * clamped;

                    // Full background rail
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(bounds.origin.x + px(pad), cy - px(track_h * 0.5)),
                            size(px(usable), px(track_h)),
                        ),
                        corner_radii: Corners::all(px(2.0)),
                        background: rail_bg.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });

                    // Active cyan fill
                    if fill_w > 0.5 {
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(
                                point(bounds.origin.x + px(pad), cy - px(track_h * 0.5)),
                                size(px(fill_w), px(track_h)),
                            ),
                            corner_radii: Corners::all(px(2.0)),
                            background: t.accent.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Fluent circular thumb outer ring + cyan inner core
                    let thumb_cx = bounds.origin.x + px(pad + fill_w);
                    let outer_d = 16.0_f32;
                    let inner_d = 8.0_f32;
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(thumb_cx - px(outer_d * 0.5), cy - px(outer_d * 0.5)),
                            size(px(outer_d), px(outer_d)),
                        ),
                        corner_radii: Corners::all(px(outer_d * 0.5)),
                        background: thumb_outer.into(),
                        border_widths: Edges::all(px(1.0)),
                        border_color: thumb_border.into(),
                        border_style: BorderStyle::Solid,
                    });
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(
                            point(thumb_cx - px(inner_d * 0.5), cy - px(inner_d * 0.5)),
                            size(px(inner_d), px(inner_d)),
                        ),
                        corner_radii: Corners::all(px(inner_d * 0.5)),
                        background: t.accent.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}
