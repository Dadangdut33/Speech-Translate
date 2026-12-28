use super::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::ModelLanguagesModal;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::LanguageEntry;

/// Open the searchable languages list modal for a multi-language model or translator row.
pub(crate) fn open_model_languages_modal(
    app: &mut SpeechTranslateApp,
    title: String,
    subtitle: String,
    languages: Vec<LanguageEntry>,
    cx: &mut Context<SpeechTranslateApp>,
) {
    app.model_langs_modal_search_input
        .update(cx, |inp, cx| inp.set_value("", cx));
    app.model_langs_modal_scroll = ScrollHandle::new();
    app.state.lock().model_langs_modal = Some(ModelLanguagesModal {
        title,
        subtitle,
        languages,
    });
    cx.notify();
}

pub(super) fn render_model_languages_modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    modal: ModelLanguagesModal,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let query = app
        .model_langs_modal_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let total_concrete = modal.languages.iter().filter(|l| l.code != "auto").count();
    let filtered: Vec<&LanguageEntry> = modal
        .languages
        .iter()
        .filter(|l| {
            query.is_empty()
                || l.code.to_lowercase().contains(&query)
                || l.name.to_lowercase().contains(&query)
        })
        .collect();
    let shown = filtered.len();
    let total = modal.languages.len();

    let mut rows = div().flex().flex_col();
    for entry in filtered {
        let is_auto = entry.code == "auto";
        rows = rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .child(
                    div()
                        .w(px(68.0))
                        .flex_shrink_0()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.accent)
                        .child(entry.code.to_uppercase()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_color(t.text_primary)
                        .child(entry.name.clone()),
                )
                .child(
                    div()
                        .w(px(76.0))
                        .flex_shrink_0()
                        .text_color(t.text_muted)
                        .child(if is_auto { "Automatic" } else { "Language" }),
                ),
        );
    }

    div()
        .id("model-langs-modal-backdrop")
        .occlude()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000088))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.state.lock().model_langs_modal = None;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("model-langs-modal")
                .debug_selector(|| "model-langs-modal".into())
                .w(px(520.0))
                .max_w(px(560.0))
                .h(px(480.0))
                .max_h(px(540.0))
                .p(px(18.0))
                .rounded(px(10.0))
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(10.0))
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
                                        .child(fluent_icon("globe", 15.0, t.accent))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.text_primary)
                                                .child(modal.title),
                                        )
                                        .child(badge(
                                            t.bg_control,
                                            t.accent,
                                            format!("{total_concrete} languages"),
                                        )),
                                )
                                .when(!modal.subtitle.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_muted)
                                            .child(modal.subtitle),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("model-langs-modal-close-x")
                                .w(px(26.0))
                                .h(px(26.0))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(t.bg_control_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().model_langs_modal = None;
                                    cx.notify();
                                }))
                                .child(fluent_icon("clear", 13.0, t.text_secondary)),
                        ),
                )
                .child(app.model_langs_modal_search_input.clone())
                .child(
                    div()
                        .flex_1()
                        .min_h(px(0.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .bg(t.bg_control)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(div().w(px(68.0)).flex_shrink_0().child("Code"))
                                .child(div().flex_1().child("Language"))
                                .child(div().w(px(76.0)).flex_shrink_0().child("Type")),
                        )
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h(px(0.0))
                                .child(
                                    div()
                                        .id("model-langs-modal-scroll")
                                        .size_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&app.model_langs_modal_scroll)
                                        .when(shown == 0, |d| {
                                            d.child(
                                                div()
                                                    .p_4()
                                                    .text_xs()
                                                    .text_color(t.text_muted)
                                                    .child("No languages match your search."),
                                            )
                                        })
                                        .when(shown > 0, |d| d.child(rows)),
                                )
                                .child(fluent_v_scrollbar(t, &app.model_langs_modal_scroll)),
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
                                .text_color(t.text_muted)
                                .child(format!("Showing {shown} of {total} entries")),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("model-langs-modal-close")
                                .debug_selector(|| "model-langs-modal-close".into())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().model_langs_modal = None;
                                    cx.notify();
                                }))
                                .child("Close"),
                        ),
                ),
        )
}
