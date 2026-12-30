use super::burn_in::{
    BurnInOptions, EncodeSpeed, VideoContainer, VideoQuality, burn_subtitles_into_video,
    is_video_file,
};
use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Job {
    pub(super) transcript: Transcript,
    pub(super) options: ExportOptions,
    pub(super) formats: Vec<ExportFormat>,
    pub(super) burn_in: Option<BurnInOptions>,
    pub(super) video_path: Option<PathBuf>,
    pub(super) audio_index: usize,
    pub(super) duration_ms: u64,
    pub(super) dir: PathBuf,
    pub(super) output_dir: Option<PathBuf>,
    pub(super) status: String,
    pub(super) progress: usize,
    pub(super) video_progress: f32,
}

impl Job {
    fn total_steps(&self) -> f32 {
        (self.formats.len() + usize::from(self.burn_in.is_some())).max(1) as f32
    }

    fn progress_fraction(&self) -> f32 {
        let done = self.progress as f32 + self.video_progress.clamp(0.0, 1.0);
        (done / self.total_steps()).clamp(0.0, 1.0)
    }
}

#[derive(Default)]
pub(super) struct Queue {
    pub(super) jobs: Vec<Job>,
    pub(super) running: bool,
    pub(super) dirty: bool,
    pub(super) cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(in crate::editor_window) struct Delivery {
    pub(super) queue: Arc<Mutex<Queue>>,
    formats: Option<Vec<ExportFormat>>,
    options: ExportOptions,
    burn_in: BurnInOptions,
    dir: Arc<Mutex<Option<PathBuf>>>,
    pub(super) track: Arc<Mutex<Option<usize>>>,
    config_scroll: ScrollHandle,
    scroll: ScrollHandle,
    page: usize,
}

impl Delivery {
    pub(in crate::editor_window) fn needs_refresh(&self) -> bool {
        let mut q = self.queue.lock();
        std::mem::take(&mut q.dirty)
    }

    pub(super) fn cancel(&self) {
        let mut q = self.queue.lock();
        q.cancel.store(true, Ordering::Relaxed);
        q.dirty = true;
    }

    pub(super) fn start(&self) {
        let queue = self.queue.clone();
        let cancel = {
            let mut q = queue.lock();
            if q.running {
                return;
            }
            q.running = true;
            q.cancel = Arc::new(AtomicBool::new(false));
            q.cancel.clone()
        };
        std::thread::spawn(move || {
            loop {
                if cancel.load(Ordering::Relaxed) {
                    let mut q = queue.lock();
                    q.running = false;
                    q.dirty = true;
                    return;
                }
                let (idx, tr, opts, formats, burn_in, video_path, audio_index, duration_ms, dir) = {
                    let mut q = queue.lock();
                    let Some(idx) = q.jobs.iter().position(|j| j.status == "Queued") else {
                        q.running = false;
                        q.dirty = true;
                        return;
                    };
                    q.dirty = true;
                    let j = &mut q.jobs[idx];
                    j.status = if !j.formats.is_empty() {
                        "Writing subtitles".into()
                    } else {
                        "Encoding video…".into()
                    };
                    (
                        idx,
                        j.transcript.clone(),
                        j.options.clone(),
                        j.formats.clone(),
                        j.burn_in.clone(),
                        j.video_path.clone(),
                        j.audio_index,
                        j.duration_ms,
                        j.dir.clone(),
                    )
                };
                let stem = format!("{} - {}", tr.title, tr.track_name).replace(
                    ['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\n', '\r'],
                    "_",
                );
                let run_dir = st_core::export_run_dir(&dir, &tr.title);
                {
                    let mut q = queue.lock();
                    if let Some(j) = q.jobs.get_mut(idx) {
                        j.output_dir = Some(run_dir.clone());
                    }
                    q.dirty = true;
                }
                let mut error = None;
                for fmt in formats {
                    if cancel.load(Ordering::Relaxed) {
                        error = Some("Cancelled".into());
                        break;
                    }
                    match export_transcript_to_file(&tr, &run_dir, &stem, fmt, &opts) {
                        Ok(_) => {
                            let mut q = queue.lock();
                            if let Some(j) = q.jobs.get_mut(idx) {
                                j.progress += 1;
                                q.dirty = true;
                            }
                        }
                        Err(e) => {
                            error = Some(e.to_string());
                            break;
                        }
                    }
                }
                if error.is_none()
                    && let Some(burn) = burn_in
                {
                    let Some(video) = video_path else {
                        error = Some("No video file attached for burn-in.".into());
                        let mut q = queue.lock();
                        if let Some(j) = q.jobs.get_mut(idx) {
                            j.status = error.unwrap_or_default();
                        }
                        q.dirty = true;
                        continue;
                    };
                    {
                        let mut q = queue.lock();
                        if let Some(j) = q.jobs.get_mut(idx) {
                            j.status = format!("Encoding {}…", burn.container.label());
                        }
                        q.dirty = true;
                    }
                    let q_prog = queue.clone();
                    let label = burn.container.label();
                    match burn_subtitles_into_video(
                        &video,
                        &tr,
                        &opts,
                        &burn,
                        audio_index,
                        duration_ms,
                        &run_dir,
                        &stem,
                        &cancel,
                        move |frac| {
                            let mut q = q_prog.lock();
                            if let Some(j) = q.jobs.get_mut(idx) {
                                j.video_progress = frac;
                                j.status = format!(
                                    "Encoding {label} · {}%",
                                    (frac * 100.0).round() as u32
                                );
                            }
                            q.dirty = true;
                        },
                    ) {
                        Ok(_) => {
                            let mut q = queue.lock();
                            if let Some(j) = q.jobs.get_mut(idx) {
                                j.video_progress = 1.0;
                            }
                            q.dirty = true;
                        }
                        Err(e) => {
                            error = Some(e);
                        }
                    }
                }
                let mut q = queue.lock();
                if let Some(j) = q.jobs.get_mut(idx) {
                    j.status = error.unwrap_or_else(|| "Complete".into());
                }
                q.dirty = true;
            }
        });
    }
}

impl SubtitleEditorWindow {
    pub(in crate::editor_window) fn delivery_page(
        &mut self,
        t: FluentTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let (tracks, base, active, media_path, audio_index, duration_ms, has_other_tracks) = {
            let s = self.state.lock();
            let tr = &s.editor.transcript;
            let tracks = tracks::rows(tr, false)
                .into_iter()
                .filter(|lane| !lane.linked())
                .map(|lane| (lane.name(tr), lane.segments(tr).len(), lane.other()))
                .collect::<Vec<_>>();
            (
                tracks,
                s.paths.exports_dir.clone(),
                tr.track_index(),
                tr.media_path.clone(),
                s.editor.audio_index,
                s.editor.video_duration_ms.max(s.editor.duration_ms),
                !tr.other_tracks.is_empty(),
            )
        };
        let video_path = media_path
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| is_video_file(p));
        let has_video = video_path.is_some();
        let video_filename = video_path
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned());

        let target = self.delivery.track.clone();
        let selected = target.lock().unwrap_or(active).min(tracks.len() - 1);
        let selected_other = tracks[selected].2;
        let empty = tracks[selected].1 == 0;
        let picker = combo_trigger(
            t,
            format!("{}   ·   {} cues", tracks[selected].0, tracks[selected].1),
            false,
        )
        .id("delivery-track")
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                let target = target.clone();
                let queue = a.delivery.queue.clone();
                DropdownPopupWindow::open(
                    a.state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(w, e.position, 300.),
                        width: 300.,
                        max_height: 300.,
                        searchable: tracks.len() > 8,
                        options: tracks
                            .iter()
                            .enumerate()
                            .map(|(i, (name, count, _))| {
                                DropdownOption::simple(
                                    i.to_string(),
                                    format!("{name}   ·   {count} cues"),
                                    i == selected,
                                )
                            })
                            .collect(),
                        on_select: Arc::new(move |v| {
                            if let Ok(index) = v.parse() {
                                *target.lock() = Some(index);
                                queue.lock().dirty = true;
                            }
                        }),
                    },
                    cx,
                );
            }),
        );
        let dir = self.delivery.dir.lock().clone().unwrap_or(base);
        let formats = self
            .delivery
            .formats
            .get_or_insert_with(|| vec![ExportFormat::Srt])
            .clone();
        let opts = self.delivery.options.clone();
        let burn = self.delivery.burn_in.clone();

        let (jobs, total, running) = {
            let q = self.delivery.queue.lock();
            let total = q.jobs.len();
            self.delivery.page = self.delivery.page.min(total.saturating_sub(1) / 10);
            let rows = q
                .jobs
                .iter()
                .enumerate()
                .skip(self.delivery.page * 10)
                .take(10)
                .map(|(i, j)| {
                    (
                        i,
                        format!("{}   ·   {}", j.transcript.title, j.transcript.track_name),
                        j.status.clone(),
                        j.progress_fraction(),
                        j.formats
                            .iter()
                            .map(|f| f.extension().to_uppercase())
                            .collect::<Vec<_>>(),
                        j.burn_in.as_ref().map(|b| {
                            format!(
                                "{} · {}",
                                b.container.label(),
                                if b.include_all_tracks {
                                    "All tracks"
                                } else {
                                    "Hardcoded"
                                }
                            )
                        }),
                        j.output_dir.clone().unwrap_or_else(|| j.dir.clone()),
                    )
                })
                .collect::<Vec<_>>();
            (rows, total, q.running)
        };
        let pending = self
            .delivery
            .queue
            .lock()
            .jobs
            .iter()
            .any(|j| j.status == "Queued");

        let can_enqueue = !empty && (!formats.is_empty() || (burn.enabled && has_video));
        let enqueue_reason = if empty {
            "Add at least one cue first"
        } else if burn.enabled && !has_video && formats.is_empty() {
            "Attach a video file in Edit or select at least one subtitle format"
        } else if burn.enabled && !has_video {
            "Attach a video file in Edit before enabling video burn-in"
        } else {
            "Choose a subtitle format or enable video burn-in"
        };
        let can_enqueue = can_enqueue && (!burn.enabled || has_video);

        let burn_in_card = div()
            .debug_selector(|| "deliver-burn-in-card".into())
            .p(px(12.0))
            .rounded(px(7.0))
            .bg(if burn.enabled {
                t.accent.opacity(0.07)
            } else {
                t.bg_input
            })
            .border_1()
            .border_color(if burn.enabled {
                t.accent.opacity(0.45)
            } else {
                t.border_subtle
            })
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .id("deliver-burn-in-toggle")
                    .debug_selector(|| "deliver-burn-in-toggle".into())
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .on_click(cx.listener(|a, _, _, cx| {
                        a.delivery.burn_in.enabled = !a.delivery.burn_in.enabled;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(fluent_icon(
                                "overlay",
                                15.0,
                                if burn.enabled {
                                    t.accent
                                } else {
                                    t.text_secondary
                                },
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child("Hardcode into video"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_secondary)
                                            .child("Burn subtitles permanently into video frames"),
                                    ),
                            ),
                    )
                    .child(fluent_switch(t, burn.enabled)),
            )
            .when_some(video_filename, |d, name| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .bg(t.bg_card)
                        .border_1()
                        .border_color(t.border_subtle)
                        .child(fluent_icon("check", 12.0, t.success))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(format!("Source video: {name}")),
                        ),
                )
            })
            .when(!has_video, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(5.0))
                        .bg(rgba(0xf59e0b16))
                        .border_1()
                        .border_color(rgba(0xf59e0b44))
                        .child(fluent_icon("info", 12.0, t.warning))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(11.0))
                                .text_color(t.warning)
                                .whitespace_normal()
                                .child("Attach a video file in Edit to render a burned-in video."),
                        ),
                )
            })
            .when(burn.enabled, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_color(t.text_secondary).child("Container"))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(burn.container.codec_summary()),
                                ),
                        )
                        .child(div().flex().gap(px(6.0)).children(
                            VideoContainer::ALL.into_iter().map(|c| {
                                let active = burn.container == c;
                                fluent_btn(t, false)
                                    .id(SharedString::from(format!("burn-fmt-{}", c.ext())))
                                    .flex_1()
                                    .h(px(26.0))
                                    .when(active, |el| {
                                        el.bg(t.accent.opacity(0.14))
                                            .border_color(t.accent)
                                            .text_color(t.accent)
                                    })
                                    .child(c.label())
                                    .on_click(cx.listener(move |a, _, _, cx| {
                                        a.delivery.burn_in.container = c;
                                        cx.notify();
                                    }))
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_color(t.text_secondary).child("Quality"))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(format!("CRF {}", burn.quality.crf(burn.container))),
                                ),
                        )
                        .child(div().flex().gap(px(6.0)).children(
                            VideoQuality::ALL.into_iter().map(|q| {
                                let active = burn.quality == q;
                                fluent_btn(t, false)
                                    .id(SharedString::from(format!("burn-q-{}", q.label())))
                                    .flex_1()
                                    .h(px(26.0))
                                    .when(active, |el| {
                                        el.bg(t.accent.opacity(0.14))
                                            .border_color(t.accent)
                                            .text_color(t.accent)
                                    })
                                    .child(q.label())
                                    .on_click(cx.listener(move |a, _, _, cx| {
                                        a.delivery.burn_in.quality = q;
                                        cx.notify();
                                    }))
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(div().text_color(t.text_secondary).child("Encoding speed"))
                        .child(div().flex().gap(px(6.0)).children(
                            EncodeSpeed::ALL.into_iter().map(|sp| {
                                let active = burn.speed == sp;
                                fluent_btn(t, false)
                                    .id(SharedString::from(format!("burn-sp-{}", sp.label())))
                                    .flex_1()
                                    .h(px(26.0))
                                    .when(active, |el| {
                                        el.bg(t.accent.opacity(0.14))
                                            .border_color(t.accent)
                                            .text_color(t.accent)
                                    })
                                    .child(sp.label())
                                    .on_click(cx.listener(move |a, _, _, cx| {
                                        a.delivery.burn_in.speed = sp;
                                        cx.notify();
                                    }))
                            }),
                        )),
                )
                .when(has_other_tracks, |inner| {
                    inner.child(
                        div()
                            .id("burn-all-tracks")
                            .cursor_pointer()
                            .child(fluent_checkbox(
                                t,
                                burn.include_all_tracks,
                                "Include all subtitle tracks in burned video",
                            ))
                            .on_click(cx.listener(|a, _, _, cx| {
                                a.delivery.burn_in.include_all_tracks =
                                    !a.delivery.burn_in.include_all_tracks;
                                cx.notify();
                            })),
                    )
                })
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .whitespace_normal()
                        .child("Uses FFmpeg with full ASS cue styling (font, size, colors, outline, shadow, position) and preserves the active audio stream."),
                )
            });

        let config =
            group_box(t)
                .w_full()
                .flex()
                .flex_col()
                .gap(px(13.0))
                .child(section_label(t, "SUBTITLE TRACK"))
                .child(picker)
                .child(section_label(t, "SUBTITLE FILES"))
                .child(div().flex().flex_wrap().gap(px(12.0)).children(
                    ExportFormat::all().iter().map(|&fmt| {
                        div()
                            .id(fmt.extension())
                            .cursor_pointer()
                            .child(fluent_checkbox(
                                t,
                                formats.contains(&fmt),
                                fmt.extension().to_uppercase(),
                            ))
                            .on_click(cx.listener(move |a, _, _, cx| {
                                let f = a.delivery.formats.get_or_insert_default();
                                if f.contains(&fmt) {
                                    f.retain(|v| v != &fmt);
                                } else {
                                    f.push(fmt);
                                }
                                cx.notify();
                            }))
                    }),
                ))
                .child(
                    div()
                        .text_color(t.text_secondary)
                        .flex().flex_col().gap(px(4.))
                        .when(formats.contains(&ExportFormat::Ass), |d| d.child("ASS · Font, size, emphasis, colors, outline, shadow and position"))
                        .when(formats.contains(&ExportFormat::Vtt), |d| d.child("VTT · Bold, italic, underline and placement. Other styles are omitted."))
                        .when(formats.contains(&ExportFormat::Json), |d| d.child("JSON · All editable tracks, timing and cue styles"))
                        .when(formats.iter().any(|f| !matches!(f, ExportFormat::Ass | ExportFormat::Vtt | ExportFormat::Json)), |d| {
                            let names = formats.iter().filter(|f| !matches!(f, ExportFormat::Ass | ExportFormat::Vtt | ExportFormat::Json))
                                .map(|f| f.extension().to_uppercase()).collect::<Vec<_>>().join(", ");
                            d.child(div().text_color(t.warning).child(format!("{names} · Cue styling will be omitted")))
                        }),
                )
                .child(section_label(t, "CAPTIONS"))
                .children(
                    [
                        ("Translation", opts.use_translated),
                        ("Bilingual", opts.bilingual),
                        ("Speaker labels", opts.include_speaker_labels),
                    ]
                    .into_iter()
                    .map(|(label, on)| {
                        div()
                            .id(label)
                            .cursor_pointer()
                            .child(fluent_checkbox(t, on, label))
                            .on_click(cx.listener(move |a, _, _, cx| {
                                let o = &mut a.delivery.options;
                                match label {
                                    "Translation" => {
                                        o.use_translated = !on;
                                        o.bilingual = false;
                                    }
                                    "Bilingual" => {
                                        o.bilingual = !on;
                                        o.use_translated = false;
                                    }
                                    _ => o.include_speaker_labels = !on,
                                }
                                cx.notify();
                            }))
                    }),
                )
                .child(section_label(t, "VIDEO BURN-IN"))
                .child(burn_in_card)
                .child(section_label(t, "DESTINATION"))
                .child(
                    div()
                        .text_color(t.text_secondary)
                        .whitespace_normal()
                        .child(dir.display().to_string()),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .whitespace_normal()
                        .child("Each export is grouped into a {name}_{timestamp} subfolder."),
                )
                .child(
                    fluent_btn(t, false)
                        .id("choose-dir")
                        .child("Choose folder...")
                        .on_click(cx.listener(|a, _, _, _| {
                            let dest = a.delivery.dir.clone();
                            let q = a.delivery.queue.clone();
                            std::thread::spawn(move || {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    *dest.lock() = Some(dir);
                                    q.lock().dirty = true;
                                }
                            });
                        })),
                )
                .child(
                    guarded_btn(
                        t,
                        "enqueue-export",
                        true,
                        ActionGuard::check(can_enqueue, "Queue this snapshot", enqueue_reason),
                        cx.listener(move |a, _, _, cx| {
                            let mut tr = a.state.lock().editor.transcript.clone();
                            if let Some(index) = selected_other {
                                tr.activate_track(index);
                            }
                            a.delivery.queue.lock().jobs.push(Job {
                                transcript: tr,
                                formats: formats.clone(),
                                options: opts.clone(),
                                burn_in: burn.enabled.then(|| burn.clone()),
                                video_path: video_path.clone(),
                                audio_index,
                                duration_ms,
                                dir: dir.clone(),
                                output_dir: None,
                                status: "Queued".into(),
                                progress: 0,
                                video_progress: 0.0,
                            });
                            cx.notify();
                        }),
                    )
                    .child("Add to queue"),
                );

        div()
            .flex()
            .p(px(16.0))
            .gap(px(16.0))
            .flex_1()
            .min_h(px(0.0))
            .text_xs()
            .child(
                div()
                    .relative()
                    .w(px(384.0))
                    .h_full()
                    .child(
                        div()
                            .id("deliver-config")
                            .size_full()
                            .pr(px(12.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.delivery.config_scroll)
                            .child(config),
                    )
                    .child(fluent_v_scrollbar(t, &self.delivery.config_scroll)),
            )
            .child(
                group_box(t)
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(div().text_lg().child(format!("Export queue ({total})")))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when(running, |d| {
                                        d.child(
                                            fluent_btn(t, false)
                                                .id("cancel-exports")
                                                .child("Cancel")
                                                .on_click(cx.listener(|a, _, _, cx| {
                                                    a.delivery.cancel();
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .child(
                                        guarded_btn(
                                            t,
                                            "start-exports",
                                            true,
                                            ActionGuard::check(
                                                pending && !running,
                                                "Run all queued exports",
                                                "Queue an export first",
                                            ),
                                            cx.listener(|a, _, _, cx| {
                                                a.delivery.start();
                                                cx.notify();
                                            }),
                                        )
                                        .child(if running { "Exporting..." } else { "Start queue" }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h(px(0.0))
                            .child(
                                div()
                                    .id("export-jobs")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.delivery.scroll)
                                    .when(total == 0, |d| {
                                        d.child(
                                            div()
                                                .text_color(t.text_secondary)
                                                .child("Choose subtitle formats or enable video burn-in, then add a snapshot to the queue."),
                                        )
                                    })
                                    .children(jobs.into_iter().map(
                                        |(i, title, status, frac, fmts, burn_tag, path)| {
                                            let failed = status.contains("failed")
                                                || status.contains("Cancelled")
                                                || status.contains("missing");
                                            let done = status == "Complete";
                                            let bar_col = if failed {
                                                t.danger
                                            } else if done {
                                                t.success
                                            } else {
                                                t.accent
                                            };
                                            div()
                                                .flex()
                                                .items_center()
                                                .p(px(10.0))
                                                .gap(px(8.0))
                                                .border_b_1()
                                                .border_color(t.border_subtle)
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w(px(0.0))
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(6.0))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(6.0))
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w(px(0.0))
                                                                        .font_weight(FontWeight::SEMIBOLD)
                                                                        .truncate()
                                                                        .child(title),
                                                                )
                                                                .when_some(burn_tag, |d, tag| {
                                                                    d.child(badge(
                                                                        t.accent.opacity(0.14),
                                                                        t.accent,
                                                                        format!("VIDEO · {tag}"),
                                                                    ))
                                                                }),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(8.0))
                                                                .text_color(if failed {
                                                                    t.danger
                                                                } else {
                                                                    t.text_secondary
                                                                })
                                                                .when(!fmts.is_empty(), |d| {
                                                                    d.child(fmts.join(", "))
                                                                        .child("·")
                                                                })
                                                                .child(status),
                                                        )
                                                        .child(
                                                            div()
                                                                .h(px(4.0))
                                                                .rounded_full()
                                                                .overflow_hidden()
                                                                .bg(t.bg_control)
                                                                .child(
                                                                    div()
                                                                        .h_full()
                                                                        .w(relative(frac))
                                                                        .bg(bar_col),
                                                                ),
                                                        ),
                                                )
                                                .child(guarded_icon_btn(
                                                    t,
                                                    ("folder", i),
                                                    "folder",
                                                    false,
                                                    ActionGuard::ready("Open output folder"),
                                                    move |_, _, _| {
                                                        let dir = path.clone();
                                                        std::thread::spawn(move || {
                                                            let _ = open::that(dir);
                                                        });
                                                    },
                                                ))
                                                .when(!running, |d| {
                                                    d.child(guarded_icon_btn(
                                                        t,
                                                        ("remove", i),
                                                        "trash",
                                                        false,
                                                        ActionGuard::ready("Remove job from queue"),
                                                        cx.listener(move |a, _, _, cx| {
                                                            a.delivery.queue.lock().jobs.remove(i);
                                                            cx.notify();
                                                        }),
                                                    ))
                                                })
                                        },
                                    )),
                            )
                            .child(fluent_v_scrollbar(t, &self.delivery.scroll)),
                    )
                    .child(fluent_pagination_bar(
                        t,
                        "delivery",
                        self.delivery.page,
                        10,
                        total,
                        cx.listener(|a, _, _, cx| {
                            a.delivery.page = 0;
                            cx.notify();
                        }),
                        cx.listener(|a, _, _, cx| {
                            a.delivery.page = a.delivery.page.saturating_sub(1);
                            cx.notify();
                        }),
                        cx.listener(|a, _, _, cx| {
                            a.delivery.page += 1;
                            cx.notify();
                        }),
                        cx.listener(move |a, _, _, cx| {
                            a.delivery.page = total.saturating_sub(1) / 10;
                            cx.notify();
                        }),
                    )),
            )
    }
}
