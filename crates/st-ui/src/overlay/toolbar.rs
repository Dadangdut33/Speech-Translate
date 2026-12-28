use super::*;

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
        let t = resolve_app_theme(&self.state.lock().config, window);
        let _ = theme_mode;
        let slot = self.slot;
        let indicator = SubtitleIndicator::current(&self.state.lock());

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
                        let mode_button = matches!(it.action, OverlayToolbarAction::ModeSwitch);
                        let tip = if mode_button {
                            let current = match slot {
                                OverlaySlot::Combined => indicator.label,
                                OverlaySlot::SourceOnly => "Separate windows · Original",
                                OverlaySlot::TranslatedOnly => "Separate windows · Translation",
                            };
                            format!("{current} · Click to switch subtitle mode")
                        } else if is_run_cta {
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
                            .relative()
                            .child(fluent_icon(icon_name, 13.0, fg_col))
                            .when(mode_button && !it.show_text, |d| {
                                d.child(indicator.badge(t))
                            })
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
