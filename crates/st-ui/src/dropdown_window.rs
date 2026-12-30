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
    children: Vec<DropdownOption>,
    pub id: String,
    pub label: String,
    pub subtitle: Option<String>,
    pub icon: Option<&'static str>,
    pub flag_code: Option<String>,
    pub selected: bool,
    pub danger: bool,
    pub separator_before: bool,
}

impl DropdownOption {
    pub fn submenu(id: &str, label: &str, icon: &'static str, children: Vec<Self>) -> Self {
        Self {
            children,
            ..Self::with_icon(id, label, icon, false)
        }
    }

    pub fn simple(id: impl Into<String>, label: impl Into<String>, selected: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            children: Vec::new(),
            subtitle: None,
            icon: None,
            flag_code: None,
            selected,
            danger: false,
            separator_before: false,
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
            children: Vec::new(),
            subtitle: None,
            icon: Some(icon),
            flag_code: None,
            selected,
            danger: false,
            separator_before: false,
        }
    }

    pub fn with_danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn with_separator(mut self) -> Self {
        self.separator_before = true;
        self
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
            children: Vec::new(),
            subtitle: Some(subtitle.into()),
            icon: None,
            flag_code: None,
            selected,
            danger: false,
            separator_before: false,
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
            children: Vec::new(),
            subtitle: None,
            icon: None,
            selected,
            danger: false,
            separator_before: false,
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
    let trigger = find_trigger_bounds_at(window.window_handle().window_id(), click_pos);
    popup_anchor(window, click_pos, fallback_width, trigger)
}

/// A context menu starts at the pointer, even when it is inside another trigger.
pub fn popup_at_pointer(window: &Window, pos: Point<Pixels>) -> Point<Pixels> {
    popup_anchor(
        window,
        pos,
        0.0,
        Some(Bounds::new(pos, size(px(0.), px(0.)))),
    )
}

fn popup_anchor(
    window: &Window,
    click_pos: Point<Pixels>,
    fallback_width: f32,
    trigger: Option<Bounds<Pixels>>,
) -> Point<Pixels> {
    let offset = if fallback_width == 0.0 { 2.0 } else { 18.0 };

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
        let sy = wy + f32::from(click_pos.y) + offset;
        point(px(sx), px(sy))
    } else {
        let wb = window.bounds();
        point(
            wb.origin.x + click_pos.x - px(fallback_width * 0.25),
            wb.origin.y + click_pos.y + px(offset),
        )
    }
}

fn estimate_text_width(text: &str, px_per_ascii: f32) -> f32 {
    let mut w = 0.0f32;
    for ch in text.chars() {
        w += if ch.is_ascii() {
            if ch.is_ascii_uppercase() || ch == 'W' || ch == 'M' {
                px_per_ascii * 1.15
            } else if ch == 'i' || ch == 'l' || ch == 'I' || ch == '.' || ch == ' ' {
                px_per_ascii * 0.52
            } else {
                px_per_ascii
            }
        } else {
            px_per_ascii * 1.85
        };
    }
    w
}

/// Estimates an ideal popup width so long device/model/translator names fit cleanly
/// instead of being squished to a narrow trigger button width.
fn compute_ideal_popup_width(
    options: &[DropdownOption],
    searchable: bool,
    trigger_w: f32,
    req_w: f32,
    max_allowed_w: f32,
) -> f32 {
    let min_w = if searchable { 240.0 } else { 132.0 };
    let mut max_row_w = 0.0f32;
    for opt in options {
        let mut rw = 44.0; // horizontal padding + checkmark + scrollbar breathing room
        if opt.flag_code.is_some() {
            rw += 28.0;
        }
        if opt.icon.is_some() {
            rw += 22.0;
        }
        rw += estimate_text_width(&opt.label, 7.0);
        if let Some(sub) = &opt.subtitle {
            rw += 18.0 + estimate_text_width(sub, 6.2);
        }
        if rw > max_row_w {
            max_row_w = rw;
        }
    }
    // Keep tiny 2-5 char dropdowns crisp, while automatically expanding narrow triggers for long content
    let cap = max_allowed_w.clamp(min_w, 680.0);
    trigger_w.max(req_w).max(max_row_w).clamp(min_w, cap)
}

/// Estimates total popup height accounting for wrapped 2-line items at the chosen width.
fn compute_ideal_popup_height(
    options: &[DropdownOption],
    popup_w: f32,
    searchable: bool,
    max_height: f32,
) -> f32 {
    let search_h = if searchable { 44.0 } else { 0.0 };
    let usable_text_w = (popup_w - 86.0).max(120.0);
    let mut list_h = 0.0f32;
    let mut has_long = false;
    for opt in options.iter().take(40) {
        let est = estimate_text_width(&opt.label, 7.0);
        if est > usable_text_w {
            list_h += 44.0;
            has_long = true;
        } else {
            list_h += 32.0;
        }
    }
    if options.len() > 40 {
        list_h += (options.len() - 40) as f32 * 32.0;
    }
    if options.is_empty() {
        list_h = 38.0;
    }
    let footer_h = if has_long || options.iter().any(|o| o.label.chars().count() > 54) {
        36.0
    } else {
        0.0
    };
    (list_h + search_h + footer_h + 16.0).clamp(58.0, max_height.max(180.0))
}

/// True separate OS Popup Window for ComboBox dropdowns & compact button menus.
/// - Smart content-driven width expansion (never trapped at narrow trigger width!)
/// - Multi-line graceful label wrapping + full-text preview footer for ultra-long values
/// - Visible clickable/draggable Fluent vertical scrollbar
/// - Keyboard navigation (`Up` / `Down` / `Enter` / `Escape`) & search match count
/// - Multi-monitor & mixed-DPI safe (including secondary monitors with negative X/Y)
pub struct DropdownPopupWindow {
    panel: Option<PopupPanel>,
    state: Arc<Mutex<AppState>>,
    options: Vec<DropdownOption>,
    parents: Vec<(Vec<DropdownOption>, usize)>,
    searchable: bool,
    search_input: Entity<FluentTextInput>,
    scroll_handle: ScrollHandle,
    highlighted_idx: usize,
    hovered_idx: Option<usize>,
    last_query: String,
    last_theme_sync: Option<ThemeSyncKey>,
    on_select: Arc<dyn Fn(String) + 'static>,
    focus_handle: FocusHandle,
    had_focus: bool,
    opened_at: Instant,
    opened_above: bool,
    target_height: f32,
    physical_rect: Option<(i32, i32, i32, i32)>,
    applied_physical_pos: bool,
}

type PopupPanel = fn(FluentTheme, &Arc<Mutex<AppState>>, &mut Context<DropdownPopupWindow>) -> Div;

impl DropdownPopupWindow {
    // Keep keyboard focus and the monitor-aware popup while drilling into a submenu.
    fn navigate(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        if id == "__back" {
            let Some((parent, index)) = self.parents.pop() else {
                return false;
            };
            self.options = parent;
            self.highlighted_idx = index;
        } else {
            let Some(index) = self
                .options
                .iter()
                .position(|o| o.id == id && !o.children.is_empty())
            else {
                return false;
            };
            let parent = std::mem::take(&mut self.options);
            let item = &parent[index];
            self.options.push(DropdownOption::with_icon(
                "__back",
                item.label.clone(),
                "chevrons-left",
                false,
            ));
            self.options.extend(item.children.iter().cloned());
            self.highlighted_idx = self.options.iter().position(|o| o.selected).unwrap_or(1);
            self.parents.push((parent, index));
        }
        self.hovered_idx = None;
        self.scroll_handle.set_offset(point(px(0.), px(0.)));
        cx.notify();
        true
    }

    /// Use the same monitor-aware anchoring, focus and dismissal as other Fluent popups.
    pub(crate) fn open_panel(
        state: Arc<Mutex<AppState>>,
        screen_origin: Point<Pixels>,
        width: f32,
        height: f32,
        panel: PopupPanel,
        cx: &mut App,
    ) {
        let anchor = PENDING_ANCHOR.with(|cell| cell.borrow_mut().take());
        let request = DropdownRequest {
            screen_origin,
            width,
            max_height: height,
            searchable: false,
            options: Vec::new(),
            on_select: Arc::new(|_| {}),
        };
        cx.defer(move |cx| Self::open_now(state, request, anchor, Some(panel), None, cx));
    }

    pub fn close(state: &Arc<Mutex<AppState>>, cx: &mut App) {
        let popup = state.lock().dropdown_popup_win.take();
        if let Some(h) = popup {
            let _ = h.update(cx, |_, win, _| win.remove_window());
        }
    }

    pub fn open(state: Arc<Mutex<AppState>>, req: DropdownRequest, cx: &mut App) {
        // Capture physical anchor immediately (before deferring out of `on_input`!)
        let anchor = PENDING_ANCHOR.with(|cell| cell.borrow_mut().take());
        // Defer window close/open/activate outside GPUI's `on_input` mutable `App` borrow
        // so synchronous Win32 `WM_ACTIVATE`/`WM_NCHITTEST` callbacks NEVER panic with `RefCell already borrowed`.
        cx.defer(move |cx| {
            Self::open_now(state, req, anchor, None, None, cx);
        });
    }

    /// Consume the trigger anchor synchronously. Results belong only to this popup,
    /// so a slow request cannot reopen a dismissed menu or replace a newer one.
    pub fn open_loading(
        state: Arc<Mutex<AppState>>,
        req: DropdownRequest,
        results: tokio::sync::oneshot::Receiver<Vec<DropdownOption>>,
        cx: &mut App,
    ) {
        let anchor = PENDING_ANCHOR.with(|cell| cell.borrow_mut().take());
        cx.defer(move |cx| Self::open_now(state, req, anchor, None, Some(results), cx));
    }

    fn open_now(
        state: Arc<Mutex<AppState>>,
        req: DropdownRequest,
        anchor: Option<PopupAnchorMeta>,
        panel: Option<PopupPanel>,
        results: Option<tokio::sync::oneshot::Receiver<Vec<DropdownOption>>>,
        cx: &mut App,
    ) {
        Self::close(&state, cx);

        let avail_monitor_w = anchor
            .map(|a| ((a.work_right_px - a.work_left_px) as f32 / a.scale.max(0.5)) - 24.0)
            .unwrap_or(680.0);
        let trig_w = anchor.map(|a| a.trig_width_logical).unwrap_or(req.width);
        let width = compute_ideal_popup_width(
            &req.options,
            req.searchable,
            trig_w,
            req.width,
            avail_monitor_w.min(680.0),
        );
        let raw_h = if panel.is_some() || results.is_some() {
            req.max_height
        } else if anchor.is_some_and(|a| a.trig_width_logical == 0.0) {
            // Rows are 16px high with 7px vertical padding, separated by 2px + optional dividers.
            // Win32 popup bounds include the lower non-client frame.
            let frame = if cfg!(target_os = "windows") {
                10.0
            } else {
                0.0
            };
            let sep_h = req.options.iter().filter(|o| o.separator_before).count() as f32 * 10.0;
            (req.options.len() as f32 * 32.0 + 16.0 + sep_h + frame).min(req.max_height)
        } else {
            compute_ideal_popup_height(
                &req.options,
                width,
                req.searchable,
                req.max_height.max(260.0),
            )
        };
        let initial_sel = req.options.iter().position(|o| o.selected).unwrap_or(0);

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
            let handle = window.window_handle();
            st.lock().dropdown_popup_win = Some(handle);
            apply_overlay_window_flags(window, true, false);
            if let Some((px_x, px_y, px_w, px_h)) = physical_rect {
                set_window_rect_physical(window, px_x, px_y, px_w, px_h);
            }
            window.activate_window();

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                if let Some(results) = results {
                    cx.spawn(async move |weak, cx| {
                        if let Ok(options) = results.await {
                            let _ = weak.update(cx, |this: &mut Self, cx| {
                                this.highlighted_idx =
                                    options.iter().position(|opt| opt.selected).unwrap_or(0);
                                this.hovered_idx = None;
                                this.options = options;
                                cx.notify();
                            });
                        }
                    })
                    .detach();
                }
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_: &mut DropdownPopupWindow, _| {
                    let mut s = st_drop.lock();
                    if s.dropdown_popup_win == Some(handle) {
                        s.dropdown_popup_win = None;
                        s.notify_ui();
                    }
                })
                .detach();

                let search_input = cx.new(|cx| FluentTextInput::new("", "Search...", false, cx));
                if searchable {
                    cx.observe(&search_input, |_, _, cx| cx.notify()).detach();
                }
                let fh = cx.focus_handle();
                if searchable {
                    let sfh = search_input.read(cx).focus_handle(cx);
                    window.focus(&sfh, cx);
                } else {
                    window.focus(&fh, cx);
                }

                // Auto-dismiss when the popup window loses OS activation (user clicked outside)
                cx.observe_window_activation(window, move |this, win, _cx| {
                    if win.is_window_active() {
                        this.had_focus = true;
                    } else if this.had_focus {
                        win.remove_window();
                    }
                })
                .detach();
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();

                DropdownPopupWindow {
                    state: st,
                    panel,
                    options: opts,
                    parents: Vec::new(),
                    searchable,
                    search_input,
                    scroll_handle: ScrollHandle::new(),
                    highlighted_idx: initial_sel,
                    hovered_idx: None,
                    last_query: String::new(),
                    last_theme_sync: None,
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
        let cfg = self.state.lock().config.clone();
        let t = resolve_app_theme(&cfg, window);
        let anim_enabled =
            cfg.animations.enabled && !cfg.animations.reduce_motion && cfg.animations.popup_motion;
        let dur_ms = cfg.animations.duration_ms(135.0);
        let sync_key = ThemeSyncKey::from_config(&cfg, t.is_dark);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            self.search_input.update(cx, |inp, cx| inp.set_theme(t, cx));
        }

        // Smooth Fluent unfold/appear animation (cubic ease-out)
        let anim_p = if !anim_enabled {
            1.0
        } else {
            let raw = (self.opened_at.elapsed().as_secs_f32() * 1000.0 / dur_ms.max(40.0))
                .clamp(0.0, 1.0);
            if raw < 1.0 {
                window.request_animation_frame();
            }
            1.0 - (1.0 - raw).powi(3)
        };

        let q = self.search_input.read(cx).value().trim().to_lowercase();
        if q != self.last_query {
            self.last_query = q.clone();
            self.highlighted_idx = 0;
            self.hovered_idx = None;
            self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        }

        let filtered: Vec<DropdownOption> = self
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
            .cloned()
            .collect();

        if !filtered.is_empty() && self.highlighted_idx >= filtered.len() {
            self.highlighted_idx = filtered.len() - 1;
        }
        let filtered_ids: Vec<String> = filtered.iter().map(|o| o.id.clone()).collect();
        let filtered_len = filtered.len();
        let total_len = self.options.len();

        let active_preview_opt = self
            .hovered_idx
            .and_then(|i| filtered.get(i))
            .or_else(|| filtered.get(self.highlighted_idx));
        let show_preview_footer = self.options.iter().any(|o| o.label.chars().count() > 54)
            || active_preview_opt
                .map(|o| o.label.chars().count() > 44)
                .unwrap_or(false);

        let needs_scroll_pad = self.searchable || filtered.len() > 10;
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .pr(px(if needs_scroll_pad { 10.0 } else { 0.0 }));
        if filtered.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(12.0))
                    .text_xs()
                    .text_color(t.text_muted)
                    .child("No matching options"),
            );
        } else {
            for (idx, opt) in filtered.iter().enumerate() {
                let id_val = opt.id.clone();
                let is_sel = opt.selected;
                let is_danger = opt.danger;
                let is_hi = self.hovered_idx == Some(idx)
                    || (self.hovered_idx.is_none() && self.highlighted_idx == idx);
                if opt.separator_before && idx > 0 {
                    list = list.child(div().my(px(3.0)).mx(px(6.0)).h(px(1.0)).bg(t.border_subtle));
                }
                let hover_bg = if is_danger {
                    t.danger.opacity(0.14)
                } else {
                    t.bg_control_hover
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("ddwin-opt-{idx}")))
                        .debug_selector(move || format!("ddwin-opt-{idx}"))
                        .relative()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(5.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .cursor_pointer()
                        .when(is_hi, |d| d.bg(hover_bg))
                        .when(!is_hi && is_sel, |d| d.bg(t.bg_control))
                        .hover(move |s| s.bg(hover_bg))
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            if *hovered {
                                this.hovered_idx = Some(idx);
                                this.highlighted_idx = idx;
                                cx.notify();
                            } else if this.hovered_idx == Some(idx) {
                                this.hovered_idx = None;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, win, cx| {
                            if this.navigate(&id_val, cx) {
                                return;
                            }
                            (this.on_select)(id_val.clone());
                            win.remove_window();
                        }))
                        .when(is_sel, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left(px(1.0))
                                    .top(px(7.0))
                                    .bottom(px(7.0))
                                    .w(px(3.0))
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
                                .gap(px(9.0))
                                .when_some(opt.flag_code.as_deref(), |d, fc| {
                                    d.child(language_flag_badge(fc, t))
                                })
                                .when_some(opt.icon, |d, icon_name| {
                                    d.child(div().flex_shrink_0().child(fluent_icon(
                                        icon_name,
                                        14.0,
                                        if is_danger {
                                            t.danger
                                        } else if is_sel {
                                            t.accent
                                        } else {
                                            t.text_secondary
                                        },
                                    )))
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_xs()
                                        .line_height(px(16.0))
                                        .text_color(if is_danger {
                                            t.danger
                                        } else if is_sel || is_hi {
                                            t.text_primary
                                        } else {
                                            t.text_secondary
                                        })
                                        .font_weight(if is_sel {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .child(opt.label.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .when(!opt.children.is_empty(), |d| {
                                    d.child(fluent_icon("chevron-right", 14., t.text_secondary))
                                })
                                .when_some(opt.subtitle.clone(), |d, sub| {
                                    d.child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .whitespace_nowrap()
                                            .child(sub),
                                    )
                                })
                                .when(is_sel, |d| d.child(fluent_icon("check", 12.0, t.accent))),
                        ),
                );
            }
        }

        let reveal_h = (self.target_height * (0.72 + 0.28 * anim_p)).max(36.0);
        let slide_offset = (1.0 - anim_p) * 8.0;
        let preview_text = active_preview_opt
            .map(|o| match &o.subtitle {
                Some(sub) => format!("{}  ·  {}", o.label, sub),
                None => o.label.clone(),
            })
            .unwrap_or_default();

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
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(self.search_input.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(t.bg_control)
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(if q.is_empty() {
                                    format!("{total_len}")
                                } else {
                                    format!("{filtered_len}/{total_len}")
                                }),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        div()
                            .id("ddwin-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .child(list),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll_handle)),
            )
            .when(show_preview_footer && !preview_text.is_empty(), |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded(px(4.0))
                        .bg(t.bg_control)
                        .border_t_1()
                        .border_color(t.border_subtle)
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .child(preview_text),
                )
            });

        let card = if let Some(panel) = self.panel {
            div()
                .relative()
                .w_full()
                .h(px(reveal_h))
                .opacity(anim_p)
                .rounded(px(8.))
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .overflow_hidden()
                .shadow_lg()
                .child(
                    div()
                        .id("popup-panel")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll_handle)
                        .child(panel(t, &self.state, cx)),
                )
                .child(fluent_v_scrollbar(t, &self.scroll_handle))
        } else {
            card
        };
        div()
            .id("ddwin-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .flex()
            .flex_col()
            .when(self.opened_above, |d| d.justify_end().pb(px(slide_offset)))
            .when(!self.opened_above, |d| {
                d.justify_start().pt(px(slide_offset))
            })
            .on_mouse_move(|ev: &MouseMoveEvent, window, _| {
                handle_scrollbar_drag_move(ev, window);
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_scrollbar_drag();
            })
            // Search inputs consume Enter on key-down. Handle list navigation first
            // and leave text editing (including the horizontal arrows) to the input.
            .capture_key_down(cx.listener(move |this, ev: &KeyDownEvent, win, cx| {
                let k = ev.keystroke.key.as_str();
                if this.searchable && matches!(k, "left" | "right") {
                    return;
                }
                if matches!(k, "enter" | "up" | "down" | "escape") {
                    cx.stop_propagation();
                }
                if matches!(k, "escape" | "left") && this.navigate("__back", cx) {
                    cx.stop_propagation();
                    return;
                }
                if k.eq_ignore_ascii_case("escape") {
                    win.remove_window();
                } else if k.eq_ignore_ascii_case("down") {
                    if !filtered_ids.is_empty() {
                        this.hovered_idx = None;
                        this.highlighted_idx = (this.highlighted_idx + 1) % filtered_ids.len();
                        let target_y = (this.highlighted_idx as f32 * 30.0 - 90.0).max(0.0);
                        let max_y = f32::from(this.scroll_handle.max_offset().y).max(0.0);
                        this.scroll_handle
                            .set_offset(point(px(0.0), px(-target_y.min(max_y))));
                        cx.notify();
                    }
                } else if k.eq_ignore_ascii_case("up") {
                    if !filtered_ids.is_empty() {
                        this.hovered_idx = None;
                        this.highlighted_idx = if this.highlighted_idx == 0 {
                            filtered_ids.len() - 1
                        } else {
                            this.highlighted_idx - 1
                        };
                        let target_y = (this.highlighted_idx as f32 * 30.0 - 90.0).max(0.0);
                        let max_y = f32::from(this.scroll_handle.max_offset().y).max(0.0);
                        this.scroll_handle
                            .set_offset(point(px(0.0), px(-target_y.min(max_y))));
                        cx.notify();
                    }
                } else if matches!(k, "enter" | "right")
                    && let Some(id_val) = filtered_ids.get(this.highlighted_idx).cloned()
                {
                    if k == "right" && id_val == "__back" {
                        return;
                    }
                    if this.navigate(&id_val, cx) || k == "right" {
                        return;
                    }
                    (this.on_select)(id_val);
                    win.remove_window();
                }
            }))
            .child(card)
    }
}
