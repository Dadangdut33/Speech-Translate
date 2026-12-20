use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::state::{
    AppState, BatchOptions, BatchQueueItem, InfoSeverity, MediaHubFilter, MediaHubSort, MediaHubTab,
};
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_asr::process_media_file;
use st_core::{ExportFormat, MediaProject, MediaProjectStatus, Transcript, import_srt, import_vtt};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

fn fmt_duration_mmss(ms: u64) -> String {
    let total_s = ms / 1000;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Screen Translate-inspired **Hub** connecting Batch Process with the Subtitle Editor:
/// - `Hub`: persistent SQLite-backed media & subtitle project library with filter sidebar,
///   search, sort, grid/list layout, status tracking, missing-file indicator, and 1-click Editor launch.
/// - `Batch Process`: VAD/diarization/translate-aware batch queue that saves finished outputs directly
///   into the Hub and History sessions.
pub fn render_batch_files(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (active_tab, proj_count, queue_count) = {
        let s = app.state.lock();
        (s.media_hub_tab, s.media_projects.len(), s.batch_queue.len())
    };

    let tab_btn = |target: MediaHubTab,
                   icon: &'static str,
                   label: String,
                   cx: &mut Context<SpeechTranslateApp>| {
        let active = active_tab == target;
        div()
            .id(SharedString::from(format!("hub-tab-{target:?}")))
            .flex_1()
            .h(px(34.0))
            .rounded(px(6.0))
            .bg(if active {
                t.bg_control
            } else {
                rgba(0x00000000)
            })
            .border_1()
            .border_color(if active {
                t.border_control
            } else {
                rgba(0x00000000)
            })
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .cursor_pointer()
            .hover(move |s| s.bg(t.bg_control_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                let anim_cfg = {
                    let mut s = this.state.lock();
                    s.media_hub_tab = target;
                    s.config.animations.clone()
                };
                this.animator.trigger_tab_switch(&anim_cfg);
                cx.notify();
            }))
            .child(fluent_icon(
                icon,
                14.0,
                if active { t.accent } else { t.text_secondary },
            ))
            .child(
                div()
                    .text_xs()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active {
                        t.text_primary
                    } else {
                        t.text_secondary
                    })
                    .child(label),
            )
    };

    let body = match active_tab {
        MediaHubTab::LibraryHub => render_library_hub(app, t, cx),
        MediaHubTab::BatchProcess => render_batch_queue_tab(app, t, cx),
    };

    div()
        .on_drop(cx.listener(move |this, files: &ExternalPaths, _, cx| {
            let batch = active_tab == MediaHubTab::BatchProcess;
            this.state
                .lock()
                .imports
                .extend(files.0.iter().cloned().map(|path| (path, batch)));
            cx.notify();
        }))
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        // Hub header matching Screen Translate Reader aesthetic
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Hub"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Drop media or subtitles here to review and import."),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, false)
                                .id("hub-open-ed")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    SubtitleEditorWindow::open(this.state.clone(), cx);
                                }))
                                .child(fluent_icon("editor", 13.0, t.text_primary))
                                .child("Open Editor"),
                        )
                        .child(
                            fluent_btn(t, true)
                                .id("hub-import-media")
                                .on_click(cx.listener(|this, _, _, _| {
                                    import_project_dialog(this.state.clone());
                                }))
                                .child(fluent_icon("plus", 13.0, t.accent_text))
                                .child("Import files..."),
                        ),
                ),
        )
        // Segmented full-width tab switcher: Hub | Batch Process
        .child(
            div()
                .p(px(3.0))
                .rounded(px(8.0))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(tab_btn(
                    MediaHubTab::LibraryHub,
                    "library",
                    format!("Hub ({proj_count})"),
                    cx,
                ))
                .child(tab_btn(
                    MediaHubTab::BatchProcess,
                    "batch",
                    format!("Batch Process ({queue_count})"),
                    cx,
                )),
        )
        .child(div().flex_1().min_h(px(0.0)).child(body))
}

fn render_library_hub(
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

fn start_batch(app: &SpeechTranslateApp) {
    let (paths_list, asr_p, tl_p, config, registry, filter, rt, cancel) = {
        let mut s = app.state.lock();
        if s.batch_running {
            return;
        }
        if s.batch_queue.is_empty() {
            s.set_notice(
                InfoSeverity::Warning,
                "Import at least one audio or video file first.",
            );
            return;
        }
        let cancel = CancellationToken::new();
        s.batch_running = true;
        s.batch_cancel = Some(cancel.clone());
        s.play_sound("batch_start");
        let list: Vec<_> = s
            .batch_queue
            .iter()
            .enumerate()
            .filter(|(_, i)| i.transcript.is_none())
            .map(|(idx, i)| (idx, i.path.clone(), i.options.clone(), i.project_id.clone()))
            .collect();
        s.log_event("INFO", "batch", &format!("Processing {} queued files", list.len()));
        let asr_p = s.profiles.active_asr().clone();
        let mut cfg = s.config.clone();
        if let Some(dir) = &s.batch_output {
            cfg.exports_dir = dir.display().to_string();
        }
        let (_kind, tl_p) = s.resolve_translator_by_id(&s.profiles.active_translator_profile_id);
        (
            list,
            asr_p,
            tl_p,
            cfg,
            s.registry.clone(),
            s.hallucination_packs.clone(),
            s.tokio_rt.clone(),
            cancel,
        )
    };

    let state = app.state.clone();
    rt.spawn(async move {
        let mut failed = false;
        for (idx, file_path, opts, pid) in paths_list {
            let mut config = config.clone();
            let mut asr_p = asr_p.clone();
            config.source_language = opts.language;
            config.target_language = opts.target;
            if let Some(dir) = opts.output {
                config.exports_dir = dir.display().to_string();
            }
            config.enable_translate = opts.translate;
            config.export_formats = opts.formats;
            config.audio.vad.enabled = opts.vad;
            asr_p.enable_vad = opts.vad;
            asr_p.enable_forced_alignment = opts.align;
            asr_p.params.word_timestamps = opts.align;
            asr_p.enable_diarization = opts.diarize;
            if cancel.is_cancelled() {
                break;
            }
            let (prog_tx, mut prog_rx) =
                tokio::sync::mpsc::unbounded_channel::<st_asr::BatchProgress>();
            let path = PathBuf::from(&file_path);
            let job = process_media_file(
                &path,
                &asr_p,
                &tl_p,
                &config,
                &registry,
                &filter,
                cancel.clone(),
                Some(prog_tx),
            );
            tokio::pin!(job);
            let result = loop {
                tokio::select! {
                    biased;
                    _=cancel.cancelled()=>break None,
                    result=&mut job=>break Some(result),
                    Some(p)=prog_rx.recv()=>{
                        let mut s=state.lock();
                        if let Some(item)=s.batch_queue.get_mut(idx){
                            item.status=format!("{} ({}/{})",p.stage,p.chunk_index,p.total_chunks);
                        }
                        s.notify_ui();
                    }
                }
            };
            let Some(result) = result else {
                state.lock().batch_queue[idx].status = "Cancelled".into();
                break;
            };
            match result {
                Ok(mut res) => {
                    let mut s = state.lock();
                    let cue_count = res.transcript.segments.len();
                    let fname = PathBuf::from(&file_path)
                        .file_stem()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Batch Output".into());
                    let exp_strs: Vec<String> = res
                        .exported_paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect();
                    // Only populate an empty project. Reprocessing preserves edited versions.
                    let existing = s
                        .media_projects
                        .iter()
                        .find(|p| Some(&p.id) == pid.as_ref())
                        .cloned();
                    if let Some(p) = &existing {
                        res.transcript.title = p.title.clone();
                    }
                    let pending = existing.filter(|p| {
                        p.cue_count == 0 && s.active_editor_project_id.as_ref() != Some(&p.id)
                    });
                    let proj = s.save_batch_result(
                        pending,
                        fname.clone(),
                        Some(file_path.clone()),
                        exp_strs,
                        &res.transcript,
                        res.decoded_audio.duration_ms,
                        asr_p.enable_diarization,
                        asr_p.dropdown_label(),
                        config.enable_translate.then(|| tl_p.dropdown_label()),
                    );

                    // Save a grouped History session for this batch run
                    let sid = s.start_history_session(
                        "batch",
                        format!("Batch · {fname}"),
                        Some(file_path.clone()),
                        asr_p.enable_diarization && !res.transcript.speakers.is_empty(),
                    );
                    let to_col = if config.enable_translate {
                        config.target_language.to_uppercase()
                    } else {
                        String::new()
                    };
                    let tl_col = if config.enable_translate {
                        tl_p.dropdown_label()
                    } else {
                        "ASR Only".into()
                    };
                    for seg in &res.transcript.segments {
                        let sp_lbl = seg
                            .speaker_id
                            .as_deref()
                            .map(|id| res.transcript.speaker_display_name(id))
                            .unwrap_or_default();
                        s.record_history_entry_in_session(
                            &sid,
                            &sp_lbl,
                            &config.source_language.to_uppercase(),
                            &to_col,
                            &asr_p.dropdown_label(),
                            &tl_col,
                            &seg.text,
                            seg.translated_text.as_deref().unwrap_or(""),
                        );
                    }
                    s.end_history_session(&sid);

                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("Done ({cue_count} cues)");
                        item.segments_count = cue_count;
                        item.transcript = Some(res.transcript.clone());
                        item.project_id = Some(proj.id.clone());
                    }

                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Saved '{fname}' ({cue_count} cues) to Hub & History."),
                    );
                }
                Err(e) => {
                    let mut s = state.lock();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("Error: {e}");
                    }
                    failed = true;
                    s.play_sound("batch_error");
                    s.set_notice(InfoSeverity::Error, format!("Batch error: {e}"));
                }
            }
        }
        let mut s = state.lock();
        if cancel.is_cancelled() {
            s.set_notice(
                InfoSeverity::Info,
                "Batch cancelled. Run the queue to resume pending files.",
            );
        } else if !failed {
            s.play_sound("batch_complete");
        }
        if cancel.is_cancelled() {
            tracing::info!("Batch cancelled");
        } else if failed {
            s.log_event("WARN", "batch", "Batch finished with errors");
        } else {
            s.log_event("INFO", "batch", "Batch complete");
        }
        s.batch_running = false;
        s.batch_cancel = None;
        s.notify_ui();
    });
}

use crate::text_input::FluentTextInput;

pub(crate) struct Review {
    path: PathBuf,
    title: Entity<FluentTextInput>,
    tags: Entity<FluentTextInput>,
    source: Arc<Mutex<String>>,
    target: Arc<Mutex<String>>,
    output: Arc<Mutex<Option<PathBuf>>>,
    labels: Vec<String>,
    _tag_events: Subscription,
    scroll: ScrollHandle,
    queue: bool,
    copy: bool,
    options: BatchOptions,
    editing: Option<usize>,
    project: Option<String>,
}

fn import_project_dialog(state: Arc<Mutex<AppState>>) {
    let batch = state.lock().media_hub_tab == MediaHubTab::BatchProcess;
    std::thread::spawn(move || {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Media and subtitles",
                &[
                    "mp4", "mkv", "webm", "avi", "mov", "opus", "mp3", "wav", "flac", "ogg", "m4a",
                    "srt", "vtt", "json",
                ],
            )
            .pick_files()
        {
            let mut s = state.lock();
            s.imports.extend(paths.into_iter().map(|p| (p, batch)));
            s.notify_ui();
        }
    });
}

fn file_title(path: &std::path::Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn make_review(
    app: &SpeechTranslateApp,
    path: PathBuf,
    queue: bool,
    editing: Option<usize>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Review {
    let (options, title, tags) = {
        let s = app.state.lock();
        let item = editing.and_then(|i| s.batch_queue.get(i));
        let project = item.and_then(|job| {
            s.media_projects
                .iter()
                .find(|p| Some(&p.id) == job.project_id.as_ref())
        });
        (
            item.map(|j| j.options.clone())
                .unwrap_or_else(|| BatchOptions::from_state(&s)),
            project
                .map(|p| p.title.clone())
                .unwrap_or_else(|| file_title(&path)),
            project.map(|p| p.tags.join(", ")).unwrap_or_default(),
        )
    };
    let tag_input =
        cx.new(|cx| FluentTextInput::new("", "Type a tag, then press Enter or comma", false, cx));
    let events = cx.subscribe(
        &tag_input,
        |app, input, ev: &crate::text_input::TextInputEvent, cx| {
            let Some(review) = app.review.as_mut() else {
                return;
            };
            let raw = match ev {
                crate::text_input::TextInputEvent::Submit(v) => v,
                crate::text_input::TextInputEvent::Changed(v) if v.contains([',', ';', '，']) => v,
                _ => return,
            };
            add_tags(&mut review.labels, raw);
            input.update(cx, |i, cx| i.set_value("", cx));
            cx.notify();
        },
    );
    let mut labels = vec![];
    add_tags(&mut labels, &tags);
    Review {
        path,
        queue,
        editing,
        project: None,
        copy: false,
        title: cx.new(|cx| FluentTextInput::new(title, "Project title", false, cx)),
        tags: tag_input,
        labels,
        _tag_events: events,
        scroll: ScrollHandle::new(),
        source: Arc::new(Mutex::new(options.language.clone())),
        target: Arc::new(Mutex::new(options.target.clone())),
        output: Arc::new(Mutex::new(options.output.clone())),
        options,
    }
}

pub(crate) fn review_modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Option<Stateful<Div>> {
    if app.review.is_none() {
        let project = {
            let mut s = app.state.lock();
            s.edit_hub_project
                .take()
                .and_then(|id| s.media_projects.iter().find(|p| p.id == id).cloned())
        };
        if let Some(p) = project {
            let path = p
                .media_path
                .or_else(|| p.exported_paths.first().cloned())
                .or(p.subtitle_json_path)
                .unwrap_or_default();
            let mut review = make_review(app, path.into(), false, None, cx);
            review.project = Some(p.id);
            review.title.update(cx, |i, cx| i.set_value(p.title, cx));
            review.labels = p.tags;
            *review.source.lock() = p.source_lang;
            app.review = Some(review);
        } else {
            let (path, queue) = app.state.lock().imports.pop_front()?;
            app.review = Some(make_review(app, path, queue, None, cx));
        }
    }
    let r = app.review.as_ref()?;
    let (theme, remaining) = {
        let s = app.state.lock();
        (s.config.theme, s.imports.len())
    };
    for input in [&r.title, &r.tags] {
        input.update(cx, |i, _| i.set_theme_mode(theme));
    }
    let ext = r
        .path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let sub = matches!(ext.as_str(), "srt" | "vtt" | "json");
    let metadata = r.project.is_some();
    let edit = r.editing.is_some() || metadata;
    let mut tasks = div().flex().flex_wrap().gap(px(10.0));
    let opts = &r.options;
    for (id, checked, label) in [
        (0, r.queue, "Transcribe"),
        (1, opts.translate, "Translate"),
        (2, opts.diarize, "Identify speakers"),
        (3, opts.vad, "Voice detection"),
        (4, opts.align, "Word timing"),
    ] {
        if sub || metadata || (!r.queue && id != 0) || (edit && id == 0) {
            continue;
        }
        tasks = tasks.child(
            div()
                .id(("task", id as usize))
                .w(px(134.0))
                .cursor_pointer()
                .child(fluent_checkbox(t, checked, label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(r) = this.review.as_mut() {
                        let flag = match id {
                            0 => &mut r.queue,
                            1 => &mut r.options.translate,
                            2 => &mut r.options.diarize,
                            3 => &mut r.options.vad,
                            4 => &mut r.options.align,
                            _ => &mut r.copy,
                        };
                        *flag = !*flag;
                    }
                    cx.notify();
                })),
        );
    }
    let mut formats = div().flex().flex_wrap().gap(px(12.0));
    for &fmt in ExportFormat::all() {
        formats = formats.child(
            div()
                .id(SharedString::from(format!("out-{}", fmt.extension())))
                .w(px(78.0))
                .cursor_pointer()
                .child(fluent_checkbox(
                    t,
                    opts.formats.contains(&fmt),
                    fmt.extension().to_uppercase(),
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(r) = this.review.as_mut() {
                        let list = &mut r.options.formats;
                        if list.contains(&fmt) {
                            list.retain(|f| *f != fmt);
                        } else {
                            list.push(fmt);
                        }
                    }
                    cx.notify();
                })),
        );
    }
    let cover = if sub {
        None
    } else {
        app.thumbnails.get(r.path.clone(), &app.state)
    };
    let dest = r.output.lock().clone().unwrap_or_else(|| {
        let s = app.state.lock();
        s.batch_output
            .clone()
            .unwrap_or_else(|| s.paths.exports_dir.clone())
    });
    let output = r.output.clone();
    let chips = div()
        .flex()
        .flex_wrap()
        .gap(px(5.0))
        .children(r.labels.iter().enumerate().map(|(i, label)| {
            div()
                .id(("tag", i))
                .rounded(px(5.0))
                .bg(t.bg_control)
                .px(px(8.0))
                .py(px(4.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .max_w(px(190.0))
                .cursor_pointer()
                .hover(move |d| d.bg(t.bg_control_hover))
                .child(div().truncate().child(label.clone()))
                .child(fluent_icon("clear", 10.0, t.text_secondary))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(r) = &mut a.review {
                        r.labels.remove(i);
                    }
                    cx.notify();
                }))
        }));
    let details = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_color(t.text_secondary).child("Project title"))
                .child(r.title.clone())
                .child(
                    div()
                        .flex()
                        .gap(px(12.0))
                        .child(language_picker(app, t, r.source.clone(), false, cx))
                        .when(!sub && r.queue && opts.translate, |d| {
                            d.child(language_picker(app, t, r.target.clone(), true, cx))
                        }),
                )
                .child(div().text_color(t.text_secondary).child("Tags"))
                .child(r.tags.clone())
                .when(!r.labels.is_empty(), |d| d.child(chips)),
        )
        .when(!metadata && !sub, |d| {
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(if edit {
                        "Transcription options"
                    } else {
                        "Batch tasks"
                    }))
                    .child(tasks),
            )
        })
        .when(!sub && r.queue, |d| {
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Export subtitles"),
                    )
                    .child(formats)
                    .when(opts.formats.is_empty(), |d| {
                        d.child(div().text_color(t.text_secondary).child("Save in Hub only"))
                    })
                    .when(!opts.formats.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("folder", 14.0, t.text_secondary))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_color(t.text_secondary)
                                        .child(dest.display().to_string()),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("change-folder")
                                        .child("Change...")
                                        .on_click(cx.listener(move |a, _, _, _| {
                                            pick_output(a.state.clone(), Some(output.clone()))
                                        })),
                                ),
                        )
                    }),
            )
        });
    let body = div()
        .flex()
        .gap(px(14.0))
        .pr(px(12.0))
        .child(
            group_box(t)
                .w(px(224.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(media_preview(t, cover, sub).w_full().h(px(110.0)))
                .child(
                    div().font_weight(FontWeight::SEMIBOLD).truncate().child(
                        r.path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    ),
                )
                .child(div().text_color(t.accent).child(ext.to_uppercase()))
                .child(
                    div().text_color(t.text_muted).truncate().child(
                        r.path
                            .parent()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                    ),
                )
                .when(!edit, |d| {
                    d.child(div().h(px(1.0)).bg(t.border_subtle))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("File storage"),
                        )
                        .child(
                            div()
                                .id("copy-import")
                                .cursor_pointer()
                                .child(fluent_checkbox(t, r.copy, "Copy into Hub"))
                                .on_click(cx.listener(|a, _, _, cx| {
                                    if let Some(r) = &mut a.review {
                                        r.copy = !r.copy;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().text_color(t.text_secondary).child(if r.copy {
                            "Keep the original and use a separate copy."
                        } else {
                            "Link the file in its current location."
                        }))
                }),
        )
        .child(details);
    Some(
        div()
            .id("review-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000088))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(812.0))
                    .max_w_full()
                    .max_h_full()
                    .p(px(18.0))
                    .rounded(px(10.0))
                    .bg(t.bg_popup)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .text_xs()
                    .text_color(t.text_primary)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if metadata {
                                "Edit project details"
                            } else if edit {
                                "Edit batch job"
                            } else if sub {
                                "Import subtitles"
                            } else {
                                "Import media"
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .min_h(px(0.0))
                            .flex_shrink_1()
                            .child(
                                div()
                                    .id("review-content")
                                    .max_h_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&r.scroll)
                                    .child(body),
                            )
                            .child(fluent_v_scrollbar(t, &r.scroll)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .pt(px(10.0))
                            .border_t_1()
                            .border_color(t.border_subtle)
                            .child(div().flex_1().text_color(t.text_secondary).child(
                                if remaining > 0 {
                                    format!("{remaining} more to review")
                                } else if !sub && r.queue {
                                    "Save in Hub and add to Batch Process".into()
                                } else {
                                    "Save in Hub".into()
                                },
                            ))
                            .when(remaining > 0, |d| {
                                d.child(
                                    fluent_btn(t, false)
                                        .id("cancel-all")
                                        .child("Cancel all")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.review = None;
                                            this.state.lock().imports.clear();
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                fluent_btn(t, false)
                                    .id("cancel-import")
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.review = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("apply-import")
                                    .child(if edit {
                                        "Save"
                                    } else if !sub && r.queue {
                                        "Import and queue"
                                    } else {
                                        "Import"
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let Some(mut r) = this.review.take() else {
                                            return;
                                        };
                                        let title = r.title.read(cx).value().trim().to_string();
                                        let mut tags = r.labels;
                                        add_tags(&mut tags, r.tags.read(cx).value());
                                        r.options.language = r.source.lock().clone();
                                        r.options.target = r.target.lock().clone();
                                        r.options.output = r.output.lock().clone();
                                        let path = r.path;
                                        let title = if title.is_empty() {
                                            file_title(&path)
                                        } else {
                                            title
                                        };
                                        let st = this.state.clone();
                                        if let Some(id) = r.project {
                                            let mut s = st.lock();
                                            if let Some(mut p) = s
                                                .media_projects
                                                .iter()
                                                .find(|p| p.id == id)
                                                .cloned()
                                            {
                                                p.title = title;
                                                p.tags = tags;
                                                p.source_lang = r.options.language;
                                                p.updated_at = chrono::Utc::now().to_rfc3339();
                                                s.save_media_project(p);
                                            }
                                        } else if let Some(idx) = r.editing {
                                            let mut s = st.lock();
                                            if let Some(item) = s.batch_queue.get_mut(idx) {
                                                item.options = r.options;
                                                let id = item.project_id.clone();
                                                if let Some(mut p) = s
                                                    .media_projects
                                                    .iter()
                                                    .find(|p| Some(&p.id) == id.as_ref())
                                                    .cloned()
                                                {
                                                    p.title = title;
                                                    p.tags = tags;
                                                    p.source_lang =
                                                        s.batch_queue[idx].options.language.clone();
                                                    s.save_media_project(p);
                                                }
                                            }
                                        } else {
                                            let (queue, copy, options) =
                                                (r.queue, r.copy, r.options);
                                            std::thread::spawn(move || {
                                                if let Err(err) = import_file(
                                                    &st, path, title, tags, queue, copy, options,
                                                ) {
                                                    st.lock().set_notice(
                                                        InfoSeverity::Error,
                                                        format!("Import failed: {err}"),
                                                    );
                                                }
                                            });
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            ),
    )
}

fn import_file(
    state: &Arc<Mutex<AppState>>,
    mut path: PathBuf,
    title: String,
    tags: Vec<String>,
    queue: bool,
    copy: bool,
    options: BatchOptions,
) -> Result<(), String> {
    if !path.is_file() {
        return Err("Choose a file, not a directory.".into());
    }
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let sub = matches!(ext.as_str(), "srt" | "vtt" | "json");
    let mut tr = if sub {
        let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        match ext.as_str() {
            "json" => Transcript::from_json_compat(&raw).map_err(|e| e.to_string())?,
            "vtt" => import_vtt(&raw, title.clone()),
            _ => import_srt(&raw, title.clone()),
        }
    } else {
        if !matches!(
            ext.as_str(),
            "mp4"
                | "mkv"
                | "webm"
                | "avi"
                | "mov"
                | "opus"
                | "mp3"
                | "wav"
                | "flac"
                | "ogg"
                | "m4a"
                | "aac"
                | "wma"
        ) {
            return Err("Unsupported file type".into());
        }
        Transcript::new(&title, &options.language)
    };
    tr.title = title.clone();
    if options.language != "auto" {
        tr.source_language = options.language.clone();
    }
    if copy {
        let dir = state
            .lock()
            .paths
            .exports_dir
            .join("projects")
            .join(Transcript::default().id.to_string());
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(path.file_name().ok_or("Missing filename")?);
        std::fs::copy(&path, &dest).map_err(|e| e.to_string())?;
        path = dest;
    }
    let mut s = state.lock();
    let source = path.display().to_string();
    let dur = tr.timeline_end();
    let mut p = s.create_and_save_media_project_from_transcript(
        title,
        (!sub).then(|| source.clone()),
        if sub { vec![source.clone()] } else { vec![] },
        &tr,
        dur,
        !tr.speakers.is_empty(),
        "Imported".into(),
        tr.translator_id.clone(),
    );
    if p.subtitle_json_path.is_none() {
        s.delete_media_project(&p.id, false);
        return Err("Could not write the project file.".into());
    }
    p.tags = tags;
    if !sub && queue {
        enqueue(&mut s, source, p.id.clone(), options);
    }
    s.save_media_project(p);
    s.media_hub_page = 0;
    if queue && !sub {
        s.media_hub_tab = MediaHubTab::BatchProcess;
    }
    s.set_notice(
        InfoSeverity::Success,
        if queue && !sub {
            "Added to Hub and Batch Process."
        } else {
            "Added to Hub."
        },
    );
    Ok(())
}

fn enqueue(s: &mut AppState, path: String, id: String, options: BatchOptions) {
    s.batch_queue.push(BatchQueueItem {
        path,
        options,
        project_id: Some(id),
        status: "Queued".into(),
        ..Default::default()
    });
}

pub(crate) fn queue_linked(s: &mut AppState, path: PathBuf) {
    let title = file_title(&path);
    let options = BatchOptions::from_state(s);
    let tr = Transcript::new(&title, &options.language);
    let source = path.display().to_string();
    let p = s.create_and_save_media_project_from_transcript(
        title,
        Some(source.clone()),
        vec![],
        &tr,
        0,
        false,
        "Imported".into(),
        None,
    );
    enqueue(s, source, p.id, options);
}

fn open_project(st: Arc<Mutex<AppState>>, id: String, cx: &mut App) {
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
        DropdownOption::with_icon("details", "Edit details and tags...", "edit", false),
    ];
    if p.media_path.is_some() {
        options.push(DropdownOption::with_icon(
            "batch",
            "Add to Batch Process",
            "batch",
            false,
        ));
    }
    options.push(DropdownOption::with_icon(
        "folder",
        "Show file in folder",
        "folder",
        false,
    ));
    for status in MediaProjectStatus::all() {
        options.push(DropdownOption::simple(
            status.label(),
            format!("Mark as {}", status.label()),
            *status == p.status,
        ));
    }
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
                        if AppState::open_media_project_in_editor(st.clone(), p.id) {
                            let _ = st.lock().ui_tx.send(crate::state::UiEvent::OpenSubtitleEditor);
                        }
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
                    "batch" => {
                        if let Some(path) = p.media_path {
                            let mut opts = BatchOptions::from_state(&s);
                            opts.language = p.source_lang;
                            enqueue(&mut s, path, p.id, opts);
                            s.media_hub_tab = MediaHubTab::BatchProcess;
                        }
                    }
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
    let detail = format!(
        "{}   ·   {} cues   ·   {}",
        p.source_lang.to_uppercase(),
        p.cue_count,
        fmt_duration_mmss(p.duration_ms)
    );
    div()
        .id(SharedString::from(format!("project-{id}")))
        .rounded(px(7.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .p(px(10.0))
        .flex()
        .gap(px(10.0))
        .text_xs()
        .when(grid, |d| d.w(px(218.0)).flex_col())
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
                .when(!grid, |d| d.w(px(58.0)).h(px(52.0)))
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
                .child(div().truncate().text_color(t.text_secondary).child(detail))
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
                        .child("Edit")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            open_project(this.state.clone(), id.clone(), cx)
                        })),
                )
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
                                project_menu(this.state.clone(), more.clone(), e.position, w, cx)
                            }),
                        ),
                ),
        )
}

fn render_batch_queue_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    const PAGE: usize = 12;
    let (rows, running, reason, total, profile, ready, dir) = {
        let s = app.state.lock();
        let total = s.batch_queue.len();
        app.queue_page = app.queue_page.min(total.saturating_sub(1) / PAGE);
        let rows = s
            .batch_queue
            .iter()
            .enumerate()
            .skip(app.queue_page * PAGE)
            .take(PAGE)
            .map(|(idx, j)| {
                let title = s
                    .media_projects
                    .iter()
                    .find(|p| Some(&p.id) == j.project_id.as_ref())
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| file_title(std::path::Path::new(&j.path)));
                (
                    idx,
                    title,
                    j.path.clone(),
                    j.options.clone(),
                    j.status.clone(),
                    j.project_id.clone(),
                    j.transcript.is_some(),
                )
            })
            .collect::<Vec<_>>();
        (
            rows,
            s.batch_running,
            s.asr_readiness_reason(),
            total,
            format!(
                "{}   ·   {}",
                s.profiles.active_asr().dropdown_label(),
                s.active_translator_display()
            ),
            s.batch_queue.iter().any(|j| j.transcript.is_none()),
            s.batch_output
                .clone()
                .unwrap_or_else(|| s.paths.exports_dir.clone()),
        )
    };
    let mut list = div().flex().flex_col().gap(px(8.0)).pr(px(12.0));
    if total == 0 {
        list=list.child(div().p(px(30.0)).text_color(t.text_secondary).child("Drop audio or video here. Choose tasks and formats for each file before you run the queue."));
    }
    for (idx, title, path, o, status, pid, done) in rows {
        let cover = app.thumbnails.get(path.into(), &app.state);
        let destination = o.output.clone().unwrap_or_else(|| dir.clone());
        let language = if o.translate {
            format!("{} → {}", o.language, o.target)
        } else {
            o.language.clone()
        };
        let mut tasks = vec!["Transcribe"];
        if o.translate {
            tasks.push("Translate");
        }
        if o.diarize {
            tasks.push("Speakers");
        }
        if o.vad {
            tasks.push("VAD");
        }
        if o.align {
            tasks.push("Word timing");
        }
        let outputs = o
            .formats
            .iter()
            .map(|f| f.extension().to_uppercase())
            .collect::<Vec<_>>()
            .join("  ");
        list = list.child(
            div()
                .flex()
                .items_center()
                .p(px(12.0))
                .gap(px(10.0))
                .bg(t.bg_card)
                .rounded(px(7.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .child(media_preview(t, cover, false).w(px(112.0)).h(px(64.0)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(div().text_color(t.text_secondary).child(format!(
                            "{}   ·   {}",
                            language,
                            tasks.join(" + ")
                        )))
                        .when(!outputs.is_empty(), |d| {
                            d.child(
                                div()
                                    .truncate()
                                    .text_color(t.text_muted)
                                    .child(destination.display().to_string()),
                            )
                        })
                        .child(div().text_color(t.accent).child(if outputs.is_empty() {
                            "Hub only".into()
                        } else {
                            outputs
                        })),
                )
                .child(
                    div()
                        .max_w(px(210.0))
                        .text_color(if done {
                            t.success
                        } else if status.starts_with("Error") {
                            t.danger
                        } else {
                            t.text_secondary
                        })
                        .child(status),
                )
                .when(done, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id(("result", idx))
                            .child("Open")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(id) = pid.clone() {
                                    open_project(this.state.clone(), id, cx);
                                }
                            })),
                    )
                })
                .when(!running, |d| {
                    d.when(!done, |d| {
                        d.child(
                            fluent_btn(t, false)
                                .id(("options", idx))
                                .child("Options")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let path =
                                        PathBuf::from(&this.state.lock().batch_queue[idx].path);
                                    this.review =
                                        Some(make_review(this, path, true, Some(idx), cx));
                                    cx.notify();
                                })),
                        )
                    })
                    .child(guarded_icon_btn(
                        t,
                        ("dequeue", idx),
                        "trash",
                        false,
                        ActionGuard::ready("Remove from queue, keep in Hub"),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().batch_queue.remove(idx);
                            cx.notify();
                        }),
                    ))
                }),
        );
    }
    let guard = if !ready {
        ActionGuard::disabled("Add a media file first")
    } else if let Some(msg) = reason {
        ActionGuard::disabled(msg)
    } else {
        ActionGuard::ready("Process pending files")
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().min_w(px(0.0)).truncate().child(profile))
                .when(!running, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id("batch-output")
                            .child("Choose output...")
                            .on_click(cx.listener(|a, _, _, _| pick_output(a.state.clone(), None))),
                    )
                })
                .child(
                    fluent_btn(t, false)
                        .id("outputs")
                        .child("Open folder")
                        .on_click(move |_, _, _| {
                            let dir = dir.clone();
                            std::thread::spawn(move || {
                                let _ = open::that(dir);
                            });
                        }),
                )
                .when(!running, |d| {
                    d.child(
                        guarded_btn(
                            t,
                            "run",
                            true,
                            guard,
                            cx.listener(|this, _, _, _| start_batch(this)),
                        )
                        .child("Run queue"),
                    )
                })
                .when(running, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id("cancel-batch")
                            .child("Cancel batch")
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(token) = &this.state.lock().batch_cancel {
                                    token.cancel();
                                }
                            })),
                    )
                }),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    div()
                        .id("batch-list")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&app.queue_scroll)
                        .child(list),
                )
                .child(fluent_v_scrollbar(t, &app.queue_scroll)),
        )
        .child(fluent_pagination_bar(
            t,
            "queue",
            app.queue_page,
            PAGE,
            total,
            cx.listener(|a, _, _, cx| {
                a.queue_page = 0;
                cx.notify();
            }),
            cx.listener(|a, _, _, cx| {
                a.queue_page = a.queue_page.saturating_sub(1);
                cx.notify();
            }),
            cx.listener(|a, _, _, cx| {
                a.queue_page += 1;
                cx.notify();
            }),
            cx.listener(move |a, _, _, cx| {
                a.queue_page = total.saturating_sub(1) / PAGE;
                cx.notify();
            }),
        ))
}

#[cfg(test)]
mod tests {
    use super::{AppState, BatchOptions, ExportFormat, import_file};

    #[test]
    fn tags_preserve_phrases_and_ignore_duplicates() {
        let mut tags = vec!["News".to_string()];
        super::add_tags(&mut tags, "news, #Morning  show; interview，INTERVIEW, ,");
        assert_eq!(tags, ["News", "Morning show", "interview"]);
    }

    #[test]
    fn reviewed_batch_import_links_one_project_and_keeps_its_options() {
        let dir = std::env::temp_dir().join(format!("st-review-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let st = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let path = dir.join("sample.mkv");
        std::fs::write(&path, b"reference only").unwrap();
        let options = BatchOptions {
            language: "id".into(),
            target: "ja".into(),
            output: Some(dir.join("captions")),
            translate: true,
            formats: vec![ExportFormat::Vtt],
            ..Default::default()
        };
        import_file(
            &st,
            path.clone(),
            "Custom title".into(),
            vec!["demo".into()],
            true,
            true,
            options,
        )
        .unwrap();
        {
            let s = st.lock();
            let item = &s.batch_queue[0];
            assert_eq!(s.media_projects.len(), 1);
            assert_eq!(item.project_id.as_ref(), Some(&s.media_projects[0].id));
            assert_eq!(item.options.formats, vec![ExportFormat::Vtt]);
            assert!(item.options.translate);
            assert_eq!(item.options.target, "ja");
            assert_eq!(item.options.output, Some(dir.join("captions")));
            assert_eq!(s.media_projects[0].tags, ["demo"]);
            assert_ne!(std::path::Path::new(&item.path), path);
            assert_eq!(
                std::fs::read(&item.path).unwrap(),
                std::fs::read(path).unwrap()
            );
        }
        drop(st);
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn add_tags(tags: &mut Vec<String>, raw: &str) {
    for part in raw.split([',', ';', '，', '\n', '\r']) {
        let value = part
            .trim()
            .trim_start_matches('#')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !value.is_empty()
            && !tags
                .iter()
                .any(|v| v.to_lowercase() == value.to_lowercase())
        {
            tags.push(value);
        }
    }
}

type OutputChoice = Arc<Mutex<Option<PathBuf>>>;
fn pick_output(st: Arc<Mutex<AppState>>, job: Option<OutputChoice>) {
    let base = {
        let s = st.lock();
        s.batch_output
            .clone()
            .unwrap_or_else(|| s.paths.exports_dir.clone())
    };
    std::thread::spawn(move || {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Choose subtitle output folder")
            .set_directory(base)
            .pick_folder()
        {
            if let Some(job) = job {
                *job.lock() = Some(path);
            } else {
                st.lock().batch_output = Some(path);
            }
            st.lock().notify_ui();
        }
    });
}

fn language_picker(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    selection: Arc<Mutex<String>>,
    target: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (langs, flags, codes) = {
        let s = app.state.lock();
        (
            if target {
                s.target_languages_for_active_translator()
            } else {
                s.source_languages_for_active_asr()
            },
            s.config.show_language_flags,
            s.config.show_language_codes,
        )
    };
    let mut code = selection.lock().clone();
    if !langs.iter().any(|l| l.code.eq_ignore_ascii_case(&code)) {
        if let Some(first) = langs.first() {
            code = first.code.clone();
            *selection.lock() = code.clone();
        }
    }
    let label = app.state.lock().language_display(&code);
    let opts = langs
        .iter()
        .map(|l| {
            DropdownOption::language(
                l.code.clone(),
                l.name.clone(),
                flags,
                codes,
                code.eq_ignore_ascii_case(&l.code),
            )
        })
        .collect::<Vec<_>>();
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(div().text_color(t.text_secondary).child(if target {
            "Translate to"
        } else {
            "Source language"
        }))
        .child(
            combo_trigger_with_flag(t, flags.then_some(code.as_str()), label, false)
                .id(if target {
                    "batch-target"
                } else {
                    "batch-source"
                })
                .w_full()
                .h(px(32.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        let selected = selection.clone();
                        let state = a.state.clone();
                        DropdownPopupWindow::open(
                            state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(w, e.position, 280.0),
                                width: 280.0,
                                max_height: 350.0,
                                searchable: true,
                                options: opts.clone(),
                                on_select: Arc::new(move |val| {
                                    *selected.lock() = val;
                                    state.lock().notify_ui();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        )
}

#[derive(Default, Clone)]
pub(crate) struct Thumbnails {
    cache: Arc<Mutex<std::collections::HashMap<PathBuf, Option<Arc<Image>>>>>,
}
impl Thumbnails {
    fn get(&self, path: PathBuf, st: &Arc<Mutex<AppState>>) -> Option<Arc<Image>> {
        let mut cache = self.cache.lock();
        if let Some(result) = cache.get(&path) {
            return result.clone();
        }
        if cache.len() >= 160 {
            cache.clear();
        }
        cache.insert(path.clone(), None);
        drop(cache);
        let images = self.cache.clone();
        let rt = st.lock().tokio_rt.clone();
        let weak = Arc::downgrade(st);
        rt.spawn(async move {
            static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
            let Ok(permit) = LIMIT.acquire().await else {
                return;
            };
            let source = path.clone();
            let image = tokio::task::spawn_blocking(move || thumbnail(&source))
                .await
                .ok()
                .flatten();
            drop(permit);
            if let Some(image) = image {
                images.lock().insert(path, Some(Arc::new(image)));
                if let Some(state) = weak.upgrade() {
                    state.lock().notify_ui();
                }
            }
        });
        None
    }
}

fn thumbnail(path: &std::path::Path) -> Option<Image> {
    if !path.is_file() {
        return None;
    }
    // Attached cover art is also a video stream in FFmpeg.
    let mut cmd = st_audio::decode::media_command("ffmpeg");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .args(["-nostdin", "-v", "error", "-threads", "1", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            "scale=384:216:force_original_aspect_ratio=decrease",
            "-f",
            "image2pipe",
            "-c:v",
            "mjpeg",
            "pipe:1",
        ])
        .output()
        .ok()?;
    (out.status.success() && !out.stdout.is_empty())
        .then(|| Image::from_bytes(ImageFormat::Jpeg, out.stdout))
}

fn media_preview(t: FluentTheme, cover: Option<Arc<Image>>, subtitle: bool) -> Div {
    div()
        .rounded(px(6.0))
        .overflow_hidden()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.bg_input)
        .when(cover.is_none(), |d| {
            d.child(fluent_icon(
                if subtitle { "editor" } else { "waveform" },
                28.0,
                t.accent,
            ))
        })
        .when_some(cover, |d, image| {
            d.child(img(image).size_full().object_fit(ObjectFit::Cover))
        })
}
