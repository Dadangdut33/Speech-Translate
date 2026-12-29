//! Shared controls for the two offline translation catalogs.
use super::*;
use crate::state::InfoSeverity;

pub(super) fn nmt_filter(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    only: bool,
    languages: std::collections::BTreeMap<String, String>,
    language: String,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let label = languages
        .get(&language)
        .cloned()
        .unwrap_or_else(|| "All languages".to_owned());
    let picker = combo_trigger(t, label, false)
        .id("nmt-language")
        .w(px(160.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let mut options = vec![DropdownOption::simple(
                    "",
                    "All languages",
                    language.is_empty(),
                )];
                options.extend(languages.iter().map(|(code, name)| {
                    DropdownOption::simple(
                        code.clone(),
                        format!("{name} ({code})"),
                        code == &language,
                    )
                }));
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 240.),
                        width: 240.,
                        max_height: 320.,
                        searchable: true,
                        options,
                        on_select: Arc::new(move |code| {
                            let mut s = state.lock();
                            s.nmt_language = code;
                            s.nmt_page = 0;
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        );
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(div().flex_1().child(app.nmt_search_input.clone()))
        .child(picker)
        .child(
            fluent_btn(t, only)
                .id("nmt-installed")
                .debug_selector(|| "nmt-installed".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        s.nmt_page = 0;
                        s.nmt_installed_only = !only;
                    }
                    cx.notify();
                }))
                .child("Installed only"),
        )
}

pub(super) fn nmt_pagination(
    t: FluentTheme,
    page: usize,
    total: usize,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let last = total.div_ceil(PAGE_SIZE).saturating_sub(1);
    let go = |to: usize| {
        cx.listener(move |this, _, _, cx| {
            this.state.lock().nmt_page = to;
            cx.notify();
        })
    };
    fluent_pagination_bar(
        t,
        "nmt",
        page,
        PAGE_SIZE,
        total,
        go(0),
        go(page.saturating_sub(1)),
        go((page + 1).min(last)),
        go(last),
    )
}

pub(super) const PAGE_SIZE: usize = 8;

pub(super) fn page_index(page: usize, total: usize) -> usize {
    page.min(total.div_ceil(PAGE_SIZE).saturating_sub(1))
}

pub(super) fn row(t: FluentTheme, selected: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(10.))
        .py(px(6.))
        .text_xs()
        .text_color(t.text_primary)
        .border_b_1()
        .border_color(t.border_subtle)
        .bg(if selected { t.success_bg } else { t.bg_input })
}
pub(super) fn header(t: FluentTheme) -> Div {
    row(t, false)
        .bg(t.bg_control)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
}
pub(super) fn status(t: FluentTheme, ready: bool, yes: &str, no: &str) -> impl IntoElement + use<> {
    if ready {
        badge(t.success_bg, t.success, yes.to_owned())
    } else {
        badge(t.bg_control, t.text_secondary, no.to_owned())
    }
}
pub(super) fn open_folder(app: &SpeechTranslateApp, path: std::path::PathBuf, create: bool) {
    let state = app.state.clone();
    std::thread::spawn(move || {
        let result = if create {
            std::fs::create_dir_all(&path)
        } else {
            Ok(())
        }
        .and_then(|_| open::that(&path));
        if let Err(e) = result {
            let mut s = state.lock();
            s.set_notice(
                InfoSeverity::Error,
                format!("Could not open {}. {e}", path.display()),
            );
            s.notify_ui();
        }
    });
}
