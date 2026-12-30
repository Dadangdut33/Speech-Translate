use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::{AppState, InfoSeverity};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{ExportFormat, ExportOptions, Segment, Transcript, export_transcript_to_file};
use std::sync::Arc;

/// Single-instance modal detail window for inspecting a grouped History Session.
/// Allows searching utterances, copying single lines or full transcripts, exporting SRT/TXT/JSON,
/// loading into the Subtitle Editor, or deleting the session from SQLite.
pub struct HistorySessionWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
    session_id: String,
    search_input: Entity<FluentTextInput>,
    scroll_handle: ScrollHandle,
    confirm_delete: bool,
}

impl HistorySessionWindow {
    pub fn open(state: Arc<Mutex<AppState>>, session_id: String, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, session_id, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, session_id: String, cx: &mut App) {
        if let Some(prev) = state.lock().history_session_win.take() {
            let _ = prev.update(cx, |_, win, _| win.remove_window());
        }
        state.lock().history_modal_session_id = Some(session_id.clone());

        let bounds = Bounds::centered(None, size(px(860.0), px(640.0)), cx);
        let (opts, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    "History Session Details",
                    WindowBounds::Windowed(bounds),
                    Some(size(px(640.0), px(460.0))),
                    true,
                    true,
                ),
                s.config.custom_window_frame,
            )
        };
        let st = Arc::clone(&state);
        cx.open_window(opts, move |window, cx| {
            st.lock().history_session_win = Some(window.window_handle());
            let t = {
                let s = st.lock();
                resolve_app_theme(&s.config, window)
            };
            apply_app_window_backdrop(window, t);

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    let mut s = st_drop.lock();
                    s.history_session_win = None;
                    s.history_modal_session_id = None;
                })
                .detach();

                let search_input = cx
                    .new(|cx| FluentTextInput::new("", "Search inside this session...", false, cx));
                HistorySessionWindow {
                    state: st,
                    frameless,
                    last_theme_sync: None,
                    session_id,
                    search_input,
                    scroll_handle: ScrollHandle::new(),
                    confirm_delete: false,
                }
            })
        })
        .detach();
    }
}

fn fmt_session_time(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| iso.chars().take(19).collect())
}

fn fmt_short_time(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| iso.chars().skip(11).take(8).collect())
}

fn kind_meta(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "live_mic" => ("mic", "Live Microphone"),
        "live_both" => ("mic-speaker", "Mic + Speaker"),
        "live_speaker" => ("speaker", "System Audio"),
        "batch" => ("batch", "Batch Process"),
        _ => ("history", "Session"),
    }
}

impl Render for HistorySessionWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, sync_key, session_opt, entries) = {
            let s = self.state.lock();
            let t = resolve_app_theme(&s.config, window);
            let k = ThemeSyncKey::from_config(&s.config, t.is_dark);
            let grouped = s.grouped_history_sessions();
            let found = grouped
                .into_iter()
                .find(|(sess, _)| sess.id == self.session_id);
            match found {
                Some((sess, ents)) => (t, k, Some(sess), ents),
                None => (t, k, None, Vec::new()),
            }
        };

        apply_app_window_backdrop(window, t);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            self.search_input.update(cx, |inp, cx| inp.set_theme(t, cx));
        }

        let Some(sess) = session_opt else {
            let body = div()
                .id("hsw-missing")
                .size_full()
                .font_family(crate::fluent::interface_font(cx))
                .bg(secondary_body_bg(t, self.frameless, window))
                .p(px(24.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .text_color(t.text_primary)
                        .child("Session no longer exists."),
                )
                .child(
                    fluent_btn(t, false)
                        .id("hsw-close-missing")
                        .on_click(|_, win, _| win.remove_window())
                        .child("Close"),
                );
            return wrap_secondary_window(
                t,
                window,
                self.frameless,
                "history",
                "History Session Details",
                body,
            );
        };

        let q = self.search_input.read(cx).value().trim().to_lowercase();
        let filtered: Vec<_> = entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.query.to_lowercase().contains(&q)
                    || e.result.to_lowercase().contains(&q)
                    || e.speaker_label.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();

        let (k_icon, k_label) = kind_meta(&sess.kind);
        let lang_str = if sess.to_lang.is_empty() {
            format!("{} (ASR Only)", sess.from_lang)
        } else {
            format!("{} -> {}", sess.from_lang, sess.to_lang)
        };

        let orig_all: String = entries
            .iter()
            .map(|e| {
                if e.speaker_label.is_empty() {
                    e.query.clone()
                } else {
                    format!("[{}] {}", e.speaker_label, e.query)
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let tl_all: String = entries
            .iter()
            .filter(|e| !e.result.trim().is_empty())
            .map(|e| {
                if e.speaker_label.is_empty() {
                    e.result.clone()
                } else {
                    format!("[{}] {}", e.speaker_label, e.result)
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let bi_all: String = entries
            .iter()
            .map(|e| {
                let head = if e.speaker_label.is_empty() {
                    e.query.clone()
                } else {
                    format!("[{}] {}", e.speaker_label, e.query)
                };
                if e.result.trim().is_empty() {
                    head
                } else {
                    format!("{head}\n  -> {}", e.result)
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n");

        let mut list = div().flex().flex_col().gap(px(6.0)).pr(px(12.0));
        if filtered.is_empty() {
            list = list.child(
                div()
                    .p(px(18.0))
                    .text_xs()
                    .text_color(t.text_muted)
                    .child("No matching utterances in this session."),
            );
        } else {
            for (i, rec) in filtered.iter().enumerate() {
                let copy_txt = if rec.result.trim().is_empty() {
                    rec.query.clone()
                } else {
                    format!("{}\n{}", rec.query, rec.result)
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("hsw-row-{i}")))
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(t.bg_card)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(t.text_muted)
                                                .child(fmt_short_time(&rec.created_at)),
                                        )
                                        .when(!rec.speaker_label.is_empty(), |d| {
                                            d.child(badge(
                                                rgba(0x22d3ee1f),
                                                t.accent,
                                                rec.speaker_label.clone(),
                                            ))
                                        }),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id(SharedString::from(format!("hsw-cp-{i}")))
                                        .h(px(22.0))
                                        .px(px(7.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_txt.clone(),
                                            ));
                                            this.state.lock().set_notice(
                                                InfoSeverity::Success,
                                                "Copied utterance to clipboard.",
                                            );
                                        }))
                                        .child(fluent_icon("copy", 11.0, t.text_secondary))
                                        .child("Copy"),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_primary)
                                .line_height(px(17.0))
                                .child(rec.query.clone()),
                        )
                        .when(!rec.result.trim().is_empty(), |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(t.accent)
                                    .line_height(px(17.0))
                                    .child(rec.result.clone()),
                            )
                        }),
                );
            }
        }

        let sid_edit = sess.id.clone();
        let sid_del = sess.id.clone();
        let sess_title = sess.title.clone();
        let sess_title_confirm = sess.title.clone();
        let entry_count = entries.len();
        let confirm_delete = self.confirm_delete;
        let entries_exp = entries.clone();
        let sess_exp = sess.clone();
        let has_tl = !tl_all.trim().is_empty();

        let body = div()
            .id("hsw-root")
            .relative()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .text_color(t.text_primary)
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .on_mouse_move(|ev: &MouseMoveEvent, window, _| {
                handle_scrollbar_drag_move(ev, window);
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_scrollbar_drag();
            })
            // Header
            .child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .w(px(34.0))
                                            .h(px(34.0))
                                            .flex_shrink_0()
                                            .rounded(px(6.0))
                                            .bg(rgba(0x22d3ee1c))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(fluent_icon(k_icon, 16.0, t.accent)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(t.text_primary)
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .child(sess.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(t.text_muted)
                                                    .child(format!(
                                                        "{k_label}  ·  {}  ·  {} utterance(s)  ·  {lang_str}",
                                                        fmt_session_time(&sess.started_at),
                                                        entries.len(),
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when(sess.diarized, |d| {
                                        d.child(badge(rgba(0x22d3ee1f), t.accent, "Diarized"))
                                    })
                                    .child(badge(t.bg_control, t.text_secondary, sess.asr_engine.clone())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(format!(
                                        "Translator: {}",
                                        if sess.translator.is_empty() {
                                            "ASR Only"
                                        } else {
                                            sess.translator.as_str()
                                        }
                                    )),
                            )
                            .child(div().w(px(260.0)).child(self.search_input.clone())),
                    ),
            )
            // Scrollable Utterances
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .rounded(px(6.0))
                    .bg(t.bg_canvas)
                    .border_1()
                    .border_color(t.border_subtle)
                    .p(px(10.0))
                    .child(
                        div()
                            .id("hsw-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .child(list),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll_handle)),
            )
            // Action Footer
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                fluent_btn(t, false)
                                    .id("hsw-copy-orig")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(orig_all.clone()));
                                        this.state.lock().set_notice(InfoSeverity::Success, "Copied full original transcript.");
                                    }))
                                    .child(fluent_icon("copy", 12.0, t.text_primary))
                                    .child("Copy Original"),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "hsw-copy-tl",
                                    false,
                                    ActionGuard::check(
                                        has_tl,
                                        "Copy all translated lines from this session",
                                        "This session has no translations (ASR-only)",
                                    ),
                                    cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(tl_all.clone()));
                                        this.state.lock().set_notice(InfoSeverity::Success, "Copied full translation.");
                                    }),
                                )
                                .child("Copy Translated"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("hsw-copy-bi")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(bi_all.clone()));
                                        this.state.lock().set_notice(InfoSeverity::Success, "Copied bilingual session transcript.");
                                    }))
                                    .child("Copy Bilingual"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                combo_trigger_with_leading(
                                    t,
                                    Some(fluent_icon("export", 12.0, t.text_primary).into_any_element()),
                                    "Export...",
                                    false,
                                )
                                .id("hsw-export-all")
                                .w(px(114.0))
                                .h(px(30.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts: Vec<DropdownOption> = ExportFormat::all()
                                            .iter()
                                            .map(|f| {
                                                DropdownOption::simple(
                                                    f.extension(),
                                                    format!("Export as .{}", f.extension().to_uppercase()),
                                                    false,
                                                )
                                            })
                                            .collect();
                                        let sess_c = sess_exp.clone();
                                        let entries_c = entries_exp.clone();
                                        let title_c = sess_title.clone();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 185.0),
                                                width: 185.0,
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
                                                    let dir = st_core::export_run_dir(&s.paths.exports_dir, &title_c);
                                                    let stem = title_c.replace([' ', ':', '/', '\\', '|', '*', '?', '"', '<', '>'], "_");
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
                                ),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("hsw-open-ed")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.state.lock().load_history_session_into_editor(&sid_edit) {
                                            SubtitleEditorWindow::open(this.state.clone(), cx);
                                        }
                                    }))
                                    .child(fluent_icon("editor", 12.0, t.accent_text))
                                    .child("Open in Editor"),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("hsw-delete")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_delete = true;
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("trash", 12.0, t.danger))
                                    .child("Delete"),
                            ),
                    ),
            )
            .when(confirm_delete, |d| {
                let sid_ok = sid_del.clone();
                d.child(
                    div()
                        .id("hsw-confirm-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x00000090))
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .w(px(420.0))
                                .rounded(px(8.0))
                                .bg(t.bg_popup)
                                .border_1()
                                .border_color(t.border_control)
                                .shadow_lg()
                                .p(px(20.0))
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.text_primary)
                                        .child("Delete History Session?"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child(format!(
                                            "Permanently delete '{sess_title_confirm}' ({entry_count} utterance(s)) from local history? This cannot be undone."
                                        )),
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
                                                .id("hsw-confirm-cancel")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.confirm_delete = false;
                                                    cx.notify();
                                                }))
                                                .child("Cancel"),
                                        )
                                        .child(
                                            div()
                                                .id("hsw-confirm-ok")
                                                .h(px(30.0))
                                                .px(px(14.0))
                                                .rounded(px(5.0))
                                                .bg(t.danger)
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(0xffffff))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, win, _| {
                                                    let mut s = this.state.lock();
                                                    s.delete_history_session(&sid_ok);
                                                    s.set_notice(
                                                        InfoSeverity::Info,
                                                        "Deleted history session.",
                                                    );
                                                    s.notify_ui();
                                                    win.remove_window();
                                                }))
                                                .child("Delete"),
                                        ),
                                ),
                        ),
                )
            });
        wrap_secondary_window(
            t,
            window,
            self.frameless,
            "history",
            "History Session Details",
            body,
        )
    }
}
