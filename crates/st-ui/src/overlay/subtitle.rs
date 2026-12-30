use super::*;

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
    last_toolbar_rect: Option<(i32, i32, i32, i32)>,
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

    /// Only open automatically after the main window or capture session is ready.
    /// The saved display mode survives a transcription-only session.
    pub fn open_on_launch(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| Self::open_automatic(state, None, cx));
    }

    pub(crate) fn open_automatic(state: Arc<Mutex<AppState>>, session: Option<&str>, cx: &mut App) {
        let (mode, translate) = {
            let s = state.lock();
            let enabled = match session {
                Some(id) => {
                    s.config.open_subtitles_on_capture
                        && s.is_recording
                        && s.active_history_session_id.as_deref() == Some(id)
                }
                None => s.config.open_subtitles_on_launch && s.config.onboarding_completed,
            };
            if !enabled || s.quitting {
                return;
            }
            (s.config.overlay_mode, s.config.enable_translate)
        };
        if mode == OverlayMode::Separate && !translate {
            Self::close_slot(&state, OverlaySlot::Combined, cx);
            Self::close_slot(&state, OverlaySlot::TranslatedOnly, cx);
            Self::open_or_focus_slot(state, OverlaySlot::SourceOnly, cx);
        } else {
            Self::open_now(state, mode, cx);
        }
    }

    fn open_now(state: Arc<Mutex<AppState>>, mode: OverlayMode, cx: &mut App) {
        {
            let mut s = state.lock();
            if s.config.overlay_mode != mode {
                s.config.overlay_mode = mode;
                s.mark_save_dirty();
            }
            s.notify_ui();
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
                            let (show_tb, hover_only, tb_handle_opt, popup_open, toolbar_height) = {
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
                                    toolbar_height_logical(&s.overlay_toolbar),
                                )
                            };
                            let tb_phys = compute_toolbar_physical_rect(
                                ov_phys,
                                scale,
                                compact_tb,
                                toolbar_height,
                                work_top,
                                work_left,
                                work_right,
                            );

                            let (moved, compact_changed, was_visible, last_hover_at) = weak
                                .update(cx, |this, _| {
                                    let c_chg = this.last_compact != compact_tb;
                                    let changed = this.last_toolbar_rect != Some(tb_phys) || c_chg;
                                    this.last_toolbar_rect = Some(tb_phys);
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
                    last_toolbar_rect: None,
                    last_compact,
                }
            })
        })
        .detach();
    }
}

impl Render for SubtitleOverlayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (overlay_cfg, mode, segments, partial_text, partial_tl, speakers, translating) = {
            let s = self.state.lock();
            let ap = s.config.overlay.appearance_for(self.slot.style_key());
            let max_lines = ap.max_visible_lines.max(1);
            let translation_only = self.slot == OverlaySlot::TranslatedOnly
                || (self.slot == OverlaySlot::Combined
                    && s.config.overlay_mode == OverlayMode::TranslateOnly);
            let partial_tl = translation_line(
                s.live_partial_translated.as_deref(),
                s.config.enable_translate,
            );
            let translating = s.config.enable_translate
                && (s.live_translating
                    || (s.config.translate_predictions
                        && s.live_partial_text.is_some()
                        && partial_tl.is_none()));
            let has_partial = (!translation_only && s.live_partial_text.is_some())
                || (self.slot != OverlaySlot::SourceOnly
                    && partial_tl.is_some()
                    && (translation_only || s.config.overlay_mode != OverlayMode::TranscribeOnly));
            let keep = max_lines.saturating_sub(usize::from(has_partial));
            let mut slice: Vec<_> = s
                .live_transcript
                .segments
                .iter()
                .rev()
                .filter_map(|seg| {
                    let preview = s.pending_previews.iter().flatten().find(|(id, _)| {
                        *id == seg.id && s.config.enable_translate && seg.translated_text.is_none()
                    });
                    if translation_only
                        && preview.is_none()
                        && seg
                            .translated_text
                            .as_deref()
                            .is_none_or(|t| t.trim().is_empty())
                    {
                        return None;
                    }
                    let mut visible = seg.clone();
                    if let Some((_, text)) = preview {
                        visible.translated_text = Some(text.clone());
                    }
                    Some((visible, preview.is_some()))
                })
                .take(keep)
                .collect();
            slice.reverse();
            (
                ap,
                s.config.overlay_mode,
                slice,
                s.live_partial_text.clone(),
                partial_tl,
                s.live_transcript.speakers.clone(),
                translating,
            )
        };
        let t = resolve_app_theme(&self.state.lock().config, window);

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

        if segments.is_empty()
            && !(show_orig && partial_text.is_some() || show_tl && partial_tl.is_some())
        {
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
            for (seg, provisional) in segments {
                let mut speaker_badge = seg.speaker_id.as_ref().and_then(|sid| {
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
                    if let Some(b) = speaker_badge.take() {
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
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when(yt_style, |d| {
                                        d.px(px(12.0)).py(px(3.0)).rounded(px(pill_rad)).bg(pill_bg)
                                    })
                                    .when_some(speaker_badge, |d, b| d.child(b))
                                    .when(provisional, |d| d.opacity(0.88).italic())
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
            if (show_orig && partial_text.is_some()) || (show_tl && partial_tl.is_some()) {
                let mut p_row =
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .opacity(0.88)
                        .map(|d| match text_align {
                            SubtitleTextAlign::Left => d.items_start(),
                            SubtitleTextAlign::Center => d.items_center(),
                            SubtitleTextAlign::Right => d.items_end(),
                        });
                if show_orig && let Some(p_txt) = partial_text {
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
                if show_tl && let Some(ptl) = partial_tl {
                    p_row = p_row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .size(px(6.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(tl_color),
                            )
                            .when(yt_style, |d| {
                                d.px(px(12.0)).py(px(3.0)).rounded(px(pill_rad)).bg(pill_bg)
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
                lines = lines.child(p_row);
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
            // Activity is chrome, never a subtitle that consumes a line.
            .when(show_tl && translating, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .right(px(8.))
                        .size(px(6.))
                        .rounded_full()
                        .bg(tl_color),
                )
            })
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

fn translation_line(preview: Option<&str>, enabled: bool) -> Option<String> {
    preview
        .filter(|s| enabled && !s.trim().is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::translation_line;
    #[test]
    fn only_real_previews_take_a_subtitle_line() {
        assert_eq!(
            translation_line(Some("Hola"), true).as_deref(),
            Some("Hola")
        );
        assert!(translation_line(None, true).is_none());
        assert!(translation_line(Some(" "), true).is_none());
        assert!(translation_line(Some("Hola"), false).is_none());
    }
}
