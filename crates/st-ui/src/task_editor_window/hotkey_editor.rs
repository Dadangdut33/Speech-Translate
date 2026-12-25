use super::{SOUND_CUES, TASK_ICONS, editor_row, format_recorded_keystroke};
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::{AppState, InfoSeverity};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{HotkeyTaskEntry, builtin_hotkey_tasks, resolve_hotkey_task_meta};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 1. ADD / EDIT HOTKEY TASK MODAL WINDOW (Images #6 & #9)
// ---------------------------------------------------------------------------
pub struct HotkeyTaskEditorWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
    is_new: bool,
    draft: Arc<Mutex<HotkeyTaskEntry>>,
    active_tab: u8,
    recording_hotkey: bool,
    desc_input: Entity<FluentTextInput>,
    hotkey_input: Entity<FluentTextInput>,
    ipc_input: Entity<FluentTextInput>,
    focus_handle: FocusHandle,
}

impl HotkeyTaskEditorWindow {
    pub fn open(state: Arc<Mutex<AppState>>, editing_id: Option<String>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, editing_id, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, editing_id: Option<String>, cx: &mut App) {
        if let Some(existing) = state.lock().hotkey_editor_win.take() {
            let _ = existing.update(cx, |_, win, _| win.remove_window());
        }

        let (is_new, initial) = {
            let s = state.lock();
            if let Some(id) = &editing_id {
                if let Some(found) = s.config.shortcuts.entries.iter().find(|e| &e.id == id) {
                    (false, found.clone())
                } else {
                    let n = s.config.shortcuts.entries.len() + 1;
                    (
                        true,
                        HotkeyTaskEntry::new_default(
                            &format!("hotkey_{n}"),
                            true,
                            "toggle_mic",
                            "",
                            "mic",
                        ),
                    )
                }
            } else {
                let n = s.config.shortcuts.entries.len() + 1;
                (
                    true,
                    HotkeyTaskEntry::new_default(
                        &format!("hotkey_{n}"),
                        true,
                        "toggle_mic",
                        "",
                        "mic",
                    ),
                )
            }
        };

        let title = if is_new {
            "Add Hotkey Task - Speech Translate".to_string()
        } else {
            format!("Task settings for {} - Speech Translate", initial.id)
        };

        let bounds = Bounds::centered(None, size(px(720.0), px(580.0)), cx);
        let (options, frameless) = {
            let s = state.lock();
            (
                app_window_options(
                    &s.config,
                    title,
                    WindowBounds::Windowed(bounds),
                    Some(size(px(580.0), px(460.0))),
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
            st.lock().hotkey_editor_win = Some(window.window_handle());

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().hotkey_editor_win = None;
                })
                .detach();

                let desc_input = cx.new(|cx| {
                    FluentTextInput::new(
                        initial.description.clone(),
                        "Optional custom workflow name...",
                        false,
                        cx,
                    )
                });
                let hotkey_input = cx.new(|cx| {
                    FluentTextInput::new(
                        initial.hotkey.clone(),
                        "Optional global shortcut (e.g. ctrl+alt+r)",
                        false,
                        cx,
                    )
                });
                let ipc_input = cx.new(|cx| {
                    FluentTextInput::new(
                        initial.ipc_name.clone(),
                        "Optional custom IPC name (e.g. ja-mic)",
                        false,
                        cx,
                    )
                });

                HotkeyTaskEditorWindow {
                    state: st,
                    frameless,
                    last_theme_sync: None,
                    is_new,
                    draft: Arc::new(Mutex::new(initial)),
                    active_tab: 0,
                    recording_hotkey: false,
                    desc_input,
                    hotkey_input,
                    ipc_input,
                    focus_handle: cx.focus_handle(),
                }
            })
        })
        .detach();
    }
}

impl Render for HotkeyTaskEditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, sync_key, asr_profiles, tl_profiles, custom_tasks) = {
            let s = self.state.lock();
            let t = resolve_app_theme(&s.config, window);
            let k = ThemeSyncKey::from_config(&s.config, t.is_dark);
            (
                t,
                k,
                s.profiles.asr_profiles.clone(),
                s.profiles.translator_profiles.clone(),
                s.custom_tasks.clone(),
            )
        };
        apply_app_window_backdrop(window, t);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for inp in [&self.desc_input, &self.hotkey_input, &self.ipc_input] {
                inp.update(cx, |i, cx| i.set_theme(t, cx));
            }
        }

        let d = self.draft.lock().clone();
        let (task_label, _) = resolve_hotkey_task_meta(&d.task_id, &custom_tasks);

        let nav_tab = |idx: u8, icon: &str, label: &str, cx: &mut Context<Self>| {
            let active = self.active_tab == idx;
            div()
                .id(SharedString::from(format!("hke-tab-{idx}")))
                .relative()
                .h(px(34.0))
                .px(px(12.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .gap(px(9.0))
                .cursor_pointer()
                .when(active, |el| el.bg(t.bg_control))
                .hover(move |s| s.bg(rgba(0xffffff0a)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tab = idx;
                    cx.notify();
                }))
                .child(fluent_icon(
                    icon,
                    14.0,
                    if active {
                        t.text_primary
                    } else {
                        t.text_secondary
                    },
                ))
                .child(
                    div()
                        .text_xs()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active {
                            t.text_primary
                        } else {
                            t.text_secondary
                        })
                        .child(label.to_string()),
                )
                .when(active, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(1.0))
                            .top(px(9.0))
                            .w(px(3.0))
                            .h(px(16.0))
                            .rounded(px(999.0))
                            .bg(t.accent),
                    )
                })
        };

        let tri_label = |v: &str| match v {
            "on" => "Force Enabled",
            "off" => "Force Disabled",
            _ => "Use global default",
        };
        let direct_label = |v: &str| match v {
            "transcribe_only" => "Transcribe Only",
            "overlay" => "Overlay",
            "clipboard" => "Copy to Clipboard",
            _ => "Transcribe and Translate",
        };

        let body = match self.active_tab {
            0 => {
                let mut task_opts: Vec<DropdownOption> = builtin_hotkey_tasks()
                    .into_iter()
                    .map(|(id, lbl, ico)| DropdownOption::with_icon(id, lbl, ico, d.task_id == id))
                    .collect();
                for ct in &custom_tasks {
                    let cid = format!("custom:{}", ct.id);
                    task_opts.push(DropdownOption::with_icon(
                        cid.clone(),
                        format!("Custom: {}", ct.name),
                        "star",
                        d.task_id == cid,
                    ));
                }

                let ov_on = d.override_after_capture;
                let tri_combo = |id: &'static str,
                                 cur: String,
                                 setter: Arc<dyn Fn(&mut HotkeyTaskEntry, String) + 'static>,
                                 cx: &mut Context<Self>| {
                    let draft_ref = self.draft.clone();
                    combo_trigger(t, tri_label(&cur), false)
                        .id(id)
                        .w_full()
                        .when(!ov_on, |el| el.opacity(0.42).cursor_default())
                        .when(ov_on, |el| {
                            el.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let opts = vec![
                                        DropdownOption::simple(
                                            "default",
                                            "Use global default",
                                            cur == "default",
                                        ),
                                        DropdownOption::simple("on", "Force Enabled", cur == "on"),
                                        DropdownOption::simple(
                                            "off",
                                            "Force Disabled",
                                            cur == "off",
                                        ),
                                    ];
                                    let dr = draft_ref.clone();
                                    let set_fn = setter.clone();
                                    let st = this.state.clone();
                                    let win_h = win.window_handle();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                280.0,
                                            ),
                                            width: 280.0,
                                            max_height: 160.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                set_fn(&mut dr.lock(), val);
                                                let _ = win_h;
                                            }),
                                        },
                                        cx,
                                    );
                                    cx.notify();
                                }),
                            )
                        })
                };

                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("Task & After-Capture Workflow"),
                    )
                    .child(editor_row(
                        t,
                        "Task:",
                        combo_trigger(t, task_label, false)
                            .id("hke-task-cb")
                            .w_full()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let dr = this.draft.clone();
                                    let st = this.state.clone();
                                    let tasks_snap = custom_tasks.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                340.0,
                                            ),
                                            width: 340.0,
                                            max_height: 300.0,
                                            searchable: true,
                                            options: task_opts.clone(),
                                            on_select: Arc::new(move |chosen| {
                                                let (_, ico) =
                                                    resolve_hotkey_task_meta(&chosen, &tasks_snap);
                                                let mut g = dr.lock();
                                                g.task_id = chosen;
                                                g.icon = ico;
                                            }),
                                        },
                                        cx,
                                    );
                                    cx.notify();
                                }),
                            ),
                    ))
                    .child(editor_row(t, "Description:", self.desc_input.clone()))
                    .child(editor_row(
                        t,
                        "Hotkey:",
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().flex_1().child(self.hotkey_input.clone()))
                            .child(
                                fluent_btn(t, self.recording_hotkey)
                                    .id("hke-record-btn")
                                    .on_click(cx.listener(|this, _, win, cx| {
                                        this.recording_hotkey = !this.recording_hotkey;
                                        if this.recording_hotkey {
                                            win.focus(&this.focus_handle, cx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(if self.recording_hotkey {
                                        "Press keys..."
                                    } else {
                                        "Record"
                                    }),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("hke-clear-hk")
                                    .w(px(30.0))
                                    .px(px(0.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.recording_hotkey = false;
                                        this.hotkey_input.update(cx, |i, cx| i.set_value("", cx));
                                        this.draft.lock().hotkey.clear();
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("clear", 13.0, t.text_primary)),
                            ),
                    ))
                    .child(editor_row(
                        t,
                        "IPC name:",
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().flex_1().child(self.ipc_input.clone()))
                            .child(
                                fluent_btn(t, false)
                                    .id("hke-copy-cli")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let raw_ipc =
                                            this.ipc_input.read(cx).value().trim().to_string();
                                        let id_fb = this.draft.lock().id.clone();
                                        let name = if raw_ipc.is_empty() { id_fb } else { raw_ipc };
                                        cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                            "stctl --action {name}"
                                        )));
                                        this.state.lock().set_notice(
                                            InfoSeverity::Info,
                                            format!("Copied `stctl --action {name}` to clipboard."),
                                        );
                                    }))
                                    .child(fluent_icon("copy", 13.0, t.text_primary))
                                    .child("Copy CLI"),
                            ),
                    ))
                    .child(editor_row(
                        t,
                        "Icon:",
                        combo_trigger(t, d.icon.clone(), false)
                            .id("hke-icon-cb")
                            .w_full()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur = this.draft.lock().icon.clone();
                                    let opts: Vec<DropdownOption> = TASK_ICONS
                                        .iter()
                                        .map(|(k, lbl)| {
                                            DropdownOption::with_icon(*k, *lbl, *k, cur == *k)
                                        })
                                        .collect();
                                    let dr = this.draft.clone();
                                    DropdownPopupWindow::open(
                                        this.state.clone(),
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                280.0,
                                            ),
                                            width: 280.0,
                                            max_height: 280.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                dr.lock().icon = val;
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    ))
                    .child(editor_row(
                        t,
                        "Delay (ms):",
                        div()
                            .w_full()
                            .h(px(32.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(t.bg_input)
                            .border_1()
                            .border_color(t.border_control)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .child(d.delay_ms.to_string()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .id("hke-delay-up")
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded(px(4.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(t.bg_control_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let mut g = this.draft.lock();
                                                g.delay_ms = (g.delay_ms + 100).min(30_000);
                                                cx.notify();
                                            }))
                                            .child(fluent_icon("arrow-up", 12.0, t.text_secondary)),
                                    )
                                    .child(
                                        div()
                                            .id("hke-delay-dn")
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded(px(4.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(t.bg_control_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let mut g = this.draft.lock();
                                                g.delay_ms = g.delay_ms.saturating_sub(100);
                                                cx.notify();
                                            }))
                                            .child(fluent_icon(
                                                "arrow-down",
                                                12.0,
                                                t.text_secondary,
                                            )),
                                    ),
                            ),
                    ))
                    .child(fluent_divider(t))
                    .child(
                        div()
                            .id("hke-ov-after")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut g = this.draft.lock();
                                g.override_after_capture = !g.override_after_capture;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, ov_on, "Override after-capture tasks")),
                    )
                    .child(editor_row(
                        t,
                        "Direct action:",
                        combo_trigger(t, direct_label(&d.direct_action), false)
                            .id("hke-direct-cb")
                            .w_full()
                            .when(!ov_on, |el| el.opacity(0.42).cursor_default())
                            .when(ov_on, |el| {
                                let cur = d.direct_action.clone();
                                el.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts = vec![
                                            DropdownOption::simple(
                                                "transcribe_translate",
                                                "Transcribe and Translate",
                                                cur == "transcribe_translate",
                                            ),
                                            DropdownOption::simple(
                                                "transcribe_only",
                                                "Transcribe Only",
                                                cur == "transcribe_only",
                                            ),
                                            DropdownOption::simple(
                                                "overlay",
                                                "Overlay",
                                                cur == "overlay",
                                            ),
                                            DropdownOption::simple(
                                                "clipboard",
                                                "Copy to Clipboard",
                                                cur == "clipboard",
                                            ),
                                        ];
                                        let dr = this.draft.clone();
                                        DropdownPopupWindow::open(
                                            this.state.clone(),
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 180.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    dr.lock().direct_action = val;
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                )
                            }),
                    ))
                    .child(editor_row(
                        t,
                        "Copy original text:",
                        tri_combo(
                            "hke-cp-orig",
                            d.copy_original_mode.clone(),
                            Arc::new(|g, v| g.copy_original_mode = v),
                            cx,
                        ),
                    ))
                    .child(editor_row(
                        t,
                        "Copy translated result:",
                        tri_combo(
                            "hke-cp-tl",
                            d.copy_translated_mode.clone(),
                            Arc::new(|g, v| g.copy_translated_mode = v),
                            cx,
                        ),
                    ))
                    .child(editor_row(
                        t,
                        "Speak with TTS:",
                        tri_combo(
                            "hke-tts-mode",
                            d.speak_tts_mode.clone(),
                            Arc::new(|g, v| g.speak_tts_mode = v),
                            cx,
                        ),
                    ))
                    .child(editor_row(
                        t,
                        "Save history entry:",
                        tri_combo(
                            "hke-hist-mode",
                            d.save_history_mode.clone(),
                            Arc::new(|g, v| g.save_history_mode = v),
                            cx,
                        ),
                    ))
            }
            1 => div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Window Visibility"),
                )
                .child(
                    div()
                        .id("hke-ov-vis")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut g = this.draft.lock();
                            g.override_window_vis = !g.override_window_vis;
                            cx.notify();
                        }))
                        .child(fluent_checkbox(
                            t,
                            d.override_window_vis,
                            "Override window visibility when this hotkey runs",
                        )),
                )
                .child(
                    div()
                        .id("hke-hide-main")
                        .when(!d.override_window_vis, |el| el.opacity(0.45))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut g = this.draft.lock();
                            if g.override_window_vis {
                                g.hide_main_on_trigger = !g.hide_main_on_trigger;
                                cx.notify();
                            }
                        }))
                        .child(fluent_checkbox(
                            t,
                            d.hide_main_on_trigger,
                            "Minimize / hide main window while capturing",
                        )),
                )
                .child(
                    div()
                        .id("hke-show-ov")
                        .when(!d.override_window_vis, |el| el.opacity(0.45))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut g = this.draft.lock();
                            if g.override_window_vis {
                                g.show_overlay_on_trigger = !g.show_overlay_on_trigger;
                                cx.notify();
                            }
                        }))
                        .child(fluent_checkbox(
                            t,
                            d.show_overlay_on_trigger,
                            "Automatically show floating Subtitle Overlay on trigger",
                        )),
                ),
            2 => {
                let asr_lbl = asr_profiles
                    .iter()
                    .find(|p| p.id == d.asr_profile_id)
                    .map(|p| p.dropdown_label())
                    .unwrap_or_else(|| "Use active global ASR profile".into());
                let tl_lbl = tl_profiles
                    .iter()
                    .find(|p| p.id == d.translator_id)
                    .map(|p| p.dropdown_label())
                    .unwrap_or_else(|| "Use active global translator".into());
                let asr_opts: Vec<DropdownOption> = std::iter::once(DropdownOption::simple(
                    "",
                    "Use active global ASR profile",
                    d.asr_profile_id.is_empty(),
                ))
                .chain(asr_profiles.iter().map(|p| {
                    DropdownOption::simple(
                        p.id.clone(),
                        p.dropdown_label(),
                        p.id == d.asr_profile_id,
                    )
                }))
                .collect();
                let tl_opts: Vec<DropdownOption> = std::iter::once(DropdownOption::simple(
                    "",
                    "Use active global translator",
                    d.translator_id.is_empty(),
                ))
                .chain(tl_profiles.iter().map(|p| {
                    DropdownOption::simple(
                        p.id.clone(),
                        p.dropdown_label(),
                        p.id == d.translator_id,
                    )
                }))
                .collect();

                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("ASR & Translation Overrides"),
                    )
                    .child(
                        div()
                            .id("hke-ov-asrtl")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut g = this.draft.lock();
                                g.override_asr_tl = !g.override_asr_tl;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                d.override_asr_tl,
                                "Override ASR profile & Translator for this hotkey",
                            )),
                    )
                    .child(editor_row(
                        t,
                        "ASR profile:",
                        combo_trigger(t, asr_lbl, false)
                            .id("hke-asr-cb")
                            .w_full()
                            .when(!d.override_asr_tl, |el| el.opacity(0.45))
                            .when(d.override_asr_tl, |el| {
                                el.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let dr = this.draft.clone();
                                        DropdownPopupWindow::open(
                                            this.state.clone(),
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    320.0,
                                                ),
                                                width: 320.0,
                                                max_height: 260.0,
                                                searchable: true,
                                                options: asr_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    dr.lock().asr_profile_id = val;
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                )
                            }),
                    ))
                    .child(editor_row(
                        t,
                        "Translator:",
                        combo_trigger(t, tl_lbl, false)
                            .id("hke-tl-cb")
                            .w_full()
                            .when(!d.override_asr_tl, |el| el.opacity(0.45))
                            .when(d.override_asr_tl, |el| {
                                el.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let dr = this.draft.clone();
                                        DropdownPopupWindow::open(
                                            this.state.clone(),
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    320.0,
                                                ),
                                                width: 320.0,
                                                max_height: 260.0,
                                                searchable: true,
                                                options: tl_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    dr.lock().translator_id = val;
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                )
                            }),
                    ))
            }
            _ => {
                let mode_lbl = match d.sound_mode.as_str() {
                    "none" => "Silent (Mute)",
                    "custom" => "Custom sound cue",
                    _ => "Use global default",
                };
                let cue_lbl = SOUND_CUES
                    .iter()
                    .find(|(k, _)| *k == d.sound_id.as_str())
                    .map(|(_, l)| *l)
                    .unwrap_or("Default (Custom Task)");
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("Sound Feedback"),
                    )
                    .child(
                        div()
                            .id("hke-ov-snd")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut g = this.draft.lock();
                                g.override_sound = !g.override_sound;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                d.override_sound,
                                "Override sound feedback when this hotkey runs",
                            )),
                    )
                    .child(editor_row(
                        t,
                        "Mode:",
                        combo_trigger(t, mode_lbl, false)
                            .id("hke-snd-mode")
                            .w_full()
                            .when(!d.override_sound, |el| el.opacity(0.45))
                            .when(d.override_sound, |el| {
                                let cur = d.sound_mode.clone();
                                el.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts = vec![
                                            DropdownOption::simple(
                                                "default",
                                                "Use global default",
                                                cur == "default",
                                            ),
                                            DropdownOption::simple(
                                                "custom",
                                                "Custom sound cue",
                                                cur == "custom",
                                            ),
                                            DropdownOption::simple(
                                                "none",
                                                "Silent (Mute)",
                                                cur == "none",
                                            ),
                                        ];
                                        let dr = this.draft.clone();
                                        DropdownPopupWindow::open(
                                            this.state.clone(),
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    260.0,
                                                ),
                                                width: 260.0,
                                                max_height: 150.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    dr.lock().sound_mode = val;
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                )
                            }),
                    ))
                    .child(editor_row(
                        t,
                        "Sound cue:",
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                combo_trigger(t, cue_lbl, false)
                                    .id("hke-snd-cue")
                                    .flex_1()
                                    .when(!d.override_sound, |el| el.opacity(0.45))
                                    .when(d.override_sound, |el| {
                                        let cur = d.sound_id.clone();
                                        el.on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let opts: Vec<DropdownOption> = SOUND_CUES
                                                        .iter()
                                                        .map(|(k, l)| {
                                                            DropdownOption::simple(
                                                                *k,
                                                                *l,
                                                                cur == *k,
                                                            )
                                                        })
                                                        .collect();
                                                    let dr = this.draft.clone();
                                                    DropdownPopupWindow::open(
                                                        this.state.clone(),
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                240.0,
                                                            ),
                                                            width: 240.0,
                                                            max_height: 180.0,
                                                            searchable: false,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                dr.lock().sound_id = val;
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
                                        )
                                    }),
                            )
                            .child(
                                fluent_btn(t, false)
                                    .id("hke-snd-play")
                                    .w(px(32.0))
                                    .px(px(0.0))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        let cue = this.draft.lock().sound_id.clone();
                                        this.state.lock().play_sound(&cue);
                                    }))
                                    .child(fluent_icon("play", 12.0, t.text_primary)),
                            ),
                    ))
            }
        };

        let win_title = if self.is_new {
            "Add Hotkey Task — Speech Translate".to_string()
        } else {
            format!("Task settings for {} — Speech Translate", d.id)
        };
        let body = div()
            .id("hke-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _win, cx| {
                if this.recording_hotkey {
                    cx.stop_propagation();
                    if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                        this.recording_hotkey = false;
                        cx.notify();
                        return;
                    }
                    if let Some(combo) = format_recorded_keystroke(ev) {
                        if st_hotkeys::parse_hotkey(&combo).is_err() {
                            this.state.lock().set_notice(
                                InfoSeverity::Warning,
                                "Unsupported shortcut. Try another key or press Escape.",
                            );
                            return;
                        }
                        this.recording_hotkey = false;
                        this.draft.lock().hotkey = combo.clone();
                        this.hotkey_input.update(cx, |i, cx| i.set_value(combo, cx));
                        cx.notify();
                    }
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .child(
                        div()
                            .w(px(190.0))
                            .h_full()
                            .bg(t.bg_card)
                            .border_r_1()
                            .border_color(t.border_subtle)
                            .p(px(10.0))
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(nav_tab(0, "settings", "Task", cx))
                            .child(nav_tab(1, "eye", "Window Visibility", cx))
                            .child(nav_tab(2, "translate", "ASR & Translation", cx))
                            .child(nav_tab(3, "speaker", "Sound", cx)),
                    )
                    .child(
                        div()
                            .id("hke-body-scroll")
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .overflow_y_scroll()
                            .p(px(18.0))
                            .child(body),
                    ),
            )
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        fluent_btn(t, false)
                            .id("hke-reset-defaults")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let id = this.draft.lock().id.clone();
                                let tid = this.draft.lock().task_id.clone();
                                let reset = HotkeyTaskEntry::default_entries()
                                    .into_iter()
                                    .find(|e| e.id == id && e.task_id == tid)
                                    .unwrap_or_else(|| {
                                        HotkeyTaskEntry::new_default(&id, false, &tid, "", "mic")
                                    });
                                let binding = reset.hotkey.clone();
                                *this.draft.lock() = reset;
                                this.desc_input.update(cx, |i, cx| i.set_value("", cx));
                                this.hotkey_input
                                    .update(cx, |i, cx| i.set_value(binding, cx));
                                this.ipc_input.update(cx, |i, cx| i.set_value("", cx));
                                cx.notify();
                            }))
                            .child("Reset task defaults"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                fluent_btn(t, false)
                                    .id("hke-cancel")
                                    .on_click(|_, win, _| win.remove_window())
                                    .child("Cancel"),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("hke-apply")
                                    .on_click(cx.listener(|this, _, win, cx| {
                                        let desc =
                                            this.desc_input.read(cx).value().trim().to_string();
                                        let hk =
                                            this.hotkey_input.read(cx).value().trim().to_string();
                                        let ipc =
                                            this.ipc_input.read(cx).value().trim().to_string();
                                        let mut final_entry = this.draft.lock().clone();
                                        final_entry.description = desc;
                                        final_entry.hotkey = hk;
                                        final_entry.ipc_name = ipc;
                                        {
                                            let mut s = this.state.lock();
                                            if let Some(pos) = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .iter()
                                                .position(|e| e.id == final_entry.id)
                                            {
                                                s.config.shortcuts.entries[pos] = final_entry;
                                            } else {
                                                s.config.shortcuts.entries.push(final_entry);
                                            }
                                            s.save_all();
                                            s.notify_ui();
                                        }
                                        win.remove_window();
                                    }))
                                    .child(if self.is_new { "Add" } else { "Apply" }),
                            ),
                    ),
            );
        wrap_secondary_window(t, window, self.frameless, "keyboard", win_title, body)
    }
}
