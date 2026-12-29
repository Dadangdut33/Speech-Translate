use super::*;

impl Render for SpeechTranslateApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let family = self.state.lock().config.ui_font_family.clone();
        crate::fluent::sync_interface_font(family, window, cx);
        let has_settings_dialog =
            self.runtime_dialog.is_some() || self.state.lock().custom_model_modal_open;
        let (
            app_cfg,
            notice,
            pending_confirm,
            model_langs_modal,
            tl_test_out,
            pill_text,
            is_recording,
            active_asr_label,
            deepl_status,
        ) = {
            let mut s = self.state.lock();
            if s.notice.as_ref().map(|n| n.is_expired()).unwrap_or(false) {
                s.notice = None;
            }
            let active_asr = s
                .profiles
                .active_asr()
                .map(|a| a.dropdown_label())
                .unwrap_or_else(|| "No ASR profile".into());
            let active_tts = s
                .profiles
                .active_tts()
                .map(|p| p.dropdown_label())
                .unwrap_or_else(|| "No TTS profile".into());
            let formatted_pill = s.telemetry_snapshot.format_status_text(
                &s.config.status_bar.custom_format,
                &active_asr,
                &active_tts,
                s.is_recording,
            );
            (
                s.config.clone(),
                s.notice.clone(),
                s.pending_confirm.clone(),
                s.model_langs_modal.clone(),
                s.tl_test_output.clone(),
                formatted_pill,
                s.is_recording,
                active_asr,
                s.deepl_quota_status.clone(),
            )
        };
        let anim_cfg = app_cfg.animations.clone();
        set_current_tab_anim_progress(self.animator.tab_enter.value());
        if self.tl_test_output_input.read(cx).value() != tl_test_out {
            self.tl_test_output_input
                .update(cx, |inp, cx| inp.set_value(tl_test_out, cx));
        }

        // Track main window bounds for Tools Window Manager page
        {
            let b = window.bounds();
            self.state.lock().main_win_bounds = (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            );
        }

        // Responsive auto-collapse of Settings inner sidebar when window width < 920px
        let win_w = f32::from(window.viewport_size().width);
        if self.active_page == NavPage::Settings && self.settings_sidebar_manual_pin.is_none() {
            let should_collapse = win_w < 920.0;
            if self.settings_sidebar_collapsed != should_collapse {
                self.settings_sidebar_collapsed = should_collapse;
                self.animator
                    .set_settings_sidebar_collapsed(should_collapse, &anim_cfg);
            }
        }

        // Start the drawer tween before deciding whether to schedule another frame.
        if self.active_page == NavPage::Transcribe {
            let open = self.live_drawer_hovered
                || self.live_drawer_pinned
                || self.state.lock().editing_speaker_id.is_some();
            let target = if open { 1. } else { 0. };
            if self.animator.live_drawer.target() != target {
                let duration = if anim_cfg.sidebar_motion {
                    anim_cfg.duration_ms(if open { 145. } else { 120. })
                } else {
                    0.
                };
                self.animator.live_drawer.animate_to(target, duration);
            }
        }
        if self.active_page == NavPage::BatchFiles {
            let batch = self.state.lock().media_hub_tab == crate::state::MediaHubTab::BatchProcess;
            let target = if batch { 1. } else { 0. };
            if self.animator.hub_position.target() != target {
                let ms = if anim_cfg.nav_indicator_slide || anim_cfg.page_transitions {
                    anim_cfg.duration_ms(180.)
                } else {
                    0.
                };
                self.animator.hub_position.animate_to(target, ms);
            }
        }
        // Request next animation frame only while any tween is actively interpolating (0% idle CPU!)
        self.sync_setup_console(&app_cfg, cx);
        let console_moving = self.console.animate(&anim_cfg);
        if console_moving || self.animator.any_running() {
            window.request_animation_frame();
        }

        let rail_w = self.animator.main_rail_w.value();
        let show_rail_labels = rail_w > 105.0;
        let (editor_open, quick_open, subtitles) = {
            let s = self.state.lock();
            (
                s.editor_win.is_some(),
                s.quick_control_win.is_some(),
                crate::overlay::SubtitleIndicator::current(&s),
            )
        };
        let nav_pill_y = self.animator.main_nav_y.value();
        let page_p = self.animator.page_enter.value();
        let page_slide_y = (1.0 - page_p) * 8.0;

        let t = resolve_app_theme(&app_cfg, window);
        apply_app_window_backdrop(window, t);

        // Keep input entities in sync with active theme, skin, accent, motion, and scroll
        // only when settings actually change (prevents unnecessary per-frame redraws).
        let sync_key = ThemeSyncKey::from_config(&app_cfg, t.is_dark);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for input in [
                &self.s2s_test_input,
                &self.asr_prof_name_input,
                &self.asr_prof_url_input,
                &self.asr_prof_key_input,
                &self.asr_prof_remote_model_input,
                &self.asr_prof_args_input,
                &self.tl_prof_name_input,
                &self.tl_prof_url_input,
                &self.tl_prof_key_input,
                &self.tl_prof_model_input,
                &self.tl_prof_prompt_input,
                &self.tts_prof_name_input,
                &self.tts_prof_url_input,
                &self.tts_prof_key_input,
                &self.hal_pack_name_input,
                &self.hal_rule_lang_input,
                &self.hal_rule_pattern_input,
                &self.tb_item_label_input,
                &self.tb_item_bg_input,
                &self.task_name_input,
                &self.task_desc_input,
                &self.task_hotkey_input,
                &self.task_cmd_input,
                &self.dropdown_search_input,
                &self.tl_test_input,
                &self.tl_test_output_input,
                &self.key_override_search_input,
                &self.key_override_value_input,
                &self.proxy_col_name_input,
                &self.proxy_http_input,
                &self.proxy_https_input,
                &self.proxy_no_proxy_input,
                &self.custom_model_url_input,
                &self.custom_model_name_input,
                &self.custom_model_file_input,
                &self.custom_model_docs_input,
                &self.custom_model_notes_input,
                &self.hal_tag_input,
                &self.hal_rule_search_input,
                &self.runtime_url_input,
                &self.settings_search_input,
                &self.nmt_search_input,
                &self.argos_search_input,
                &self.model_search_input,
                &self.tts_model_search_input,
                &self.model_lang_search_input,
                &self.tts_model_lang_search_input,
                &self.model_langs_modal_search_input,
                &self.hub_search_input,
                &self.history_search_input,
                &self.speaker_rename_input,
                &self.tp_newline_repl_input,
                &self.main_max_rows_input,
                &self.main_max_words_input,
                &self.perf_idle_timeout_input,
                &self.status_bar_format_input,
            ] {
                input.update(cx, |inp, cx| inp.set_theme(t, cx));
            }
            for spin in [
                &self.stream_interval_spin,
                &self.asr_diar_max_speakers_spin,
                &self.asr_diar_sensitivity_spin,
            ] {
                spin.update(cx, |sp, cx| sp.set_theme(t, cx));
            }
        }

        let page_content = match self.active_page {
            NavPage::Transcribe => pages::live::render_transcribe_page(self, t, cx),
            NavPage::Tools => pages::tools::render_tools_page(self, t, cx),
            NavPage::BatchFiles => pages::batch::render_batch_files(self, t, cx),
            NavPage::SpeechToSpeech => pages::s2s::render_s2s_studio(self, t, cx),
            NavPage::History => pages::history::render_history_page(self, t, cx),
            NavPage::Log => pages::log::render_log_page(self, t, cx),
            NavPage::About => pages::about::render_about_page(self, t, cx),
            NavPage::Settings => pages::settings::render_settings_page(self, t, cx),
        };

        {
            let mut s = self.state.lock();
            if self.active_page != NavPage::Settings
                || s.settings_section != SettingsSection::Hotkeys
                || s.hotkey_editor_win.is_some()
            {
                s.recording_hotkey_id = None;
            }
        }
        let review = pages::batch::review_modal(self, t, cx);
        // A foreground dialog owns Escape and pointer input. Keep the console
        // state so an ongoing setup can be shown again after the dialog closes.
        let show_console = (self.console.open || console_moving)
            && app_cfg.status_bar.show_status_bar
            && review.is_none()
            && !has_settings_dialog
            && !self.recommendations_open
            && model_langs_modal.is_none()
            && pending_confirm.is_none();
        let is_settings = self.active_page == NavPage::Settings;
        let show_top_pill = self.active_page.top_slot_index().is_some();
        let is_max = window.is_maximized();
        let chrome_bg = t.chrome_bg();
        let canvas_bg = t.canvas_bg();

        let nav_sidebar = div()
            .w(px(rail_w))
            .h_full()
            .px(px(6.0))
            .py(px(8.0))
            .flex()
            .flex_col()
            .justify_between()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    // Hamburger collapse/expand toggle
                    .child(with_fluent_tooltip(
                        div()
                            .id("nav-hamburger")
                            .h(px(34.0))
                            .px(if !show_rail_labels { px(0.0) } else { px(10.0) })
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(show_rail_labels, |d| d.justify_start().gap(px(10.0)))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgba(0xffffff0a)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.nav_collapsed = !this.nav_collapsed;
                                let cfg = this.state.lock().config.animations.clone();
                                this.animator
                                    .set_main_rail_collapsed(this.nav_collapsed, &cfg);
                                cx.notify();
                            }))
                            .child(fluent_icon("menu", 16.0, t.text_secondary))
                            .when(show_rail_labels, |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .whitespace_nowrap()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Speech Translate"),
                                )
                            }),
                        t,
                        if self.nav_collapsed {
                            "Expand Navigation"
                        } else {
                            "Collapse Navigation"
                        },
                        false,
                    ))
                    .when(show_rail_labels, |d| d.child(section_label(t, "Pages")))
                    // Top 6 pages wrapper — sliding 3px cyan pill painted AFTER items so it is never obscured!
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(self.render_nav_item(
                                t,
                                NavPage::Transcribe,
                                "mic",
                                "Transcribe",
                                false,
                                show_rail_labels,
                                cx,
                            ))
                            .child(self.render_nav_item(
                                t,
                                NavPage::Tools,
                                "layout",
                                "Tools",
                                false,
                                show_rail_labels,
                                cx,
                            ))
                            .child(self.render_nav_item(
                                t,
                                NavPage::BatchFiles,
                                "batch",
                                "Hub",
                                false,
                                show_rail_labels,
                                cx,
                            ))
                            .child(self.render_nav_item(
                                t,
                                NavPage::SpeechToSpeech,
                                "headphones",
                                "Speech-to-Speech",
                                false,
                                show_rail_labels,
                                cx,
                            ))
                            .child(self.render_nav_item(
                                t,
                                NavPage::History,
                                "history",
                                "History",
                                false,
                                show_rail_labels,
                                cx,
                            ))
                            .child(self.render_nav_item(
                                t,
                                NavPage::Log,
                                "terminal",
                                "Log",
                                false,
                                show_rail_labels,
                                cx,
                            ))
                            .when(show_top_pill, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left(px(1.0))
                                        .top(px(nav_pill_y + 9.0))
                                        .w(px(3.0))
                                        .h(px(16.0))
                                        .rounded(px(999.0))
                                        .bg(t.accent),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .mt(px(5.0))
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(t.border_subtle)
                            .children(
                                [
                                    (
                                        "editor",
                                        "Subtitle Editor",
                                        UiEvent::OpenSubtitleEditor,
                                        editor_open,
                                    ),
                                    (
                                        "gauge",
                                        "Quick Control",
                                        UiEvent::ToggleQuickControl,
                                        quick_open,
                                    ),
                                    (
                                        "overlay",
                                        "Floating Subtitles",
                                        UiEvent::ToggleOverlay,
                                        subtitles.open,
                                    ),
                                ]
                                .into_iter()
                                .map(
                                    |(icon, label, event, open)| {
                                        let color = if open { t.accent } else { t.text_secondary };
                                        let button = div()
                                            .id(label)
                                            .relative()
                                            .h(px(34.))
                                            .w_full()
                                            .rounded(px(5.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .when(open, |d| {
                                                d.bg(t.bg_control).child(
                                                    div()
                                                        .absolute()
                                                        .left(px(1.))
                                                        .w(px(3.))
                                                        .h(px(16.))
                                                        .top(px(9.))
                                                        .rounded_full()
                                                        .bg(t.accent),
                                                )
                                            })
                                            .hover(move |d| d.bg(t.bg_control_hover))
                                            .on_click(cx.listener(move |this, _, _, _| {
                                                let _ = this.state.lock().ui_tx.send(event.clone());
                                            }))
                                            .child(fluent_icon(icon, 16., color))
                                            .when(icon == "overlay", |d| {
                                                d.child(
                                                    subtitles.badge(t).right(px(3.)).bottom(px(2.)),
                                                )
                                            })
                                            .when(show_rail_labels, |d| {
                                                d.justify_start().px(px(10.)).gap(px(10.)).child(
                                                    div()
                                                        .text_xs()
                                                        .whitespace_nowrap()
                                                        .text_color(color)
                                                        .child(label),
                                                )
                                            });
                                        with_fluent_tooltip(
                                            button,
                                            t,
                                            format!(
                                                "{label} · {}{}",
                                                if open { "Open" } else { "Closed" },
                                                if icon == "overlay" {
                                                    format!(" · {}", subtitles.label)
                                                } else {
                                                    String::new()
                                                }
                                            ),
                                            false,
                                        )
                                    },
                                ),
                            ),
                    ),
            )
            // Bottom-pinned About & Settings
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .child(self.render_nav_item(
                        t,
                        NavPage::About,
                        "info",
                        "About",
                        true,
                        show_rail_labels,
                        cx,
                    ))
                    .child(self.render_nav_item(
                        t,
                        NavPage::Settings,
                        "settings",
                        "Settings",
                        true,
                        show_rail_labels,
                        cx,
                    )),
            );

        let workspace_pane = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(if is_settings {
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .opacity(0.35 + 0.65 * page_p)
                    .pt(px(page_slide_y))
                    .overflow_hidden()
                    .child(page_content)
            } else {
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .opacity(0.35 + 0.65 * page_p)
                    .pt(px(14.0 + page_slide_y))
                    .px(px(14.0))
                    .pb(px(14.0))
                    .overflow_hidden()
                    .child(page_content)
            })
            // Floating notification toast: sits ABOVE all page content, max_w(420px), zero layout shift!
            .when_some(notice, |d, n| {
                let (accent_col, border_col, icon_name) = match n.severity {
                    InfoSeverity::Info => (t.accent, t.accent, "info"),
                    InfoSeverity::Success => (t.success, t.success_border, "check"),
                    InfoSeverity::Warning => (t.warning, t.warning, "help"),
                    InfoSeverity::Error => (t.danger, t.danger, "clear"),
                };
                d.child(
                    div()
                        .absolute()
                        .top(px(12.0))
                        .right(px(20.0))
                        .max_w(px(420.0))
                        .min_w(px(220.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(t.bg_popup)
                        .border_1()
                        .border_color(border_col)
                        .shadow_lg()
                        .flex()
                        .items_start()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .mt(px(1.0))
                                .child(fluent_icon(icon_name, 14.0, accent_col)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .line_height(px(16.0))
                                .text_color(t.text_primary)
                                .child(n.message),
                        )
                        .child(
                            div()
                                .id("dismiss-notice")
                                .flex_shrink_0()
                                .w(px(20.0))
                                .h(px(20.0))
                                .rounded(px(4.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(t.bg_control_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().notice = None;
                                    cx.notify();
                                }))
                                .child(fluent_icon("clear", 12.0, t.text_muted)),
                        ),
                )
            });

        let status_row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .text_size(px(11.0))
            .text_color(t.text_muted)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("status-hw-jump")
                            .min_w(px(0.0))
                            .truncate()
                            .cursor_pointer()
                            .text_color(t.text_secondary)
                            .hover(move |s| s.text_color(t.accent))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.navigate_to_settings_section(SettingsSection::Performance, cx);
                            }))
                            .child(pill_text),
                    )
                    .when(!deepl_status.starts_with("Not checked"), |d| {
                        d.child(
                            div()
                                .text_color(t.text_muted)
                                .child(format!("·  {deepl_status}")),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w(px(0.0))
                    .max_w(relative(0.5))
                    .gap(px(10.0))
                    .when(is_recording, |d| {
                        d.child(
                            div()
                                .text_color(t.danger)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("LIVE CAPTURE"),
                        )
                    })
                    .when(app_cfg.status_bar.show_active_profile, |d| {
                        d.child(div().min_w(px(0.0)).truncate().child(active_asr_label))
                    })
                    .child(pages::log::status_toggle(self, t, cx)),
            );

        let status_slot = app_cfg
            .status_bar
            .show_status_bar
            .then(|| status_row.into_any_element());

        let shell_body = if self.frameless_window {
            let title_bar = fluent_frameless_title_bar(
                t,
                is_max,
                FluentTitleBarConfig::new("Speech Translate")
                    .with_subtitle(format!("v{}", crate::VERSION))
                    .with_height(32.0),
                None,
                None,
            )
            .relative()
            .pl(px(22.))
            .child(
                div()
                    .absolute()
                    .left(px(if cfg!(target_os = "macos") { 76. } else { 10. }))
                    .top(px(7.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(img("app/icon.png").size(px(18.))),
            );
            fluent_frameless_window(
                t,
                is_max,
                title_bar,
                Some(nav_sidebar.into_any_element()),
                workspace_pane,
                status_slot,
            )
            .into_any_element()
        } else {
            div()
                .size_full()
                .bg(chrome_bg)
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(nav_sidebar)
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .h_full()
                                .min_w(px(0.0))
                                .mr(px(8.0))
                                .mt(px(4.0))
                                .rounded(px(8.0))
                                .bg(canvas_bg)
                                .border_1()
                                .border_color(t.border_subtle)
                                .overflow_hidden()
                                .child(workspace_pane),
                        ),
                )
                .when_some(status_slot, |d, row| {
                    d.child(
                        div()
                            .h(px(24.0))
                            .px(px(14.0))
                            .flex()
                            .items_center()
                            .child(row),
                    )
                })
                .into_any_element()
        };

        div()
            .relative()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .track_focus(&self.recorder_focus)
            // Click-outside anywhere in window dismisses any open floating dropdown
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    if s.open_dropdown.is_some() {
                        s.open_dropdown = None;
                        cx.notify();
                    }
                }),
            )
            // Global drag tracking for Transcribe split-pane resizer, Fluent sliders, textboxes, and Fluent scrollbars
            // Slider callbacks can be listeners on this same view. Dispatch outside its lease.
            .on_mouse_move(|ev, window, cx| {
                if !handle_scrollbar_drag_move(ev, window)
                    && !handle_slider_drag_move(ev, window, cx)
                {
                    handle_textbox_resize_move(ev, window, cx);
                }
            })
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.columns.move_to(ev) {
                    cx.notify();
                    return;
                }
                if this.dragging_split {
                    let dy = f32::from(ev.position.y) - this.split_drag_start_y;
                    let delta = dy / this.split_drag_avail_h.max(150.0);
                    let next = (this.split_drag_start_ratio + delta).clamp(0.20, 0.80);
                    this.state.lock().config.transcribe_split_ratio = next;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.columns.release();
                    end_scrollbar_drag();
                    end_textbox_resize();
                    let slider_ended = end_slider_drag();
                    let flushed = this.state.lock().flush_dirty_save();
                    if this.dragging_split {
                        this.dragging_split = false;
                        this.state.lock().save_all();
                        cx.notify();
                    } else if slider_ended || flushed {
                        cx.notify();
                    }
                }),
            )
            // Global keyboard handling: inline Hotkey Recorder + Escape dismisses modals/dropdowns
            .capture_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                if show_console && this.console.open && ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    this.console.dismiss();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let rec_id = this.state.lock().recording_hotkey_id.clone();
                if let Some(target_id) = rec_id {
                    cx.stop_propagation();
                    if ev.is_held {
                        return;
                    }
                    if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                        this.state.lock().recording_hotkey_id = None;
                        cx.notify();
                        return;
                    }
                    if let Some(combo) = crate::task_editor_window::format_recorded_keystroke(ev) {
                        let mut s = this.state.lock();
                        if st_hotkeys::parse_hotkey(&combo).is_err() {
                            s.set_notice(
                                InfoSeverity::Warning,
                                "Unsupported shortcut. Try another key or press Escape.",
                            );
                            return;
                        }
                        if let Some(entry) = s
                            .config
                            .shortcuts
                            .entries
                            .iter_mut()
                            .find(|e| e.id == target_id)
                        {
                            entry.hotkey = combo;
                        }
                        s.recording_hotkey_id = None;
                        s.save_all();
                        drop(s);
                        cx.notify();
                    }
                }
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    if this.runtime_dialog.is_some() || this.state.lock().custom_model_modal_open {
                        pages::runtimes_ui::dismiss(this, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if this.recommendations_open {
                        this.recommendations_open = false;
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    if this.state.lock().pending_confirm.is_none()
                        && pages::batch::cancel_review(this)
                    {
                        cx.notify();
                        return;
                    }
                    let mut s = this.state.lock();
                    let changed = s.open_dropdown.is_some()
                        || s.editing_toolbar_item_id.is_some()
                        || s.hotkey_confirm_dialog.is_some()
                        || s.pending_confirm.is_some()
                        || s.model_langs_modal.is_some();
                    s.open_dropdown = None;
                    s.editing_toolbar_item_id = None;
                    s.hotkey_confirm_dialog = None;
                    s.pending_confirm = None;
                    s.model_langs_modal = None;
                    if changed {
                        cx.notify();
                    }
                }
            }))
            .child(shell_body)
            .when(show_console, |d| d.child(pages::log::render_popup(self, t, window, cx)))
            .when_some(review, |d, modal| d.child(modal))
            .when(has_settings_dialog, |d| {
                d.child(pages::runtimes_ui::settings_dialog(self, t, cx))
            })
            .when(self.recommendations_open, |d| {
                d.child(pages::recommendations::modal(self, t, cx))
            })
            .when_some(model_langs_modal, |d, modal| {
                d.child(model_langs_modal::render_model_languages_modal(
                    self, t, modal, cx,
                ))
            })
            // Global window-level confirmation dialog overlay (Delete, Clear All, Duplicate, Reset)
            .when_some(pending_confirm, |d, pc| {
                let on_ok = pc.on_confirm.clone();
                let danger = pc.danger;
                d.child(
                    div()
                        .id("global-confirm-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x00000088))
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.state.lock().pending_confirm = None;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .id("global-confirm-card")
                                .w(px(420.0))
                                .max_w(px(480.0))
                                .p(px(20.0))
                                .rounded(px(10.0))
                                .bg(t.bg_popup)
                                .border_1()
                                .border_color(if danger { t.danger } else { t.border_control })
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(9.0))
                                        .child(fluent_icon(
                                            if danger { "trash" } else { "help" },
                                            16.0,
                                            if danger { t.danger } else { t.accent },
                                        ))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.text_primary)
                                                .child(pc.title),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .line_height(px(17.0))
                                        .text_color(t.text_secondary)
                                        .child(pc.body),
                                )
                                .child(
                                    div()
                                        .pt(px(4.0))
                                        .flex()
                                        .items_center()
                                        .justify_end()
                                        .gap(px(8.0))
                                        .child(
                                            fluent_btn(t, false)
                                                .id("global-confirm-cancel")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.state.lock().pending_confirm = None;
                                                    cx.notify();
                                                }))
                                                .child("Cancel"),
                                        )
                                        .child(
                                            div()
                                                .id("global-confirm-ok")
                                                .h(px(30.0))
                                                .px(px(14.0))
                                                .rounded(px(5.0))
                                                .bg(if danger { t.danger } else { t.accent })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(if danger {
                                                    rgb(0xffffff)
                                                } else {
                                                    t.accent_text
                                                })
                                                .hover(move |s| s.opacity(0.9))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let profile_changed={
                                                        let mut s = this.state.lock();
                                                        s.pending_confirm = None;
                                                        let asr=s.settings_selected_asr_profile_id.clone();
                                                        let tl=s.settings_selected_tl_profile_id.clone();
                                                        let tts=s.settings_selected_tts_profile_id.clone();
                                                        on_ok(&mut s);
                                                        asr!=s.settings_selected_asr_profile_id
                                                            || tl!=s.settings_selected_tl_profile_id
                                                            || tts!=s.settings_selected_tts_profile_id
                                                    };
                                                    if profile_changed {
                                                        this.load_selected_settings_profiles_into_inputs(cx);
                                                    }
                                                    cx.notify();
                                                }))
                                                .child(pc.confirm_label),
                                        ),
                                ),
                        ),
                )
            })
    }
}
