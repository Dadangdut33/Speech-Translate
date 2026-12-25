use super::custom_task_editor::CustomTaskEditorWindow;
use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::AppState;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 2. CUSTOM TASKS MANAGER MODAL WINDOW (Image #10)
// ---------------------------------------------------------------------------
pub struct CustomTasksManagerWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    selected_id: Option<String>,
    scroll_handle: ScrollHandle,
}

impl CustomTasksManagerWindow {
    pub fn open(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, cx: &mut App) {
        if let Some(existing) = state.lock().custom_tasks_win {
            if existing
                .update(cx, |_, win, _| crate::platform::focus_window_async(win))
                .is_ok()
            {
                return;
            }
            state.lock().custom_tasks_win = None;
        }

        let initial_sel = state.lock().custom_tasks.first().map(|t| t.id.clone());
        let bounds = Bounds::centered(None, size(px(580.0), px(460.0)), cx);
        let (options, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    "Custom Tasks (Hotkeys & Overlay Toolbar) — Speech Translate",
                    WindowBounds::Windowed(bounds),
                    Some(size(px(460.0), px(360.0))),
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
            st.lock().custom_tasks_win = Some(window.window_handle());

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().custom_tasks_win = None;
                })
                .detach();

                CustomTasksManagerWindow {
                    state: st,
                    frameless,
                    selected_id: initial_sel,
                    scroll_handle: ScrollHandle::new(),
                }
            })
        })
        .detach();
    }
}

impl Render for CustomTasksManagerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, tasks) = {
            let s = self.state.lock();
            (resolve_app_theme(&s.config, window), s.custom_tasks.clone())
        };
        apply_app_window_backdrop(window, t);

        if self
            .selected_id
            .as_ref()
            .map(|id| !tasks.iter().any(|tk| &tk.id == id))
            .unwrap_or(true)
        {
            self.selected_id = tasks.first().map(|tk| tk.id.clone());
        }
        let has_sel = self.selected_id.is_some();
        let sel_id = self.selected_id.clone();

        let mut list = div().flex().flex_col();
        if tasks.is_empty() {
            list = list.child(div().p(px(24.0)).text_xs().text_color(t.text_muted).child(
                "No custom tasks yet. Click 'New Custom Task...' to build a multi-step workflow.",
            ));
        } else {
            for (idx, tk) in tasks.iter().enumerate() {
                let active = sel_id.as_deref() == Some(tk.id.as_str());
                let tid_click = tk.id.clone();
                let tid_dbl = tk.id.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("ctm-row-{idx}")))
                        .relative()
                        .px(px(12.0))
                        .py(px(9.0))
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .cursor_pointer()
                        .when(active, |d| d.bg(t.bg_control))
                        .hover(move |s| s.bg(t.bg_control_hover))
                        .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                            this.selected_id = Some(tid_click.clone());
                            if ev.click_count() >= 2 {
                                CustomTaskEditorWindow::open(
                                    this.state.clone(),
                                    Some(tid_dbl.clone()),
                                    cx,
                                );
                            }
                            cx.notify();
                        }))
                        .when(active, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left(px(1.0))
                                    .top(px(7.0))
                                    .w(px(3.0))
                                    .h(px(22.0))
                                    .rounded(px(999.0))
                                    .bg(t.accent),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(fluent_icon(&tk.icon, 15.0, t.accent))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child(tk.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(if tk.description.is_empty() {
                                                    format!("{} step(s)", tk.steps.len())
                                                } else {
                                                    format!(
                                                        "{} · {} step(s)",
                                                        tk.description,
                                                        tk.steps.len()
                                                    )
                                                }),
                                        ),
                                ),
                        )
                        .child(badge(
                            t.bg_input,
                            t.text_secondary,
                            format!("{} steps", tk.steps.len()),
                        )),
                );
            }
        }

        let body = div()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .text_color(t.text_primary)
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .child("Custom Tasks"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(t.text_secondary)
                    .child("Build custom multi-step workflows (delays, mic/speaker capture, ASR/translator switching, overlay toggle, clipboard, TTS, and commands). Every Custom Task can be bound to a Hotkey, IPC command, or Overlay Toolbar button."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        fluent_btn(t, true)
                            .id("ctm-new")
                            .on_click(cx.listener(|this, _, _, cx| {
                                CustomTaskEditorWindow::open(this.state.clone(), None, cx);
                            }))
                            .child("New Custom Task..."),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "ctm-edit",
                            false,
                            ActionGuard::check(has_sel, "Edit selected custom task", "Select a custom task first"),
                            cx.listener(|this, _, _, cx| {
                                if let Some(id) = this.selected_id.clone() {
                                    CustomTaskEditorWindow::open(this.state.clone(), Some(id), cx);
                                }
                            }),
                        )
                        .child(fluent_icon("edit", 13.0, t.text_primary))
                        .child("Edit..."),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "ctm-dup",
                            false,
                            ActionGuard::check(has_sel, "Duplicate selected custom task", "Select a custom task first"),
                            cx.listener(|this, _, _, cx| {
                                if let Some(id) = this.selected_id.clone() {
                                    let mut s = this.state.lock();
                                    if let Some(mut copy) =
                                        s.custom_tasks.iter().find(|x| x.id == id).cloned()
                                    {
                                        let n = s.custom_tasks.len() + 1;
                                        copy.id = format!("custom-task-{n}");
                                        copy.name = format!("{} (Copy)", copy.name);
                                        this.selected_id = Some(copy.id.clone());
                                        s.custom_tasks.push(copy);
                                        s.save_all();
                                        s.notify_ui();
                                    }
                                    cx.notify();
                                }
                            }),
                        )
                        .child(fluent_icon("copy", 13.0, t.text_primary))
                        .child("Duplicate"),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "ctm-del",
                            false,
                            ActionGuard::check(has_sel, "Delete selected custom task", "Select a custom task first"),
                            cx.listener(|this, _, _, cx| {
                                if let Some(id) = this.selected_id.clone() {
                                    let mut s = this.state.lock();
                                    s.custom_tasks.retain(|x| x.id != id);
                                    s.save_all();
                                    s.notify_ui();
                                    this.selected_id = s.custom_tasks.first().map(|x| x.id.clone());
                                    cx.notify();
                                }
                            }),
                        )
                        .child(fluent_icon("trash", 13.0, t.text_primary))
                        .child("Delete"),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .rounded(px(6.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .overflow_hidden()
                    .child(
                        div()
                            .id("ctm-list-scroll")
                            .track_scroll(&self.scroll_handle)
                            .size_full()
                            .overflow_y_scroll()
                            .child(list),
                    )
                    .child(fluent_v_scrollbar(t, &self.scroll_handle)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(
                        fluent_btn(t, true)
                            .id("ctm-done")
                            .on_click(|_, win, _| win.remove_window())
                            .child("Done"),
                    ),
            );
        wrap_secondary_window(
            t,
            window,
            self.frameless,
            "sliders",
            "Custom Tasks — Speech Translate",
            body,
        )
    }
}
