use crate::pages::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;
use crate::task_editor_window::ToolbarItemEditorWindow;
use st_core::{OverlayToolbarAction, OverlayToolbarItem};

// ---------------------------------------------------------------------------
// OVERLAY TOOLBAR CUSTOMIZER (Images #5 & #6: Live Preview + Item Table + Modal)
// ---------------------------------------------------------------------------
pub fn render_overlay_toolbar_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (items, editing_id, modal_tab, capture_mode) = {
        let s = app.state.lock();
        (
            s.overlay_toolbar.clone(),
            s.editing_toolbar_item_id.clone(),
            s.editing_toolbar_modal_tab,
            s.config.capture_mode,
        )
    };

    // Live Preview Bar with crisp horizontal divider between rows
    let mut preview_box = div()
        .rounded(px(6.0))
        .bg(rgb(0x18181a))
        .border_1()
        .border_color(t.border_subtle)
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(6.0));
    let mut rendered_preview_rows = 0usize;
    for row_num in 1u8..=4u8 {
        let row_items: Vec<&OverlayToolbarItem> = items
            .iter()
            .filter(|i| i.enabled && i.row == row_num)
            .collect();
        if row_items.is_empty() {
            continue;
        }
        if rendered_preview_rows > 0 {
            preview_box = preview_box.child(fluent_divider(t));
        }
        rendered_preview_rows += 1;
        let mut r = div().flex().items_center().gap(px(5.0));
        for it in row_items {
            match it.action {
                OverlayToolbarAction::FlexibleSpacer => {
                    r = r.child(div().flex_1());
                }
                OverlayToolbarAction::DividerLine => {
                    r = r.child(div().w(px(1.0)).h(px(18.0)).bg(t.border_control));
                }
                OverlayToolbarAction::AudioDevice => {
                    r = r.child(
                        combo_trigger_with_leading(
                            t,
                            Some(fluent_icon("mic", 12.0, t.accent).into_any_element()),
                            "Default Mic",
                            false,
                        )
                        .w(px(116.0))
                        .h(px(26.0))
                        .px(px(6.0)),
                    );
                }
                OverlayToolbarAction::SourceLanguage => {
                    r = r.child(
                        combo_trigger_with_flag(t, Some("auto"), "AUTO", false)
                            .w(px(86.0))
                            .h(px(26.0))
                            .px(px(6.0)),
                    );
                }
                OverlayToolbarAction::TargetLanguage => {
                    r = r.child(
                        combo_trigger_with_flag(t, Some("en"), "EN", false)
                            .w(px(86.0))
                            .h(px(26.0))
                            .px(px(6.0)),
                    );
                }
                _ => {
                    let is_primary = matches!(it.action, OverlayToolbarAction::RunTask);
                    let is_mode_sel = matches!(
                        (&it.action, capture_mode),
                        (
                            OverlayToolbarAction::RecordMic,
                            st_core::AudioCaptureMode::Microphone
                        ) | (
                            OverlayToolbarAction::RecordSpeaker,
                            st_core::AudioCaptureMode::SystemLoopback
                        ) | (
                            OverlayToolbarAction::RecordBoth,
                            st_core::AudioCaptureMode::Both
                        )
                    );
                    let bg = if !it.bg_color_hex.is_empty() {
                        parse_hex_color(&it.bg_color_hex, t.bg_control)
                    } else if is_primary || is_mode_sel {
                        t.accent
                    } else {
                        t.bg_control
                    };
                    let fg = if is_primary || is_mode_sel {
                        t.accent_text
                    } else {
                        t.text_primary
                    };
                    r = r.child(
                        div()
                            .h(px(26.0))
                            .px(if it.show_text { px(8.0) } else { px(6.0) })
                            .when(it.expand, |d| d.flex_1())
                            .rounded(px(4.0))
                            .bg(bg)
                            .border_1()
                            .border_color(t.border_control)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(5.0))
                            .child(fluent_icon(&it.icon, 13.0, fg))
                            .when(it.show_text, |d| {
                                d.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(fg)
                                        .child(it.label.clone()),
                                )
                            }),
                    );
                }
            }
        }
        preview_box = preview_box.child(r);
    }

    // Editable Items Table with clear Row Group Dividers (Row 1 / Row 2 / Row 3 / Row 4)
    let mut rows = div().flex().flex_col();
    let total_len = items.len();
    let mut last_row_num: Option<u8> = None;
    for (idx, it) in items.iter().enumerate() {
        if last_row_num != Some(it.row) {
            last_row_num = Some(it.row);
            rows = rows.child(
                div()
                    .px(px(10.0))
                    .py(px(5.0))
                    .bg(t.bg_control)
                    .border_b_1()
                    .border_color(t.border_control)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.accent)
                            .child(format!("ROW {}", it.row)),
                    )
                    .child(
                        div()
                            .locate(app, t, "toolbar-buttons")
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child("Items assigned to this toolbar row"),
                    ),
            );
        }
        let id_edit = it.id.clone();
        rows = rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_xs()
                .child(
                    div()
                        .id(SharedString::from(format!("otb-on-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                x.enabled = !x.enabled;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, it.enabled, "")),
                )
                .child(
                    div()
                        .w(px(24.0))
                        .child(fluent_icon(&it.icon, 14.0, t.text_secondary)),
                )
                .child(
                    div()
                        .w(px(150.0))
                        .text_color(t.text_primary)
                        .child(it.label.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(t.text_secondary)
                        .child(it.action.label()),
                )
                .child({
                    let cur_row = it.row;
                    combo_trigger(t, format!("Row {cur_row}"), false)
                        .id(SharedString::from(format!("otb-row-{idx}")))
                        .w(px(82.0))
                        .h(px(24.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let opts = (1u8..=4u8)
                                    .map(|r| {
                                        DropdownOption::simple(
                                            r.to_string(),
                                            format!("Row {r}"),
                                            r == cur_row,
                                        )
                                    })
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            110.0,
                                        ),
                                        width: 110.0,
                                        max_height: 160.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            if let Ok(r) = val.parse::<u8>() {
                                                let mut s = st_cb.lock();
                                                if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                                    x.row = r.clamp(1, 4);
                                                }
                                                s.overlay_toolbar.sort_by_key(|x| x.row);
                                                s.save_all();
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        )
                })
                .child(
                    div()
                        .id(SharedString::from(format!("otb-txt-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                x.show_text = !x.show_text;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, it.show_text, "Text")),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("otb-exp-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                x.expand = !x.expand;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, it.expand, "Expand")),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-up-{idx}")),
                        "arrow-up",
                        false,
                        ActionGuard::check(
                            idx > 0 || it.row > 1,
                            "Move item up (promotes to previous row when crossing row boundary)",
                            "Already first item in Row 1",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if idx < s.overlay_toolbar.len() {
                                let cur_row = s.overlay_toolbar[idx].row;
                                if idx > 0 && s.overlay_toolbar[idx - 1].row == cur_row {
                                    s.overlay_toolbar.swap(idx, idx - 1);
                                } else if cur_row > 1 {
                                    // Crossing top boundary of this row -> promote cleanly to end of previous row
                                    let mut item = s.overlay_toolbar.remove(idx);
                                    item.row = cur_row - 1;
                                    let insert_at = s
                                        .overlay_toolbar
                                        .iter()
                                        .rposition(|x| x.row <= item.row)
                                        .map(|p| p + 1)
                                        .unwrap_or(0);
                                    s.overlay_toolbar.insert(insert_at, item);
                                }
                                s.save_all();
                            }
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-dn-{idx}")),
                        "arrow-down",
                        false,
                        ActionGuard::check(
                            idx + 1 < total_len || it.row < 4,
                            "Move item down (demotes to next row when crossing row boundary)",
                            "Already last item in Row 4",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if idx < s.overlay_toolbar.len() {
                                let cur_row = s.overlay_toolbar[idx].row;
                                if idx + 1 < s.overlay_toolbar.len()
                                    && s.overlay_toolbar[idx + 1].row == cur_row
                                {
                                    s.overlay_toolbar.swap(idx, idx + 1);
                                } else if cur_row < 4 {
                                    // Crossing bottom boundary of this row -> demote cleanly to start of next row
                                    let mut item = s.overlay_toolbar.remove(idx);
                                    item.row = cur_row + 1;
                                    let insert_at = s
                                        .overlay_toolbar
                                        .iter()
                                        .position(|x| x.row >= item.row)
                                        .unwrap_or(s.overlay_toolbar.len());
                                    s.overlay_toolbar.insert(insert_at, item);
                                }
                                s.save_all();
                            }
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-ed-{idx}")),
                        "edit",
                        false,
                        ActionGuard::ready(
                            "Open item editor modal (action, row, colors, workflow)",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            ToolbarItemEditorWindow::open(this.state.clone(), id_edit.clone(), cx);
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-del-{idx}")),
                        "trash",
                        false,
                        ActionGuard::check(
                            total_len > 1,
                            "Remove item from overlay toolbar",
                            "Cannot remove the last toolbar item",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if idx < s.overlay_toolbar.len() && s.overlay_toolbar.len() > 1 {
                                s.overlay_toolbar.remove(idx);
                                s.save_all();
                            }
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                ),
        );
    }
    let _ = (editing_id, modal_tab);

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(settings_page_header(
            t,
            "Overlay Window Toolbar",
            "Customize floating Subtitle Overlay toolbar buttons: reorder, toggle visibility, assign rows (1-4), or click Edit to open the item editor window.",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, true)
                        .id("otb-add-new")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let new_id = {
                                let mut s = this.state.lock();
                                let n = s.overlay_toolbar.len() + 1;
                                let id = format!("tb-custom-{n}");
                                s.overlay_toolbar.push(OverlayToolbarItem {
                                    id: id.clone(),
                                    enabled: true,
                                    icon: "copy".into(),
                                    label: "Copy Original".into(),
                                    action: OverlayToolbarAction::CopyOriginal,
                                    row: 1,
                                    show_text: false,
                                    expand: false,
                                    bg_color_hex: String::new(),
                                    fg_color_hex: String::new(),
                                    workflow: Default::default(),
                                });
                                s.save_all();
                                id
                            };
                            ToolbarItemEditorWindow::open(this.state.clone(), new_id, cx);
                            cx.notify();
                        }))
                        .child("+ Add Item"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("otb-go-tasks")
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
                        .id("otb-reset")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().request_confirm(
                                "Reset Overlay Toolbar?",
                                "Restore the floating overlay toolbar buttons and order back to default layout?",
                                "Reset Toolbar",
                                true,
                                |s| {
                                    s.overlay_toolbar = OverlayToolbarItem::default_toolbar();
                                    s.save_all();
                                    s.set_notice(InfoSeverity::Info, "Reset overlay toolbar to defaults.");
                                },
                            );
                            cx.notify();
                        }))
                        .child("Reset"),
                ),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(section_label(t, "LIVE PREVIEW"))
                .child(preview_box),
        )
        .child(
            group_box(t)
                .p(px(0.0))
                .overflow_hidden()
                .child(rows),
        )
}
