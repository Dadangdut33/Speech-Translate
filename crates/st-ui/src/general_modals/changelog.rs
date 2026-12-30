mod launch;

use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::AppState;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use std::sync::Arc;

struct ReleaseEntry {
    version: &'static str,
    title: &'static str,
    is_latest: bool,
    bullets: Vec<&'static str>,
}

// The release workflow reads the same [V<version> <title>] sections.
static CHANGELOG_RELEASES: std::sync::LazyLock<Vec<ReleaseEntry>> =
    std::sync::LazyLock::new(|| {
        let mut entries: Vec<ReleaseEntry> = Vec::new();
        for line in include_str!("../../../../assets/changelog.txt")
            .lines()
            .map(str::trim)
        {
            if let Some(heading) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let (version, title) = heading.split_once(' ').unwrap_or((heading, "Release"));
                entries.push(ReleaseEntry {
                    version,
                    title: title.trim(),
                    is_latest: entries.is_empty(),
                    bullets: Vec::new(),
                });
            } else if let Some(text) = line.strip_prefix("- ")
                && let Some(entry) = entries.last_mut()
            {
                entry.bullets.push(text);
            }
        }
        entries
    });

/// Single-instance Release Timeline & Changelog modal modeled after Screen Translate.
pub struct ChangelogWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    after_update: bool,
    scroll_handle: ScrollHandle,
}

impl ChangelogWindow {
    pub fn open(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, false, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, after_update: bool, cx: &mut App) {
        let existing = state.lock().changelog_win;
        if let Some(existing) = existing {
            if existing
                .update(cx, |_, win, _| crate::platform::focus_window_async(win))
                .is_ok()
            {
                if after_update {
                    launch::record(&mut state.lock());
                }
                return;
            }
            state.lock().changelog_win = None;
        }
        let bounds = Bounds::centered(None, size(px(760.0), px(560.0)), cx);
        let (opts, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    "Changelog — Speech Translate",
                    WindowBounds::Windowed(bounds),
                    Some(size(px(520.0), px(400.0))),
                    true,
                    true,
                ),
                s.config.custom_window_frame,
            )
        };
        let st = Arc::clone(&state);
        let opened = cx.open_window(opts, move |window, cx| {
            st.lock().changelog_win = Some(window.window_handle());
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
                    st_drop.lock().changelog_win = None;
                })
                .detach();
                ChangelogWindow {
                    state: st,
                    frameless,
                    after_update,
                    scroll_handle: ScrollHandle::new(),
                }
            })
        });
        cx.spawn(async move |_| match opened.await {
            Ok(_) if after_update => launch::record(&mut state.lock()),
            Ok(_) => {}
            Err(err) => tracing::warn!("Could not open the changelog: {err}"),
        })
        .detach();
    }
}

impl Render for ChangelogWindow {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = {
            let s = self.state.lock();
            resolve_app_theme(&s.config, window)
        };
        apply_app_window_backdrop(window, t);

        let mut timeline = div().flex().flex_col().gap(px(14.0)).pr(px(14.0));
        for rel in CHANGELOG_RELEASES.iter() {
            let mut bullet_list = div().flex().flex_col().gap(px(5.0));
            for b in &rel.bullets {
                bullet_list = bullet_list.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(
                            div()
                                .mt(px(6.0))
                                .w(px(4.0))
                                .h(px(4.0))
                                .flex_shrink_0()
                                .rounded(px(999.0))
                                .bg(if rel.is_latest {
                                    t.accent
                                } else {
                                    t.text_muted
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .line_height(px(17.0))
                                .text_color(t.text_secondary)
                                .child(*b),
                        ),
                );
            }

            timeline = timeline.child(
                div()
                    .flex()
                    .items_stretch()
                    .gap(px(14.0))
                    // Left vertical timeline rail + dot
                    .child(
                        div()
                            .w(px(18.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .mt(px(16.0))
                                    .w(px(10.0))
                                    .h(px(10.0))
                                    .rounded(px(999.0))
                                    .bg(if rel.is_latest {
                                        t.accent
                                    } else {
                                        t.border_control
                                    }),
                            )
                            .child(div().flex_1().w(px(2.0)).mt(px(4.0)).bg(t.border_subtle)),
                    )
                    // Release Card
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .p(px(14.0))
                            .rounded(px(8.0))
                            .bg(t.bg_card)
                            .border_1()
                            .border_color(if rel.is_latest {
                                t.accent
                            } else {
                                t.border_subtle
                            })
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
                                            .flex_wrap()
                                            .child(badge(
                                                if rel.is_latest {
                                                    rgba(0x22d3ee22)
                                                } else {
                                                    t.bg_control
                                                },
                                                if rel.is_latest {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                },
                                                rel.version,
                                            ))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(t.text_primary)
                                                    .child(rel.title),
                                            ),
                                    )
                                    .when(
                                        rel.version.trim_start_matches(['v', 'V'])
                                            == crate::VERSION,
                                        |d| d.child(badge(t.success_bg, t.success, "Installed")),
                                    ),
                            )
                            .child(bullet_list),
                    ),
            );
        }

        let body = div()
            .id("chg-root")
            .size_full()
            .font_family(crate::fluent::interface_font(_cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .text_color(t.text_primary)
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .on_mouse_move(|ev: &MouseMoveEvent, window, _| {
                handle_scrollbar_drag_move(ev, window);
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_scrollbar_drag();
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child(if self.after_update {
                                        format!("What's new in v{}", crate::VERSION)
                                    } else {
                                        "Release Timeline & Changelog".to_owned()
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(if self.after_update {
                                        "Speech Translate has been updated. You can turn off this window in Settings → General."
                                    } else {
                                        "Version history, new features, and fixes across Speech Translate releases."
                                    }),
                            ),
                    )
                    .child(badge(t.bg_control, t.text_secondary, format!("v{}", crate::VERSION))),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        div()
                            .id("chg-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .child(timeline),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll_handle)),
            )
            .child(
                div()
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(format!("{} releases", CHANGELOG_RELEASES.len())),
                    )
                    .child(
                        fluent_btn(t, true)
                            .id("chg-close")
                            .on_click(|_, win, _| win.remove_window())
                            .child(fluent_icon("check", 13.0, t.accent_text))
                            .child("Close"),
                    ),
            );
        wrap_secondary_window(
            t,
            window,
            self.frameless,
            "terminal",
            "Changelog — Speech Translate",
            body,
        )
    }
}
