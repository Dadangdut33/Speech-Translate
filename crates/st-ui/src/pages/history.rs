use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;

/// SQLite-backed History table with row selection, guarded Delete Selected / Clear All, and tooltips.
pub fn render_history_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (records, selected_id, hist_page) = {
        let s = app.state.lock();
        (s.history.clone(), s.selected_history_id, s.history_page)
    };

    let per_page = 20usize;
    let total = records.len();
    let total_pages = total.div_ceil(per_page).max(1);
    let safe_page = hist_page.min(total_pages - 1);
    let start = safe_page * per_page;
    let end = (start + per_page).min(total);

    let del_guard = ActionGuard::check(
        selected_id.is_some(),
        "Delete the selected history entry",
        "Click a history row first to select it for deletion",
    );
    let clear_guard = ActionGuard::check(
        !records.is_empty(),
        "Delete all saved history records from SQLite",
        "History is already empty",
    );

    let mut rows = div().flex().flex_col();
    if records.is_empty() {
        rows = rows.child(
            div()
                .p(px(18.0))
                .text_xs()
                .text_color(t.text_muted)
                .child("No transcription or translation history yet. Completed utterances are automatically saved to SQLite."),
        );
    } else {
        for rec in &records[start..end] {
            let rid = rec.id;
            let is_sel = selected_id == Some(rid);
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("hist-row-{rid}")))
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .text_xs()
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(rgba(0x22d3ee1a)))
                    .hover(move |s| s.bg(rgba(0xffffff08)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.lock().selected_history_id = Some(rid);
                        cx.notify();
                    }))
                    .child(div().w(px(38.0)).text_color(t.text_muted).child(rid.to_string()))
                    .child(div().w(px(46.0)).text_color(t.text_secondary).child(rec.from_lang.clone()))
                    .child(div().w(px(46.0)).text_color(t.text_secondary).child(rec.to_lang.clone()))
                    .child(div().w(px(160.0)).text_color(t.text_secondary).child(rec.translator.clone()))
                    .child(div().flex_1().text_color(t.text_primary).child(rec.query.clone()))
                    .child(div().flex_1().text_color(t.accent).child(rec.result.clone())),
            );
        }
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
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
                        .flex_1()
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("History"))
                        .child(badge(t.bg_control, t.text_secondary, format!("{} record(s) · SQLite", records.len()))),
                )
                .child(
                    div()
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
                                    if let Some(id) = s.selected_history_id {
                                        s.delete_history_entry(id);
                                    }
                                    cx.notify();
                                }),
                            )
                            .child("Delete Selected"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hist-clear",
                                false,
                                clear_guard,
                                cx.listener(|this, _, _, cx| {
                                    this.state.lock().clear_all_history();
                                    cx.notify();
                                }),
                            )
                            .child("Clear All"),
                        ),
                ),
        )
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
                        .flex()
                        .gap(px(10.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child(div().w(px(38.0)).child("ID"))
                        .child(div().w(px(46.0)).child("From"))
                        .child(div().w(px(46.0)).child("To"))
                        .child(div().w(px(160.0)).child("Translator"))
                        .child(div().flex_1().child("Transcribed"))
                        .child(div().flex_1().child("Translated")),
                )
                .child(
                    div()
                        .id("hist-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .child(rows),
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
