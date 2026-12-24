use super::theme::{FluentTheme, interface_font};
use gpui::*;

/// Precondition guard attached to interactive buttons so unavailable actions render disabled
/// with a clear explanatory tooltip telling the user why the action cannot run yet.
#[derive(Debug, Clone)]
pub struct ActionGuard {
    pub enabled: bool,
    pub tooltip: SharedString,
}

impl ActionGuard {
    pub fn ready(tooltip: impl Into<SharedString>) -> Self {
        Self {
            enabled: true,
            tooltip: tooltip.into(),
        }
    }

    pub fn disabled(reason: impl Into<SharedString>) -> Self {
        Self {
            enabled: false,
            tooltip: reason.into(),
        }
    }

    pub fn check(
        cond: bool,
        ready_tip: impl Into<SharedString>,
        disabled_reason: impl Into<SharedString>,
    ) -> Self {
        if cond {
            Self::ready(ready_tip)
        } else {
            Self::disabled(disabled_reason)
        }
    }
}

/// Crisp floating Fluent tooltip view rendered by GPUI's native `.tooltip(...)` hook.
pub struct FluentTooltip {
    theme: FluentTheme,
    text: SharedString,
    is_disabled_reason: bool,
}

impl FluentTooltip {
    pub fn new(
        theme: FluentTheme,
        text: impl Into<SharedString>,
        is_disabled_reason: bool,
    ) -> Self {
        Self {
            theme,
            text: text.into(),
            is_disabled_reason,
        }
    }
}

impl Render for FluentTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .font_family(interface_font(_cx))
            .px(px(10.0))
            .py(px(6.0))
            .max_w(px(300.0))
            .rounded(px(6.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(if self.is_disabled_reason {
                t.warning
            } else {
                t.border_control
            })
            .shadow_md()
            .text_size(px(11.0))
            .text_color(t.text_primary)
            .child(self.text.clone())
    }
}

pub fn with_fluent_tooltip<E: StatefulInteractiveElement>(
    el: E,
    t: FluentTheme,
    text: impl Into<SharedString>,
    is_disabled_reason: bool,
) -> E {
    let tip: SharedString = text.into();
    el.tooltip(move |_window, cx| {
        let tip = tip.clone();
        cx.new(move |_| FluentTooltip::new(t, tip, is_disabled_reason))
            .into()
    })
}
