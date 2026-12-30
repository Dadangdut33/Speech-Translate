//! The Log page and the status-bar popup share buffers and controls. Each view
//! keeps its own tab and scroll position, even when both are visible.
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::AppState;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;

mod automatic;
mod progress;
pub(super) mod terminal;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    App,
    Setup,
}

#[derive(Default)]
struct View {
    tab: Tab,
    app_scroll: ScrollHandle,
    setup_scroll: ScrollHandle,
    progress_scroll: ScrollHandle,
    // Length stops changing once the bounded log buffer fills.
    last_revision: Option<u64>,
}

pub(crate) struct LogConsole {
    motion: crate::anim::Tween,
    pub(crate) open: bool,
    automatic: automatic::Automatic,
    popup: View,
    page: View,
}

impl LogConsole {
    // A separate tween lets a reopen reverse an exit in progress, even if a
    // different popup has triggered the shell's shared entrance animation.
    pub(crate) fn animate(&mut self, cfg: &st_core::AnimationConfig) -> bool {
        let target = if self.open { 1. } else { 0. };
        let ms = if cfg.popup_motion {
            cfg.duration_ms(if self.open { 135. } else { 160. })
        } else {
            0.
        };
        if self.motion.target() != target || (ms == 0. && self.motion.is_running()) {
            self.motion.animate_to(target, ms);
        }
        self.motion.is_running()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Page,
    Popup,
}

impl Surface {
    fn view(self, console: &mut LogConsole) -> &mut View {
        match self {
            Self::Page => &mut console.page,
            Self::Popup => &mut console.popup,
        }
    }

    fn prefix(self) -> &'static str {
        if self == Self::Popup {
            "console"
        } else {
            "log-page"
        }
    }
    fn id(self, name: &str) -> SharedString {
        let prefix = self.prefix();
        format!("{prefix}-{name}").into()
    }
}

pub(crate) fn status_toggle(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let open = app.console.open;
    let installing = app.state.lock().setup_in_progress();
    let color = if open || installing {
        t.accent
    } else {
        t.text_secondary
    };
    div()
        .id("status-logs-toggle")
        .debug_selector(|| "status-logs-toggle".into())
        .flex_shrink_0()
        .h(px(21.))
        .px(px(7.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .gap(px(5.))
        .cursor_pointer()
        .when(open, |d| d.bg(t.bg_control))
        .hover(move |s| s.bg(t.bg_control_hover))
        .text_color(color)
        .child(fluent_icon("terminal", 13., color))
        .child("Logs")
        .when(installing, |d| {
            d.child(div().size(px(6.)).rounded_full().bg(t.accent))
        })
        .child(fluent_icon(
            if open { "chevron-down" } else { "chevron-up" },
            12.,
            color,
        ))
        .on_click(cx.listener(|this, _, window, cx| {
            if this.console.open {
                this.console.dismiss();
            } else {
                this.console.open = true;
                let installing = {
                    let mut s = this.state.lock();
                    s.open_dropdown = None;
                    s.setup_in_progress()
                };
                if installing {
                    this.console.popup.tab = Tab::Setup;
                }
                this.console.popup.last_revision = None;
                window.focus(&this.recorder_focus, cx);
            }
            cx.notify();
        }))
}

pub(crate) fn render_popup(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    window: &Window,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let size = window.viewport_size();
    let width = (f32::from(size.width) - 24.).clamp(0., 920.);
    let height = (f32::from(size.height) * 0.46).clamp(210., 460.);
    let progress = app.console.motion.value();
    let open = app.console.open;
    let bottom = if app.frameless_window { 26. } else { 24. };
    div()
        .id("console-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom(px(bottom))
        .overflow_hidden()
        .when(open && !app.console.automatic.opened, |d| {
            d.occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.console.dismiss();
                    cx.notify();
                }),
            )
        })
        .child(
            div()
                .id("log-console")
                .occlude()
                .debug_selector(|| "log-console".into())
                .absolute()
                .right(px(12.))
                .bottom(px(6. - 18. * (1. - progress)))
                .w(px(width))
                .h(px(height))
                .max_h(relative(0.95))
                .opacity(progress)
                .rounded(px(9.))
                .shadow_lg()
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(viewer(app, t, Surface::Popup, cx))
                .when(!open, |d| d.child(div().absolute().inset_0().occlude())),
        )
}

pub fn render_log_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    viewer(app, t, Surface::Page, cx)
}

pub(super) struct Line {
    pub(super) timestamp: String,
    pub(super) label: String,
    pub(super) color: Rgba,
    pub(super) message: String,
    pub(super) copy: String,
}

impl Tab {
    fn lines(self, state: &AppState, t: FluentTheme) -> Vec<Line> {
        match self {
            Self::App => state
                .logs
                .iter()
                .filter(|entry| match state.log_level_filter.as_str() {
                    "INFO" => entry.level != "DEBUG",
                    "WARN" => matches!(entry.level.as_str(), "WARN" | "ERROR"),
                    "ERROR" => entry.level == "ERROR",
                    _ => true,
                })
                .map(|entry| {
                    let label = format!("[{}] {}", entry.level, entry.target);
                    Line {
                        timestamp: entry.timestamp.clone(),
                        color: match entry.level.as_str() {
                            "WARN" => t.warning,
                            "ERROR" => t.danger,
                            "INFO" => t.accent,
                            _ => t.text_secondary,
                        },
                        copy: format!("{} {label}: {}", entry.timestamp, entry.message),
                        label,
                        message: entry.message.clone(),
                    }
                })
                .collect(),
            Self::Setup => state
                .runtime_logs
                .iter()
                .map(|line| {
                    let (stamp, body) = split_log_timestamp(line);
                    Line {
                        timestamp: stamp
                            .unwrap_or_default()
                            .trim_matches(['[', ']'])
                            .to_owned(),
                        label: String::new(),
                        color: log_body_color(t, body),
                        message: body.to_owned(),
                        copy: line.clone(),
                    }
                })
                .collect(),
        }
    }
}

fn viewer(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    surface: Surface,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let view = surface.view(&mut app.console);
    let tab = view.tab;
    let terminal = terminal::palette(t);
    let (lines, level, wrap, auto, revision, counts, jobs) = {
        let s = app.state.lock();
        let (auto, revision) = match tab {
            Tab::App => (s.log_auto_scroll, s.app_log_revision),
            Tab::Setup => (s.runtime_log_autoscroll, s.setup_log_revision),
        };
        (
            tab.lines(&s, terminal),
            s.log_level_filter.clone(),
            s.log_wrap_text,
            auto,
            revision,
            [s.logs.len(), s.runtime_logs.len()],
            if tab == Tab::Setup {
                progress::snapshot(&s)
            } else {
                Vec::new()
            },
        )
    };
    let scroll = match tab {
        Tab::App => &view.app_scroll,
        Tab::Setup => &view.setup_scroll,
    };
    if auto && view.last_revision != Some(revision) {
        scroll.scroll_to_bottom();
    }
    view.last_revision = Some(revision);

    let mut tabs = div().flex().w(px(238.)).max_w(relative(0.6)).gap(px(3.));
    for (kind, title, id, count) in [
        (Tab::App, "App log", "app", counts[0]),
        (Tab::Setup, "Setup log", "setup", counts[1]),
    ] {
        tabs = tabs.child(
            pivot_tab(t, format!("{title} ({count})"), tab == kind)
                .id(surface.id(id))
                .debug_selector(move || surface.id(id).to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let view = surface.view(&mut this.console);
                    if view.tab != kind {
                        view.tab = kind;
                        view.last_revision = None;
                        if surface == Surface::Popup {
                            this.console.keep_open();
                        }
                        let motion = this.state.lock().config.animations.clone();
                        this.animator.trigger_tab_switch(&motion);
                        cx.notify();
                    }
                })),
        );
    }
    let empty = lines.is_empty();
    let count = if tab == Tab::App {
        counts[0]
    } else {
        counts[1]
    };
    let header = div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .pt(px(7.))
        .px(px(10.))
        .border_b_1()
        .border_color(t.border_subtle)
        .child(tabs)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .pb(px(5.))
                .child(
                    guarded_icon_btn(
                        t,
                        surface.id("copy"),
                        "copy",
                        false,
                        ActionGuard::check(!empty, "Copy visible lines", "No lines to copy"),
                        cx.listener(move |this, _, _, cx| {
                            let text = tab
                                .lines(&this.state.lock(), t)
                                .into_iter()
                                .map(|line| line.copy)
                                .collect::<Vec<_>>()
                                .join("\n");
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }),
                    )
                    .debug_selector(move || surface.id("copy").to_string())
                    .size(px(28.)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        surface.id("clear"),
                        "trash",
                        false,
                        ActionGuard::check(count > 0, "Clear this log", "This log is empty"),
                        cx.listener(move |this, _, _, cx| {
                            {
                                let mut s = this.state.lock();
                                match tab {
                                    Tab::App => s.logs.clear(),
                                    Tab::Setup => s.runtime_logs.clear(),
                                }
                            }
                            cx.notify();
                        }),
                    )
                    .debug_selector(move || surface.id("clear").to_string())
                    .size(px(28.)),
                )
                .when(surface == Surface::Popup, |d| {
                    d.child(
                        toolbar_icon_btn(t, "chevron-down", false)
                            .id("console-collapse")
                            .debug_selector(|| "console-collapse".into())
                            .size(px(28.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.console.dismiss();
                                cx.notify();
                            })),
                    )
                }),
        );
    let footer = div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(14.))
        .flex_wrap()
        .px(px(12.))
        .py(px(7.))
        .border_t_1()
        .border_color(t.border_subtle)
        .when(tab == Tab::App, |d| {
            d.child(level_picker(surface, t, level, cx))
        })
        .child(
            div()
                .id(surface.id("auto"))
                .debug_selector(move || surface.id("auto").to_string())
                .cursor_pointer()
                .child(fluent_checkbox(t, auto, "Auto-scroll"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        match tab {
                            Tab::App => s.log_auto_scroll = !s.log_auto_scroll,
                            Tab::Setup => s.runtime_log_autoscroll = !s.runtime_log_autoscroll,
                        }
                    }
                    if surface == Surface::Popup && auto {
                        this.console.keep_open();
                    }
                    surface.view(&mut this.console).last_revision = None;
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(surface.id("wrap"))
                .debug_selector(move || surface.id("wrap").to_string())
                .cursor_pointer()
                .child(fluent_checkbox(t, wrap, "Wrap text"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        s.log_wrap_text = !s.log_wrap_text;
                    }
                    scroll_reset(this, Surface::Page);
                    scroll_reset(this, Surface::Popup);
                    cx.notify();
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_right()
                .text_xs()
                .text_color(t.text_muted)
                .child("Click a line to copy"),
        );
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(t.bg_card)
        .rounded(px(8.))
        .overflow_hidden()
        .child(header)
        .when(!jobs.is_empty(), |d| {
            d.child(progress::render(t, surface, &view.progress_scroll, jobs))
        })
        .child(terminal::render(
            terminal,
            surface.prefix(),
            scroll,
            wrap,
            lines,
            tab == Tab::Setup,
            match tab {
                Tab::Setup => "No model or runtime setup activity yet.",
                Tab::App if count > 0 => "No entries match this level.",
                Tab::App => "No app activity yet.",
            },
        ))
        .child(footer)
}

fn scroll_reset(app: &mut SpeechTranslateApp, surface: Surface) {
    let view = surface.view(&mut app.console);
    view.last_revision = None;
    for handle in [&view.app_scroll, &view.setup_scroll] {
        handle.set_offset(point(px(0.), handle.offset().y));
    }
}

fn level_picker(
    surface: Surface,
    t: FluentTheme,
    level: String,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    combo_trigger(
        t,
        if level == "DEBUG" {
            "All levels".to_owned()
        } else {
            level.clone()
        },
        false,
    )
    .id(surface.id("level"))
    .debug_selector(move || surface.id("level").to_string())
    .w(px(118.))
    .h(px(26.))
    .on_mouse_down(
        MouseButton::Left,
        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            let state = this.state.clone();
            let options = [
                ("DEBUG", "All levels"),
                ("INFO", "Info and above"),
                ("WARN", "Warnings and errors"),
                ("ERROR", "Errors only"),
            ]
            .into_iter()
            .map(|(key, name)| DropdownOption::simple(key, name, key == level))
            .collect();
            DropdownPopupWindow::open(
                state.clone(),
                DropdownRequest {
                    screen_origin: popup_anchor_below_click(window, ev.position, 180.),
                    width: 180.,
                    max_height: 210.,
                    searchable: false,
                    options,
                    on_select: Arc::new(move |value| {
                        let mut s = state.lock();
                        s.log_level_filter = value;
                        s.notify_ui();
                    }),
                },
                cx,
            );
        }),
    )
}

/// Splits a console entry like `"[13:25:38] ERROR: ..."` into `(timestamp, body)`.
fn split_log_timestamp(line: &str) -> (Option<&str>, &str) {
    if line.starts_with('[') {
        if let Some(end) = line.find("] ") {
            return (Some(&line[..=end]), &line[end + 2..]);
        }
    }
    (None, line)
}

fn log_body_color(t: FluentTheme, body: &str) -> Rgba {
    let low = body.to_lowercase();
    if low.starts_with("error") || low.contains("failed") {
        t.danger
    } else if low.starts_with("installed")
        || low.starts_with("downloaded")
        || low.starts_with("imported")
        || low.contains("verified ready")
    {
        t.success
    } else if low.starts_with("selected")
        || low.starts_with("downloading")
        || low.starts_with("starting install")
    {
        t.accent
    } else if low.starts_with("warn") || low.contains("cancelled") {
        t.warning
    } else {
        t.text_secondary
    }
}

#[cfg(test)]
mod tests {
    use super::LogConsole;

    #[test]
    fn console_exit_reverses_and_respects_motion_preferences() {
        let mut console = LogConsole::new(0);
        let mut cfg = st_core::AnimationConfig::default();
        cfg.popup_motion = false;
        console.open = true;
        assert!(!console.animate(&cfg));
        assert_eq!(console.motion.value(), 1.);

        cfg.popup_motion = true;
        console.dismiss();
        assert!(console.animate(&cfg));
        assert_eq!(console.motion.target(), 0.);
        console.open = true;
        console.animate(&cfg);
        assert_eq!(console.motion.target(), 1.);

        cfg.reduce_motion = true;
        console.dismiss();
        assert!(!console.animate(&cfg));
        assert_eq!(console.motion.value(), 0.);
    }
}
