mod cards;
mod hub;
mod hub_card;
mod import_queue;
mod queue;
mod reprocess_window;
mod terminal;
pub(crate) use reprocess_window::ReprocessMediaWindow;
pub(crate) use terminal::{BatchLog, BatchTerminal};
mod review;
#[cfg(test)]
mod tests;
mod thumbnails;

pub(crate) use hub_card::{
    ProjectHoverCard, language_pill, project_facts, status_pill, styled_tag_chip,
};
pub(crate) use import_queue::{ImportQueue, cancel_review, enqueue_linked};
pub(crate) use review::{Review, review_modal};
pub(crate) use thumbnails::{Thumbnails, media_preview};

use hub::{open_project, reexport, render_library_hub};
use hub_card::run_summary;
use queue::{language_picker, pick_output, profile_picker, render_batch_queue_tab};
use review::{
    copy_media, file_title, import_file, import_project_dialog, make_review, queue_linked,
};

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
pub(super) fn restore_drag_hover(
    drag: &DragMoveEvent<ExternalPaths>,
    window: &mut Window,
    cx: &mut App,
) {
    if window.last_input_was_keyboard() {
        let movement = drag.event.clone();
        window.defer(cx, move |win, cx| {
            if cx.has_active_drag() && win.last_input_was_keyboard() {
                win.dispatch_event(movement.to_platform_input(), cx);
            }
        });
    }
}

pub(super) fn fmt_duration_mmss(ms: u64) -> String {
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

/// Constructs a FluentSpinBox configured for per-job `max_speakers` (`1..=64`).
pub(super) fn new_diar_max_spin(
    cfg: &st_core::DiarizationConfig,
    t: FluentTheme,
    cx: &mut App,
) -> Entity<FluentSpinBox> {
    cx.new(|cx| {
        FluentSpinBox::new(
            cfg.max_speakers as f64,
            st_core::DiarizationConfig::MIN_MAX_SPEAKERS as f64,
            st_core::DiarizationConfig::MAX_MAX_SPEAKERS as f64,
            1.0,
            t,
            cx,
        )
        .with_decimals(0)
        .with_width(106.0)
    })
}

/// Constructs a FluentSpinBox configured for per-job speaker similarity threshold (`0.10..=0.99`).
pub(super) fn new_diar_sens_spin(
    cfg: &st_core::DiarizationConfig,
    t: FluentTheme,
    cx: &mut App,
) -> Entity<FluentSpinBox> {
    cx.new(|cx| {
        FluentSpinBox::new(
            cfg.similarity_threshold as f64,
            st_core::DiarizationConfig::MIN_SENSITIVITY as f64,
            st_core::DiarizationConfig::MAX_SENSITIVITY as f64,
            0.01,
            t,
            cx,
        )
        .with_decimals(2)
        .with_width(110.0)
    })
}

/// Shared inline speaker diarization controls (method toggle, max speakers, sensitivity,
/// and export speaker labels) for Batch Import and Reprocess Media modals.
#[allow(clippy::too_many_arguments)]
pub(super) fn diarization_controls<FM, FL>(
    t: FluentTheme,
    prefix: &'static str,
    cfg: &st_core::DiarizationConfig,
    max_spin: Entity<FluentSpinBox>,
    sens_spin: Entity<FluentSpinBox>,
    on_pick_method: FM,
    on_toggle_export_labels: FL,
) -> Div
where
    FM: Fn(st_core::DiarizationMethod, &mut Window, &mut App) + Clone + 'static,
    FL: Fn(&mut Window, &mut App) + 'static,
{
    let selected = cfg.method;
    let include_labels = cfg.include_labels_in_export;
    div()
        .debug_selector(move || format!("{prefix}-diar-method-toggle"))
        .pt(px(8.0))
        .border_t_1()
        .border_color(t.border_subtle)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(div().text_color(t.text_secondary).child("Speaker method"))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .p(px(2.0))
                                .rounded(px(6.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(t.border_subtle)
                                .children(st_core::DiarizationMethod::ALL.into_iter().map(
                                    |method| {
                                        let active = selected == method;
                                        let pick = on_pick_method.clone();
                                        with_fluent_tooltip(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "{prefix}-diar-{}",
                                                    method.short_label().to_lowercase()
                                                )))
                                                .px(px(9.0))
                                                .py(px(3.5))
                                                .rounded(px(4.5))
                                                .cursor_pointer()
                                                .text_size(px(11.0))
                                                .font_weight(if active {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .bg(if active {
                                                    t.accent.opacity(0.16)
                                                } else {
                                                    rgba(0x00000000)
                                                })
                                                .border_1()
                                                .border_color(if active {
                                                    t.accent.opacity(0.55)
                                                } else {
                                                    rgba(0x00000000)
                                                })
                                                .text_color(if active {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                })
                                                .hover(move |s| {
                                                    if active {
                                                        s
                                                    } else {
                                                        s.bg(t.bg_control_hover)
                                                            .text_color(t.text_primary)
                                                    }
                                                })
                                                .on_click(move |_, w, cx| pick(method, w, cx))
                                                .child(method.label()),
                                            t,
                                            method.description(),
                                            false,
                                        )
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(selected.description()),
                ),
        )
        .child(
            div()
                .debug_selector(move || format!("{prefix}-diar-params"))
                .flex()
                .items_center()
                .gap(px(14.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(div().text_color(t.text_secondary).child("Max speakers"))
                                .child(div().text_size(px(10.0)).text_color(t.text_muted).child(
                                    format!(
                                        "{}–{}",
                                        st_core::DiarizationConfig::MIN_MAX_SPEAKERS,
                                        st_core::DiarizationConfig::MAX_MAX_SPEAKERS
                                    ),
                                )),
                        )
                        .child(
                            div()
                                .debug_selector(move || format!("{prefix}-diar-max-spin"))
                                .child(max_spin),
                        ),
                )
                .child(
                    with_fluent_tooltip(
                        div()
                            .id(SharedString::from(format!("{prefix}-diar-sens-wrap")))
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_color(t.text_secondary).child("Sensitivity"))
                                    .child(
                                        div().text_size(px(10.0)).text_color(t.text_muted).child(
                                            format!(
                                                "{:.2}–{:.2}",
                                                st_core::DiarizationConfig::MIN_SENSITIVITY,
                                                st_core::DiarizationConfig::MAX_SENSITIVITY
                                            ),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .debug_selector(move || format!("{prefix}-diar-sens-spin"))
                                    .child(sens_spin),
                            ),
                        t,
                        "Voice match threshold. Higher separates more speakers; lower merges similar voices.",
                        false,
                    ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("{prefix}-diar-export-labels")))
                        .cursor_pointer()
                        .on_click(move |_, w, cx| on_toggle_export_labels(w, cx))
                        .child(fluent_checkbox(
                            t,
                            include_labels,
                            "Speaker labels in exports",
                        )),
                ),
        )
}
