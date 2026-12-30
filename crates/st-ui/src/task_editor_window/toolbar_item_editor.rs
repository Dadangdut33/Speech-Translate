use super::editor_row;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::AppState;
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{OverlayToolbarAction, OverlayToolbarItem};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 4. DEDICATED SHAREX-STYLE OVERLAY TOOLBAR ITEM EDITOR MODAL WINDOW
// ---------------------------------------------------------------------------
pub struct ToolbarItemEditorWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
    draft: OverlayToolbarItem,
    adding: bool,
    icon_selected: bool,
    active_tab: u8,
    label_input: Entity<FluentTextInput>,
    bg_input: Entity<FluentTextInput>,
    fg_input: Entity<FluentTextInput>,
}

impl ToolbarItemEditorWindow {
    pub fn open(state: Arc<Mutex<AppState>>, item_id: String, cx: &mut App) {
        cx.defer(move |cx| {
            let item = state
                .lock()
                .overlay_toolbar
                .iter()
                .find(|i| i.id == item_id)
                .cloned();
            if let Some(item) = item {
                Self::open_now(state, item, false, cx);
            }
        });
    }

    pub fn add(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| Self::open_now(state, OverlayToolbarItem::new_button(), true, cx));
    }

    fn open_now(state: Arc<Mutex<AppState>>, item: OverlayToolbarItem, adding: bool, cx: &mut App) {
        let previous = state.lock().toolbar_editor_win.take();
        if let Some(existing) = previous {
            let _ = existing.update(cx, |_, win, _| win.remove_window());
        }
        let bounds = Bounds::centered(None, size(px(660.0), px(458.0)), cx);
        let (options, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    if adding {
                        "Add Toolbar Item".to_string()
                    } else {
                        format!("Edit Toolbar Item — {}", item.label)
                    },
                    WindowBounds::Windowed(bounds),
                    Some(size(px(580.0), px(420.0))),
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
            let handle = window.window_handle();
            st.lock().toolbar_editor_win = Some(handle);
            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    let mut s = st_drop.lock();
                    if s.toolbar_editor_win == Some(handle) {
                        s.toolbar_editor_win = None;
                    }
                })
                .detach();

                let label_input = cx.new(|cx| {
                    FluentTextInput::new(item.label.clone(), "Button label / tooltip...", false, cx)
                });
                let bg_input = cx.new(|cx| {
                    FluentTextInput::new(
                        item.bg_color_hex.clone(),
                        "Optional hex (#22D3EE)...",
                        false,
                        cx,
                    )
                });
                let fg_input = cx.new(|cx| {
                    FluentTextInput::new(
                        item.fg_color_hex.clone(),
                        "Optional hex (#FFFFFF)...",
                        false,
                        cx,
                    )
                });

                ToolbarItemEditorWindow {
                    state: st,
                    frameless,
                    last_theme_sync: None,
                    draft: item,
                    icon_selected: !adding,
                    adding,
                    active_tab: 0,
                    label_input,
                    bg_input,
                    fg_input,
                }
            })
        })
        .detach();
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Action,
    Row,
    Icon,
}

impl ToolbarItemEditorWindow {
    fn select(&mut self, choice: Choice, value: String, cx: &mut Context<Self>) {
        let item = &mut self.draft;
        match choice {
            Choice::Action => {
                let Ok(action) = serde_json::from_str::<OverlayToolbarAction>(&value) else {
                    return;
                };
                if action == item.action {
                    return;
                }
                if self.adding && self.label_input.read(cx).value() == item.label {
                    item.label = action.label();
                    self.label_input
                        .update(cx, |input, cx| input.set_value(item.label.clone(), cx));
                }
                if !self.icon_selected {
                    if let Some(default) = OverlayToolbarItem::default_toolbar()
                        .into_iter()
                        .find(|i| i.action == action)
                    {
                        item.icon = default.icon;
                    }
                }
                item.action = action;
                item.toggle = None;
            }
            Choice::Row => {
                if let Ok(row) = value.parse::<u8>() {
                    item.row = row.clamp(1, 4);
                }
            }
            Choice::Icon => {
                self.icon_selected = true;
                item.icon = value;
            }
        }
        cx.notify();
    }

    fn picker(
        &self,
        t: FluentTheme,
        choice: Choice,
        label: String,
        options: Vec<DropdownOption>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (id, width) = match choice {
            Choice::Action => ("tbe-act-cb", 300.),
            Choice::Row => ("tbe-row-cb", 150.),
            Choice::Icon => ("tbe-icon-cb", 260.),
        };
        let leading = matches!(choice, Choice::Icon)
            .then(|| fluent_icon(&self.draft.icon, 15., t.text_primary).into_any_element());
        combo_trigger_with_leading(t, leading, label, false)
            .id(id)
            .debug_selector(move || id.into())
            .w_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                    cx.stop_propagation();
                    let (sender, receiver) = tokio::sync::oneshot::channel();
                    let sender = std::cell::Cell::new(Some(sender));
                    cx.spawn(async move |weak, cx| {
                        if let Ok(value) = receiver.await {
                            let _ = weak.update(cx, |this, cx| this.select(choice, value, cx));
                        }
                    })
                    .detach();
                    DropdownPopupWindow::open(
                        this.state.clone(),
                        DropdownRequest {
                            screen_origin: popup_anchor_below_click(win, ev.position, width),
                            width,
                            max_height: 300.,
                            searchable: !matches!(choice, Choice::Row),
                            options: options.clone(),
                            on_select: Arc::new(move |val| {
                                if let Some(tx) = sender.take() {
                                    let _ = tx.send(val);
                                }
                            }),
                        },
                        cx,
                    );
                }),
            )
    }

    fn action_controls(&self, t: FluentTheme, cx: &mut Context<Self>) -> Div {
        let item = &self.draft;
        let mut actions = OverlayToolbarAction::all_standard()
            .into_iter()
            .map(|a| {
                DropdownOption::simple(
                    serde_json::to_string(&a).unwrap_or_default(),
                    a.label(),
                    a == item.action,
                )
            })
            .collect::<Vec<_>>();
        let mut action_label = item.action.label();
        for task in &self.state.lock().custom_tasks {
            let action = OverlayToolbarAction::RunCustomTask {
                task_id: task.id.clone(),
            };
            let label = format!("Custom task · {}", task.name);
            if item.action == action {
                action_label = label.clone();
            }
            actions.push(DropdownOption::simple(
                serde_json::to_string(&action).unwrap_or_default(),
                label,
                action == item.action,
            ));
        }
        let rows = (1..=4)
            .map(|r| DropdownOption::simple(r.to_string(), format!("Row {r}"), r == item.row))
            .collect();
        let mut controls = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(section_label(t, "TOOLBAR ITEM"))
            .child(editor_row(t, "Label", self.label_input.clone()))
            .child(editor_row(
                t,
                "Action",
                self.picker(t, Choice::Action, action_label, actions, cx),
            ))
            .child(editor_row(
                t,
                "Toolbar row",
                self.picker(t, Choice::Row, format!("Row {}", item.row), rows, cx),
            ));
        if !matches!(
            item.action,
            OverlayToolbarAction::FlexibleSpacer | OverlayToolbarAction::DividerLine
        ) {
            let icons = ICONS
                .iter()
                .map(|&name| {
                    DropdownOption::with_icon(name, name.replace('-', " "), name, item.icon == name)
                })
                .collect();
            controls = controls.child(editor_row(
                t,
                "Icon",
                self.picker(t, Choice::Icon, item.icon.replace('-', " "), icons, cx),
            ));
        }
        if item.action.is_button() {
            let hint = if item.action.has_active_state() {
                "Highlight this button while its action is active. Turning this off only hides the highlight."
            } else {
                "Keep the button highlighted until the next click. Both clicks run the action."
            };
            controls = controls
                .child(editor_row(
                    t,
                    "Toggle button",
                    div()
                        .id("tbe-toggle")
                        .debug_selector(|| "tbe-toggle".into())
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.draft.toggle = Some(!this.draft.is_toggle());
                            cx.notify();
                        }))
                        .child(fluent_switch(t, item.is_toggle()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(if item.is_toggle() { "On" } else { "Off" }),
                        ),
                ))
                .child(div().text_xs().text_color(t.text_secondary).child(hint));
        }
        controls
    }
}

// Semantic aliases and Lucide names resolved by the same asset source as the toolbar.
const ICONS: &[&str] = &[
    "arrow-down",
    "arrow-left",
    "arrow-right",
    "arrow-up",
    "batch",
    "bell",
    "bookmark",
    "captions",
    "check",
    "clear",
    "click-through",
    "clipboard",
    "copy",
    "download",
    "edit",
    "editor",
    "eye",
    "eye-off",
    "file-text",
    "folder",
    "globe",
    "grip-vertical",
    "headphones",
    "heart",
    "history",
    "home",
    "layout",
    "library",
    "lock",
    "mic",
    "mic-off",
    "mic-speaker",
    "monitor",
    "music",
    "overlay",
    "pause",
    "pin",
    "play",
    "refresh",
    "save",
    "search",
    "settings",
    "sliders",
    "speaker",
    "star",
    "stop",
    "swap",
    "timer",
    "translate",
    "trash",
    "volume-2",
    "volume-x",
    "zap",
];

impl Render for ToolbarItemEditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, sync_key) = {
            let s = self.state.lock();
            let t = resolve_app_theme(&s.config, window);
            (t, ThemeSyncKey::from_config(&s.config, t.is_dark))
        };
        let item = &self.draft;
        apply_app_window_backdrop(window, t);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for inp in [&self.label_input, &self.bg_input, &self.fg_input] {
                inp.update(cx, |i, cx| i.set_theme(t, cx));
            }
        }

        let nav_tab = |idx: u8, label: &str, cx: &mut Context<Self>| {
            let active = self.active_tab == idx;
            div()
                .id(SharedString::from(format!("tbe-tab-{idx}")))
                .relative()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .when(active, |d| d.bg(t.bg_control))
                .hover(move |s| s.bg(rgba(0xffffff0a)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tab = idx;
                    cx.notify();
                }))
                .text_xs()
                .text_color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .child(label.to_string())
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(1.0))
                            .top(px(7.0))
                            .w(px(3.0))
                            .h(px(16.0))
                            .rounded(px(999.0))
                            .bg(t.accent),
                    )
                })
        };

        let body = match self.active_tab {
            0 => self.action_controls(t, cx),
            1 => div().flex().flex_col().gap(px(10.))
                .child(section_label(t, "BUTTON COLORS"))
                .child(editor_row(t, "Background", self.bg_input.clone()))
                .child(editor_row(t, "Foreground", self.fg_input.clone()))
                .child(div().text_xs().text_color(t.text_secondary).child("Active toggles use the theme accent. Leave the fields blank for default colors.")),
            _ => {
                let workflow = &item.workflow;
                let mut body = div().flex().flex_col().gap(px(10.))
                    .child(section_label(t, "AFTER CAPTURE"));
                for (index, (label, value)) in [
                    ("Override after-capture workflow", workflow.override_enabled),
                    ("Copy translated result to clipboard", workflow.copy_translated),
                    ("Speak translated result with TTS", workflow.speak_tts),
                ].into_iter().enumerate() {
                    body = body.child(div().id(("tbe-workflow",index)).cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let workflow = &mut this.draft.workflow;
                            let field = match index {
                                0 => &mut workflow.override_enabled,
                                1 => &mut workflow.copy_translated,
                                _ => &mut workflow.speak_tts,
                            };
                            *field = !*field;
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, value, label)));
                }
                body
            }
        };

        let win_title = if self.adding {
            "Add Toolbar Item".to_owned()
        } else {
            format!("Edit Toolbar Item — {}", item.label)
        };
        let body = div()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .child(
                        div()
                            .w(px(160.0))
                            .h_full()
                            .border_r_1()
                            .border_color(t.border_subtle)
                            .p(px(10.0))
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(section_label(t, "TOOLBAR ITEM"))
                            .child(nav_tab(0, "Item & Action", cx))
                            .child(nav_tab(1, "Colors", cx))
                            .child(nav_tab(2, "After-Capture", cx)),
                    )
                    .child(div().flex_1().p(px(16.0)).child(body)),
            )
            .child(
                div()
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        fluent_btn(t, false)
                            .id("tbe-cancel")
                            .debug_selector(|| "tbe-cancel".into())
                            .on_click(|_, win, _| win.remove_window())
                            .child("Cancel"),
                    )
                    .child(
                        fluent_btn(t, true)
                            .id("tbe-save")
                            .debug_selector(|| "tbe-save".into())
                            .on_click(cx.listener(|this, _, win, cx| {
                                let mut item = this.draft.clone();
                                let label = this.label_input.read(cx).value().trim();
                                if !label.is_empty() {
                                    item.label = label.to_owned();
                                }
                                item.bg_color_hex =
                                    this.bg_input.read(cx).value().trim().to_string();
                                item.fg_color_hex =
                                    this.fg_input.read(cx).value().trim().to_string();
                                {
                                    let mut s = this.state.lock();
                                    let previous =
                                        s.overlay_toolbar.iter().find(|i| i.id == item.id);
                                    if this.adding || previous.is_some() {
                                        if previous.is_some_and(|old| {
                                            old.action != item.action || old.toggle != item.toggle
                                        }) {
                                            s.toolbar_pressed.remove(&item.id);
                                        }
                                        item.place(&mut s.overlay_toolbar);
                                        s.save_all();
                                        s.notify_ui();
                                    }
                                }
                                win.remove_window();
                            }))
                            .child("Save Item"),
                    ),
            );
        wrap_secondary_window(t, window, self.frameless, "layout", win_title, body)
    }
}

#[cfg(test)]
mod tests;
