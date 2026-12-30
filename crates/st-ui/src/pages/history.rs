use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::history_window::HistorySessionWindow;
use crate::state::{HistoryRecord, InfoSeverity};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{
    ExportFormat, ExportOptions, HistorySession, Segment, Transcript, export_transcript_to_file,
};
use std::sync::Arc;

fn fmt_ts_short(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%b %d · %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| iso.chars().take(16).collect())
}

fn fmt_time_only(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| iso.chars().skip(11).take(8).collect())
}

fn session_kind_meta(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "live_mic" => ("mic", "Live Mic"),
        "live_both" => ("mic-speaker", "Mic + Speaker"),
        "live_speaker" => ("speaker", "System Audio"),
        "batch" => ("batch", "Batch"),
        _ => ("history", "Session"),
    }
}

/// Session-grouped nested History page backed by SQLite (`history_sessions` + `history`).
/// Expand any session inline to peek at utterances, or open the full modal `HistorySessionWindow`
/// to search, copy, export SRT, or send the session to the Subtitle Editor.
pub fn render_history_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (grouped, expanded_ids, selected_sid, source_filter, hist_page, total_utterances) = {
        let s = app.state.lock();
        (
            s.grouped_history_sessions(),
            s.expanded_history_session_ids.clone(),
            s.selected_history_session_id.clone(),
            s.history_source_filter.clone(),
            s.history_page,
            s.history.len(),
        )
    };

    let q = app
        .history_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let filtered: Vec<(HistorySession, Vec<HistoryRecord>)> = grouped
        .into_iter()
        .filter(|(sess, entries)| {
            let src_ok = source_filter == "all" || sess.kind == source_filter;
            let q_ok = q.is_empty()
                || sess.title.to_lowercase().contains(&q)
                || sess.asr_engine.to_lowercase().contains(&q)
                || sess.translator.to_lowercase().contains(&q)
                || entries.iter().any(|e| {
                    e.query.to_lowercase().contains(&q)
                        || e.result.to_lowercase().contains(&q)
                        || e.speaker_label.to_lowercase().contains(&q)
                });
            src_ok && q_ok
        })
        .collect();

    let per_page = 12usize;
    let total = filtered.len();
    let total_pages = total.div_ceil(per_page).max(1);
    let safe_page = hist_page.min(total_pages - 1);
    let start = safe_page * per_page;
    let end = (start + per_page).min(total);

    let del_guard = ActionGuard::check(
        selected_sid.is_some(),
        "Delete the selected session and all its utterances from SQLite",
        "Click a session row first to select it",
    );
    let clear_guard = ActionGuard::check(
        total_utterances > 0 || total > 0,
        "Delete all saved sessions and utterances from SQLite",
        "History is already empty",
    );

    let filter_chip = |id: &'static str,
                       key: &'static str,
                       label: &'static str,
                       cx: &mut Context<SpeechTranslateApp>| {
        let active = source_filter == key;
        fluent_btn(t, active)
            .id(id)
            .h(px(26.0))
            .px(px(10.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut s = this.state.lock();
                s.history_source_filter = key.into();
                s.history_page = 0;
                cx.notify();
            }))
            .child(label)
    };

    let mut rows = div().flex().flex_col().gap(px(8.0)).pr(px(12.0));
    if filtered.is_empty() {
        rows = rows.child(
            div()
                .p(px(24.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .child(fluent_icon("history", 24.0, t.text_muted))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("No history sessions yet"),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Every live Mic/System Audio recording and Batch Process run is grouped here as a session. Expand a session inline or click Details to inspect, copy, export, or open in the Subtitle Editor."),
                ),
        );
    } else {
        for (sess, entries) in &filtered[start..end] {
            let sid = sess.id.clone();
            let sid_toggle = sid.clone();
            let sid_sel = sid.clone();
            let sid_modal = sid.clone();
            let is_exp = expanded_ids.contains(&sid);
            let is_sel = selected_sid.as_deref() == Some(sid.as_str());
            let (k_icon, k_label) = session_kind_meta(&sess.kind);
            let lang_pill = if sess.to_lang.is_empty() {
                format!("{} · ASR Only", sess.from_lang)
            } else {
                format!("{} -> {}", sess.from_lang, sess.to_lang)
            };
            let preview = entries
                .first()
                .map(|r| {
                    if !r.result.trim().is_empty() {
                        format!("{}  ->  {}", r.query, r.result)
                    } else {
                        r.query.clone()
                    }
                })
                .unwrap_or_else(|| "No utterances saved in this session.".into());

            let mut card = div()
                .rounded(px(8.0))
                .bg(if is_sel { rgba(0x22d3ee10) } else { t.bg_card })
                .border_1()
                .border_color(if is_sel { t.accent } else { t.border_subtle })
                .overflow_hidden()
                .flex()
                .flex_col();

            // Session header row
            card = card.child(
                div()
                    .id(SharedString::from(format!("hist-sess-{sid}")))
                    .px(px(12.0))
                    .py(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        this.state.lock().selected_history_session_id = Some(sid_sel.clone());
                        if ev.click_count() >= 2 {
                            HistorySessionWindow::open(
                                this.state.clone(),
                                sid_sel.clone(),
                                cx,
                            );
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id(SharedString::from(format!("hist-exp-{sid}")))
                            .w(px(24.0))
                            .h(px(24.0))
                            .flex_shrink_0()
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(move |s| s.bg(t.bg_control))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let mut s = this.state.lock();
                                if !s.expanded_history_session_ids.insert(sid_toggle.clone()) {
                                    s.expanded_history_session_ids.remove(&sid_toggle);
                                }
                                cx.notify();
                            }))
                            .child(fluent_icon(
                                if is_exp { "chevron-down" } else { "chevron-right" },
                                14.0,
                                t.text_secondary,
                            )),
                    )
                    .child(
                        div()
                            .w(px(32.0))
                            .h(px(32.0))
                            .flex_shrink_0()
                            .rounded(px(6.0))
                            .bg(rgba(0x22d3ee1a))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(fluent_icon(k_icon, 15.0, t.accent)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(sess.title.clone()),
                                    )
                                    .child(badge(t.bg_control, t.text_secondary, k_label))
                                    .child(badge(rgba(0x22d3ee18), t.accent, lang_pill))
                                    .when(sess.diarized, |d| {
                                        d.child(badge(t.success_bg, t.success, "Diarized"))
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(format!(
                                        "{}  ·  {} utterance(s)  ·  {}  ·  {}",
                                        fmt_ts_short(&sess.started_at),
                                        entries.len(),
                                        sess.asr_engine,
                                        if sess.translator.is_empty() { "ASR Only" } else { sess.translator.as_str() },
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(preview),
                            ),
                    )
                    .child({
                        let sess_exp = sess.clone();
                        let entries_exp = entries.clone();
                        combo_trigger_with_leading(
                            t,
                            Some(fluent_icon("export", 12.0, t.text_primary).into_any_element()),
                            "Export",
                            false,
                        )
                        .id(SharedString::from(format!("hist-exp-fmt-{sid}")))
                        .w(px(94.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let opts: Vec<DropdownOption> = ExportFormat::all()
                                    .iter()
                                    .map(|f| {
                                        DropdownOption::simple(
                                            f.extension(),
                                            format!("Export .{}", f.extension().to_uppercase()),
                                            false,
                                        )
                                    })
                                    .collect();
                                let sess_c = sess_exp.clone();
                                let entries_c = entries_exp.clone();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(win, ev.position, 175.0),
                                        width: 175.0,
                                        max_height: 290.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |ext| {
                                            let Some(fmt) = ExportFormat::all()
                                                .iter()
                                                .copied()
                                                .find(|f| f.extension() == ext)
                                            else {
                                                return;
                                            };
                                            let mut tr = Transcript::new(
                                                sess_c.title.clone(),
                                                sess_c.from_lang.to_lowercase(),
                                            );
                                            let mut cur = 0u64;
                                            for r in &entries_c {
                                                let dur = ((r.query.chars().count() as u64) * 75).clamp(1800, 6000);
                                                let mut seg = Segment::new(cur, cur + dur, r.query.clone());
                                                if !r.result.trim().is_empty() {
                                                    seg.translated_text = Some(r.result.clone());
                                                }
                                                if !r.speaker_label.is_empty() {
                                                    tr.ensure_speaker(&r.speaker_label);
                                                    seg.speaker_id = Some(r.speaker_label.clone());
                                                }
                                                tr.segments.push(seg);
                                                cur += dur + 250;
                                            }
                                            let mut s = st_cb.lock();
                                            let dir = st_core::export_run_dir(&s.paths.exports_dir, &sess_c.title);
                                            let stem = sess_c.title.replace([' ', ':', '/', '\\', '|', '*', '?', '"', '<', '>'], "_");
                                            let eopts = ExportOptions {
                                                use_translated: false,
                                                bilingual: !sess_c.to_lang.is_empty(),
                                                include_speaker_labels: sess_c.diarized,
                                                ..Default::default()
                                            };
                                            match export_transcript_to_file(&tr, &dir, &stem, fmt, &eopts) {
                                                Ok(p) => s.set_notice(InfoSeverity::Success, format!("Exported .{} -> {}", fmt.extension().to_uppercase(), p.display())),
                                                Err(e) => s.set_notice(InfoSeverity::Error, format!("Export failed: {e}")),
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        )
                    })
                    .child(
                        fluent_btn(t, false)
                            .id(SharedString::from(format!("hist-det-{sid}")))
                            .h(px(28.0))
                            .px(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                HistorySessionWindow::open(
                                    this.state.clone(),
                                    sid_modal.clone(),
                                    cx,
                                );
                            }))
                            .child(fluent_icon("info", 12.0, t.accent))
                            .child("Details"),
                    )
                    .child({
                        let sid_del = sid.clone();
                        let title_del = sess.title.clone();
                        let cnt_del = entries.len();
                        guarded_icon_btn(
                            t,
                            SharedString::from(format!("hist-del-row-{sid}")),
                            "trash",
                            false,
                            ActionGuard::ready("Delete this session"),
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let sid_ok = sid_del.clone();
                                this.state.lock().request_confirm(
                                    "Delete History Session?",
                                    format!("Permanently delete '{title_del}' ({cnt_del} utterance(s)) from local history?"),
                                    "Delete",
                                    true,
                                    move |s| {
                                        s.delete_history_session(&sid_ok);
                                        s.set_notice(InfoSeverity::Info, "Deleted history session.");
                                    },
                                );
                                cx.notify();
                            }),
                        )
                        .w(px(28.0))
                        .h(px(28.0))
                    }),
            );

            // Nested inline utterance preview when expanded
            if is_exp {
                let mut nested = div()
                    .px(px(16.0))
                    .py(px(8.0))
                    .bg(t.bg_input)
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(5.0));
                if entries.is_empty() {
                    nested = nested.child(
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child("No utterances recorded for this session."),
                    );
                } else {
                    for rec in entries.iter().take(12) {
                        nested = nested.child(
                            div()
                                .py(px(4.0))
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .items_start()
                                .gap(px(10.0))
                                .text_xs()
                                .child(
                                    div()
                                        .w(px(58.0))
                                        .flex_shrink_0()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(fmt_time_only(&rec.created_at)),
                                )
                                .when(!rec.speaker_label.is_empty(), |d| {
                                    d.child(div().flex_shrink_0().child(badge(
                                        rgba(0x22d3ee1f),
                                        t.accent,
                                        rec.speaker_label.clone(),
                                    )))
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_color(t.text_primary)
                                        .child(rec.query.clone()),
                                )
                                .when(!rec.result.trim().is_empty(), |d| {
                                    d.child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_color(t.accent)
                                            .child(rec.result.clone()),
                                    )
                                }),
                        );
                    }
                    if entries.len() > 12 {
                        let sid_more = sid.clone();
                        nested = nested.child(
                            div()
                                .pt(px(4.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(
                                    format!("Showing first 12 of {} utterances.", entries.len()),
                                ))
                                .child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!("hist-more-{sid}")))
                                        .h(px(24.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            HistorySessionWindow::open(
                                                this.state.clone(),
                                                sid_more.clone(),
                                                cx,
                                            );
                                        }))
                                        .child("View All in Details..."),
                                ),
                        );
                    }
                }
                card = card.child(nested);
            }

            rows = rows.child(card);
        }
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        // Header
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
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.text_primary)
                                        .child("History"),
                                )
                                .child(badge(
                                    t.bg_control,
                                    t.text_secondary,
                                    format!("{total} session(s) · {total_utterances} utterance(s)"),
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Grouped log of past live capture and batch runs. Expand any session inline or open Details to search, copy, export SRT, or edit in the Subtitle Editor."),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            guarded_btn(
                                t,
                                "hist-del-sel",
                                false,
                                del_guard,
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let Some(sid) = s.selected_history_session_id.clone() else {
                                        return;
                                    };
                                    s.request_confirm(
                                        "Delete Selected Session?",
                                        "Permanently delete the currently selected history session and all its utterances from SQLite?",
                                        "Delete",
                                        true,
                                        move |s| {
                                            s.delete_history_session(&sid);
                                            s.set_notice(InfoSeverity::Info, "Deleted selected history session.");
                                        },
                                    );
                                    cx.notify();
                                }),
                            )
                            .child("Delete Session"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hist-clear",
                                false,
                                clear_guard,
                                cx.listener(|this, _, _, cx| {
                                    this.state.lock().request_confirm(
                                        "Clear All History?",
                                        "Permanently delete ALL saved live capture and batch history sessions? This cannot be undone.",
                                        "Clear All",
                                        true,
                                        |s| {
                                            s.clear_all_history();
                                            s.set_notice(InfoSeverity::Info, "Cleared all history sessions.");
                                        },
                                    );
                                    cx.notify();
                                }),
                            )
                            .child("Clear All"),
                        ),
                ),
        )
        // Search + Source filter chips
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(div().flex_1().min_w(px(220.0)).child(app.history_search_input.clone()))
                .child(filter_chip("hf-all", "all", "All", cx))
                .child(filter_chip("hf-mic", "live_mic", "Live Mic", cx))
                .child(filter_chip("hf-both", "live_both", "Both", cx))
                .child(filter_chip("hf-spk", "live_speaker", "System Audio", cx))
                .child(filter_chip("hf-batch", "batch", "Batch", cx)),
        )
        // Scrollable nested session list + pagination
        .child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(
                            div()
                                .id("hist-scroll")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&app.history_scroll_handle)
                                .child(rows),
                        )
                        .child(fluent_v_scrollbar(t, &app.history_scroll_handle)),
                )
                .child(fluent_pagination_bar(
                    t,
                    "hist",
                    safe_page,
                    per_page,
                    total,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().history_page = 0;
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.history_page = s.history_page.saturating_sub(1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.history_page = (s.history_page + 1).min(total_pages - 1);
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().history_page = total_pages - 1;
                        cx.notify();
                    }),
                )),
        )
}
