use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::platform::apply_fluent_window_backdrop;
use crate::state::{AppState, InfoSeverity};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{CustomTask, OverlayToolbarAction};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 1. DEDICATED SHAREX-STYLE CUSTOM TASK EDITOR MODAL WINDOW
// ---------------------------------------------------------------------------
pub struct CustomTaskEditorWindow {
    state: Arc<Mutex<AppState>>,
    draft: CustomTask,
    is_new: bool,
    active_tab: u8,
    name_input: Entity<FluentTextInput>,
    desc_input: Entity<FluentTextInput>,
    hotkey_input: Entity<FluentTextInput>,
    shell_input: Entity<FluentTextInput>,
}

impl CustomTaskEditorWindow {
    pub fn open(state: Arc<Mutex<AppState>>, task_id: Option<String>, cx: &mut App) {
        if let Some(existing) = state.lock().task_editor_win.take() {
            let _ = existing.update(cx, |_, win, _| win.remove_window());
        }

        let (draft, is_new) = {
            let s = state.lock();
            if let Some(id) = task_id {
                if let Some(found) = s.custom_tasks.iter().find(|t| t.id == id).cloned() {
                    (found, false)
                } else {
                    (Self::blank_task(s.custom_tasks.len() + 1), true)
                }
            } else {
                (Self::blank_task(s.custom_tasks.len() + 1), true)
            }
        };

        let bounds = Bounds::centered(None, size(px(680.0), px(500.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(
                    if is_new {
                        "New Custom Task Preset".into()
                    } else {
                        format!("Edit Custom Task — {}", draft.name).into()
                    },
                ),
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
            st.lock().task_editor_win = Some(window.window_handle());
            cx.new(|cx| {
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().task_editor_win = None;
                })
                .detach();

                let name_input = cx.new(|cx| {
                    FluentTextInput::new(draft.name.clone(), "Preset name (e.g. Japanese Stream Preset)...", false, cx)
                });
                let desc_input = cx.new(|cx| {
                    FluentTextInput::new(draft.description.clone(), "Short description of what this preset overrides...", false, cx)
                });
                let hotkey_input = cx.new(|cx| {
                    FluentTextInput::new(draft.hotkey.clone(), "Optional hotkey (e.g. Alt+Shift+1)", false, cx)
                });
                let shell_input = cx.new(|cx| {
                    FluentTextInput::new(
                        draft.after_workflow.custom_shell_command.clone(),
                        "Optional command to run after transcription...",
                        false,
                        cx,
                    )
                });

                CustomTaskEditorWindow {
                    state: st,
                    draft,
                    is_new,
                    active_tab: 0,
                    name_input,
                    desc_input,
                    hotkey_input,
                    shell_input,
                }
            })
        })
        .detach();
    }

    fn blank_task(n: usize) -> CustomTask {
        CustomTask {
            id: format!("custom-task-{n}"),
            name: format!("Custom Preset {n}"),
            description: String::new(),
            hotkey: String::new(),
            override_capture: false,
            capture_source: "speaker".into(),
            override_asr: false,
            asr_profile_id: String::new(),
            override_translator: false,
            translator_id: "web:google".into(),
            override_languages: false,
            source_language: "auto".into(),
            target_language: "en".into(),
            override_overlay_mode: false,
            overlay_mode: "bilingual".into(),
            steps: Vec::new(),
            after_workflow: Default::default(),
        }
    }
}

impl Render for CustomTaskEditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_mode, mica, asr_profiles, tl_entries, all_langs) = {
            let s = self.state.lock();
            (
                s.config.theme,
                s.config.enable_mica_backdrop,
                s.profiles.asr_profiles.clone(),
                s.translator_combobox_entries(),
                s.lang_cache.for_provider("default").to_vec(),
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_fluent_window_backdrop(window, t.is_dark, mica);

        for inp in [&self.name_input, &self.desc_input, &self.hotkey_input, &self.shell_input] {
            inp.update(cx, |i, _| i.set_theme_mode(theme_mode));
        }

        let nav_tab = |idx: u8, icon: &str, label: &str, cx: &mut Context<Self>| {
            let active = self.active_tab == idx;
            div()
                .id(SharedString::from(format!("cte-tab-{idx}")))
                .relative()
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .when(active, |d| d.bg(t.bg_control))
                .hover(move |s| s.bg(rgba(0xffffff0a)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tab = idx;
                    cx.notify();
                }))
                .child(fluent_icon(
                    icon,
                    14.0,
                    if active { t.text_primary } else { t.text_secondary },
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(if active { t.text_primary } else { t.text_secondary })
                        .child(label.to_string()),
                )
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(1.0))
                            .top(px(8.0))
                            .w(px(3.0))
                            .h(px(16.0))
                            .rounded(px(999.0))
                            .bg(t.accent),
                    )
                })
        };

        let asr_lbl = asr_profiles
            .iter()
            .find(|p| p.id == self.draft.asr_profile_id)
            .map(|p| p.dropdown_label())
            .unwrap_or_else(|| "Select ASR profile...".into());
        let tl_lbl = tl_entries
            .iter()
            .find(|(id, _)| id == &self.draft.translator_id)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| "Select Translator...".into());
        let src_lbl = all_langs
            .iter()
            .find(|l| l.code.eq_ignore_ascii_case(&self.draft.source_language))
            .map(|l| l.display_label())
            .unwrap_or_else(|| self.draft.source_language.clone());
        let tgt_lbl = all_langs
            .iter()
            .find(|l| l.code.eq_ignore_ascii_case(&self.draft.target_language))
            .map(|l| l.display_label())
            .unwrap_or_else(|| self.draft.target_language.clone());

        let asr_opts: Vec<DropdownOption> = asr_profiles
            .iter()
            .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == self.draft.asr_profile_id))
            .collect();
        let tl_opts: Vec<DropdownOption> = tl_entries
            .iter()
            .map(|(id, l)| DropdownOption::simple(id.clone(), l.clone(), *id == self.draft.translator_id))
            .collect();
        let src_opts: Vec<DropdownOption> = all_langs
            .iter()
            .map(|l| DropdownOption::simple(l.code.clone(), l.display_label(), l.code.eq_ignore_ascii_case(&self.draft.source_language)))
            .collect();
        let tgt_opts: Vec<DropdownOption> = all_langs
            .iter()
            .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
            .map(|l| DropdownOption::simple(l.code.clone(), l.display_label(), l.code.eq_ignore_ascii_case(&self.draft.target_language)))
            .collect();

        let weak_self = cx.entity().downgrade();

        let body = match self.active_tab {
            0 => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_sm().font_weight(FontWeight::BOLD).child("General & Trigger"))
                .child(div().text_xs().text_color(t.text_muted).child(
                    "Create a dedicated ShareX-style task preset. When triggered by its hotkey or Run button, it applies only the overrides you enable in the tabs on the left.",
                ))
                .child(editor_row(t, "Task name:", self.name_input.clone()))
                .child(editor_row(t, "Description:", self.desc_input.clone()))
                .child(editor_row(t, "Hotkey:", self.hotkey_input.clone())),
            1 => {
                let cap_lbl = if self.draft.capture_source == "speaker" {
                    "System Audio (Speaker Loopback)"
                } else {
                    "Microphone"
                };
                let w1 = weak_self.clone();
                let w2 = weak_self.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Capture & Speech Recognition Override"))
                    .child(
                        div()
                            .id("cte-ov-cap")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft.override_capture = !this.draft.override_capture;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, self.draft.override_capture, "Override audio capture source")),
                    )
                    .when(self.draft.override_capture, |d| {
                        let cur_cap = self.draft.capture_source.clone();
                        d.child(editor_row(
                            t,
                            "Audio source:",
                            combo_trigger(t, cap_lbl, false)
                                .id("cte-cap-cb")
                                .w_full()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts = vec![
                                            DropdownOption::simple("mic", "Microphone", cur_cap == "mic"),
                                            DropdownOption::simple("speaker", "System Audio (Speaker Loopback)", cur_cap == "speaker"),
                                        ];
                                        let st = this.state.clone();
                                        let w_ent = w1.clone();
                                        let async_cx = cx.to_async();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 260.0),
                                                width: 260.0,
                                                max_height: 120.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut acx = async_cx.clone();
                                                    let _ = w_ent.update(&mut acx, |ent, cx| {
                                                        ent.draft.capture_source = val;
                                                        cx.notify();
                                                    });
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ))
                    })
                    .child(
                        div()
                            .id("cte-ov-asr")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft.override_asr = !this.draft.override_asr;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, self.draft.override_asr, "Override ASR engine profile")),
                    )
                    .when(self.draft.override_asr, |d| {
                        d.child(editor_row(
                            t,
                            "ASR profile:",
                            combo_trigger(t, asr_lbl, false)
                                .id("cte-asr-cb")
                                .w_full()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let w_ent = w2.clone();
                                        let async_cx = cx.to_async();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 300.0),
                                                width: 300.0,
                                                max_height: 260.0,
                                                searchable: true,
                                                options: asr_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut acx = async_cx.clone();
                                                    let _ = w_ent.update(&mut acx, |ent, cx| {
                                                        ent.draft.asr_profile_id = val;
                                                        cx.notify();
                                                    });
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ))
                    })
            }
            2 => {
                let w1 = weak_self.clone();
                let w2 = weak_self.clone();
                let w3 = weak_self.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Translation & Language Override"))
                    .child(
                        div()
                            .id("cte-ov-tl")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft.override_translator = !this.draft.override_translator;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, self.draft.override_translator, "Override translation engine")),
                    )
                    .when(self.draft.override_translator, |d| {
                        d.child(editor_row(
                            t,
                            "Translator:",
                            combo_trigger(t, tl_lbl, false)
                                .id("cte-tl-cb")
                                .w_full()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let w_ent = w1.clone();
                                        let async_cx = cx.to_async();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 300.0),
                                                width: 300.0,
                                                max_height: 300.0,
                                                searchable: true,
                                                options: tl_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut acx = async_cx.clone();
                                                    let _ = w_ent.update(&mut acx, |ent, cx| {
                                                        ent.draft.translator_id = val;
                                                        cx.notify();
                                                    });
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ))
                    })
                    .child(
                        div()
                            .id("cte-ov-lang")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft.override_languages = !this.draft.override_languages;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, self.draft.override_languages, "Override source & target languages")),
                    )
                    .when(self.draft.override_languages, |d| {
                        d.child(editor_row(
                            t,
                            "From language:",
                            combo_trigger(t, src_lbl, false)
                                .id("cte-src-cb")
                                .w_full()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let w_ent = w2.clone();
                                        let async_cx = cx.to_async();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                                                width: 240.0,
                                                max_height: 280.0,
                                                searchable: true,
                                                options: src_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut acx = async_cx.clone();
                                                    let _ = w_ent.update(&mut acx, |ent, cx| {
                                                        ent.draft.source_language = val;
                                                        cx.notify();
                                                    });
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ))
                        .child(editor_row(
                            t,
                            "To language:",
                            combo_trigger(t, tgt_lbl, false)
                                .id("cte-tgt-cb")
                                .w_full()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let st = this.state.clone();
                                        let w_ent = w3.clone();
                                        let async_cx = cx.to_async();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                                                width: 240.0,
                                                max_height: 280.0,
                                                searchable: true,
                                                options: tgt_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut acx = async_cx.clone();
                                                    let _ = w_ent.update(&mut acx, |ent, cx| {
                                                        ent.draft.target_language = val;
                                                        cx.notify();
                                                    });
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ))
                    })
            }
            _ => {
                let ov_lbl = match self.draft.overlay_mode.as_str() {
                    "separate" => "Separate (Source + Translated windows)",
                    "transcribe_only" => "Source Only",
                    "translate_only" => "Translated Only",
                    _ => "Combined (Bilingual)",
                };
                let w1 = weak_self.clone();
                let cur_ov = self.draft.overlay_mode.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Overlay & After-Task Actions"))
                    .child(
                        div()
                            .id("cte-ov-mode")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft.override_overlay_mode = !this.draft.override_overlay_mode;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, self.draft.override_overlay_mode, "Open / switch Subtitle Overlay mode")),
                    )
                    .when(self.draft.override_overlay_mode, |d| {
                        d.child(editor_row(
                            t,
                            "Overlay mode:",
                            combo_trigger(t, ov_lbl, false)
                                .id("cte-ovm-cb")
                                .w_full()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts = vec![
                                            DropdownOption::simple("bilingual", "Combined (Bilingual)", cur_ov == "bilingual"),
                                            DropdownOption::simple("separate", "Separate (Source + Translated windows)", cur_ov == "separate"),
                                            DropdownOption::simple("transcribe_only", "Source Only", cur_ov == "transcribe_only"),
                                            DropdownOption::simple("translate_only", "Translated Only", cur_ov == "translate_only"),
                                        ];
                                        let st = this.state.clone();
                                        let w_ent = w1.clone();
                                        let async_cx = cx.to_async();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 280.0),
                                                width: 280.0,
                                                max_height: 180.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut acx = async_cx.clone();
                                                    let _ = w_ent.update(&mut acx, |ent, cx| {
                                                        ent.draft.overlay_mode = val;
                                                        cx.notify();
                                                    });
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ))
                    })
                    .child(
                        div()
                            .id("cte-wf-en")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft.after_workflow.override_enabled =
                                    !this.draft.after_workflow.override_enabled;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, self.draft.after_workflow.override_enabled, "Override after-transcription actions")),
                    )
                    .when(self.draft.after_workflow.override_enabled, |d| {
                        d.child(
                            div()
                                .id("cte-wf-cp1")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.draft.after_workflow.copy_original =
                                        !this.draft.after_workflow.copy_original;
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, self.draft.after_workflow.copy_original, "Copy original transcript to clipboard")),
                        )
                        .child(
                            div()
                                .id("cte-wf-cp2")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.draft.after_workflow.copy_translated =
                                        !this.draft.after_workflow.copy_translated;
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, self.draft.after_workflow.copy_translated, "Copy translated text to clipboard")),
                        )
                        .child(
                            div()
                                .id("cte-wf-tts")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.draft.after_workflow.speak_tts =
                                        !this.draft.after_workflow.speak_tts;
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, self.draft.after_workflow.speak_tts, "Speak translated text with TTS")),
                        )
                        .child(editor_row(t, "Shell command:", self.shell_input.clone()))
                    })
            }
        };

        div()
            .size_full()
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
                            .w(px(190.0))
                            .h_full()
                            .border_r_1()
                            .border_color(t.border_subtle)
                            .p(px(10.0))
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(section_label(t, "TASK SETTINGS"))
                            .child(nav_tab(0, "sliders", "General", cx))
                            .child(nav_tab(1, "mic", "Capture & ASR", cx))
                            .child(nav_tab(2, "translate", "Translation", cx))
                            .child(nav_tab(3, "zap", "After-Task", cx)),
                    )
                    .child(
                        div()
                            .id("cte-body-scroll")
                            .flex_1()
                            .min_w(px(0.0))
                            .p(px(16.0))
                            .overflow_y_scroll()
                            .child(body),
                    ),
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
                                let hk = this.hotkey_input.read(cx).value().trim().to_string();
                                let cmd = this.shell_input.read(cx).value().trim().to_string();
                                let mut final_task = this.draft.clone();
                                if !name.is_empty() {
                                    final_task.name = name;
                                }
                                final_task.description = desc;
                                final_task.hotkey = hk;
                                final_task.after_workflow.custom_shell_command = cmd;
                                {
                                    let mut s = this.state.lock();
                                    if this.is_new {
                                        s.custom_tasks.push(final_task.clone());
                                    } else if let Some(slot) =
                                        s.custom_tasks.iter_mut().find(|x| x.id == final_task.id)
                                    {
                                        *slot = final_task.clone();
                                    } else {
                                        s.custom_tasks.push(final_task.clone());
                                    }
                                    s.selected_custom_task_id = Some(final_task.id.clone());
                                    s.save_all();
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Saved custom task '{}'.", final_task.name),
                                    );
                                    s.notify_ui();
                                }
                                win.remove_window();
                            }))
                            .child("Save Task"),
                    ),
            )
    }
}

// ---------------------------------------------------------------------------
// 2. DEDICATED SHAREX-STYLE OVERLAY TOOLBAR ITEM EDITOR MODAL WINDOW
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
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    st_drop.lock().toolbar_editor_win = None;
                })
                .detach();

                let label_input = cx.new(|cx| {
                    FluentTextInput::new(item.label.clone(), "Button label / tooltip...", false, cx)
                });
                let bg_input = cx.new(|cx| {
                    FluentTextInput::new(item.bg_color_hex.clone(), "Optional hex (#22D3EE)...", false, cx)
                });
                let fg_input = cx.new(|cx| {
                    FluentTextInput::new(item.fg_color_hex.clone(), "Optional hex (#FFFFFF)...", false, cx)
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
                s.overlay_toolbar.iter().find(|i| i.id == self.item_id).cloned(),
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
                .text_color(if active { t.text_primary } else { t.text_secondary })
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
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Toolbar Item"))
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
                                            screen_origin: popup_anchor_below_click(win, ev.position, 280.0),
                                            width: 280.0,
                                            max_height: 300.0,
                                            searchable: true,
                                            options: action_opts.clone(),
                                            on_select: Arc::new(move |json_act| {
                                                if let Ok(act) = serde_json::from_str::<OverlayToolbarAction>(&json_act) {
                                                    let mut s = st_cb.lock();
                                                    if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id_target) {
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
                                        .map(|r| DropdownOption::simple(r.to_string(), format!("Row {r}"), r == item.row))
                                        .collect();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    let id_target = iid2.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 150.0),
                                            width: 150.0,
                                            max_height: 160.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(r) = val.parse::<u8>() {
                                                    let mut s = st_cb.lock();
                                                    if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id_target) {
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
                .child(div().text_sm().font_weight(FontWeight::BOLD).child("Custom Colors"))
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
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("After-Capture Override"))
                    .child(
                        div()
                            .id("tbe-wf-ov")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id1) {
                                    x.workflow.override_enabled = !x.workflow.override_enabled;
                                }
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, item.workflow.override_enabled, "Override after-capture workflow")),
                    )
                    .child(
                        div()
                            .id("tbe-wf-cp")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id2) {
                                    x.workflow.copy_translated = !x.workflow.copy_translated;
                                }
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, item.workflow.copy_translated, "Copy translated result to clipboard")),
                    )
                    .child(
                        div()
                            .id("tbe-wf-tts")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id3) {
                                    x.workflow.speak_tts = !x.workflow.speak_tts;
                                }
                                s.save_all();
                                cx.notify();
                            }))
                            .child(fluent_checkbox(t, item.workflow.speak_tts, "Speak translated result with TTS")),
                    )
            }
        };

        div()
            .size_full()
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
                                    if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == this.item_id) {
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
                            .child("Apply"),
                    ),
            )
    }
}

fn editor_row(t: FluentTheme, label: &str, ctrl: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(div().w(px(110.0)).text_xs().text_color(t.text_secondary).child(label.to_string()))
        .child(div().flex_1().min_w(px(0.0)).child(ctrl))
}
