use super::*;
use std::path::PathBuf;

pub(super) struct Job {
    pub(super) transcript: Transcript,
    pub(super) options: ExportOptions,
    pub(super) formats: Vec<ExportFormat>,
    pub(super) dir: PathBuf,
    pub(super) status: String,
    pub(super) progress: usize,
}

#[derive(Default)]
pub(super) struct Queue {
    pub(super) jobs: Vec<Job>,
    pub(super) running: bool,
    pub(super) dirty: bool,
}

#[derive(Default)]
pub(in crate::editor_window) struct Delivery {
    pub(super) queue: Arc<Mutex<Queue>>,
    formats: Option<Vec<ExportFormat>>,
    options: ExportOptions,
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

    pub(super) fn start(&self) {
        let queue = self.queue.clone();
        {
            let mut q = queue.lock();
            if q.running {
                return;
            }
            q.running = true;
        }
        std::thread::spawn(move || {
            loop {
                let (idx, tr, opts, formats, dir) = {
                    let mut q = queue.lock();
                    let Some(idx) = q.jobs.iter().position(|j| j.status == "Queued") else {
                        q.running = false;
                        q.dirty = true;
                        return;
                    };
                    q.dirty = true;
                    let j = &mut q.jobs[idx];
                    j.status = "Writing".into();
                    (
                        idx,
                        j.transcript.clone(),
                        j.options.clone(),
                        j.formats.clone(),
                        j.dir.clone(),
                    )
                };
                let stem = format!("{} - {}", tr.title, tr.track_name).replace(
                    ['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\n', '\r'],
                    "_",
                );
                let mut error = None;
                for fmt in formats {
                    match export_transcript_to_file(&tr, &dir, &stem, fmt, &opts) {
                        Ok(_) => {
                            let mut q = queue.lock();
                            q.jobs[idx].progress += 1;
                            q.dirty = true;
                        }
                        Err(e) => {
                            error = Some(e.to_string());
                            break;
                        }
                    }
                }
                let mut q = queue.lock();
                q.jobs[idx].status = error.unwrap_or_else(|| "Complete".into());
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
        let (tracks, base, active) = {
            let s = self.state.lock();
            let tr = &s.editor.transcript;
            let tracks = tracks::rows(tr, false)
                .into_iter()
                .filter(|lane| !lane.linked())
                .map(|lane| (lane.name(tr), lane.segments(tr).len(), lane.other()))
                .collect::<Vec<_>>();
            (tracks, s.paths.exports_dir.clone(), tr.track_index())
        };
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
                        j.progress,
                        j.formats
                            .iter()
                            .map(|f| f.extension().to_uppercase())
                            .collect::<Vec<_>>(),
                        j.dir.clone(),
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
        let config =
            group_box(t)
                .w_full()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(section_label(t, "SUBTITLE TRACK"))
                .child(picker)
                .child(section_label(t, "FORMATS"))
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
                .child(section_label(t, "DESTINATION"))
                .child(
                    div()
                        .text_color(t.text_secondary)
                        .child(dir.display().to_string()),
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
                        ActionGuard::check(
                            !empty && !formats.is_empty(),
                            "Queue this snapshot",
                            "Add cues and choose at least one format",
                        ),
                        cx.listener(move |a, _, _, cx| {
                            let mut tr = a.state.lock().editor.transcript.clone();
                            if let Some(index) = selected_other {
                                tr.activate_track(index);
                            }
                            a.delivery.queue.lock().jobs.push(Job {
                                transcript: tr,
                                formats: formats.clone(),
                                options: opts.clone(),
                                dir: dir.clone(),
                                status: "Queued".into(),
                                progress: 0,
                            });
                            cx.notify();
                        }),
                    )
                    .child("Add to queue"),
                );
        div().flex().p(px(16.0)).gap(px(16.0)).flex_1().min_h(px(0.0)).text_xs()
            .child(div().relative().w(px(342.)).h_full().child(div().id("deliver-config").size_full().pr(px(12.))
                .overflow_y_scroll().track_scroll(&self.delivery.config_scroll).child(config))
                .child(fluent_v_scrollbar(t,&self.delivery.config_scroll)))
            .child(group_box(t).flex_1().min_w(px(0.0)).flex().flex_col().gap(px(10.0))
                .child(div().flex().items_center().justify_between()
                    .child(div().text_lg().child(format!("Export queue ({total})")))
                    .child(guarded_btn(t,"start-exports",true,ActionGuard::check(pending&&!running,"Write all queued jobs","Queue an export first"),
                        cx.listener(|a,_,_,cx|{a.delivery.start();cx.notify();})).child(if running{"Writing..."}else{"Start queue"})))
                .child(div().relative().flex_1().min_h(px(0.0))
                    .child(div().id("export-jobs").size_full().overflow_y_scroll().track_scroll(&self.delivery.scroll)
                        .when(total==0,|d|d.child("Choose a track and formats, then add a snapshot to the queue. JSON includes all tracks."))
                        .children(jobs.into_iter().map(|(i,title,status,progress,formats,path)|{
                            div().flex().items_center().p(px(10.0)).gap(px(8.0)).border_b_1().border_color(t.border_subtle)
                                .child(div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(6.0))
                                    .child(div().truncate().child(title))
                                    .child(div().text_color(t.text_secondary).child(format!("{}    ·    {}    {}/{}",formats.join(", "),status,progress,formats.len())))
                                    .child(div().h(px(4.0)).bg(t.bg_control).child(div().h_full().w(relative(progress as f32/formats.len().max(1) as f32)).bg(t.accent))))
                                .child(guarded_icon_btn(t,("folder",i),"folder",false,ActionGuard::ready("Open output folder"),move|_,_,_|{
                                    let dir=path.clone();std::thread::spawn(move||{let _=open::that(dir);});
                                }))
                                .when(!running,|d|d.child(guarded_icon_btn(t,("remove",i),"trash",false,ActionGuard::ready("Remove job from queue"),
                                    cx.listener(move|a,_,_,cx|{a.delivery.queue.lock().jobs.remove(i);cx.notify();}))))
                        })))
                    .child(fluent_v_scrollbar(t,&self.delivery.scroll)))
                .child(fluent_pagination_bar(t,"delivery",self.delivery.page,10,total,
                    cx.listener(|a,_,_,cx|{a.delivery.page=0;cx.notify();}),
                    cx.listener(|a,_,_,cx|{a.delivery.page=a.delivery.page.saturating_sub(1);cx.notify();}),
                    cx.listener(|a,_,_,cx|{a.delivery.page+=1;cx.notify();}),
                    cx.listener(move|a,_,_,cx|{a.delivery.page=total.saturating_sub(1)/10;cx.notify();}))))
    }
}
