use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::state::{
    AppState, BatchQueueItem, InfoSeverity, MediaHubFilter, MediaHubSort, MediaHubTab,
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

/// Screen Translate-inspired **Subtitle Hub** connecting Batch Process with the Subtitle Editor:
/// - `Library Hub`: persistent SQLite-backed media & subtitle project library with filter sidebar,
///   search, sort, grid/list layout, status tracking, missing-file indicator, and 1-click Editor launch.
/// - `Batch Process`: VAD/diarization/translate-aware batch queue that saves finished outputs directly
///   into the Library Hub and History sessions.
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
            .bg(if active { t.bg_control } else { rgba(0x00000000) })
            .border_1()
            .border_color(if active { t.border_control } else { rgba(0x00000000) })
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
                                .child("Subtitle Hub"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Organize completed batch outputs and imported media projects, track review status, or open the Subtitle Editor."),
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
                                .child("Import Media / Sub..."),
                        ),
                ),
        )
        // Segmented full-width tab switcher: Library Hub | Batch Process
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
                    format!("Library Hub ({proj_count})"),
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
    let total_tl = projects
        .iter()
        .filter(|p| p.target_lang.is_some())
        .count();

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
            .bg(if active { t.bg_control } else { rgba(0x00000000) })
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
        .h_full()
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(section_label(t, "LIBRARY"))
        .child(nav_row("hub-f-all".into(), "library", "All Projects", total_all, MediaHubFilter::All, cx))
        .child(nav_row("hub-f-fav".into(), "star", "Favorites", total_fav, MediaHubFilter::Favorites, cx))
        .child(nav_row("hub-f-miss".into(), "help", "Missing Files", total_missing, MediaHubFilter::Missing, cx))
        .child(div().my(px(4.0)).h(px(1.0)).bg(t.border_subtle))
        .child(section_label(t, "REVIEW STATUS"))
        .child(nav_row("hub-f-unrev".into(), "info", "Unreviewed", total_unrev, MediaHubFilter::Status(MediaProjectStatus::Unreviewed), cx))
        .child(nav_row("hub-f-prog".into(), "edit", "In Progress", total_inprog, MediaHubFilter::Status(MediaProjectStatus::InProgress), cx))
        .child(nav_row("hub-f-done".into(), "check", "Completed", total_done, MediaHubFilter::Status(MediaProjectStatus::Completed), cx))
        .child(nav_row("hub-f-arch".into(), "folder", "Archived", total_arch, MediaHubFilter::Status(MediaProjectStatus::Archived), cx))
        .child(div().my(px(4.0)).h(px(1.0)).bg(t.border_subtle))
        .child(section_label(t, "FEATURES"))
        .child(nav_row("hub-f-diar".into(), "users", "Diarized", total_diar, MediaHubFilter::Diarized, cx))
        .child(nav_row("hub-f-tl".into(), "translate", "Translated", total_tl, MediaHubFilter::Translated, cx));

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
                    .bg(if active { t.bg_control } else { rgba(0x00000000) })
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
                    .child(div().text_xs().text_color(if active { t.accent } else { t.text_secondary }).child(format!("# {tg}"))),
            );
        }
    }

    // Build project cards (Grid or List)
    let mut cards_wrap = div().flex().flex_col().gap(px(8.0)).pr(px(12.0));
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
                                .child("Import Media / Sub..."),
                        ),
                ),
        );
    } else {
        for p in &filtered[start..end] {
            let pid_open = p.id.clone();
            let pid_fav = p.id.clone();
            let pid_stat = p.id.clone();
            let pid_del = p.id.clone();
            let ext_badge = p.file_ext_badge();
            let missing = p.has_missing_files();
            let lang_label = match &p.target_lang {
                Some(tl) if !tl.trim().is_empty() => {
                    format!("{} -> {}", p.source_lang.to_uppercase(), tl.to_uppercase())
                }
                _ => format!("{} · ASR Only", p.source_lang.to_uppercase()),
            };
            let exports_target = p
                .exported_paths
                .first()
                .and_then(|ep| PathBuf::from(ep).parent().map(|d| d.to_path_buf()))
                .or_else(|| {
                    p.subtitle_json_path
                        .as_deref()
                        .and_then(|jp| PathBuf::from(jp).parent().map(|d| d.to_path_buf()))
                });
            let (stat_bg, stat_fg) = match p.status {
                MediaProjectStatus::Unreviewed => (t.bg_control, t.text_secondary),
                MediaProjectStatus::InProgress => (rgba(0x22d3ee1f), t.accent),
                MediaProjectStatus::Completed => (t.success_bg, t.success),
                MediaProjectStatus::Archived => (t.bg_input, t.text_muted),
            };
            let sub_path = p
                .media_path
                .clone()
                .or_else(|| p.subtitle_json_path.clone())
                .unwrap_or_else(|| "Transcript only".into());

            cards_wrap = cards_wrap.child(
                div()
                    .p(px(if is_grid { 12.0 } else { 9.0 }))
                    .rounded(px(8.0))
                    .bg(t.bg_card)
                    .border_1()
                    .border_color(if missing { t.warning } else { t.border_subtle })
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    // Left media tile (inspired by Screen Translate book cover card)
                    .when(is_grid, |d| {
                        d.child(
                            div()
                                .w(px(72.0))
                                .h(px(84.0))
                                .flex_shrink_0()
                                .rounded(px(6.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(t.border_control)
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_between()
                                .p(px(6.0))
                                .child(
                                    div()
                                        .w_full()
                                        .px(px(5.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(rgba(0x22d3ee20))
                                        .text_center()
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.accent)
                                        .child(ext_badge.clone()),
                                )
                                .child(fluent_icon("waveform", 22.0, t.text_secondary))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(fmt_duration_mmss(p.duration_ms)),
                                ),
                        )
                    })
                    .when(!is_grid, |d| {
                        d.child(
                            div()
                                .w(px(52.0))
                                .flex_shrink_0()
                                .px(px(6.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(rgba(0x22d3ee1c))
                                .text_center()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.accent)
                                .child(ext_badge),
                        )
                    })
                    // Main metadata & actions column
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(p.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("hub-fav-{}", p.id)))
                                            .flex_shrink_0()
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded(px(4.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(t.bg_control_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                if let Some(mut proj) = s
                                                    .media_projects
                                                    .iter()
                                                    .find(|x| x.id == pid_fav)
                                                    .cloned()
                                                {
                                                    proj.favorite = !proj.favorite;
                                                    s.save_media_project(proj);
                                                }
                                                cx.notify();
                                            }))
                                            .child(fluent_icon(
                                                "star",
                                                14.0,
                                                if p.favorite { t.warning } else { t.text_muted },
                                            )),
                                    ),
                            )
                            .when(is_grid, |d| {
                                d.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(sub_path),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_wrap()
                                    .child(badge(stat_bg, stat_fg, p.status.label()))
                                    .child(badge(rgba(0x22d3ee16), t.accent, lang_label))
                                    .child(badge(t.bg_input, t.text_secondary, format!("{} cues", p.cue_count)))
                                    .when(p.diarized, |d| {
                                        d.child(badge(
                                            t.success_bg,
                                            t.success,
                                            format!("{} spk", p.speaker_count.max(1)),
                                        ))
                                    })
                                    .when(missing, |d| {
                                        d.child(badge(rgba(0xfacc1522), t.warning, "Missing File"))
                                    })
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(p.asr_engine.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .pt(px(2.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        fluent_btn(t, true)
                                            .id(SharedString::from(format!("hub-open-{}", p.id)))
                                            .h(px(27.0))
                                            .px(px(11.0))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let ok = this
                                                    .state
                                                    .lock()
                                                    .open_media_project_in_editor(&pid_open);
                                                if ok {
                                                    AppState::load_project_media_in_background(
                                                        this.state.clone(),
                                                        pid_open.clone(),
                                                    );
                                                    SubtitleEditorWindow::open(
                                                        this.state.clone(),
                                                        cx,
                                                    );
                                                }
                                                cx.notify();
                                            }))
                                            .child(fluent_icon("editor", 12.0, t.accent_text))
                                            .child("Open in Editor"),
                                    )
                                    .child(
                                        fluent_btn(t, false)
                                            .id(SharedString::from(format!("hub-stat-{}", p.id)))
                                            .h(px(27.0))
                                            .px(px(9.0))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                if let Some(mut proj) = s
                                                    .media_projects
                                                    .iter()
                                                    .find(|x| x.id == pid_stat)
                                                    .cloned()
                                                {
                                                    proj.status = proj.status.next();
                                                    proj.updated_at = chrono::Utc::now().to_rfc3339();
                                                    s.save_media_project(proj);
                                                }
                                                cx.notify();
                                            }))
                                            .child(format!("Status: {}", p.status.label())),
                                    )
                                    .when_some(exports_target, |d, dir| {
                                        d.child(
                                            fluent_btn(t, false)
                                                .id(SharedString::from(format!("hub-dir-{}", p.id)))
                                                .h(px(27.0))
                                                .px(px(9.0))
                                                .on_click(move |_, _, _| {
                                                    let _ = open::that(&dir);
                                                })
                                                .child(fluent_icon("folder", 12.0, t.text_primary))
                                                .child("Exports"),
                                        )
                                    })
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            SharedString::from(format!("hub-del-{}", p.id)),
                                            "trash",
                                            false,
                                            ActionGuard::ready("Remove project reference from Library Hub (original media file stays untouched)"),
                                            cx.listener(move |this, _, _, cx| {
                                                this.state
                                                    .lock()
                                                    .delete_media_project(&pid_del, false);
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(27.0))
                                        .h(px(27.0)),
                                    ),
                            ),
                    ),
            );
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
        .child(sidebar)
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
                        .child(div().flex_1().min_w(px(180.0)).child(app.hub_search_input.clone()))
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
                                                screen_origin: popup_anchor_below_click(win, ev.position, 190.0),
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

fn render_batch_queue_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        queue,
        batch_running,
        formats,
        asr_label,
        tl_label,
        exports_dir,
        asr_reason,
        enable_translate,
        vad_on,
        align_on,
        diarize_on,
        diar_cfg,
    ) = {
        let s = app.state.lock();
        (
            s.batch_queue.clone(),
            s.batch_running,
            s.config.export_formats.clone(),
            s.profiles.active_asr().dropdown_label(),
            s.active_translator_display(),
            s.paths.exports_dir.display().to_string(),
            s.asr_readiness_reason(),
            s.config.enable_translate,
            s.effective_vad(),
            s.effective_word_alignment(),
            s.effective_diarization(),
            s.config.diarization.clone(),
        )
    };

    let run_guard = if queue.is_empty() {
        ActionGuard::disabled("Import at least one audio or video file before running batch transcription")
    } else if let Some(reason) = asr_reason {
        ActionGuard::disabled(reason)
    } else {
        ActionGuard::ready("Transcribe queued files, export subtitles, and save references to Library Hub")
    };

    let mut fmt_row = div().flex().items_center().gap(px(14.0)).flex_wrap();
    for fmt in ExportFormat::all() {
        let checked = formats.contains(fmt);
        let fmt_val = *fmt;
        fmt_row = fmt_row.child(
            div()
                .id(SharedString::from(format!("b-fmt-{}", fmt.extension())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    if let Some(pos) = s.config.export_formats.iter().position(|f| *f == fmt_val) {
                        if s.config.export_formats.len() > 1 {
                            s.config.export_formats.remove(pos);
                        }
                    } else {
                        s.config.export_formats.push(fmt_val);
                    }
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_checkbox(t, checked, format!(".{}", fmt.extension()))),
        );
    }

    let max_spk_opts: Vec<DropdownOption> = [2usize, 3, 4, 6, 8, 12]
        .into_iter()
        .map(|n| {
            DropdownOption::simple(
                n.to_string(),
                format!("Up to {n} speakers"),
                diar_cfg.max_speakers == n,
            )
        })
        .collect();

    let mut rows = div().flex().flex_col();
    if queue.is_empty() {
        rows = rows.child(
            div()
                .p(px(18.0))
                .text_xs()
                .text_color(t.text_muted)
                .child("No audio or video files queued. Supports .opus, .mp3, .wav, .flac, .ogg, .m4a, .mp4, .mkv, and .webm. Finished jobs are automatically added to Library Hub."),
        );
    } else {
        for (idx, item) in queue.iter().enumerate() {
            let has_result = item.transcript.is_some();
            let saved_in_hub = item.project_id.is_some();
            rows = rows.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_xs()
                            .text_color(t.text_primary)
                            .child(item.path.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .when(saved_in_hub, |d| {
                                d.child(badge(t.success_bg, t.success, "Saved to Hub"))
                            })
                            .child(badge(rgba(0x22d3ee1f), t.accent, item.status.clone()))
                            .when(has_result, |d| {
                                d.child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!("b-edit-{idx}")))
                                        .h(px(26.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.state.lock().load_batch_item_into_editor(idx);
                                            SubtitleEditorWindow::open(this.state.clone(), cx);
                                        }))
                                        .child(fluent_icon("editor", 12.0, t.accent))
                                        .child("Edit Subtitles"),
                                )
                            })
                            .when(!batch_running, |d| {
                                d.child(
                                    guarded_icon_btn(
                                        t,
                                        SharedString::from(format!("b-rm-{idx}")),
                                        "trash",
                                        false,
                                        ActionGuard::ready("Remove file from batch queue"),
                                        cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if idx < s.batch_queue.len() {
                                                s.batch_queue.remove(idx);
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .w(px(26.0))
                                    .h(px(26.0)),
                                )
                            }),
                    ),
            );
        }
    }

    let pipeline_summary = if enable_translate {
        format!("Pipeline: {asr_label}  ->  {tl_label}")
    } else {
        format!("Pipeline: {asr_label}  (ASR Only · Translation Off)")
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        // Action toolbar row
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(div().text_xs().text_color(t.text_muted).child(pipeline_summary))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            guarded_btn(
                                t,
                                "b-add-files",
                                false,
                                ActionGuard::ready("Select one or more audio or video files to transcribe"),
                                cx.listener(|this, _, _, _| {
                                    let st = this.state.clone();
                                    std::thread::spawn(move || {
                                        if let Some(files) = rfd::FileDialog::new()
                                            .set_title("Import Audio / Video Files")
                                            .add_filter(
                                                "Audio & Video",
                                                &[
                                                    "opus", "mp3", "wav", "flac", "ogg", "m4a",
                                                    "aac", "wma", "mp4", "mkv", "webm", "avi",
                                                    "mov",
                                                ],
                                            )
                                            .pick_files()
                                        {
                                            let mut s = st.lock();
                                            for f in files {
                                                s.batch_queue.push(BatchQueueItem {
                                                    path: f.display().to_string(),
                                                    status: "Queued".into(),
                                                    segments_count: 0,
                                                    transcript: None,
                                                    waveform_peaks: Vec::new(),
                                                    pcm_16khz: None,
                                                    sample_rate: 16_000,
                                                    duration_ms: 0,
                                                    project_id: None,
                                                });
                                            }
                                            let qlen = s.batch_queue.len();
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                format!("Queued {qlen} file(s)"),
                                            );
                                            s.notify_ui();
                                        }
                                    });
                                }),
                            )
                            .child(fluent_icon("plus", 13.0, t.text_primary))
                            .child("Add Files..."),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "b-open-dir",
                                false,
                                ActionGuard::ready("Open the exports directory in your file manager"),
                                cx.listener(|this, _, _, _| {
                                    let dir = this.state.lock().paths.exports_dir.clone();
                                    let _ = open::that(dir);
                                }),
                            )
                            .child(fluent_icon("folder", 13.0, t.text_primary))
                            .child("Exports"),
                        )
                        .when(!batch_running, |d| {
                            d.child(
                                guarded_btn(
                                    t,
                                    "b-run",
                                    true,
                                    run_guard,
                                    cx.listener(|this, _, _, cx| {
                                        start_batch(this);
                                        cx.notify();
                                    }),
                                )
                                .child(fluent_icon("play", 13.0, t.accent_text))
                                .child("Run Batch"),
                            )
                        })
                        .when(batch_running, |d| {
                            d.child(
                                div()
                                    .id("b-cancel")
                                    .h(px(30.0))
                                    .px(px(14.0))
                                    .rounded(px(5.0))
                                    .bg(t.danger)
                                    .text_color(rgb(0xffffff))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Some(tok) = s.batch_cancel.take() {
                                            tok.cancel();
                                        }
                                        s.batch_running = false;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            )
                        }),
                ),
        )
        // Batch Pipeline Options (Translate, Speaker Diarization, Max Speakers, VAD, Word Alignment)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child("Pipeline Options (Translation & Speaker Diarization)"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .flex_wrap()
                        .child(
                            div()
                                .id("b-opt-tl")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.enable_translate = !s.config.enable_translate;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, enable_translate, "Translate subtitles")),
                        )
                        .child(
                            div()
                                .id("b-opt-diar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = !s.effective_diarization();
                                    let prof_def = s.profiles.active_asr().enable_diarization;
                                    s.runtime_asr_overrides.enable_diarization =
                                        if next == prof_def { None } else { Some(next) };
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, diarize_on, "Speaker Diarization")),
                        )
                        .when(diarize_on, |d| {
                            d.child(
                                combo_trigger(
                                    t,
                                    format!("Up to {} speakers", diar_cfg.max_speakers),
                                    false,
                                )
                                .id("b-max-spk-cb")
                                .w(px(154.0))
                                .h(px(26.0))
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
                                                    175.0,
                                                ),
                                                width: 175.0,
                                                max_height: 220.0,
                                                searchable: false,
                                                options: max_spk_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(n) = val.parse::<usize>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.diarization.max_speakers = n;
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                            )
                            .child(
                                div()
                                    .id("b-opt-spk-lbl")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.diarization.include_labels_in_export =
                                            !s.config.diarization.include_labels_in_export;
                                        s.save_all();
                                        cx.notify();
                                    }))
                                    .child(fluent_checkbox(
                                        t,
                                        diar_cfg.include_labels_in_export,
                                        "Include speaker labels in exports",
                                    )),
                            )
                        })
                        .child(
                            div()
                                .id("b-opt-vad")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = !s.effective_vad();
                                    let prof_def = s.profiles.active_asr().enable_vad;
                                    s.runtime_asr_overrides.enable_vad =
                                        if next == prof_def { None } else { Some(next) };
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, vad_on, "VAD Chunking")),
                        )
                        .child(
                            div()
                                .id("b-opt-align")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = !s.effective_word_alignment();
                                    let prof_def = s.profiles.active_asr().enable_forced_alignment;
                                    s.runtime_asr_overrides.enable_forced_alignment =
                                        if next == prof_def { None } else { Some(next) };
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, align_on, "Word Alignment")),
                        ),
                ),
        )
        // Output Formats
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child("Output Formats (Atomic Export + Saved Library Hub Reference)"),
                )
                .child(fmt_row)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!("Export folder: {exports_dir}")),
                ),
        )
        // Queue Table
        .child(
            group_box(t)
                .flex_1()
                .p(px(0.0))
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child(format!("File Queue ({})", queue.len())),
                )
                .child(div().id("batch-queue-scroll").flex_1().overflow_y_scroll().child(rows)),
        )
}

fn import_project_dialog(state: Arc<Mutex<AppState>>) {
    std::thread::spawn(move || {
        let Some(media_file) = rfd::FileDialog::new()
            .set_title("Import Media or Subtitle File into Subtitle Hub")
            .add_filter(
                "Media & Subtitles",
                &[
                    "mp4", "mkv", "webm", "avi", "mov", "opus", "mp3", "wav", "flac", "ogg", "m4a",
                    "srt", "vtt", "json",
                ],
            )
            .pick_file()
        else {
            return;
        };

        let ext = media_file
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let title = media_file
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Imported Project".into());

        if matches!(ext.as_str(), "srt" | "vtt" | "json") {
            let Ok(raw) = std::fs::read_to_string(&media_file) else {
                state
                    .lock()
                    .set_notice(InfoSeverity::Error, "Failed to read subtitle file.");
                return;
            };
            let tr = match ext.as_str() {
                "json" => Transcript::from_json_compat(&raw).ok(),
                "vtt" => Some(import_vtt(&raw, title.clone())),
                _ => Some(import_srt(&raw, title.clone())),
            };
            if let Some(tr) = tr {
                let dur = tr.segments.iter().map(|x| x.end_ms).max().unwrap_or(0);
                let mut s = state.lock();
                s.create_and_save_media_project_from_transcript(
                    title,
                    None,
                    vec![media_file.display().to_string()],
                    &tr,
                    dur,
                    !tr.speakers.is_empty(),
                    "Imported".into(),
                    tr.translator_id.clone(),
                );
                s.media_hub_tab = MediaHubTab::LibraryHub;
                s.set_notice(InfoSeverity::Success, "Imported subtitle project into Library Hub.");
            }
        } else {
            // Queue into Batch Process or create project stub referencing media file
            let dec_dur = st_audio::decode_file_to_16khz_mono(&media_file)
                .map(|d| d.duration_ms)
                .unwrap_or(0);
            let tr = Transcript::new(title.clone(), "auto");
            let mut s = state.lock();
            s.create_and_save_media_project_from_transcript(
                title,
                Some(media_file.display().to_string()),
                Vec::new(),
                &tr,
                dec_dur,
                false,
                "Pending Batch".into(),
                None,
            );
            s.media_hub_tab = MediaHubTab::LibraryHub;
            s.set_notice(
                InfoSeverity::Success,
                "Added media project reference to Library Hub — run Batch Process or open in Subtitle Editor to add subtitles.",
            );
        }
    });
}

fn start_batch(app: &SpeechTranslateApp) {
    let (paths_list, asr_p, tl_p, config, registry, filter, rt, cancel) = {
        let mut s = app.state.lock();
        if s.batch_queue.is_empty() {
            s.set_notice(InfoSeverity::Warning, "Import at least one audio or video file first.");
            return;
        }
        let cancel = CancellationToken::new();
        s.batch_running = true;
        s.batch_cancel = Some(cancel.clone());
        s.play_sound("batch_start");
        let list: Vec<String> = s.batch_queue.iter().map(|i| i.path.clone()).collect();
        let mut asr_p = s.profiles.active_asr().clone();
        asr_p.enable_vad = s.effective_vad();
        asr_p.enable_forced_alignment = s.effective_word_alignment();
        asr_p.enable_diarization = s.effective_diarization();
        asr_p.params.word_timestamps = asr_p.enable_forced_alignment;
        let mut cfg = s.config.clone();
        cfg.audio.vad.enabled = asr_p.enable_vad;
        let (_kind, tl_p) = s.resolve_translator_by_id(&s.profiles.active_translator_profile_id);
        (
            list,
            asr_p,
            tl_p,
            cfg,
            s.registry.clone(),
            s.hallucination_filter.clone(),
            s.tokio_rt.clone(),
            cancel,
        )
    };

    let state = app.state.clone();
    rt.spawn(async move {
        for (idx, file_path) in paths_list.into_iter().enumerate() {
            if cancel.is_cancelled() {
                break;
            }
            let (prog_tx, mut prog_rx) =
                tokio::sync::mpsc::unbounded_channel::<st_asr::BatchProgress>();
            let st_prog = state.clone();
            tokio::spawn(async move {
                while let Some(p) = prog_rx.recv().await {
                    let mut s = st_prog.lock();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("{} ({}/{})", p.stage, p.chunk_index, p.total_chunks);
                    }
                    s.notify_ui();
                }
            });

            match process_media_file(
                &PathBuf::from(&file_path),
                &asr_p,
                &tl_p,
                &config,
                &registry,
                &filter,
                cancel.clone(),
                Some(prog_tx),
            )
            .await
            {
                Ok(res) => {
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
                    let proj = s.create_and_save_media_project_from_transcript(
                        fname.clone(),
                        Some(file_path.clone()),
                        exp_strs,
                        &res.transcript,
                        res.decoded_audio.duration_ms,
                        asr_p.enable_diarization,
                        asr_p.dropdown_label(),
                        config
                            .enable_translate
                            .then(|| tl_p.dropdown_label()),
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
                        item.waveform_peaks = res.decoded_audio.peaks.clone();
                        item.pcm_16khz = Some(Arc::new(res.decoded_audio.pcm_16khz.clone()));
                        item.sample_rate = res.decoded_audio.sample_rate;
                        item.duration_ms = res.decoded_audio.duration_ms;
                        item.project_id = Some(proj.id.clone());
                    }
                    s.load_batch_item_into_editor(idx);
                    s.play_sound("batch_complete");
                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Saved '{fname}' ({cue_count} cues) to Library Hub & History."),
                    );
                }
                Err(e) => {
                    let mut s = state.lock();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("Error: {e}");
                    }
                    s.play_sound("batch_error");
                    s.set_notice(InfoSeverity::Error, format!("Batch error: {e}"));
                }
            }
        }
        let mut s = state.lock();
        s.batch_running = false;
        s.batch_cancel = None;
        s.notify_ui();
    });
}
