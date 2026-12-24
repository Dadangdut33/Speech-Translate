mod context_menu;
mod subtitle;
mod toolbar;

pub use context_menu::OverlayContextMenuWindow;
pub use subtitle::SubtitleOverlayWindow;
pub use toolbar::OverlayToolbarWindow;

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

pub(super) const TOOLBAR_WIDTH_COMPACT_LOGICAL: f32 = 544.0;
pub(super) const TOOLBAR_WIDTH_WIDE_LOGICAL: f32 = 768.0;
const TOOLBAR_AUTO_COMPACT_ENTER_LOGICAL: f32 = TOOLBAR_WIDTH_WIDE_LOGICAL - 32.;
const TOOLBAR_AUTO_COMPACT_EXIT_LOGICAL: f32 = TOOLBAR_WIDTH_WIDE_LOGICAL;
pub(super) const TOOLBAR_HEIGHT_LOGICAL: f32 = 78.0;
pub(super) const TOOLBAR_GAP_LOGICAL: f32 = 6.0;

pub(super) fn toolbar_width_logical(compact: bool) -> f32 {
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
    pub(super) fn overlay_handle(self, s: &AppState) -> Option<AnyWindowHandle> {
        match self {
            Self::Combined => s.combined_overlay_win,
            Self::SourceOnly => s.source_overlay_win,
            Self::TranslatedOnly => s.translated_overlay_win,
        }
    }

    pub(super) fn set_overlay_handle(self, s: &mut AppState, h: Option<AnyWindowHandle>) {
        match self {
            Self::Combined => s.combined_overlay_win = h,
            Self::SourceOnly => s.source_overlay_win = h,
            Self::TranslatedOnly => s.translated_overlay_win = h,
        }
        s.notify_ui();
    }

    pub(super) fn toolbar_handle(self, s: &AppState) -> Option<AnyWindowHandle> {
        match self {
            Self::Combined => s.combined_toolbar_win,
            Self::SourceOnly => s.source_toolbar_win,
            Self::TranslatedOnly => s.translated_toolbar_win,
        }
    }

    pub(super) fn take_toolbar_handle(self, s: &mut AppState) -> Option<AnyWindowHandle> {
        match self {
            Self::Combined => s.combined_toolbar_win.take(),
            Self::SourceOnly => s.source_toolbar_win.take(),
            Self::TranslatedOnly => s.translated_toolbar_win.take(),
        }
    }

    pub(super) fn set_toolbar_handle(self, s: &mut AppState, h: Option<AnyWindowHandle>) {
        match self {
            Self::Combined => s.combined_toolbar_win = h,
            Self::SourceOnly => s.source_toolbar_win = h,
            Self::TranslatedOnly => s.translated_toolbar_win = h,
        }
    }

    pub(super) fn title_tag(self) -> &'static str {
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
pub(super) fn compute_toolbar_physical_rect(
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
