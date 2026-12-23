use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
    trigger_bounds_tracker,
};
use crate::fluent::*;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, InfoSeverity, UiEvent};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{
    CustomTask, CustomTaskStep, HotkeyTaskEntry, OverlayToolbarAction, builtin_hotkey_tasks,
    resolve_hotkey_task_meta,
};
use std::sync::Arc;

const TASK_ICONS: &[(&str, &str)] = &[
    ("star", "star"),
    ("mic", "mic"),
    ("speaker", "speaker"),
    ("overlay", "overlay"),
    ("translate", "translate"),
    ("headphones", "headphones"),
    ("copy", "copy"),
    ("trash", "trash"),
    ("lock", "lock"),
    ("click-through", "click-through"),
    ("batch", "batch"),
    ("library", "library"),
    ("editor", "editor"),
    ("layout", "layout"),
    ("zap", "zap"),
    ("settings", "settings"),
];

const SOUND_CUES: &[(&str, &str)] = &[
    ("start", "Start Capture"),
    ("stop", "Stop Capture"),
    ("done", "Default (Custom Task)"),
    ("alert", "Notification Alert"),
];

pub fn format_recorded_keystroke(ev: &KeyDownEvent) -> Option<String> {
    let key_raw = ev.keystroke.key.to_ascii_lowercase();
    if matches!(
        key_raw.as_str(),
        "control" | "alt" | "shift" | "super" | "meta" | "platform" | "escape"
    ) {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if ev.keystroke.modifiers.control {
        parts.push("ctrl".into());
    }
    if ev.keystroke.modifiers.shift {
        parts.push("shift".into());
    }
    if ev.keystroke.modifiers.alt {
        parts.push("alt".into());
    }
    if ev.keystroke.modifiers.platform {
        parts.push("super".into());
    }
    parts.push(match key_raw.as_str() {
        "return" => "enter".into(),
        "page-up" => "pageup".into(),
        "page-down" => "pagedown".into(),
        "+" => "equal".into(),
        _ => key_raw,
    });
    Some(parts.join("+"))
}

// ---------------------------------------------------------------------------
// 1. ADD / EDIT HOTKEY TASK MODAL WINDOW (Images #6 & #9)
// ---------------------------------------------------------------------------
pub struct HotkeyTaskEditorWindow {
    state: Arc<Mutex<AppState>>,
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
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            show: true,
            focus: true,
            is_movable: true,
            is_resizable: true,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let is_dark = st.lock().config.theme != st_core::ThemeMode::Light;
            apply_fluent_window_backdrop(window, is_dark, false);
            st.lock().hotkey_editor_win = Some(window.window_handle());

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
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
        let (theme_mode, mica, asr_profiles, tl_profiles, custom_tasks) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.profiles.asr_profiles.clone(),
                s.profiles.translator_profiles.clone(),
                s.custom_tasks.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        for inp in [&self.desc_input, &self.hotkey_input, &self.ipc_input] {
            inp.update(cx, |i, _| i.set_theme_mode(theme_mode));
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

        div()
            .id("hke-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(t.bg_window)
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
            )
    }
}

// ---------------------------------------------------------------------------
// 2. CUSTOM TASKS MANAGER MODAL WINDOW (Image #10)
// ---------------------------------------------------------------------------
pub struct CustomTasksManagerWindow {
    state: Arc<Mutex<AppState>>,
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
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Custom Tasks (Hotkeys & Overlay Toolbar) - Speech Translate".into()),
                ..Default::default()
            }),
            show: true,
            focus: true,
            is_movable: true,
            is_resizable: true,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let is_dark = st.lock().config.theme != st_core::ThemeMode::Light;
            apply_fluent_window_backdrop(window, is_dark, false);
            st.lock().custom_tasks_win = Some(window.window_handle());

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().custom_tasks_win = None;
                })
                .detach();

                CustomTasksManagerWindow {
                    state: st,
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
        let (theme_mode, mica, tasks) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.custom_tasks.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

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

        div()
            .size_full().font_family(crate::fluent::interface_font(cx))
            .bg(t.bg_window)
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
            )
    }
}

// ---------------------------------------------------------------------------
// 3. NEW / EDIT CUSTOM TASK PIPELINE BUILDER MODAL WINDOW (Image #11)
// ---------------------------------------------------------------------------
pub struct CustomTaskEditorWindow {
    state: Arc<Mutex<AppState>>,
    is_new: bool,
    draft: Arc<Mutex<CustomTask>>,
    pending_input_sync: Arc<Mutex<bool>>,
    selected_step: Option<usize>,
    name_input: Entity<FluentTextInput>,
    desc_input: Entity<FluentTextInput>,
    step_cmd_input: Entity<FluentTextInput>,
    steps_scroll: ScrollHandle,
}

impl CustomTaskEditorWindow {
    pub fn open(state: Arc<Mutex<AppState>>, editing_task_id: Option<String>, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, editing_task_id, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, editing_task_id: Option<String>, cx: &mut App) {
        if let Some(existing) = state.lock().task_editor_win.take() {
            let _ = existing.update(cx, |_, win, _| win.remove_window());
        }

        let (is_new, initial) = {
            let s = state.lock();
            if let Some(id) = &editing_task_id {
                if let Some(found) = s.custom_tasks.iter().find(|t| &t.id == id) {
                    (false, found.clone())
                } else {
                    let n = s.custom_tasks.len() + 1;
                    (
                        true,
                        CustomTask {
                            id: format!("custom-task-{n}"),
                            name: String::new(),
                            ..CustomTask::default()
                        },
                    )
                }
            } else {
                let n = s.custom_tasks.len() + 1;
                (
                    true,
                    CustomTask {
                        id: format!("custom-task-{n}"),
                        name: String::new(),
                        ..CustomTask::default()
                    },
                )
            }
        };

        let title = if is_new {
            "New Custom Task - Speech Translate".to_string()
        } else {
            format!("Edit Custom Task — {} - Speech Translate", initial.name)
        };

        let bounds = Bounds::centered(None, size(px(760.0), px(560.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            show: true,
            focus: true,
            is_movable: true,
            is_resizable: true,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let is_dark = st.lock().config.theme != st_core::ThemeMode::Light;
            apply_fluent_window_backdrop(window, is_dark, false);
            st.lock().task_editor_win = Some(window.window_handle());

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().task_editor_win = None;
                })
                .detach();

                let name_input = cx.new(|cx| {
                    FluentTextInput::new(
                        initial.name.clone(),
                        "Custom task name (e.g. Silent Mic Capture & Copy)",
                        false,
                        cx,
                    )
                });
                let desc_input = cx.new(|cx| {
                    FluentTextInput::new(
                        initial.description.clone(),
                        "Optional description...",
                        false,
                        cx,
                    )
                });
                let step_cmd_input = cx
                    .new(|cx| FluentTextInput::new("", "Shell command or arguments...", false, cx));

                let initial_sel = if initial.steps.is_empty() {
                    None
                } else {
                    Some(0)
                };

                CustomTaskEditorWindow {
                    state: st,
                    is_new,
                    draft: Arc::new(Mutex::new(initial)),
                    pending_input_sync: Arc::new(Mutex::new(false)),
                    selected_step: initial_sel,
                    name_input,
                    desc_input,
                    step_cmd_input,
                    steps_scroll: ScrollHandle::new(),
                }
            })
        })
        .detach();
    }

    fn sync_step_cmd_input(&mut self, cx: &mut Context<Self>) {
        if let Some(idx) = self.selected_step {
            if let Some(CustomTaskStep::RunShellCommand { command }) =
                self.draft.lock().steps.get(idx).cloned()
            {
                self.step_cmd_input
                    .update(cx, |i, cx| i.set_value(command, cx));
            }
        }
    }
}

impl Render for CustomTaskEditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, mica, asr_profiles, tl_profiles) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.profiles.asr_profiles.clone(),
                s.profiles.translator_profiles.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        for inp in [&self.name_input, &self.desc_input, &self.step_cmd_input] {
            inp.update(cx, |i, _| i.set_theme_mode(theme_mode));
        }

        if *self.pending_input_sync.lock() {
            *self.pending_input_sync.lock() = false;
            let (nm, ds) = {
                let g = self.draft.lock();
                (g.name.clone(), g.description.clone())
            };
            self.name_input.update(cx, |i, cx| i.set_value(nm, cx));
            self.desc_input.update(cx, |i, cx| i.set_value(ds, cx));
            self.selected_step = if self.draft.lock().steps.is_empty() {
                None
            } else {
                Some(0)
            };
        }

        let d = self.draft.lock().clone();
        if let Some(sel) = self.selected_step {
            if sel >= d.steps.len() {
                self.selected_step = if d.steps.is_empty() {
                    None
                } else {
                    Some(d.steps.len() - 1)
                };
            }
        }
        let sel_idx = self.selected_step;
        let steps_len = d.steps.len();

        let sound_mode_lbl = match d.sound_mode.as_str() {
            "none" => "Silent (Mute)",
            "custom" => "Custom sound",
            _ => "Use global default",
        };
        let cue_lbl = SOUND_CUES
            .iter()
            .find(|(k, _)| *k == d.sound_id.as_str())
            .map(|(_, l)| *l)
            .unwrap_or("Default (Custom Task)");

        // Step list on the left
        let mut step_rows = div().flex().flex_col();
        for (idx, step) in d.steps.iter().enumerate() {
            let active = sel_idx == Some(idx);
            step_rows = step_rows.child(
                div()
                    .id(SharedString::from(format!("cte-step-{idx}")))
                    .relative()
                    .px(px(10.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .when(active, |el| el.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_step = Some(idx);
                        this.sync_step_cmd_input(cx);
                        cx.notify();
                    }))
                    .when(active, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(1.0))
                                .top(px(6.0))
                                .w(px(3.0))
                                .h(px(18.0))
                                .rounded(px(999.0))
                                .bg(t.accent),
                        )
                    })
                    .child(
                        div()
                            .w(px(18.0))
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(format!("{}.", idx + 1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_xs()
                            .text_color(if active {
                                t.text_primary
                            } else {
                                t.text_secondary
                            })
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(step.summary()),
                    ),
            );
        }

        // Right-side step inspector panel (matches Image #11!)
        let inspector = if let Some(idx) = sel_idx {
            if let Some(step) = d.steps.get(idx).cloned() {
                match step {
                    CustomTaskStep::SwitchAsrProfile { profile_id } => {
                        let cur_lbl = asr_profiles
                            .iter()
                            .find(|p| p.id == profile_id)
                            .map(|p| p.dropdown_label())
                            .unwrap_or_else(|| "Select ASR Profile...".into());
                        let opts: Vec<DropdownOption> = asr_profiles
                            .iter()
                            .map(|p| {
                                DropdownOption::simple(
                                    p.id.clone(),
                                    p.dropdown_label(),
                                    p.id == profile_id,
                                )
                            })
                            .collect();
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("Step {} — Switch ASR Profile", idx + 1)),
                            )
                            .child(
                                combo_trigger(t, cur_lbl, false)
                                    .id("cte-step-asr-cb")
                                    .w_full()
                                    .on_mouse_down(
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
                                                        300.0,
                                                    ),
                                                    width: 300.0,
                                                    max_height: 240.0,
                                                    searchable: true,
                                                    options: opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        if let Some(s) = dr.lock().steps.get_mut(idx) {
                                                            *s = CustomTaskStep::SwitchAsrProfile {
                                                                profile_id: val,
                                                            };
                                                        }
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                    }
                    CustomTaskStep::SwitchTranslatorProfile { profile_id } => {
                        let cur_lbl = tl_profiles
                            .iter()
                            .find(|p| p.id == profile_id)
                            .map(|p| p.dropdown_label())
                            .unwrap_or_else(|| "Select Translator...".into());
                        let opts: Vec<DropdownOption> = tl_profiles
                            .iter()
                            .map(|p| {
                                DropdownOption::simple(
                                    p.id.clone(),
                                    p.dropdown_label(),
                                    p.id == profile_id,
                                )
                            })
                            .collect();
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("Step {} — Switch Translator", idx + 1)),
                            )
                            .child(
                                combo_trigger(t, cur_lbl, false)
                                    .id("cte-step-tl-cb")
                                    .w_full()
                                    .on_mouse_down(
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
                                                        300.0,
                                                    ),
                                                    width: 300.0,
                                                    max_height: 240.0,
                                                    searchable: true,
                                                    options: opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        if let Some(s) = dr.lock().steps.get_mut(idx) {
                                                            *s = CustomTaskStep::SwitchTranslatorProfile {
                                                                profile_id: val,
                                                            };
                                                        }
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                    }
                    CustomTaskStep::DelayMs { ms } => div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Step {} — Delay", idx + 1)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    fluent_btn(t, false)
                                        .id("cte-delay-minus")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(CustomTaskStep::DelayMs { ms }) =
                                                this.draft.lock().steps.get_mut(idx)
                                            {
                                                *ms = ms.saturating_sub(250);
                                            }
                                            cx.notify();
                                        }))
                                        .child("-250 ms"),
                                )
                                .child(
                                    div()
                                        .px(px(14.0))
                                        .py(px(6.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_input)
                                        .border_1()
                                        .border_color(t.border_control)
                                        .text_xs()
                                        .child(format!("{ms} ms")),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("cte-delay-plus")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(CustomTaskStep::DelayMs { ms }) =
                                                this.draft.lock().steps.get_mut(idx)
                                            {
                                                *ms = (*ms + 250).min(60_000);
                                            }
                                            cx.notify();
                                        }))
                                        .child("+250 ms"),
                                ),
                        ),
                    CustomTaskStep::RunShellCommand { .. } => div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Step {} — Run Shell Command", idx + 1)),
                        )
                        .child(self.step_cmd_input.clone())
                        .child(
                            fluent_btn(t, false)
                                .id("cte-apply-cmd")
                                .w(px(130.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let cmd = this.step_cmd_input.read(cx).value().to_string();
                                    if let Some(s) = this.draft.lock().steps.get_mut(idx) {
                                        *s = CustomTaskStep::RunShellCommand { command: cmd };
                                    }
                                    cx.notify();
                                }))
                                .child("Apply Command"),
                        ),
                    other => div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Step {} — {}", idx + 1, other.summary())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("This pipeline step runs automatically in sequence with no extra parameters required."),
                        ),
                }
            } else {
                div()
            }
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("No step selected"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Click Add Step on the left to build your custom task pipeline."),
                )
        };

        div()
            .size_full().font_family(crate::fluent::interface_font(cx))
            .bg(t.bg_window)
            .text_color(t.text_primary)
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            // Header + Load Starter Preset
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .child(if self.is_new {
                                "New Custom Task"
                            } else {
                                "Edit Custom Task"
                            }),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("cte-load-preset")
                            .relative()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let presets = CustomTask::starter_presets();
                                    let opts: Vec<DropdownOption> = presets
                                        .iter()
                                        .enumerate()
                                        .map(|(i, p)| {
                                            DropdownOption::with_sub(
                                                i.to_string(),
                                                p.name.clone(),
                                                format!("{} steps", p.steps.len()),
                                                false,
                                            )
                                        })
                                        .collect();
                                    let dr = this.draft.clone();
                                    let sync_flag = this.pending_input_sync.clone();
                                    let presets_c = presets.clone();
                                    let st = this.state.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                280.0,
                                            ),
                                            width: 280.0,
                                            max_height: 220.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(idx) = val.parse::<usize>() {
                                                    if let Some(p) = presets_c.get(idx) {
                                                        let mut g = dr.lock();
                                                        g.name = p.name.clone();
                                                        g.description = p.description.clone();
                                                        g.icon = p.icon.clone();
                                                        g.sound_mode = p.sound_mode.clone();
                                                        g.steps = p.steps.clone();
                                                        *sync_flag.lock() = true;
                                                    }
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            )
                            .child(trigger_bounds_tracker())
                            .child(fluent_icon("wand", 13.0, t.accent))
                            .child("Load Starter Preset"),
                    ),
            )
            // Icon + Name + Optional description row
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        combo_trigger(t, d.icon.clone(), false)
                            .id("cte-icon-cb")
                            .w(px(110.0))
                            .h(px(30.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur = this.draft.lock().icon.clone();
                                    let opts: Vec<DropdownOption> = TASK_ICONS
                                        .iter()
                                        .map(|(k, l)| {
                                            DropdownOption::with_icon(*k, *l, *k, cur == *k)
                                        })
                                        .collect();
                                    let dr = this.draft.clone();
                                    DropdownPopupWindow::open(
                                        this.state.clone(),
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                160.0,
                                            ),
                                            width: 160.0,
                                            max_height: 260.0,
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
                    )
                    .child(div().flex_1().child(self.name_input.clone()))
                    .child(div().flex_1().child(self.desc_input.clone())),
            )
            // Sound feedback row
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child("Sound feedback:"),
                    )
                    .child(
                        combo_trigger(t, sound_mode_lbl, false)
                            .id("cte-snd-mode")
                            .w(px(155.0))
                            .h(px(30.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur = this.draft.lock().sound_mode.clone();
                                    let opts = vec![
                                        DropdownOption::simple("default", "Use global default", cur == "default"),
                                        DropdownOption::simple("custom", "Custom sound", cur == "custom"),
                                        DropdownOption::simple("none", "Silent (Mute)", cur == "none"),
                                    ];
                                    let dr = this.draft.clone();
                                    DropdownPopupWindow::open(
                                        this.state.clone(),
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 180.0),
                                            width: 180.0,
                                            max_height: 140.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                dr.lock().sound_mode = val;
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    )
                    .child(
                        combo_trigger(t, cue_lbl, false)
                            .id("cte-snd-cue")
                            .flex_1()
                            .h(px(30.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur = this.draft.lock().sound_id.clone();
                                    let opts: Vec<DropdownOption> = SOUND_CUES
                                        .iter()
                                        .map(|(k, l)| DropdownOption::simple(*k, *l, cur == *k))
                                        .collect();
                                    let dr = this.draft.clone();
                                    DropdownPopupWindow::open(
                                        this.state.clone(),
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 220.0),
                                            width: 220.0,
                                            max_height: 180.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                dr.lock().sound_id = val;
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("cte-snd-browse")
                            .on_click(cx.listener(|this, _, _, _| {
                                let dr = this.draft.clone();
                                let st = this.state.clone();
                                std::thread::spawn(move || {
                                    if let Some(p) = rfd::FileDialog::new()
                                        .set_title("Choose Sound File")
                                        .add_filter("Audio", &["wav", "mp3", "ogg"])
                                        .pick_file()
                                    {
                                        dr.lock().sound_id = p.display().to_string();
                                        dr.lock().sound_mode = "custom".into();
                                        st.lock().notify_ui();
                                    }
                                });
                            }))
                            .child("Browse..."),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("cte-snd-play")
                            .w(px(32.0))
                            .px(px(0.0))
                            .on_click(cx.listener(|this, _, _, _| {
                                let cue = this.draft.lock().sound_id.clone();
                                this.state.lock().play_sound(&cue);
                            }))
                            .child(fluent_icon("play", 12.0, t.text_primary)),
                    ),
            )
            // Split body: Left step list + Right step inspector
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .gap(px(12.0))
                    // Left column: Add Step + step reorder toolbar + list
                    .child(
                        div()
                            .w(px(260.0))
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(
                                        fluent_btn(t, true)
                                            .id("cte-add-step")
                                            .relative()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let opts = vec![
                                                        DropdownOption::simple("start_mic", "Start Microphone Capture", false),
                                                        DropdownOption::simple("start_spk", "Start System Audio Capture", false),
                                                        DropdownOption::simple("stop_cap", "Stop Capture", false),
                                                        DropdownOption::simple("toggle_ov", "Toggle Subtitle Overlay", false),
                                                        DropdownOption::simple("clear_sub", "Clear Live Subtitles", false),
                                                        DropdownOption::simple("copy_orig", "Copy Latest Original Text", false),
                                                        DropdownOption::simple("copy_tl", "Copy Latest Translation", false),
                                                        DropdownOption::simple("speak_tl", "Speak Latest Translation (TTS)", false),
                                                        DropdownOption::simple("switch_asr", "Switch ASR Profile...", false),
                                                        DropdownOption::simple("switch_tl", "Switch Translator...", false),
                                                        DropdownOption::simple("delay", "Wait / Delay (ms)", false),
                                                        DropdownOption::simple("shell", "Run Shell Command", false),
                                                    ];
                                                    let dr = this.draft.clone();
                                                    let st = this.state.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                240.0,
                                                            ),
                                                            width: 240.0,
                                                            max_height: 320.0,
                                                            searchable: true,
                                                            options: opts,
                                                            on_select: Arc::new(move |kind| {
                                                                let step = match kind.as_str() {
                                                                    "start_mic" => CustomTaskStep::StartMicCapture,
                                                                    "start_spk" => CustomTaskStep::StartSpeakerCapture,
                                                                    "stop_cap" => CustomTaskStep::StopCapture,
                                                                    "toggle_ov" => CustomTaskStep::ToggleOverlay,
                                                                    "clear_sub" => CustomTaskStep::ClearSubtitles,
                                                                    "copy_orig" => CustomTaskStep::CopyLatestOriginal,
                                                                    "copy_tl" => CustomTaskStep::CopyLatestTranslated,
                                                                    "speak_tl" => CustomTaskStep::SpeakLatestTranslated,
                                                                    "switch_asr" => CustomTaskStep::SwitchAsrProfile {
                                                                        profile_id: String::new(),
                                                                    },
                                                                    "switch_tl" => CustomTaskStep::SwitchTranslatorProfile {
                                                                        profile_id: String::new(),
                                                                    },
                                                                    "delay" => CustomTaskStep::DelayMs { ms: 500 },
                                                                    _ => CustomTaskStep::RunShellCommand {
                                                                        command: String::new(),
                                                                    },
                                                                };
                                                                dr.lock().steps.push(step);
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child(trigger_bounds_tracker())
                                            .child("Add Step"),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "cte-step-dup",
                                            "copy",
                                            false,
                                            ActionGuard::check(sel_idx.is_some(), "Duplicate step", "Select a step first"),
                                            cx.listener(|this, _, _, cx| {
                                                if let Some(i) = this.selected_step {
                                                    let mut g = this.draft.lock();
                                                    if let Some(st_copy) = g.steps.get(i).cloned() {
                                                        g.steps.insert(i + 1, st_copy);
                                                        this.selected_step = Some(i + 1);
                                                    }
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(28.0))
                                        .h(px(28.0)),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "cte-step-up",
                                            "arrow-up",
                                            false,
                                            ActionGuard::check(
                                                sel_idx.map(|i| i > 0).unwrap_or(false),
                                                "Move step up",
                                                "Select a step below the first row",
                                            ),
                                            cx.listener(|this, _, _, cx| {
                                                if let Some(i) = this.selected_step {
                                                    if i > 0 {
                                                        this.draft.lock().steps.swap(i, i - 1);
                                                        this.selected_step = Some(i - 1);
                                                        cx.notify();
                                                    }
                                                }
                                            }),
                                        )
                                        .w(px(28.0))
                                        .h(px(28.0)),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "cte-step-dn",
                                            "arrow-down",
                                            false,
                                            ActionGuard::check(
                                                sel_idx.map(|i| i + 1 < steps_len).unwrap_or(false),
                                                "Move step down",
                                                "Already at the last step",
                                            ),
                                            cx.listener(|this, _, _, cx| {
                                                if let Some(i) = this.selected_step {
                                                    let mut g = this.draft.lock();
                                                    if i + 1 < g.steps.len() {
                                                        g.steps.swap(i, i + 1);
                                                        this.selected_step = Some(i + 1);
                                                    }
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(28.0))
                                        .h(px(28.0)),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "cte-step-del",
                                            "trash",
                                            false,
                                            ActionGuard::check(sel_idx.is_some(), "Delete step", "Select a step first"),
                                            cx.listener(|this, _, _, cx| {
                                                if let Some(i) = this.selected_step {
                                                    let mut g = this.draft.lock();
                                                    if i < g.steps.len() {
                                                        g.steps.remove(i);
                                                        this.selected_step = if g.steps.is_empty() {
                                                            None
                                                        } else {
                                                            Some(i.min(g.steps.len() - 1))
                                                        };
                                                    }
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(28.0))
                                        .h(px(28.0)),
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
                                            .id("cte-steps-scroll")
                                            .track_scroll(&self.steps_scroll)
                                            .size_full()
                                            .overflow_y_scroll()
                                            .child(step_rows),
                                    )
                                    .child(fluent_v_scrollbar(t, &self.steps_scroll)),
                            ),
                    )
                    // Right column: Step Inspector
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .rounded(px(6.0))
                            .bg(t.bg_card)
                            .border_1()
                            .border_color(t.border_subtle)
                            .p(px(16.0))
                            .child(inspector),
                    ),
            )
            // Footer: Test Run (left) | Cancel + Save Task (right)
            .child(
                div()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        fluent_btn(t, false)
                            .id("cte-test-run")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let name = this.name_input.read(cx).value().trim().to_string();
                                let mut task = this.draft.lock().clone();
                                if !name.is_empty() {
                                    task.name = name;
                                }
                                let tid = task.id.clone();
                                {
                                    let mut s = this.state.lock();
                                    if let Some(pos) = s.custom_tasks.iter().position(|x| x.id == tid) {
                                        s.custom_tasks[pos] = task;
                                    } else {
                                        s.custom_tasks.push(task);
                                    }
                                    s.save_all();
                                    let _ = s.ui_tx.send(UiEvent::RunCustomTask(tid));
                                }
                            }))
                            .child(fluent_icon("play", 12.0, t.text_primary))
                            .child("Test Run"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                fluent_btn(t, false)
                                    .id("cte-cancel")
                                    .on_click(|_, win, _| win.remove_window())
                                    .child("Cancel"),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("cte-save")
                                    .on_click(cx.listener(|this, _, win, cx| {
                                        let name = this.name_input.read(cx).value().trim().to_string();
                                        let desc = this.desc_input.read(cx).value().trim().to_string();
                                        let mut final_task = this.draft.lock().clone();
                                        final_task.name = if name.is_empty() {
                                            if final_task.name.is_empty() {
                                                "Untitled Custom Task".into()
                                            } else {
                                                final_task.name
                                            }
                                        } else {
                                            name
                                        };
                                        final_task.description = desc;
                                        {
                                            let mut s = this.state.lock();
                                            if let Some(pos) =
                                                s.custom_tasks.iter().position(|x| x.id == final_task.id)
                                            {
                                                s.custom_tasks[pos] = final_task;
                                            } else {
                                                s.custom_tasks.push(final_task);
                                            }
                                            s.save_all();
                                            s.notify_ui();
                                        }
                                        win.remove_window();
                                    }))
                                    .child("Save Task"),
                            ),
                    ),
            )
    }
}

// ---------------------------------------------------------------------------
// 4. DEDICATED SHAREX-STYLE OVERLAY TOOLBAR ITEM EDITOR MODAL WINDOW
// ---------------------------------------------------------------------------
pub struct ToolbarItemEditorWindow {
    state: Arc<Mutex<AppState>>,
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
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(format!("Edit Toolbar Item — {}", item.label).into()),
                ..Default::default()
            }),
            show: true,
            focus: true,
            is_movable: true,
            is_resizable: true,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            st.lock().toolbar_editor_win = Some(window.window_handle());
            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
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
        let (theme_mode, mica, item_opt, custom_tasks) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.overlay_toolbar
                    .iter()
                    .find(|i| i.id == self.item_id)
                    .cloned(),
                s.custom_tasks.clone(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        for inp in [&self.label_input, &self.bg_input, &self.fg_input] {
            inp.update(cx, |i, _| i.set_theme_mode(theme_mode));
        }

        let Some(item) = item_opt else {
            return div().size_full().bg(t.bg_window);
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

        div()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(t.bg_window)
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
            )
    }
}

fn editor_row(t: FluentTheme, label: &str, control: impl IntoElement) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .w(px(145.0))
                .flex_shrink_0()
                .text_xs()
                .text_color(t.text_secondary)
                .child(label.to_string()),
        )
        .child(div().flex_1().min_w(px(0.0)).child(control))
}
