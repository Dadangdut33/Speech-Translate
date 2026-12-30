//! Dedicated, resizable OS modal window for configuring and queueing a Batch Reprocess job
//! from Hub or the Subtitle Editor without crowding the main window.
use super::queue::{pick_output_with_dirty, render_language_picker_in, render_profile_picker_in};
use super::review::{add_tags, enqueue, file_title};
use super::*;
use crate::platform::apply_app_window_backdrop;
use crate::state::UiEvent;
use crate::text_input::{FluentTextInput, TextInputEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub struct ReprocessMediaWindow {
    state: Arc<Mutex<AppState>>,
    frameless: bool,
    last_theme_sync: Option<ThemeSyncKey>,
    focus: FocusHandle,
    project: MediaProject,
    path: PathBuf,
    title: Entity<FluentTextInput>,
    tags: Entity<FluentTextInput>,
    diar_max_spin: Entity<FluentSpinBox>,
    diar_sens_spin: Entity<FluentSpinBox>,
    labels: Vec<String>,
    model: Arc<Mutex<String>>,
    translator: Arc<Mutex<String>>,
    source: Arc<Mutex<String>>,
    target: Arc<Mutex<String>>,
    output: Arc<Mutex<Option<PathBuf>>>,
    options: BatchOptions,
    update_in_place: bool,
    locked_counts: (usize, usize),
    thumbnails: Thumbnails,
    thumb_ready: usize,
    dirty: Arc<AtomicBool>,
    left_scroll: ScrollHandle,
    right_scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl ReprocessMediaWindow {
    /// Opens (or replaces) the single-instance Reprocess Media modal window for `project_id`.
    pub fn open(state: Arc<Mutex<AppState>>, project_id: String, cx: &mut App) {
        cx.defer(move |cx| {
            Self::open_now(state, project_id, cx);
        });
    }

    fn open_now(state: Arc<Mutex<AppState>>, project_id: String, cx: &mut App) {
        if let Some(prev) = state.lock().reprocess_win.take() {
            let _ = prev.update(cx, |_, win, _| win.remove_window());
        }

        let (project, options, locked_counts, opts, frameless) = {
            let mut s = state.lock();
            let Some(p) = s
                .media_projects
                .iter()
                .find(|p| p.id == project_id)
                .cloned()
            else {
                s.set_notice(InfoSeverity::Warning, "Project no longer exists in Hub.");
                return;
            };
            let mut batch_opts = BatchOptions::from_state(&s);
            batch_opts.language = p.source_lang.clone();
            if let Some(run) = &p.batch_run {
                batch_opts.asr_profile = run.asr_profile.clone();
                if let Some(id) = &run.translator_profile {
                    batch_opts.translator_profile = id.clone();
                }
                batch_opts.translate = run.translator_profile.is_some();
                batch_opts.language = run.language.clone();
                if let Some(target) = &run.target {
                    batch_opts.target = target.clone();
                }
                batch_opts.vad = run.vad;
                batch_opts.align = run.align;
                batch_opts.diarize = run.diarize;
                if let Some(method) = run.diarization_method {
                    batch_opts.diarization.method = method;
                }
                if let Some(max_sp) = run.diarization_max_speakers {
                    batch_opts.diarization.max_speakers = max_sp.clamp(
                        st_core::DiarizationConfig::MIN_MAX_SPEAKERS,
                        st_core::DiarizationConfig::MAX_MAX_SPEAKERS,
                    );
                }
                if let Some(sens_pct) = run.diarization_sensitivity_pct {
                    batch_opts.diarization.similarity_threshold = (sens_pct as f32 / 100.0).clamp(
                        st_core::DiarizationConfig::MIN_SENSITIVITY,
                        st_core::DiarizationConfig::MAX_SENSITIVITY,
                    );
                }
                if run.diarize {
                    batch_opts.diarization.include_labels_in_export = run.speaker_labels;
                }
                batch_opts.formats = run.formats.clone();
                batch_opts.max_words_per_line = run.max_words_per_line;
                batch_opts.output = p
                    .exported_paths
                    .last()
                    .and_then(|path| st_core::export_base_dir_for_file(std::path::Path::new(path)));
            }
            let tr_opt = if s.active_editor_project_id.as_deref() == Some(p.id.as_str()) {
                Some(s.editor.transcript.clone())
            } else {
                p.subtitle_json_path
                    .as_deref()
                    .and_then(|fp| std::fs::read_to_string(fp).ok())
                    .and_then(|raw| Transcript::from_json_compat(&raw).ok())
            };
            let locked = tr_opt
                .map(|tr| {
                    tr.segments.iter().fold((0usize, 0usize), |(a, b), seg| {
                        (
                            a + usize::from(seg.text_locked),
                            b + usize::from(seg.translation_locked),
                        )
                    })
                })
                .unwrap_or((0, 0));

            let bounds = Bounds::centered(None, size(px(940.0), px(700.0)), cx);
            let win_opts = app_window_options(
                &s.config,
                "Reprocess Media",
                WindowBounds::Windowed(bounds),
                Some(size(px(700.0), px(520.0))),
                true,
                true,
            );
            let frameless = s.config.custom_window_frame;
            (p, batch_opts, locked, win_opts, frameless)
        };

        let st = Arc::clone(&state);
        cx.open_window(opts, move |window, cx| {
            st.lock().reprocess_win = Some(window.window_handle());
            let t = {
                let s = st.lock();
                resolve_app_theme(&s.config, window)
            };
            apply_app_window_backdrop(window, t);

            cx.new(|cx| {
                crate::platform::guard_window_input(window, cx);
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                let focus = cx.focus_handle();
                window.focus(&focus, cx);

                let st_drop = Arc::clone(&st);
                cx.on_release(move |_, _| {
                    let mut s = st_drop.lock();
                    s.reprocess_win = None;
                    s.notify_ui();
                })
                .detach();

                let path: PathBuf = project
                    .media_path
                    .clone()
                    .or_else(|| project.exported_paths.first().cloned())
                    .or_else(|| project.subtitle_json_path.clone())
                    .unwrap_or_default()
                    .into();
                let title = cx.new(|cx| {
                    FluentTextInput::new(project.title.clone(), "Project title", false, cx)
                });
                let tags = cx.new(|cx| {
                    FluentTextInput::new("", "Type a tag, then press Enter or comma", false, cx)
                });
                let sub = cx.subscribe(
                    &tags,
                    |this: &mut ReprocessMediaWindow, input, ev: &TextInputEvent, cx| {
                        let raw = match ev {
                            TextInputEvent::Submit(v) => v,
                            TextInputEvent::Changed(v) if v.contains([',', ';', '，']) => v,
                            _ => return,
                        };
                        add_tags(&mut this.labels, raw);
                        input.update(cx, |i, cx| i.set_value("", cx));
                        cx.notify();
                    },
                );

                let diar_max_spin = new_diar_max_spin(&options.diarization, t, cx);
                let diar_max_sub = cx.subscribe(
                    &diar_max_spin,
                    |this: &mut ReprocessMediaWindow, _, ev: &SpinBoxEvent, cx| {
                        let val = match *ev {
                            SpinBoxEvent::Changed(v) | SpinBoxEvent::Submitted(v) => v,
                        };
                        this.options.diarization.max_speakers = (val.round() as usize).clamp(
                            st_core::DiarizationConfig::MIN_MAX_SPEAKERS,
                            st_core::DiarizationConfig::MAX_MAX_SPEAKERS,
                        );
                        cx.notify();
                    },
                );
                let diar_sens_spin = new_diar_sens_spin(&options.diarization, t, cx);
                let diar_sens_sub = cx.subscribe(
                    &diar_sens_spin,
                    |this: &mut ReprocessMediaWindow, _, ev: &SpinBoxEvent, cx| {
                        let val = match *ev {
                            SpinBoxEvent::Changed(v) | SpinBoxEvent::Submitted(v) => v,
                        };
                        this.options.diarization.similarity_threshold = ((val as f32).clamp(
                            st_core::DiarizationConfig::MIN_SENSITIVITY,
                            st_core::DiarizationConfig::MAX_SENSITIVITY,
                        ) * 100.0)
                            .round()
                            / 100.0;
                        cx.notify();
                    },
                );

                let dirty = Arc::new(AtomicBool::new(false));
                cx.spawn(async move |weak, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(80))
                            .await;
                        let alive = weak
                            .update(cx, |this, cx| {
                                let loaded = this.thumbnails.ready_count();
                                let thumb_changed = loaded != this.thumb_ready;
                                this.thumb_ready = loaded;
                                let changed = this.dirty.swap(false, Ordering::Relaxed);
                                if changed || thumb_changed {
                                    cx.notify();
                                }
                            })
                            .is_ok();
                        if !alive {
                            break;
                        }
                    }
                })
                .detach();

                ReprocessMediaWindow {
                    state: st,
                    frameless,
                    last_theme_sync: None,
                    focus,
                    labels: project.tags.clone(),
                    project,
                    path,
                    title,
                    tags,
                    diar_max_spin,
                    diar_sens_spin,
                    model: Arc::new(Mutex::new(options.asr_profile.clone())),
                    translator: Arc::new(Mutex::new(options.translator_profile.clone())),
                    source: Arc::new(Mutex::new(options.language.clone())),
                    target: Arc::new(Mutex::new(options.target.clone())),
                    output: Arc::new(Mutex::new(options.output.clone())),
                    options,
                    update_in_place: true,
                    locked_counts,
                    thumbnails: Thumbnails::default(),
                    thumb_ready: 0,
                    dirty,
                    left_scroll: ScrollHandle::new(),
                    right_scroll: ScrollHandle::new(),
                    _subs: vec![sub, diar_max_sub, diar_sens_sub],
                }
            })
        })
        .detach();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title_raw = self.title.read(cx).value().trim().to_string();
        let title = if title_raw.is_empty() {
            file_title(&self.path)
        } else {
            title_raw
        };
        let mut tags = self.labels.clone();
        add_tags(&mut tags, self.tags.read(cx).value());

        let mut opts = self.options.clone();
        opts.asr_profile = self.model.lock().clone();
        opts.translator_profile = self.translator.lock().clone();
        opts.language = self.source.lock().clone();
        opts.target = self.target.lock().clone();
        opts.output = self.output.lock().clone();

        {
            let mut s = self.state.lock();
            enqueue(
                &mut s,
                BatchQueueItem {
                    title,
                    tags,
                    path: self.path.display().to_string(),
                    options: opts,
                    source_sha256: self.project.source_sha256.clone(),
                    project_id: Some(self.project.id.clone()),
                    update_in_place: self.update_in_place,
                    ..Default::default()
                },
            );
            let _ = s.ui_tx.send(UiEvent::ShowBatchProcessPage);
        }
        window.remove_window();
    }
}

impl Render for ReprocessMediaWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, sync_key, default_dir) = {
            let s = self.state.lock();
            let t = resolve_app_theme(&s.config, window);
            let k = ThemeSyncKey::from_config(&s.config, t.is_dark);
            let dir = s
                .batch_output
                .clone()
                .unwrap_or_else(|| s.paths.exports_dir.clone());
            (t, k, dir)
        };
        apply_app_window_backdrop(window, t);
        if self.last_theme_sync.as_ref() != Some(&sync_key) {
            self.last_theme_sync = Some(sync_key);
            for input in [&self.title, &self.tags] {
                input.update(cx, |i, cx| i.set_theme(t, cx));
            }
            for spin in [&self.diar_max_spin, &self.diar_sens_spin] {
                spin.update(cx, |sp, cx| sp.set_theme(t, cx));
            }
        }

        let ext = self
            .path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let cover = self.thumbnails.get(self.path.clone(), &self.state);
        let dest = self.output.lock().clone().unwrap_or(default_dir);
        let (lt, ltl) = self.locked_counts;
        let has_locks = lt > 0 || ltl > 0;
        let opts = &self.options;
        let model_id = self.model.lock().clone();
        let tl_id = self.translator.lock().clone();

        let mut tasks = div().flex().flex_wrap().gap(px(10.0));
        for (id, checked, label, tip) in [
            (
                1,
                opts.translate,
                "Translate",
                "Translate each cue with the chosen method. Exports include both languages.",
            ),
            (
                2,
                opts.diarize,
                "Identify speakers",
                "Group voices by their sound and label each speaker in the transcript.",
            ),
            (
                3,
                opts.vad,
                "Voice detection",
                "Split speech at pauses and skip silent audio before recognition.",
            ),
            (
                4,
                opts.align,
                "Word timing",
                "Request word timestamps for precise editing. Availability depends on the speech model.",
            ),
        ] {
            tasks = tasks.child(with_fluent_tooltip(
                div()
                    .id(("reproc-task", id as usize))
                    .w(px(142.0))
                    .cursor_pointer()
                    .child(fluent_checkbox(t, checked, label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let flag = match id {
                            1 => &mut this.options.translate,
                            2 => &mut this.options.diarize,
                            3 => &mut this.options.vad,
                            _ => &mut this.options.align,
                        };
                        *flag = !*flag;
                        cx.notify();
                    })),
                t,
                tip,
                false,
            ));
        }

        let mut formats = div().flex().flex_wrap().gap(px(12.0));
        for &fmt in ExportFormat::all() {
            formats = formats.child(
                div()
                    .id(SharedString::from(format!(
                        "reproc-out-{}",
                        fmt.extension()
                    )))
                    .w(px(78.0))
                    .cursor_pointer()
                    .child(fluent_checkbox(
                        t,
                        opts.formats.contains(&fmt),
                        fmt.extension().to_uppercase(),
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let list = &mut this.options.formats;
                        if list.contains(&fmt) {
                            list.retain(|f| *f != fmt);
                        } else {
                            list.push(fmt);
                        }
                        cx.notify();
                    })),
            );
        }

        let chips =
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.0))
                .children(self.labels.iter().enumerate().map(|(i, label)| {
                    div()
                        .id(("reproc-tag", i))
                        .rounded(px(999.0))
                        .bg(t.bg_control)
                        .border_1()
                        .border_color(t.border_control)
                        .px(px(9.0))
                        .py(px(3.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .max_w(px(190.0))
                        .cursor_pointer()
                        .hover(move |d| d.bg(t.bg_control_hover))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .min_w(px(0.0))
                                .child(div().text_color(t.text_muted).child("#"))
                                .child(div().truncate().child(label.clone())),
                        )
                        .child(fluent_icon("clear", 10.0, t.text_secondary))
                        .on_click(cx.listener(move |a, _, _, cx| {
                            a.labels.remove(i);
                            cx.notify();
                        }))
                }));

        let output_choice = self.output.clone();
        let dirty_flag = self.dirty.clone();

        let left_rail = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .pr(px(10.0))
            .child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(media_preview(t, cover, false).w_full().h(px(138.0)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(
                                        self.path
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .into_owned(),
                                    ),
                            )
                            .when(!ext.is_empty(), |d| {
                                d.child(badge(
                                    t.accent.opacity(0.14),
                                    t.accent,
                                    ext.to_uppercase(),
                                ))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .truncate()
                            .child(
                                self.path
                                    .parent()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_default(),
                            ),
                    ),
            )
            .child(run_summary(t, &self.project))
            .child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(section_label(t, "PROJECT UPDATE"))
                    .when(has_locks, |d| {
                        d.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(5.0))
                                .bg(rgba(0xf59e0b16))
                                .border_1()
                                .border_color(rgba(0xf59e0b44))
                                .flex()
                                .items_start()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .mt(px(1.0))
                                        .child(fluent_icon("lock", 13.0, t.warning)),
                                )
                                .child(div().flex_1().min_w(px(0.0)).text_xs().text_color(t.text_primary).child(
                                    format!(
                                        "{lt} text-locked and {ltl} translation-locked cue(s) will be kept intact when updating in-place."
                                    ),
                                )),
                        )
                    })
                    .child(
                        div()
                            .id("reprocess-in-place")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.update_in_place = !this.update_in_place;
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                self.update_in_place,
                                "Update project in-place (preserve locks & sync Editor)",
                            )),
                    ),
            );

        let right_pane = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .pr(px(12.0))
            .child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(section_label(t, "PROJECT & PIPELINE"))
                    .child(div().text_color(t.text_secondary).child("Project title"))
                    .child(self.title.clone())
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .child(render_profile_picker_in(
                                &self.state,
                                t,
                                self.model.clone(),
                                false,
                                None,
                                Some(self.dirty.clone()),
                                cx,
                            ))
                            .when(opts.translate, |d| {
                                d.child(render_profile_picker_in(
                                    &self.state,
                                    t,
                                    self.translator.clone(),
                                    true,
                                    Some((self.source.clone(), self.target.clone())),
                                    Some(self.dirty.clone()),
                                    cx,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .child(render_language_picker_in(
                                &self.state,
                                t,
                                self.source.clone(),
                                Some(&model_id),
                                false,
                                Some(self.dirty.clone()),
                                cx,
                            ))
                            .when(opts.translate, |d| {
                                d.child(render_language_picker_in(
                                    &self.state,
                                    t,
                                    self.target.clone(),
                                    Some(&tl_id),
                                    true,
                                    Some(self.dirty.clone()),
                                    cx,
                                ))
                            }),
                    )
                    .child(div().text_color(t.text_secondary).child("Tags"))
                    .child(self.tags.clone())
                    .when(!self.labels.is_empty(), |d| d.child(chips)),
            )
            .child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(section_label(t, "TRANSCRIPTION OPTIONS"))
                    .child(tasks)
                    .when(opts.diarize, |box_d| {
                        let diar_cfg = opts.diarization.clone();
                        let max_spin = self.diar_max_spin.clone();
                        let sens_spin = self.diar_sens_spin.clone();
                        let entity = cx.entity().downgrade();
                        let entity_lbl = entity.clone();
                        box_d.child(diarization_controls(
                            t,
                            "reproc",
                            &diar_cfg,
                            max_spin,
                            sens_spin,
                            move |method, _, cx| {
                                let _ = entity.update(cx, |this, cx| {
                                    this.options.diarization.method = method;
                                    cx.notify();
                                });
                            },
                            move |_, cx| {
                                let _ = entity_lbl.update(cx, |this, cx| {
                                    this.options.diarization.include_labels_in_export =
                                        !this.options.diarization.include_labels_in_export;
                                    cx.notify();
                                });
                            },
                        ))
                    }),
            )
            .child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(section_label(t, "EXPORT SUBTITLES"))
                    .child(formats)
                    .child(word_limit(
                        t,
                        "reproc-wrap",
                        opts.max_words_per_line,
                        cx.listener(|a, n: &usize, _, cx| {
                            a.options.max_words_per_line = *n;
                            cx.notify();
                        }),
                    ))
                    .when(opts.formats.is_empty(), |d| {
                        d.child(div().text_color(t.text_secondary).child("Save in Hub only"))
                    })
                    .when(!opts.formats.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("folder", 14.0, t.text_secondary))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_color(t.text_secondary)
                                        .child(dest.display().to_string()),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("reproc-change-folder")
                                        .child("Change...")
                                        .on_click(cx.listener(move |a, _, _, _| {
                                            pick_output_with_dirty(
                                                a.state.clone(),
                                                Some(output_choice.clone()),
                                                Some(dirty_flag.clone()),
                                            )
                                        })),
                                ),
                        )
                    }),
            );

        let body = div()
            .id("reprocess-window-root")
            .size_full()
            .font_family(crate::fluent::interface_font(cx))
            .bg(secondary_body_bg(t, self.frameless, window))
            .text_color(t.text_primary)
            .text_xs()
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .on_mouse_move(|ev, w, cx| {
                if !handle_scrollbar_drag_move(ev, w) {
                    handle_slider_drag_move(ev, w, cx);
                }
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_slider_drag();
                end_scrollbar_drag();
            })
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, w, cx| {
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    w.remove_window();
                    cx.stop_propagation();
                }
            }))
            // Header
            .child(
                div()
                    .px(px(18.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(32.0))
                                    .h(px(32.0))
                                    .rounded(px(7.0))
                                    .bg(t.accent.opacity(0.14))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(fluent_icon("batch", 16.0, t.accent)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("Reprocess Media"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_secondary)
                                            .child("Configure models, languages, and export targets for a fresh batch run."),
                                    ),
                            ),
                    ),
            )
            // Main split body
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .p(px(16.0))
                    .flex()
                    .gap(px(14.0))
                    .child(
                        div()
                            .relative()
                            .w(px(284.0))
                            .flex_shrink_0()
                            .h_full()
                            .child(
                                div()
                                    .id("reproc-left-scroll")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.left_scroll)
                                    .child(left_rail),
                            )
                            .child(fluent_v_scrollbar(t, &self.left_scroll)),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .child(
                                div()
                                    .id("reproc-right-scroll")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.right_scroll)
                                    .child(right_pane),
                            )
                            .child(fluent_v_scrollbar(t, &self.right_scroll)),
                    ),
            )
            // Footer
            .child(
                div()
                    .px(px(18.0))
                    .py(px(12.0))
                    .bg(t.bg_card)
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_color(t.text_secondary)
                            .child(if self.update_in_place {
                                "Updates the Hub project and open Editor in-place while preserving locked cues."
                            } else {
                                "Creates a new copy in Hub; your existing project stays untouched."
                            }),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("reproc-cancel")
                            .child("Cancel")
                            .on_click(|_, w, _| w.remove_window()),
                    )
                    .child(
                        fluent_btn(t, true)
                            .id("apply-import")
                            .debug_selector(|| "apply-import".into())
                            .child(fluent_icon("batch", 13.0, t.accent_text))
                            .child("Add to queue")
                            .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx))),
                    ),
            );

        wrap_secondary_window(t, window, self.frameless, "batch", "Reprocess Media", body)
    }
}
