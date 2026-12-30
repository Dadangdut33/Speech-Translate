use super::*;

use crate::text_input::FluentTextInput;

pub(crate) struct Review {
    pub(super) path: PathBuf,
    pub(super) title: Entity<FluentTextInput>,
    pub(super) tags: Entity<FluentTextInput>,
    pub(super) diar_max_spin: Entity<FluentSpinBox>,
    pub(super) diar_sens_spin: Entity<FluentSpinBox>,
    pub(super) source: Arc<Mutex<String>>,
    pub(super) target: Arc<Mutex<String>>,
    pub(super) output: Arc<Mutex<Option<PathBuf>>>,
    pub(super) labels: Vec<String>,
    pub(super) _subs: Vec<Subscription>,
    pub(super) scroll: ScrollHandle,
    pub(super) queue: bool,
    pub(super) copy: bool,
    pub(super) options: BatchOptions,
    pub(super) editing: Option<usize>,
    pub(super) project: Option<String>,
    pub(super) rerun: Option<MediaProject>,
    pub(super) export_only: bool,
    pub(super) apply_to_others: bool,
    pub(super) allow_duplicate: bool,
    pub(super) update_in_place: bool,
    pub(super) locked_counts: (usize, usize),
    pub(super) model: Arc<Mutex<String>>,
    pub(super) translator: Arc<Mutex<String>>,
    pub(super) last_theme_sync: Option<ThemeSyncKey>,
}

impl Review {
    pub(super) fn sync_diarization_spins(&self, cx: &mut App) {
        let cfg = &self.options.diarization;
        self.diar_max_spin
            .update(cx, |sp, cx| sp.set_value(cfg.max_speakers as f64, cx));
        self.diar_sens_spin.update(cx, |sp, cx| {
            sp.set_value(cfg.similarity_threshold as f64, cx)
        });
    }

    pub(super) fn collect_fields(&mut self, cx: &App) -> (PathBuf, String, Vec<String>) {
        let title = self.title.read(cx).value().trim().to_string();
        let mut tags = std::mem::take(&mut self.labels);
        add_tags(&mut tags, self.tags.read(cx).value());
        self.options.asr_profile = self.model.lock().clone();
        self.options.translator_profile = self.translator.lock().clone();
        self.options.language = self.source.lock().clone();
        self.options.target = self.target.lock().clone();
        self.options.output = self.output.lock().clone();
        let path = std::mem::take(&mut self.path);
        let title = if title.is_empty() {
            file_title(&path)
        } else {
            title
        };
        (path, title, tags)
    }
}

pub(super) fn import_project_dialog(state: Arc<Mutex<AppState>>) {
    let batch = state.lock().media_hub_tab == MediaHubTab::BatchProcess;
    std::thread::spawn(move || {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Media and subtitles",
                &[
                    "mp4", "mkv", "webm", "avi", "mov", "opus", "mp3", "wav", "flac", "ogg", "m4a",
                    "srt", "vtt", "json", "aac", "wma",
                ],
            )
            .pick_files()
        {
            let mut s = state.lock();
            s.imports.extend(paths.into_iter().map(|p| (p, batch)));
            s.notify_ui();
        }
    });
}

pub(super) fn file_title(path: &std::path::Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub(super) fn make_review(
    app: &SpeechTranslateApp,
    path: PathBuf,
    queue: bool,
    editing: Option<usize>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Review {
    let (options, title, tags, init_theme) = {
        let s = app.state.lock();
        let item = editing.and_then(|i| s.batch_queue.get(i));
        (
            item.map(|j| j.options.clone())
                .unwrap_or_else(|| BatchOptions::from_state(&s)),
            item.map(|j| j.title.clone())
                .unwrap_or_else(|| file_title(&path)),
            item.map(|j| j.tags.join(", ")).unwrap_or_default(),
            resolve_app_theme_headless(&s.config),
        )
    };
    let tag_input =
        cx.new(|cx| FluentTextInput::new("", "Type a tag, then press Enter or comma", false, cx));
    let events = cx.subscribe(
        &tag_input,
        |app, input, ev: &crate::text_input::TextInputEvent, cx| {
            let Some(review) = app.review.as_mut() else {
                return;
            };
            let raw = match ev {
                crate::text_input::TextInputEvent::Submit(v) => v,
                crate::text_input::TextInputEvent::Changed(v) if v.contains([',', ';', '，']) => v,
                _ => return,
            };
            add_tags(&mut review.labels, raw);
            input.update(cx, |i, cx| i.set_value("", cx));
            cx.notify();
        },
    );
    let diar_max_spin = new_diar_max_spin(&options.diarization, init_theme, cx);
    let diar_max_sub = cx.subscribe(&diar_max_spin, |app, _, ev: &SpinBoxEvent, cx| {
        let val = match *ev {
            SpinBoxEvent::Changed(v) | SpinBoxEvent::Submitted(v) => v,
        };
        if let Some(rv) = app.review.as_mut() {
            rv.options.diarization.max_speakers = (val.round() as usize).clamp(
                st_core::DiarizationConfig::MIN_MAX_SPEAKERS,
                st_core::DiarizationConfig::MAX_MAX_SPEAKERS,
            );
        }
        cx.notify();
    });
    let diar_sens_spin = new_diar_sens_spin(&options.diarization, init_theme, cx);
    let diar_sens_sub = cx.subscribe(&diar_sens_spin, |app, _, ev: &SpinBoxEvent, cx| {
        let val = match *ev {
            SpinBoxEvent::Changed(v) | SpinBoxEvent::Submitted(v) => v,
        };
        if let Some(rv) = app.review.as_mut() {
            rv.options.diarization.similarity_threshold = ((val as f32).clamp(
                st_core::DiarizationConfig::MIN_SENSITIVITY,
                st_core::DiarizationConfig::MAX_SENSITIVITY,
            ) * 100.0)
                .round()
                / 100.0;
        }
        cx.notify();
    });
    let mut labels = vec![];
    add_tags(&mut labels, &tags);
    Review {
        path,
        queue,
        editing,
        project: None,
        rerun: None,
        export_only: false,
        apply_to_others: false,
        allow_duplicate: false,
        update_in_place: false,
        locked_counts: (0, 0),
        model: Arc::new(Mutex::new(options.asr_profile.clone())),
        translator: Arc::new(Mutex::new(options.translator_profile.clone())),
        copy: editing
            .and_then(|i| app.state.lock().batch_queue.get(i).map(|j| j.copy))
            .unwrap_or(false),
        title: cx.new(|cx| FluentTextInput::new(title, "Project title", false, cx)),
        tags: tag_input,
        diar_max_spin,
        diar_sens_spin,
        labels,
        _subs: vec![events, diar_max_sub, diar_sens_sub],
        scroll: ScrollHandle::new(),
        source: Arc::new(Mutex::new(options.language.clone())),
        target: Arc::new(Mutex::new(options.target.clone())),
        output: Arc::new(Mutex::new(options.output.clone())),
        options,
        last_theme_sync: None,
    }
}

pub(crate) fn review_modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Option<Stateful<Div>> {
    let pending_reprocess = app.state.lock().reprocess_project.take();
    if let Some(pid) = pending_reprocess {
        ReprocessMediaWindow::open(app.state.clone(), pid, cx);
    }
    if app.review.is_none() {
        let project = {
            let mut s = app.state.lock();
            let export = s.reexport_project.is_some();
            s.reexport_project
                .take()
                .or_else(|| s.edit_hub_project.take())
                .and_then(|id| s.media_projects.iter().find(|p| p.id == id).cloned())
                .map(|project| (project, false, export))
        };
        if let Some((p, repeat, export)) = project {
            let path = p
                .media_path
                .clone()
                .or_else(|| p.exported_paths.first().cloned())
                .or_else(|| p.subtitle_json_path.clone())
                .unwrap_or_default();
            let mut review = make_review(app, path.into(), repeat || export, None, cx);
            review
                .title
                .update(cx, |i, cx| i.set_value(p.title.clone(), cx));
            review.labels = p.tags.clone();
            review.options.language = p.source_lang.clone();
            if (repeat || export)
                && let Some(run) = &p.batch_run
            {
                review.options.asr_profile = run.asr_profile.clone();
                if let Some(id) = &run.translator_profile {
                    review.options.translator_profile = id.clone();
                }
                review.options.translate = run.translator_profile.is_some();
                review.options.language = run.language.clone();
                if let Some(target) = &run.target {
                    review.options.target = target.clone();
                }
                review.options.vad = run.vad;
                review.options.align = run.align;
                review.options.diarize = run.diarize;
                if let Some(method) = run.diarization_method {
                    review.options.diarization.method = method;
                }
                if let Some(max_sp) = run.diarization_max_speakers {
                    review.options.diarization.max_speakers = max_sp.clamp(
                        st_core::DiarizationConfig::MIN_MAX_SPEAKERS,
                        st_core::DiarizationConfig::MAX_MAX_SPEAKERS,
                    );
                }
                if let Some(sens_pct) = run.diarization_sensitivity_pct {
                    review.options.diarization.similarity_threshold = (sens_pct as f32 / 100.0)
                        .clamp(
                            st_core::DiarizationConfig::MIN_SENSITIVITY,
                            st_core::DiarizationConfig::MAX_SENSITIVITY,
                        );
                }
                if run.diarize {
                    review.options.diarization.include_labels_in_export = run.speaker_labels;
                }
                review.sync_diarization_spins(cx);
                review.options.formats = run.formats.clone();
                review.options.max_words_per_line = run.max_words_per_line;
                review.options.output = p
                    .exported_paths
                    .last()
                    .and_then(|path| st_core::export_base_dir_for_file(std::path::Path::new(path)));
            }
            if export && review.options.formats.is_empty() {
                review.options.formats.push(ExportFormat::Srt);
            }
            *review.source.lock() = review.options.language.clone();
            *review.target.lock() = review.options.target.clone();
            *review.model.lock() = review.options.asr_profile.clone();
            *review.translator.lock() = review.options.translator_profile.clone();
            *review.output.lock() = review.options.output.clone();
            if repeat || export {
                review.export_only = export;
                if repeat {
                    let counts = {
                        let s = app.state.lock();
                        let tr_opt = if s.active_editor_project_id.as_deref() == Some(p.id.as_str())
                        {
                            Some(s.editor.transcript.clone())
                        } else {
                            p.subtitle_json_path
                                .as_deref()
                                .and_then(|fp| std::fs::read_to_string(fp).ok())
                                .and_then(|raw| Transcript::from_json_compat(&raw).ok())
                        };
                        tr_opt
                            .map(|tr| {
                                tr.segments.iter().fold((0usize, 0usize), |(a, b), seg| {
                                    (
                                        a + usize::from(seg.text_locked),
                                        b + usize::from(seg.translation_locked),
                                    )
                                })
                            })
                            .unwrap_or((0, 0))
                    };
                    review.locked_counts = counts;
                    review.update_in_place = true;
                }
                review.rerun = Some(p);
            } else {
                review.project = Some(p.id.clone());
                review.rerun = Some(p);
            }
            app.review = Some(review);
        } else {
            import_queue::prepare(app, cx);
            if app.review.is_none() {
                return import_queue::render(app, t, cx);
            }
        }
    }
    let sync_key = {
        let s = app.state.lock();
        ThemeSyncKey::from_config(&s.config, t.is_dark)
    };
    if let Some(r) = app.review.as_mut() {
        if r.last_theme_sync.as_ref() != Some(&sync_key) {
            r.last_theme_sync = Some(sync_key);
            for input in [&r.title, &r.tags] {
                input.update(cx, |i, cx| i.set_theme(t, cx));
            }
            for spin in [&r.diar_max_spin, &r.diar_sens_spin] {
                spin.update(cx, |sp, cx| sp.set_theme(t, cx));
            }
        }
    }
    let r = app.review.as_ref()?;
    let editing_import = app.import_queue.active.is_some() && app.import_queue.multiple;
    let duplicate = app.import_queue.duplicate(&app.state.lock());
    let checking = !editing_import && app.import_queue.checking();
    let blocked = duplicate.is_some() && !r.allow_duplicate;
    let ext = r
        .path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let sub = matches!(ext.as_str(), "srt" | "vtt" | "json");
    let metadata = r.project.is_some();
    let edit = r.editing.is_some() || metadata || r.rerun.is_some();
    let export_only = r.export_only;
    let reprocess = !metadata && !export_only && r.rerun.is_some();
    let mut tasks = div().flex().flex_wrap().gap(px(10.0));
    let opts = &r.options;
    for (id, checked, label, tip) in [
        (
            0,
            r.queue,
            "Transcribe",
            "Recognize speech in this file and save the timed transcript in Hub after processing.",
        ),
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
        if sub || metadata || (!r.queue && id != 0) || (edit && id == 0) {
            continue;
        }
        tasks = tasks.child(with_fluent_tooltip(
            div()
                .id(("task", id as usize))
                .w(px(134.0))
                .cursor_pointer()
                .child(fluent_checkbox(t, checked, label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(r) = this.review.as_mut() {
                        let flag = match id {
                            0 => &mut r.queue,
                            1 => &mut r.options.translate,
                            2 => &mut r.options.diarize,
                            3 => &mut r.options.vad,
                            4 => &mut r.options.align,
                            _ => &mut r.copy,
                        };
                        *flag = !*flag;
                    }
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
                .id(SharedString::from(format!("out-{}", fmt.extension())))
                .w(px(78.0))
                .cursor_pointer()
                .child(fluent_checkbox(
                    t,
                    opts.formats.contains(&fmt),
                    fmt.extension().to_uppercase(),
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(r) = this.review.as_mut() {
                        let list = &mut r.options.formats;
                        if list.contains(&fmt) {
                            list.retain(|f| *f != fmt);
                        } else {
                            list.push(fmt);
                        }
                    }
                    cx.notify();
                })),
        );
    }
    let cover = if sub {
        None
    } else {
        app.thumbnails.get(r.path.clone(), &app.state)
    };
    let dest = r.output.lock().clone().unwrap_or_else(|| {
        let s = app.state.lock();
        s.batch_output
            .clone()
            .unwrap_or_else(|| s.paths.exports_dir.clone())
    });
    let output = r.output.clone();
    let chips = div()
        .flex()
        .flex_wrap()
        .gap(px(5.0))
        .children(r.labels.iter().enumerate().map(|(i, label)| {
            div()
                .id(("tag", i))
                .rounded(px(5.0))
                .bg(t.bg_control)
                .px(px(8.0))
                .py(px(4.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .max_w(px(190.0))
                .cursor_pointer()
                .hover(move |d| d.bg(t.bg_control_hover))
                .child(div().truncate().child(label.clone()))
                .child(fluent_icon("clear", 10.0, t.text_secondary))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(r) = &mut a.review {
                        r.labels.remove(i);
                    }
                    cx.notify();
                }))
        }));
    let details = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .when_some(r.rerun.as_ref(), |d, p| d.child(run_summary(t, p)))
        .when(reprocess, |d| {
            let (lt, ltl) = r.locked_counts;
            let has_locks = lt > 0 || ltl > 0;
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .when(has_locks, |box_d| {
                        box_d.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(5.0))
                                .bg(rgba(0xf59e0b16))
                                .border_1()
                                .border_color(rgba(0xf59e0b44))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("lock", 13.0, t.warning))
                                .child(div().text_xs().text_color(t.text_primary).child(format!(
                                    "{lt} text-locked and {ltl} translation-locked cue(s) — locked edits will be preserved when updating in-place."
                                ))),
                        )
                    })
                    .child(
                        div()
                            .id("reprocess-in-place")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(rv) = this.review.as_mut() {
                                    rv.update_in_place = !rv.update_in_place;
                                }
                                cx.notify();
                            }))
                            .child(fluent_checkbox(
                                t,
                                r.update_in_place,
                                "Update this project in-place (preserve locked edits & sync Editor)",
                            )),
                    ),
            )
        })
        .when(!export_only, |outer| {
            outer.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(div().text_color(t.text_secondary).child("Project title"))
                    .child(r.title.clone())
                    .when(r.queue && !sub, |d| {
                        d.child(
                            div()
                                .flex()
                                .gap(px(12.))
                                .child(profile_picker(app, t, r.model.clone(), false, cx))
                                .when(opts.translate, |d| {
                                    d.child(profile_picker(app, t, r.translator.clone(), true, cx))
                                }),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .child(language_picker(app, t, r.source.clone(), false, cx))
                            .when(!sub && r.queue && opts.translate, |d| {
                                d.child(language_picker(app, t, r.target.clone(), true, cx))
                            }),
                    )
                    .child(div().text_color(t.text_secondary).child("Tags"))
                    .child(r.tags.clone())
                    .when(!r.labels.is_empty(), |d| d.child(chips)),
            )
        })
        .when(!metadata && !sub && !export_only, |d| {
            let show_diar = r.queue && opts.diarize;
            let diar_cfg = opts.diarization.clone();
            let max_spin = r.diar_max_spin.clone();
            let sens_spin = r.diar_sens_spin.clone();
            let entity = cx.entity().downgrade();
            let entity_lbl = entity.clone();
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(if edit {
                        "Transcription options"
                    } else {
                        "Batch tasks"
                    }))
                    .child(tasks)
                    .when(show_diar, |box_d| {
                        box_d.child(diarization_controls(
                            t,
                            "review",
                            &diar_cfg,
                            max_spin,
                            sens_spin,
                            move |method, _, cx| {
                                let _ = entity.update(cx, |this, cx| {
                                    if let Some(rv) = this.review.as_mut() {
                                        rv.options.diarization.method = method;
                                    }
                                    cx.notify();
                                });
                            },
                            move |_, cx| {
                                let _ = entity_lbl.update(cx, |this, cx| {
                                    if let Some(rv) = this.review.as_mut() {
                                        rv.options.diarization.include_labels_in_export =
                                            !rv.options.diarization.include_labels_in_export;
                                    }
                                    cx.notify();
                                });
                            },
                        ))
                    }),
            )
        })
        .when((!sub && r.queue) || export_only, |d| {
            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Export subtitles"),
                    )
                    .child(formats)
                    .child(word_limit(
                        t,
                        "job-wrap",
                        opts.max_words_per_line,
                        cx.listener(|a, n: &usize, _, cx| {
                            if let Some(r) = &mut a.review {
                                r.options.max_words_per_line = *n;
                            }
                            cx.notify();
                        }),
                    ))
                    .when(opts.formats.is_empty(), |d| {
                        d.child(div().text_color(t.text_secondary).child(if export_only {
                            "Choose at least one format"
                        } else {
                            "Save in Hub only"
                        }))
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
                                        .id("change-folder")
                                        .child("Change...")
                                        .on_click(cx.listener(move |a, _, _, _| {
                                            pick_output(a.state.clone(), Some(output.clone()))
                                        })),
                                ),
                        )
                    }),
            )
        });
    let body = div()
        .flex()
        .gap(px(14.0))
        .pr(px(12.0))
        .child(
            group_box(t)
                .w(px(224.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(media_preview(t, cover, sub).w_full().h(px(110.0)))
                .child(
                    div().font_weight(FontWeight::SEMIBOLD).truncate().child(
                        r.path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    ),
                )
                .child(div().text_color(t.accent).child(ext.to_uppercase()))
                .child(
                    div().text_color(t.text_muted).truncate().child(
                        r.path
                            .parent()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                    ),
                )
                .when(editing_import && !sub, |d| {
                    let apply = div()
                        .id("apply-to-others")
                        .cursor_pointer()
                        .child(fluent_checkbox(t, r.apply_to_others, "Apply to other media"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(r) = this.review.as_mut() {
                                r.apply_to_others = !r.apply_to_others;
                            }
                            cx.notify();
                        }));
                    d.child(with_fluent_tooltip(
                        apply,
                        t,
                        "Copy tasks, profiles, output and storage to other pending media. Titles and tags stay separate.",
                        false,
                    ))
                })
                .when(!edit, |d| {
                    d.child(div().h(px(1.0)).bg(t.border_subtle))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("File storage"),
                        )
                        .child(
                            div()
                                .id("copy-import")
                                .cursor_pointer()
                                .child(fluent_checkbox(t, r.copy, "Copy into Hub"))
                                .on_click(cx.listener(|a, _, _, cx| {
                                    if let Some(r) = &mut a.review {
                                        r.copy = !r.copy;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().text_color(t.text_secondary).child(if r.copy {
                            "Keep the original and use a separate copy."
                        } else {
                            "Link the file in its current location."
                        }))
                }),
        )
        .child(details);
    Some(
        div()
            .id("review-backdrop")
            .when(app.import_queue.active.is_some(), |d| {
                d.on_drag_move::<ExternalPaths>(restore_drag_hover)
                    .drag_over::<ExternalPaths>(move |d, _, _, _| {
                        d.border_2().border_color(t.accent)
                    })
                    .on_drop(cx.listener(import_queue::append_drop))
            })
            .on_mouse_move(|ev, window, cx| {
                if !handle_scrollbar_drag_move(ev, window) {
                    handle_slider_drag_move(ev, window, cx);
                }
            })
            .on_mouse_up(MouseButton::Left, |_, _, _| {
                end_slider_drag();
                end_scrollbar_drag();
            })
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000088))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(812.0))
                    .max_w_full()
                    .max_h_full()
                    .p(px(18.0))
                    .rounded(px(10.0))
                    .bg(t.bg_popup)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .text_xs()
                    .text_color(t.text_primary)
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                        if export_only {
                            "Export saved subtitles"
                        } else if reprocess {
                            "Reprocess media"
                        } else if metadata {
                            "Edit project details"
                        } else if edit {
                            "Edit batch job"
                        } else if editing_import {
                            "Review file"
                        } else if sub {
                            "Import subtitles"
                        } else {
                            "Import media"
                        },
                    ))
                    .when_some(duplicate, |d, reason| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .p(px(10.))
                                .rounded(px(6.))
                                .bg(t.warning.opacity(0.09))
                                .border_1()
                                .border_color(t.warning.opacity(0.45))
                                .child(fluent_icon("info", 16., t.warning))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.))
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(reason),
                                        )
                                        .child("Importing again creates a separate item."),
                                )
                                .child(
                                    div()
                                        .id("confirm-duplicate")
                                        .debug_selector(|| "confirm-duplicate".into())
                                        .child(fluent_checkbox(
                                            t,
                                            r.allow_duplicate,
                                            "Import again",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(r) = this.review.as_mut() {
                                                r.allow_duplicate = !r.allow_duplicate;
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .min_h(px(0.0))
                            .flex_shrink_1()
                            .child(
                                div()
                                    .id("review-content")
                                    .max_h_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&r.scroll)
                                    .child(body),
                            )
                            .child(fluent_v_scrollbar(t, &r.scroll)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .pt(px(10.0))
                            .border_t_1()
                            .border_color(t.border_subtle)
                            .child(div().flex_1().text_color(t.text_secondary).child(
                                if export_only {
                                    "Uses the saved transcript without running speech recognition."
                                } else if reprocess {
                                    if r.update_in_place {
                                        "Updates the Hub project & open Editor in-place (preserves locked cues)."
                                    } else {
                                        "Creates a new copy in Hub; your existing result stays untouched."
                                    }
                                } else if checking {
                                    "Checking file contents for duplicates…"
                                } else if editing_import {
                                    "Changes apply when you run the import queue."
                                } else if !sub && r.queue {
                                    "Appears in Hub after successful processing."
                                } else {
                                    "Save in Hub"
                                },
                            ))
                            .child(
                                fluent_btn(t, false)
                                    .id("cancel-import")
                                    .child(if editing_import { "Back" } else { "Cancel" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cancel_review(this);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "apply-import",
                                    true,
                                    if checking {
                                        ActionGuard::disabled(
                                            "Checking file contents for duplicates…",
                                        )
                                    } else if blocked && !editing_import {
                                        ActionGuard::disabled(
                                            "Check Import again to confirm this duplicate",
                                        )
                                    } else if export_only && opts.formats.is_empty() {
                                        ActionGuard::disabled("Select an export format")
                                    } else {
                                        ActionGuard::ready(if editing_import {
                                            "Return to the import queue"
                                        } else {
                                            "Apply the selected settings"
                                        })
                                    },
                                    cx.listener(move |this, _, _, cx| {
                                        let Some(mut r) = this.review.take() else {
                                            return;
                                        };
                                        let (path, title, tags) = r.collect_fields(cx);
                                        let st = this.state.clone();
                                        if let Some(id) = r.project {
                                            let mut s = st.lock();
                                            if let Some(mut p) = s
                                                .media_projects
                                                .iter()
                                                .find(|p| p.id == id)
                                                .cloned()
                                            {
                                                p.title = title;
                                                p.tags = tags;
                                                p.source_lang = r.options.language;
                                                p.updated_at = chrono::Utc::now().to_rfc3339();
                                                s.save_media_project(p);
                                                s.sync_editor_metadata_from_hub(&id);
                                            }
                                        } else if let Some(idx) = r.editing {
                                            let mut s = st.lock();
                                            if let Some(item) = s.batch_queue.get_mut(idx) {
                                                item.title = title;
                                                item.tags = tags;
                                                item.options = r.options;
                                                item.status = "Queued".into();
                                                item.progress = 0.0;
                                                item.progress_detail.clear();
                                            }
                                        } else if let Some(p) = r.rerun {
                                            if export_only {
                                                reexport(st, p, r.options);
                                            } else {
                                                let mut s = st.lock();
                                                enqueue(
                                                    &mut s,
                                                    BatchQueueItem {
                                                        title,
                                                        tags,
                                                        path: path.display().to_string(),
                                                        options: r.options,
                                                        source_sha256: p.source_sha256,
                                                        project_id: Some(p.id),
                                                        update_in_place: r.update_in_place,
                                                        ..Default::default()
                                                    },
                                                );
                                                this.queue_page =
                                                    s.batch_queue.len().saturating_sub(1) / 12;
                                            }
                                        } else {
                                            let draft = import_queue::Draft {
                                                path,
                                                title,
                                                tags,
                                                options: r.options,
                                                copy: r.copy,
                                                queue: r.queue,
                                                allow_duplicate: r.allow_duplicate,
                                            };
                                            import_queue::save(this, draft, r.apply_to_others);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .debug_selector(|| "apply-import".into())
                                .child(if editing_import {
                                    "Save settings"
                                } else if export_only {
                                    "Export now"
                                } else if reprocess {
                                    "Add to queue"
                                } else if edit {
                                    "Save"
                                } else if !sub && r.queue {
                                    "Import and queue"
                                } else {
                                    "Import"
                                }),
                            ),
                    ),
            ),
    )
}

pub(super) fn import_file(
    state: &Arc<Mutex<AppState>>,
    mut path: PathBuf,
    source_sha256: Option<String>,
    title: String,
    tags: Vec<String>,
    queue: bool,
    copy: bool,
    options: BatchOptions,
) -> Result<(), String> {
    if !path.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Select a media or subtitle file.".into());
    }
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let sub = matches!(ext.as_str(), "srt" | "vtt" | "json");
    let mut tr = if sub {
        let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        match ext.as_str() {
            "json" => Transcript::from_json_compat(&raw).map_err(|e| e.to_string())?,
            "vtt" => import_vtt(&raw, title.clone()),
            _ => import_srt(&raw, title.clone()),
        }
    } else {
        if !matches!(
            ext.as_str(),
            "mp4"
                | "mkv"
                | "webm"
                | "avi"
                | "mov"
                | "opus"
                | "mp3"
                | "wav"
                | "flac"
                | "ogg"
                | "m4a"
                | "aac"
                | "wma"
        ) {
            return Err("Unsupported file type".into());
        }
        Transcript::new(&title, &options.language)
    };
    tr.title = title.clone();
    if options.language != "auto" {
        tr.source_language = options.language.clone();
    }
    if !sub && queue {
        let mut s = state.lock();
        enqueue(
            &mut s,
            BatchQueueItem {
                source_sha256,
                title,
                tags,
                copy,
                options,
                path: path.display().to_string(),
                ..Default::default()
            },
        );
        return Ok(());
    }
    let origin = path.display().to_string();
    if copy {
        path = copy_media(state, &path)?;
    }
    let mut s = state.lock();
    let source = path.display().to_string();
    s.save_batch_result(
        None,
        Some(origin),
        source_sha256,
        tags,
        title,
        (!sub).then(|| source.clone()),
        if sub { vec![source] } else { vec![] },
        &tr,
        tr.timeline_end(),
        !tr.speakers.is_empty(),
        "Imported".into(),
        tr.translator_id.clone(),
    )?;
    s.media_hub_page = 0;
    s.set_notice(InfoSeverity::Success, "Added to Hub.");
    Ok(())
}

pub(super) fn copy_media(
    state: &Arc<Mutex<AppState>>,
    path: &std::path::Path,
) -> Result<PathBuf, String> {
    let dir = state
        .lock()
        .paths
        .exports_dir
        .join("projects")
        .join(Transcript::default().id.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(path.file_name().ok_or("Missing filename")?);
    std::fs::copy(path, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

pub(super) fn enqueue(s: &mut AppState, mut job: BatchQueueItem) {
    job.status = "Queued".into();
    s.batch_queue.push(job);
    s.media_hub_tab = MediaHubTab::BatchProcess;
    s.set_notice(InfoSeverity::Success, "Queued for processing.");
    s.notify_ui();
}

pub(super) fn queue_linked(s: &mut AppState, path: PathBuf, source_sha256: Option<String>) {
    let options = BatchOptions::from_state(s);
    enqueue(
        s,
        BatchQueueItem {
            source_sha256,
            title: file_title(&path),
            path: path.display().to_string(),
            options,
            ..Default::default()
        },
    );
}

pub(super) fn add_tags(tags: &mut Vec<String>, raw: &str) {
    for part in raw.split([',', ';', '，', '\n', '\r']) {
        let value = part
            .trim()
            .trim_start_matches('#')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !value.is_empty()
            && !tags
                .iter()
                .any(|v| v.to_lowercase() == value.to_lowercase())
        {
            tags.push(value);
        }
    }
}
