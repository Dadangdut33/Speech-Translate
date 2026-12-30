use super::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;

const PAGE: usize = 8;

#[derive(Clone)]
pub(super) struct Draft {
    pub path: PathBuf,
    pub title: String,
    pub tags: Vec<String>,
    pub queue: bool,
    pub copy: bool,
    pub options: BatchOptions,
    pub allow_duplicate: bool,
}

fn subtitle(path: &Path) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "srt" | "vtt" | "json"))
}

impl Draft {
    fn new(path: PathBuf, batch: bool, options: BatchOptions) -> Self {
        Self {
            title: file_title(&path),
            queue: batch && !subtitle(&path),
            path,
            tags: Vec::new(),
            copy: false,
            options,
            allow_duplicate: false,
        }
    }

    fn summary(&self, state: &AppState) -> String {
        let mut parts = vec![if self.copy { "Copy" } else { "Link" }.to_string()];
        if self.queue {
            let profile = state
                .profiles
                .asr_profiles
                .iter()
                .find(|profile| profile.id == self.options.asr_profile)
                .map(|profile| profile.dropdown_label())
                .unwrap_or_else(|| self.options.asr_profile.clone());
            parts.push(profile);
            if self.options.translate {
                parts.push(format!(
                    "{} → {}",
                    state
                        .resolve_translator_by_id(&self.options.translator_profile)
                        .1
                        .dropdown_label(),
                    self.options.target.to_uppercase()
                ));
            }
            parts.extend(
                self.options
                    .formats
                    .iter()
                    .map(|f| f.extension().to_uppercase()),
            );
        } else {
            parts.push(
                if subtitle(&self.path) {
                    "Subtitles to Hub"
                } else {
                    "Media to Hub"
                }
                .into(),
            );
        }
        parts.join(" · ")
    }
}

#[derive(Default)]
enum Status {
    #[default]
    Pending,
    Working,
    Done,
    Failed(String),
}

type Fingerprint = Arc<std::sync::OnceLock<Option<String>>>;

fn fingerprint(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read as _;
    let mut file = std::fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    Ok(hex::encode(digest.finalize()))
}

// Older projects have no stored digest. Only read plausible candidates, off the UI thread.
fn identify(state: &Arc<Mutex<AppState>>, path: &Path) -> Option<String> {
    let meta = path.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let size = meta.len();
    let hash = fingerprint(path).ok()?;
    let legacy: Vec<_> = state
        .lock()
        .media_projects
        .iter()
        .filter(|p| p.source_sha256.is_none())
        .map(|p| (p.id.clone(), [p.media_path.clone(), p.import_path.clone()]))
        .collect();
    for (id, candidates) in legacy {
        // Prefer the managed copy. If it is missing, try the original import path.
        let original = candidates
            .iter()
            .flatten()
            .map(Path::new)
            .find(|p| p.is_file());
        if let Some(original) = original
            && original.metadata().is_ok_and(|m| m.len() == size)
            && let Some(value) = if original == path {
                Some(hash.clone())
            } else {
                fingerprint(original).ok()
            }
        {
            let mut s = state.lock();
            if let Some(mut p) = s
                .media_projects
                .iter()
                .find(|p| p.id == id && p.source_sha256.is_none())
                .cloned()
            {
                p.source_sha256 = Some(value);
                s.save_media_project(p);
            }
        }
    }
    Some(hash)
}

fn known_hashes(s: &AppState) -> HashMap<String, String> {
    let mut hashes = HashMap::new();
    for p in &s.media_projects {
        if let Some(hash) = &p.source_sha256 {
            hashes.insert(hash.clone(), format!("Same content in Hub · {}", p.title));
        }
    }
    for j in &s.batch_queue {
        if j.transcript.is_none()
            && let Some(hash) = &j.source_sha256
        {
            hashes.insert(
                hash.clone(),
                format!("Same content in Batch Process · {}", j.title),
            );
        }
    }
    hashes
}

struct Entry {
    hash: Fingerprint,
    draft: Draft,
    status: Status,
}

impl Entry {
    fn pending(&self) -> bool {
        matches!(self.status, Status::Pending | Status::Failed(_))
    }
}

enum Update {
    Started(usize),
    Identified(usize, String),
    Finished(usize, Result<(), String>),
}

struct Running {
    events: mpsc::Receiver<Update>,
    cancel: CancellationToken,
}

#[derive(Default)]
pub(crate) struct ImportQueue {
    rows: Vec<Entry>,
    pub(super) active: Option<usize>,
    pub(super) multiple: bool,
    page: usize,
    scroll: ScrollHandle,
    running: Option<Running>,
}

// Compare paths without touching the filesystem on the render thread.
// A copied project remembers its original path across restarts.
fn key(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir
                if result.file_name().is_some()
                    && result.file_name() != Some(std::ffi::OsStr::new("..")) =>
            {
                result.pop();
            }
            _ => result.push(part),
        }
    }
    #[cfg(windows)]
    {
        PathBuf::from(
            result
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_lowercase(),
        )
    }
    #[cfg(not(windows))]
    result
}

fn known_files(s: &AppState) -> HashMap<PathBuf, String> {
    let mut files = HashMap::new();
    for p in &s.media_projects {
        for path in [p.media_path.as_ref(), p.import_path.as_ref()]
            .into_iter()
            .flatten()
        {
            files
                .entry(key(Path::new(path)))
                .or_insert_with(|| format!("Already in Hub · {}", p.title));
        }
        if p.media_path.is_none()
            && p.import_path.is_none()
            && p.asr_engine == "Imported"
            && let Some(path) = p.exported_paths.first()
        {
            files
                .entry(key(Path::new(path)))
                .or_insert_with(|| format!("Already in Hub · {}", p.title));
        }
    }
    for job in &s.batch_queue {
        if job.transcript.is_none() {
            files
                .entry(key(Path::new(&job.path)))
                .or_insert_with(|| format!("Already in Batch Process · {}", job.title));
        }
    }
    files
}

/// Keep the noninteractive IPC path for new files. Duplicates require review.
pub(crate) fn enqueue_linked(state: &Arc<Mutex<AppState>>, paths: Vec<String>) -> usize {
    let mut review = 0;
    for name in paths {
        let path = PathBuf::from(name);
        let hash = identify(state, &path);
        let mut s = state.lock();
        if known_files(&s).contains_key(&key(&path))
            || hash
                .as_ref()
                .is_some_and(|h| known_hashes(&s).contains_key(h))
        {
            s.imports.push_back((path, true));
            review += 1;
        } else {
            queue_linked(&mut s, path, hash);
        }
    }
    review
}

impl ImportQueue {
    pub(super) fn checking(&self) -> bool {
        self.rows
            .iter()
            .any(|r| r.pending() && r.hash.get().is_none())
    }
    fn check_new(&self, start: usize, state: Arc<Mutex<AppState>>) {
        let work: Vec<_> = self.rows[start..]
            .iter()
            .map(|e| (e.draft.path.clone(), Arc::downgrade(&e.hash)))
            .collect();
        std::thread::spawn(move || {
            for (path, weak) in work {
                let Some(cell) = weak.upgrade() else { continue };
                cell.get_or_init(|| identify(&state, &path));
                state.lock().notify_ui();
            }
        });
    }
    fn duplicates(&self, s: &AppState) -> Vec<Option<String>> {
        let mut known = known_files(s);
        let mut hashes = known_hashes(s);
        self.rows
            .iter()
            .enumerate()
            .map(|(idx, row)| {
                if !row.pending() {
                    return None;
                }
                let same = row.hash.get().and_then(Option::as_ref).and_then(|hash| {
                    hashes.insert(hash.clone(), format!("Same content as item {}", idx + 1))
                });
                match known.entry(key(&row.draft.path)) {
                    std::collections::hash_map::Entry::Occupied(e) => Some(e.get().clone()),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(format!("Same file as item {}", idx + 1));
                        same
                    }
                }
            })
            .collect()
    }

    pub(super) fn duplicate(&self, s: &AppState) -> Option<String> {
        let index = self.active?;
        self.duplicates(s).into_iter().nth(index).flatten()
    }

    fn poll(&mut self) {
        let Some(run) = &self.running else { return };
        loop {
            match run.events.try_recv() {
                Ok(Update::Started(i)) => self.rows[i].status = Status::Working,
                Ok(Update::Identified(i, hash)) => {
                    let row = &mut self.rows[i];
                    row.hash = Arc::new(std::sync::OnceLock::from(Some(hash)));
                    row.status = Status::Pending;
                }
                Ok(Update::Finished(i, result)) => {
                    self.rows[i].status = match result {
                        Ok(()) => Status::Done,
                        Err(e) => Status::Failed(e),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.running = None;
                    for row in &mut self.rows {
                        if matches!(row.status, Status::Working) {
                            row.status = Status::Failed("Import interrupted".into());
                        }
                    }
                    if !self.multiple && self.rows.iter().all(|r| matches!(r.status, Status::Done))
                    {
                        *self = Self::default();
                    } else {
                        self.multiple = true;
                    }
                    break;
                }
            }
        }
    }

    fn start(&mut self, state: Arc<Mutex<AppState>>) {
        if self.running.is_some() || self.checking() {
            return;
        }
        let duplicates = self.duplicates(&state.lock());
        let jobs: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(i, r)| r.pending() && (duplicates[*i].is_none() || r.draft.allow_duplicate))
            .map(|(i, r)| (i, r.draft.clone(), r.hash.get().cloned().flatten()))
            .collect();
        if jobs.is_empty() {
            self.multiple = true;
            return;
        }
        let (tx, events) = mpsc::channel();
        let cancel = CancellationToken::new();
        self.running = Some(Running {
            events,
            cancel: cancel.clone(),
        });
        std::thread::spawn(move || {
            let mut done = 0;
            let mut failed = 0;
            for (index, draft, hash) in jobs {
                if cancel.is_cancelled() || tx.send(Update::Started(index)).is_err() {
                    break;
                }
                state.lock().notify_ui();
                // A retry can follow a missing or temporarily unreadable source.
                let hash = if let Some(hash) = hash {
                    hash
                } else if let Some(hash) = identify(&state, &draft.path) {
                    let _ = tx.send(Update::Identified(index, hash.clone()));
                    if !draft.allow_duplicate && known_hashes(&state.lock()).contains_key(&hash) {
                        continue;
                    }
                    hash
                } else {
                    failed += 1;
                    let _ = tx.send(Update::Finished(
                        index,
                        Err(
                            "Cannot read the source file. Check the path and access permissions."
                                .into(),
                        ),
                    ));
                    continue;
                };
                let result = import_file(
                    &state,
                    draft.path,
                    Some(hash),
                    draft.title,
                    draft.tags,
                    draft.queue,
                    draft.copy,
                    draft.options,
                );
                if result.is_ok() {
                    done += 1;
                } else {
                    failed += 1;
                }
                if tx.send(Update::Finished(index, result)).is_err() {
                    break;
                }
            }
            drop(tx);
            let mut s = state.lock();
            if failed > 0 {
                s.set_notice(
                    InfoSeverity::Warning,
                    format!("Imported {done} · {failed} failed. Review the import queue."),
                );
            } else if cancel.is_cancelled() {
                s.set_notice(
                    InfoSeverity::Info,
                    format!("Import stopped · {done} finished."),
                );
            } else if done > 1 {
                s.set_notice(InfoSeverity::Success, format!("Imported {done} files."));
            }
            s.notify_ui();
        });
    }

    fn set_page(&mut self, page: usize) {
        self.page = page;
        self.scroll.set_offset(point(px(0.), px(0.)));
    }
}

fn edit_file(app: &mut SpeechTranslateApp, index: usize, cx: &mut Context<SpeechTranslateApp>) {
    let Some(row) = app.import_queue.rows.get(index) else {
        return;
    };
    if !row.pending() || app.import_queue.running.is_some() {
        return;
    }
    let d = &row.draft;
    let mut r = make_review(app, d.path.clone(), d.queue, None, cx);
    r.title.update(cx, |i, cx| i.set_value(d.title.clone(), cx));
    r.labels = d.tags.clone();
    r.copy = d.copy;
    r.options = d.options.clone();
    r.sync_diarization_spins(cx);
    r.allow_duplicate = d.allow_duplicate;
    *r.source.lock() = d.options.language.clone();
    *r.target.lock() = d.options.target.clone();
    *r.model.lock() = d.options.asr_profile.clone();
    *r.translator.lock() = d.options.translator_profile.clone();
    *r.output.lock() = d.options.output.clone();
    app.import_queue.active = Some(index);
    app.review = Some(r);
}

pub(super) fn append_drop(
    app: &mut SpeechTranslateApp,
    paths: &ExternalPaths,
    _: &mut Window,
    cx: &mut Context<SpeechTranslateApp>,
) {
    if paths.0.is_empty() {
        return;
    }
    if app.import_queue.active.is_some()
        && let Some(mut review) = app.review.take()
    {
        // Preserve the current draft when a second drop turns a single review into a queue.
        app.import_queue.multiple = true;
        let (path, title, tags) = review.collect_fields(cx);
        save(
            app,
            Draft {
                path,
                title,
                tags,
                options: review.options,
                copy: review.copy,
                queue: review.queue,
                allow_duplicate: review.allow_duplicate,
            },
            review.apply_to_others,
        );
    }
    let mut s = app.state.lock();
    let batch = s.media_hub_tab == MediaHubTab::BatchProcess;
    s.imports
        .extend(paths.0.iter().cloned().map(|path| (path, batch)));
    drop(s);
    cx.notify();
}

pub(super) fn prepare(app: &mut SpeechTranslateApp, cx: &mut Context<SpeechTranslateApp>) {
    let q = &mut app.import_queue;
    q.poll();
    let start = q.rows.len();
    {
        let mut s = app.state.lock();
        if !s.imports.is_empty() {
            let options = BatchOptions::from_state(&s);
            q.rows
                .extend(s.imports.drain(..).map(|(path, batch)| Entry {
                    hash: Default::default(),
                    draft: Draft::new(path, batch, options.clone()),
                    status: Status::Pending,
                }));
            q.multiple |= q.rows.len() > 1;
        }
    }
    if q.rows.len() > start {
        q.check_new(start, app.state.clone());
    }
    if q.rows.len() == 1 && !q.multiple && q.running.is_none() {
        edit_file(app, 0, cx);
    }
}

pub(super) fn save(app: &mut SpeechTranslateApp, draft: Draft, apply: bool) {
    let q = &mut app.import_queue;
    let Some(i) = q.active.take() else {
        return;
    };
    if apply && !subtitle(&draft.path) {
        for entry in &mut q.rows {
            if entry.pending() && !subtitle(&entry.draft.path) {
                entry.draft.copy = draft.copy;
                entry.draft.queue = draft.queue;
                entry.draft.options = draft.options.clone();
            }
        }
    }
    q.rows[i].draft = draft;
    q.rows[i].status = Status::Pending;
    if !q.multiple {
        q.start(app.state.clone());
    }
}

pub(crate) fn cancel_review(app: &mut SpeechTranslateApp) -> bool {
    let q = &mut app.import_queue;
    if app.review.take().is_some() {
        if q.active.take().is_some() && !q.multiple {
            *q = ImportQueue::default();
        }
        return true;
    }
    if let Some(run) = &q.running {
        run.cancel.cancel();
        return true;
    }
    if q.rows.is_empty() {
        return false;
    }
    *q = ImportQueue::default();
    true
}

pub(super) fn render(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Option<Stateful<Div>> {
    let q = &mut app.import_queue;
    let total = q.rows.len();
    if total == 0 {
        return None;
    }
    let duplicates = q.duplicates(&app.state.lock());
    let running = q.running.is_some();
    let stopping = q.running.as_ref().is_some_and(|r| r.cancel.is_cancelled());
    let skipped = duplicates
        .iter()
        .enumerate()
        .filter(|(i, d)| d.is_some() && !q.rows[*i].draft.allow_duplicate)
        .count();
    let done = q
        .rows
        .iter()
        .filter(|r| matches!(r.status, Status::Done))
        .count();
    let ready = total - done - skipped;
    let failed = q
        .rows
        .iter()
        .filter(|r| matches!(r.status, Status::Failed(_)))
        .count();
    let last = (total - 1) / PAGE;
    q.page = q.page.min(last);
    let mut list = div().flex().flex_col().pr(px(10.));
    for (idx, entry) in q.rows.iter().enumerate().skip(q.page * PAGE).take(PAGE) {
        let d = &entry.draft;
        let reason = duplicates[idx].as_ref();
        let blocked = reason.is_some() && !d.allow_duplicate;
        let (status, color) = match &entry.status {
            Status::Done => (if d.queue { "Queued" } else { "In Hub" }, t.success),
            Status::Working => ("Importing…", t.accent),
            Status::Failed(_) => ("Failed", t.danger),
            Status::Pending if blocked => ("Duplicate", t.warning),
            Status::Pending if d.queue => ("Batch", t.accent),
            Status::Pending => ("Hub", t.text_secondary),
        };
        let detail = match &entry.status {
            Status::Failed(err) => err.clone(),
            _ if blocked => reason.cloned().unwrap_or_default(),
            _ => d.summary(&app.state.lock()),
        };
        let path = d.path.display().to_string();
        let sub = subtitle(&d.path);
        let cover = if sub {
            None
        } else {
            app.thumbnails.get(d.path.clone(), &app.state)
        };
        list = list.child(
            div()
                .border_b_1()
                .border_color(t.border_subtle)
                .py(px(9.))
                .flex()
                .items_center()
                .gap(px(9.))
                .child(
                    div()
                        .w(px(26.))
                        .text_color(t.text_muted)
                        .child((idx + 1).to_string()),
                )
                .child(media_preview(t, cover, sub).w(px(64.)).h(px(40.)))
                .child(with_fluent_tooltip(
                    div()
                        .id(("import-info", idx))
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(d.title.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_color(t.text_muted)
                                .child(path.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_color(
                                    if matches!(entry.status, Status::Failed(_)) || blocked {
                                        color
                                    } else {
                                        t.text_secondary
                                    },
                                )
                                .child(detail.clone()),
                        ),
                    t,
                    format!("{path} · {detail}"),
                    false,
                ))
                .child(div().text_color(color).child(status))
                .when(reason.is_some() && !running, |drow| {
                    drow.child(
                        div()
                            .id(("allow-duplicate", idx))
                            .debug_selector(move || format!("allow-duplicate-{idx}"))
                            .child(fluent_checkbox(t, d.allow_duplicate, "Import again"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(item) = this.import_queue.rows.get_mut(idx) {
                                    item.draft.allow_duplicate = !item.draft.allow_duplicate;
                                }
                                cx.notify();
                            })),
                    )
                })
                .when(entry.pending() && !running, |drow| {
                    drow.child(
                        fluent_btn(t, false)
                            .id(("review-file", idx))
                            .debug_selector(move || format!("review-file-{idx}"))
                            .child("Review")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                edit_file(this, idx, cx);
                                cx.notify();
                            })),
                    )
                    .child(guarded_icon_btn(
                        t,
                        ("skip-file", idx),
                        "clear",
                        false,
                        ActionGuard::ready("Remove from this import queue"),
                        cx.listener(move |this, _, _, cx| {
                            let queue = &mut this.import_queue;
                            if idx < queue.rows.len() && queue.running.is_none() {
                                queue.rows.remove(idx);
                                if queue.rows.is_empty() {
                                    *queue = ImportQueue::default();
                                }
                            }
                            cx.notify();
                        }),
                    ))
                }),
        );
    }
    let checking = q.checking();
    let heading = if checking {
        "Checking file contents for duplicates…".into()
    } else if running {
        format!("Importing · {done} complete · {failed} failed · {skipped} excluded")
    } else if done == total {
        format!("{done} imported")
    } else if failed > 0 {
        format!("{done} imported · {failed} failed · {skipped} excluded")
    } else if skipped > 0 {
        let noun = if skipped == 1 {
            "duplicate"
        } else {
            "duplicates"
        };
        format!("{ready} ready · {skipped} {noun} excluded · {done} imported")
    } else {
        format!("{ready} ready · {done} imported")
    };
    let body = div()
        .w(px(864.))
        .max_w_full()
        .h(px(592.))
        .max_h_full()
        .rounded(px(12.))
        .bg(t.bg_popup)
        .border_1()
        .border_color(t.border_control)
        .p(px(18.))
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(10.))
        .text_xs()
        .text_color(t.text_primary)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .flex_shrink_0()
                .child(fluent_icon("download", 21., t.accent))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Import queue ({total})")),
                        )
                        .child(div().text_color(t.text_secondary).child(heading)),
                )
                .when(!running, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id("import-more")
                            .child(fluent_icon("plus", 14., t.text_primary))
                            .child("Add files")
                            .on_click(cx.listener(|this, _, _, _| {
                                import_project_dialog(this.state.clone())
                            })),
                    )
                }),
        )
        .child(
            div()
                .flex_shrink_0()
                .rounded(px(2.))
                .h(px(4.))
                .bg(t.border_subtle)
                .child(
                    div()
                        .rounded(px(2.))
                        .h_full()
                        .bg(t.accent)
                        .w(relative(done as f32 / total as f32)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .relative()
                .child(
                    div()
                        .id("import-list")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&q.scroll)
                        .child(list),
                )
                .child(fluent_v_scrollbar(t, &q.scroll)),
        )
        .when(total > PAGE, |d| {
            d.child(fluent_pagination_bar(
                t,
                "incoming",
                q.page,
                PAGE,
                total,
                cx.listener(|this, _, _, cx| {
                    this.import_queue.set_page(0);
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.import_queue
                        .set_page(this.import_queue.page.saturating_sub(1));
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.import_queue.set_page(this.import_queue.page + 1);
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    this.import_queue.set_page(last);
                    cx.notify();
                }),
            ))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .flex_shrink_0()
                .border_t_1()
                .border_color(t.border_subtle)
                .pt(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_color(t.text_secondary)
                        .child(if stopping {
                            "Stopping after the current file…"
                        } else if running {
                            "Stopping keeps completed imports."
                        } else if done == total {
                            if q.rows.iter().any(|r| r.draft.queue) {
                                "Batch jobs appear in Hub after processing."
                            } else {
                                "All files are in Hub."
                            }
                        } else if skipped > 0 {
                            "Check Import again to include a duplicate."
                        } else {
                            "Drop more files here or review individual settings."
                        }),
                )
                .child(
                    fluent_btn(t, done == total)
                        .id("cancel-import-queue")
                        .debug_selector(|| "cancel-import-queue".into())
                        .child(if running {
                            "Stop"
                        } else if done > 0 {
                            "Done"
                        } else {
                            "Cancel all"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            cancel_review(this);
                            cx.notify();
                        })),
                )
                .when(!running && done < total, |d| {
                    d.child(
                        guarded_btn(
                            t,
                            "import-ready",
                            true,
                            ActionGuard::check(
                                ready > 0 && !checking,
                                "Import all included files",
                                if checking {
                                    "Checking file contents…"
                                } else {
                                    "Allow a duplicate or add new files first"
                                },
                            ),
                            cx.listener(|this, _, _, cx| {
                                this.import_queue.start(this.state.clone());
                                cx.notify();
                            }),
                        )
                        .debug_selector(|| "import-ready".into())
                        .child(if failed > 0 {
                            format!("Retry and import ({ready})")
                        } else {
                            format!("Import ready ({ready})")
                        }),
                    )
                }),
        );
    Some(
        div()
            .id("import-queue")
            .debug_selector(|| "import-queue".into())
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
            .p(px(14.))
            .occlude()
            .bg(rgba(0x00000088))
            .flex()
            .items_center()
            .justify_center()
            .on_drag_move::<ExternalPaths>(restore_drag_hover)
            .drag_over::<ExternalPaths>(move |d, _, _, _| d.border_2().border_color(t.accent))
            .on_drop(cx.listener(append_drop))
            .child(body),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        AppState, Arc, BatchOptions, Draft, Entry, ImportQueue, Mutex, Path, Status, fingerprint,
        identify, key, known_files, known_hashes,
    };

    fn run(queue: &mut ImportQueue, state: &Arc<Mutex<AppState>>) {
        queue.check_new(0, state.clone());
        let started = std::time::Instant::now();
        while queue.checking() {
            assert!(started.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        queue.start(state.clone());
        let start = std::time::Instant::now();
        while queue.running.is_some() {
            queue.poll();
            assert!(start.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn bulk_import_retains_origins_skips_duplicates_and_retries_only_pending_files() {
        let dir = std::env::temp_dir().join(format!("st-queue-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let source = dir.join("sample.mp4");
        let other = dir.join("another/sample.mp4");
        let missing = dir.join("missing.mp4");
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&source, b"reference").unwrap();
        std::fs::write(&other, b"different").unwrap();
        let mut queue = ImportQueue {
            multiple: true,
            ..Default::default()
        };
        for path in [
            &source,
            &dir.join("another/../sample.mp4"),
            &other,
            &missing,
        ] {
            queue.rows.push(Entry {
                hash: Default::default(),
                draft: Draft::new(path.clone(), path == &other, BatchOptions::default()),
                status: Status::Pending,
            });
        }
        queue.rows[0].draft.copy = true;
        assert_eq!(
            queue.duplicates(&state.lock())[1].as_deref(),
            Some("Same file as item 1")
        );
        run(&mut queue, &state);
        {
            let s = state.lock();
            assert_eq!(s.media_projects.len(), 1);
            assert_eq!(s.batch_queue.len(), 1);
            let saved =
                s.db.as_ref()
                    .unwrap()
                    .list_media_projects()
                    .unwrap()
                    .pop()
                    .unwrap();
            assert_eq!(
                saved.import_path.as_deref().map(Path::new),
                Some(source.as_path())
            );
            assert_ne!(saved.media_path, saved.import_path);
            assert_eq!(saved.source_sha256, Some(fingerprint(&source).unwrap()));
            let known = known_files(&s);
            assert!(known[&key(&other)].contains("Batch Process"));
            assert!(queue.duplicates(&s)[1].as_ref().unwrap().contains("Hub"));
            assert!(matches!(queue.rows[1].status, Status::Pending));
            assert!(matches!(queue.rows[3].status, Status::Failed(_)));
        }
        std::fs::write(missing, b"retry").unwrap();
        queue.rows[1].draft.allow_duplicate = true;
        run(&mut queue, &state);
        assert!(queue.rows.iter().all(|r| matches!(r.status, Status::Done)));
        assert_eq!(state.lock().media_projects.len(), 3);
        assert_eq!(state.lock().batch_queue.len(), 1);
        assert!(
            state
                .lock()
                .media_projects
                .iter()
                .all(|p| p.source_sha256.is_some())
        );
        let moved = dir.join("another/renamed.mp4");
        std::fs::rename(&source, &moved).unwrap();
        let mut moved_queue = ImportQueue::default();
        moved_queue.rows.push(Entry {
            hash: Default::default(),
            draft: Draft::new(moved.clone(), false, Default::default()),
            status: Status::Pending,
        });
        run(&mut moved_queue, &state);
        assert!(moved_queue.rows[0].pending());
        assert!(
            moved_queue.duplicates(&state.lock())[0]
                .as_ref()
                .is_some_and(|s| s.contains("Same content in Hub"))
        );
        // A project saved before fingerprints existed still has a managed copy.
        {
            let mut s = state.lock();
            for project in &mut s.media_projects {
                project.source_sha256 = None;
            }
        }
        let hash = identify(&state, &moved).unwrap();
        assert!(known_hashes(&state.lock()).contains_key(&hash));
        let new = dir.join("new.mp4").display().to_string();
        assert_eq!(
            super::enqueue_linked(&state, vec![moved.display().to_string(), new.clone(), new]),
            2
        );
        let s = state.lock();
        assert_eq!(s.imports.len(), 2);
        assert_eq!(s.batch_queue.len(), 2);
        drop(s);
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }
}
