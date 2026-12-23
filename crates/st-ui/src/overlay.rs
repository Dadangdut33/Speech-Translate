use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::{
    apply_overlay_window_flags, begin_native_window_drag, begin_native_window_resize,
    focus_window_async, get_cursor_screen_pos_physical, get_window_client_and_monitor_physical,
    get_window_screen_rect_logical, get_window_screen_rect_physical, hide_window_to_tray,
    set_overlay_frameless_shadow, set_window_rect_physical, show_window_no_activate,
};
use crate::state::{AppState, InfoSeverity, SettingsSection, UiEvent};
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{
    AudioCaptureMode, OverlayMode, OverlayStyleKey, OverlayToolbarAction, OverlayToolbarItem,
    SubtitleTextAlign,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TOOLBAR_WIDTH_COMPACT_LOGICAL: f32 = 544.0;
const TOOLBAR_WIDTH_WIDE_LOGICAL: f32 = 768.0;
const TOOLBAR_AUTO_COMPACT_ENTER_LOGICAL: f32 = TOOLBAR_WIDTH_WIDE_LOGICAL - 32.;
const TOOLBAR_AUTO_COMPACT_EXIT_LOGICAL: f32 = TOOLBAR_WIDTH_WIDE_LOGICAL;
const TOOLBAR_HEIGHT_LOGICAL: f32 = 78.0;
const TOOLBAR_GAP_LOGICAL: f32 = 6.0;

fn toolbar_width_logical(compact: bool) -> f32 {
    if compact {
        TOOLBAR_WIDTH_COMPACT_LOGICAL
    } else {
        TOOLBAR_WIDTH_WIDE_LOGICAL
    }
}

/// Automatically switches a floating overlay toolbar to compact mode when its owning
/// overlay window is narrow, using 32px hysteresis to prevent flickering while dragging edges.
pub fn auto_compact_for_width(overlay_width_logical: f32, prev_compact: bool) -> bool {
    if prev_compact {
        overlay_width_logical < TOOLBAR_AUTO_COMPACT_EXIT_LOGICAL
    } else {
        overlay_width_logical < TOOLBAR_AUTO_COMPACT_ENTER_LOGICAL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlaySlot {
    Combined,
    SourceOnly,
    TranslatedOnly,
}

impl OverlaySlot {
    fn overlay_handle(self, s: &AppState) -> Option<AnyWindowHandle> {
        match self {
            Self::Combined => s.combined_overlay_win,
            Self::SourceOnly => s.source_overlay_win,
            Self::TranslatedOnly => s.translated_overlay_win,
        }
    }

    fn set_overlay_handle(self, s: &mut AppState, h: Option<AnyWindowHandle>) {
        match self {
            Self::Combined => s.combined_overlay_win = h,
            Self::SourceOnly => s.source_overlay_win = h,
            Self::TranslatedOnly => s.translated_overlay_win = h,
        }
        s.notify_ui();
    }

    fn toolbar_handle(self, s: &AppState) -> Option<AnyWindowHandle> {
        match self {
            Self::Combined => s.combined_toolbar_win,
            Self::SourceOnly => s.source_toolbar_win,
            Self::TranslatedOnly => s.translated_toolbar_win,
        }
    }

    fn take_toolbar_handle(self, s: &mut AppState) -> Option<AnyWindowHandle> {
        match self {
            Self::Combined => s.combined_toolbar_win.take(),
            Self::SourceOnly => s.source_toolbar_win.take(),
            Self::TranslatedOnly => s.translated_toolbar_win.take(),
        }
    }

    fn set_toolbar_handle(self, s: &mut AppState, h: Option<AnyWindowHandle>) {
        match self {
            Self::Combined => s.combined_toolbar_win = h,
            Self::SourceOnly => s.source_toolbar_win = h,
            Self::TranslatedOnly => s.translated_toolbar_win = h,
        }
    }

    fn title_tag(self) -> &'static str {
        match self {
            Self::Combined => "Combined",
            Self::SourceOnly => "Captured",
            Self::TranslatedOnly => "Translated",
        }
    }

    pub fn style_key(self) -> OverlayStyleKey {
        match self {
            Self::Combined => OverlayStyleKey::Combined,
            Self::SourceOnly => OverlayStyleKey::SeparateSource,
            Self::TranslatedOnly => OverlayStyleKey::SeparateTranslated,
        }
    }
}

/// Computes the exact physical rect `(x, y, w, h)` for a floating toolbar anchored directly above
/// (or below if near the top of the monitor work area) its owning overlay window.
fn compute_toolbar_physical_rect(
    overlay_rect: (i32, i32, i32, i32),
    scale: f32,
    compact: bool,
    work_top: i32,
    work_left: i32,
    work_right: i32,
) -> (i32, i32, i32, i32) {
    let (ol, ot, _or, ob) = overlay_rect;
    let tb_w = (toolbar_width_logical(compact) * scale).round() as i32;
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
/// - Strictly max 2 windows in `Separate` mode (`SourceOnly` + `TranslatedOnly`), each with its OWN
///   independent floating `OverlayToolbarWindow`
/// - Uses show/hide (`ShowWindowAsync`) instead of destroy/recreate on hover to eliminate Win32
///   `window not found` hover errors and ensure zero-lag hover transitions
/// - Supports YouTube-style caption pill mode toggleable in 1 click from the toolbar or right-click menu
pub struct SubtitleOverlayWindow {
    state: Arc<Mutex<AppState>>,
    slot: OverlaySlot,
    hovered: bool,
    toolbar_visible: bool,
    last_hover_at: Option<Instant>,
    last_applied_flags: Option<(bool, bool)>,
    last_applied_shadow_disabled: Option<bool>,
    last_physical_rect: Option<(i32, i32, i32, i32)>,
    last_compact: bool,
}

impl SubtitleOverlayWindow {
    /// Opens or focuses Subtitle Overlay windows strictly enforcing:
    /// - Combined mode: max 1 window (closes Separate windows + their toolbars)
    /// - Separate mode: max 2 windows (Source + Translated, each with its own toolbar; closes Combined)
    pub fn open(state: Arc<Mutex<AppState>>, mode: OverlayMode, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, mode, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, mode: OverlayMode, cx: &mut App) {
        {
            let mut s = state.lock();
            s.config.overlay_mode = mode;
            s.notify_ui();
            s.save_all();
        }
        match mode {
            OverlayMode::Separate => {
                Self::close_slot(&state, OverlaySlot::Combined, cx);
                Self::open_or_focus_slot(state.clone(), OverlaySlot::SourceOnly, cx);
                Self::open_or_focus_slot(state, OverlaySlot::TranslatedOnly, cx);
            }
            OverlayMode::Bilingual | OverlayMode::TranscribeOnly | OverlayMode::TranslateOnly => {
                Self::close_slot(&state, OverlaySlot::SourceOnly, cx);
                Self::close_slot(&state, OverlaySlot::TranslatedOnly, cx);
                Self::open_or_focus_slot(state, OverlaySlot::Combined, cx);
            }
        }
    }

    /// Closes a single overlay slot and its dedicated floating toolbar.
    pub fn close_slot(state: &Arc<Mutex<AppState>>, slot: OverlaySlot, cx: &mut App) {
        let handles = {
            let mut s = state.lock();
            let ov = slot.overlay_handle(&s);
            slot.set_overlay_handle(&mut s, None);
            let tb = slot.take_toolbar_handle(&mut s);
            [tb, ov]
        };
        for h in handles.into_iter().flatten() {
            let _ = h.update(cx, |_, win, _| {
                win.remove_window();
            });
        }
    }

    /// Closes all overlay windows, all per-slot floating toolbars, and any open context menu / dropdown.
    pub fn close_all(state: &Arc<Mutex<AppState>>, cx: &mut App) {
        let handles = {
            let mut s = state.lock();
            [
                s.combined_toolbar_win.take(),
                s.source_toolbar_win.take(),
                s.translated_toolbar_win.take(),
                s.combined_overlay_win.take(),
                s.source_overlay_win.take(),
                s.translated_overlay_win.take(),
                s.overlay_ctx_win.take(),
                s.dropdown_popup_win.take(),
            ]
        };
        for h in handles.into_iter().flatten() {
            let _ = h.update(cx, |_, win, _| {
                win.remove_window();
            });
        }
    }

    fn open_or_focus_slot(state: Arc<Mutex<AppState>>, slot: OverlaySlot, cx: &mut App) {
        let existing = {
            let s = state.lock();
            slot.overlay_handle(&s)
        };
        if let Some(h) = existing {
            if h.update(cx, |_, win, _| focus_window_async(win)).is_ok() {
                return;
            }
        }

        let (w, h, always_on_top, click_through) = {
            let s = state.lock();
            let app_cfg = s.config.overlay.appearance_for(slot.style_key());
            (
                app_cfg.width.max(240.0),
                app_cfg.height.max(84.0),
                app_cfg.always_on_top,
                app_cfg.click_through,
            )
        };

        let mut bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        if slot == OverlaySlot::SourceOnly {
            bounds.origin.y -= px(h * 0.72 + 24.0);
        } else if slot == OverlaySlot::TranslatedOnly {
            bounds.origin.y += px(h * 0.72 + 24.0);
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
                slot.set_overlay_handle(&mut s, Some(handle));
                if let Some(r) = get_window_screen_rect_logical(window) {
                    s.overlay_win_bounds = r;
                }
            }
            apply_overlay_window_flags(window, always_on_top, click_through);

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                let st_drop = Arc::clone(&state_clone);
                cx.on_release(move |_: &mut SubtitleOverlayWindow, cx| {
                    let (tb_own, ctx_opt) = {
                        let mut s = st_drop.lock();
                        if slot
                            .overlay_handle(&s)
                            .is_some_and(|current| current != handle)
                        {
                            return;
                        }
                        slot.set_overlay_handle(&mut s, None);
                        let tb = slot.take_toolbar_handle(&mut s);
                        let no_overlays_left = s.combined_overlay_win.is_none()
                            && s.source_overlay_win.is_none()
                            && s.translated_overlay_win.is_none();
                        let ctx = if no_overlays_left {
                            s.overlay_ctx_win.take()
                        } else {
                            None
                        };
                        (tb, ctx)
                    };
                    if let Some(tb) = tb_own {
                        let _ = tb.update(cx, |_, win, _| {
                            win.remove_window();
                        });
                    }
                    if let Some(ctx) = ctx_opt {
                        let _ = ctx.update(cx, |_, win, _| {
                            win.remove_window();
                        });
                    }
                })
                .detach();

                // Fast 35ms per-slot physical tracker:
                // 1) Follows THIS overlay window's position/resize immediately -> keeps its dedicated toolbar glued
                // 2) Uses Win32 GetCursorPos over (this overlay ∪ bridge gap ∪ this toolbar) -> lag-free hover
                // 3) Shows/hides the existing toolbar window via ShowWindowAsync (never destroy/recreate on hover!)
                let st_track = Arc::clone(&state_clone);
                cx.spawn(async move |weak, cx| {
                    let mut tick: u32 = 0;
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(35))
                            .await;
                        tick = tick.wrapping_add(1);

                        let sync_res = handle.update(cx, |_, win, cx| {
                            let Some(ov_phys) = get_window_screen_rect_physical(win) else {
                                return;
                            };
                            let (work_left, work_top, work_right, scale) =
                                if let Some(m) = get_window_client_and_monitor_physical(win) {
                                    (m.work_left_px, m.work_top_px, m.work_right_px, m.scale)
                                } else {
                                    (0, 0, 3840, win.scale_factor().max(0.5))
                                };
                            let ov_w_logical =
                                (ov_phys.2 - ov_phys.0).max(1) as f32 / scale.max(0.5);
                            let prev_compact = weak
                                .update(cx, |this, _| this.last_compact)
                                .unwrap_or(false);
                            let compact_tb = auto_compact_for_width(ov_w_logical, prev_compact);
                            let (show_tb, hover_only, tb_handle_opt, popup_open) = {
                                let mut s = st_track.lock();
                                if slot == OverlaySlot::Combined || slot == OverlaySlot::SourceOnly
                                {
                                    if let Some(log_rect) = get_window_screen_rect_logical(win) {
                                        s.overlay_win_bounds = log_rect;
                                    }
                                }
                                let ap = s.config.overlay.appearance_for(slot.style_key());
                                (
                                    ap.show_toolbar,
                                    ap.show_controls_on_hover,
                                    slot.toolbar_handle(&s),
                                    s.dropdown_popup_win.is_some() || s.overlay_ctx_win.is_some(),
                                )
                            };
                            let tb_phys = compute_toolbar_physical_rect(
                                ov_phys, scale, compact_tb, work_top, work_left, work_right,
                            );

                            let (moved, compact_changed, was_visible, last_hover_at) = weak
                                .update(cx, |this, _| {
                                    let c_chg = this.last_compact != compact_tb;
                                    let changed = this.last_physical_rect != Some(ov_phys) || c_chg;
                                    this.last_physical_rect = Some(ov_phys);
                                    this.last_compact = compact_tb;
                                    (changed, c_chg, this.toolbar_visible, this.last_hover_at)
                                })
                                .unwrap_or((false, false, false, None));

                            // 1. Reposition this slot's toolbar instantly whenever this overlay moves/resizes
                            if moved {
                                if let Some(tb_h) = tb_handle_opt {
                                    let _ = tb_h.update(cx, |_, tb_win, _| {
                                        set_window_rect_physical(
                                            tb_win, tb_phys.0, tb_phys.1, tb_phys.2, tb_phys.3,
                                        );
                                        if compact_changed {
                                            tb_win.refresh();
                                        }
                                    });
                                }
                            }

                            // 2. Accurate global-cursor hover detection over (this overlay ∪ bridge ∪ this toolbar)
                            let cursor_in_zone =
                                if let Some((mx, my)) = get_cursor_screen_pos_physical() {
                                    let in_ov = mx >= ov_phys.0 - 4
                                        && mx <= ov_phys.2 + 4
                                        && my >= ov_phys.1 - 4
                                        && my <= ov_phys.3 + 4;
                                    let (tb_l, tb_t, tb_w, tb_h) = tb_phys;
                                    let tb_r = tb_l + tb_w;
                                    let tb_b = tb_t + tb_h;
                                    let bridge_top = tb_t.min(ov_phys.1) - 4;
                                    let bridge_bot = tb_b.max(ov_phys.3) + 4;
                                    let in_tb_or_bridge = was_visible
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
                            let _ = weak.update(cx, |this, cx| {
                                if effective_hover {
                                    this.last_hover_at = Some(Instant::now());
                                }
                                if this.hovered != cursor_in_zone {
                                    this.hovered = cursor_in_zone;
                                    cx.notify();
                                }
                            });

                            // 3. Enforce toolbar visibility cleanly via ShowWindowAsync / SW_HIDE
                            let want_visible = if !show_tb {
                                false
                            } else if !hover_only {
                                true
                            } else if effective_hover {
                                true
                            } else {
                                let grace_elapsed = last_hover_at
                                    .map(|t| t.elapsed() >= Duration::from_millis(200))
                                    .unwrap_or(true);
                                !grace_elapsed
                            };

                            if want_visible {
                                if let Some(tb_h) = tb_handle_opt {
                                    if !was_visible {
                                        let _ = tb_h.update(cx, |_, tb_win, _| {
                                            set_window_rect_physical(
                                                tb_win, tb_phys.0, tb_phys.1, tb_phys.2, tb_phys.3,
                                            );
                                            show_window_no_activate(tb_win);
                                        });
                                        let _ = weak.update(cx, |this, _| {
                                            this.toolbar_visible = true;
                                        });
                                    }
                                } else {
                                    OverlayToolbarWindow::open_for_slot(
                                        st_track.clone(),
                                        slot,
                                        Some(tb_phys),
                                        cx,
                                    );
                                    let _ = weak.update(cx, |this, _| {
                                        this.toolbar_visible = true;
                                    });
                                }
                            } else if was_visible {
                                if let Some(tb_h) = tb_handle_opt {
                                    let _ = tb_h.update(cx, |_, tb_win, _| {
                                        hide_window_to_tray(tb_win);
                                    });
                                }
                                let _ = weak.update(cx, |this, _| {
                                    this.toolbar_visible = false;
                                });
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

                let last_compact = auto_compact_for_width(w, false);
                SubtitleOverlayWindow {
                    state: state_clone,
                    slot,
                    hovered: false,
                    toolbar_visible: false,
                    last_hover_at: None,
                    last_applied_flags: Some((always_on_top, click_through)),
                    last_applied_shadow_disabled: None,
                    last_physical_rect: None,
                    last_compact,
                }
            })
        })
        .detach();
    }
}

impl Render for SubtitleOverlayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, overlay_cfg, mode, segments, partial_text, partial_tl, speakers) = {
            let s = self.state.lock();
            let ap = s.config.overlay.appearance_for(self.slot.style_key());
            let max_lines = ap.max_visible_lines.max(1);
            let total = s.live_transcript.segments.len();
            let keep = if s.live_partial_text.is_some() && max_lines > 1 {
                max_lines - 1
            } else {
                max_lines
            };
            let slice = s.live_transcript.segments[total.saturating_sub(keep)..].to_vec();
            (
                s.config.theme,
                ap,
                s.config.overlay_mode,
                slice,
                s.live_partial_text.clone(),
                s.live_partial_translated.clone(),
                s.live_transcript.speakers.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);

        // Only update OS window flags when they actually changed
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

        let yt_style = overlay_cfg.subtitle_style_enabled;
        // Disable OS DWM shadow & border cleanly in YouTube Subtitle Style (idle frameless floating captions!)
        let disable_os_shadow = yt_style && !self.hovered;
        if self.last_applied_shadow_disabled != Some(disable_os_shadow) {
            self.last_applied_shadow_disabled = Some(disable_os_shadow);
            set_overlay_frameless_shadow(window, disable_os_shadow);
        }
        let fill_alpha = if yt_style {
            if self.hovered { 0.22 } else { 0.0 }
        } else if self.hovered {
            overlay_cfg.hover_opacity
        } else {
            overlay_cfg.opacity
        }
        .clamp(0.0, 1.0);

        let bg_base = parse_hex_color(&overlay_cfg.background_hex, rgb(0x141414));
        let bg = Rgba {
            a: fill_alpha,
            ..bg_base
        };
        let hide_border = yt_style && overlay_cfg.subtitle_hide_border_idle && !self.hovered;
        let border_base = parse_hex_color(&overlay_cfg.border_color_hex, t.accent);
        let border_alpha = if hide_border {
            0.0
        } else {
            overlay_cfg.border_opacity.clamp(0.08, 1.0)
        };
        let border_col = Rgba {
            a: border_alpha,
            ..border_base
        };

        let text_align = overlay_cfg.subtitle_text_align;
        let tc_color = parse_hex_color(&overlay_cfg.text_color_hex, rgb(0xffffff));
        let tl_color = parse_hex_color(&overlay_cfg.translated_color_hex, t.accent);
        let pill_base = parse_hex_color(&overlay_cfg.subtitle_pill_bg_hex, rgb(0x080808));
        let pill_bg = Rgba {
            a: overlay_cfg.subtitle_pill_opacity.clamp(0.15, 1.0),
            ..pill_base
        };
        let pill_rad = overlay_cfg.subtitle_pill_radius.clamp(0.0, 16.0);
        let font_sz = if yt_style {
            (overlay_cfg.font_size * overlay_cfg.subtitle_font_scale.clamp(0.8, 2.0))
                .clamp(14.0, 48.0)
        } else {
            overlay_cfg.font_size
        };

        let empty_hint = match self.slot {
            OverlaySlot::SourceOnly => {
                "Original subtitles · Drag edges to resize · Right-click for menu"
            }
            OverlaySlot::TranslatedOnly => {
                "Translated subtitles · Drag edges to resize · Right-click for menu"
            }
            OverlaySlot::Combined => {
                "Live subtitles appear here · Drag edges to resize · Right-click for options"
            }
        };

        let mut lines = div()
            .flex()
            .flex_col()
            .gap(px(if yt_style { 4.0 } else { 6.0 }))
            .flex_1()
            .overflow_hidden()
            .when(yt_style, |d| d.justify_end())
            .map(|d| match text_align {
                SubtitleTextAlign::Left => d.items_start(),
                SubtitleTextAlign::Center => d.items_center(),
                SubtitleTextAlign::Right => d.items_end(),
            });

        if segments.is_empty() && partial_text.is_none() {
            let hint_el = div()
                .text_sm()
                .text_color(rgba(0xffffffcc))
                .child(empty_hint);
            if yt_style {
                lines = lines.child(
                    div()
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(px(pill_rad))
                        .bg(pill_bg)
                        .child(hint_el),
                );
            } else {
                lines = lines.child(hint_el);
            }
        } else {
            for seg in segments {
                let speaker_badge = seg.speaker_id.as_ref().and_then(|sid| {
                    if !overlay_cfg.show_speaker_badges {
                        return None;
                    }
                    let sp = speakers.iter().find(|x| &x.id == sid);
                    let name = sp
                        .map(|x| x.display_name.clone())
                        .unwrap_or_else(|| sid.clone());
                    let color = sp
                        .map(|x| parse_hex_color(&x.color_hex, t.accent))
                        .unwrap_or(t.accent);
                    Some(badge(Rgba { a: 0.25, ..color }, color, name))
                });
                let mut row = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .map(|d| match text_align {
                        SubtitleTextAlign::Left => d.items_start(),
                        SubtitleTextAlign::Center => d.items_center(),
                        SubtitleTextAlign::Right => d.items_end(),
                    });
                if let Some(input) = seg.input_label() {
                    row = row.child(badge(t.accent.opacity(0.18), t.accent, input));
                }
                if show_orig {
                    let mut tc_line = div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(yt_style, |d| {
                            d.px(px(12.0)).py(px(3.0)).rounded(px(pill_rad)).bg(pill_bg)
                        });
                    if let Some(b) = speaker_badge {
                        tc_line = tc_line.child(b);
                    }
                    tc_line = tc_line.child(
                        div()
                            .text_size(px(font_sz))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tc_color)
                            .child(st_core::wrap_words(
                                &seg.text,
                                overlay_cfg.max_words_per_line,
                            )),
                    );
                    row = row.child(tc_line);
                }
                if show_tl {
                    if let Some(tl) = seg.translated_text {
                        if !tl.trim().is_empty() {
                            row = row.child(
                                div()
                                    .when(yt_style, |d| {
                                        d.px(px(12.0)).py(px(3.0)).rounded(px(pill_rad)).bg(pill_bg)
                                    })
                                    .child(
                                        div()
                                            .text_size(px((font_sz - 1.0).max(12.0)))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(tl_color)
                                            .child(st_core::wrap_words(
                                                &tl,
                                                overlay_cfg.max_words_per_line,
                                            )),
                                    ),
                            );
                        }
                    }
                }
                lines = lines.child(row);
            }
            if let Some(p_txt) = partial_text {
                if !p_txt.trim().is_empty() {
                    let mut p_row =
                        div().flex().flex_col().gap(px(2.0)).opacity(0.88).map(
                            |d| match text_align {
                                SubtitleTextAlign::Left => d.items_start(),
                                SubtitleTextAlign::Center => d.items_center(),
                                SubtitleTextAlign::Right => d.items_end(),
                            },
                        );
                    if show_orig {
                        p_row = p_row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .when(yt_style, |d| {
                                    d.px(px(12.0)).py(px(3.0)).rounded(px(pill_rad)).bg(pill_bg)
                                })
                                .child(div().w(px(6.0)).h(px(6.0)).rounded(px(999.0)).bg(t.accent))
                                .child(
                                    div()
                                        .text_size(px(font_sz))
                                        .font_weight(FontWeight::MEDIUM)
                                        .italic()
                                        .text_color(tc_color)
                                        .child(st_core::wrap_words(
                                            &p_txt,
                                            overlay_cfg.max_words_per_line,
                                        )),
                                ),
                        );
                    }
                    if show_tl {
                        if let Some(ptl) = partial_tl {
                            if !ptl.trim().is_empty() {
                                p_row = p_row.child(
                                    div()
                                        .when(yt_style, |d| {
                                            d.px(px(12.0))
                                                .py(px(3.0))
                                                .rounded(px(pill_rad))
                                                .bg(pill_bg)
                                        })
                                        .child(
                                            div()
                                                .text_size(px((font_sz - 1.0).max(12.0)))
                                                .italic()
                                                .text_color(tl_color)
                                                .child(st_core::wrap_words(
                                                    &ptl,
                                                    overlay_cfg.max_words_per_line,
                                                )),
                                        ),
                                );
                            }
                        }
                    }
                    lines = lines.child(p_row);
                }
            }
        }

        let locked = overlay_cfg.lock_position;
        let slot = self.slot;

        div()
            .id(SharedString::from(format!("overlay-glass-{slot:?}")))
            .relative()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .when(!hide_border, |d| {
                d.rounded(px(8.0)).border_2().border_color(border_col)
            })
            .when(hide_border, |d| d.rounded(px(0.0)).border_0())
            .bg(bg)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                if *hovered {
                    this.last_hover_at = Some(Instant::now());
                }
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
                        let _ = h.update(cx, |_, w, _| {
                            w.remove_window();
                        });
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    let screen_pt =
                        if let Some((wx, wy, _, _)) = get_window_screen_rect_logical(window) {
                            point(px(wx) + ev.position.x, px(wy) + ev.position.y)
                        } else {
                            let wb = window.bounds();
                            point(wb.origin.x + ev.position.x, wb.origin.y + ev.position.y)
                        };
                    OverlayContextMenuWindow::open(this.state.clone(), slot, screen_pt, window, cx);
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
                d.child(
                    resize_edge_zone("rsz-t", ResizeEdge::Top, CursorStyle::ResizeUpDown)
                        .top_0()
                        .left(px(8.0))
                        .right(px(8.0))
                        .h(px(6.0)),
                )
                .child(
                    resize_edge_zone("rsz-b", ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
                        .bottom_0()
                        .left(px(8.0))
                        .right(px(8.0))
                        .h(px(6.0)),
                )
                .child(
                    resize_edge_zone("rsz-l", ResizeEdge::Left, CursorStyle::ResizeLeftRight)
                        .left_0()
                        .top(px(8.0))
                        .bottom(px(8.0))
                        .w(px(6.0)),
                )
                .child(
                    resize_edge_zone("rsz-r", ResizeEdge::Right, CursorStyle::ResizeLeftRight)
                        .right_0()
                        .top(px(8.0))
                        .bottom(px(8.0))
                        .w(px(6.0)),
                )
                .child(
                    resize_edge_zone(
                        "rsz-tl",
                        ResizeEdge::TopLeft,
                        CursorStyle::ResizeUpLeftDownRight,
                    )
                    .top_0()
                    .left_0()
                    .w(px(10.0))
                    .h(px(10.0)),
                )
                .child(
                    resize_edge_zone(
                        "rsz-tr",
                        ResizeEdge::TopRight,
                        CursorStyle::ResizeUpRightDownLeft,
                    )
                    .top_0()
                    .right_0()
                    .w(px(10.0))
                    .h(px(10.0)),
                )
                .child(
                    resize_edge_zone(
                        "rsz-bl",
                        ResizeEdge::BottomLeft,
                        CursorStyle::ResizeUpRightDownLeft,
                    )
                    .bottom_0()
                    .left_0()
                    .w(px(10.0))
                    .h(px(10.0)),
                )
                .child(
                    resize_edge_zone(
                        "rsz-br",
                        ResizeEdge::BottomRight,
                        CursorStyle::ResizeUpLeftDownRight,
                    )
                    .bottom_0()
                    .right_0()
                    .w(px(10.0))
                    .h(px(10.0)),
                )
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
// PER-SLOT COMPACT DETACHED FLOATING OVERLAY TOOLBAR WINDOW
// Mode selector capsule + Cyan "Run / Stop" CTA + Audio Device + Flag Language ComboBoxes!
// ---------------------------------------------------------------------------
pub struct OverlayToolbarWindow {
    state: Arc<Mutex<AppState>>,
    slot: OverlaySlot,
}

impl OverlayToolbarWindow {
    /// Opens/shows toolbars for all active overlay slots (Separate mode = Source + Translated; Combined = Combined).
    pub fn open(
        state: Arc<Mutex<AppState>>,
        physical_rect: Option<(i32, i32, i32, i32)>,
        cx: &mut App,
    ) {
        cx.defer(move |cx| {
            Self::open_now(state, physical_rect, cx);
        });
    }

    fn open_now(
        state: Arc<Mutex<AppState>>,
        physical_rect: Option<(i32, i32, i32, i32)>,
        cx: &mut App,
    ) {
        let open_slots = {
            let s = state.lock();
            if s.config.overlay_mode == OverlayMode::Separate
                || s.source_overlay_win.is_some()
                || s.translated_overlay_win.is_some()
            {
                vec![OverlaySlot::SourceOnly, OverlaySlot::TranslatedOnly]
            } else {
                vec![OverlaySlot::Combined]
            }
        };
        for slot in open_slots {
            Self::open_for_slot(state.clone(), slot, physical_rect, cx);
        }
    }

    pub fn open_for_slot(
        state: Arc<Mutex<AppState>>,
        slot: OverlaySlot,
        physical_rect: Option<(i32, i32, i32, i32)>,
        cx: &mut App,
    ) {
        if let Some(existing) = slot.toolbar_handle(&state.lock()) {
            let ok = existing.update(cx, |_, win, _| {
                if let Some((px_x, px_y, px_w, px_h)) = physical_rect {
                    set_window_rect_physical(win, px_x, px_y, px_w, px_h);
                }
                show_window_no_activate(win);
            });
            if ok.is_ok() {
                return;
            }
            slot.set_toolbar_handle(&mut state.lock(), None);
        }

        let (ox, oy, compact_tb) = {
            let s = state.lock();
            let ap = s.config.overlay.appearance_for(slot.style_key());
            let auto_c = if let Some((_, _, pw, _)) = physical_rect {
                // Toolbar rect width tells us whether caller requested compact
                pw < ((TOOLBAR_WIDTH_WIDE_LOGICAL - 40.0) as i32)
            } else {
                auto_compact_for_width(ap.width, false)
            };
            (s.overlay_win_bounds.0, s.overlay_win_bounds.1, auto_c)
        };
        let tb_w = toolbar_width_logical(compact_tb);
        let tb_y = oy - TOOLBAR_HEIGHT_LOGICAL - TOOLBAR_GAP_LOGICAL;
        let bounds = Bounds::new(
            point(px(ox), px(tb_y)),
            size(px(tb_w), px(TOOLBAR_HEIGHT_LOGICAL)),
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
            slot.set_toolbar_handle(&mut st.lock(), Some(tb_handle));
            apply_overlay_window_flags(window, true, false);
            if let Some((px_x, px_y, px_w, px_h)) = physical_rect {
                set_window_rect_physical(window, px_x, px_y, px_w, px_h);
            }
            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_: &mut OverlayToolbarWindow, _| {
                    let mut s = st_drop.lock();
                    if slot
                        .toolbar_handle(&s)
                        .is_some_and(|current| current != tb_handle)
                    {
                        return;
                    }
                    slot.set_toolbar_handle(&mut s, None);
                    s.overlay_tb_hovered = false;
                })
                .detach();
                cx.spawn(async move |weak, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(180))
                            .await;
                        if weak.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    }
                })
                .detach();
                OverlayToolbarWindow { state: st, slot }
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
            | OverlayToolbarAction::AudioDevice
            | OverlayToolbarAction::SourceLanguage
            | OverlayToolbarAction::TargetLanguage => {}
            OverlayToolbarAction::RunTask => {
                let s = self.state.lock();
                let _ = s.ui_tx.send(UiEvent::CapturePressed(s.config.capture_mode));
            }
            mode @ (OverlayToolbarAction::RecordMic
            | OverlayToolbarAction::RecordSpeaker
            | OverlayToolbarAction::RecordBoth) => {
                let mut s = self.state.lock();
                if s.is_recording {
                    return;
                }
                s.config.capture_mode = match mode {
                    OverlayToolbarAction::RecordMic => AudioCaptureMode::Microphone,
                    OverlayToolbarAction::RecordSpeaker => AudioCaptureMode::SystemLoopback,
                    _ => AudioCaptureMode::Both,
                };
                s.mark_save_dirty();
                s.notify_ui();
            }
            OverlayToolbarAction::ToggleSubtitleStyle => {
                let mut s = self.state.lock();
                s.config
                    .overlay
                    .update_appearance(self.slot.style_key(), |a| {
                        a.subtitle_style_enabled = !a.subtitle_style_enabled;
                    });
                s.save_all();
            }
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
            OverlayToolbarAction::SwapLanguages => self.state.lock().swap_languages(),
            OverlayToolbarAction::ToggleClickThrough => {
                let mut s = self.state.lock();
                s.config
                    .overlay
                    .update_appearance(self.slot.style_key(), |a| {
                        a.click_through = !a.click_through;
                    });
                s.save_all();
            }
            OverlayToolbarAction::TogglePin => {
                let mut s = self.state.lock();
                s.config
                    .overlay
                    .update_appearance(self.slot.style_key(), |a| {
                        a.always_on_top = !a.always_on_top;
                    });
                s.save_all();
            }
            OverlayToolbarAction::LockPosition => {
                let mut s = self.state.lock();
                s.config
                    .overlay
                    .update_appearance(self.slot.style_key(), |a| {
                        a.lock_position = !a.lock_position;
                    });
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
                // Close THIS slot's overlay window AND close THIS toolbar window cleanly outside on_click!
                let slot = self.slot;
                let ov_handle = {
                    let mut s = self.state.lock();
                    slot.set_toolbar_handle(&mut s, None);
                    let ov = slot.overlay_handle(&s);
                    slot.set_overlay_handle(&mut s, None);
                    ov
                };
                if let Some(h) = ov_handle {
                    cx.defer(move |cx| {
                        let _ = h.update(cx, |_, w, _| {
                            w.remove_window();
                        });
                    });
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            mode,
            overlay_cfg,
            toolbar_items,
            is_recording,
            capture_mode,
            src_code,
            tgt_code,
            src_compact,
            tgt_compact,
            src_full,
            tgt_full,
            show_flags,
            show_codes,
            src_langs,
            tgt_langs,
            dev_label,
            dev_opts,
            s2s_on,
        ) = {
            let s = self.state.lock();
            let cm = s.config.capture_mode;
            let (dl, do_) = s.audio_device_dropdown(cm);
            (
                s.config.theme,
                s.config.overlay_mode,
                s.config.overlay.appearance_for(self.slot.style_key()),
                s.overlay_toolbar.clone(),
                s.is_recording,
                cm,
                s.config.source_language.clone(),
                s.config.target_language.clone(),
                s.language_compact_display(&s.config.source_language),
                s.language_compact_display(&s.config.target_language),
                s.language_display(&s.config.source_language),
                s.language_display(&s.config.target_language),
                s.config.show_language_flags,
                s.config.show_language_codes,
                s.source_languages_for_active_asr(),
                s.target_languages_for_active_translator(),
                dl,
                do_,
                s.config.s2s.enabled,
            )
        };
        let is_compact =
            f32::from(window.viewport_size().width) < TOOLBAR_AUTO_COMPACT_ENTER_LOGICAL;
        let t = FluentTheme::from_mode(theme_mode);
        let slot = self.slot;

        let src_opts: Vec<DropdownOption> = src_langs
            .iter()
            .map(|l| {
                DropdownOption::language(
                    l.code.clone(),
                    l.name.clone(),
                    show_flags,
                    show_codes,
                    l.code.eq_ignore_ascii_case(&src_code),
                )
            })
            .collect();
        let tgt_opts: Vec<DropdownOption> = tgt_langs
            .iter()
            .map(|l| {
                DropdownOption::language(
                    l.code.clone(),
                    l.name.clone(),
                    show_flags,
                    show_codes,
                    l.code.eq_ignore_ascii_case(&tgt_code),
                )
            })
            .collect();

        // Mode selector capsule groups all capture inputs
        let is_mode_selector = |it: &OverlayToolbarItem| {
            matches!(
                it.action,
                OverlayToolbarAction::RecordMic
                    | OverlayToolbarAction::RecordSpeaker
                    | OverlayToolbarAction::RecordBoth
            )
        };

        let mut container = div()
            .id(SharedString::from(format!("overlay-tb-root-{slot:?}")))
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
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
            let mut idx = 0usize;
            while idx < row_items.len() {
                let it = row_items[idx];
                // Group all inputs into the sleek mode-selector capsule (icon-only in compact, labeled in non-compact)
                if row_num == 1 && is_mode_selector(it) {
                    let mut group_end = idx;
                    while group_end < row_items.len() && is_mode_selector(row_items[group_end]) {
                        group_end += 1;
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
                                    capture_mode == AudioCaptureMode::Microphone
                                }
                                OverlayToolbarAction::RecordBoth => {
                                    capture_mode == AudioCaptureMode::Both
                                }
                                OverlayToolbarAction::RecordSpeaker => {
                                    capture_mode == AudioCaptureMode::SystemLoopback
                                }
                                _ => false,
                            };
                            let bg_col = if active { t.accent } else { rgba(0x00000000) };
                            let fg_col = if active {
                                t.accent_text
                            } else {
                                t.text_primary
                            };
                            let action = g.action.clone();
                            let short_lbl: String = match &g.action {
                                OverlayToolbarAction::RecordMic => "Mic".into(),
                                OverlayToolbarAction::RecordSpeaker => "Speaker".into(),
                                OverlayToolbarAction::RecordBoth => "Both".into(),
                                _ => g.label.clone(),
                            };
                            let tip: String = match &g.action {
                                OverlayToolbarAction::RecordBoth => {
                                    "Select microphone and system audio, then press Start".into()
                                }
                                OverlayToolbarAction::RecordMic => {
                                    "Select Microphone capture mode (use Start button to begin)"
                                        .into()
                                }
                                OverlayToolbarAction::RecordSpeaker => {
                                    "Select System Audio capture mode (use Start button to begin)"
                                        .into()
                                }
                                _ => g.label.clone(),
                            };
                            let show_lbl = !is_compact && g.show_text;
                            let btn = div()
                                .id(SharedString::from(format!("ftb-{slot:?}-{}", g.id)))
                                .when(!show_lbl, |d| d.w(px(28.0)))
                                .when(show_lbl, |d| d.px(px(10.0)))
                                .h(px(24.0))
                                .rounded(px(4.0))
                                .bg(bg_col)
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
                                .child(fluent_icon(&g.icon, 13.0, fg_col))
                                .when(show_lbl, |d| {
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
                                            .child(short_lbl),
                                    )
                                });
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
                        r = r.child(
                            div()
                                .w(px(1.0))
                                .h(px(18.0))
                                .mx(px(2.0))
                                .bg(t.border_control),
                        );
                    }
                    OverlayToolbarAction::AudioDevice => {
                        let opts = dev_opts.clone();
                        let dev_icon = if capture_mode == AudioCaptureMode::Both {
                            "mic-speaker"
                        } else if capture_mode == AudioCaptureMode::Microphone {
                            "mic"
                        } else {
                            "speaker"
                        };
                        let cm = capture_mode;
                        r = r.child(
                            combo_trigger_with_leading(
                                t,
                                Some(fluent_icon(dev_icon, 12.0, t.accent).into_any_element()),
                                dev_label.clone(),
                                false,
                            )
                            .id(SharedString::from(format!("ftb-{slot:?}-dev-{}", it.id)))
                            .w(px(if is_compact { 114.0 } else { 150.0 }))
                            .h(px(26.0))
                            .px(px(6.0))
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
                                                250.0,
                                            ),
                                            width: 250.0,
                                            max_height: 240.0,
                                            searchable: true,
                                            options: opts.clone(),
                                            on_select: Arc::new(move |val| {
                                                st_cb.lock().set_preferred_audio_device(cm, &val);
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                        );
                    }
                    OverlayToolbarAction::SourceLanguage => {
                        let opts = src_opts.clone();
                        let trig_lbl = if is_compact {
                            src_compact.clone()
                        } else {
                            src_full.clone()
                        };
                        r = r.child(
                            combo_trigger_with_flag(
                                t,
                                if show_flags {
                                    Some(src_code.as_str())
                                } else {
                                    None
                                },
                                trig_lbl,
                                false,
                            )
                            .id(SharedString::from(format!("ftb-{slot:?}-src-{}", it.id)))
                            .w(px(if is_compact { 86.0 } else { 156.0 }))
                            .h(px(26.0))
                            .px(px(if is_compact { 6.0 } else { 8.0 }))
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
                                                220.0,
                                            ),
                                            width: 220.0,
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
                        let trig_lbl = if is_compact {
                            tgt_compact.clone()
                        } else {
                            tgt_full.clone()
                        };
                        r = r.child(
                            combo_trigger_with_flag(
                                t,
                                if show_flags {
                                    Some(tgt_code.as_str())
                                } else {
                                    None
                                },
                                trig_lbl,
                                false,
                            )
                            .id(SharedString::from(format!("ftb-{slot:?}-tgt-{}", it.id)))
                            .w(px(if is_compact { 86.0 } else { 156.0 }))
                            .h(px(26.0))
                            .px(px(if is_compact { 6.0 } else { 8.0 }))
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
                                                220.0,
                                            ),
                                            width: 220.0,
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
                        let is_run_cta = matches!(it.action, OverlayToolbarAction::RunTask);
                        let active = match &it.action {
                            OverlayToolbarAction::RunTask => true,
                            OverlayToolbarAction::RecordMic => {
                                capture_mode == AudioCaptureMode::Microphone
                            }
                            OverlayToolbarAction::RecordBoth => {
                                capture_mode == AudioCaptureMode::Both
                            }
                            OverlayToolbarAction::RecordSpeaker => {
                                capture_mode == AudioCaptureMode::SystemLoopback
                            }
                            OverlayToolbarAction::ToggleSubtitleStyle => {
                                overlay_cfg.subtitle_style_enabled
                            }
                            OverlayToolbarAction::ToggleS2s => s2s_on,
                            OverlayToolbarAction::TogglePin => overlay_cfg.always_on_top,
                            OverlayToolbarAction::ToggleClickThrough => overlay_cfg.click_through,
                            OverlayToolbarAction::LockPosition => overlay_cfg.lock_position,
                            _ => false,
                        };
                        let label_txt = match &it.action {
                            OverlayToolbarAction::RunTask => {
                                if capture_mode == AudioCaptureMode::Both {
                                    if is_recording {
                                        "Stop Both".into()
                                    } else {
                                        "Start Both".into()
                                    }
                                } else if is_recording {
                                    if capture_mode == AudioCaptureMode::Microphone {
                                        "Stop Mic".into()
                                    } else {
                                        "Stop Speaker".into()
                                    }
                                } else if capture_mode == AudioCaptureMode::Microphone {
                                    "Start Mic".into()
                                } else {
                                    "Start Speaker".into()
                                }
                            }
                            OverlayToolbarAction::ModeSwitch => match mode {
                                OverlayMode::Bilingual => "Bilingual".into(),
                                OverlayMode::Separate => "Separate".into(),
                                OverlayMode::TranscribeOnly => "Source".into(),
                                OverlayMode::TranslateOnly => "Translated".into(),
                            },
                            _ => it.label.clone(),
                        };
                        let icon_name = if is_run_cta {
                            if is_recording { "stop" } else { "play" }
                        } else {
                            it.icon.as_str()
                        };
                        let bg_col = if !it.bg_color_hex.is_empty() {
                            parse_hex_color(&it.bg_color_hex, t.bg_control)
                        } else if is_run_cta && is_recording {
                            t.danger
                        } else if active {
                            t.accent
                        } else {
                            t.bg_control
                        };
                        let fg_col = if !it.fg_color_hex.is_empty() {
                            parse_hex_color(&it.fg_color_hex, t.text_primary)
                        } else if is_run_cta && is_recording {
                            rgb(0xffffff)
                        } else if active {
                            t.accent_text
                        } else {
                            t.text_primary
                        };
                        let action = it.action.clone();
                        let tip = if is_run_cta {
                            if is_recording {
                                "Stop active live transcription".into()
                            } else {
                                format!("Start live transcription ({label_txt})")
                            }
                        } else {
                            it.label.clone()
                        };
                        let btn = div()
                            .id(SharedString::from(format!("ftb-{slot:?}-{}", it.id)))
                            .h(px(26.0))
                            .when(it.show_text || is_run_cta, |d| d.px(px(10.0)))
                            .when(!it.show_text && !is_run_cta, |d| d.w(px(26.0)))
                            .when(it.expand, |d| d.flex_1())
                            .rounded(px(5.0))
                            .bg(bg_col)
                            .border_1()
                            .border_color(if is_run_cta && is_recording {
                                t.danger
                            } else if active {
                                t.accent
                            } else {
                                t.border_control
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| {
                                if is_run_cta && is_recording {
                                    s.bg(t.danger)
                                } else if active {
                                    s.bg(t.accent_hover)
                                } else {
                                    s.bg(t.bg_control_hover)
                                }
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, win, cx| {
                                this.execute_action(&action, win, cx);
                            }))
                            .child(fluent_icon(icon_name, 13.0, fg_col))
                            .when(it.show_text || is_run_cta, |d| {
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
    slot: OverlaySlot,
    had_focus: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl OverlayContextMenuWindow {
    pub fn open(
        state: Arc<Mutex<AppState>>,
        slot: OverlaySlot,
        screen_pos: Point<Pixels>,
        window: &Window,
        cx: &mut App,
    ) {
        let mut work = window
            .display(cx)
            .map(|d| d.bounds())
            .unwrap_or_else(|| window.bounds());
        let mut physical_scale = None;
        if let Some(m) = get_window_client_and_monitor_physical(window) {
            let to_px = |v: i32| px(v as f32 / m.scale);
            work = Bounds::new(
                point(to_px(m.work_left_px), to_px(m.work_top_px)),
                size(
                    to_px(m.work_right_px - m.work_left_px),
                    to_px(m.work_bottom_px - m.work_top_px),
                ),
            );
            physical_scale = Some(m.scale);
        }
        let w = px(296.).min(work.size.width);
        let h = px(500.).min(work.size.height);
        let bounds = Bounds::new(
            point(
                screen_pos
                    .x
                    .clamp(work.left(), (work.right() - w).max(work.left())),
                screen_pos
                    .y
                    .clamp(work.top(), (work.bottom() - h).max(work.top())),
            ),
            size(w, h),
        );
        cx.defer(move |cx| Self::open_now(state, slot, bounds, physical_scale, cx));
    }

    fn open_now(
        state: Arc<Mutex<AppState>>,
        slot: OverlaySlot,
        bounds: Bounds<Pixels>,
        physical_scale: Option<f32>,
        cx: &mut App,
    ) {
        let previous = state.lock().overlay_ctx_win.take();
        if let Some(prev) = previous {
            let _ = prev.update(cx, |_, win, _| {
                win.remove_window();
            });
        }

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
            let handle = window.window_handle();
            st.lock().overlay_ctx_win = Some(handle);
            if let Some(scale) = physical_scale {
                let physical = |p: Pixels| (f32::from(p) * scale).round() as i32;
                set_window_rect_physical(
                    window,
                    physical(bounds.left()),
                    physical(bounds.top()),
                    physical(bounds.size.width),
                    physical(bounds.size.height),
                );
            }
            apply_overlay_window_flags(window, true, false);
            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_: &mut OverlayContextMenuWindow, _| {
                    let mut s = st_drop.lock();
                    if s.overlay_ctx_win == Some(handle) {
                        s.overlay_ctx_win = None;
                        s.flush_dirty_save();
                        end_slider_drag();
                        end_scrollbar_drag();
                    }
                })
                .detach();

                cx.observe_window_activation(
                    window,
                    move |this: &mut OverlayContextMenuWindow, win, _| {
                        if win.is_window_active() {
                            this.had_focus = true;
                        } else if this.had_focus {
                            win.remove_window();
                        }
                    },
                )
                .detach();
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                OverlayContextMenuWindow {
                    focus,
                    scroll: ScrollHandle::new(),
                    state: st,
                    slot,
                    had_focus: false,
                }
            })
        })
        .detach();
    }
}

impl Render for OverlayContextMenuWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let slot = self.slot;
        let style_key = slot.style_key();
        let (theme_mode, ov, mode) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.overlay.appearance_for(style_key),
                s.config.overlay_mode,
            )
        };
        let t = FluentTheme::from_mode(theme_mode);

        let item = |id: &'static str,
                    checked: Option<bool>,
                    label: String,
                    danger: bool,
                    on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>| {
            div()
                .id(id)
                .px(px(10.0))
                .h(px(32.))
                .flex_shrink_0()
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg_control_hover))
                .on_click(move |ev, win, app| on_click(ev, win, app))
                .child(fluent_icon(
                    match id {
                        "dctx-close-this" | "dctx-close-all" => "clear",
                        "dctx-combined" => "merge",
                        "dctx-separate" => "split",
                        "dctx-substyle" => "overlay",
                        "dctx-toolbar" => "menu",
                        "dctx-hover" => "eye",
                        "dctx-ct" => "click-through",
                        "dctx-lock" => "lock",
                        "dctx-pin" => "pin",
                        "dctx-show-main" => "layout",
                        "dctx-cust-tb" => "sliders",
                        _ => "settings",
                    },
                    15.,
                    if danger { t.danger } else { t.text_secondary },
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(if danger { t.danger } else { t.text_primary })
                        .child(label),
                )
                .when(checked == Some(true), |d| {
                    d.child(div().flex_1())
                        .child(fluent_icon("check", 14., t.accent))
                })
        };

        div()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .rounded(px(8.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .shadow_lg()
            .p(px(5.0))
            .flex()
            .flex_col()
            .gap(px(1.0))
            .track_focus(&self.focus)
            .on_mouse_move(|e, win, cx| {
                if !handle_scrollbar_drag_move(e, win) {
                    handle_slider_drag_move(e, win, cx);
                }
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_slider_drag();
                end_scrollbar_drag();
            })
            .on_key_down(|ev, win, _| {
                if ev.keystroke.key == "escape" {
                    win.remove_window();
                }
            })
            .child(item(
                "dctx-close-this",
                None,
                format!("Close This Window ({})", slot.title_tag()),
                true,
                Box::new(cx.listener(move |this, _, win, cx| {
                    let st = this.state.clone();
                    win.remove_window();
                    cx.defer(move |cx| {
                        SubtitleOverlayWindow::close_slot(&st, slot, cx);
                    });
                })),
            ))
            .child(item(
                "dctx-close-all",
                None,
                "Close All Overlays".into(),
                true,
                Box::new(cx.listener(|this, _, win, cx| {
                    let st = this.state.clone();
                    win.remove_window();
                    cx.defer(move |cx| {
                        SubtitleOverlayWindow::close_all(&st, cx);
                        st.lock()
                            .set_notice(InfoSeverity::Info, "Closed subtitle overlays.");
                    });
                })),
            ))
            .child(fluent_divider(t))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .id("overlay-menu-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .pr(px(9.))
                            .child(
                                div()
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_muted)
                                    .child(style_key.label().to_string()),
                            )
                            .child(item(
                                "dctx-combined",
                                Some(mode != OverlayMode::Separate),
                                "Combined window".into(),
                                false,
                                Box::new(cx.listener(|this, _, win, cx| {
                                    win.remove_window();
                                    SubtitleOverlayWindow::open(
                                        this.state.clone(),
                                        OverlayMode::Bilingual,
                                        cx,
                                    );
                                })),
                            ))
                            .child(item(
                                "dctx-separate",
                                Some(mode == OverlayMode::Separate),
                                "Separate windows".into(),
                                false,
                                Box::new(cx.listener(|this, _, win, cx| {
                                    win.remove_window();
                                    SubtitleOverlayWindow::open(
                                        this.state.clone(),
                                        OverlayMode::Separate,
                                        cx,
                                    );
                                })),
                            ))
                            .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
                            .child(item(
                                "dctx-substyle",
                                Some(ov.subtitle_style_enabled),
                                "YouTube Subtitle Style".into(),
                                false,
                                Box::new(cx.listener(move |this, _, win, _| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.subtitle_style_enabled = !a.subtitle_style_enabled;
                                    });
                                    s.save_all();
                                    drop(s);
                                    win.remove_window();
                                })),
                            ))
                            .child(item(
                                "dctx-toolbar",
                                Some(ov.show_toolbar),
                                "Show Floating Toolbar".into(),
                                false,
                                Box::new(cx.listener(move |this, _, win, cx| {
                                    let show = {
                                        let mut s = this.state.lock();
                                        let mut next = false;
                                        s.config.overlay.update_appearance(style_key, |a| {
                                            a.show_toolbar = !a.show_toolbar;
                                            next = a.show_toolbar;
                                        });
                                        s.save_all();
                                        next
                                    };
                                    let st = this.state.clone();
                                    cx.defer(move |cx| {
                                        if show {
                                            OverlayToolbarWindow::open_for_slot(st, slot, None, cx);
                                        } else {
                                            let toolbar = slot.take_toolbar_handle(&mut st.lock());
                                            let Some(h) = toolbar else {
                                                return;
                                            };
                                            let _ = h.update(cx, |_, w, _| {
                                                w.remove_window();
                                            });
                                        }
                                    });
                                    win.remove_window();
                                })),
                            ))
                            .child(item(
                                "dctx-hover",
                                Some(ov.show_controls_on_hover),
                                "Show Controls on Hover".into(),
                                false,
                                Box::new(cx.listener(move |this, _, win, _| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.show_controls_on_hover = !a.show_controls_on_hover;
                                    });
                                    s.save_all();
                                    drop(s);
                                    win.remove_window();
                                })),
                            ))
                            .child(item(
                                "dctx-ct",
                                Some(ov.click_through),
                                "Click-through (pass clicks)".into(),
                                false,
                                Box::new(cx.listener(move |this, _, win, _| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.click_through = !a.click_through;
                                    });
                                    s.save_all();
                                    drop(s);
                                    win.remove_window();
                                })),
                            ))
                            .child(item(
                                "dctx-lock",
                                Some(ov.lock_position),
                                "Lock Position & Size".into(),
                                false,
                                Box::new(cx.listener(move |this, _, win, _| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.lock_position = !a.lock_position;
                                    });
                                    s.save_all();
                                    drop(s);
                                    win.remove_window();
                                })),
                            ))
                            .child(item(
                                "dctx-pin",
                                Some(ov.always_on_top),
                                "Pinned (Always on Top)".into(),
                                false,
                                Box::new(cx.listener(move |this, _, win, _| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.always_on_top = !a.always_on_top;
                                    });
                                    s.save_all();
                                    drop(s);
                                    win.remove_window();
                                })),
                            ))
                            .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
                            .children(
                                [
                                    ("dctx-idle-op", "Background", ov.opacity),
                                    ("dctx-hover-op", "On hover", ov.hover_opacity),
                                    ("dctx-border-op", "Border", ov.border_opacity),
                                ]
                                .into_iter()
                                .map(|(id, label, value)| {
                                    div()
                                        .px(px(10.))
                                        .py(px(4.))
                                        .text_xs()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .text_color(t.text_secondary)
                                                .child(fluent_icon("sliders", 13., t.text_muted))
                                                .child(format!("{label} opacity"))
                                                .child(div().flex_1())
                                                .child(format!("{:.0}%", value * 100.)),
                                        )
                                        .child(
                                            fluent_slider(
                                                id,
                                                t,
                                                value,
                                                cx.listener(move |this, v: &f32, _, cx| {
                                                    let mut s = this.state.lock();
                                                    s.config.overlay.update_appearance(
                                                        style_key,
                                                        |a| match id {
                                                            "dctx-idle-op" => a.opacity = *v,
                                                            "dctx-hover-op" => a.hover_opacity = *v,
                                                            _ => a.border_opacity = *v,
                                                        },
                                                    );
                                                    s.mark_save_dirty();
                                                    s.notify_ui();
                                                    drop(s);
                                                    cx.notify();
                                                }),
                                            )
                                            .debug_selector(move || id.into()),
                                        )
                                }),
                            )
                            .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
                            .child(item(
                                "dctx-show-main",
                                None,
                                "Show Main Window".into(),
                                false,
                                Box::new(cx.listener(|this, _, win, _| {
                                    let _ = this.state.lock().ui_tx.send(UiEvent::ShowMainWindow);
                                    win.remove_window();
                                })),
                            ))
                            .child(item(
                                "dctx-cust-tb",
                                None,
                                "Customize Toolbar...".into(),
                                false,
                                Box::new(cx.listener(|this, _, win, _| {
                                    let _ =
                                        this.state.lock().ui_tx.send(UiEvent::OpenSettingsSection(
                                            SettingsSection::OverlayToolbar,
                                        ));
                                    win.remove_window();
                                })),
                            ))
                            .child(item(
                                "dctx-settings",
                                None,
                                "Overlay Settings".into(),
                                false,
                                Box::new(cx.listener(|this, _, win, _| {
                                    let _ = this.state.lock().ui_tx.send(
                                        UiEvent::OpenSettingsSection(SettingsSection::Overlays),
                                    );
                                    win.remove_window();
                                })),
                            ))
                            .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle)),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll)),
            )
    }
}
