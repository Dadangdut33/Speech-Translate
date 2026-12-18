use crate::fluent::{fluent_icon, parse_hex_color};
use crate::platform::apply_overlay_window_flags;
use crate::state::AppState;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::OverlayMode;
use std::sync::Arc;
use std::time::Duration;

/// Detached, frameless, transparent floating Subtitle Overlay Window.
/// Supports Bilingual / TC-only / TL-only, Speaker Color Chips, Opacity, Always-on-top, and Clear (#85).
pub struct SubtitleOverlayWindow {
    state: Arc<Mutex<AppState>>,
    mode: OverlayMode,
    opacity: f32,
    always_on_top: bool,
    click_through: bool,
}

impl SubtitleOverlayWindow {
    pub fn open(state: Arc<Mutex<AppState>>, mode: OverlayMode, cx: &mut App) {
        let (w, h, opacity, always_on_top, click_through) = {
            let s = state.lock();
            (
                s.config.overlay.width,
                s.config.overlay.height,
                s.config.overlay.opacity,
                s.config.overlay.always_on_top,
                s.config.overlay.click_through,
            )
        };

        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: false,
            show: true,
            is_movable: true,
            ..Default::default()
        };

        let state_clone = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            apply_overlay_window_flags(window, always_on_top, click_through);
            cx.new(|cx| {
                cx.spawn(async move |weak, cx| loop {
                    cx.background_executor().timer(Duration::from_millis(150)).await;
                    let ok = weak.update(cx, |_, cx| cx.notify()).is_ok();
                    if !ok {
                        break;
                    }
                })
                .detach();

                SubtitleOverlayWindow {
                    state: state_clone,
                    mode,
                    opacity,
                    always_on_top,
                    click_through,
                }
            })
        })
        .detach();
    }
}

impl Render for SubtitleOverlayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (overlay_cfg, segments, speakers) = {
            let s = self.state.lock();
            let max_lines = s.config.overlay.max_visible_lines.max(1);
            let total = s.live_transcript.segments.len();
            let slice = s.live_transcript.segments[total.saturating_sub(max_lines)..].to_vec();
            (
                s.config.overlay.clone(),
                slice,
                s.live_transcript.speakers.clone(),
            )
        };

        let bg_base = parse_hex_color(&overlay_cfg.background_hex, rgb(0x141414));
        let bg = Rgba {
            a: self.opacity.clamp(0.15, 1.0),
            ..bg_base
        };
        let tc_color = parse_hex_color(&overlay_cfg.text_color_hex, rgb(0xffffff));
        let tl_color = parse_hex_color(&overlay_cfg.translated_color_hex, rgb(0x22d3ee));

        let mut lines = div().flex().flex_col().gap(px(6.0)).flex_1().overflow_hidden();

        if segments.is_empty() {
            lines = lines.child(
                div()
                    .text_sm()
                    .text_color(rgba(0xffffff99))
                    .child("Live subtitles will appear here... (Drag anywhere to move)"),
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
                        .map(|x| parse_hex_color(&x.color_hex, rgb(0x22d3ee)))
                        .unwrap_or_else(|| rgb(0x22d3ee));
                    Some(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(Rgba { a: 0.25, ..color })
                            .text_color(color)
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .child(name),
                    )
                });

                let mut row = div().flex().flex_col().gap(px(2.0));
                if !matches!(self.mode, OverlayMode::TranslateOnly) {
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

                if !matches!(self.mode, OverlayMode::TranscribeOnly) {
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

        apply_overlay_window_flags(window, self.always_on_top, self.click_through);
        div()
            .size_full()
            .rounded(px(10.0))
            .bg(bg)
            .border_1()
            .border_color(rgba(0xffffff22))
            .px(px(16.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.0))
                    .text_color(rgba(0xffffff88))
                    .child(format!(
                        "Subtitle Overlay · {:?} · {:.0}%{}",
                        self.mode,
                        self.opacity * 100.0,
                        if self.always_on_top { " · Pinned" } else { "" }
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .id("ov-op-down")
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(rgba(0xffffff15))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.opacity = (this.opacity - 0.1).max(0.2);
                                        cx.notify();
                                    }))
                                    .child("-"),
                            )
                            .child(
                                div()
                                    .id("ov-op-up")
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(rgba(0xffffff15))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.opacity = (this.opacity + 0.1).min(1.0);
                                        cx.notify();
                                    }))
                                    .child("+"),
                            )
                            .child(
                                div()
                                    .id("ov-pin")
                                    .w(px(24.0))
                                    .h(px(20.0))
                                    .rounded(px(4.0))
                                    .bg(if self.always_on_top {
                                        rgba(0x22d3ee38)
                                    } else {
                                        rgba(0xffffff15)
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.always_on_top = !this.always_on_top;
                                        apply_overlay_window_flags(
                                            window,
                                            this.always_on_top,
                                            this.click_through,
                                        );
                                        cx.notify();
                                    }))
                                    .child(fluent_icon(
                                        "pin",
                                        12.0,
                                        if self.always_on_top {
                                            rgb(0x22d3ee)
                                        } else {
                                            rgba(0xffffffaa)
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("ov-clear")
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(rgba(0xffffff18))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.lock().clear_live_subtitles();
                                        cx.notify();
                                    }))
                                    .child("Clear"),
                            )
                            .child(
                                div()
                                    .id("ov-close")
                                    .w(px(22.0))
                                    .h(px(20.0))
                                    .rounded(px(4.0))
                                    .bg(rgba(0xf8717133))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(move |_, window, _| {
                                        window.remove_window();
                                    })
                                    .child(fluent_icon("clear", 11.0, rgb(0xf87171))),
                            ),
                    ),
            )
            .child(lines)
            .when(self.click_through, |d| d.border_color(rgba(0x22d3ee66)))
            .when(window.is_window_active(), |d| d.border_color(rgba(0xffffff38)))
    }
}
