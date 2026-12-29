use super::*;

impl SubtitleEditorWindow {
    pub(in crate::editor_window) fn refresh_inputs(&mut self, cx: &mut Context<Self>) {
        self.typing = None;
        let (idx, name, a, b, duration) = {
            let s = self.state.lock();
            let ed = &s.editor;
            self.revision = ed.revision;
            let seg = ed
                .selected_index
                .and_then(|i| ed.transcript.segments.get(i));
            (
                ed.selected_index,
                if self.lane == Lane::Translation {
                    ed.transcript.translation_name.clone()
                } else {
                    ed.transcript.track_name.clone()
                },
                seg.map(|s| s.text.clone()).unwrap_or_default(),
                seg.and_then(|s| s.translated_text.clone())
                    .unwrap_or_default(),
                seg.map(|s| st_core::subtitle::fmt_vtt_ts(s.duration_ms()))
                    .unwrap_or_default(),
            )
        };
        self.cue_page = idx.unwrap_or(0) / 100;
        for (input, value) in [(&self.track_input, name), (&self.duration_input, duration)] {
            if input.read(cx).value() != value {
                input.update(cx, |i, cx| i.set_value(value, cx));
            }
        }
        for (input, value) in [(&self.text_input, a), (&self.tl_input, b)] {
            if input.read(cx).value() != value {
                input.update(cx, |i, cx| i.set_value(value, cx));
            }
        }
    }

    pub(in crate::editor_window) fn splitter(
        &self,
        t: FluentTheme,
        vertical: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(if vertical {
                "preview-divider"
            } else {
                "timeline-divider"
            })
            .bg(t.border_control)
            .rounded(px(3.0))
            .flex_shrink_0()
            .hover(move |d| d.bg(t.accent))
            .when(vertical, |d| {
                d.w(px(5.0)).h_full().cursor(CursorStyle::ResizeLeftRight)
            })
            .when(!vertical, |d| {
                d.h(px(5.0))
                    .mx(px(10.0))
                    .mb(px(5.0))
                    .cursor(CursorStyle::ResizeUpDown)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |a, _, _, cx| {
                    a.resizing = Some(vertical);
                    cx.stop_propagation();
                }),
            )
    }

    pub(in crate::editor_window) fn commands(
        &mut self,
        t: FluentTheme,
        undo: bool,
        redo: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let (streams, index, message, title, has_media, ext_notice) = {
            let s = self.state.lock();
            let ed = &s.editor;
            (
                ed.streams.clone(),
                ed.audio_index,
                ed.message.clone(),
                if ed.dirty() {
                    format!("{} *", ed.transcript.title)
                } else {
                    ed.transcript.title.clone()
                },
                ed.transcript
                    .media_path
                    .as_deref()
                    .is_some_and(|p| !p.trim().is_empty()),
                ed.external_update_notice.clone(),
            )
        };
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .bg(t.bg_window)
            .px(px(12.0))
            .py(px(6.0))
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_wrap()
                    .child(guarded_icon_btn(
                        t,
                        "home",
                        "library",
                        false,
                        ActionGuard::ready("Editor home"),
                        cx.listener(|a, _, _, cx| a.prompt(Confirm::Home, cx)),
                    ))
                    .child(
                        div()
                            .text_sm()
                            .max_w(px(200.0))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .when(self.panel != Panel::Deliver, |row| {
                        row.child(
                            fluent_btn(t, false)
                                .id("media")
                                .child("Attach media...")
                                .on_click(cx.listener(|a, _, _, _| {
                                    a.pick_media();
                                })),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("add-sub")
                                .child("Import track...")
                                .on_click(cx.listener(|a, _, _, _| a.import_subtitles(false))),
                        )
                        .when(streams.len() > 1, |d| {
                            d.child(
                                combo_trigger(
                                    t,
                                    streams.get(index).cloned().unwrap_or_default(),
                                    false,
                                )
                                .id("audio-stream")
                                .w(px(210.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                                        let st = a.state.clone();
                                        DropdownPopupWindow::open(
                                            st.clone(),
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    w, e.position, 280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 260.0,
                                                searchable: false,
                                                options: streams
                                                    .iter()
                                                    .enumerate()
                                                    .map(|(i, n)| {
                                                        DropdownOption::simple(
                                                            i.to_string(),
                                                            n,
                                                            i == index,
                                                        )
                                                    })
                                                    .collect(),
                                                on_select: Arc::new(move |v| {
                                                    let path = st
                                                        .lock()
                                                        .editor
                                                        .transcript
                                                        .media_path
                                                        .clone();
                                                    if let (Some(path), Ok(i)) = (path, v.parse()) {
                                                        AppState::attach_audio(
                                                            st.clone(),
                                                            path.into(),
                                                            i,
                                                        );
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                            )
                        })
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_xs()
                            .truncate()
                            .text_color(t.text_secondary)
                            .child(message),
                    )
                    .when(self.panel != Panel::Deliver, |d| {
                        d.child(guarded_icon_btn(
                            t,
                            "undo",
                            "undo",
                            false,
                            ActionGuard::check(undo, "Undo  ·  Ctrl/Cmd+Z", "No edits to undo"),
                            cx.listener(|a, _, _, cx| {
                                a.state.lock().editor.undo();
                                a.refresh_inputs(cx);
                                cx.notify();
                            }),
                        ))
                        .child(guarded_icon_btn(
                            t,
                            "redo",
                            "redo",
                            false,
                            ActionGuard::check(
                                redo,
                                "Redo  ·  Ctrl/Cmd+Shift+Z",
                                "No edits to redo",
                            ),
                            cx.listener(|a, _, _, cx| {
                                a.state.lock().editor.redo();
                                a.refresh_inputs(cx);
                                cx.notify();
                            }),
                        ))
                    })
                    .when(self.panel != Panel::Deliver, |d| {
                        d.child(guarded_btn(
                            t,
                            "reprocess-media",
                            false,
                            ActionGuard::check(
                                has_media,
                                "Send this media file to Batch Process (locked cues are preserved)",
                                "Attach a video or audio file first",
                            ),
                            cx.listener(|a, _, _, cx| {
                                let needs_save = {
                                    let s = a.state.lock();
                                    s.editor.dirty() || s.active_editor_project_id.is_none()
                                };
                                if needs_save {
                                    a.prompt(Confirm::Reprocess, cx);
                                } else {
                                    let mut s = a.state.lock();
                                    if let Some(pid) = s.active_editor_project_id.clone() {
                                        s.reprocess_project = Some(pid);
                                        s.media_hub_tab = crate::state::MediaHubTab::LibraryHub;
                                        let _ = s.ui_tx.send(crate::state::UiEvent::ShowMainWindow);
                                        s.notify_ui();
                                    }
                                }
                            }),
                        )
                        .debug_selector(|| "editor-reprocess-btn".into())
                        .child(fluent_icon(
                            "batch",
                            13.0,
                            if has_media { t.accent } else { t.text_muted },
                        ))
                        .child("Reprocess…"))
                    })
                    .child(
                        fluent_btn(t, false)
                            .id("save-hub")
                            .child(fluent_icon("save", 15., t.text_primary))
                            .child("Save")
                            .on_click(cx.listener(|a, _, _, cx| a.prompt(Confirm::Save, cx))),
                    ),
            )
            .when_some(ext_notice, |d, note| {
                d.child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(5.0))
                        .bg(rgba(0xf59e0b18))
                        .border_1()
                        .border_color(rgba(0xf59e0b44))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(fluent_icon("info", 13.0, t.warning))
                                .child(note),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("editor-reload-hub")
                                .h(px(24.0))
                                .px(px(9.0))
                                .on_click(cx.listener(|a, _, _, cx| {
                                    let pid = a.state.lock().active_editor_project_id.clone();
                                    if let Some(id) = pid {
                                        a.state.lock().editor.checkpoint = None;
                                        AppState::open_media_project_in_editor(a.state.clone(), id);
                                    }
                                    cx.notify();
                                }))
                                .child("Reload from Hub"),
                        ),
                )
            })
    }

    pub(in crate::editor_window) fn workspace_switch(
        &self,
        t: FluentTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let jobs = self.delivery.queue.lock().jobs.len();
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .h(px(42.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(t.border_subtle)
            .bg(t.bg_card)
            .children(
                [(false, "Edit", "editor"), (true, "Deliver", "export")]
                    .into_iter()
                    .map(|(deliver, label, icon)| {
                        let active = (self.panel == Panel::Deliver) == deliver;
                        div()
                            .id(("workspace", deliver as usize))
                            .h_full()
                            .w(px(140.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .gap(px(8.))
                            .text_sm()
                            .border_b_2()
                            .border_color(if active { t.accent } else { t.bg_card })
                            .text_color(if active { t.accent } else { t.text_secondary })
                            .hover(move |d| d.bg(t.bg_control_hover))
                            .child(fluent_icon(
                                icon,
                                16.,
                                if active { t.accent } else { t.text_secondary },
                            ))
                            .child(label)
                            .when(deliver && jobs > 0, |d| {
                                d.child(badge(t.bg_control, t.text_secondary, jobs.to_string()))
                            })
                            .on_click(cx.listener(move |a, _, w, cx| {
                                if !active {
                                    if deliver {
                                        *a.delivery.track.lock() = None;
                                        a.previous_panel = a.panel;
                                        let mut s = a.state.lock();
                                        if s.editor.clock.is_some() {
                                            s.editor.toggle_playback();
                                        }
                                        a.panel = Panel::Deliver;
                                    } else {
                                        a.panel = a.previous_panel;
                                    }
                                    w.focus(&a.focus, cx);
                                    cx.notify();
                                }
                            }))
                    }),
            )
    }

    pub(in crate::editor_window) fn workspace_tabs(
        &self,
        t: FluentTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .p(px(6.0))
            .gap(px(6.0))
            .flex_shrink_0()
            .border_b_1()
            .border_color(t.border_subtle)
            .children(
                [
                    (Panel::Edit, "Cues"),
                    (Panel::Style, "Style"),
                    (Panel::Tracks, "Tracks"),
                    (Panel::Tools, "Timing tools"),
                ]
                .into_iter()
                .map(|(panel, label)| {
                    pivot_tab(t, label, self.panel == panel)
                        .id(label)
                        .on_click(cx.listener(move |a, _, w, cx| {
                            a.panel = panel;
                            if panel == Panel::Tracks {
                                a.refresh_inputs(cx);
                            }
                            w.focus(&a.focus, cx);
                            cx.notify();
                        }))
                }),
            )
    }

    pub(in crate::editor_window) fn workspace_panel(
        &self,
        t: FluentTheme,
        tr: &Transcript,
        cx: &mut Context<Self>,
    ) -> Div {
        let has_tracks = !tr.other_tracks.is_empty();
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .text_xs();
        let content = div()
            .p(px(14.0))
            .pr(px(22.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_xs();
        let body = if self.panel == Panel::Style {
            self.style_panel(content, t, tr, cx)
        } else if self.panel == Panel::Tracks {
            let translated = self.lane == Lane::Translation;
            let filled = tr
                .segments
                .iter()
                .filter(|seg| {
                    seg.translated_text
                        .as_deref()
                        .is_some_and(|text| !text.trim().is_empty())
                })
                .count();
            let mut list = div().flex().flex_col().gap(px(5.));
            for lane in tracks::rows(tr, true) {
                let name = lane.name(tr);
                let segments = lane.segments(tr);
                let detail = if lane.linked() {
                    let count = segments
                        .iter()
                        .filter(|s| {
                            s.translated_text
                                .as_ref()
                                .is_some_and(|s| !s.trim().is_empty())
                        })
                        .count();
                    if count == 0 {
                        "Add translation".into()
                    } else {
                        format!("{count} / {} linked", segments.len())
                    }
                } else {
                    format!("{} cues", segments.len())
                };
                let active = lane == self.lane;
                let linked = lane.linked();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("manage-{lane:?}")))
                        .ml(px(if linked { 16. } else { 0. }))
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .cursor_pointer()
                        .bg(if active {
                            t.accent.opacity(0.12)
                        } else {
                            t.bg_input
                        })
                        .border_1()
                        .border_color(if active { t.accent } else { t.border_subtle })
                        .hover(move |d| d.bg(t.bg_control_hover))
                        .child(fluent_icon(
                            if linked { "translate" } else { "editor" },
                            15.,
                            if active { t.accent } else { t.text_secondary },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(div().text_color(t.text_secondary).child(detail))
                        .child(div().text_color(t.accent).child(if active {
                            "Focused"
                        } else {
                            "Focus"
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |a, ev: &MouseDownEvent, w, cx| {
                                a.track_menu(lane, ev.position, w, cx)
                            }),
                        )
                        .on_click(cx.listener(move |a, _, w, cx| {
                            w.focus(&a.focus, cx);
                            if lane.other().is_some() {
                                a.track_action(lane, "focus", cx);
                            } else {
                                a.lane = lane;
                                a.refresh_inputs(cx);
                                cx.notify();
                            }
                        })),
                );
            }
            let controls =
                row.child(div().w(px(160.)).child(self.track_input.clone()))
                    .child(
                        fluent_btn(t, false)
                            .id("rename-track")
                            .child("Rename")
                            .on_click(cx.listener(move |a, _, _, cx| {
                                let name = a.track_input.read(cx).value().trim().to_owned();
                                if !name.is_empty() {
                                    let mut s = a.state.lock();
                                    s.editor.push_undo();
                                    if translated {
                                        s.editor.transcript.translation_name = name;
                                    } else {
                                        s.editor.transcript.track_name = name;
                                    }
                                    s.editor.changed();
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "edit-focused-track",
                            true,
                            ActionGuard::check(
                                !tr.segments.is_empty(),
                                "Edit selected cue",
                                "Add a cue first",
                            ),
                            cx.listener(move |a, _, w, cx| {
                                let idx = a.state.lock().editor.selected_index.unwrap_or(0);
                                a.select_cue_opt_seek(idx, false, cx);
                                a.panel = Panel::Edit;
                                let input = if translated {
                                    &a.tl_input
                                } else {
                                    &a.text_input
                                };
                                w.focus(&input.read(cx).focus_handle(cx), cx);
                                cx.notify();
                            }),
                        )
                        .child(if translated {
                            "Edit translation"
                        } else {
                            "Edit text"
                        }),
                    )
                    .when(translated, |el| {
                        el.child(
                            guarded_btn(
                                t,
                                "extract",
                                false,
                                ActionGuard::check(
                                    filled > 0,
                                    "Create a separate, independently timed track",
                                    "Add a translation first",
                                ),
                                cx.listener(|a, _, _, cx| {
                                    a.track_action(Lane::Translation, "extract", cx)
                                }),
                            )
                            .child("Copy to independent track"),
                        )
                    })
                    .when(!translated, |el| {
                        el.children(
                            [("copy-track", "Duplicate"), ("remove", "Remove…")]
                                .into_iter()
                                .filter(|(action, _)| *action != "remove" || has_tracks)
                                .map(|(action, label)| {
                                    fluent_btn(t, false).id(action).child(label).on_click(
                                        cx.listener(move |a, _, _, cx| {
                                            a.track_action(Lane::Subtitle, action, cx)
                                        }),
                                    )
                                }),
                        )
                    });
            content
                .child(div().flex().items_center().justify_between().child(section_label(t,"SUBTITLE TRACKS"))
                    .child(fluent_btn(t,false).id("new-track").child("New track")
                        .on_click(cx.listener(|a,_,_,cx|a.track_action(Lane::Subtitle,"new-track",cx)))))
                .child(list)
                .when(self.lane!=Lane::Audio,|d|d.child(controls))
                .child(div().text_color(t.text_secondary).child("Each translation follows its parent’s cue timing. Copy it to an independent track to trim or style it separately."))
                .child(self.audio_rows(t, cx))
        } else {
            let (selected, pos) = {
                let s = self.state.lock();
                (s.editor.selected_index, s.editor.playhead_ms)
            };
            let current = selected.and_then(|i| tr.segments.get(i));
            let overlaps = tr
                .segments
                .windows(2)
                .filter(|p| p[0].end_ms > p[1].start_ms)
                .count();
            let button =
                |id: &'static str, label: &'static str, enabled: bool, cx: &mut Context<Self>| {
                    guarded_btn(
                        t,
                        id,
                        false,
                        ActionGuard::check(enabled, label, "Select a suitable cue first"),
                        cx.listener(move |a, _, w, cx| {
                            let offset = a.shift_input.read(cx).value().trim().parse::<u32>().ok();
                            apply(&mut a.state.lock().editor, id, offset);
                            a.refresh_inputs(cx);
                            w.focus(&a.focus, cx);
                            cx.notify();
                        }),
                    )
                    .child(label)
                };
            content
                .child(section_label(t, "SELECTED CUE"))
                .child(
                    group_box(t)
                        .bg(t.bg_input)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .whitespace_normal()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(
                                    current
                                        .map(|s| s.text.clone())
                                        .unwrap_or_else(|| "Select a block in the timeline".into()),
                                ),
                        )
                        .when_some(current, |d, s| {
                            d.child(div().text_color(t.accent).child(format!(
                                "{}   →   {}      {:.2} s",
                                fmt_srt_ts(s.start_ms),
                                fmt_srt_ts(s.end_ms),
                                s.duration_ms() as f32 / 1000.0
                            )))
                        })
                        .child(
                            row.child(button(
                                "in",
                                "Set in   I",
                                current.is_some_and(|s| pos.saturating_add(100) <= s.end_ms),
                                cx,
                            ))
                            .child(button(
                                "out",
                                "Set out   O",
                                current.is_some_and(|s| pos >= s.start_ms.saturating_add(100)),
                                cx,
                            ))
                            .child(button("align", "Move to playhead", current.is_some(), cx))
                            .child(button(
                                "split",
                                if current.is_some_and(|s| s.start_ms < pos && pos < s.end_ms) {
                                    "Split at playhead"
                                } else {
                                    "Split in half"
                                },
                                current.is_some(),
                                cx,
                            ))
                            .child(button(
                                "merge",
                                "Merge next",
                                selected.is_some_and(|i| i + 1 < tr.segments.len()),
                                cx,
                            )),
                        ),
                )
                .child(self.regroup_panel(t, tr, selected, cx))
                .child(section_label(
                    t,
                    format!("ENTIRE TRACK   ·   {}", tr.track_name),
                ))
                .child(
                    group_box(t)
                        .bg(t.bg_input)
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child("Offset")
                                .child(div().w(px(92.0)).child(self.shift_input.clone()))
                                .child("ms")
                                .child(button("earlier", "Earlier", !tr.segments.is_empty(), cx))
                                .child(button("later", "Later", !tr.segments.is_empty(), cx)),
                        )
                        .child(div().h(px(1.0)).bg(t.border_subtle))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(8.0))
                                .items_center()
                                .child(format!("{overlaps} overlapping pairs"))
                                .child(button("sort", "Sort by time", tr.segments.len() > 1, cx))
                                .child(button("overlap", "Trim overlaps", overlaps > 0, cx)),
                        ),
                )
        };
        div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .child(
                div()
                    .id("editor-panel")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.panel_scroll)
                    .child(body),
            )
            .child(fluent_v_scrollbar(t, &self.panel_scroll))
    }

    pub(in crate::editor_window) fn timeline_menu(
        &mut self,
        pos: Point<Pixels>,
        rows: &[Lane],
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(b) = *self.timeline_bounds.lock() else {
            return;
        };
        let y = f32::from(pos.y - b.origin.y);
        if let Some(lane) = tracks::at(y, rows) {
            if lane == Lane::Audio || lane.other().is_some() {
                self.track_menu(lane, pos, w, cx);
                return;
            }
            self.lane = lane;
        }
        let idx = {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            let rel =
                (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0);
            let time = (rel * ed.duration_ms.max(1000) as f32) as u64;
            ed.playhead_ms = time;
            ed.player.seek_ms(time);
            if y >= tracks::RULER {
                ed.transcript
                    .segments
                    .iter()
                    .position(|seg| seg.start_ms <= time && time < seg.end_ms)
            } else {
                None
            }
        };
        if let Some(i) = idx {
            self.select_cue_opt_seek(i, false, cx);
        }
        self.context_menu(idx, pos, w, cx);
    }

    pub(in crate::editor_window) fn context_menu(
        &self,
        idx: Option<usize>,
        pos: Point<Pixels>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let st = self.state.clone();
        let mut options = Vec::new();
        if self.lane.linked() {
            if let Some(i) = idx {
                let s = st.lock();
                if s.editor
                    .transcript
                    .segments
                    .get(i)
                    .is_some_and(|seg| seg.translated_text.is_some())
                {
                    options.push(DropdownOption::simple(
                        "clear-translation",
                        "Clear translation",
                        false,
                    ));
                }
            }
        } else if let Some(i) = idx {
            let s = st.lock();
            let ed = &s.editor;
            if let Some(seg) = ed.transcript.segments.get(i) {
                options.push(DropdownOption::simple(
                    "lock-text",
                    if seg.text_locked {
                        "Unlock transcribed text"
                    } else {
                        "Lock transcribed text"
                    },
                    seg.text_locked,
                ));
                options.push(DropdownOption::simple(
                    "lock-tl",
                    if seg.translation_locked {
                        "Unlock translation"
                    } else {
                        "Lock translation"
                    },
                    seg.translation_locked,
                ));
                let inside = seg.start_ms < ed.playhead_ms && ed.playhead_ms < seg.end_ms;
                options.push(DropdownOption::simple(
                    "split",
                    if inside {
                        "Split at playhead"
                    } else {
                        "Split in half"
                    },
                    false,
                ));
                if i + 1 < ed.transcript.segments.len() {
                    options.push(DropdownOption::simple("merge", "Merge with next", false));
                }
                options.push(DropdownOption::simple(
                    "align",
                    "Move start to playhead",
                    false,
                ));
                options.push(DropdownOption::simple(
                    "duplicate",
                    "Duplicate after cue",
                    false,
                ));
                options.push(DropdownOption::simple("delete", "Delete cue", false));
            }
        } else {
            options.push(DropdownOption::simple("insert", "Insert cue here", false));
            options.push(DropdownOption::simple("fit", "Fit timeline", false));
            options.push(DropdownOption::simple("play", "Play / pause", false));
        }
        let lane = self.lane;
        let request = self.track_request.clone();
        if lane == Lane::Translation {
            options.push(DropdownOption::simple(
                "manage",
                "Manage translation…",
                false,
            ));
            options.push(DropdownOption::simple(
                "extract",
                "Copy translation to track",
                false,
            ));
        } else {
            options.push(DropdownOption::simple("manage", "Edit track…", false));
            options.push(DropdownOption::simple(
                "copy-track",
                "Duplicate track",
                false,
            ));
            options.push(DropdownOption::simple(
                "new-track",
                "New subtitle track",
                false,
            ));
        }
        DropdownPopupWindow::open(
            st.clone(),
            DropdownRequest {
                screen_origin: crate::dropdown_window::popup_at_pointer(w, pos),
                width: 230.0,
                max_height: 270.0,
                searchable: false,
                options,
                on_select: Arc::new(move |action| {
                    if matches!(
                        action.as_str(),
                        "manage" | "copy-track" | "new-track" | "extract"
                    ) {
                        *request.lock() = Some((lane, action));
                        return;
                    }
                    let mut s = st.lock();
                    apply(&mut s.editor, &action, None);
                }),
            },
            cx,
        );
    }
}
