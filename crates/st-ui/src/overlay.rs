use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::{
    apply_overlay_window_flags, begin_native_window_drag, begin_native_window_resize,
    get_cursor_screen_pos_physical, get_window_client_and_monitor_physical,
    get_window_screen_rect_logical, get_window_screen_rect_physical, set_window_rect_physical,
};
use crate::state::{AppState, InfoSeverity, SettingsSection, UiEvent};
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{AudioCaptureMode, OverlayMode, OverlayToolbarAction, OverlayToolbarItem};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TOOLBAR_WIDTH_LOGICAL: f32 = 436.0;
const TOOLBAR_HEIGHT_LOGICAL: f32 = 78.0;
const TOOLBAR_GAP_LOGICAL: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlaySlot {
    Combined,
    SourceOnly,
    TranslatedOnly,
}

/// Computes the exact physical rect `(x, y, w, h)` for the floating toolbar anchored directly above
/// (or below if near the top of the monitor work area) the primary overlay window.
fn compute_toolbar_physical_rect(
    overlay_rect: (i32, i32, i32, i32),
    scale: f32,
    work_top: i32,
    work_left: i32,
    work_right: i32,
) -> (i32, i32, i32, i32) {
    let (ol, ot, _or, ob) = overlay_rect;
    let tb_w = (TOOLBAR_WIDTH_LOGICAL * scale).round() as i32;
    let tb_h = (TOOLBAR_HEIGHT_LOGICAL * scale).round() as i32;
    let gap = (TOOLBAR_GAP_LOGICAL * scale).round() as i32;

    let min_x = work_left + 4;
    let max_x = (work_right - tb_w - 4).max(min_x);
    let tb_x = ol.clamp(min_x, max_x);

    let above_y = ot - tb_h - gap;
    let tb_y = if above_y >= work_top + 4 {
        above_y
    } else {
        ob + gap
    };
    (tb_x, tb_y, tb_w, tb_h)
}

/// Pure, edge-resizable, frameless translucent Subtitle Overlay Window.
/// - Strictly max 1 window in Combined mode (`Bilingual` / `TranscribeOnly` / `TranslateOnly`)
/// - Strictly max 2 windows in `Separate` mode (`SourceOnly` + `TranslatedOnly`)
/// - Detached `OverlayToolbarWindow` tracks the overlay in real time (35ms physical rect & cursor check),
///   stays glued when moving/resizing, and honors `Show Controls on Hover` cleanly with zero flicker
/// - Detached `OverlayContextMenuWindow` pops up outside the subtitle window on right-click
pub struct SubtitleOverlayWindow {
    state: Arc<Mutex<AppState>>,
    slot: OverlaySlot,
    hovered: bool,
    last_applied_flags: Option<(bool, bool)>,
    last_physical_rect: Option<(i32, i32, i32, i32)>,
}

impl SubtitleOverlayWindow {
    /// Opens or focuses the Subtitle Overlay(s) respecting strict window limits:
    /// 1 window for Combined mode, 2 windows (Source + Translated) for Separate mode.
    pub fn open(state: Arc<Mutex<AppState>>, mode: OverlayMode, cx: &mut App) {
        {
            let mut s = state.lock();
            s.config.overlay_mode = mode;
            s.play_sound("overlay_ready");
        }

        if mode == OverlayMode::Separate {
            if let Some(comb) = state.lock().combined_overlay_win.take() {
                let _ = comb.update(cx, |_, win, _| win.remove_window());
            }
            Self::open_or_focus_slot(state.clone(), OverlaySlot::SourceOnly, cx);
            Self::open_or_focus_slot(state.clone(), OverlaySlot::TranslatedOnly, cx);
        } else {
            let (s_win, t_win) = {
                let mut s = state.lock();
                (s.source_overlay_win.take(), s.translated_overlay_win.take())
            };
            if let Some(w) = s_win {
                let _ = w.update(cx, |_, win, _| win.remove_window());
            }
            if let Some(w) = t_win {
                let _ = w.update(cx, |_, win, _| win.remove_window());
            }
            Self::open_or_focus_slot(state.clone(), OverlaySlot::Combined, cx);
        }

        let (show_tb, hover_only) = {
            let s = state.lock();
            (s.config.overlay.show_toolbar, s.config.overlay.show_controls_on_hover)
        };
        if show_tb && !hover_only {
            OverlayToolbarWindow::open(state, None, cx);
        }
    }

    pub fn close_all(state: &Arc<Mutex<AppState>>, cx: &mut App) {
        let handles = {
            let mut s = state.lock();
            [
                s.combined_overlay_win.take(),
                s.source_overlay_win.take(),
                s.translated_overlay_win.take(),
                s.overlay_toolbar_win.take(),
                s.overlay_ctx_win.take(),
                s.dropdown_popup_win.take(),
            ]
        };
        for h in handles.into_iter().flatten() {
            let _ = h.update(cx, |_, win, _| win.remove_window());
        }
    }

    fn open_or_focus_slot(state: Arc<Mutex<AppState>>, slot: OverlaySlot, cx: &mut App) {
        let existing = {
            let s = state.lock();
            match slot {
                OverlaySlot::Combined => s.combined_overlay_win,
                OverlaySlot::SourceOnly => s.source_overlay_win,
                OverlaySlot::TranslatedOnly => s.translated_overlay_win,
            }
        };
        if let Some(h) = existing {
            if h.update(cx, |_, win, _| crate::platform::focus_window_async(win))
                .is_ok()
            {
                return;
            }
        }

        let (w, h, always_on_top, click_through) = {
            let s = state.lock();
            (
                s.config.overlay.width,
                match slot {
                    OverlaySlot::Combined => s.config.overlay.height,
                    OverlaySlot::SourceOnly | OverlaySlot::TranslatedOnly => {
                        (s.config.overlay.height * 0.65).max(115.0)
                    }
                },
                s.config.overlay.always_on_top,
                s.config.overlay.click_through,
            )
        };

        let mut bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        if slot == OverlaySlot::SourceOnly {
            bounds.origin.y -= px(h * 0.6);
        } else if slot == OverlaySlot::TranslatedOnly {
            bounds.origin.y += px(h * 0.6 + 10.0);
        }
        if slot == OverlaySlot::Combined || slot == OverlaySlot::SourceOnly {
            state.lock().overlay_win_bounds = (
                f32::from(bounds.origin.x),
                f32::from(bounds.origin.y),
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
            );
        }

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: false,
            show: true,
            is_movable: true,
            is_resizable: true,
            ..Default::default()
        };

        let state_clone = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let handle = window.window_handle();
            {
                let mut s = state_clone.lock();
                match slot {
                    OverlaySlot::Combined => s.combined_overlay_win = Some(handle),
                    OverlaySlot::SourceOnly => s.source_overlay_win = Some(handle),
                    OverlaySlot::TranslatedOnly => s.translated_overlay_win = Some(handle),
                }
                if let Some(r) = get_window_screen_rect_logical(window) {
                    s.overlay_win_bounds = r;
                }
            }
            apply_overlay_window_flags(window, always_on_top, click_through);

            cx.new(|cx| {
                let st_drop = Arc::clone(&state_clone);
                cx.on_release(move |_: &mut SubtitleOverlayWindow, cx| {
                    let close_tb_and_ctx = {
                        let mut s = st_drop.lock();
                        match slot {
                            OverlaySlot::Combined => s.combined_overlay_win = None,
                            OverlaySlot::SourceOnly => s.source_overlay_win = None,
                            OverlaySlot::TranslatedOnly => s.translated_overlay_win = None,
                        }
                        if s.combined_overlay_win.is_none()
                            && s.source_overlay_win.is_none()
                            && s.translated_overlay_win.is_none()
                        {
                            (s.overlay_toolbar_win.take(), s.overlay_ctx_win.take())
                        } else {
                            (None, None)
                        }
                    };
                    if let Some(tb) = close_tb_and_ctx.0 {
                        let _ = tb.update(cx, |_, win, _| win.remove_window());
                    }
                    if let Some(ctx) = close_tb_and_ctx.1 {
                        let _ = ctx.update(cx, |_, win, _| win.remove_window());
                    }
                })
                .detach();

                // Fast 35ms real-time tracker:
                // 1) Follows overlay window position/resize immediately -> keeps toolbar glued above/below
                // 2) Uses Win32 GetCursorPos against unified (overlay + bridge + toolbar) rect -> instant, lag-free hover!
                let is_primary = slot == OverlaySlot::Combined || slot == OverlaySlot::SourceOnly;
                let st_track = Arc::clone(&state_clone);
                cx.spawn(async move |weak, cx| {
                    let mut tick: u32 = 0;
                    loop {
                        cx.background_executor().timer(Duration::from_millis(35)).await;
                        tick = tick.wrapping_add(1);

                        let sync_res = handle.update(cx, |_, win, cx| {
                            if !is_primary {
                                return;
                            }
                            let Some(ov_phys) = get_window_screen_rect_physical(win) else {
                                return;
                            };
                            let (work_left, work_top, work_right, scale) =
                                if let Some(m) = get_window_client_and_monitor_physical(win) {
                                    (m.work_left_px, m.work_top_px, m.work_right_px, m.scale)
                                } else {
                                    (0, 0, 3840, win.scale_factor().max(0.5))
                                };
                            let tb_phys = compute_toolbar_physical_rect(
                                ov_phys,
                                scale,
                                work_top,
                                work_left,
                                work_right,
                            );

                            let moved = weak
                                .update(cx, |this, _| {
                                    let changed = this.last_physical_rect != Some(ov_phys);
                                    this.last_physical_rect = Some(ov_phys);
                                    changed
                                })
                                .unwrap_or(false);

                            let (
                                show_tb,
                                hover_only,
                                tb_handle_opt,
                                popup_open,
                                last_hover_at,
                            ) = {
                                let mut s = st_track.lock();
                                if let Some(log_rect) = get_window_screen_rect_logical(win) {
                                    s.overlay_win_bounds = log_rect;
                                }
                                (
                                    s.config.overlay.show_toolbar,
                                    s.config.overlay.show_controls_on_hover,
                                    s.overlay_toolbar_win,
                                    s.dropdown_popup_win.is_some() || s.overlay_ctx_win.is_some(),
                                    s.overlay_last_hover_at,
                                )
                            };

                            // 1. Reposition open toolbar instantly whenever the overlay moves or resizes
                            if moved {
                                if let Some(tb_h) = tb_handle_opt {
                                    let _ = tb_h.update(cx, |_, tb_win, _| {
                                        set_window_rect_physical(
                                            tb_win,
                                            tb_phys.0,
                                            tb_phys.1,
                                            tb_phys.2,
                                            tb_phys.3,
                                        );
                                    });
                                }
                            }

                            // 2. Accurate global-cursor hover detection (overlay ∪ bridge strip ∪ toolbar)
                            let cursor_in_zone = if let Some((mx, my)) =
                                get_cursor_screen_pos_physical()
                            {
                                let in_ov = mx >= ov_phys.0 - 4
                                    && mx <= ov_phys.2 + 4
                                    && my >= ov_phys.1 - 4
                                    && my <= ov_phys.3 + 4;
                                let (tb_l, tb_t, tb_w, tb_h) = tb_phys;
                                let tb_r = tb_l + tb_w;
                                let tb_b = tb_t + tb_h;
                                // Include bridge gap between toolbar and overlay so crossing never flickers!
                                let bridge_top = tb_t.min(ov_phys.1) - 4;
                                let bridge_bot = tb_b.max(ov_phys.3) + 4;
                                let in_tb_or_bridge = tb_handle_opt.is_some()
                                    && mx >= tb_l - 4
                                    && mx <= tb_r + 4
                                    && my >= bridge_top
                                    && my <= bridge_bot;
                                in_ov || in_tb_or_bridge
                            } else {
                                let s = st_track.lock();
                                s.overlay_sub_hovered || s.overlay_tb_hovered
                            };

                            let effective_hover = cursor_in_zone || popup_open;
                            if effective_hover {
                                st_track.lock().overlay_last_hover_at = Some(Instant::now());
                            }
                            let _ = weak.update(cx, |this, cx| {
                                if this.hovered != cursor_in_zone {
                                    this.hovered = cursor_in_zone;
                                    cx.notify();
                                }
                            });

                            // 3. Enforce show_toolbar & show_controls_on_hover deterministically
                            if !show_tb {
                                if let Some(tb_h) = st_track.lock().overlay_toolbar_win.take() {
                                    let _ = tb_h.update(cx, |_, tb_win, _| tb_win.remove_window());
                                }
                            } else if !hover_only {
                                if tb_handle_opt.is_none() {
                                    OverlayToolbarWindow::open(st_track.clone(), Some(tb_phys), cx);
                                }
                            } else if effective_hover {
                                if tb_handle_opt.is_none() {
                                    OverlayToolbarWindow::open(st_track.clone(), Some(tb_phys), cx);
                                }
                            } else if tb_handle_opt.is_some() {
                                let grace_elapsed = last_hover_at
                                    .map(|t| t.elapsed() >= Duration::from_millis(180))
                                    .unwrap_or(true);
                                if grace_elapsed {
                                    if let Some(tb_h) = st_track.lock().overlay_toolbar_win.take() {
                                        let _ =
                                            tb_h.update(cx, |_, tb_win, _| tb_win.remove_window());
                                    }
                                }
                            }
                        });

                        if sync_res.is_err() {
                            break;
                        }

                        // Refresh subtitle text at ~7Hz (~140ms)
                        if tick % 4 == 0 {
                            if weak.update(cx, |_, cx| cx.notify()).is_err() {
                                break;
                            }
                        }
                    }
                })
                .detach();

                SubtitleOverlayWindow {
                    state: state_clone,
                    slot,
                    hovered: false,
                    last_applied_flags: Some((always_on_top, click_through)),
                    last_physical_rect: None,
                }
            })
        })
        .detach();
    }
}

impl Render for SubtitleOverlayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, overlay_cfg, mode, segments, speakers) = {
            let s = self.state.lock();
            let max_lines = s.config.overlay.max_visible_lines.max(1);
            let total = s.live_transcript.segments.len();
            let slice = s.live_transcript.segments[total.saturating_sub(max_lines)..].to_vec();
            (
                s.config.theme,
                s.config.overlay.clone(),
                s.config.overlay_mode,
                slice,
                s.live_transcript.speakers.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);

        // Only update OS window flags when they actually changed (prevents Win32 spam!)
        let cur_flags = (overlay_cfg.always_on_top, overlay_cfg.click_through);
        if self.last_applied_flags != Some(cur_flags) {
            self.last_applied_flags = Some(cur_flags);
            apply_overlay_window_flags(window, cur_flags.0, cur_flags.1);
        }

        let show_orig = match self.slot {
            OverlaySlot::SourceOnly => true,
            OverlaySlot::TranslatedOnly => false,
            OverlaySlot::Combined => !matches!(mode, OverlayMode::TranslateOnly),
        };
        let show_tl = match self.slot {
            OverlaySlot::SourceOnly => false,
            OverlaySlot::TranslatedOnly => true,
            OverlaySlot::Combined => !matches!(mode, OverlayMode::TranscribeOnly),
        };

        let fill_alpha = if self.hovered {
            overlay_cfg.hover_opacity
        } else {
            overlay_cfg.opacity
        }
        .clamp(0.0, 1.0);
        let bg_base = parse_hex_color(&overlay_cfg.background_hex, rgb(0x141414));
        let bg = Rgba { a: fill_alpha, ..bg_base };
        let border_base = parse_hex_color(&overlay_cfg.border_color_hex, t.accent);
        let border_col = Rgba {
            a: overlay_cfg.border_opacity.clamp(0.08, 1.0),
            ..border_base
        };
        let tc_color = parse_hex_color(&overlay_cfg.text_color_hex, rgb(0xffffff));
        let tl_color = parse_hex_color(&overlay_cfg.translated_color_hex, t.accent);

        let empty_hint = match self.slot {
            OverlaySlot::SourceOnly => "Original speech appears here · Drag edges to resize · Right-click for menu",
            OverlaySlot::TranslatedOnly => "Translated speech appears here · Drag edges to resize · Right-click for menu",
            OverlaySlot::Combined => "Live subtitles appear here · Drag edges to resize · Right-click for options",
        };

        let mut lines = div().flex().flex_col().gap(px(6.0)).flex_1().overflow_hidden();
        if segments.is_empty() {
            lines = lines.child(
                div()
                    .text_sm()
                    .text_color(rgba(0xffffff99))
                    .child(empty_hint),
            );
        } else {
            for seg in segments {
                let speaker_badge = seg.speaker_id.as_ref().and_then(|sid| {
                    if !overlay_cfg.show_speaker_badges {
                        return None;
                    }
                    let sp = speakers.iter().find(|x| &x.id == sid);
                    let name = sp.map(|x| x.display_name.clone()).unwrap_or_else(|| sid.clone());
                    let color = sp
                        .map(|x| parse_hex_color(&x.color_hex, t.accent))
                        .unwrap_or(t.accent);
                    Some(badge(Rgba { a: 0.25, ..color }, color, name))
                });
                let mut row = div().flex().flex_col().gap(px(2.0));
                if show_orig {
                    let mut tc_line = div().flex().items_center().gap(px(6.0));
                    if let Some(b) = speaker_badge {
                        tc_line = tc_line.child(b);
                    }
                    tc_line = tc_line.child(
                        div()
                            .text_size(px(overlay_cfg.font_size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tc_color)
                            .child(seg.text.clone()),
                    );
                    row = row.child(tc_line);
                }
                if show_tl {
                    if let Some(tl) = seg.translated_text {
                        if !tl.trim().is_empty() {
                            row = row.child(
                                div()
                                    .text_size(px((overlay_cfg.font_size - 1.0).max(12.0)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(tl_color)
                                    .child(tl),
                            );
                        }
                    }
                }
                lines = lines.child(row);
            }
        }

        let locked = overlay_cfg.lock_position;

        div()
            .id("overlay-glass-root")
            .relative()
            .size_full()
            .rounded(px(8.0))
            .bg(bg)
            .border_2()
            .border_color(border_col)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                let mut s = this.state.lock();
                s.overlay_sub_hovered = *hovered;
                if *hovered {
                    s.overlay_last_hover_at = Some(Instant::now());
                }
                drop(s);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if !locked {
                        begin_native_window_drag(window);
                    }
                    if let Some(h) = this.state.lock().overlay_ctx_win.take() {
                        let _ = h.update(cx, |_, w, _| w.remove_window());
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    let screen_pt =
                        if let Some((wx, wy, _, _)) = get_window_screen_rect_logical(window) {
                            point(px(wx) + ev.position.x, px(wy) + ev.position.y)
                        } else {
                            let wb = window.bounds();
                            point(wb.origin.x + ev.position.x, wb.origin.y + ev.position.y)
                        };
                    OverlayContextMenuWindow::open(this.state.clone(), screen_pt, cx);
                }),
            )
            .child(
                div()
                    .size_full()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .flex_col()
                    .child(lines),
            )
            .when(!locked, |d| {
                d.child(resize_edge_zone("rsz-t", ResizeEdge::Top, CursorStyle::ResizeUpDown).top_0().left(px(8.0)).right(px(8.0)).h(px(6.0)))
                    .child(resize_edge_zone("rsz-b", ResizeEdge::Bottom, CursorStyle::ResizeUpDown).bottom_0().left(px(8.0)).right(px(8.0)).h(px(6.0)))
                    .child(resize_edge_zone("rsz-l", ResizeEdge::Left, CursorStyle::ResizeLeftRight).left_0().top(px(8.0)).bottom(px(8.0)).w(px(6.0)))
                    .child(resize_edge_zone("rsz-r", ResizeEdge::Right, CursorStyle::ResizeLeftRight).right_0().top(px(8.0)).bottom(px(8.0)).w(px(6.0)))
                    .child(resize_edge_zone("rsz-tl", ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight).top_0().left_0().w(px(10.0)).h(px(10.0)))
                    .child(resize_edge_zone("rsz-tr", ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft).top_0().right_0().w(px(10.0)).h(px(10.0)))
                    .child(resize_edge_zone("rsz-bl", ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft).bottom_0().left_0().w(px(10.0)).h(px(10.0)))
                    .child(resize_edge_zone("rsz-br", ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight).bottom_0().right_0().w(px(10.0)).h(px(10.0)))
            })
    }
}

fn resize_edge_zone(id: &'static str, edge: ResizeEdge, cursor: CursorStyle) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .cursor(cursor)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            begin_native_window_resize(window, edge);
        })
}

// ---------------------------------------------------------------------------
// COMPACT DETACHED FLOATING OVERLAY TOOLBAR WINDOW (Images #1 & #2)
// Real searchable language ComboBoxes, compact icon bar, instant follow & hover!
// ---------------------------------------------------------------------------
pub struct OverlayToolbarWindow {
    state: Arc<Mutex<AppState>>,
}

impl OverlayToolbarWindow {
    pub fn open(
        state: Arc<Mutex<AppState>>,
        physical_rect: Option<(i32, i32, i32, i32)>,
        cx: &mut App,
    ) {
        if let Some(existing) = state.lock().overlay_toolbar_win {
            if let Some((px_x, px_y, px_w, px_h)) = physical_rect {
                let ok = existing.update(cx, |_, win, _| {
                    set_window_rect_physical(win, px_x, px_y, px_w, px_h);
                });
                if ok.is_ok() {
                    return;
                }
            } else if existing.update(cx, |_, _, _| {}).is_ok() {
                return;
            }
            state.lock().overlay_toolbar_win = None;
        }

        let (ox, oy, _, _) = state.lock().overlay_win_bounds;
        let tb_y = oy - TOOLBAR_HEIGHT_LOGICAL - TOOLBAR_GAP_LOGICAL;
        let bounds = Bounds::new(
            point(px(ox), px(tb_y)),
            size(px(TOOLBAR_WIDTH_LOGICAL), px(TOOLBAR_HEIGHT_LOGICAL)),
        );
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: false,
            show: true,
            is_movable: false,
            is_resizable: false,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let tb_handle = window.window_handle();
            st.lock().overlay_toolbar_win = Some(tb_handle);
            apply_overlay_window_flags(window, true, false);
            if let Some((px_x, px_y, px_w, px_h)) = physical_rect {
                set_window_rect_physical(window, px_x, px_y, px_w, px_h);
            }
            cx.new(|cx| {
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    let mut s = st_drop.lock();
                    s.overlay_toolbar_win = None;
                    s.overlay_tb_hovered = false;
                })
                .detach();
                cx.spawn(async move |weak, cx| loop {
                    cx.background_executor().timer(Duration::from_millis(160)).await;
                    if weak.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                })
                .detach();
                OverlayToolbarWindow { state: st }
            })
        })
        .detach();
    }

    fn execute_action(
        &mut self,
        action: &OverlayToolbarAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            OverlayToolbarAction::DragHandle => begin_native_window_drag(window),
            OverlayToolbarAction::FlexibleSpacer
            | OverlayToolbarAction::DividerLine
            | OverlayToolbarAction::SourceLanguage
            | OverlayToolbarAction::TargetLanguage => {}
            OverlayToolbarAction::ModeSwitch => {
                let next = {
                    let s = self.state.lock();
                    match s.config.overlay_mode {
                        OverlayMode::Bilingual => OverlayMode::Separate,
                        OverlayMode::Separate => OverlayMode::TranscribeOnly,
                        OverlayMode::TranscribeOnly => OverlayMode::TranslateOnly,
                        OverlayMode::TranslateOnly => OverlayMode::Bilingual,
                    }
                };
                {
                    let mut s = self.state.lock();
                    s.config.overlay_mode = next;
                    s.save_all();
                }
                SubtitleOverlayWindow::open(self.state.clone(), next, cx);
            }
            OverlayToolbarAction::RecordMic => {
                let mut s = self.state.lock();
                s.config.capture_mode = AudioCaptureMode::Microphone;
                let _ = s.ui_tx.send(UiEvent::RecordToggle);
            }
            OverlayToolbarAction::RecordSpeaker => {
                let mut s = self.state.lock();
                s.config.capture_mode = AudioCaptureMode::SystemLoopback;
                let _ = s.ui_tx.send(UiEvent::RecordToggle);
            }
            OverlayToolbarAction::ToggleTranslate => {
                let mut s = self.state.lock();
                s.config.enable_translate = !s.config.enable_translate;
                s.save_all();
            }
            OverlayToolbarAction::ToggleS2s => {
                let mut s = self.state.lock();
                s.config.s2s.enabled = !s.config.s2s.enabled;
                s.save_all();
            }
            OverlayToolbarAction::ClearSubtitles => {
                self.state.lock().clear_live_subtitles();
            }
            OverlayToolbarAction::CopyOriginal => {
                let txt = self
                    .state
                    .lock()
                    .live_transcript
                    .segments
                    .last()
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                if !txt.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    self.state.lock().play_sound("copy_text");
                }
            }
            OverlayToolbarAction::CopyTranslated => {
                let txt = self
                    .state
                    .lock()
                    .live_transcript
                    .segments
                    .last()
                    .and_then(|s| s.translated_text.clone().or_else(|| Some(s.text.clone())))
                    .unwrap_or_default();
                if !txt.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    self.state.lock().play_sound("copy_text");
                }
            }
            OverlayToolbarAction::SwapLanguages => {
                let mut s = self.state.lock();
                if s.config.source_language != "auto" {
                    let cfg = &mut s.config;
                    std::mem::swap(&mut cfg.source_language, &mut cfg.target_language);
                    s.save_all();
                }
            }
            OverlayToolbarAction::ToggleClickThrough => {
                let mut s = self.state.lock();
                s.config.overlay.click_through = !s.config.overlay.click_through;
                s.save_all();
            }
            OverlayToolbarAction::TogglePin => {
                let mut s = self.state.lock();
                s.config.overlay.always_on_top = !s.config.overlay.always_on_top;
                s.save_all();
            }
            OverlayToolbarAction::LockPosition => {
                let mut s = self.state.lock();
                s.config.overlay.lock_position = !s.config.overlay.lock_position;
                s.save_all();
            }
            OverlayToolbarAction::OpenMainWindow => {
                let _ = self.state.lock().ui_tx.send(UiEvent::ShowMainWindow);
            }
            OverlayToolbarAction::OpenSettings => {
                let _ = self
                    .state
                    .lock()
                    .ui_tx
                    .send(UiEvent::OpenSettingsSection(SettingsSection::Overlays));
            }
            OverlayToolbarAction::HideOverlay => {
                // Close ALL other overlay windows first, then close THIS toolbar window directly!
                let others = {
                    let mut s = self.state.lock();
                    s.overlay_toolbar_win = None;
                    [
                        s.combined_overlay_win.take(),
                        s.source_overlay_win.take(),
                        s.translated_overlay_win.take(),
                        s.overlay_ctx_win.take(),
                        s.dropdown_popup_win.take(),
                    ]
                };
                for h in others.into_iter().flatten() {
                    let _ = h.update(cx, |_, w, _| w.remove_window());
                }
                window.remove_window();
                return;
            }
            OverlayToolbarAction::RunCustomTask { task_id } => {
                let _ = self
                    .state
                    .lock()
                    .ui_tx
                    .send(UiEvent::RunCustomTask(task_id.clone()));
            }
        }
        cx.notify();
    }
}

impl Render for OverlayToolbarWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            mode,
            overlay_cfg,
            toolbar_items,
            is_recording,
            capture_mode,
            src_code,
            tgt_code,
            src_langs,
            tgt_langs,
            s2s_on,
        ) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.overlay_mode,
                s.config.overlay.clone(),
                s.overlay_toolbar.clone(),
                s.is_recording,
                s.config.capture_mode,
                s.config.source_language.clone(),
                s.config.target_language.clone(),
                s.source_languages_for_active_asr(),
                s.target_languages_for_active_translator(),
                s.config.s2s.enabled,
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        let src_short = src_code.to_uppercase();
        let tgt_short = tgt_code.to_uppercase();

        let src_opts: Vec<DropdownOption> = src_langs
            .iter()
            .map(|l| {
                DropdownOption::with_sub(
                    l.code.clone(),
                    l.name.clone(),
                    l.code.to_uppercase(),
                    l.code.eq_ignore_ascii_case(&src_code),
                )
            })
            .collect();
        let tgt_opts: Vec<DropdownOption> = tgt_langs
            .iter()
            .map(|l| {
                DropdownOption::with_sub(
                    l.code.clone(),
                    l.name.clone(),
                    l.code.to_uppercase(),
                    l.code.eq_ignore_ascii_case(&tgt_code),
                )
            })
            .collect();

        let mut container = div()
            .id("overlay-tb-root")
            .size_full()
            .rounded(px(8.0))
            .bg(rgba(0x1b1b1ef4))
            .border_1()
            .border_color(t.border_control)
            .px(px(6.0))
            .py(px(5.0))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(4.0))
            .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                let mut s = this.state.lock();
                s.overlay_tb_hovered = *hovered;
                if *hovered {
                    s.overlay_last_hover_at = Some(Instant::now());
                }
            }));

        let mut rendered_rows = 0usize;
        for row_num in 1u8..=4u8 {
            let row_items: Vec<&OverlayToolbarItem> = toolbar_items
                .iter()
                .filter(|it| it.enabled && it.row == row_num)
                .collect();
            if row_items.is_empty() {
                continue;
            }
            if rendered_rows > 0 {
                container = container.child(div().w_full().h(px(1.0)).bg(t.border_subtle));
            }
            rendered_rows += 1;

            let mut r = div().flex().items_center().gap(px(4.0));
            // On Row 1, group consecutive leading compact icon buttons inside a sleek dark pill capsule
            // (matching the Screen Translate compact overlay bar).
            let mut idx = 0usize;
            while idx < row_items.len() {
                let it = row_items[idx];
                if row_num == 1
                    && idx == 0
                    && !it.show_text
                    && !matches!(
                        it.action,
                        OverlayToolbarAction::FlexibleSpacer
                            | OverlayToolbarAction::DividerLine
                            | OverlayToolbarAction::SourceLanguage
                            | OverlayToolbarAction::TargetLanguage
                            | OverlayToolbarAction::ModeSwitch
                    )
                {
                    let mut group_end = idx;
                    while group_end < row_items.len() {
                        let g = row_items[group_end];
                        if !g.show_text
                            && !matches!(
                                g.action,
                                OverlayToolbarAction::FlexibleSpacer
                                    | OverlayToolbarAction::DividerLine
                                    | OverlayToolbarAction::SourceLanguage
                                    | OverlayToolbarAction::TargetLanguage
                                    | OverlayToolbarAction::ModeSwitch
                            )
                        {
                            group_end += 1;
                        } else {
                            break;
                        }
                    }
                    if group_end - idx >= 2 {
                        let mut capsule = div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .p(px(2.0))
                            .rounded(px(6.0))
                            .bg(rgba(0x141417cc))
                            .border_1()
                            .border_color(t.border_subtle);
                        for g in &row_items[idx..group_end] {
                            let active = match &g.action {
                                OverlayToolbarAction::RecordMic => {
                                    is_recording && capture_mode == AudioCaptureMode::Microphone
                                }
                                OverlayToolbarAction::RecordSpeaker => {
                                    is_recording && capture_mode == AudioCaptureMode::SystemLoopback
                                }
                                OverlayToolbarAction::ToggleS2s => s2s_on,
                                OverlayToolbarAction::TogglePin => overlay_cfg.always_on_top,
                                OverlayToolbarAction::ToggleClickThrough => {
                                    overlay_cfg.click_through
                                }
                                OverlayToolbarAction::LockPosition => overlay_cfg.lock_position,
                                _ => false,
                            };
                            let bg_col = if !g.bg_color_hex.is_empty() {
                                parse_hex_color(&g.bg_color_hex, rgba(0x00000000))
                            } else if active {
                                t.accent
                            } else {
                                rgba(0x00000000)
                            };
                            let fg_col = if !g.fg_color_hex.is_empty() {
                                parse_hex_color(&g.fg_color_hex, t.text_primary)
                            } else if active {
                                t.accent_text
                            } else {
                                t.text_primary
                            };
                            let action = g.action.clone();
                            let tip = g.label.clone();
                            let btn = div()
                                .id(SharedString::from(format!("ftb-{}", g.id)))
                                .w(px(26.0))
                                .h(px(24.0))
                                .rounded(px(4.0))
                                .bg(bg_col)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| {
                                    if active {
                                        s.bg(t.accent_hover)
                                    } else {
                                        s.bg(t.bg_control_hover)
                                    }
                                })
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, win, cx| {
                                    this.execute_action(&action, win, cx);
                                }))
                                .child(fluent_icon(&g.icon, 13.0, fg_col));
                            capsule = capsule.child(with_fluent_tooltip(btn, t, tip, false));
                        }
                        r = r.child(capsule);
                        idx = group_end;
                        continue;
                    }
                }
                idx += 1;
                match &it.action {
                    OverlayToolbarAction::FlexibleSpacer => {
                        r = r.child(div().flex_1());
                    }
                    OverlayToolbarAction::DividerLine => {
                        r = r.child(div().w(px(1.0)).h(px(18.0)).mx(px(2.0)).bg(t.border_control));
                    }
                    OverlayToolbarAction::SourceLanguage => {
                        let opts = src_opts.clone();
                        r = r.child(
                            combo_trigger(t, src_short.clone(), false)
                                .id(SharedString::from(format!("ftb-src-cb-{}", it.id)))
                                .w(px(88.0))
                                .h(px(26.0))
                                .px(px(8.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    210.0,
                                                ),
                                                width: 210.0,
                                                max_height: 280.0,
                                                searchable: true,
                                                options: opts.clone(),
                                                on_select: Arc::new(move |code| {
                                                    let mut s = st_cb.lock();
                                                    s.config.source_language = code;
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        );
                    }
                    OverlayToolbarAction::TargetLanguage => {
                        let opts = tgt_opts.clone();
                        r = r.child(
                            combo_trigger(t, tgt_short.clone(), false)
                                .id(SharedString::from(format!("ftb-tgt-cb-{}", it.id)))
                                .w(px(88.0))
                                .h(px(26.0))
                                .px(px(8.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    210.0,
                                                ),
                                                width: 210.0,
                                                max_height: 280.0,
                                                searchable: true,
                                                options: opts.clone(),
                                                on_select: Arc::new(move |code| {
                                                    let mut s = st_cb.lock();
                                                    s.config.target_language = code;
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        );
                    }
                    _ => {
                        let active = match &it.action {
                            OverlayToolbarAction::ModeSwitch => true,
                            OverlayToolbarAction::RecordMic => {
                                is_recording && capture_mode == AudioCaptureMode::Microphone
                            }
                            OverlayToolbarAction::RecordSpeaker => {
                                is_recording && capture_mode == AudioCaptureMode::SystemLoopback
                            }
                            OverlayToolbarAction::ToggleS2s => s2s_on,
                            OverlayToolbarAction::TogglePin => overlay_cfg.always_on_top,
                            OverlayToolbarAction::ToggleClickThrough => overlay_cfg.click_through,
                            OverlayToolbarAction::LockPosition => overlay_cfg.lock_position,
                            _ => false,
                        };
                        let label_txt = match &it.action {
                            OverlayToolbarAction::ModeSwitch => match mode {
                                OverlayMode::Bilingual => "Bilingual".into(),
                                OverlayMode::Separate => "Separate".into(),
                                OverlayMode::TranscribeOnly => "Source".into(),
                                OverlayMode::TranslateOnly => "Translated".into(),
                            },
                            _ => it.label.clone(),
                        };
                        let bg_col = if !it.bg_color_hex.is_empty() {
                            parse_hex_color(&it.bg_color_hex, t.bg_control)
                        } else if active {
                            t.accent
                        } else {
                            t.bg_control
                        };
                        let fg_col = if !it.fg_color_hex.is_empty() {
                            parse_hex_color(&it.fg_color_hex, t.text_primary)
                        } else if active {
                            t.accent_text
                        } else {
                            t.text_primary
                        };
                        let action = it.action.clone();
                        let tip = it.label.clone();
                        let btn = div()
                            .id(SharedString::from(format!("ftb-{}", it.id)))
                            .h(px(26.0))
                            .when(it.show_text, |d| d.px(px(9.0)))
                            .when(!it.show_text, |d| d.w(px(26.0)))
                            .when(it.expand, |d| d.flex_1())
                            .rounded(px(5.0))
                            .bg(bg_col)
                            .border_1()
                            .border_color(if active { t.accent } else { t.border_control })
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| {
                                if active {
                                    s.bg(t.accent_hover)
                                } else {
                                    s.bg(t.bg_control_hover)
                                }
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, win, cx| {
                                this.execute_action(&action, win, cx);
                            }))
                            .child(fluent_icon(&it.icon, 13.0, fg_col))
                            .when(it.show_text, |d| {
                                d.child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_weight(if active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(fg_col)
                                        .whitespace_nowrap()
                                        .child(label_txt),
                                )
                            });
                        r = r.child(with_fluent_tooltip(btn, t, tip, false));
                    }
                }
            }
            container = container.child(r);
        }
        container
    }
}

// ---------------------------------------------------------------------------
// DETACHED RIGHT-CLICK CONTEXT MENU WINDOW (Never clipped by the overlay box!)
// ---------------------------------------------------------------------------
pub struct OverlayContextMenuWindow {
    state: Arc<Mutex<AppState>>,
    had_focus: bool,
}

impl OverlayContextMenuWindow {
    pub fn open(state: Arc<Mutex<AppState>>, screen_pos: Point<Pixels>, cx: &mut App) {
        if let Some(prev) = state.lock().overlay_ctx_win.take() {
            let _ = prev.update(cx, |_, win, _| win.remove_window());
        }

        let bounds = Bounds::new(screen_pos, size(px(250.0), px(382.0)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: true,
            show: true,
            is_movable: false,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            st.lock().overlay_ctx_win = Some(window.window_handle());
            apply_overlay_window_flags(window, true, false);
            cx.new(|cx| {
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().overlay_ctx_win = None;
                })
                .detach();
                let st_blur = Arc::clone(&st);
                cx.observe_window_activation(window, move |this: &mut OverlayContextMenuWindow, win, _| {
                    if win.is_window_active() {
                        this.had_focus = true;
                    } else if this.had_focus {
                        st_blur.lock().overlay_ctx_win = None;
                        win.remove_window();
                    }
                })
                .detach();
                OverlayContextMenuWindow {
                    state: st,
                    had_focus: false,
                }
            })
        })
        .detach();
    }
}

impl Render for OverlayContextMenuWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, ov, mode) = {
            let s = self.state.lock();
            (s.config.theme, s.config.overlay.clone(), s.config.overlay_mode)
        };
        let t = FluentTheme::from_mode(theme_mode);

        let item = |id: &'static str,
                    checked: Option<bool>,
                    label: String,
                    on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg_control_hover))
                .on_click(move |ev, win, app| on_click(ev, win, app))
                .child(div().w(px(14.0)).when(checked == Some(true), |d| {
                    d.child(fluent_icon("check", 12.0, t.accent))
                }))
                .child(div().text_xs().text_color(t.text_primary).child(label))
        };

        div()
            .size_full()
            .rounded(px(8.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .shadow_lg()
            .p(px(5.0))
            .flex()
            .flex_col()
            .gap(px(1.0))
            .on_key_down(|ev, win, _| {
                if ev.keystroke.key == "escape" {
                    win.remove_window();
                }
            })
            .child(item(
                "dctx-combined",
                Some(mode != OverlayMode::Separate),
                "Combined Mode (1 Window)".into(),
                Box::new(cx.listener(|this, _, win, cx| {
                    win.remove_window();
                    SubtitleOverlayWindow::open(this.state.clone(), OverlayMode::Bilingual, cx);
                })),
            ))
            .child(item(
                "dctx-separate",
                Some(mode == OverlayMode::Separate),
                "Separate Mode (2 Windows: Source + TL)".into(),
                Box::new(cx.listener(|this, _, win, cx| {
                    win.remove_window();
                    SubtitleOverlayWindow::open(this.state.clone(), OverlayMode::Separate, cx);
                })),
            ))
            .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
            .child(item(
                "dctx-toolbar",
                Some(ov.show_toolbar),
                "Show Floating Toolbar".into(),
                Box::new(cx.listener(|this, _, win, cx| {
                    let show = {
                        let mut s = this.state.lock();
                        s.config.overlay.show_toolbar = !s.config.overlay.show_toolbar;
                        s.save_all();
                        s.config.overlay.show_toolbar
                    };
                    if show {
                        OverlayToolbarWindow::open(this.state.clone(), None, cx);
                    } else if let Some(h) = this.state.lock().overlay_toolbar_win.take() {
                        let _ = h.update(cx, |_, w, _| w.remove_window());
                    }
                    win.remove_window();
                })),
            ))
            .child(item(
                "dctx-hover",
                Some(ov.show_controls_on_hover),
                "Show Controls on Hover".into(),
                Box::new(cx.listener(|this, _, win, _| {
                    let mut s = this.state.lock();
                    s.config.overlay.show_controls_on_hover =
                        !s.config.overlay.show_controls_on_hover;
                    s.save_all();
                    win.remove_window();
                })),
            ))
            .child(item(
                "dctx-ct",
                Some(ov.click_through),
                "Click-through (pass clicks)".into(),
                Box::new(cx.listener(|this, _, win, _| {
                    let mut s = this.state.lock();
                    s.config.overlay.click_through = !s.config.overlay.click_through;
                    s.save_all();
                    win.remove_window();
                })),
            ))
            .child(item(
                "dctx-lock",
                Some(ov.lock_position),
                "Lock Position & Size".into(),
                Box::new(cx.listener(|this, _, win, _| {
                    let mut s = this.state.lock();
                    s.config.overlay.lock_position = !s.config.overlay.lock_position;
                    s.save_all();
                    win.remove_window();
                })),
            ))
            .child(item(
                "dctx-pin",
                Some(ov.always_on_top),
                "Pinned (Always on Top)".into(),
                Box::new(cx.listener(|this, _, win, _| {
                    let mut s = this.state.lock();
                    s.config.overlay.always_on_top = !s.config.overlay.always_on_top;
                    s.save_all();
                    win.remove_window();
                })),
            ))
            .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
            .child(item(
                "dctx-idle-op",
                None,
                format!("Idle Fill Opacity ({:.0}%)  [+15%]", ov.opacity * 100.0),
                Box::new(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    let next = s.config.overlay.opacity + 0.15;
                    s.config.overlay.opacity = if next > 1.0 { 0.0 } else { next };
                    s.save_all();
                    cx.notify();
                })),
            ))
            .child(item(
                "dctx-border-op",
                None,
                format!("Border Opacity ({:.0}%)  [+20%]", ov.border_opacity * 100.0),
                Box::new(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    let next = s.config.overlay.border_opacity + 0.20;
                    s.config.overlay.border_opacity = if next > 1.0 { 0.1 } else { next };
                    s.save_all();
                    cx.notify();
                })),
            ))
            .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
            .child(item(
                "dctx-show-main",
                None,
                "Show Main Window".into(),
                Box::new(cx.listener(|this, _, win, _| {
                    let _ = this.state.lock().ui_tx.send(UiEvent::ShowMainWindow);
                    win.remove_window();
                })),
            ))
            .child(item(
                "dctx-cust-tb",
                None,
                "Customize Toolbar...".into(),
                Box::new(cx.listener(|this, _, win, _| {
                    let _ = this
                        .state
                        .lock()
                        .ui_tx
                        .send(UiEvent::OpenSettingsSection(SettingsSection::OverlayToolbar));
                    win.remove_window();
                })),
            ))
            .child(item(
                "dctx-settings",
                None,
                "Overlay Settings".into(),
                Box::new(cx.listener(|this, _, win, _| {
                    let _ = this
                        .state
                        .lock()
                        .ui_tx
                        .send(UiEvent::OpenSettingsSection(SettingsSection::Overlays));
                    win.remove_window();
                })),
            ))
            .child(item(
                "dctx-close",
                None,
                "Close Overlays".into(),
                Box::new(cx.listener(|this, _, win, cx| {
                    win.remove_window();
                    SubtitleOverlayWindow::close_all(&this.state, cx);
                    this.state.lock().set_notice(InfoSeverity::Info, "Closed subtitle overlays.");
                })),
            ))
    }
}
