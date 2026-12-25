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
use st_core::OverlayToolbarAction;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 4. DEDICATED SHAREX-STYLE OVERLAY TOOLBAR ITEM EDITOR MODAL WINDOW
// ---------------------------------------------------------------------------
pub struct ToolbarItemEditorWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
    item_id: String,
    active_tab: u8,
    label_input: Entity<FluentTextInput>,
    bg_input: Entity<FluentTextInput>,
    fg_input: Entity<FluentTextInput>,
}

impl ToolbarItemEditorWindow {
    pub fn open(state: Arc<Mutex<AppState>>, item_id: String, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, item_id, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, item_id: String, cx: &mut App) {
        if let Some(existing) = state.lock().toolbar_editor_win.take() {
            let _ = existing.update(cx, |_, win, _| win.remove_window());
        }

        let item_opt = state
            .lock()
            .overlay_toolbar
            .iter()
            .find(|i| i.id == item_id)
            .cloned();
        let Some(item) = item_opt else {
            return;
        };

        let bounds = Bounds::centered(None, size(px(620.0), px(420.0)), cx);
        let (options, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    format!("Edit Toolbar Item — {}", item.label),
                    WindowBounds::Windowed(bounds),
                    Some(size(px(480.0), px(340.0))),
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
            st.lock().toolbar_editor_win = Some(window.window_handle());
            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().toolbar_editor_win = None;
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
                    item_id,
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

impl Render for ToolbarItemEditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, sync_key, item_opt, custom_tasks) = {
            let s = self.state.lock();
            let t = resolve_app_theme(&s.config, window);
            let k = ThemeSyncKey::from_config(&s.config, t.is_dark);
            (
                t,
                k,
                s.overlay_toolbar
                    .iter()
                    .find(|i| i.id == self.item_id)
                    .cloned(),
                s.custom_tasks.clone(),
            )
        };
        apply_app_window_backdrop(window, t);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for inp in [&self.label_input, &self.bg_input, &self.fg_input] {
                inp.update(cx, |i, cx| i.set_theme(t, cx));
            }
        }

        let Some(item) = item_opt else {
            return wrap_secondary_window(
                t,
                window,
                self.frameless,
                "layout",
                "Edit Toolbar Item",
                div()
                    .size_full()
                    .bg(secondary_body_bg(t, self.frameless, window)),
            );
        };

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

        let iid_for_cb = self.item_id.clone();
        let body = match self.active_tab {
            0 => {
                let mut action_opts: Vec<DropdownOption> = OverlayToolbarAction::all_standard()
                    .into_iter()
                    .map(|a| {
                        let key = serde_json::to_string(&a).unwrap_or_default();
                        DropdownOption::simple(key, a.label(), a == item.action)
                    })
                    .collect();
                for tk in &custom_tasks {
                    let act = OverlayToolbarAction::RunCustomTask {
                        task_id: tk.id.clone(),
                    };
                    let key = serde_json::to_string(&act).unwrap_or_default();
                    action_opts.push(DropdownOption::simple(
                        key,
                        format!("Custom Task: {}", tk.name),
                        act == item.action,
                    ));
                }
                let iid1 = iid_for_cb.clone();
                let iid2 = iid_for_cb.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child("Toolbar Item"),
                    )
                    .child(editor_row(t, "Label:", self.label_input.clone()))
                    .child(editor_row(
                        t,
                        "Action:",
                        combo_trigger(t, item.action.label(), false)
                            .id("tbe-act-cb")
                            .w_full()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    let id_target = iid1.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                280.0,
                                            ),
                                            width: 280.0,
                                            max_height: 300.0,
                                            searchable: true,
                                            options: action_opts.clone(),
                                            on_select: Arc::new(move |json_act| {
                                                if let Ok(act) =
                                                    serde_json::from_str::<OverlayToolbarAction>(
                                                        &json_act,
                                                    )
                                                {
                                                    let mut s = st_cb.lock();
                                                    if let Some(x) = s
                                                        .overlay_toolbar
                                                        .iter_mut()
                                                        .find(|i| i.id == id_target)
                                                    {
                                                        x.action = act;
                                                    }
                                                    s.save_all();
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    ))
                    .child(editor_row(
                        t,
                        "Toolbar row:",
                        combo_trigger(t, format!("Row {}", item.row), false)
                            .id("tbe-row-cb")
                            .w(px(140.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let opts = (1u8..=4u8)
                                        .map(|r| {
                                            DropdownOption::simple(
                                                r.to_string(),
                                                format!("Row {r}"),
                                                r == item.row,
                                            )
                                        })
                                        .collect();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    let id_target = iid2.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                150.0,
                                            ),
                                            width: 150.0,
                                            max_height: 160.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(r) = val.parse::<u8>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(x) = s
                                                        .overlay_toolbar
                                                        .iter_mut()
                                                        .find(|i| i.id == id_target)
                                                    {
                                                        x.row = r;
                                                    }
                                                    s.save_all();
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    ))
            }
            1 => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child("Custom Colors"),
                )
                .child(editor_row(t, "Background Hex:", self.bg_input.clone()))
                .child(editor_row(t, "Foreground Hex:", self.fg_input.clone())),
            _ => {
                let id1 = self.item_id.clone();
                let id2 = self.item_id.clone();
                let id3 = self.item_id.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child("After-Capture Override"),
                    )
                    .child(
                        div()
                            .id("tbe-wf-ov")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id1)
                                {
                                    x.workflow.override_enabled = !x.workflow.override_enabled;
                                }
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                item.workflow.override_enabled,
                                "Override after-capture workflow",
                            )),
                    )
                    .child(
                        div()
                            .id("tbe-wf-cp")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id2)
                                {
                                    x.workflow.copy_translated = !x.workflow.copy_translated;
                                }
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                item.workflow.copy_translated,
                                "Copy translated result to clipboard",
                            )),
                    )
                    .child(
                        div()
                            .id("tbe-wf-tts")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id3)
                                {
                                    x.workflow.speak_tts = !x.workflow.speak_tts;
                                }
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                item.workflow.speak_tts,
                                "Speak translated result with TTS",
                            )),
                    )
            }
        };

        let win_title = format!("Edit Toolbar Item — {}", item.label);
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
                            .on_click(|_, win, _| win.remove_window())
                            .child("Cancel"),
                    )
                    .child(
                        fluent_btn(t, true)
                            .id("tbe-save")
                            .on_click(cx.listener(|this, _, win, cx| {
                                let lbl = this.label_input.read(cx).value().trim().to_string();
                                let bg = this.bg_input.read(cx).value().trim().to_string();
                                let fg = this.fg_input.read(cx).value().trim().to_string();
                                {
                                    let mut s = this.state.lock();
                                    if let Some(x) =
                                        s.overlay_toolbar.iter_mut().find(|i| i.id == this.item_id)
                                    {
                                        if !lbl.is_empty() {
                                            x.label = lbl;
                                        }
                                        x.bg_color_hex = bg;
                                        x.fg_color_hex = fg;
                                    }
                                    s.save_all();
                                    s.notify_ui();
                                }
                                win.remove_window();
                            }))
                            .child("Save Item"),
                    ),
            );
        wrap_secondary_window(t, window, self.frameless, "layout", win_title, body)
    }
}
