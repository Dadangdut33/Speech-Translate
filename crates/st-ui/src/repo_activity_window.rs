use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::AppState;
use gpui::*;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct RepoContributor {
    pub login: String,
    pub contributions: u64,
    pub html_url: String,
}

#[derive(Debug, Clone)]
pub struct RepoCommit {
    pub sha_short: String,
    pub message: String,
    pub author: String,
    pub date: String,
    pub html_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivityTab {
    Contributors,
    RecentCommits,
}

#[derive(Default, Clone)]
struct ActivityPayload {
    loading: bool,
    status: String,
    contributors: Vec<RepoContributor>,
    commits: Vec<RepoCommit>,
}

const REPO_SLUG: &str = "Dadangdut33/Speech-Translate";
const REPO_URL: &str = "https://github.com/Dadangdut33/Speech-Translate";

/// Dedicated Contributors & Commits modal window matching Screen Translate (Images #1 & #2).
pub struct RepoActivityWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    tab: ActivityTab,
    payload: Arc<Mutex<ActivityPayload>>,
    scroll_handle: ScrollHandle,
}

impl RepoActivityWindow {
    pub fn open(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, cx: &mut App) {
        // Single-instance: focus existing window if already open
        if let Some(existing) = state.lock().repo_activity_win {
            let ok = existing.update(cx, |_, win, _| crate::platform::focus_window_async(win));
            if ok.is_ok() {
                return;
            }
            state.lock().repo_activity_win = None;
        }

        let bounds = Bounds::centered(None, size(px(740.0), px(520.0)), cx);
        let (options, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    "Contributors & Commits — Speech Translate",
                    WindowBounds::Windowed(bounds),
                    Some(size(px(540.0), px(400.0))),
                    true,
                    true,
                ),
                s.config.custom_window_frame,
            )
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let t = {
                let s = st.lock();
                resolve_app_theme(&s.config, window)
            };
            apply_app_window_backdrop(window, t);
            st.lock().repo_activity_win = Some(window.window_handle());

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_: &mut RepoActivityWindow, _| {
                    st_drop.lock().repo_activity_win = None;
                })
                .detach();

                let payload = Arc::new(Mutex::new(ActivityPayload {
                    loading: true,
                    status: "Loading contributors and recent commits from GitHub...".into(),
                    contributors: Vec::new(),
                    commits: Vec::new(),
                }));
                let mut view = RepoActivityWindow {
                    state: st,
                    frameless,
                    tab: ActivityTab::Contributors,
                    payload,
                    scroll_handle: ScrollHandle::new(),
                };
                view.fetch_github(cx);
                view
            })
        })
        .detach();
    }

    fn fetch_github(&mut self, cx: &mut Context<Self>) {
        {
            let mut p = self.payload.lock();
            p.loading = true;
            p.status = "Fetching contributors and recent commits from GitHub...".into();
        }
        let payload = Arc::clone(&self.payload);
        let rt = self.state.lock().tokio_rt.clone();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();

        rt.spawn(async move {
            let client = reqwest::Client::builder()
                .user_agent("Speech-Translate/2.0")
                .timeout(std::time::Duration::from_secs(12))
                .build()
                .unwrap_or_default();

            let contrib_url =
                format!("https://api.github.com/repos/{REPO_SLUG}/contributors?per_page=30");
            let commits_url =
                format!("https://api.github.com/repos/{REPO_SLUG}/commits?per_page=30");

            let (c_res, m_res) = tokio::join!(
                client.get(&contrib_url).send(),
                client.get(&commits_url).send()
            );

            let mut contributors = Vec::new();
            let mut commits = Vec::new();
            let mut err_msg: Option<String> = None;

            match c_res {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(arr) = resp.json::<Vec<serde_json::Value>>().await {
                        for item in arr {
                            let login = item
                                .get("login")
                                .and_then(|v| v.as_str())
                                .unwrap_or("unknown")
                                .to_string();
                            let contributions = item
                                .get("contributions")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            let html_url = item
                                .get("html_url")
                                .and_then(|v| v.as_str())
                                .map(str::to_string)
                                .unwrap_or_else(|| format!("https://github.com/{login}"));
                            contributors.push(RepoContributor {
                                login,
                                contributions,
                                html_url,
                            });
                        }
                    }
                }
                Ok(resp) => {
                    err_msg = Some(format!("GitHub API returned HTTP {}", resp.status()));
                }
                Err(e) => {
                    err_msg = Some(format!("Network error: {e}"));
                }
            }

            match m_res {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(arr) = resp.json::<Vec<serde_json::Value>>().await {
                        for item in arr {
                            let full_sha = item.get("sha").and_then(|v| v.as_str()).unwrap_or("");
                            let sha_short = full_sha.chars().take(7).collect::<String>();
                            let msg_raw = item
                                .pointer("/commit/message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let message = msg_raw.lines().next().unwrap_or("").trim().to_string();
                            let author = item
                                .pointer("/author/login")
                                .and_then(|v| v.as_str())
                                .or_else(|| {
                                    item.pointer("/commit/author/name").and_then(|v| v.as_str())
                                })
                                .unwrap_or("unknown")
                                .to_string();
                            let date_raw = item
                                .pointer("/commit/author/date")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let date = date_raw.chars().take(10).collect::<String>();
                            let html_url = item
                                .get("html_url")
                                .and_then(|v| v.as_str())
                                .map(str::to_string)
                                .unwrap_or_else(|| format!("{REPO_URL}/commit/{full_sha}"));
                            commits.push(RepoCommit {
                                sha_short,
                                message,
                                author,
                                date,
                                html_url,
                            });
                        }
                    }
                }
                Ok(resp) if err_msg.is_none() => {
                    err_msg = Some(format!(
                        "GitHub commits API returned HTTP {}",
                        resp.status()
                    ));
                }
                Err(e) if err_msg.is_none() => {
                    err_msg = Some(format!("Network error: {e}"));
                }
                _ => {}
            }

            let mut p = payload.lock();
            p.loading = false;
            if let Some(err) = err_msg {
                if contributors.is_empty() && commits.is_empty() {
                    p.status = format!("Could not load GitHub activity ({err}).");
                } else {
                    p.contributors = contributors;
                    p.commits = commits;
                    p.status = format!(
                        "Loaded {} contributor(s) and {} recent commit(s) from GitHub.",
                        p.contributors.len(),
                        p.commits.len()
                    );
                }
            } else {
                p.contributors = contributors;
                p.commits = commits;
                p.status = format!(
                    "Loaded {} contributor(s) and {} recent commit(s) from GitHub.",
                    p.contributors.len(),
                    p.commits.len()
                );
            }
            let _ = done_tx.send(());
        });

        cx.spawn(async move |this, cx| {
            let _ = done_rx.await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}

impl Render for RepoActivityWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = {
            let s = self.state.lock();
            resolve_app_theme(&s.config, window)
        };
        apply_app_window_backdrop(window, t);
        let data = self.payload.lock().clone();

        let table_header = match self.tab {
            ActivityTab::Contributors => div()
                .px(px(14.0))
                .py(px(8.0))
                .bg(t.bg_control)
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_secondary)
                .child(div().flex_1().child("Contributor"))
                .child(div().w(px(90.0)).text_center().child("Commits"))
                .child(div().w(px(150.0)).text_center().child("Profile")),
            ActivityTab::RecentCommits => div()
                .px(px(14.0))
                .py(px(8.0))
                .bg(t.bg_control)
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_secondary)
                .child(div().w(px(72.0)).child("Commit"))
                .child(div().flex_1().child("Message"))
                .child(div().w(px(120.0)).child("Author"))
                .child(div().w(px(92.0)).child("Date")),
        };

        let mut rows = div().flex().flex_col();
        match self.tab {
            ActivityTab::Contributors => {
                if data.contributors.is_empty() {
                    rows = rows.child(div().p(px(18.0)).text_xs().text_color(t.text_muted).child(
                        if data.loading {
                            "Fetching contributors..."
                        } else {
                            "No contributors loaded."
                        },
                    ));
                } else {
                    for (idx, c) in data.contributors.iter().enumerate() {
                        let url = c.html_url.clone();
                        let row_bg = if idx % 2 == 0 { t.bg_card } else { t.bg_input };
                        rows = rows.child(
                            div()
                                .px(px(14.0))
                                .py(px(10.0))
                                .bg(row_bg)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .items_center()
                                .text_xs()
                                .child(
                                    div()
                                        .flex_1()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(c.login.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(90.0))
                                        .text_center()
                                        .text_color(t.text_secondary)
                                        .child(c.contributions.to_string()),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("contrib-link-{idx}")))
                                        .w(px(150.0))
                                        .text_center()
                                        .text_color(t.accent)
                                        .cursor_pointer()
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&url);
                                        })
                                        .child(format!("@{}", c.login)),
                                ),
                        );
                    }
                }
            }
            ActivityTab::RecentCommits => {
                if data.commits.is_empty() {
                    rows = rows.child(div().p(px(18.0)).text_xs().text_color(t.text_muted).child(
                        if data.loading {
                            "Fetching recent commits..."
                        } else {
                            "No commits loaded."
                        },
                    ));
                } else {
                    for (idx, cm) in data.commits.iter().enumerate() {
                        let url = cm.html_url.clone();
                        let row_bg = if idx % 2 == 0 { t.bg_card } else { t.bg_input };
                        rows = rows.child(
                            div()
                                .px(px(14.0))
                                .py(px(9.0))
                                .bg(row_bg)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .text_xs()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("commit-sha-{idx}")))
                                        .w(px(72.0))
                                        .flex_shrink_0()
                                        .text_color(t.accent)
                                        .cursor_pointer()
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&url);
                                        })
                                        .child(cm.sha_short.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_color(t.text_primary)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(cm.message.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .flex_shrink_0()
                                        .text_color(t.text_secondary)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(cm.author.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(92.0))
                                        .flex_shrink_0()
                                        .text_color(t.text_muted)
                                        .child(cm.date.clone()),
                                ),
                        );
                    }
                }
            }
        }

        let body = div()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            // Header
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(format!("Repository Activity — {REPO_SLUG}")),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("repo-act-refresh")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.fetch_github(cx);
                                cx.notify();
                            }))
                            .child(fluent_icon("refresh", 13.0, t.text_primary))
                            .child("Refresh"),
                    ),
            )
            // Pivot Tabs
            .child(
                div()
                    .flex()
                    .items_center()
                    .rounded(px(6.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .p(px(2.0))
                    .child(
                        pivot_tab(t, "Contributors", self.tab == ActivityTab::Contributors)
                            .id("repo-tab-contrib")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tab = ActivityTab::Contributors;
                                cx.notify();
                            })),
                    )
                    .child(
                        pivot_tab(t, "Recent Commits", self.tab == ActivityTab::RecentCommits)
                            .id("repo-tab-commits")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tab = ActivityTab::RecentCommits;
                                cx.notify();
                            })),
                    ),
            )
            // Status readout
            .child(
                div()
                    .text_xs()
                    .text_color(t.text_secondary)
                    .child(data.status),
            )
            // Table Card with visible scrollbar
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .rounded(px(6.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(table_header)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h(px(0.0))
                            .child(
                                div()
                                    .id("repo-act-scroll")
                                    .track_scroll(&self.scroll_handle)
                                    .size_full()
                                    .overflow_y_scroll()
                                    .child(rows),
                            )
                            .child(fluent_v_scrollbar(t, &self.scroll_handle)),
                    ),
            )
            // Footer
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        fluent_btn(t, false)
                            .id("repo-act-open-gh")
                            .on_click(|_, _, _| {
                                let _ = open::that(REPO_URL);
                            })
                            .child(fluent_icon("github", 14.0, t.text_primary))
                            .child("Open on GitHub"),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("repo-act-close")
                            .on_click(|_, win, _| {
                                win.remove_window();
                            })
                            .child("Close"),
                    ),
            );
        wrap_secondary_window(
            t,
            window,
            self.frameless,
            "github",
            "Contributors & Commits — Speech Translate",
            body,
        )
    }
}
