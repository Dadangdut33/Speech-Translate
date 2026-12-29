//! Shared controls for the two offline translation catalogs.
use super::*;
use crate::state::{AppState, InfoSeverity};

#[derive(Clone, Copy)]
pub(super) enum Catalog {
    Argos,
    Nmt,
}

impl Catalog {
    fn page(self, s: &mut AppState) -> &mut usize {
        match self {
            Self::Argos => &mut s.argos_page,
            Self::Nmt => &mut s.nmt_page,
        }
    }
    pub(super) fn filter(
        self,
        app: &SpeechTranslateApp,
        t: FluentTheme,
        only: bool,
        cx: &mut Context<SpeechTranslateApp>,
    ) -> Div {
        let (input, id) = match self {
            Self::Argos => (app.argos_search_input.clone(), "argos-installed"),
            Self::Nmt => (app.nmt_search_input.clone(), "nmt-installed"),
        };
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().flex_1().child(input))
            .child(
                fluent_btn(t, only)
                    .id(id)
                    .debug_selector(move || id.into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        *self.page(&mut s) = 0;
                        match self {
                            Self::Argos => s.argos_installed_only = !only,
                            Self::Nmt => s.nmt_installed_only = !only,
                        }
                        drop(s);
                        cx.notify();
                    }))
                    .child("Installed only"),
            )
    }
    pub(super) fn pagination(
        self,
        t: FluentTheme,
        page: usize,
        total: usize,
        cx: &mut Context<SpeechTranslateApp>,
    ) -> Div {
        let last = total.div_ceil(PAGE_SIZE).saturating_sub(1);
        let id = match self {
            Self::Argos => "argos",
            Self::Nmt => "nmt",
        };
        let go = |to: usize| {
            cx.listener(move |this, _, _, cx| {
                *self.page(&mut this.state.lock()) = to;
                cx.notify();
            })
        };
        fluent_pagination_bar(
            t,
            id,
            page,
            PAGE_SIZE,
            total,
            go(0),
            go(page.saturating_sub(1)),
            go((page + 1).min(last)),
            go(last),
        )
    }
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
