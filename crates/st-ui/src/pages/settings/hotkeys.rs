use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;

pub(super) fn render_hotkeys(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (hk, custom_tasks, selected_id, recording_id, page, hotkeys_sort) = {
        let mut s = app.state.lock();
        if s.config.shortcuts.entries.is_empty() {
            s.config.shortcuts.entries = st_core::HotkeyTaskEntry::default_entries();
        }
        if s.selected_hotkey_id
            .as_ref()
            .map(|id| !s.config.shortcuts.entries.iter().any(|e| &e.id == id))
            .unwrap_or(true)
        {
            s.selected_hotkey_id = s.config.shortcuts.entries.first().map(|e| e.id.clone());
        }
        (
            s.config.shortcuts.clone(),
            s.custom_tasks.clone(),
            s.selected_hotkey_id.clone(),
            s.recording_hotkey_id.clone(),
            s.hotkeys_page,
            s.table_sorts.get("hotkeys").copied(),
        )
    };

    let entries = hk.entries.clone();
    let total_entries = entries.len();
    let active_count = entries
        .iter()
        .filter(|e| e.enabled && !e.hotkey.trim().is_empty())
        .count();
    let selected_idx = selected_id
        .as_ref()
        .and_then(|id| entries.iter().position(|e| &e.id == id));
    let has_sel = selected_idx.is_some();
    let can_move_up = selected_idx.map(|i| i > 0).unwrap_or(false);
    let can_move_dn = selected_idx.map(|i| i + 1 < total_entries).unwrap_or(false);

    let mut display_entries = entries.clone();
    if let Some((col, asc)) = hotkeys_sort {
        let task_label = |e: &st_core::HotkeyTaskEntry| {
            st_core::resolve_hotkey_task_meta(&e.task_id, &custom_tasks).0
        };
        let action_label = |e: &st_core::HotkeyTaskEntry| {
            if e.description.trim().is_empty() {
                task_label(e)
            } else {
                e.description.clone()
            }
        };
        display_entries.sort_by(|a, b| {
            let ord = match col {
                0 => b.enabled.cmp(&a.enabled),
                1 => crate::columns::cmp_ci(&task_label(a), &task_label(b)),
                2 => crate::columns::cmp_ci(&action_label(a), &action_label(b)),
                3 => crate::columns::cmp_ci(&a.effective_ipc_display(), &b.effective_ipc_display()),
                4 => a
                    .hotkey
                    .trim()
                    .is_empty()
                    .cmp(&b.hotkey.trim().is_empty())
                    .then_with(|| crate::columns::cmp_ci(&a.hotkey, &b.hotkey)),
                5 => a.delay_ms.cmp(&b.delay_ms),
                _ => std::cmp::Ordering::Equal,
            };
            crate::columns::apply_sort_dir(ord, asc)
                .then_with(|| crate::columns::cmp_ci(&a.id, &b.id))
        });
    }

    let per_page = 10usize;
    let total_pages = total_entries.div_ceil(per_page).max(1);
    let safe_page = page.min(total_pages - 1);
    let start_i = safe_page * per_page;
    let end_i = (start_i + per_page).min(total_entries);

    let os_label = if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Desktop"
    };

    let defaults = st_core::HotkeyTaskEntry::default_entries();
    let hotkeys_cols = app.columns.table(
        "hotkeys",
        2,
        [
            (28., 24.),
            (200., 140.),
            (0., 110.),
            (100., 65.),
            (222., 195.),
            (88., 78.),
            (26., 26.),
        ],
    );
    let mut rows = div().flex().flex_col();
    for (rel_idx, entry) in display_entries[start_i..end_i].iter().enumerate() {
        let abs_idx = start_i + rel_idx;
        let original = defaults
            .iter()
            .find(|d| d.id == entry.id && d.task_id == entry.task_id)
            .map(|d| d.hotkey.clone())
            .unwrap_or_default();
        let changed = !original.is_empty() && entry.hotkey != original;
        let reset_id = entry.id.clone();
        let is_selected = selected_id.as_deref() == Some(entry.id.as_str());
        let is_recording = recording_id.as_deref() == Some(entry.id.as_str());
        let (resolved_lbl, resolved_ico) =
            st_core::resolve_hotkey_task_meta(&entry.task_id, &custom_tasks);
        let action_text = if entry.description.trim().is_empty() {
            resolved_lbl.clone()
        } else {
            entry.description.clone()
        };
        let icon_name = if entry.icon.is_empty() {
            resolved_ico
        } else {
            entry.icon.clone()
        };

        let mut task_opts: Vec<DropdownOption> = st_core::builtin_hotkey_tasks()
            .into_iter()
            .map(|(tid, lbl, ico)| DropdownOption::with_icon(tid, lbl, ico, entry.task_id == tid))
            .collect();
        for ct in &custom_tasks {
            let cid = format!("custom:{}", ct.id);
            task_opts.push(DropdownOption::with_icon(
                cid.clone(),
                format!("Custom: {}", ct.name),
                "star",
                entry.task_id == cid,
            ));
        }

        let eid_sel = entry.id.clone();
        let eid_on = entry.id.clone();
        let eid_task = entry.id.clone();
        let eid_edit = entry.id.clone();
        let eid_ipc = entry.effective_ipc_cli_name();
        let eid_rec = entry.id.clone();
        let eid_clr = entry.id.clone();
        let eid_up = entry.id.clone();
        let eid_dn = entry.id.clone();
        let eid_del = entry.id.clone();
        let ct_for_cb = custom_tasks.clone();

        rows = rows.child(
            div()
                .id(SharedString::from(format!("hk-row-{abs_idx}")))
                .relative()
                .px(px(10.0))
                .py(px(7.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(is_selected, |d| d.bg(t.bg_control))
                .when(!is_selected, |d| d.hover(move |s| s.bg(rgba(0xffffff06))))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().selected_hotkey_id = Some(eid_sel.clone());
                        cx.notify();
                    }),
                )
                .when(is_selected, |d| {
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
                // On checkbox
                .child(
                    div()
                        .w(hotkeys_cols.width(0)).flex_shrink_0()
                        .flex_shrink_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id(SharedString::from(format!("hk-on-{abs_idx}")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(e) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter_mut()
                                        .find(|x| x.id == eid_on)
                                    {
                                        e.enabled = !e.enabled;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, entry.enabled, "")),
                        ),
                )
                // Task icon + ComboBox + Edit pencil (strictly clipped so long labels never overlap Action)
                .child(
                    div()
                        .w(hotkeys_cols.width(1)).flex_shrink_0()
                        .flex_shrink_0()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(fluent_icon(&icon_name, 14.0, t.text_secondary))
                        .child(
                            combo_trigger(t, resolved_lbl.clone(), false)
                                .id(SharedString::from(format!("hk-task-cb-{abs_idx}")))
                                .flex_1()
                                .min_w(px(0.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        let target_id = eid_task.clone();
                                        let cts = ct_for_cb.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    260.0,
                                                ),
                                                width: 260.0,
                                                max_height: 300.0,
                                                searchable: true,
                                                options: task_opts.clone(),
                                                on_select: Arc::new(move |chosen| {
                                                    let (_, ico) = st_core::resolve_hotkey_task_meta(
                                                        &chosen, &cts,
                                                    );
                                                    let mut s = st_cb.lock();
                                                    if let Some(e) = s
                                                        .config
                                                        .shortcuts
                                                        .entries
                                                        .iter_mut()
                                                        .find(|x| x.id == target_id)
                                                    {
                                                        e.task_id = chosen;
                                                        e.icon = ico;
                                                    }
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                SharedString::from(format!("hk-pencil-{abs_idx}")),
                                "edit",
                                false,
                                ActionGuard::ready("Open Task Settings window for this hotkey"),
                                cx.listener(move |this, _, _, cx| {
                                    crate::task_editor_window::HotkeyTaskEditorWindow::open(
                                        this.state.clone(),
                                        Some(eid_edit.clone()),
                                        cx,
                                    );
                                }),
                            )
                            .flex_shrink_0()
                            .w(px(26.0))
                            .h(px(26.0)),
                        ),
                )
                // Action summary
                .child(
                    hotkeys_cols.cell(2)
                        .overflow_hidden()
                        .text_xs()
                        .text_color(t.text_primary)
                        .whitespace_nowrap()
                        .child(action_text),
                )
                // IPC Name box
                .child(
                    div()
                        .id(SharedString::from(format!("hk-ipc-{abs_idx}")))
                        .w(hotkeys_cols.width(3)).flex_shrink_0()
                        .flex_shrink_0()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(4.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(move |s| s.border_color(t.border_control))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                "stctl --action {eid_ipc}"
                            )));
                            this.state.lock().set_notice(
                                InfoSeverity::Info,
                                format!("Copied `stctl --action {eid_ipc}` to clipboard."),
                            );
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(if entry.ipc_name.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(entry.effective_ipc_display()),
                        ),
                )
                // Hotkey box + Record + Clear
                .child(
                    div()
                        .w(hotkeys_cols.width(4)).flex_shrink_0()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex_1()
                                .h(px(28.0))
                                .px(px(8.0))
                                .rounded(px(4.0))
                                .bg(t.bg_input)
                                .border_1()
                                .border_color(if is_recording {
                                    t.accent
                                } else {
                                    t.border_control
                                })
                                .flex()
                                .items_center()
                                .text_xs()
                                .text_color(if is_recording {
                                    t.accent
                                } else if entry.hotkey.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(if is_recording {
                                    "Press keys...".into()
                                } else if entry.hotkey.is_empty() {
                                    "None".into()
                                } else {
                                    entry.hotkey.clone()
                                }),
                        )
                        .child(
                            fluent_btn(t, is_recording)
                                .id(SharedString::from(format!("hk-rec-{abs_idx}")))
                                .debug_selector(move || format!("hk-rec-{abs_idx}"))
                                .h(px(28.0))
                                .px(px(8.0))
                                .on_click(cx.listener(move |this, _, win, cx| {
                                    let mut s = this.state.lock();
                                    if s.recording_hotkey_id.as_deref() == Some(eid_rec.as_str()) {
                                        s.recording_hotkey_id = None;
                                    } else {
                                        s.recording_hotkey_id = Some(eid_rec.clone());
                                        s.selected_hotkey_id = Some(eid_rec.clone());
                                    }
                                    drop(s);
                                    win.focus(&this.recorder_focus, cx);
                                    cx.stop_propagation();
                                    cx.notify();
                                }))
                                .child(if is_recording { "Stop" } else { "Record" }),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!("hk-clr-{abs_idx}")))
                                .w(px(26.0))
                                .h(px(28.0))
                                .px(px(0.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(e) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter_mut()
                                        .find(|x| x.id == eid_clr)
                                    {
                                        e.hotkey.clear();
                                    }
                                    if s.recording_hotkey_id.as_deref() == Some(eid_clr.as_str()) {
                                        s.recording_hotkey_id = None;
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_icon("clear", 12.0, t.text_secondary)),
                        )
                        .when(changed, |d| d.child(
                            guarded_icon_btn(t, SharedString::from(format!("hk-restore-{abs_idx}")), "refresh", false,
                                ActionGuard::ready(format!("Restore default shortcut ({original})")),
                                cx.listener(move |this, _, _, cx| {
                                    let key = original.clone();
                                    let id = reset_id.clone();
                                    let mut s = this.state.lock();
                                    s.recording_hotkey_id = None;
                                    s.request_confirm(
                                        "Restore default shortcut?",
                                        format!("Set this shortcut to {key}? Other shortcuts and task settings will stay unchanged."),
                                        "Restore", false, move |s| {
                                            if let Some(row) = s.config.shortcuts.entries.iter_mut().find(|r| r.id == id) {
                                                row.hotkey.clone_from(&key);
                                                s.save_all();
                                            }
                                        });
                                    drop(s);
                                    cx.notify();
                                })
                            ).w(px(26.)).h(px(28.))
                        )),
                )
                // Delay (ms) stepper
                .child(
                    div()
                        .w(hotkeys_cols.width(5)).flex_shrink_0()
                        .flex_shrink_0()
                        .h(px(28.0))
                        .px(px(6.0))
                        .rounded(px(4.0))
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
                                .child(entry.delay_ms.to_string()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("hk-dup-{abs_idx}")))
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(3.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(t.bg_control_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(e) = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .iter_mut()
                                                .find(|x| x.id == eid_up)
                                            {
                                                e.delay_ms = (e.delay_ms + 100).min(30_000);
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("arrow-up", 10.0, t.text_secondary)),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("hk-ddn-{abs_idx}")))
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(3.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(t.bg_control_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(e) = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .iter_mut()
                                                .find(|x| x.id == eid_dn)
                                            {
                                                e.delay_ms = e.delay_ms.saturating_sub(100);
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("arrow-down", 10.0, t.text_secondary)),
                                ),
                        ),
                )
                // Row Trash icon
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("hk-trash-{abs_idx}")),
                        "trash",
                        false,
                        ActionGuard::ready("Remove this hotkey row"),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            let Some(entry) = s
                                .config
                                .shortcuts
                                .entries
                                .iter()
                                .find(|e| e.id == eid_del)
                                .cloned()
                            else {
                                return;
                            };
                            let (lbl, _) = st_core::resolve_hotkey_task_meta(
                                &entry.task_id,
                                &s.custom_tasks,
                            );
                            let disp_name = if entry.description.trim().is_empty() {
                                lbl
                            } else {
                                entry.description.clone()
                            };
                            let hk_str = if entry.hotkey.trim().is_empty() {
                                "unbound".to_string()
                            } else {
                                entry.hotkey.clone()
                            };
                            let tid = eid_del.clone();
                            s.request_confirm(
                                "Remove Hotkey?",
                                format!("Are you sure you want to remove '{disp_name}' ({hk_str})?"),
                                "Remove",
                                true,
                                move |s| {
                                    s.config.shortcuts.entries.retain(|e| e.id != tid);
                                    s.selected_hotkey_id = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .first()
                                        .map(|e| e.id.clone());
                                    s.save_all();
                                },
                            );
                            cx.notify();
                        }),
                    )
                    .w(hotkeys_cols.width(6)).flex_shrink_0()
                    .h(px(26.0)),
                ),
        );
    }

    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Header info card (Image #5)
        .child(
            group_box(t)
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .max_w(px(640.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("keyboard", 15.0, t.text_primary))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("Global Hotkeys ({os_label})")),
                                ),
                        )
                        .child(
                            div().locate(app,t,"keyboard-shortcuts")
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("System-wide shortcuts work in the background — even when Speech Translate is minimized or behind other apps. Enable any shortcut below to trigger capture, overlay, or custom tasks from anywhere. You can also trigger tasks from scripts or launchers with `stctl --action <name>`."),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!("{active_count} shortcuts selected · {}", if hk.enabled { "Global shortcuts on" } else { "Global shortcuts off" })),
                        ),
                )
                .child(
                    div()
                        .id("hk-enable")
                        .flex_shrink_0()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.shortcuts.enabled = !s.config.shortcuts.enabled;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, hk.enabled)),
                ),
        )
        // Action Toolbar (Image #5: + Add | Remove | Edit | Duplicate | ^ | v   ...   ☆ Custom Tasks | Reset)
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
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, false)
                                .id("hk-btn-add")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::task_editor_window::HotkeyTaskEditorWindow::open(
                                        this.state.clone(),
                                        None,
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("plus", 12.0, t.text_primary))
                                .child("Add"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hk-btn-remove",
                                false,
                                ActionGuard::check(
                                    has_sel,
                                    "Remove the selected hotkey row",
                                    "Select a hotkey row first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let Some(id) = s.selected_hotkey_id.clone() else {
                                        return;
                                    };
                                    let Some(entry) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter()
                                        .find(|e| e.id == id)
                                        .cloned()
                                    else {
                                        return;
                                    };
                                    let (lbl, _) = st_core::resolve_hotkey_task_meta(
                                        &entry.task_id,
                                        &s.custom_tasks,
                                    );
                                    let disp_name = if entry.description.trim().is_empty() {
                                        lbl
                                    } else {
                                        entry.description.clone()
                                    };
                                    let hk_str = if entry.hotkey.trim().is_empty() {
                                        "unbound".to_string()
                                    } else {
                                        entry.hotkey.clone()
                                    };
                                    s.request_confirm(
                                        "Remove Hotkey?",
                                        format!("Are you sure you want to remove '{disp_name}' ({hk_str})?"),
                                        "Remove",
                                        true,
                                        move |s| {
                                            s.config.shortcuts.entries.retain(|e| e.id != id);
                                            s.selected_hotkey_id = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .first()
                                                .map(|e| e.id.clone());
                                            s.save_all();
                                        },
                                    );
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("trash", 12.0, t.text_primary))
                            .child("Remove"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hk-btn-edit",
                                false,
                                ActionGuard::check(
                                    has_sel,
                                    "Open Task Settings window for the selected hotkey",
                                    "Select a hotkey row first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let sel = this.state.lock().selected_hotkey_id.clone();
                                    if let Some(id) = sel {
                                        crate::task_editor_window::HotkeyTaskEditorWindow::open(
                                            this.state.clone(),
                                            Some(id),
                                            cx,
                                        );
                                    }
                                }),
                            )
                            .child(fluent_icon("settings", 12.0, t.text_primary))
                            .child("Edit"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "hk-btn-dup",
                                false,
                                ActionGuard::check(
                                    has_sel,
                                    "Duplicate the selected hotkey row",
                                    "Select a hotkey row first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let Some(id) = s.selected_hotkey_id.clone() else {
                                        return;
                                    };
                                    let Some(entry) = s
                                        .config
                                        .shortcuts
                                        .entries
                                        .iter()
                                        .find(|e| e.id == id)
                                        .cloned()
                                    else {
                                        return;
                                    };
                                    let (lbl, _) = st_core::resolve_hotkey_task_meta(
                                        &entry.task_id,
                                        &s.custom_tasks,
                                    );
                                    let disp_name = if entry.description.trim().is_empty() {
                                        lbl
                                    } else {
                                        entry.description.clone()
                                    };
                                    s.request_confirm(
                                        "Duplicate Hotkey?",
                                        format!("Create a copy of '{disp_name}' so you can customize it independently?"),
                                        "Duplicate",
                                        false,
                                        move |s| {
                                            if let Some(pos) = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .iter()
                                                .position(|e| e.id == id)
                                            {
                                                let mut copy = s.config.shortcuts.entries[pos].clone();
                                                let n = s.config.shortcuts.entries.len() + 1;
                                                copy.id = format!("{}_{n}", copy.id);
                                                copy.hotkey.clear();
                                                copy.ipc_name.clear();
                                                let new_id = copy.id.clone();
                                                s.config.shortcuts.entries.insert(pos + 1, copy);
                                                s.selected_hotkey_id = Some(new_id);
                                                s.save_all();
                                            }
                                        },
                                    );
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("copy", 12.0, t.text_primary))
                            .child("Duplicate"),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "hk-btn-up",
                                "arrow-up",
                                false,
                                ActionGuard::check(
                                    can_move_up,
                                    "Move selected hotkey up",
                                    "Select a row below the first entry",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(id) = s.selected_hotkey_id.clone() {
                                        if let Some(pos) = s
                                            .config
                                            .shortcuts
                                            .entries
                                            .iter()
                                            .position(|e| e.id == id)
                                        {
                                            if pos > 0 {
                                                s.config.shortcuts.entries.swap(pos, pos - 1);
                                                s.save_all();
                                            }
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .w(px(30.0))
                            .h(px(30.0)),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "hk-btn-dn",
                                "arrow-down",
                                false,
                                ActionGuard::check(
                                    can_move_dn,
                                    "Move selected hotkey down",
                                    "Already on the last row",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    if let Some(id) = s.selected_hotkey_id.clone() {
                                        if let Some(pos) = s
                                            .config
                                            .shortcuts
                                            .entries
                                            .iter()
                                            .position(|e| e.id == id)
                                        {
                                            if pos + 1 < s.config.shortcuts.entries.len() {
                                                s.config.shortcuts.entries.swap(pos, pos + 1);
                                                s.save_all();
                                            }
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .w(px(30.0))
                            .h(px(30.0)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, false)
                                .id("hk-btn-custom-tasks")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::task_editor_window::CustomTasksManagerWindow::open(
                                        this.state.clone(),
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("star", 13.0, t.accent))
                                .child("Custom Tasks"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("hk-btn-reset")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.lock().request_confirm(
                                        "Reset Global Hotkeys?",
                                        "Replace all hotkey rows (including custom bindings) with the default disabled hotkey list?",
                                        "Reset Hotkeys",
                                        true,
                                        |s| {
                                            s.recording_hotkey_id = None;
                                            s.hotkeys_page = 0;
                                            s.config.shortcuts.entries =
                                                st_core::HotkeyTaskEntry::default_entries();
                                            s.selected_hotkey_id = s
                                                .config
                                                .shortcuts
                                                .entries
                                                .first()
                                                .map(|e| e.id.clone());
                                            s.save_all();
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                "Reset global hotkeys to default bindings.",
                                            );
                                        },
                                    );
                                    cx.notify();
                                }))
                                .child(fluent_icon("refresh", 12.0, t.text_primary))
                                .child("Reset all"),
                        ),
                ),
        )
        // Full Hotkeys Table (Image #5)
        .child(
            div()
                .min_w(px(860.0))
                .rounded(px(6.0))
                .bg(t.bg_card)
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_control)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .children(crate::columns::sortable_header(
                            &hotkeys_cols,
                            "hotkeys",
                            t,
                            hotkeys_sort,
                            [
                                ("On", true),
                                ("Task", true),
                                ("Action", true),
                                ("IPC Name", true),
                                ("Hotkey", true),
                                ("Delay (ms)", true),
                                ("", false),
                            ],
                            |s| s.hotkeys_page = 0,
                            cx,
                        )),
                )
                .child(rows)
                .when(total_entries > per_page, |d| {
                    d.child(fluent_pagination_bar(
                        t,
                        "hk-tbl",
                        safe_page,
                        per_page,
                        total_entries,
                        cx.listener(|this, _, _, cx| {
                            this.state.lock().hotkeys_page = 0;
                            cx.notify();
                        }),
                        cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.hotkeys_page = s.hotkeys_page.saturating_sub(1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.hotkeys_page = (s.hotkeys_page + 1).min(total_pages - 1);
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().hotkeys_page = total_pages - 1;
                            cx.notify();
                        }),
                    ))
                }),
        )
        // Bottom Tip + Notify checkbox (Image #5)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Tip: Supports Ctrl, Alt, Shift, and Win/Super (e.g. ctrl+alt+r). Click an IPC Name to copy its CLI trigger `stctl --action <ipc-name>`."),
                )
                .child(
                    div()
                        .id("hk-notify-not-ready")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.shortcuts.notify_when_not_ready =
                                !s.config.shortcuts.notify_when_not_ready;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(
                            t,
                            hk.notify_when_not_ready,
                            "Notify when ASR or language is not ready",
                        )),
                ),
        )
}
