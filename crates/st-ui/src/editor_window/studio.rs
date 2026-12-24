use super::*;
use crate::state::EditorState;
use std::path::PathBuf;

#[derive(PartialEq, Clone, Copy)]
pub(super) enum Panel {
    Edit,
    Tracks,
    Style,
    Tools,
    Deliver,
}

struct Job {
    transcript: Transcript,
    options: ExportOptions,
    formats: Vec<ExportFormat>,
    dir: PathBuf,
    status: String,
    progress: usize,
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    running: bool,
    dirty: bool,
}

#[derive(Default)]
pub(super) struct Delivery {
    queue: Arc<Mutex<Queue>>,
    formats: Option<Vec<ExportFormat>>,
    options: ExportOptions,
    dir: Arc<Mutex<Option<PathBuf>>>,
    track: Arc<Mutex<Option<usize>>>,
    config_scroll: ScrollHandle,
    scroll: ScrollHandle,
    page: usize,
}

impl Delivery {
    pub(super) fn needs_refresh(&self) -> bool {
        let mut q = self.queue.lock();
        std::mem::take(&mut q.dirty)
    }

    fn start(&self) {
        let queue = self.queue.clone();
        {
            let mut q = queue.lock();
            if q.running {
                return;
            }
            q.running = true;
        }
        std::thread::spawn(move || {
            loop {
                let (idx, tr, opts, formats, dir) = {
                    let mut q = queue.lock();
                    let Some(idx) = q.jobs.iter().position(|j| j.status == "Queued") else {
                        q.running = false;
                        q.dirty = true;
                        return;
                    };
                    q.dirty = true;
                    let j = &mut q.jobs[idx];
                    j.status = "Writing".into();
                    (
                        idx,
                        j.transcript.clone(),
                        j.options.clone(),
                        j.formats.clone(),
                        j.dir.clone(),
                    )
                };
                let stem = format!("{} - {}", tr.title, tr.track_name).replace(
                    ['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\n', '\r'],
                    "_",
                );
                let mut error = None;
                for fmt in formats {
                    match export_transcript_to_file(&tr, &dir, &stem, fmt, &opts) {
                        Ok(_) => {
                            let mut q = queue.lock();
                            q.jobs[idx].progress += 1;
                            q.dirty = true;
                        }
                        Err(e) => {
                            error = Some(e.to_string());
                            break;
                        }
                    }
                }
                let mut q = queue.lock();
                q.jobs[idx].status = error.unwrap_or_else(|| "Complete".into());
                q.dirty = true;
            }
        });
    }
}

impl SubtitleEditorWindow {
    pub(super) fn refresh_inputs(&mut self, cx: &mut Context<Self>) {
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
        for (input, value) in [
            (&self.track_input, name),
            (&self.duration_input, duration),
            (&self.text_input, a),
            (&self.tl_input, b),
        ] {
            if input.read(cx).value() != value {
                input.update(cx, |i, cx| i.set_value(value, cx));
            }
        }
    }

    pub(super) fn home_page(&mut self, t: FluentTheme, cx: &mut Context<Self>) -> Div {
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

        use crate::pages::batch::{media_preview, project_facts};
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
                let status = p.status.label();
                let extra = facts
                    .iter()
                    .skip(1)
                    .map(|(_, text)| text.as_str())
                    .collect::<Vec<_>>()
                    .join("    ·    ");
                let updated = p.last_opened_at.as_ref().unwrap_or(&p.updated_at);
                let date = chrono::DateTime::parse_from_rfc3339(updated)
                    .ok()
                    .map(|d| {
                        d.with_timezone(&chrono::Local)
                            .format("%d %b %Y")
                            .to_string()
                    })
                    .unwrap_or_default();
                let id = p.id.clone();
                let card = div()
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
                    .child(
                        media_preview(t, cover, p.media_path.is_none())
                            .w(px(132.))
                            .h(px(76.)),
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
                                    .text_color(t.text_secondary)
                                    .truncate()
                                    .child(facts[0].1.clone()),
                            )
                            .child(
                                div()
                                    .text_color(t.text_secondary)
                                    .truncate()
                                    .child(extra.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(6.))
                            .child(div().text_color(t.accent).child(status))
                            .child(div().text_color(t.text_muted).child(date)),
                    )
                    .child(fluent_icon("chevron-right", 15., t.text_secondary))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        if AppState::open_media_project_in_editor(a.state.clone(), p.id.clone()) {
                            a.lane = Lane::Subtitle;
                            a.panel = Panel::Edit;
                            a.refresh_inputs(cx);
                            cx.notify();
                        }
                    }));
                with_fluent_tooltip(card, t, extra, false)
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

    fn import_subtitles(&self, new: bool) {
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

    pub(super) fn splitter(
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

    pub(super) fn commands(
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

    pub(super) fn workspace_switch(&self, t: FluentTheme, cx: &mut Context<Self>) -> Div {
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

    pub(super) fn workspace_tabs(&self, t: FluentTheme, cx: &mut Context<Self>) -> Div {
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

    pub(super) fn workspace_panel(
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
                            div().truncate().font_weight(FontWeight::SEMIBOLD).child(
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

    pub(super) fn timeline_menu(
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

    pub(super) fn context_menu(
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

    pub(super) fn delivery_page(&mut self, t: FluentTheme, cx: &mut Context<Self>) -> Div {
        let (tracks, base, active) = {
            let s = self.state.lock();
            let tr = &s.editor.transcript;
            let tracks = tracks::rows(tr, false)
                .into_iter()
                .filter(|lane| !lane.linked())
                .map(|lane| (lane.name(tr), lane.segments(tr).len(), lane.other()))
                .collect::<Vec<_>>();
            (tracks, s.paths.exports_dir.clone(), tr.track_index())
        };
        let target = self.delivery.track.clone();
        let selected = target.lock().unwrap_or(active).min(tracks.len() - 1);
        let selected_other = tracks[selected].2;
        let empty = tracks[selected].1 == 0;
        let picker = combo_trigger(
            t,
            format!("{}   ·   {} cues", tracks[selected].0, tracks[selected].1),
            false,
        )
        .id("delivery-track")
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                let target = target.clone();
                let queue = a.delivery.queue.clone();
                DropdownPopupWindow::open(
                    a.state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(w, e.position, 300.),
                        width: 300.,
                        max_height: 300.,
                        searchable: tracks.len() > 8,
                        options: tracks
                            .iter()
                            .enumerate()
                            .map(|(i, (name, count, _))| {
                                DropdownOption::simple(
                                    i.to_string(),
                                    format!("{name}   ·   {count} cues"),
                                    i == selected,
                                )
                            })
                            .collect(),
                        on_select: Arc::new(move |v| {
                            if let Ok(index) = v.parse() {
                                *target.lock() = Some(index);
                                queue.lock().dirty = true;
                            }
                        }),
                    },
                    cx,
                );
            }),
        );
        let dir = self.delivery.dir.lock().clone().unwrap_or(base);
        let formats = self
            .delivery
            .formats
            .get_or_insert_with(|| vec![ExportFormat::Srt])
            .clone();
        let opts = self.delivery.options.clone();
        let (jobs, total, running) = {
            let q = self.delivery.queue.lock();
            let total = q.jobs.len();
            self.delivery.page = self.delivery.page.min(total.saturating_sub(1) / 10);
            let rows = q
                .jobs
                .iter()
                .enumerate()
                .skip(self.delivery.page * 10)
                .take(10)
                .map(|(i, j)| {
                    (
                        i,
                        format!("{}   ·   {}", j.transcript.title, j.transcript.track_name),
                        j.status.clone(),
                        j.progress,
                        j.formats
                            .iter()
                            .map(|f| f.extension().to_uppercase())
                            .collect::<Vec<_>>(),
                        j.dir.clone(),
                    )
                })
                .collect::<Vec<_>>();
            (rows, total, q.running)
        };
        let pending = self
            .delivery
            .queue
            .lock()
            .jobs
            .iter()
            .any(|j| j.status == "Queued");
        let config =
            group_box(t)
                .w_full()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(section_label(t, "SUBTITLE TRACK"))
                .child(picker)
                .child(section_label(t, "FORMATS"))
                .child(div().flex().flex_wrap().gap(px(12.0)).children(
                    ExportFormat::all().iter().map(|&fmt| {
                        div()
                            .id(fmt.extension())
                            .cursor_pointer()
                            .child(fluent_checkbox(
                                t,
                                formats.contains(&fmt),
                                fmt.extension().to_uppercase(),
                            ))
                            .on_click(cx.listener(move |a, _, _, cx| {
                                let f = a.delivery.formats.get_or_insert_default();
                                if f.contains(&fmt) {
                                    f.retain(|v| v != &fmt);
                                } else {
                                    f.push(fmt);
                                }
                                cx.notify();
                            }))
                    }),
                ))
                .child(
                    div()
                        .text_color(t.text_secondary)
                        .flex().flex_col().gap(px(4.))
                        .when(formats.contains(&ExportFormat::Ass), |d| d.child("ASS · Font, size, emphasis, colors, outline, shadow and position"))
                        .when(formats.contains(&ExportFormat::Vtt), |d| d.child("VTT · Bold, italic, underline and placement. Other styles are omitted."))
                        .when(formats.contains(&ExportFormat::Json), |d| d.child("JSON · All editable tracks, timing and cue styles"))
                        .when(formats.iter().any(|f| !matches!(f, ExportFormat::Ass | ExportFormat::Vtt | ExportFormat::Json)), |d| {
                            let names = formats.iter().filter(|f| !matches!(f, ExportFormat::Ass | ExportFormat::Vtt | ExportFormat::Json))
                                .map(|f| f.extension().to_uppercase()).collect::<Vec<_>>().join(", ");
                            d.child(div().text_color(t.warning).child(format!("{names} · Cue styling will be omitted")))
                        }),
                )
                .child(section_label(t, "CAPTIONS"))
                .children(
                    [
                        ("Translation", opts.use_translated),
                        ("Bilingual", opts.bilingual),
                        ("Speaker labels", opts.include_speaker_labels),
                    ]
                    .into_iter()
                    .map(|(label, on)| {
                        div()
                            .id(label)
                            .cursor_pointer()
                            .child(fluent_checkbox(t, on, label))
                            .on_click(cx.listener(move |a, _, _, cx| {
                                let o = &mut a.delivery.options;
                                match label {
                                    "Translation" => {
                                        o.use_translated = !on;
                                        o.bilingual = false;
                                    }
                                    "Bilingual" => {
                                        o.bilingual = !on;
                                        o.use_translated = false;
                                    }
                                    _ => o.include_speaker_labels = !on,
                                }
                                cx.notify();
                            }))
                    }),
                )
                .child(section_label(t, "DESTINATION"))
                .child(
                    div()
                        .text_color(t.text_secondary)
                        .child(dir.display().to_string()),
                )
                .child(
                    fluent_btn(t, false)
                        .id("choose-dir")
                        .child("Choose folder...")
                        .on_click(cx.listener(|a, _, _, _| {
                            let dest = a.delivery.dir.clone();
                            let q = a.delivery.queue.clone();
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    *dest.lock() = Some(dir);
                                    q.lock().dirty = true;
                                }
                            });
                        })),
                )
                .child(
                    guarded_btn(
                        t,
                        "enqueue-export",
                        true,
                        ActionGuard::check(
                            !empty && !formats.is_empty(),
                            "Queue this snapshot",
                            "Add cues and choose at least one format",
                        ),
                        cx.listener(move |a, _, _, cx| {
                            let mut tr = a.state.lock().editor.transcript.clone();
                            if let Some(index) = selected_other {
                                tr.activate_track(index);
                            }
                            a.delivery.queue.lock().jobs.push(Job {
                                transcript: tr,
                                formats: formats.clone(),
                                options: opts.clone(),
                                dir: dir.clone(),
                                status: "Queued".into(),
                                progress: 0,
                            });
                            cx.notify();
                        }),
                    )
                    .child("Add to queue"),
                );
        div().flex().p(px(16.0)).gap(px(16.0)).flex_1().min_h(px(0.0)).text_xs()
            .child(div().relative().w(px(342.)).h_full().child(div().id("deliver-config").size_full().pr(px(12.))
                .overflow_y_scroll().track_scroll(&self.delivery.config_scroll).child(config))
                .child(fluent_v_scrollbar(t,&self.delivery.config_scroll)))
            .child(group_box(t).flex_1().min_w(px(0.0)).flex().flex_col().gap(px(10.0))
                .child(div().flex().items_center().justify_between()
                    .child(div().text_lg().child(format!("Export queue ({total})")))
                    .child(guarded_btn(t,"start-exports",true,ActionGuard::check(pending&&!running,"Write all queued jobs","Queue an export first"),
                        cx.listener(|a,_,_,cx|{a.delivery.start();cx.notify();})).child(if running{"Writing..."}else{"Start queue"})))
                .child(div().relative().flex_1().min_h(px(0.0))
                    .child(div().id("export-jobs").size_full().overflow_y_scroll().track_scroll(&self.delivery.scroll)
                        .when(total==0,|d|d.child("Choose a track and formats, then add a snapshot to the queue. JSON includes all tracks."))
                        .children(jobs.into_iter().map(|(i,title,status,progress,formats,path)|{
                            div().flex().items_center().p(px(10.0)).gap(px(8.0)).border_b_1().border_color(t.border_subtle)
                                .child(div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(6.0))
                                    .child(div().truncate().child(title))
                                    .child(div().text_color(t.text_secondary).child(format!("{}    ·    {}    {}/{}",formats.join(", "),status,progress,formats.len())))
                                    .child(div().h(px(4.0)).bg(t.bg_control).child(div().h_full().w(relative(progress as f32/formats.len().max(1) as f32)).bg(t.accent))))
                                .child(guarded_icon_btn(t,("folder",i),"folder",false,ActionGuard::ready("Open output folder"),move|_,_,_|{
                                    let dir=path.clone();std::thread::spawn(move||{let _=open::that(dir);});
                                }))
                                .when(!running,|d|d.child(guarded_icon_btn(t,("remove",i),"trash",false,ActionGuard::ready("Remove job from queue"),
                                    cx.listener(move|a,_,_,cx|{a.delivery.queue.lock().jobs.remove(i);cx.notify();}))))
                        })))
                    .child(fluent_v_scrollbar(t,&self.delivery.scroll)))
                .child(fluent_pagination_bar(t,"delivery",self.delivery.page,10,total,
                    cx.listener(|a,_,_,cx|{a.delivery.page=0;cx.notify();}),
                    cx.listener(|a,_,_,cx|{a.delivery.page=a.delivery.page.saturating_sub(1);cx.notify();}),
                    cx.listener(|a,_,_,cx|{a.delivery.page+=1;cx.notify();}),
                    cx.listener(move|a,_,_,cx|{a.delivery.page=total.saturating_sub(1)/10;cx.notify();}))))
    }
}

pub(super) fn apply(ed: &mut EditorState, action: &str, offset: Option<u32>) {
    let index = ed
        .selected_index
        .filter(|&i| i < ed.transcript.segments.len());
    let pos = ed.playhead_ms;
    match action {
        "play" => {
            ed.toggle_playback();
            ed.changed();
            return;
        }
        "fit" => {
            ed.timeline_zoom = 1.0;
            ed.changed();
            return;
        }
        "duration" if !offset.is_some_and(|n| n >= 100) || index.is_none() => {
            ed.message = "Select a cue and enter a duration of 100 ms or more.".into();
            ed.changed();
            return;
        }
        "merge" if index.is_none_or(|i| i + 1 >= ed.transcript.segments.len()) => {
            ed.message = "Select a cue with a following cue to merge.".into();
            ed.changed();
            return;
        }
        "earlier" | "later" if offset.is_none() => {
            ed.message = "Enter a positive offset in milliseconds.".into();
            ed.changed();
            return;
        }
        "in" | "out"
            if !index.is_some_and(|i| {
                let seg = &ed.transcript.segments[i];
                if action == "in" {
                    pos.saturating_add(100) <= seg.end_ms
                } else {
                    pos >= seg.start_ms.saturating_add(100)
                }
            }) =>
        {
            ed.message = "Select a cue and allow at least 100 ms between in and out.".into();
            ed.changed();
            return;
        }
        "clear-translation" | "align" | "delete" | "split" | "merge" | "duplicate"
            if index.is_none() =>
        {
            ed.message = "Select a cue first.".into();
            ed.changed();
            return;
        }
        _ => {}
    }
    ed.push_undo();
    ed.message.clear();
    let tr = &mut ed.transcript;
    let i = index.unwrap_or(0);
    match action {
        "duration" => {
            tr.segments[i].end_ms = tr.segments[i]
                .start_ms
                .saturating_add(u64::from(offset.unwrap_or_default()))
        }
        "in" => tr.segments[i].start_ms = pos,
        "out" => tr.segments[i].end_ms = pos,
        "earlier" | "later" => {
            let delta = i64::from(offset.unwrap_or_default());
            let start = tr.segments.iter().map(|s| s.start_ms).min().unwrap_or(0);
            tr.shift_all(if action == "earlier" {
                -delta.min(start as i64)
            } else {
                delta
            });
        }
        "sort" | "overlap" => {
            tr.sort_by_time();
            if action == "overlap" {
                for i in 1..tr.segments.len() {
                    let next = tr.segments[i].start_ms;
                    let prev = &mut tr.segments[i - 1];
                    if next >= prev.start_ms + 100 {
                        prev.end_ms = prev.end_ms.min(next);
                    }
                }
            }
        }
        "insert" => {
            let end = tr
                .segments
                .iter()
                .map(|seg| seg.start_ms)
                .filter(|&t| t >= pos.saturating_add(100))
                .min()
                .unwrap_or(u64::MAX)
                .min(pos.saturating_add(2000));
            let cue = Segment::new(pos, end, "New cue");
            let id = cue.id;
            tr.segments.push(cue);
            tr.sort_by_time();
            ed.selected_index = tr.segments.iter().position(|s| s.id == id);
        }
        "align" | "duplicate" => {
            let mut seg = tr.segments[i].clone();
            let start = if action == "align" { pos } else { seg.end_ms };
            let delta = start as i64 - seg.start_ms as i64;
            seg.end_ms = start + seg.duration_ms();
            seg.start_ms = start;
            for word in &mut seg.words {
                word.start_ms = word.start_ms.saturating_add_signed(delta);
                word.end_ms = word.end_ms.saturating_add_signed(delta);
            }
            if action == "align" {
                tr.segments[i] = seg;
            } else {
                tr.segments.insert(i + 1, seg);
                ed.selected_index = Some(i + 1);
            }
        }
        "clear-translation" => {
            if tr.segments[i].translation_locked {
                ed.message = "Unlock translation before clearing it.".into();
                ed.changed();
                return;
            }
            tr.segments[i].translated_text = None;
        }
        "lock-text" => {
            tr.segments[i].text_locked = !tr.segments[i].text_locked;
            ed.message = if tr.segments[i].text_locked {
                "Transcribed text locked — protected during reprocess.".into()
            } else {
                "Transcribed text unlocked.".into()
            };
        }
        "lock-tl" => {
            tr.segments[i].translation_locked = !tr.segments[i].translation_locked;
            ed.message = if tr.segments[i].translation_locked {
                "Translation locked — protected during reprocess.".into()
            } else {
                "Translation unlocked.".into()
            };
        }
        "delete" => {
            tr.segments.remove(i);
        }
        "merge" => {
            tr.merge_with_next(i);
        }
        "split" => {
            let seg = &tr.segments[i];
            let at = if pos > seg.start_ms && pos < seg.end_ms {
                pos
            } else {
                seg.start_ms + seg.duration_ms() / 2
            };
            tr.split_segment(i, at);
        }
        _ => {}
    }
    ed.changed();
}

#[cfg(test)]
mod tests {
    use super::{
        AppState, Delivery, Duration, EditorState, ExportFormat, Job, Panel, Segment,
        SubtitleEditorWindow, Transcript, apply,
    };
    use gpui::TestAppContext;

    #[test]
    fn silent_transport_and_track_edits() {
        let mut ed = EditorState {
            duration_ms: 5000,
            ..Default::default()
        };
        ed.toggle_playback();
        let start = ed.clock.unwrap();
        ed.tick(start + Duration::from_millis(750));
        ed.toggle_playback();
        assert_eq!(ed.playhead_ms, 750);
        apply(&mut ed, "insert", None);
        apply(&mut ed, "later", Some(120));
        assert_eq!(ed.transcript.segments[0].start_ms, 870);
        ed.transcript.add_track("Dialogue".into(), vec![]);
        apply(&mut ed, "insert", None);
        apply(&mut ed, "duplicate", None);
        assert_eq!(ed.transcript.segments.len(), 2);
        ed.undo();
        assert_eq!(ed.transcript.segments.len(), 1);
        let mut loaded =
            Transcript::from_json_compat(&serde_json::to_string(&ed.transcript).unwrap()).unwrap();
        loaded.activate_track(0);
        assert_eq!(loaded.segments[0].start_ms, 870);
        assert_eq!(loaded.other_tracks[0].segments[0].start_ms, 750);
        ed.toggle_playback();
        ed.tick(ed.clock.unwrap() + Duration::from_secs(10));
        assert!(ed.clock.is_none());
        assert_eq!(ed.playhead_ms, ed.duration_ms);
    }

    #[gpui::test]
    fn editor_panels_and_delivery(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("st-panels-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let st = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let state = st.clone();
        let (_view, _vcx) =
            cx.add_window_view(|_, cx| crate::SpeechTranslateApp::new_headless(state, cx));
        cx.update(|app| SubtitleEditorWindow::open(st.clone(), app));
        cx.run_until_parked();
        cx.refresh().unwrap();
        let handle = st
            .lock()
            .editor_win
            .unwrap()
            .downcast::<SubtitleEditorWindow>()
            .unwrap();
        for theme in [st_core::ThemeMode::Dark, st_core::ThemeMode::Light] {
            {
                let mut s = st.lock();
                s.config.theme = theme;
                s.config.video_preview.caption_backdrop = true;
                let ed = &mut s.editor;
                ed.home = false;
                ed.transcript = Transcript::new("Untitled Subtitle Project", "auto");
                let mut sample = Segment::new(100, 200, "Sample");
                sample.translated_text = Some("Example".into());
                ed.transcript.track_name = "Dialogue".into();
                ed.transcript.segments.push(sample);
                ed.selected_index = Some(0);
                ed.streams = vec!["A1".into(), "A2".into()];
                ed.changed();
            }
            for panel in [
                Panel::Edit,
                Panel::Style,
                Panel::Tracks,
                Panel::Tools,
                Panel::Deliver,
            ] {
                handle
                    .update(cx, |a, _, cx| {
                        a.panel = panel;
                        cx.notify();
                    })
                    .unwrap();
                cx.refresh().unwrap();
            }
        }
        {
            let mut s = st.lock();
            let ed = &mut s.editor;
            let original = ed.transcript.clone();
            apply(ed, "clear-translation", None);
            assert!(ed.transcript.segments[0].translated_text.is_none());
            assert_eq!(ed.transcript.segments[0].text, "Sample");
            ed.undo();
            assert_eq!(ed.transcript, original);
        }
        let window = st.lock().editor_win.unwrap();
        handle
            .update(cx, |a, w, cx| {
                a.panel = Panel::Edit;
                w.focus(&a.focus, cx);
                cx.notify();
            })
            .unwrap();
        cx.refresh().unwrap();
        {
            let mut s = st.lock();
            s.editor.selected_index = Some(0);
            s.editor.playhead_ms = 800;
        }
        {
            use gpui::{MouseButton::Left, VisualTestContext};
            let mut view = VisualTestContext::from_window(window, cx);
            assert!(view.debug_bounds("editor-reprocess-btn").is_some());
            assert!(view.debug_bounds("editor-lock-text").is_some());
            assert!(view.debug_bounds("editor-lock-tl").is_some());
            let lock_t = view.debug_bounds("editor-lock-text").unwrap().center();
            view.simulate_click(lock_t, Default::default());
            assert!(st.lock().editor.transcript.segments[0].text_locked);
            let lock_tl = view.debug_bounds("editor-lock-tl").unwrap().center();
            view.simulate_click(lock_tl, Default::default());
            assert!(st.lock().editor.transcript.segments[0].translation_locked);
            // Unlock again so subsequent edits behave normally
            view.simulate_click(lock_t, Default::default());
            view.simulate_click(lock_tl, Default::default());
            assert!(!st.lock().editor.transcript.segments[0].text_locked);
            assert!(!st.lock().editor.transcript.segments[0].translation_locked);
            let pos = view.debug_bounds("video-settings").unwrap().center();
            view.simulate_click(pos, Default::default());
            view.refresh().unwrap();
            let slider = view.debug_bounds("preview-opacity").unwrap();
            let p = slider.center();
            view.simulate_mouse_down(p, Left, Default::default());
            view.simulate_mouse_up(p, Left, Default::default());
            assert!(!crate::fluent::end_slider_drag());
            assert!((35..65).contains(&st.lock().config.video_preview.dimming));
            view.simulate_keystrokes("escape");
            view.refresh().unwrap();
            assert!(view.debug_bounds("preview-opacity").is_none());
        }
        cx.simulate_keystrokes(window, "o");
        assert_eq!(st.lock().editor.transcript.segments[0].end_ms, 800);
        st.lock().editor.playhead_ms = 450;
        cx.simulate_keystrokes(window, "o");
        assert_eq!(st.lock().editor.transcript.segments[0].end_ms, 450);
        cx.simulate_keystrokes(window, "space");
        assert!(st.lock().editor.clock.is_some());
        cx.simulate_keystrokes(window, "space right");
        assert!(st.lock().editor.clock.is_none());
        assert!(st.lock().editor.playhead_ms >= 100);
        cx.simulate_keystrokes(window, "s");
        assert_eq!(st.lock().editor.playhead_ms, 0);
        // Drag across the rail, then outside it with the left button down. The root
        // move listener used to re-enter the editor entity and abort on Windows.
        {
            use gpui::{MouseButton::Left, VisualTestContext, px};
            let mut view = VisualTestContext::from_window(window, cx);
            let mut code = view.debug_bounds("duration-seconds").unwrap().center();
            let undo = st.lock().editor.undo_stack.len();
            view.simulate_mouse_down(code, Left, Default::default());
            code.x += px(4.);
            view.simulate_mouse_move(code, Left, Default::default());
            code.x += px(4.);
            view.simulate_mouse_move(code, Left, Default::default());
            view.simulate_mouse_up(code, Left, Default::default());
            assert_eq!(st.lock().editor.transcript.segments[0].duration_ms(), 2350);
            assert_eq!(st.lock().editor.undo_stack.len(), undo + 1);
            cx.simulate_keystrokes(window, "ctrl-z");
            assert_eq!(st.lock().editor.transcript.segments[0].duration_ms(), 350);
            let code = view.debug_bounds("duration-milliseconds").unwrap().center();
            view.simulate_mouse_down(code, Left, Default::default());
            view.simulate_mouse_up(code, Left, Default::default());
            view.simulate_keystrokes("1 3 7 9 enter");
            assert_eq!(st.lock().editor.transcript.segments[0].duration_ms(), 1379);
            cx.simulate_keystrokes(window, "ctrl-z");
            let slider = view.debug_bounds("timeline-zoom").unwrap();
            let mut pointer = slider.center();
            view.simulate_mouse_down(pointer, Left, Default::default());
            let start = st.lock().editor.timeline_zoom;
            pointer.x += px(15.);
            view.simulate_mouse_move(pointer, Left, Default::default());
            let middle = st.lock().editor.timeline_zoom;
            assert!(middle > start);
            pointer.x += px(20.);
            pointer.y += px(38.);
            view.simulate_mouse_move(pointer, Left, Default::default());
            view.simulate_mouse_up(pointer, Left, Default::default());
            assert!(st.lock().editor.timeline_zoom > middle);
        }
        cx.simulate_keystrokes(window, "ctrl-0");
        {
            use gpui::{MouseButton::Right, VisualTestContext};
            let mut view = VisualTestContext::from_window(window, cx);
            let lane = view.debug_bounds("lane-Translation").unwrap().center();
            view.simulate_mouse_down(lane, Right, Default::default());
            view.simulate_mouse_up(lane, Right, Default::default());
            cx.run_until_parked();
            cx.refresh().unwrap();
            assert!(st.lock().dropdown_popup_win.is_some());
            cx.update(|app| crate::dropdown_window::DropdownPopupWindow::close(&st, app));
        }
        let position = handle
            .update(cx, |a, _, _| a.timeline_scroll.bounds().center())
            .unwrap();
        window
            .update(cx, |_, w, cx| {
                use gpui::InputEvent;
                let event = gpui::ScrollEvent {
                    position,
                    modifiers: gpui::Modifiers {
                        control: true,
                        ..Default::default()
                    },
                    delta: gpui::ScrollDelta::Lines(gpui::point(0., 3.)),
                    ..Default::default()
                };
                w.dispatch_event(event.to_platform_input(), cx);
            })
            .unwrap();
        cx.refresh().unwrap();
        assert_eq!(st.lock().editor.timeline_zoom, 1.2);
        cx.simulate_keystrokes(window, "ctrl-0");
        assert_eq!(st.lock().editor.timeline_zoom, 1.);
        st.lock().editor.playhead_ms = 300;
        cx.simulate_keystrokes(window, "ctrl-b");
        assert_eq!(st.lock().editor.transcript.segments[1].start_ms, 300);
        cx.simulate_keystrokes(window, "ctrl-m");
        assert_eq!(st.lock().editor.transcript.segments.len(), 1);
        cx.simulate_keystrokes(window, "ctrl-z");
        assert_eq!(st.lock().editor.transcript.segments.len(), 2);
        cx.simulate_keystrokes(window, "ctrl-y");
        assert_eq!(st.lock().editor.transcript.segments.len(), 1);
        handle
            .update(cx, |a, _, cx| {
                a.set_duration("1379", cx);
                assert_eq!(st.lock().editor.transcript.segments[0].end_ms, 1479);
                assert_eq!(
                    a.snap_ms(301, 0, 2000, 300, &[Segment::new(301, 400, "Other")]),
                    (300, Some(300))
                );
                let mut s = st.lock();
                let ed = &mut s.editor;
                ed.playhead_ms = 100;
                apply(ed, "insert", None);
                let seg = &ed.transcript.segments[ed.selected_index.unwrap()];
                assert_eq!((seg.start_ms, seg.text.as_str()), (100, "New cue"));
            })
            .unwrap();
        assert!(st.lock().editor.dirty());
        cx.simulate_keystrokes(window, "ctrl-s");
        handle
            .update(cx, |a, _, _| assert!(a.confirm.is_some()))
            .unwrap();
        cx.simulate_keystrokes(window, "escape");
        handle
            .update(cx, |a, _, _| assert!(a.confirm.is_none()))
            .unwrap();
        assert!(st.lock().editor.dirty());
        let exports = st.lock().paths.exports_dir.clone();
        let invalid_dir = dir.join("invalid");
        std::fs::write(&invalid_dir, b"file").unwrap();
        st.lock().paths.exports_dir = invalid_dir;
        for failed in [true, false] {
            if !failed {
                st.lock().paths.exports_dir = exports.clone();
            }
            cx.simulate_keystrokes(window, "ctrl-s");
            handle.update(cx, |a, w, cx| a.accept(w, cx)).unwrap();
            cx.run_until_parked();
            assert!(!st.lock().editor.saving);
            assert_eq!(st.lock().editor.dirty(), failed);
            assert_eq!(st.lock().active_editor_project_id.is_none(), failed);
        }
        let id = st.lock().active_editor_project_id.clone().unwrap();
        let before = st.lock().editor.transcript.clone();
        assert!(AppState::open_media_project_in_editor(
            st.clone(),
            id.clone()
        ));
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while st.lock().editor.opening_project.is_some() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(st.lock().active_editor_project_id.as_ref(), Some(&id));
        assert_eq!(st.lock().editor.transcript, before);
        let delivery = Delivery::default();
        delivery.queue.lock().jobs.push(Job {
            transcript: st.lock().editor.transcript.clone(),
            options: Default::default(),
            formats: vec![ExportFormat::Srt, ExportFormat::Json],
            dir: dir.clone(),
            status: "Queued".into(),
            progress: 0,
        });
        delivery.start();
        for _ in 0..200 {
            if !delivery.queue.lock().running {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(delivery.queue.lock().jobs[0].progress, 2);
        assert!(
            dir.join("Untitled Subtitle Project - Dialogue.srt")
                .is_file()
        );
        assert!(
            dir.join("Untitled Subtitle Project - Dialogue.json")
                .is_file()
        );
        st.lock().db.take();
        let _ = std::fs::remove_dir_all(dir);
    }
}
