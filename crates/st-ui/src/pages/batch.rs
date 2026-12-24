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

// GPUI 0.3 converts OS file drops to pointer events after choosing the
// input modality. After a keypress, hover and drop hit tests stay
// disabled until a pointer move is dispatched in its own event cycle.
fn restore_drag_hover(drag: &DragMoveEvent<ExternalPaths>, window: &mut Window, cx: &mut App) {
    if window.last_input_was_keyboard() {
        let movement = drag.event.clone();
        window.defer(cx, move |win, cx| {
            if cx.has_active_drag() && win.last_input_was_keyboard() {
                win.dispatch_event(movement.to_platform_input(), cx);
            }
        });
    }
}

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

    let position = app.animator.hub_position.value();
    let progress = if active_tab == MediaHubTab::BatchProcess {
        position
    } else {
        1. - position
    };
    let fade = if app.state.lock().config.animations.page_transitions {
        0.65 + 0.35 * progress
    } else {
        1.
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
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .cursor_pointer()
            .hover(move |s| s.bg(t.bg_control_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.lock().media_hub_tab = target;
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

    let on_drop = move |this: &mut SpeechTranslateApp,
                        files: &ExternalPaths,
                        _: &mut Window,
                        cx: &mut Context<SpeechTranslateApp>| {
        let batch = active_tab == MediaHubTab::BatchProcess;
        this.state
            .lock()
            .imports
            .extend(files.0.iter().cloned().map(|path| (path, batch)));
        cx.notify();
    };
    div()
        .relative()
        .on_drag_move::<ExternalPaths>(restore_drag_hover)
        .on_drop(cx.listener(on_drop))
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
                .relative()
                .child(
                    div()
                        .absolute()
                        .left(relative(position * 0.5))
                        .top_0()
                        .w(relative(0.5))
                        .h_full()
                        .p(px(3.))
                        .child(
                            div()
                                .size_full()
                                .rounded(px(6.))
                                .bg(t.bg_control)
                                .border_1()
                                .border_color(t.border_control),
                        ),
                )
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
        .child(div().flex_1().min_h(px(0.0)).opacity(fade).child(body))
        .when(cx.has_active_drag(), |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .debug_selector(|| "media-drop-indicator".into())
                    .rounded(px(12.))
                    .border_2()
                    .border_color(t.accent)
                    .bg(t.bg_canvas.opacity(0.94))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .gap(px(10.))
                    .opacity(0.)
                    .occlude()
                    .on_drop(cx.listener(on_drop))
                    .drag_over::<ExternalPaths>(|s, _, _, _| s.opacity(1.))
                    .child(fluent_icon("download", 36., t.accent))
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                        if active_tab == MediaHubTab::BatchProcess {
                            "Drop files to review batch jobs"
                        } else {
                            "Drop files to import into Hub"
                        },
                    ))
                    .child(
                        div()
                            .text_sm()
                            .text_color(t.text_secondary)
                            .child("Audio, video or subtitle files"),
                    ),
            )
        })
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

fn profiles(
    s: &AppState,
    ready: &[st_core::AsrEngineProfile],
    o: &BatchOptions,
) -> Result<(st_core::AsrEngineProfile, st_core::TranslatorProfile), String> {
    let asr = ready
        .iter()
        .find(|p| p.id == o.asr_profile)
        .cloned()
        .ok_or("Choose an installed or verified speech model in Options.")?;
    let (kind, translator) = s.resolve_translator_by_id(&o.translator_profile);
    if o.translate {
        if !o
            .translator_profile
            .strip_prefix("web:")
            .is_some_and(|id| st_translate::FREE_WEB_PROVIDERS.iter().any(|p| p.id == id))
            && !s
                .profiles
                .translator_profiles
                .iter()
                .any(|p| p.id == o.translator_profile)
        {
            return Err("Choose an available translation method in Options.".into());
        }
        if kind == st_core::TranslatorKind::WhisperNativeToEnglish
            && (o.target != "en"
                || !s
                    .registry
                    .get(&asr.model_id)
                    .is_some_and(|m| m.spec.runtime == st_core::ModelRuntime::WhisperCpp))
        {
            return Err(
                "Whisper translation requires a Whisper model and English as the target.".into(),
            );
        }
    }
    Ok((asr, translator))
}

fn start_batch(app: &SpeechTranslateApp) {
    let (paths_list, config, registry, filter, rt, cancel) = {
        let mut s = app.state.lock();
        if s.batch_running {
            return;
        }
        let ready = s.ready_asr_profiles();
        let jobs = s
            .batch_queue
            .iter()
            .enumerate()
            .filter(|(_, item)| item.transcript.is_none())
            .map(|(idx, item)| {
                let pair = profiles(&s, &ready, &item.options)?;
                Ok((idx, item.clone(), pair))
            })
            .collect::<Result<Vec<_>, String>>();
        let list = match jobs {
            Ok(jobs) if jobs.is_empty() => return,
            Ok(jobs) => jobs,
            Err(reason) => {
                s.set_notice(InfoSeverity::Warning, reason);
                return;
            }
        };
        let cancel = CancellationToken::new();
        s.batch_running = true;
        s.batch_cancel = Some(cancel.clone());
        s.play_sound("batch_start");
        s.log_event(
            "INFO",
            "batch",
            &format!("Processing {} queued files", list.len()),
        );
        let mut cfg = s.config.clone();
        if let Some(dir) = &s.batch_output {
            cfg.exports_dir = dir.display().to_string();
        }
        (
            list,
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
        for (idx, item, (mut asr_p, tl_p)) in paths_list {
            let opts = item.options;
            let file_path = item.path.clone();
            let pid = item.project_id;
            let mut config = config.clone();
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
                &item.title,
                opts.max_words_per_line,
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
                    if cancel.is_cancelled() {
                        state.lock().batch_queue[idx].status = "Cancelled".into();
                        break;
                    }
                    let path = if item.copy {
                        match copy_media(&state, &path) {
                            Ok(p) => p,
                            Err(err) => {
                                failed = true;
                                state.lock().batch_queue[idx].status =
                                    format!("Copy failed: {err}");
                                continue;
                            }
                        }
                    } else {
                        path.clone()
                    };
                    let file_path = path.display().to_string();
                    res.transcript.media_path = Some(file_path.clone());
                    let mut s = state.lock();
                    if cancel.is_cancelled() {
                        s.batch_queue[idx].status = "Cancelled".into();
                        break;
                    }
                    let cue_count = res.transcript.segments.len();
                    let fname = item.title.clone();
                    let exp_strs: Vec<String> = res
                        .exported_paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect();
                    // In-place reprocess preserves locked edits & syncs directly into the open/cached Editor.
                    // Empty pending imports are also populated in-place.
                    let existing = s
                        .media_projects
                        .iter()
                        .find(|p| Some(&p.id) == pid.as_ref())
                        .cloned();
                    let origin = existing
                        .as_ref()
                        .and_then(|p| p.import_path.clone())
                        .unwrap_or_else(|| item.path.clone());
                    let is_empty_pending = existing.as_ref().is_some_and(|p| {
                        p.batch_run.is_none()
                            && p.cue_count == 0
                            && s.active_editor_project_id.as_ref() != Some(&p.id)
                    });
                    let do_in_place =
                        existing.is_some() && (item.update_in_place || is_empty_pending);
                    let target_existing = if do_in_place { existing } else { None };
                    let merged_transcript = if let Some(ref ex) = target_existing
                        && !is_empty_pending
                    {
                        let base_tr =
                            if s.active_editor_project_id.as_deref() == Some(ex.id.as_str()) {
                                Some(s.editor.transcript.clone())
                            } else {
                                ex.subtitle_json_path
                                    .as_deref()
                                    .and_then(|p| std::fs::read_to_string(p).ok())
                                    .and_then(|raw| Transcript::from_json_compat(&raw).ok())
                            };
                        match base_tr {
                            Some(old) => Transcript::merge_preserving_locks(&old, &res.transcript),
                            None => res.transcript.clone(),
                        }
                    } else {
                        res.transcript.clone()
                    };
                    let (locked_text_kept, locked_tl_kept) = merged_transcript
                        .segments
                        .iter()
                        .fold((0usize, 0usize), |(a, b), seg| {
                            (
                                a + usize::from(seg.text_locked),
                                b + usize::from(seg.translation_locked),
                            )
                        });
                    let proj = s.save_batch_result(
                        target_existing,
                        Some(origin),
                        item.source_sha256,
                        item.tags,
                        fname.clone(),
                        Some(file_path.clone()),
                        exp_strs,
                        &merged_transcript,
                        res.decoded_audio.duration_ms,
                        asr_p.enable_diarization,
                        asr_p.dropdown_label(),
                        config.enable_translate.then(|| tl_p.dropdown_label()),
                    );

                    let proj = match proj {
                        Ok(project) => project,
                        Err(err) => {
                            s.batch_queue[idx].status = format!("Error: {err}");
                            s.set_notice(
                                InfoSeverity::Error,
                                format!("Could not save batch result: {err}"),
                            );
                            failed = true;
                            continue;
                        }
                    };
                    if do_in_place && !is_empty_pending {
                        s.sync_editor_from_reprocess(
                            &proj.id,
                            &proj.updated_at,
                            merged_transcript.clone(),
                        );
                    }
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
                        item.status = if locked_text_kept > 0 || locked_tl_kept > 0 {
                            format!(
                                "Done ({cue_count} cues · {} locked kept)",
                                locked_text_kept + locked_tl_kept
                            )
                        } else {
                            format!("Done ({cue_count} cues)")
                        };
                        item.segments_count = cue_count;
                        item.transcript = Some(merged_transcript.clone());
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

mod import_queue;
pub(crate) use import_queue::{ImportQueue, cancel_review};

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
    rerun: Option<MediaProject>,
    export_only: bool,
    apply_to_others: bool,
    allow_duplicate: bool,
    update_in_place: bool,
    locked_counts: (usize, usize),
    model: Arc<Mutex<String>>,
    translator: Arc<Mutex<String>>,
}

impl Review {
    fn collect_fields(&mut self, cx: &App) -> (PathBuf, String, Vec<String>) {
        let title = self.title.read(cx).value().trim().to_string();
        let mut tags = std::mem::take(&mut self.labels);
        add_tags(&mut tags, self.tags.read(cx).value());
        self.options.asr_profile = self.model.lock().clone();
        self.options.translator_profile = self.translator.lock().clone();
        self.options.language = self.source.lock().clone();
        self.options.target = self.target.lock().clone();
        self.options.output = self.output.lock().clone();
        let path = std::mem::take(&mut self.path);
        let title = if title.is_empty() {
            file_title(&path)
        } else {
            title
        };
        (path, title, tags)
    }
}

fn import_project_dialog(state: Arc<Mutex<AppState>>) {
    let batch = state.lock().media_hub_tab == MediaHubTab::BatchProcess;
    std::thread::spawn(move || {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Media and subtitles",
                &[
                    "mp4", "mkv", "webm", "avi", "mov", "opus", "mp3", "wav", "flac", "ogg", "m4a",
                    "srt", "vtt", "json", "aac", "wma",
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
        (
            item.map(|j| j.options.clone())
                .unwrap_or_else(|| BatchOptions::from_state(&s)),
            item.map(|j| j.title.clone())
                .unwrap_or_else(|| file_title(&path)),
            item.map(|j| j.tags.join(", ")).unwrap_or_default(),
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
        rerun: None,
        export_only: false,
        apply_to_others: false,
        allow_duplicate: false,
        update_in_place: false,
        locked_counts: (0, 0),
        model: Arc::new(Mutex::new(options.asr_profile.clone())),
        translator: Arc::new(Mutex::new(options.translator_profile.clone())),
        copy: editing
            .and_then(|i| app.state.lock().batch_queue.get(i).map(|j| j.copy))
            .unwrap_or(false),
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
            let export = s.reexport_project.is_some();
            let repeat = s.reprocess_project.is_some();
            s.reexport_project
                .take()
                .or_else(|| s.reprocess_project.take())
                .or_else(|| s.edit_hub_project.take())
                .and_then(|id| s.media_projects.iter().find(|p| p.id == id).cloned())
                .map(|project| (project, repeat, export))
        };
        if let Some((p, repeat, export)) = project {
            let path = p
                .media_path
                .clone()
                .or_else(|| p.exported_paths.first().cloned())
                .or_else(|| p.subtitle_json_path.clone())
                .unwrap_or_default();
            let mut review = make_review(app, path.into(), repeat || export, None, cx);
            review
                .title
                .update(cx, |i, cx| i.set_value(p.title.clone(), cx));
            review.labels = p.tags.clone();
            review.options.language = p.source_lang.clone();
            if (repeat || export)
                && let Some(run) = &p.batch_run
            {
                review.options.asr_profile = run.asr_profile.clone();
                if let Some(id) = &run.translator_profile {
                    review.options.translator_profile = id.clone();
                }
                review.options.translate = run.translator_profile.is_some();
                review.options.language = run.language.clone();
                if let Some(target) = &run.target {
                    review.options.target = target.clone();
                }
                review.options.vad = run.vad;
                review.options.align = run.align;
                review.options.diarize = run.diarize;
                review.options.formats = run.formats.clone();
                review.options.max_words_per_line = run.max_words_per_line;
                review.options.output = p
                    .exported_paths
                    .last()
                    .and_then(|path| PathBuf::from(path).parent().map(|p| p.to_owned()));
            }
            if export && review.options.formats.is_empty() {
                review.options.formats.push(ExportFormat::Srt);
            }
            *review.source.lock() = review.options.language.clone();
            *review.target.lock() = review.options.target.clone();
            *review.model.lock() = review.options.asr_profile.clone();
            *review.translator.lock() = review.options.translator_profile.clone();
            *review.output.lock() = review.options.output.clone();
            if repeat || export {
                review.export_only = export;
                if repeat {
                    let counts = {
                        let s = app.state.lock();
                        let tr_opt = if s.active_editor_project_id.as_deref() == Some(p.id.as_str())
                        {
                            Some(s.editor.transcript.clone())
                        } else {
                            p.subtitle_json_path
                                .as_deref()
                                .and_then(|fp| std::fs::read_to_string(fp).ok())
                                .and_then(|raw| Transcript::from_json_compat(&raw).ok())
                        };
                        tr_opt
                            .map(|tr| {
                                tr.segments.iter().fold((0usize, 0usize), |(a, b), seg| {
                                    (
                                        a + usize::from(seg.text_locked),
                                        b + usize::from(seg.translation_locked),
                                    )
                                })
                            })
                            .unwrap_or((0, 0))
                    };
                    review.locked_counts = counts;
                    review.update_in_place = true;
                }
                review.rerun = Some(p);
            } else {
                review.project = Some(p.id.clone());
                review.rerun = Some(p);
            }
            app.review = Some(review);
        } else {
            import_queue::prepare(app, cx);
            if app.review.is_none() {
                return import_queue::render(app, t, cx);
            }
        }
    }
    let r = app.review.as_ref()?;
    let theme = app.state.lock().config.theme;
    let editing_import = app.import_queue.active.is_some() && app.import_queue.multiple;
    let duplicate = app.import_queue.duplicate(&app.state.lock());
    let checking = !editing_import && app.import_queue.checking();
    let blocked = duplicate.is_some() && !r.allow_duplicate;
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
    let edit = r.editing.is_some() || metadata || r.rerun.is_some();
    let export_only = r.export_only;
    let reprocess = !metadata && !export_only && r.rerun.is_some();
    let mut tasks = div().flex().flex_wrap().gap(px(10.0));
    let opts = &r.options;
    for (id, checked, label, tip) in [
        (
            0,
            r.queue,
            "Transcribe",
            "Recognize speech in this file and save the timed transcript in Hub after processing.",
        ),
        (
            1,
            opts.translate,
            "Translate",
            "Translate each cue with the chosen method. Exports include both languages.",
        ),
        (
            2,
            opts.diarize,
            "Identify speakers",
            "Group voices by their sound and label each speaker in the transcript.",
        ),
        (
            3,
            opts.vad,
            "Voice detection",
            "Split speech at pauses and skip silent audio before recognition.",
        ),
        (
            4,
            opts.align,
            "Word timing",
            "Request word timestamps for precise editing. Availability depends on the speech model.",
        ),
    ] {
        if sub || metadata || (!r.queue && id != 0) || (edit && id == 0) {
            continue;
        }
        tasks = tasks.child(with_fluent_tooltip(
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
            t,
            tip,
            false,
        ));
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
        .when_some(r.rerun.as_ref(), |d, p| d.child(run_summary(t, p)))
        .when(reprocess, |d| {
            let (lt, ltl) = r.locked_counts;
            let has_locks = lt > 0 || ltl > 0;
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .when(has_locks, |box_d| {
                        box_d.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(5.0))
                                .bg(rgba(0xf59e0b16))
                                .border_1()
                                .border_color(rgba(0xf59e0b44))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("lock", 13.0, t.warning))
                                .child(div().text_xs().text_color(t.text_primary).child(format!(
                                    "{lt} text-locked and {ltl} translation-locked cue(s) — locked edits will be preserved when updating in-place."
                                ))),
                        )
                    })
                    .child(
                        div()
                            .id("reprocess-in-place")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(rv) = this.review.as_mut() {
                                    rv.update_in_place = !rv.update_in_place;
                                }
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                r.update_in_place,
                                "Update this project in-place (preserve locked edits & sync Editor)",
                            )),
                    ),
            )
        })
        .when(!export_only, |outer| {
            outer.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(div().text_color(t.text_secondary).child("Project title"))
                    .child(r.title.clone())
                    .when(r.queue && !sub, |d| {
                        d.child(
                            div()
                                .flex()
                                .gap(px(12.))
                                .child(profile_picker(app, t, r.model.clone(), false, cx))
                                .when(opts.translate, |d| {
                                    d.child(profile_picker(app, t, r.translator.clone(), true, cx))
                                }),
                        )
                    })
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
        })
        .when(!metadata && !sub && !export_only, |d| {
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
        .when((!sub && r.queue) || export_only, |d| {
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
                    .child(word_limit(
                        t,
                        "job-wrap",
                        opts.max_words_per_line,
                        cx.listener(|a, n: &usize, _, cx| {
                            if let Some(r) = &mut a.review {
                                r.options.max_words_per_line = *n;
                            }
                            cx.notify();
                        }),
                    ))
                    .when(opts.formats.is_empty(), |d| {
                        d.child(div().text_color(t.text_secondary).child(if export_only {
                            "Choose at least one format"
                        } else {
                            "Save in Hub only"
                        }))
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
                .when(editing_import && !sub, |d| {
                    let apply = div()
                        .id("apply-to-others")
                        .cursor_pointer()
                        .child(fluent_checkbox(t, r.apply_to_others, "Apply to other media"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(r) = this.review.as_mut() {
                                r.apply_to_others = !r.apply_to_others;
                            }
                            cx.notify();
                        }));
                    d.child(with_fluent_tooltip(
                        apply,
                        t,
                        "Copy tasks, profiles, output and storage to other pending media. Titles and tags stay separate.",
                        false,
                    ))
                })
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
            .when(app.import_queue.active.is_some(), |d| {
                d.on_drag_move::<ExternalPaths>(restore_drag_hover)
                    .drag_over::<ExternalPaths>(move |d, _, _, _| {
                        d.border_2().border_color(t.accent)
                    })
                    .on_drop(cx.listener(import_queue::append_drop))
            })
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
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                        if export_only {
                            "Export saved subtitles"
                        } else if reprocess {
                            "Reprocess media"
                        } else if metadata {
                            "Edit project details"
                        } else if edit {
                            "Edit batch job"
                        } else if editing_import {
                            "Review file"
                        } else if sub {
                            "Import subtitles"
                        } else {
                            "Import media"
                        },
                    ))
                    .when_some(duplicate, |d, reason| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .p(px(10.))
                                .rounded(px(6.))
                                .bg(t.warning.opacity(0.09))
                                .border_1()
                                .border_color(t.warning.opacity(0.45))
                                .child(fluent_icon("info", 16., t.warning))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.))
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(reason),
                                        )
                                        .child("Importing again creates a separate item."),
                                )
                                .child(
                                    div()
                                        .id("confirm-duplicate")
                                        .debug_selector(|| "confirm-duplicate".into())
                                        .child(fluent_checkbox(
                                            t,
                                            r.allow_duplicate,
                                            "Import again",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(r) = this.review.as_mut() {
                                                r.allow_duplicate = !r.allow_duplicate;
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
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
                                if export_only {
                                    "Uses the saved transcript without running speech recognition."
                                } else if reprocess {
                                    if r.update_in_place {
                                        "Updates the Hub project & open Editor in-place (preserves locked cues)."
                                    } else {
                                        "Creates a new copy in Hub; your existing result stays untouched."
                                    }
                                } else if checking {
                                    "Checking file contents for duplicates…"
                                } else if editing_import {
                                    "Changes apply when you run the import queue."
                                } else if !sub && r.queue {
                                    "Appears in Hub after successful processing."
                                } else {
                                    "Save in Hub"
                                },
                            ))
                            .child(
                                fluent_btn(t, false)
                                    .id("cancel-import")
                                    .child(if editing_import { "Back" } else { "Cancel" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cancel_review(this);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "apply-import",
                                    true,
                                    if checking {
                                        ActionGuard::disabled(
                                            "Checking file contents for duplicates…",
                                        )
                                    } else if blocked && !editing_import {
                                        ActionGuard::disabled(
                                            "Check Import again to confirm this duplicate",
                                        )
                                    } else if export_only && opts.formats.is_empty() {
                                        ActionGuard::disabled("Select an export format")
                                    } else {
                                        ActionGuard::ready(if editing_import {
                                            "Return to the import queue"
                                        } else {
                                            "Apply the selected settings"
                                        })
                                    },
                                    cx.listener(move |this, _, _, cx| {
                                        let Some(mut r) = this.review.take() else {
                                            return;
                                        };
                                        let (path, title, tags) = r.collect_fields(cx);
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
                                                s.sync_editor_metadata_from_hub(&id);
                                            }
                                        } else if let Some(idx) = r.editing {
                                            let mut s = st.lock();
                                            if let Some(item) = s.batch_queue.get_mut(idx) {
                                                item.title = title;
                                                item.tags = tags;
                                                item.options = r.options;
                                                item.status = "Queued".into();
                                            }
                                        } else if let Some(p) = r.rerun {
                                            if export_only {
                                                reexport(st, p, r.options);
                                            } else {
                                                let mut s = st.lock();
                                                enqueue(
                                                    &mut s,
                                                    BatchQueueItem {
                                                        title,
                                                        tags,
                                                        path: path.display().to_string(),
                                                        options: r.options,
                                                        source_sha256: p.source_sha256,
                                                        project_id: Some(p.id),
                                                        update_in_place: r.update_in_place,
                                                        ..Default::default()
                                                    },
                                                );
                                                this.queue_page =
                                                    s.batch_queue.len().saturating_sub(1) / 12;
                                            }
                                        } else {
                                            let draft = import_queue::Draft {
                                                path,
                                                title,
                                                tags,
                                                options: r.options,
                                                copy: r.copy,
                                                queue: r.queue,
                                                allow_duplicate: r.allow_duplicate,
                                            };
                                            import_queue::save(this, draft, r.apply_to_others);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .debug_selector(|| "apply-import".into())
                                .child(if editing_import {
                                    "Save settings"
                                } else if export_only {
                                    "Export now"
                                } else if reprocess {
                                    "Add to queue"
                                } else if edit {
                                    "Save"
                                } else if !sub && r.queue {
                                    "Import and queue"
                                } else {
                                    "Import"
                                }),
                            ),
                    ),
            ),
    )
}

fn import_file(
    state: &Arc<Mutex<AppState>>,
    mut path: PathBuf,
    source_sha256: Option<String>,
    title: String,
    tags: Vec<String>,
    queue: bool,
    copy: bool,
    options: BatchOptions,
) -> Result<(), String> {
    if !path.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Select a media or subtitle file.".into());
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
    if !sub && queue {
        let mut s = state.lock();
        enqueue(
            &mut s,
            BatchQueueItem {
                source_sha256,
                title,
                tags,
                copy,
                options,
                path: path.display().to_string(),
                ..Default::default()
            },
        );
        return Ok(());
    }
    let origin = path.display().to_string();
    if copy {
        path = copy_media(state, &path)?;
    }
    let mut s = state.lock();
    let source = path.display().to_string();
    s.save_batch_result(
        None,
        Some(origin),
        source_sha256,
        tags,
        title,
        (!sub).then(|| source.clone()),
        if sub { vec![source] } else { vec![] },
        &tr,
        tr.timeline_end(),
        !tr.speakers.is_empty(),
        "Imported".into(),
        tr.translator_id.clone(),
    )?;
    s.media_hub_page = 0;
    s.set_notice(InfoSeverity::Success, "Added to Hub.");
    Ok(())
}

fn copy_media(state: &Arc<Mutex<AppState>>, path: &std::path::Path) -> Result<PathBuf, String> {
    let dir = state
        .lock()
        .paths
        .exports_dir
        .join("projects")
        .join(Transcript::default().id.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(path.file_name().ok_or("Missing filename")?);
    std::fs::copy(path, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

fn enqueue(s: &mut AppState, mut job: BatchQueueItem) {
    job.status = "Queued".into();
    s.batch_queue.push(job);
    s.media_hub_tab = MediaHubTab::BatchProcess;
    s.set_notice(InfoSeverity::Success, "Queued for processing.");
    s.notify_ui();
}

pub(crate) use import_queue::enqueue_linked;

fn queue_linked(s: &mut AppState, path: PathBuf, source_sha256: Option<String>) {
    let options = BatchOptions::from_state(s);
    enqueue(
        s,
        BatchQueueItem {
            source_sha256,
            title: file_title(&path),
            path: path.display().to_string(),
            options,
            ..Default::default()
        },
    );
}

fn export_saved(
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

fn reexport(st: Arc<Mutex<AppState>>, p: MediaProject, options: BatchOptions) {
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
                let title = if j.title.is_empty() {
                    file_title(std::path::Path::new(&j.path))
                } else {
                    j.title.clone()
                };
                (
                    idx,
                    title,
                    j.path.clone(),
                    j.options.clone(),
                    j.status.clone(),
                    j.project_id.clone(),
                    j.transcript.is_some(),
                    j.update_in_place,
                )
            })
            .collect::<Vec<_>>();
        let pending = s
            .batch_queue
            .iter()
            .filter(|j| j.transcript.is_none())
            .count();
        let reason = if s.batch_running || pending == 0 {
            None
        } else {
            let ready = s.ready_asr_profiles();
            let mut seen = std::collections::HashSet::new();
            s.batch_queue
                .iter()
                .filter(|j| j.transcript.is_none())
                .find_map(|j| {
                    let o = &j.options;
                    if !seen.insert((
                        &o.asr_profile,
                        o.translate.then_some((&o.translator_profile, &o.target)),
                    )) {
                        return None;
                    }
                    profiles(&s, &ready, o)
                        .err()
                        .map(|msg| format!("{} · {msg}", j.title))
                })
        };
        (
            rows,
            s.batch_running,
            reason,
            total,
            format!("{pending} pending  ·  {} completed", total - pending),
            pending > 0,
            s.batch_output
                .clone()
                .unwrap_or_else(|| s.paths.exports_dir.clone()),
        )
    };
    let mut list = div().flex().flex_col().gap(px(8.0)).pr(px(12.0));
    if total == 0 {
        list=list.child(div().p(px(30.0)).text_color(t.text_secondary).child("Drop audio or video here. Choose tasks and formats for each file before you run the queue."));
    }
    for (idx, title, path, o, status, pid, done, in_place) in rows {
        let cover = app.thumbnails.get(path.into(), &app.state);
        let destination = o.output.clone().unwrap_or_else(|| dir.clone());
        let language = if o.translate {
            format!("{} → {}", o.language, o.target)
        } else {
            o.language.clone()
        };
        let engines = {
            let s = app.state.lock();
            let mut name = s
                .profiles
                .asr_profiles
                .iter()
                .find(|p| p.id == o.asr_profile)
                .map(|p| p.dropdown_label())
                .unwrap_or_else(|| "Missing profile".into());
            if o.translate {
                let (_, method) = s.resolve_translator_by_id(&o.translator_profile);
                name.push_str("  ·  ");
                if method.id != o.translator_profile {
                    name.push_str("Missing method");
                } else {
                    name.push_str(&method.dropdown_label());
                }
            }
            if o.max_words_per_line > 0 {
                name.push_str(&format!("  ·  {} words/line", o.max_words_per_line));
            }
            name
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
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(title),
                                )
                                .when(in_place, |d| {
                                    d.child(badge(
                                        rgba(0x22d3ee1f),
                                        t.accent,
                                        "In-place · keeps locks",
                                    ))
                                }),
                        )
                        .child(div().text_color(t.text_secondary).child(format!(
                            "{}   ·   {}",
                            language,
                            tasks.join(" + ")
                        )))
                        .child(div().truncate().text_color(t.text_secondary).child(engines))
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
                        ActionGuard::ready("Remove from queue"),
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
    fn queued_import_stays_out_of_hub_and_keeps_its_options() {
        let dir = std::env::temp_dir().join(format!("st-review-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let st = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let path = dir.join("sample.mkv");
        std::fs::write(&path, b"reference only").unwrap();
        let options = BatchOptions {
            asr_profile: "model-a".into(),
            translator_profile: "web:google".into(),
            max_words_per_line: 2,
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
            None,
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
            assert!(s.media_projects.is_empty());
            assert!(item.project_id.is_none());
            assert_eq!(item.options.formats, vec![ExportFormat::Vtt]);
            assert!(item.options.translate);
            assert_eq!(item.options.asr_profile, "model-a");
            assert_eq!(item.options.translator_profile, "web:google");
            assert_eq!(item.options.max_words_per_line, 2);
            assert_eq!(s.media_hub_tab, super::MediaHubTab::BatchProcess);
            assert_eq!(item.options.target, "ja");
            assert_eq!(item.options.output, Some(dir.join("captions")));
            assert_eq!(item.tags, ["demo"]);
            assert_eq!(item.title, "Custom title");
            assert!(item.copy);
            assert_eq!(std::path::Path::new(&item.path), path);
            assert!(
                s.db.as_ref()
                    .unwrap()
                    .list_media_projects()
                    .unwrap()
                    .is_empty()
            );
        }
        // Resolve each job against its own profile, even when the Live selection differs.
        {
            let s = st.lock();
            let base =
                s.profiles
                    .active_asr()
                    .cloned()
                    .unwrap_or_else(|| st_core::AsrEngineProfile {
                        id: "model-base".into(),
                        name: "Test Model".into(),
                        backend: st_core::AsrBackendTab::WhisperCpp,
                        model_id: st_core::AsrBackendTab::WhisperCpp.default_model().into(),
                        base_url: String::new(),
                        api_key: String::new(),
                        remote_model: String::new(),
                        params: st_core::ModelInferenceParams::default(),
                        enable_vad: true,
                        enable_forced_alignment: false,
                        enable_diarization: false,
                        preprocessing: st_core::VoicePreprocessingConfig::default(),
                        hallucination_pack_ids: vec!["base-filter".into()],
                        verified: false,
                        runtime_pack_id: "whisper-cpu".into(),
                    });
            let mut other = base.clone();
            other.id = "model-a".into();
            let ready = [base, other];
            let mut opts = s.batch_queue[0].options.clone();
            let (model, translator) = super::profiles(&s, &ready, &opts).unwrap();
            assert_eq!(model.id, "model-a");
            assert_eq!(translator.id, "web:google");
            opts.translator_profile = "deleted".into();
            assert!(super::profiles(&s, &ready, &opts).is_err());
            opts.translate = false;
            assert!(super::profiles(&s, &ready, &opts).is_ok());
            opts.asr_profile = "deleted".into();
            assert!(super::profiles(&s, &ready, &opts).is_err());
        }
        // A completed job is persisted with its settings. Re-export only needs the saved cues.
        let mut transcript = st_core::Transcript::new("Custom title", "id");
        transcript.target_language = Some("en".into());
        let mut cue = st_core::Segment::new(0, 960, "satu dua tiga");
        cue.translated_text = Some("one two three".into());
        transcript.segments.push(cue);
        transcript.record_batch_run(st_core::BatchRun {
            accelerator: "CUDA".into(),
            align: true,
            asr_profile: "model-a".into(),
            translator_profile: Some("web:google".into()),
            max_words_per_line: 2,
            formats: vec![ExportFormat::Vtt],
            ..Default::default()
        });
        let project = {
            let mut s = st.lock();
            s.save_batch_result(
                None,
                None,
                None,
                vec!["demo".into()],
                "Custom title".into(),
                Some(path.display().to_string()),
                vec![],
                &transcript,
                960,
                false,
                "Model A".into(),
                Some("Google".into()),
            )
            .unwrap();
            s.db.as_ref()
                .unwrap()
                .list_media_projects()
                .unwrap()
                .pop()
                .unwrap()
        };
        assert_eq!(project.tags, ["demo"]);
        let facts = super::project_facts(&project);
        for expected in [
            "ASR · Model A",
            "ID → EN · Google",
            "Word timing",
            "2 words/line",
            "CUDA",
        ] {
            assert!(facts.iter().any(|(_, v)| v.contains(expected)), "{facts:?}");
        }
        let run = project.batch_run.as_ref().unwrap();
        assert_eq!(run.asr_profile, "model-a");
        assert!(!run.finished_at.is_empty());
        std::fs::remove_file(&path).unwrap();
        let options = BatchOptions {
            formats: vec![ExportFormat::Srt],
            max_words_per_line: 2,
            ..Default::default()
        };
        let out = dir.join("new output");
        let files = super::export_saved(&project, &options, &out).unwrap();
        let text = std::fs::read_to_string(&files[0])
            .unwrap()
            .replace("\r\n", "\n");
        assert!(text.contains("satu dua\ntiga"));
        assert!(text.contains("one two\nthree"));
        let next = super::export_saved(&project, &options, &out).unwrap();
        assert_ne!(next, files);
        let raw = std::fs::read_to_string(project.subtitle_json_path.unwrap()).unwrap();
        assert!(raw.contains("satu dua tiga"));
        assert_eq!(st.lock().media_projects.len(), 1);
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

fn run_summary(t: FluentTheme, p: &MediaProject) -> Div {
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

fn profile_picker(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    selected: Arc<Mutex<String>>,
    translate: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let current = selected.lock().clone();
    let entries: Vec<(String, String)> = {
        let s = app.state.lock();
        if translate {
            let mut entries = s.translator_combobox_entries();
            if !entries.iter().any(|(id, _)| id == &current)
                && s.profiles
                    .translator_profiles
                    .iter()
                    .any(|p| p.id == current)
            {
                entries.insert(
                    0,
                    (
                        current.clone(),
                        s.resolve_translator_by_id(&current).1.dropdown_label(),
                    ),
                );
            }
            entries
        } else {
            s.ready_asr_profiles()
                .into_iter()
                .map(|p| (p.id.clone(), p.dropdown_label()))
                .collect()
        }
    };
    let label = entries
        .iter()
        .find(|(id, _)| id == &current)
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| {
            if translate {
                "Choose a method".into()
            } else {
                "Choose a ready model".into()
            }
        });
    let options = entries
        .into_iter()
        .map(|(id, label)| {
            let active = current == id;
            DropdownOption::simple(id, label, active)
        })
        .collect::<Vec<_>>();
    div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(div().text_color(t.text_secondary).child(if translate {
            "Translation method"
        } else {
            "Speech model"
        }))
        .child(
            combo_trigger(t, label, false)
                .id(if translate {
                    "job-translator"
                } else {
                    "job-asr"
                })
                .w_full()
                .h(px(32.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |app, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        let state = app.state.clone();
                        if options.is_empty() {
                            state.lock().set_notice(
                                InfoSeverity::Warning,
                                "Install a speech model or verify an API profile in Settings.",
                            );
                            return;
                        }
                        let selection = selected.clone();
                        DropdownPopupWindow::open(
                            state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(w, e.position, 330.),
                                width: 330.,
                                max_height: 360.,
                                searchable: true,
                                options: options.clone(),
                                on_select: Arc::new(move |id| {
                                    *selection.lock() = id;
                                    state.lock().notify_ui();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        )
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
            if let Some(r) = &app.review {
                if target {
                    let id = r.translator.lock().clone();
                    s.languages_for_translator_id(&id)
                        .into_iter()
                        .filter(|l| l.code != "auto")
                        .collect()
                } else {
                    let id = r.model.lock().clone();
                    s.profiles
                        .asr_profiles
                        .iter()
                        .find(|p| p.id == id)
                        .and_then(|p| s.registry.get(&p.model_id))
                        .map(|m| st_core::languages_for_asr_model(&m.spec, &s.lang_cache))
                        .unwrap_or_else(|| s.source_languages_for_active_asr())
                }
            } else {
                Vec::new()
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
    pub(crate) fn ready_count(&self) -> usize {
        self.cache.lock().values().filter(|v| v.is_some()).count()
    }

    pub(crate) fn get(&self, path: PathBuf, st: &Arc<Mutex<AppState>>) -> Option<Arc<Image>> {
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

pub(crate) fn media_preview(t: FluentTheme, cover: Option<Arc<Image>>, subtitle: bool) -> Div {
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
