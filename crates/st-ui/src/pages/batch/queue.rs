use super::*;

pub(super) fn profiles(
    s: &AppState,
    ready: &[st_core::AsrEngineProfile],
    o: &BatchOptions,
) -> Result<(st_core::AsrEngineProfile, st_core::TranslatorProfile), String> {
    let asr = ready
        .iter()
        .find(|p| p.id == o.asr_profile)
        .cloned()
        .ok_or("Choose an installed or verified speech model in Options.")?;
    let (kind, translator) = s.resolve_translator_by_id(&o.translator_profile);
    if o.translate {
        if !o
            .translator_profile
            .strip_prefix("web:")
            .is_some_and(|id| st_translate::FREE_WEB_PROVIDERS.iter().any(|p| p.id == id))
            && !s
                .profiles
                .translator_profiles
                .iter()
                .any(|p| p.id == o.translator_profile)
        {
            return Err("Choose an available translation method in Options.".into());
        }
        if kind == st_core::TranslatorKind::WhisperNativeToEnglish
            && (o.target != "en"
                || !s
                    .registry
                    .get(&asr.model_id)
                    .is_some_and(|m| m.spec.runtime == st_core::ModelRuntime::WhisperCpp))
        {
            return Err(
                "Whisper translation requires a Whisper model and English as the target.".into(),
            );
        }
    }
    Ok((asr, translator))
}

fn start_batch(app: &mut SpeechTranslateApp) {
    let (paths_list, config, registry, filter, rt, cancel) = {
        let mut s = app.state.lock();
        if s.batch_running {
            return;
        }
        let ready = s.ready_asr_profiles();
        let jobs = s
            .batch_queue
            .iter()
            .enumerate()
            .filter(|(_, item)| item.transcript.is_none())
            .map(|(idx, item)| {
                let pair = profiles(&s, &ready, &item.options)?;
                Ok((idx, item.clone(), pair))
            })
            .collect::<Result<Vec<_>, String>>();
        let list = match jobs {
            Ok(jobs) if jobs.is_empty() => return,
            Ok(jobs) => jobs,
            Err(reason) => {
                s.set_notice(InfoSeverity::Warning, reason);
                return;
            }
        };
        let cancel = CancellationToken::new();
        s.batch_log.begin(list.len());
        app.batch_terminal.open = true;
        s.batch_running = true;
        s.batch_cancel = Some(cancel.clone());
        s.play_sound("batch_start");
        s.log_event(
            "INFO",
            "batch",
            &format!("Processing {} queued files", list.len()),
        );
        let mut cfg = s.config.clone();
        if let Some(dir) = &s.batch_output {
            cfg.exports_dir = dir.display().to_string();
        }
        (
            list,
            cfg,
            s.registry.clone(),
            s.hallucination_packs.clone(),
            s.tokio_rt.clone(),
            cancel,
        )
    };

    let state = app.state.clone();
    rt.spawn(async move {
        let mut failed = false;
        let count = paths_list.len();
        for (number, (idx, item, (mut asr_p, tl_p))) in paths_list.into_iter().enumerate() {
            let opts = item.options;
            let file_path = item.path.clone();
            let pid = item.project_id;
            let mut config = config.clone();
            config.source_language = opts.language;
            config.target_language = opts.target;
            if let Some(dir) = opts.output {
                config.exports_dir = dir.display().to_string();
            }
            config.enable_translate = opts.translate;
            config.export_formats = opts.formats;
            config.audio.vad.enabled = opts.vad;
            asr_p.enable_vad = opts.vad;
            asr_p.enable_forced_alignment = opts.align;
            asr_p.params.word_timestamps = opts.align;
            asr_p.enable_diarization = opts.diarize;
            asr_p.diarization.method = opts.diarization_method;
            if cancel.is_cancelled() {
                break;
            }
            let (prog_tx, prog_rx) =
                tokio::sync::mpsc::unbounded_channel::<st_asr::BatchProgress>();
            let path = PathBuf::from(&file_path);
            let offset = {
                let mut s = state.lock();
                if let Some(job) = s.batch_queue.get_mut(idx) {
                    job.progress = 0.01;
                    job.progress_detail = "Starting…".into();
                }
                let title = if item.title.is_empty() {
                    file_title(&path)
                } else {
                    item.title.clone()
                };
                s.batch_log
                    .push("File", format!("{} of {count}   ·   {title}", number + 1));
                s.batch_log.elapsed()
            };
            let reader = tokio::spawn(super::terminal::listen(state.clone(), idx, offset, prog_rx));
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => None,
                result = process_media_file(
                    &path, &asr_p, &tl_p, &config, &registry, &filter, cancel.clone(),
                    Some(prog_tx), &item.title, opts.max_words_per_line,
                ) => Some(result),
            };
            if let Err(err) = reader.await {
                state
                    .lock()
                    .batch_log
                    .push("Warning", format!("Progress reader stopped. {err}"));
            }
            let result = result.filter(|_| !cancel.is_cancelled());
            let Some(result) = result else {
                state.lock().batch_queue[idx].status = "Cancelled".into();
                break;
            };
            match result {
                Ok(mut res) => {
                    if cancel.is_cancelled() {
                        state.lock().batch_queue[idx].status = "Cancelled".into();
                        break;
                    }
                    let path = if item.copy {
                        {
                            let mut s = state.lock();
                            s.batch_log
                                .push("Copying", "Adding media to the project library");
                            if let Some(job) = s.batch_queue.get_mut(idx) {
                                job.status = "Copying".into();
                                job.progress = job.progress.max(0.98);
                                job.progress_detail = "Adding media to the project library".into();
                            }
                            s.notify_ui();
                        }
                        match copy_media(&state, &path) {
                            Ok(p) => p,
                            Err(err) => {
                                failed = true;
                                let mut s = state.lock();
                                s.batch_log
                                    .push("Error", format!("Could not copy media. {err}"));
                                s.batch_queue[idx].status = format!("Copy failed: {err}");
                                continue;
                            }
                        }
                    } else {
                        path.clone()
                    };
                    let file_path = path.display().to_string();
                    res.transcript.media_path = Some(file_path.clone());
                    let mut s = state.lock();
                    if cancel.is_cancelled() {
                        s.batch_queue[idx].status = "Cancelled".into();
                        break;
                    }
                    for warning in res.helper_warnings.drain(..) {
                        s.batch_log.push("Warning", warning.clone());
                        s.push_log("WARN", "st_asr::helpers", warning);
                    }
                    s.batch_log
                        .push("Saving", "Writing the subtitle project and history");
                    if let Some(job) = s.batch_queue.get_mut(idx) {
                        job.progress = job.progress.max(0.98);
                        job.progress_detail = "Saving subtitle project and history".into();
                    }
                    let cue_count = res.transcript.segments.len();
                    let fname = item.title.clone();
                    let exp_strs: Vec<String> = res
                        .exported_paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect();
                    // In-place reprocess preserves locked edits & syncs directly into the open/cached Editor.
                    // Empty pending imports are also populated in-place.
                    let existing = s
                        .media_projects
                        .iter()
                        .find(|p| Some(&p.id) == pid.as_ref())
                        .cloned();
                    let origin = existing
                        .as_ref()
                        .and_then(|p| p.import_path.clone())
                        .unwrap_or_else(|| item.path.clone());
                    let is_empty_pending = existing.as_ref().is_some_and(|p| {
                        p.batch_run.is_none()
                            && p.cue_count == 0
                            && s.active_editor_project_id.as_ref() != Some(&p.id)
                    });
                    let do_in_place =
                        existing.is_some() && (item.update_in_place || is_empty_pending);
                    let target_existing = if do_in_place { existing } else { None };
                    let merged_transcript = if let Some(ref ex) = target_existing
                        && !is_empty_pending
                    {
                        let base_tr =
                            if s.active_editor_project_id.as_deref() == Some(ex.id.as_str()) {
                                Some(s.editor.transcript.clone())
                            } else {
                                ex.subtitle_json_path
                                    .as_deref()
                                    .and_then(|p| std::fs::read_to_string(p).ok())
                                    .and_then(|raw| Transcript::from_json_compat(&raw).ok())
                            };
                        match base_tr {
                            Some(old) => Transcript::merge_preserving_locks(&old, &res.transcript),
                            None => res.transcript.clone(),
                        }
                    } else {
                        res.transcript.clone()
                    };
                    let (locked_text_kept, locked_tl_kept) = merged_transcript
                        .segments
                        .iter()
                        .fold((0usize, 0usize), |(a, b), seg| {
                            (
                                a + usize::from(seg.text_locked),
                                b + usize::from(seg.translation_locked),
                            )
                        });
                    let proj = s.save_batch_result(
                        target_existing,
                        Some(origin),
                        item.source_sha256,
                        item.tags,
                        fname.clone(),
                        Some(file_path.clone()),
                        exp_strs,
                        &merged_transcript,
                        res.decoded_audio.duration_ms,
                        asr_p.enable_diarization,
                        asr_p.dropdown_label(),
                        config.enable_translate.then(|| tl_p.dropdown_label()),
                    );

                    let proj = match proj {
                        Ok(project) => project,
                        Err(err) => {
                            s.batch_log
                                .push("Error", format!("Could not save project. {err}"));
                            s.batch_queue[idx].status = format!("Error: {err}");
                            s.set_notice(
                                InfoSeverity::Error,
                                format!("Could not save batch result: {err}"),
                            );
                            failed = true;
                            continue;
                        }
                    };
                    if do_in_place && !is_empty_pending {
                        s.sync_editor_from_reprocess(
                            &proj.id,
                            &proj.updated_at,
                            merged_transcript.clone(),
                        );
                    }
                    // Save a grouped History session for this batch run
                    let sid = s.start_history_session(
                        "batch",
                        format!("Batch · {fname}"),
                        Some(file_path.clone()),
                        asr_p.enable_diarization && !res.transcript.speakers.is_empty(),
                    );
                    let to_col = if config.enable_translate {
                        config.target_language.to_uppercase()
                    } else {
                        String::new()
                    };
                    let tl_col = if config.enable_translate {
                        tl_p.dropdown_label()
                    } else {
                        "ASR Only".into()
                    };
                    for seg in &res.transcript.segments {
                        let sp_lbl = seg
                            .speaker_id
                            .as_deref()
                            .map(|id| res.transcript.speaker_display_name(id))
                            .unwrap_or_default();
                        s.record_history_entry_in_session(
                            &sid,
                            &sp_lbl,
                            &config.source_language.to_uppercase(),
                            &to_col,
                            &asr_p.dropdown_label(),
                            &tl_col,
                            &seg.text,
                            seg.translated_text.as_deref().unwrap_or(""),
                        );
                    }
                    s.end_history_session(&sid);
                    s.batch_log.push(
                        "Saved",
                        format!(
                            "{fname}   ·   {cue_count} cues   ·   {} exports",
                            res.exported_paths.len()
                        ),
                    );

                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = if locked_text_kept > 0 || locked_tl_kept > 0 {
                            format!(
                                "Done ({cue_count} cues · {} locked kept)",
                                locked_text_kept + locked_tl_kept
                            )
                        } else {
                            format!("Done ({cue_count} cues)")
                        };
                        item.progress = 1.0;
                        item.progress_detail.clear();
                        item.segments_count = cue_count;
                        item.transcript = Some(merged_transcript.clone());
                        item.project_id = Some(proj.id.clone());
                    }

                    s.set_notice(
                        InfoSeverity::Success,
                        format!("Saved '{fname}' ({cue_count} cues) to Hub & History."),
                    );
                }
                Err(e) => {
                    let mut s = state.lock();
                    if let Some(item) = s.batch_queue.get_mut(idx) {
                        item.status = format!("Error: {e}");
                    }
                    failed = true;
                    s.batch_log.push("Error", e.to_string());
                    s.play_sound("batch_error");
                    s.set_notice(InfoSeverity::Error, format!("Batch error: {e}"));
                }
            }
        }
        let mut s = state.lock();
        if cancel.is_cancelled() {
            s.set_notice(
                InfoSeverity::Info,
                "Batch cancelled. Run the queue to resume pending files.",
            );
        } else if !failed {
            s.play_sound("batch_complete");
        }
        if cancel.is_cancelled() {
            s.batch_log
                .push("Cancelled", "Run the queue to resume pending files");
            tracing::info!("Batch cancelled");
        } else if failed {
            s.batch_log.push(
                "Warning",
                "Batch finished with errors. Review failed files above.",
            );
            s.log_event("WARN", "batch", "Batch finished with errors");
        } else {
            s.batch_log.push(
                "Complete",
                "All queued files saved to the library and history",
            );
            s.log_event("INFO", "batch", "Batch complete");
        }
        s.batch_running = false;
        s.batch_cancel = None;
        s.notify_ui();
    });
}

pub(super) fn render_batch_queue_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    const PAGE: usize = 12;
    let (
        rows,
        running,
        reason,
        total,
        completed,
        failed_count,
        overall_progress,
        active_label,
        elapsed,
        profile,
        ready,
        dir,
    ) = {
        let s = app.state.lock();
        let total = s.batch_queue.len();
        app.queue_page = app.queue_page.min(total.saturating_sub(1) / PAGE);
        let rows = s
            .batch_queue
            .iter()
            .enumerate()
            .skip(app.queue_page * PAGE)
            .take(PAGE)
            .map(|(idx, j)| {
                let title = if j.title.is_empty() {
                    file_title(std::path::Path::new(&j.path))
                } else {
                    j.title.clone()
                };
                (
                    idx,
                    title,
                    j.path.clone(),
                    j.options.clone(),
                    j.status.clone(),
                    if j.transcript.is_some() {
                        1.0
                    } else {
                        j.progress.clamp(0.0, 1.0)
                    },
                    j.progress_detail.clone(),
                    j.project_id.clone(),
                    j.transcript.is_some(),
                    j.update_in_place,
                )
            })
            .collect::<Vec<_>>();
        let pending = s
            .batch_queue
            .iter()
            .filter(|j| j.transcript.is_none())
            .count();
        let completed = total - pending;
        let failed_count = s
            .batch_queue
            .iter()
            .filter(|j| j.status.starts_with("Error") || j.status.starts_with("Copy failed"))
            .count();
        let sum_progress: f32 = s
            .batch_queue
            .iter()
            .map(|j| {
                if j.transcript.is_some() {
                    1.0
                } else {
                    j.progress.clamp(0.0, 1.0)
                }
            })
            .sum();
        let overall_progress = if total == 0 {
            0.0
        } else {
            (sum_progress / total as f32).clamp(0.0, 1.0)
        };
        let active_label = s
            .batch_queue
            .iter()
            .enumerate()
            .find(|(_, j)| {
                j.transcript.is_none()
                    && !j.status.starts_with("Error")
                    && !j.status.starts_with("Copy failed")
                    && !matches!(j.status.as_str(), "Queued" | "Cancelled" | "")
            })
            .map(|(i, j)| {
                let name = if j.title.is_empty() {
                    file_title(std::path::Path::new(&j.path))
                } else {
                    j.title.clone()
                };
                format!("File {} of {total} · {name} · {}", i + 1, j.status)
            });
        let reason = if s.batch_running || pending == 0 {
            None
        } else {
            let ready = s.ready_asr_profiles();
            let mut seen = std::collections::HashSet::new();
            s.batch_queue
                .iter()
                .filter(|j| j.transcript.is_none())
                .find_map(|j| {
                    let o = &j.options;
                    if !seen.insert((
                        &o.asr_profile,
                        o.translate.then_some((&o.translator_profile, &o.target)),
                    )) {
                        return None;
                    }
                    profiles(&s, &ready, o)
                        .err()
                        .map(|msg| format!("{} · {msg}", j.title))
                })
        };
        (
            rows,
            s.batch_running,
            reason,
            total,
            completed,
            failed_count,
            overall_progress,
            active_label,
            s.batch_log.elapsed(),
            format!("{pending} pending  ·  {completed} completed"),
            pending > 0,
            s.batch_output
                .clone()
                .unwrap_or_else(|| s.paths.exports_dir.clone()),
        )
    };
    let mut list = div().flex().flex_col().gap(px(8.0)).pr(px(12.0));
    if total == 0 {
        list=list.child(div().p(px(30.0)).text_color(t.text_secondary).child("Drop audio or video here. Choose tasks and formats for each file before you run the queue."));
    }
    for (
        idx,
        title,
        path,
        options,
        status,
        progress,
        progress_detail,
        project_id,
        done,
        in_place,
    ) in rows
    {
        let card = super::cards::QueueCard {
            idx,
            title,
            path: path.into(),
            options,
            default_dir: &dir,
            status,
            progress,
            progress_detail,
            project_id,
            done,
            in_place,
            running,
        };
        list = list.child(card.render(app, t, cx));
    }
    let show_overall_bar = total > 0 && (running || completed > 0 || overall_progress > 0.0);
    let overall_pct = (overall_progress * 100.0).round() as u32;
    let all_done = !running && total > 0 && completed == total && failed_count == 0;
    let overall_color = if running {
        t.accent
    } else if failed_count > 0 {
        t.danger
    } else if all_done {
        t.success
    } else {
        t.warning
    };
    let overall_summary = if let Some(label) = active_label {
        label
    } else if running {
        format!("Processing queue · {completed}/{total} completed")
    } else if all_done {
        format!(
            "Batch complete · {total} file{} processed",
            if total == 1 { "" } else { "s" }
        )
    } else if failed_count > 0 {
        format!("{completed} of {total} completed · {failed_count} failed")
    } else {
        format!("{completed} of {total} completed")
    };
    let guard = if !ready {
        ActionGuard::disabled("Add a media file first")
    } else if let Some(msg) = reason {
        ActionGuard::disabled(msg)
    } else {
        ActionGuard::ready("Process pending files")
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().min_w(px(0.0)).truncate().child(profile))
                .when(!running, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id("batch-output")
                            .child("Choose output...")
                            .on_click(cx.listener(|a, _, _, _| pick_output(a.state.clone(), None))),
                    )
                })
                .child(
                    fluent_btn(t, false)
                        .id("outputs")
                        .child("Open folder")
                        .on_click(move |_, _, _| {
                            let dir = dir.clone();
                            std::thread::spawn(move || {
                                let _ = open::that(dir);
                            });
                        }),
                )
                .when(!running, |d| {
                    d.child(
                        guarded_btn(
                            t,
                            "run",
                            true,
                            guard,
                            cx.listener(|this, _, _, _| start_batch(this)),
                        )
                        .child("Run queue"),
                    )
                })
                .when(running, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id("cancel-batch")
                            .child("Cancel batch")
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(token) = &this.state.lock().batch_cancel {
                                    token.cancel();
                                }
                            })),
                    )
                }),
        )
        .when(show_overall_bar, |d| {
            let fill_frac = if running {
                overall_progress.max(0.02)
            } else {
                overall_progress
            };
            d.child(
                div()
                    .debug_selector(|| "batch-overall-progress".into())
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(8.0))
                    .bg(t.bg_card)
                    .border_1()
                    .border_color(if running || all_done || failed_count > 0 {
                        overall_color.opacity(0.45)
                    } else {
                        t.border_subtle
                    })
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .when(all_done, |r| {
                                r.child(fluent_icon("check", 13.0, overall_color))
                            })
                            .when(!all_done, |r| {
                                r.child(div().size(px(7.0)).rounded_full().bg(overall_color))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_primary)
                                    .child(overall_summary),
                            )
                            .when(running, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .child(fmt_duration_mmss(elapsed.as_millis() as u64)),
                                )
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(overall_color)
                                    .child(format!("{overall_pct}%")),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(t.bg_input)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(fill_frac))
                                    .rounded_full()
                                    .bg(overall_color),
                            ),
                    ),
            )
        })
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    div()
                        .id("batch-list")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&app.queue_scroll)
                        .child(list),
                )
                .child(fluent_v_scrollbar(t, &app.queue_scroll)),
        )
        .child(fluent_pagination_bar(
            t,
            "queue",
            app.queue_page,
            PAGE,
            total,
            cx.listener(|a, _, _, cx| {
                a.queue_page = 0;
                cx.notify();
            }),
            cx.listener(|a, _, _, cx| {
                a.queue_page = a.queue_page.saturating_sub(1);
                cx.notify();
            }),
            cx.listener(|a, _, _, cx| {
                a.queue_page += 1;
                cx.notify();
            }),
            cx.listener(move |a, _, _, cx| {
                a.queue_page = total.saturating_sub(1) / PAGE;
                cx.notify();
            }),
        ))
        .child(super::terminal::render(app, t, cx))
}

type OutputChoice = Arc<Mutex<Option<PathBuf>>>;
pub(super) fn pick_output(st: Arc<Mutex<AppState>>, job: Option<OutputChoice>) {
    pick_output_with_dirty(st, job, None);
}

pub(super) fn pick_output_with_dirty(
    st: Arc<Mutex<AppState>>,
    job: Option<OutputChoice>,
    dirty: Option<Arc<std::sync::atomic::AtomicBool>>,
) {
    let base = {
        let s = st.lock();
        s.batch_output
            .clone()
            .unwrap_or_else(|| s.paths.exports_dir.clone())
    };
    std::thread::spawn(move || {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Choose subtitle output folder")
            .set_directory(base)
            .pick_folder()
        {
            if let Some(job) = job {
                *job.lock() = Some(path);
            } else {
                st.lock().batch_output = Some(path);
            }
            if let Some(flag) = dirty {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            st.lock().notify_ui();
        }
    });
}

pub(super) fn profile_picker(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    selected: Arc<Mutex<String>>,
    translate: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let languages = app
        .review
        .as_ref()
        .filter(|_| translate)
        .map(|r| (r.source.clone(), r.target.clone()));
    render_profile_picker_in(&app.state, t, selected, translate, languages, None, cx)
}

pub(super) fn render_profile_picker_in<V: 'static>(
    state: &Arc<Mutex<AppState>>,
    t: FluentTheme,
    selected: Arc<Mutex<String>>,
    translate: bool,
    languages: Option<(Arc<Mutex<String>>, Arc<Mutex<String>>)>,
    dirty: Option<Arc<std::sync::atomic::AtomicBool>>,
    cx: &mut Context<V>,
) -> Div {
    let current = selected.lock().clone();
    let entries: Vec<(String, String)> = {
        let s = state.lock();
        if translate {
            let mut entries = s.translator_combobox_entries();
            if !entries.iter().any(|(id, _)| id == &current)
                && s.profiles
                    .translator_profiles
                    .iter()
                    .any(|p| p.id == current)
            {
                entries.insert(
                    0,
                    (
                        current.clone(),
                        s.resolve_translator_by_id(&current).1.dropdown_label(),
                    ),
                );
            }
            entries
        } else {
            s.ready_asr_profiles()
                .into_iter()
                .map(|p| (p.id.clone(), p.dropdown_label()))
                .collect()
        }
    };
    let label = entries
        .iter()
        .find(|(id, _)| id == &current)
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| {
            if translate {
                "Choose a method".into()
            } else {
                "Choose a ready model".into()
            }
        });
    let options = entries
        .into_iter()
        .map(|(id, label)| {
            let active = current == id;
            DropdownOption::simple(id, label, active)
        })
        .collect::<Vec<_>>();
    let st_click = Arc::clone(state);
    div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(div().text_color(t.text_secondary).child(if translate {
            "Translation method"
        } else {
            "Speech model"
        }))
        .child(
            combo_trigger(t, label, false)
                .id(if translate {
                    "job-translator"
                } else {
                    "job-asr"
                })
                .w_full()
                .h(px(32.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |_, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        let state = st_click.clone();
                        if options.is_empty() {
                            state.lock().set_notice(
                                InfoSeverity::Warning,
                                "Install a speech model or verify an API profile in Settings.",
                            );
                            return;
                        }
                        let languages = languages.clone();
                        let selection = selected.clone();
                        let dirty = dirty.clone();
                        DropdownPopupWindow::open(
                            state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(w, e.position, 330.),
                                width: 330.,
                                max_height: 360.,
                                searchable: true,
                                options: options.clone(),
                                on_select: Arc::new(move |id| {
                                    let fixed = state.lock().fixed_nmt_pair(&id);
                                    if let Some((source, target)) = &languages
                                        && let Some((a, b)) = fixed
                                    {
                                        *source.lock() = a;
                                        *target.lock() = b;
                                    }
                                    *selection.lock() = id;
                                    if let Some(flag) = &dirty {
                                        flag.store(true, std::sync::atomic::Ordering::Relaxed);
                                    }
                                    state.lock().notify_ui();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        )
}

pub(super) fn language_picker(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    selection: Arc<Mutex<String>>,
    target: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let profile_id = app.review.as_ref().map(|r| {
        if target {
            r.translator.lock().clone()
        } else {
            r.model.lock().clone()
        }
    });
    render_language_picker_in(
        &app.state,
        t,
        selection,
        profile_id.as_deref(),
        target,
        None,
        cx,
    )
}

pub(super) fn render_language_picker_in<V: 'static>(
    state: &Arc<Mutex<AppState>>,
    t: FluentTheme,
    selection: Arc<Mutex<String>>,
    profile_id: Option<&str>,
    target: bool,
    dirty: Option<Arc<std::sync::atomic::AtomicBool>>,
    cx: &mut Context<V>,
) -> Div {
    let (langs, flags, codes) = {
        let s = state.lock();
        (
            if let Some(id) = profile_id {
                if target {
                    s.translator_targets(id)
                } else {
                    s.profiles
                        .asr_profiles
                        .iter()
                        .find(|p| p.id == id)
                        .and_then(|p| s.registry.get(&p.model_id))
                        .map(|m| st_core::languages_for_asr_model(&m.spec, &s.lang_cache))
                        .unwrap_or_else(|| s.source_languages_for_active_asr())
                }
            } else {
                Vec::new()
            },
            s.config.show_language_flags,
            s.config.show_language_codes,
        )
    };
    let mut code = selection.lock().clone();
    if !langs.iter().any(|l| l.code.eq_ignore_ascii_case(&code)) {
        if let Some(first) = langs.first() {
            code = first.code.clone();
            *selection.lock() = code.clone();
        }
    }
    let label = state.lock().language_display(&code);
    let opts = langs
        .iter()
        .map(|l| {
            DropdownOption::language(
                l.code.clone(),
                l.name.clone(),
                flags,
                codes,
                code.eq_ignore_ascii_case(&l.code),
            )
        })
        .collect::<Vec<_>>();
    let st_click = Arc::clone(state);
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(div().text_color(t.text_secondary).child(if target {
            "Translate to"
        } else {
            "Source language"
        }))
        .child(
            combo_trigger_with_flag(t, flags.then_some(code.as_str()), label, false)
                .id(if target {
                    "batch-target"
                } else {
                    "batch-source"
                })
                .w_full()
                .h(px(32.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |_, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        let selected = selection.clone();
                        let state = st_click.clone();
                        let dirty = dirty.clone();
                        DropdownPopupWindow::open(
                            state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(w, e.position, 280.0),
                                width: 280.0,
                                max_height: 350.0,
                                searchable: true,
                                options: opts.clone(),
                                on_select: Arc::new(move |val| {
                                    *selected.lock() = val;
                                    if let Some(flag) = &dirty {
                                        flag.store(true, std::sync::atomic::Ordering::Relaxed);
                                    }
                                    state.lock().notify_ui();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        )
}
