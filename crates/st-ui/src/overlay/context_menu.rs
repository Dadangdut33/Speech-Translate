use super::*;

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
        let t = crate::fluent::theme_from_mode(theme_mode);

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
