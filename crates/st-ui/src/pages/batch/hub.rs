use super::*;


pub(super) fn render_library_hub(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (projects, cur_filter, cur_sort, is_grid, cur_page) = {
        let s = app.state.lock();
        (
            s.media_projects.clone(),
            s.media_hub_filter.clone(),
            s.media_hub_sort,
            s.media_hub_grid,
            s.media_hub_page,
        )
    };

    // Counts for left filter sidebar
    let total_all = projects.len();
    let total_fav = projects.iter().filter(|p| p.favorite).count();
    let total_missing = projects.iter().filter(|p| p.has_missing_files()).count();
    let total_unrev = projects
        .iter()
        .filter(|p| p.status == MediaProjectStatus::Unreviewed)
        .count();
    let total_inprog = projects
        .iter()
        .filter(|p| p.status == MediaProjectStatus::InProgress)
        .count();
    let total_done = projects
        .iter()
        .filter(|p| p.status == MediaProjectStatus::Completed)
        .count();
    let total_arch = projects
        .iter()
        .filter(|p| p.status == MediaProjectStatus::Archived)
        .count();
    let total_diar = projects.iter().filter(|p| p.diarized).count();
    let total_tl = projects.iter().filter(|p| p.target_lang.is_some()).count();

    let mut all_tags: BTreeSet<String> = BTreeSet::new();
    for p in &projects {
        for tag in &p.tags {
            all_tags.insert(tag.clone());
        }
    }

    let q = app.hub_search_input.read(cx).value().trim().to_lowercase();
    let mut filtered: Vec<MediaProject> = projects
        .into_iter()
        .filter(|p| {
            let f_ok = match &cur_filter {
                MediaHubFilter::All => true,
                MediaHubFilter::Favorites => p.favorite,
                MediaHubFilter::Missing => p.has_missing_files(),
                MediaHubFilter::Status(st) => p.status == *st,
                MediaHubFilter::Diarized => p.diarized,
                MediaHubFilter::Translated => p.target_lang.is_some(),
                MediaHubFilter::Tag(tag) => p.tags.iter().any(|x| x == tag),
            };
            let q_ok = q.is_empty()
                || p.title.to_lowercase().contains(&q)
                || p.media_path
                    .as_deref()
                    .is_some_and(|m| m.to_lowercase().contains(&q))
                || p.asr_engine.to_lowercase().contains(&q)
                || p.translator
                    .as_ref()
                    .is_some_and(|name| name.to_lowercase().contains(&q))
                || p.batch_run
                    .as_ref()
                    .is_some_and(|run| run.model.to_lowercase().contains(&q))
                || p.source_lang.to_lowercase().contains(&q)
                || p.target_lang
                    .as_deref()
                    .is_some_and(|l| l.to_lowercase().contains(&q))
                || p.tags.iter().any(|tg| tg.to_lowercase().contains(&q));
            f_ok && q_ok
        })
        .collect();

    match cur_sort {
        MediaHubSort::LastOpened => {
            filtered.sort_by(|a, b| {
                b.last_opened_at
                    .as_deref()
                    .unwrap_or(&b.updated_at)
                    .cmp(a.last_opened_at.as_deref().unwrap_or(&a.updated_at))
            });
        }
        MediaHubSort::Newest => filtered.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
        MediaHubSort::TitleAsc => {
            filtered.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        }
        MediaHubSort::DurationDesc => filtered.sort_by(|a, b| b.duration_ms.cmp(&a.duration_ms)),
        MediaHubSort::CueCountDesc => filtered.sort_by(|a, b| b.cue_count.cmp(&a.cue_count)),
    }

    let per_page = 12usize;
    let total = filtered.len();
    let total_pages = total.div_ceil(per_page).max(1);
    let safe_page = cur_page.min(total_pages - 1);
    let start = safe_page * per_page;
    let end = (start + per_page).min(total);

    let nav_row = |id: SharedString,
                   icon: &'static str,
                   label: &'static str,
                   count: usize,
                   target: MediaHubFilter,
                   cx: &mut Context<SpeechTranslateApp>| {
        let active = cur_filter == target;
        div()
            .id(id)
            .relative()
            .h(px(30.0))
            .px(px(10.0))
            .rounded(px(5.0))
            .bg(if active {
                t.bg_control
            } else {
                rgba(0x00000000)
            })
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |s| s.bg(t.bg_control_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut s = this.state.lock();
                s.media_hub_filter = target.clone();
                s.media_hub_page = 0;
                cx.notify();
            }))
            .when(active, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(1.0))
                        .top(px(7.0))
                        .bottom(px(7.0))
                        .w(px(3.0))
                        .rounded(px(999.0))
                        .bg(t.accent),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(fluent_icon(
                        icon,
                        13.0,
                        if active { t.accent } else { t.text_secondary },
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if active {
                                t.text_primary
                            } else {
                                t.text_secondary
                            })
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(label),
                    ),
            )
            .child(
                div()
                    .px(px(6.0))
                    .py(px(1.0))
                    .rounded(px(999.0))
                    .bg(if active { rgba(0x22d3ee22) } else { t.bg_input })
                    .text_size(px(10.0))
                    .text_color(if active { t.accent } else { t.text_muted })
                    .child(count.to_string()),
            )
    };

    let mut sidebar = div()
        .w(px(210.0))
        .flex_shrink_0()
        .min_h_full()
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(section_label(t, "LIBRARY"))
        .child(nav_row(
            "hub-f-all".into(),
            "library",
            "All Projects",
            total_all,
            MediaHubFilter::All,
            cx,
        ))
        .child(nav_row(
            "hub-f-fav".into(),
            "star",
            "Favorites",
            total_fav,
            MediaHubFilter::Favorites,
            cx,
        ))
        .child(nav_row(
            "hub-f-miss".into(),
            "help",
            "Missing Files",
            total_missing,
            MediaHubFilter::Missing,
            cx,
        ))
        .child(div().my(px(4.0)).h(px(1.0)).bg(t.border_subtle))
        .child(section_label(t, "REVIEW STATUS"))
        .child(nav_row(
            "hub-f-unrev".into(),
            "info",
            "Unreviewed",
            total_unrev,
            MediaHubFilter::Status(MediaProjectStatus::Unreviewed),
            cx,
        ))
        .child(nav_row(
            "hub-f-prog".into(),
            "edit",
            "In Progress",
            total_inprog,
            MediaHubFilter::Status(MediaProjectStatus::InProgress),
            cx,
        ))
        .child(nav_row(
            "hub-f-done".into(),
            "check",
            "Completed",
            total_done,
            MediaHubFilter::Status(MediaProjectStatus::Completed),
            cx,
        ))
        .child(nav_row(
            "hub-f-arch".into(),
            "folder",
            "Archived",
            total_arch,
            MediaHubFilter::Status(MediaProjectStatus::Archived),
            cx,
        ))
        .child(div().my(px(4.0)).h(px(1.0)).bg(t.border_subtle))
        .child(section_label(t, "FEATURES"))
        .child(nav_row(
            "hub-f-diar".into(),
            "users",
            "Diarized",
            total_diar,
            MediaHubFilter::Diarized,
            cx,
        ))
        .child(nav_row(
            "hub-f-tl".into(),
            "translate",
            "Translated",
            total_tl,
            MediaHubFilter::Translated,
            cx,
        ));

    if !all_tags.is_empty() {
        sidebar = sidebar
            .child(div().my(px(4.0)).h(px(1.0)).bg(t.border_subtle))
            .child(section_label(t, "TAGS"));
        for tg in all_tags.into_iter().take(6) {
            let tg_click = tg.clone();
            let active = cur_filter == MediaHubFilter::Tag(tg.clone());
            sidebar = sidebar.child(
                div()
                    .id(SharedString::from(format!("hub-tag-{tg}")))
                    .h(px(26.0))
                    .px(px(10.0))
                    .rounded(px(4.0))
                    .bg(if active {
                        t.bg_control
                    } else {
                        rgba(0x00000000)
                    })
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.media_hub_filter = MediaHubFilter::Tag(tg_click.clone());
                        s.media_hub_page = 0;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if active { t.accent } else { t.text_secondary })
                            .child(format!("# {tg}")),
                    ),
            );
        }
    }

    // Build project cards (Grid or List)
    let mut cards_wrap = div()
        .flex()
        .when(is_grid, |d| d.flex_wrap())
        .when(!is_grid, |d| d.flex_col())
        .gap(px(8.0))
        .pr(px(12.0));
    if filtered.is_empty() {
        cards_wrap = cards_wrap.child(
            div()
                .p(px(36.0))
                .rounded(px(8.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .child(fluent_icon("library", 28.0, t.text_muted))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(if total_all == 0 {
                            "No subtitle projects yet"
                        } else {
                            "No projects match the current filter"
                        }),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Completed Batch Process runs are saved here automatically with media & transcript references so you can resume editing anytime in the Subtitle Editor."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            fluent_btn(t, true)
                                .id("hub-empty-batch")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().media_hub_tab = MediaHubTab::BatchProcess;
                                    cx.notify();
                                }))
                                .child(fluent_icon("batch", 13.0, t.accent_text))
                                .child("Go to Batch Process"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("hub-empty-import")
                                .on_click(cx.listener(|this, _, _, _| {
                                    import_project_dialog(this.state.clone());
                                }))
                                .child(fluent_icon("plus", 13.0, t.text_primary))
                                .child("Import files..."),
                        ),
                ),
        );
    } else {
        for p in &filtered[start..end] {
            cards_wrap = cards_wrap.child(project_card(app, p, is_grid, t, cx));
        }
    }

    let sort_opts: Vec<DropdownOption> = [
        MediaHubSort::LastOpened,
        MediaHubSort::Newest,
        MediaHubSort::TitleAsc,
        MediaHubSort::DurationDesc,
        MediaHubSort::CueCountDesc,
    ]
    .into_iter()
    .map(|so| DropdownOption::simple(so.id(), so.label(), so == cur_sort))
    .collect();

    div()
        .size_full()
        .flex()
        .gap(px(12.0))
        .child(
            div()
                .relative()
                .w(px(212.0))
                .flex_shrink_0()
                .h_full()
                .child(
                    div()
                        .id("filter-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&app.filter_scroll)
                        .child(sidebar),
                )
                .child(fluent_v_scrollbar(t, &app.filter_scroll)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                // Top search + sort + grid/list row
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(app.hub_search_input.clone()),
                        )
                        .child(
                            combo_trigger(t, cur_sort.label(), false)
                                .id("hub-sort-cb")
                                .w(px(158.0))
                                .h(px(30.0))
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
                                                    190.0,
                                                ),
                                                width: 190.0,
                                                max_height: 220.0,
                                                searchable: false,
                                                options: sort_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    s.media_hub_sort = MediaHubSort::from_id(&val);
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "hub-view-toggle",
                                if is_grid { "grid" } else { "list" },
                                false,
                                ActionGuard::ready(if is_grid {
                                    "Switch to compact list view"
                                } else {
                                    "Switch to detailed card view"
                                }),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.media_hub_grid = !s.media_hub_grid;
                                    cx.notify();
                                }),
                            )
                            .w(px(30.0))
                            .h(px(30.0)),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(
                            div()
                                .id("hub-cards-scroll")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&app.hub_scroll_handle)
                                .child(cards_wrap),
                        )
                        .child(fluent_v_scrollbar(t, &app.hub_scroll_handle)),
                )
                .child(fluent_pagination_bar(
                    t,
                    "hub",
                    safe_page,
                    per_page,
                    total,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().media_hub_page = 0;
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.media_hub_page = s.media_hub_page.saturating_sub(1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.media_hub_page = (s.media_hub_page + 1).min(total_pages - 1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().media_hub_page = total_pages - 1;
                        cx.notify();
                    }),
                )),
        )
}

pub(super) fn export_saved(
    p: &MediaProject,
    options: &BatchOptions,
    dir: &std::path::Path,
) -> Result<Vec<String>, String> {
    let json = p.subtitle_json_path.as_ref().ok_or("No saved subtitles")?;
    let data = std::fs::read_to_string(json).map_err(|e| e.to_string())?;
    let mut transcript = Transcript::from_json_compat(&data).map_err(|e| e.to_string())?;
    transcript.title = p.title.clone();
    transcript.source_language = p.source_lang.clone();
    let export = st_core::ExportOptions {
        bilingual: transcript
            .segments
            .iter()
            .any(|cue| cue.translated_text.is_some()),
        include_speaker_labels: p.batch_run.as_ref().is_none_or(|run| run.speaker_labels),
        max_words_per_line: options.max_words_per_line,
        ..Default::default()
    };
    let stem = p
        .title
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let stem = stem.trim_matches([' ', '.']);
    let stem = if stem.is_empty() { "Subtitles" } else { stem };
    options
        .formats
        .iter()
        .map(|&format| {
            st_core::export_transcript_to_file(&transcript, dir, stem, format, &export)
                .map(|path| path.display().to_string())
                .map_err(|e| e.to_string())
        })
        .collect()
}

pub(super) fn reexport(st: Arc<Mutex<AppState>>, p: MediaProject, options: BatchOptions) {
    let dir = {
        let s = st.lock();
        options
            .output
            .clone()
            .or_else(|| s.batch_output.clone())
            .unwrap_or_else(|| s.paths.exports_dir.clone())
    };
    std::thread::spawn(move || {
        let result = export_saved(&p, &options, &dir);
        let mut s = st.lock();
        match result {
            Ok(paths) => {
                let count = paths.len();
                if let Some(mut current) = s.media_projects.iter().find(|x| x.id == p.id).cloned() {
                    current.exported_paths.extend(paths);
                    current.updated_at = chrono::Utc::now().to_rfc3339();
                    s.save_media_project(current);
                }
                let noun = if count == 1 { "file" } else { "files" };
                s.set_notice(
                    InfoSeverity::Success,
                    format!("Exported {count} {noun} to {}", dir.display()),
                );
            }
            Err(e) => s.set_notice(InfoSeverity::Error, format!("Export failed: {e}")),
        }
        s.notify_ui();
    });
}

fn confirm_edit(st: &Arc<Mutex<AppState>>, id: String) {
    let mut s = st.lock();
    let Some(project) = s.media_projects.iter().find(|p| p.id == id) else {
        return;
    };
    let body = format!(
        "Open “{}” in the Subtitle Editor? This will switch away from the current project.",
        project.title
    );
    let state = Arc::downgrade(st);
    s.request_confirm("Edit Hub project?", body, "Open editor", false, move |_| {
        // Confirmation runs under the state lock. Load only once it has been released.
        let id = id.clone();
        let Some(state) = state.upgrade() else { return };
        std::thread::spawn(move || {
            if AppState::open_media_project_in_editor(state.clone(), id) {
                let _ = state
                    .lock()
                    .ui_tx
                    .send(crate::state::UiEvent::OpenSubtitleEditor);
            }
        });
    });
}

pub(super) fn open_project(st: Arc<Mutex<AppState>>, id: String, cx: &mut App) {
    if AppState::open_media_project_in_editor(st.clone(), id) {
        SubtitleEditorWindow::open(st, cx);
    }
}

fn project_menu(
    st: Arc<Mutex<AppState>>,
    p: MediaProject,
    pos: Point<Pixels>,
    win: &Window,
    cx: &mut App,
) {
    let mut options = vec![
        DropdownOption::with_icon("edit", "Open in editor", "editor", false),
        DropdownOption::with_icon("details", "Details and processing settings…", "edit", false),
    ];
    if p.media_path.is_some() {
        options.push(DropdownOption::with_icon(
            "batch",
            if p.batch_run.is_some() || p.cue_count > 0 {
                "Reprocess…"
            } else {
                "Add to Batch Process…"
            },
            "batch",
            false,
        ));
    }
    if p.subtitle_json_path.is_some() && (p.batch_run.is_some() || p.cue_count > 0) {
        options.push(DropdownOption::with_icon(
            "reexport",
            "Export again…",
            "download",
            false,
        ));
    }
    options.push(DropdownOption::with_icon(
        "folder",
        "Show file in folder",
        "folder",
        false,
    ));
    options.push(DropdownOption::submenu(
        "status",
        "Mark as",
        "check",
        MediaProjectStatus::all()
            .iter()
            .map(|status| {
                DropdownOption::simple(status.label(), status.label(), *status == p.status)
            })
            .collect(),
    ));
    options.push(DropdownOption::with_icon(
        "remove",
        "Remove from Hub",
        "trash",
        false,
    ));
    DropdownPopupWindow::open(
        st.clone(),
        DropdownRequest {
            screen_origin: crate::dropdown_window::popup_at_pointer(win, pos),
            width: 248.0,
            max_height: 360.0,
            searchable: false,
            options,
            on_select: Arc::new(move |v| {
                let mut s = st.lock();
                let Some(mut p) = s.media_projects.iter().find(|x| x.id == p.id).cloned() else {
                    return;
                };
                match v.as_str() {
                    "details" => s.edit_hub_project = Some(p.id),
                    "edit" => {
                        drop(s);
                        confirm_edit(&st, p.id);
                        return;
                    }
                    "folder" => {
                        if let Some(path) = p
                            .media_path
                            .or_else(|| p.exported_paths.first().cloned())
                            .or(p.subtitle_json_path)
                        {
                            std::thread::spawn(move || {
                                if let Some(dir) = std::path::Path::new(&path).parent() {
                                    let _ = open::that(dir);
                                }
                            });
                        }
                    }
                    "batch" => s.reprocess_project = Some(p.id),
                    "reexport" => s.reexport_project = Some(p.id),
                    "remove" => s.request_confirm(
                        "Remove from Hub?",
                        format!("Remove {} from Hub? Files on disk will be kept.", p.title),
                        "Remove",
                        true,
                        move |s| s.delete_media_project(&p.id, false),
                    ),
                    _ => {
                        if let Some(status) =
                            MediaProjectStatus::all().iter().find(|x| x.label() == v)
                        {
                            p.status = *status;
                            p.updated_at = chrono::Utc::now().to_rfc3339();
                            s.save_media_project(p);
                        }
                    }
                }
                s.notify_ui();
            }),
        },
        cx,
    );
}

/// Keep the recorded processing details independent of today's Live profiles.
pub(crate) fn project_facts(p: &MediaProject) -> Vec<(&'static str, String)> {
    let run = p.batch_run.as_ref();
    let source = run
        .and_then(|r| r.detected_language.as_deref())
        .filter(|v| !v.is_empty())
        .unwrap_or(&p.source_lang)
        .to_uppercase();
    let mut summary = vec![p.file_ext_badge()];
    if p.duration_ms > 0 {
        summary.push(fmt_duration_mmss(p.duration_ms));
    }
    summary.push(format!(
        "{} {}",
        p.cue_count,
        if p.cue_count == 1 { "cue" } else { "cues" }
    ));
    if let Some(r) = run.filter(|r| r.size_bytes > 0) {
        summary.push(format!("{:.1} MB", r.size_bytes as f64 / 1_000_000.));
    }
    let mut facts = vec![("info", summary.join(" · "))];
    let model = run
        .map(|r| r.model.as_str())
        .filter(|id| !id.is_empty())
        .or_else(|| (!p.asr_engine.is_empty()).then_some(p.asr_engine.as_str()))
        .or_else(|| run.map(|r| r.asr_profile.as_str()))
        .unwrap_or_default();
    let model = match model {
        "" | "Imported" if p.cue_count == 0 => "Media only".to_string(),
        "" | "Imported" => "Imported subtitles".to_string(),
        "Editor" => "Subtitle Editor".to_string(),
        _ => format!("ASR · {model}"),
    };
    facts.push(("waveform", format!("{source} · {model}")));
    if let Some(target) = p
        .target_lang
        .as_deref()
        .or_else(|| run.and_then(|r| r.target.as_deref()))
    {
        let method = p
            .translator
            .as_deref()
            .or_else(|| run.and_then(|r| r.translator_profile.as_deref()))
            .unwrap_or("Translation");
        facts.push((
            "translate",
            format!("{source} → {} · {method}", target.to_uppercase()),
        ));
    } else if run.is_some() {
        facts.push(("translate", "Transcription only".into()));
    }
    let mut features = vec![];
    if p.speaker_count > 0 {
        features.push(format!(
            "{} {}",
            p.speaker_count,
            if p.speaker_count == 1 {
                "speaker"
            } else {
                "speakers"
            }
        ));
    }
    if let Some(r) = run {
        if r.vad {
            features.push("VAD".into());
        }
        if r.align {
            features.push("Word timing".into());
        }
        if r.max_words_per_line > 0 {
            features.push(format!("{} words/line", r.max_words_per_line));
        }
    }
    if !features.is_empty() {
        facts.push(("sliders", features.join(" · ")));
    }
    if let Some(r) = run {
        let mut processing = vec![];
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&r.finished_at) {
            processing.push(
                dt.with_timezone(&chrono::Local)
                    .format("%d %b %Y %H:%M")
                    .to_string(),
            );
        }
        if !r.accelerator.is_empty() {
            processing.push(r.accelerator.clone());
        }
        if r.elapsed_ms > 0 {
            processing.push(format!("{:.1}s", r.elapsed_ms as f64 / 1000.));
        }
        if !processing.is_empty() {
            facts.push(("history", processing.join(" · ")));
        }
        let formats = p
            .exported_paths
            .iter()
            .filter_map(|path| std::path::Path::new(path).extension()?.to_str())
            .map(str::to_uppercase)
            .collect::<BTreeSet<_>>();
        facts.push((
            "export",
            if formats.is_empty() {
                "Hub only".into()
            } else {
                formats.into_iter().collect::<Vec<_>>().join(" · ")
            },
        ));
    }
    facts
}

fn project_card(
    app: &SpeechTranslateApp,
    p: &MediaProject,
    grid: bool,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let cover = p
        .media_path
        .as_ref()
        .and_then(|path| app.thumbnails.get(path.into(), &app.state));
    let menu = p.clone();
    let more = p.clone();
    let id = p.id.clone();
    let fav = id.clone();
    let missing = p.has_missing_files();
    let details_id = id.clone();
    let compact = !grid && app.state.lock().main_win_bounds.2 < 1040.;
    let facts = project_facts(p);
    let facts = facts
        .into_iter()
        .enumerate()
        .map(|(idx, (icon, text))| {
            let color = if icon == "translate" && p.target_lang.is_some() {
                t.accent
            } else {
                t.text_secondary
            };
            with_fluent_tooltip(
                div()
                    .id(SharedString::from(format!("fact-{}-{idx}", p.id)))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w(px(0.))
                    .text_color(color)
                    .child(fluent_icon(icon, 12., color))
                    .child(div().min_w(px(0.)).truncate().child(text.clone())),
                t,
                text,
                false,
            )
        })
        .collect::<Vec<_>>();
    div()
        .id(SharedString::from(format!("project-{id}")))
        .debug_selector(|| "hub-project".into())
        .rounded(px(7.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .p(px(10.0))
        .flex()
        .gap(px(10.0))
        .text_xs()
        .flex_shrink_0()
        .when(grid, |d| d.w(px(242.0)).max_w_full().flex_col())
        .when(!grid, |d| d.w_full().items_center())
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                project_menu(this.state.clone(), menu.clone(), e.position, w, cx)
            }),
        )
        .child(
            div()
                .rounded(px(5.0))
                .bg(t.bg_input)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .overflow_hidden()
                .flex_shrink_0()
                .when(grid, |d| d.h(px(110.0)))
                .when(!grid, |d| {
                    d.w(px(if compact { 66. } else { 106. })).h(px(78.0))
                })
                .when(cover.is_none(), |d| {
                    d.child(fluent_icon(
                        if p.media_path.is_some() {
                            "waveform"
                        } else {
                            "editor"
                        },
                        if grid { 38.0 } else { 18.0 },
                        t.accent,
                    ))
                    .child(div().text_color(t.text_secondary).child(p.file_ext_badge()))
                })
                .when_some(cover, |d, image| {
                    d.child(img(image).size_full().object_fit(ObjectFit::Cover))
                }),
        )
        .child(
            div()
                .min_w(px(0.0))
                .when(!grid, |d| d.flex_1())
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(p.title.clone()),
                )
                .children(facts)
                .when(!p.tags.is_empty(), |d| {
                    d.child(
                        div()
                            .truncate()
                            .text_color(t.text_muted)
                            .child(p.tags.join(" · ")),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(px(8.))
                .when(grid, |d| d.mt_auto())
                .when(!grid, |d| d.items_end())
                .child(
                    div()
                        .text_color(if missing {
                            t.warning
                        } else if p.status == MediaProjectStatus::Completed {
                            t.success
                        } else {
                            t.text_secondary
                        })
                        .child(if missing {
                            "Missing file"
                        } else {
                            p.status.label()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, grid)
                                .id(SharedString::from(format!("edit-{id}")))
                                .debug_selector(|| "hub-edit".into())
                                .child("Edit")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    confirm_edit(&this.state, id.clone());
                                    cx.notify();
                                })),
                        )
                        .child(guarded_icon_btn(
                            t,
                            SharedString::from(format!("details-{details_id}")),
                            "info",
                            false,
                            ActionGuard::ready("Project details and processing settings"),
                            cx.listener(move |this, _, _, cx| {
                                this.state.lock().edit_hub_project = Some(details_id.clone());
                                cx.notify();
                            }),
                        ))
                        .child(guarded_icon_btn(
                            t,
                            SharedString::from(format!("fav-{fav}")),
                            "star",
                            p.favorite,
                            ActionGuard::ready("Toggle favorite"),
                            cx.listener(move |this, _, _, cx| {
                                {
                                    let mut s = this.state.lock();
                                    if let Some(mut p) =
                                        s.media_projects.iter().find(|p| p.id == fav).cloned()
                                    {
                                        p.favorite = !p.favorite;
                                        s.save_media_project(p);
                                    }
                                }
                                cx.notify();
                            }),
                        ))
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("more-{}", p.id)))
                                .child("•••")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                                        project_menu(
                                            this.state.clone(),
                                            more.clone(),
                                            e.position,
                                            w,
                                            cx,
                                        )
                                    }),
                                ),
                        ),
                ),
        )
}

pub(super) fn run_summary(t: FluentTheme, p: &MediaProject) -> Div {
    let mut card = group_box(t)
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(p.title.clone()),
        )
        .child(div().text_color(t.text_secondary).child(format!(
            "{} cues  ·  {}  ·  {} speakers  ·  {} exports",
            p.cue_count,
            fmt_duration_mmss(p.duration_ms),
            p.speaker_count,
            p.exported_paths.len()
        )));
    if let Some(run) = &p.batch_run {
        let flag = |v| if v { "on" } else { "off" };
        let lang = run.detected_language.as_ref().unwrap_or(&run.language);
        let words = if run.max_words_per_line == 0 {
            "No line limit".into()
        } else {
            format!("{} words per line", run.max_words_per_line)
        };
        card = card
            .child(div().text_color(t.accent).child(format!(
                "{} · {} · {}",
                p.asr_engine, run.model, run.accelerator
            )))
            .child(
                format!(
                    "{}  ·  {}  ·  {}",
                    lang.to_uppercase(),
                    p.translator.as_deref().unwrap_or("Transcription only"),
                    run.target.as_deref().unwrap_or("").to_uppercase()
                )
                .trim_end_matches([' ', '·'])
                .to_string(),
            )
            .child(format!(
                "Voice detection {}  ·  Word timing {}  ·  Speakers {}",
                flag(run.vad),
                flag(run.align),
                flag(run.diarize)
            ))
            .child(format!(
                "{}  ·  {}",
                words,
                run.formats
                    .iter()
                    .map(|f| f.extension().to_uppercase())
                    .collect::<Vec<_>>()
                    .join("  ")
            ))
            .child(div().text_color(t.text_secondary).child(format!(
                    "{}  ·  {:.1} MB  ·  {} chunks in {:.1}s",
                    chrono::DateTime::parse_from_rfc3339(&run.finished_at)
                        .map(|d| d
                            .with_timezone(&chrono::Local)
                            .format("%d %b %Y %H:%M")
                            .to_string())
                        .unwrap_or_default(),
                    run.size_bytes as f64 / 1_000_000.,
                    run.chunks,
                    run.elapsed_ms as f64 / 1000.
                )));
    }
    card
}
