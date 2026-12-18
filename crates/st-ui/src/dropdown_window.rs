use crate::fluent::*;
use crate::platform::{
    apply_overlay_window_flags, get_window_client_and_monitor_physical,
    get_window_screen_rect_logical, set_window_rect_physical,
};
use crate::state::AppState;
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;

thread_local! {
    /// Ring buffer of recently painted trigger bounds `(WindowId, Bounds<Pixels>)` so every
    /// `combo_trigger` (and custom popup button) automatically reports its pixel-exact rect.
    static TRIGGER_BOUNDS: RefCell<Vec<(WindowId, Bounds<Pixels>)>> = const { RefCell::new(Vec::new()) };
    /// Stashed physical multi-monitor anchor computed by `popup_anchor_below_click` right before `open`.
    static PENDING_ANCHOR: RefCell<Option<PopupAnchorMeta>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy)]
struct PopupAnchorMeta {
    trig_left_px: i32,
    trig_top_px: i32,
    trig_bottom_px: i32,
    trig_width_logical: f32,
    work_left_px: i32,
    work_top_px: i32,
    work_right_px: i32,
    work_bottom_px: i32,
    scale: f32,
    display_id: Option<DisplayId>,
}

/// Record a trigger element's painted bounds for the current window.
pub fn record_trigger_bounds(window_id: WindowId, bounds: Bounds<Pixels>) {
    TRIGGER_BOUNDS.with(|cell| {
        let mut list = cell.borrow_mut();
        if list.len() >= 128 {
            list.drain(0..64);
        }
        list.push((window_id, bounds));
    });
}

fn find_trigger_bounds_at(window_id: WindowId, pos: Point<Pixels>) -> Option<Bounds<Pixels>> {
    TRIGGER_BOUNDS.with(|cell| {
        let list = cell.borrow();
        list.iter()
            .rev()
            .find(|(wid, b)| *wid == window_id && b.contains(&pos))
            .map(|(_, b)| *b)
    })
}

/// Zero-cost transparent overlay child that records its parent trigger's exact painted `Bounds<Pixels>`.
pub fn trigger_bounds_tracker() -> impl IntoElement {
    canvas(
        |bounds, window, _cx| {
            record_trigger_bounds(window.window_handle().window_id(), bounds);
        },
        |_bounds, _state, _window, _cx| {},
    )
    .absolute()
    .inset_0()
}

#[derive(Clone)]
pub struct DropdownOption {
    pub id: String,
    pub label: String,
    pub subtitle: Option<String>,
    pub icon: Option<&'static str>,
    pub flag_code: Option<String>,
    pub selected: bool,
}

impl DropdownOption {
    pub fn simple(id: impl Into<String>, label: impl Into<String>, selected: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            subtitle: None,
            icon: None,
            flag_code: None,
            selected,
        }
    }

    pub fn with_icon(
        id: impl Into<String>,
        label: impl Into<String>,
        icon: &'static str,
        selected: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            subtitle: None,
            icon: Some(icon),
            flag_code: None,
            selected,
        }
    }

    pub fn with_sub(
        id: impl Into<String>,
        label: impl Into<String>,
        subtitle: impl Into<String>,
        selected: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            subtitle: Some(subtitle.into()),
            icon: None,
            flag_code: None,
            selected,
        }
    }

    pub fn language(
        code: impl Into<String>,
        name: impl Into<String>,
        show_flag: bool,
        show_code: bool,
        selected: bool,
    ) -> Self {
        let c = code.into();
        let n = name.into();
        let label = if show_code {
            format!("[{}] {}", c.to_uppercase(), n)
        } else {
            n
        };
        Self {
            flag_code: if show_flag { Some(c.clone()) } else { None },
            id: c,
            label,
            subtitle: None,
            icon: None,
            selected,
        }
    }
}

pub struct DropdownRequest {
    pub screen_origin: Point<Pixels>,
    pub width: f32,
    pub max_height: f32,
    pub searchable: bool,
    pub options: Vec<DropdownOption>,
    pub on_select: Arc<dyn Fn(String) + 'static>,
}

/// Computes exact multi-monitor screen-space anchor for a clicked ComboBox or popup button.
/// Automatically captures the trigger's exact rendered width and top/bottom edges so the popup
/// matches the trigger width and flips above/below cleanly on ANY monitor (including negative X/Y).
pub fn popup_anchor_below_click(
    window: &Window,
    click_pos: Point<Pixels>,
    fallback_width: f32,
) -> Point<Pixels> {
    let wid = window.window_handle().window_id();
    let trigger = find_trigger_bounds_at(wid, click_pos);

    if let Some(m) = get_window_client_and_monitor_physical(window) {
        let (trig_x, trig_y, trig_w, trig_h) = if let Some(b) = trigger {
            (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        } else {
            (
                f32::from(click_pos.x) - fallback_width * 0.25,
                f32::from(click_pos.y) - 14.0,
                fallback_width,
                32.0,
            )
        };

        let trig_left_px = m.client_x_px + (trig_x * m.scale).round() as i32;
        let trig_top_px = m.client_y_px + (trig_y * m.scale).round() as i32;
        let trig_bottom_px = m.client_y_px + ((trig_y + trig_h) * m.scale).round() as i32;

        PENDING_ANCHOR.with(|cell| {
            *cell.borrow_mut() = Some(PopupAnchorMeta {
                trig_left_px,
                trig_top_px,
                trig_bottom_px,
                trig_width_logical: trig_w,
                work_left_px: m.work_left_px,
                work_top_px: m.work_top_px,
                work_right_px: m.work_right_px,
                work_bottom_px: m.work_bottom_px,
                scale: m.scale,
                display_id: None,
            });
        });

        point(
            px(trig_left_px as f32 / m.scale),
            px((trig_bottom_px + 4) as f32 / m.scale),
        )
    } else if let Some((wx, wy, _, _)) = get_window_screen_rect_logical(window) {
        let sx = wx + f32::from(click_pos.x) - fallback_width * 0.25;
        let sy = wy + f32::from(click_pos.y) + 18.0;
        point(px(sx), px(sy))
    } else {
        let wb = window.bounds();
        point(
            wb.origin.x + click_pos.x - px(fallback_width * 0.25),
            wb.origin.y + click_pos.y + px(18.0),
        )
    }
}

/// True separate OS Popup Window for ComboBox dropdowns & compact button menus.
/// - Works across all monitors (including secondary monitors with negative virtual coordinates)
/// - Automatically matches trigger width and flips above/below based on monitor work area
/// - Smooth Fluent appear animation (slide + opacity fade)
pub struct DropdownPopupWindow {
    state: Arc<Mutex<AppState>>,
    options: Vec<DropdownOption>,
    searchable: bool,
    search_input: Entity<FluentTextInput>,
    on_select: Arc<dyn Fn(String) + 'static>,
    focus_handle: FocusHandle,
    had_focus: bool,
    opened_at: Instant,
    opened_above: bool,
    target_height: f32,
    physical_rect: Option<(i32, i32, i32, i32)>,
    applied_physical_pos: bool,
}

impl DropdownPopupWindow {
    pub fn close(state: &Arc<Mutex<AppState>>, cx: &mut App) {
        if let Some(h) = state.lock().dropdown_popup_win.take() {
            let _ = h.update(cx, |_, win, _| win.remove_window());
        }
    }

    pub fn open(state: Arc<Mutex<AppState>>, req: DropdownRequest, cx: &mut App) {
        Self::close(&state, cx);

        let anchor = PENDING_ANCHOR.with(|cell| cell.borrow_mut().take());

        let item_count = req.options.len().max(1);
        let search_h = if req.searchable { 42.0 } else { 0.0 };
        let raw_h = (item_count as f32 * 30.0 + search_h + 14.0).clamp(54.0, req.max_height);

        // Match exact trigger width when available (ensuring searchable popups have comfortable room)
        let min_w = if req.searchable { 180.0 } else { 116.0 };
        let width = if let Some(a) = anchor {
            a.trig_width_logical.max(min_w).clamp(min_w, 640.0)
        } else {
            req.width.clamp(min_w, 640.0)
        };

        // Compute exact multi-monitor physical rect with automatic above/below flip
        let (logical_origin, desired_h, opened_above, physical_rect, display_id) =
            if let Some(a) = anchor {
                let scale = a.scale.max(0.5);
                let gap_px = (4.0 * scale).round() as i32;
                let margin_px = (6.0 * scale).round() as i32;
                let work_h_px = (a.work_bottom_px - a.work_top_px - margin_px * 2).max(80);
                let desired_h_px = ((raw_h * scale).round() as i32).min(work_h_px);
                let desired_w_px = (width * scale).round() as i32;

                let space_below = a.work_bottom_px - (a.trig_bottom_px + gap_px) - margin_px;
                let space_above = (a.trig_top_px - gap_px) - a.work_top_px - margin_px;

                let (py_px, final_h_px, above) = if space_below >= desired_h_px {
                    (a.trig_bottom_px + gap_px, desired_h_px, false)
                } else if space_above >= desired_h_px {
                    (a.trig_top_px - gap_px - desired_h_px, desired_h_px, true)
                } else if space_above > space_below {
                    let h = desired_h_px.min(space_above.max(72));
                    (a.trig_top_px - gap_px - h, h, true)
                } else {
                    let h = desired_h_px.min(space_below.max(72));
                    (a.trig_bottom_px + gap_px, h, false)
                };

                let min_x = a.work_left_px + margin_px;
                let max_x = (a.work_right_px - desired_w_px - margin_px).max(min_x);
                let px_x = a.trig_left_px.clamp(min_x, max_x);

                let min_y = a.work_top_px + margin_px;
                let max_y = (a.work_bottom_px - final_h_px - margin_px).max(min_y);
                let px_y = py_px.clamp(min_y, max_y);

                let final_h_logical = final_h_px as f32 / scale;
                let logical_pt = point(px(px_x as f32 / scale), px(px_y as f32 / scale));
                let matched_display = a.display_id.or_else(|| {
                    cx.displays()
                        .into_iter()
                        .find(|d| d.bounds().contains(&logical_pt))
                        .map(|d| d.id())
                });
                (
                    logical_pt,
                    final_h_logical,
                    above,
                    Some((px_x, px_y, desired_w_px, final_h_px)),
                    matched_display,
                )
            } else {
                (req.screen_origin, raw_h, false, None, None)
            };

        let bounds = Bounds::new(logical_origin, size(px(width), px(desired_h)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: true,
            show: true,
            is_movable: false,
            is_resizable: false,
            display_id,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        let opts = req.options;
        let searchable = req.searchable;
        let on_select = req.on_select;

        cx.open_window(options, move |window, cx| {
            st.lock().dropdown_popup_win = Some(window.window_handle());
            apply_overlay_window_flags(window, true, false);
            if let Some((px_x, px_y, px_w, px_h)) = physical_rect {
                set_window_rect_physical(window, px_x, px_y, px_w, px_h);
            }
            window.activate_window();

            cx.new(|cx| {
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_: &mut DropdownPopupWindow, _| {
                    st_drop.lock().dropdown_popup_win = None;
                })
                .detach();

                let search_input =
                    cx.new(|cx| FluentTextInput::new("", "Search...", false, cx));
                let fh = cx.focus_handle();
                if searchable {
                    let sfh = search_input.read(cx).focus_handle(cx);
                    window.focus(&sfh, cx);
                } else {
                    window.focus(&fh, cx);
                }

                // Auto-dismiss when the popup window loses OS activation (user clicked outside)
                let st_blur = Arc::clone(&st);
                cx.observe_window_activation(window, move |this, win, _cx| {
                    if win.is_window_active() {
                        this.had_focus = true;
                    } else if this.had_focus {
                        st_blur.lock().dropdown_popup_win = None;
                        crate::platform::hide_window_to_tray(win);
                        win.remove_window();
                    }
                })
                .detach();

                DropdownPopupWindow {
                    state: st,
                    options: opts,
                    searchable,
                    search_input,
                    on_select,
                    focus_handle: fh,
                    had_focus: false,
                    opened_at: Instant::now(),
                    opened_above,
                    target_height: desired_h,
                    physical_rect,
                    applied_physical_pos: false,
                }
            })
        })
        .detach();
    }
}

impl Render for DropdownPopupWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = (&self.physical_rect, &self.applied_physical_pos);
        let (theme_mode, anim_enabled, dur_ms) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.animations.enabled && s.config.animations.popup_motion,
                s.config.animations.duration_ms(135.0),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        self.search_input
            .update(cx, |inp, _| inp.set_theme_mode(theme_mode));

        // Smooth Fluent unfold/appear animation (cubic ease-out)
        let anim_p = if !anim_enabled {
            1.0
        } else {
            let raw = (self.opened_at.elapsed().as_secs_f32() * 1000.0 / dur_ms.max(40.0)).clamp(0.0, 1.0);
            if raw < 1.0 {
                window.request_animation_frame();
            }
            1.0 - (1.0 - raw).powi(3)
        };

        let q = self.search_input.read(cx).value().trim().to_lowercase();
        let filtered: Vec<&DropdownOption> = self
            .options
            .iter()
            .filter(|o| {
                q.is_empty()
                    || o.label.to_lowercase().contains(&q)
                    || o.id.to_lowercase().contains(&q)
                    || o.subtitle
                        .as_deref()
                        .map(|s| s.to_lowercase().contains(&q))
                        .unwrap_or(false)
            })
            .collect();

        let mut list = div().flex().flex_col().gap(px(2.0));
        if filtered.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(10.0))
                    .text_xs()
                    .text_color(t.text_muted)
                    .child("No matching options"),
            );
        } else {
            for (idx, opt) in filtered.iter().enumerate() {
                let id_val = opt.id.clone();
                let is_sel = opt.selected;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("ddwin-opt-{idx}")))
                        .relative()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .when(is_sel, |d| d.bg(t.bg_control))
                        .hover(move |s| s.bg(t.bg_control_hover))
                        .on_click(cx.listener(move |this, _, win, _| {
                            (this.on_select)(id_val.clone());
                            let mut s = this.state.lock();
                            s.dropdown_popup_win = None;
                            s.notify_ui();
                            crate::platform::hide_window_to_tray(win);
                            win.remove_window();
                        }))
                        .when(is_sel, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left(px(1.0))
                                    .top(px(6.0))
                                    .w(px(3.0))
                                    .h(px(14.0))
                                    .rounded(px(999.0))
                                    .bg(t.accent),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .when_some(opt.flag_code.as_deref(), |d, fc| {
                                    d.child(language_flag_badge(fc, t))
                                })
                                .when_some(opt.icon, |d, icon_name| {
                                    d.child(fluent_icon(
                                        icon_name,
                                        14.0,
                                        if is_sel { t.accent } else { t.text_secondary },
                                    ))
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_xs()
                                        .text_color(if is_sel {
                                            t.text_primary
                                        } else {
                                            t.text_secondary
                                        })
                                        .font_weight(if is_sel {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(opt.label.clone()),
                                ),
                        )
                        .when_some(opt.subtitle.clone(), |d, sub| {
                            d.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(sub),
                            )
                        }),
                );
            }
        }

        let reveal_h = (self.target_height * (0.72 + 0.28 * anim_p)).max(36.0);
        let slide_offset = (1.0 - anim_p) * 8.0;

        let card = div()
            .w_full()
            .h(px(reveal_h))
            .opacity(0.15 + 0.85 * anim_p)
            .rounded(px(8.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .shadow_lg()
            .p(px(5.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .overflow_hidden()
            .when(self.searchable, |d| {
                d.child(
                    div()
                        .pb(px(4.0))
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .child(self.search_input.clone()),
                )
            })
            .child(
                div()
                    .id("ddwin-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list),
            );

        div()
            .id("ddwin-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .when(self.opened_above, |d| d.justify_end().pb(px(slide_offset)))
            .when(!self.opened_above, |d| d.justify_start().pt(px(slide_offset)))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, win, _| {
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    this.state.lock().dropdown_popup_win = None;
                    win.remove_window();
                }
            }))
            .child(card)
    }
}
