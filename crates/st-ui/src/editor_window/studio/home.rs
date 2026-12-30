use super::*;
use crate::state::EditorState;

impl SubtitleEditorWindow {
    pub(in crate::editor_window) fn home_page(
        &mut self,
        t: FluentTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        use crate::state::{MediaHubFilter, MediaHubSort};
        use st_core::MediaProjectStatus;

        let (all_projects, title, importing, animated) = {
            let s = self.state.lock();
            (
                s.media_projects.clone(),
                s.editor.transcript.title.clone(),
                s.editor.importing,
                s.config.animations.enabled,
            )
        };
        let total_all = all_projects.len();
        let query = self.hub_search.read(cx).value().trim().to_lowercase();
        let filter = self.hub_filter.clone();
        let sort = self.hub_sort;

        let mut filtered: Vec<_> = all_projects
            .into_iter()
            .filter(|p| {
                let match_filter = match &filter {
                    MediaHubFilter::All => true,
                    MediaHubFilter::Favorites => p.favorite,
                    MediaHubFilter::Missing => p.has_missing_files(),
                    MediaHubFilter::Status(st) => p.status == *st,
                    MediaHubFilter::Diarized => p.diarized,
                    MediaHubFilter::Translated => p
                        .target_lang
                        .as_deref()
                        .is_some_and(|l| !l.trim().is_empty()),
                    MediaHubFilter::Tag(tag) => p.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)),
                };
                if !match_filter {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                p.title.to_lowercase().contains(&query)
                    || p.tags.iter().any(|t| t.to_lowercase().contains(&query))
                    || p.notes.to_lowercase().contains(&query)
                    || p.source_lang.to_lowercase().contains(&query)
                    || p.target_lang
                        .as_deref()
                        .is_some_and(|l| l.to_lowercase().contains(&query))
                    || p.asr_engine.to_lowercase().contains(&query)
                    || p.translator
                        .as_deref()
                        .is_some_and(|tr| tr.to_lowercase().contains(&query))
                    || p.media_path
                        .as_deref()
                        .is_some_and(|m| m.to_lowercase().contains(&query))
            })
            .collect();

        match sort {
            MediaHubSort::LastOpened => filtered.sort_by(|a, b| {
                b.last_opened_at
                    .as_deref()
                    .unwrap_or(&b.updated_at)
                    .cmp(a.last_opened_at.as_deref().unwrap_or(&a.updated_at))
            }),
            MediaHubSort::Newest => filtered.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
            MediaHubSort::TitleAsc => {
                filtered.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            }
            MediaHubSort::DurationDesc => {
                filtered.sort_by(|a, b| b.duration_ms.cmp(&a.duration_ms))
            }
            MediaHubSort::CueCountDesc => filtered.sort_by(|a, b| b.cue_count.cmp(&a.cue_count)),
        }

        let per_page = 8usize;
        let total_filtered = filtered.len();
        let total_pages = total_filtered.div_ceil(per_page).max(1);
        self.hub_page = self.hub_page.min(total_pages - 1);
        let safe_page = self.hub_page;
        let start = safe_page * per_page;
        let end = (start + per_page).min(total_filtered);

        let filter_label = match &filter {
            MediaHubFilter::All => "All projects".into(),
            MediaHubFilter::Favorites => "Favorites".into(),
            MediaHubFilter::Missing => "Missing files".into(),
            MediaHubFilter::Diarized => "Diarized".into(),
            MediaHubFilter::Translated => "Translated".into(),
            MediaHubFilter::Status(st) => st.label().into(),
            MediaHubFilter::Tag(tag) => format!("Tag: {tag}"),
        };
        let filter_opts = vec![
            DropdownOption::simple("all", "All projects", matches!(filter, MediaHubFilter::All)),
            DropdownOption::simple(
                "favorites",
                "Favorites",
                matches!(filter, MediaHubFilter::Favorites),
            ),
            DropdownOption::simple(
                "missing",
                "Missing files",
                matches!(filter, MediaHubFilter::Missing),
            ),
            DropdownOption::simple(
                "diarized",
                "Diarized",
                matches!(filter, MediaHubFilter::Diarized),
            ),
            DropdownOption::simple(
                "translated",
                "Translated",
                matches!(filter, MediaHubFilter::Translated),
            ),
            DropdownOption::simple(
                "st:unreviewed",
                "Unreviewed",
                filter == MediaHubFilter::Status(MediaProjectStatus::Unreviewed),
            ),
            DropdownOption::simple(
                "st:in_progress",
                "In Progress",
                filter == MediaHubFilter::Status(MediaProjectStatus::InProgress),
            ),
            DropdownOption::simple(
                "st:completed",
                "Completed",
                filter == MediaHubFilter::Status(MediaProjectStatus::Completed),
            ),
            DropdownOption::simple(
                "st:archived",
                "Archived",
                filter == MediaHubFilter::Status(MediaProjectStatus::Archived),
            ),
        ];
        let sort_opts: Vec<DropdownOption> = [
            MediaHubSort::LastOpened,
            MediaHubSort::Newest,
            MediaHubSort::TitleAsc,
            MediaHubSort::DurationDesc,
            MediaHubSort::CueCountDesc,
        ]
        .into_iter()
        .map(|s| DropdownOption::simple(s.id(), s.label(), s == sort))
        .collect();
        let has_active_filter = !query.is_empty() || !matches!(filter, MediaHubFilter::All);

        use crate::pages::batch::{
            ProjectHoverCard, language_pill, media_preview, project_facts, status_pill,
            styled_tag_chip,
        };
        let scroll = &self.recent_scroll;
        let cards: Vec<_> = filtered[start..end]
            .iter()
            .cloned()
            .map(|p| {
                let cover = p
                    .media_path
                    .as_ref()
                    .and_then(|path| self.recent_images.get(path.into(), &self.state));
                let facts = project_facts(&p);
                let hover_proj = p.clone();
                let missing = p.has_missing_files();
                let updated = p.last_opened_at.as_ref().unwrap_or(&p.updated_at);
                let date = chrono::DateTime::parse_from_rfc3339(updated)
                    .ok()
                    .map(|d| {
                        d.with_timezone(&chrono::Local)
                            .format("%d %b %Y, %H:%M")
                            .to_string()
                    })
                    .unwrap_or_default();
                let id = p.id.clone();
                let tags = p.tags.clone();
                div()
                    .id(SharedString::from(id))
                    .debug_selector(|| "editor-recent".into())
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .p(px(11.))
                    .rounded(px(8.))
                    .bg(t.bg_card)
                    .border_1()
                    .border_color(t.border_subtle)
                    .text_xs()
                    .cursor_pointer()
                    .hover(move |d| d.bg(t.bg_control_hover).border_color(t.accent.opacity(0.6)))
                    .tooltip(move |_, cx| ProjectHoverCard::view(hover_proj.clone(), t, cx))
                    .child(
                        media_preview(t, cover, p.media_path.is_none())
                            .w(px(116.))
                            .h(px(66.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(
                                div()
                                    .text_sm()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(p.title.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.))
                                    .min_w(px(0.))
                                    .child(language_pill(t, &p))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .text_color(t.text_secondary)
                                            .truncate()
                                            .child(facts[0].1.clone()),
                                    ),
                            )
                            .when(!tags.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.))
                                        .overflow_hidden()
                                        .children(
                                            tags.iter().take(4).map(|tg| styled_tag_chip(t, tg)),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(5.))
                            .child(status_pill(t, p.status, missing))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(t.text_muted)
                                    .child(date),
                            ),
                    )
                    .child(fluent_icon("chevron-right", 15., t.text_secondary))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        if AppState::open_media_project_in_editor(a.state.clone(), p.id.clone()) {
                            a.lane = Lane::Subtitle;
                            a.panel = Panel::Edit;
                            a.refresh_inputs(cx);
                            cx.notify();
                        }
                    }))
            })
            .collect();
        div()
            .size_full().bg(t.bg_window).text_color(t.text_primary)
            .flex().justify_center()
            .on_mouse_move(|ev,w,_| {handle_scrollbar_drag_move(ev,w);})
            .on_mouse_up(MouseButton::Left, |_,_,_|{end_scrollbar_drag();})
            .child(div().w(px(960.)).max_w_full().h_full().p(px(24.)).flex().flex_col().gap(px(14.))
                .child(div().flex().items_center().gap(px(12.)).flex_shrink_0()
                    .child(fluent_icon("editor",26.,t.accent))
                    .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child("Subtitle Editor")))
                .when(importing, |el| el.child(video::loading(t, "Reading subtitles…", animated)))
                .child(group_box(t).flex().flex_col().gap(px(10.)).flex_shrink_0()
                    .child(div().flex().gap(px(10.)).items_center()
                        .child(div().text_xs().text_color(t.text_secondary).child("Current session"))
                        .child(div().flex_1().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(title)))
                    .child(div().flex().flex_wrap().gap(px(8.))
                            .child(
                                fluent_btn(t, true)
                                    .id("resume")
                                    .child("Continue editing")
                                    .on_click(cx.listener(|a, _, _, cx| {
                                        AppState::check_editor_freshness(&a.state);
                                        a.state.lock().editor.home = false;
                                        a.panel = Panel::Edit;
                                        a.refresh_inputs(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("new")
                                    .child("New project")
                                    .on_click(cx.listener(|a, _, _, cx| {
                                        {
                                            let mut s = a.state.lock();
                                            s.editor = EditorState {
                                                home: false,
                                                duration_ms: 30000,
                                                ..Default::default()
                                            };
                                            s.active_editor_project_id = None;
                                        }
                                        a.panel = Panel::Edit;
                                        a.refresh_inputs(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("open")
                                    .child("Open subtitles...")
                                    .on_click(cx.listener(|a, _, _, _| a.import_subtitles(true))),
                            ),
                    )
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_shrink_0()
                        .child(section_label(t, "HUB PROJECTS"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(format!("{total_filtered} of {total_all}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .flex_wrap()
                        .flex_shrink_0()
                        .child(div().flex_1().min_w(px(220.)).child(self.hub_search.clone()))
                        .child(
                            combo_trigger(t, filter_label, false)
                                .id("editor-hub-filter")
                                .debug_selector(|| "editor-hub-filter".into())
                                .w(px(155.))
                                .h(px(28.))
                                .flex_shrink_0()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |a, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let req = a.hub_filter_req.clone();
                                        DropdownPopupWindow::open(
                                            a.state.clone(),
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    180.0,
                                                ),
                                                width: 180.0,
                                                max_height: 300.0,
                                                searchable: false,
                                                options: filter_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let next = match val.as_str() {
                                                        "favorites" => MediaHubFilter::Favorites,
                                                        "missing" => MediaHubFilter::Missing,
                                                        "diarized" => MediaHubFilter::Diarized,
                                                        "translated" => MediaHubFilter::Translated,
                                                        "st:unreviewed" => MediaHubFilter::Status(
                                                            MediaProjectStatus::Unreviewed,
                                                        ),
                                                        "st:in_progress" => MediaHubFilter::Status(
                                                            MediaProjectStatus::InProgress,
                                                        ),
                                                        "st:completed" => MediaHubFilter::Status(
                                                            MediaProjectStatus::Completed,
                                                        ),
                                                        "st:archived" => MediaHubFilter::Status(
                                                            MediaProjectStatus::Archived,
                                                        ),
                                                        _ => MediaHubFilter::All,
                                                    };
                                                    *req.lock() = Some(next);
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            combo_trigger(t, sort.label(), false)
                                .id("editor-hub-sort")
                                .debug_selector(|| "editor-hub-sort".into())
                                .w(px(155.))
                                .h(px(28.))
                                .flex_shrink_0()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |a, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let req = a.hub_sort_req.clone();
                                        DropdownPopupWindow::open(
                                            a.state.clone(),
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    180.0,
                                                ),
                                                width: 180.0,
                                                max_height: 220.0,
                                                searchable: false,
                                                options: sort_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    *req.lock() = Some(MediaHubSort::from_id(&val));
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .when(has_active_filter, |d| {
                            d.child(
                                fluent_btn(t, false)
                                    .id("editor-hub-clear")
                                    .h(px(28.))
                                    .child("Clear")
                                    .on_click(cx.listener(|a, _, _, cx| {
                                        a.hub_search.update(cx, |i, cx| i.set_value("", cx));
                                        a.hub_filter = MediaHubFilter::All;
                                        a.hub_page = 0;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(div().relative().flex_1().min_h(px(0.))
                .child(div().id("editor-recents").size_full().overflow_y_scroll().track_scroll(scroll)
                .child(div().flex().flex_col().gap(px(8.)).pr(px(12.))
                    .when(cards.is_empty(), |d| d.child(group_box(t).p(px(20.)).flex().gap(px(12.)).items_center()
                        .child(fluent_icon("library",22.,t.text_muted))
                        .child(div().text_sm().text_color(t.text_secondary).child(if total_all == 0 {
                            "Import media in Hub or finish a batch job to see projects here."
                        } else {
                            "No projects match your search or filter."
                        }))))
                    .children(cards)))
                    .child(fluent_v_scrollbar(t,scroll)))
                .child(fluent_pagination_bar(
                    t,
                    "editor-hub",
                    safe_page,
                    per_page,
                    total_filtered,
                    cx.listener(|a, _, _, cx| {
                        a.hub_page = 0;
                        cx.notify();
                    }),
                    cx.listener(|a, _, _, cx| {
                        a.hub_page = a.hub_page.saturating_sub(1);
                        cx.notify();
                    }),
                    cx.listener(move |a, _, _, cx| {
                        a.hub_page = (a.hub_page + 1).min(total_pages - 1);
                        cx.notify();
                    }),
                    cx.listener(move |a, _, _, cx| {
                        a.hub_page = total_pages - 1;
                        cx.notify();
                    }),
                )))
    }

    pub(super) fn import_subtitles(&self, new: bool) {
        let st = self.state.clone();
        let expected = st.lock().editor.transcript.id;
        std::thread::spawn(move || {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Subtitles", &["srt", "vtt", "json"])
                .pick_file()
            else {
                return;
            };
            let title = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            {
                let mut s = st.lock();
                if s.editor.transcript.id != expected || s.editor.importing {
                    return;
                }
                s.editor.importing = true;
                s.editor.changed();
            }
            let tr = std::fs::read_to_string(&path).ok().and_then(|raw| {
                match path.extension()?.to_str()?.to_lowercase().as_str() {
                    "json" => Transcript::from_json_compat(&raw).ok(),
                    "vtt" => Some(import_vtt(&raw, title.clone())),
                    _ => Some(import_srt(&raw, title.clone())),
                }
            });
            let mut s = st.lock();
            if s.editor.transcript.id != expected {
                return;
            }
            s.editor.importing = false;
            let Some(tr) = tr else {
                s.editor.message = "Unable to read subtitles.".into();
                s.editor.changed();
                s.set_notice(InfoSeverity::Error, "Unable to read subtitles.");
                return;
            };
            if new {
                let revision = s.editor.revision;
                s.editor = EditorState {
                    transcript: tr,
                    home: false,
                    revision,
                    ..Default::default()
                };
                s.active_editor_project_id = None;
            } else {
                s.editor.push_undo();
                s.editor.transcript.add_track(title, tr.segments);
            }
            s.editor.selected_index = (!s.editor.transcript.segments.is_empty()).then_some(0);
            s.editor.changed();
            let media = s.editor.transcript.media_path.clone();
            drop(s);
            if new && let Some(path) = media {
                AppState::attach_audio(st, path.into(), 0);
            }
        });
    }
}
