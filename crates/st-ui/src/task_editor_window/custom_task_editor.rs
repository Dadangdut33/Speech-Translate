use super::{SOUND_CUES, TASK_ICONS};
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
    trigger_bounds_tracker,
};
use crate::fluent::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::{AppState, UiEvent};
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{CustomTask, CustomTaskStep};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 3. NEW / EDIT CUSTOM TASK PIPELINE BUILDER MODAL WINDOW (Image #11)
// ---------------------------------------------------------------------------
pub struct CustomTaskEditorWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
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

        let cfg = state.lock().config.clone();
        let frameless = cfg.custom_window_frame;
        let bounds = Bounds::centered(None, size(px(760.0), px(560.0)), cx);
        let options = app_window_options(
            &cfg,
            title,
            WindowBounds::Windowed(bounds),
            Some(size(px(640.0), px(440.0))),
            true,
            true,
        );

        let st = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            let t = resolve_app_theme(&st.lock().config, window);
            apply_app_window_backdrop(window, t);
            st.lock().task_editor_win = Some(window.window_handle());

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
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
                    frameless,
                    last_theme_sync: None,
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
        let (cfg, asr_profiles, tl_profiles) = {
            let s = self.state.lock();
            (
                s.config.clone(),
                s.profiles.asr_profiles.clone(),
                s.profiles.translator_profiles.clone(),
            )
        };
        let t = resolve_app_theme(&cfg, window);
        apply_app_window_backdrop(window, t);

        let sync_key = ThemeSyncKey::from_config(&cfg, t.is_dark);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for inp in [&self.name_input, &self.desc_input, &self.step_cmd_input] {
                inp.update(cx, |i, cx| i.set_theme(t, cx));
            }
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

        let win_title = if self.is_new {
            "New Custom Task".to_string()
        } else if d.name.trim().is_empty() {
            "Edit Custom Task".to_string()
        } else {
            format!("Edit Custom Task — {}", d.name)
        };

        let body = div()
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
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
            );
        wrap_secondary_window(t, window, self.frameless, "wand", win_title, body)
    }
}
