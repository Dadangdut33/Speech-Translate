use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::*;

/// Dense Fluent History Table matching Screen Translate v3.8.0 (Image #6).
pub fn render_history_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let records = app.state.lock().history.clone();

    let mut rows = div().flex().flex_col();
    if records.is_empty() {
        rows = rows.child(
            div()
                .p(px(18.0))
                .text_xs()
                .text_color(t.text_muted)
                .child("No transcription/translation history yet. Completed live utterances appear here."),
        );
    } else {
        for rec in records.iter().rev() {
            rows = rows.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .text_xs()
                    .child(div().w(px(36.0)).text_color(t.text_muted).child(rec.id.to_string()))
                    .child(div().w(px(46.0)).text_color(t.text_secondary).child(rec.from_lang.clone()))
                    .child(div().w(px(46.0)).text_color(t.text_secondary).child(rec.to_lang.clone()))
                    .child(div().w(px(150.0)).text_color(t.text_secondary).child(rec.translator.clone()))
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
                        .child(div().text_xs().text_color(t.text_secondary).child("History:"))
                        .child(div().text_xs().text_color(t.text_muted).child(format!("{} record(s)", records.len()))),
                )
                .child(
                    fluent_btn(t, false)
                        .id("hist-clear")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().history.clear();
                            cx.notify();
                        }))
                        .child("Clear All"),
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
                        .child(div().w(px(36.0)).child("ID"))
                        .child(div().w(px(46.0)).child("From"))
                        .child(div().w(px(46.0)).child("To"))
                        .child(div().w(px(150.0)).child("Engine"))
                        .child(div().flex_1().child("Transcribed"))
                        .child(div().flex_1().child("Translated")),
                )
                .child(
                    div()
                        .id("hist-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .child(rows),
                ),
        )
}
