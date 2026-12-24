use super::{AppState, EditorSource, EditorState, InfoSeverity, UiEvent};
use parking_lot::Mutex;
use st_audio::AudioPlayer;
use st_core::{MediaProject, MediaProjectStatus, Segment, Transcript};
use std::path::PathBuf;
use std::sync::Arc;

impl AppState {

    pub fn defer_quit_for_editor(&mut self) -> bool {
        if !self.editor.dirty() && !self.editor.saving {
            return false;
        }
        self.editor.home = false;
        self.editor.quit_requested = true;
        let _ = self.ui_tx.send(UiEvent::OpenSubtitleEditor);
        true
    }

    fn defer_editor_open(&mut self, source: EditorSource) -> bool {
        if self.editor.saving || self.editor.dirty() {
            self.editor.pending_open = Some(source);
            let _ = self.ui_tx.send(UiEvent::OpenSubtitleEditor);
            return true;
        }
        false
    }

    pub fn load_history_session_into_editor(&mut self, session_id: &str) -> bool {
        if self.defer_editor_open(EditorSource::History(session_id.into())) {
            return false;
        }
        let grouped = self.grouped_history_sessions();
        let Some((sess, entries)) = grouped.into_iter().find(|(s, _)| s.id == session_id) else {
            return false;
        };
        if entries.is_empty() {
            return false;
        }
        let mut tr = Transcript::new(sess.title.clone(), sess.from_lang.to_lowercase());
        if !sess.to_lang.is_empty() {
            tr.target_language = Some(sess.to_lang.to_lowercase());
        }
        tr.asr_model_id = Some(sess.asr_engine.clone());
        if !sess.translator.is_empty() && sess.translator != "ASR Only" {
            tr.translator_id = Some(sess.translator.clone());
        }
        let mut cursor_ms = 0u64;
        for rec in entries {
            let dur = ((rec.query.chars().count() as u64) * 75).clamp(1800, 6000);
            let mut seg = Segment::new(cursor_ms, cursor_ms + dur, rec.query);
            if !rec.result.trim().is_empty() {
                seg.translated_text = Some(rec.result);
            }
            if !rec.speaker_label.trim().is_empty() {
                tr.ensure_speaker(&rec.speaker_label);
                seg.speaker_id = Some(rec.speaker_label);
            }
            tr.segments.push(seg);
            cursor_ms += dur + 250;
        }
        self.editor = EditorState {
            home: false,
            revision: self.editor.revision.wrapping_add(1),
            ..Default::default()
        };
        self.editor.duration_ms = cursor_ms.max(2000);
        self.editor.media_filename = sess.media_path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        });
        self.editor.selected_index = Some(0);
        self.editor.playhead_ms = 0;
        self.editor.audio_loaded = false;
        self.editor.waveform_peaks.clear();
        tr.media_path = sess.media_path.clone();
        self.editor.transcript = tr;
        self.active_editor_project_id = None;
        true
    }


    pub fn save_media_project(&mut self, project: MediaProject) {
        if let Some(db) = &self.db {
            let _ = db.upsert_media_project(&project);
        }
        self.update_project_list(project);
    }

    fn update_project_list(&mut self, project: MediaProject) {
        if let Some(existing) = self.media_projects.iter_mut().find(|p| p.id == project.id) {
            *existing = project;
        } else {
            self.media_projects.insert(0, project);
        }
        self.media_projects
            .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    }

    pub fn create_and_save_media_project_from_transcript(
        &mut self,
        title: String,
        media_path: Option<String>,
        exported_paths: Vec<String>,
        transcript: &Transcript,
        duration_ms: u64,
        diarized: bool,
        asr_engine: String,
        translator: Option<String>,
    ) -> Result<MediaProject, String> {
        self.save_batch_result(
            None,
            None,
            None,
            Vec::new(),
            title,
            media_path,
            exported_paths,
            transcript,
            duration_ms,
            diarized,
            asr_engine,
            translator,
        )
    }

    pub fn save_batch_result(
        &mut self,
        existing: Option<MediaProject>,
        import_path: Option<String>,
        source_sha256: Option<String>,
        tags: Vec<String>,
        title: String,
        media_path: Option<String>,
        exported_paths: Vec<String>,
        transcript: &Transcript,
        duration_ms: u64,
        diarized: bool,
        asr_engine: String,
        translator: Option<String>,
    ) -> Result<MediaProject, String> {
        let uid = Transcript::new("", "").id;
        let id = existing
            .as_ref()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| format!("proj-{}", uid.simple()));
        let proj_dir = self.paths.exports_dir.join("projects");
        std::fs::create_dir_all(&proj_dir).map_err(|e| e.to_string())?;
        let json_path = proj_dir.join(format!("{id}.json"));
        let temp = proj_dir.join(format!("{uid}.tmp"));
        let raw = serde_json::to_vec_pretty(transcript).map_err(|e| e.to_string())?;
        std::fs::write(&temp, raw)
            .and_then(|_| std::fs::rename(&temp, &json_path))
            .map_err(|e| e.to_string())?;
        let saved_json_path = Some(json_path.display().to_string());
        let now = chrono::Utc::now().to_rfc3339();
        let mut proj = MediaProject {
            import_path,
            source_sha256,
            batch_run: transcript.batch_run.clone(),
            id,
            title,
            media_path,
            subtitle_json_path: saved_json_path,
            exported_paths,
            source_lang: transcript.source_language.clone(),
            target_lang: transcript.target_language.clone(),
            asr_engine,
            translator,
            diarized: diarized && !transcript.speakers.is_empty(),
            speaker_count: transcript.speakers.len(),
            cue_count: transcript.segments.len(),
            duration_ms,
            favorite: false,
            status: MediaProjectStatus::Unreviewed,
            tags,
            notes: String::new(),
            created_at: now.clone(),
            updated_at: now,
            last_opened_at: None,
        };
        if let Some(old) = existing {
            proj.favorite = old.favorite;
            proj.status = old.status;
            proj.notes = old.notes;
            proj.created_at = old.created_at;
            proj.last_opened_at = old.last_opened_at;
        }
        if let Some(db) = &self.db {
            db.upsert_media_project(&proj).map_err(|e| e.to_string())?;
        }
        self.update_project_list(proj.clone());
        Ok(proj)
    }

    pub fn delete_media_project(&mut self, id: &str, delete_saved_json: bool) {
        if delete_saved_json {
            if let Some(p) = self.media_projects.iter().find(|x| x.id == id) {
                if let Some(jp) = &p.subtitle_json_path {
                    let _ = std::fs::remove_file(jp);
                }
            }
        }
        if let Some(db) = &self.db {
            let _ = db.delete_media_project(id);
        }
        self.media_projects.retain(|p| p.id != id);
        if self.active_editor_project_id.as_deref() == Some(id) {
            self.active_editor_project_id = None;
            self.editor.synced_updated_at = None;
        }
    }

    pub fn open_media_project_in_editor(state: Arc<Mutex<Self>>, project_id: String) -> bool {
        let request = Arc::new(());
        let path = {
            let mut s = state.lock();
            if s.defer_editor_open(EditorSource::Hub(project_id.clone())) {
                return false;
            }
            let Some(proj) = s.media_projects.iter().find(|p| p.id == project_id) else {
                return false;
            };
            let path = proj.subtitle_json_path.clone();
            s.editor.opening_project = Some(request.clone());
            s.editor.revision = s.editor.revision.wrapping_add(1);
            path
        };
        std::thread::spawn(move || {
            let transcript = path
                .as_deref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|raw| Transcript::from_json_compat(&raw).ok());
            {
                let mut s = state.lock();
                if !s
                    .editor
                    .opening_project
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &request))
                {
                    return;
                }
                s.editor.opening_project = None;
                s.editor.revision = s.editor.revision.wrapping_add(1);
                if s.defer_editor_open(EditorSource::Hub(project_id.clone())) {
                    return;
                }
                let loaded = s.install_media_project(&project_id, transcript);
                if !loaded {
                    s.editor.message = "Could not open the selected project.".into();
                }
                s.notify_ui();
                if !loaded {
                    return;
                }
            }
            Self::load_project_media_in_background(state, project_id);
        });
        true
    }

    fn install_media_project(&mut self, project_id: &str, transcript: Option<Transcript>) -> bool {
        let Some(mut proj) = self
            .media_projects
            .iter()
            .find(|p| p.id == project_id)
            .cloned()
        else {
            return false;
        };
        let loaded_tr = transcript.or_else(|| {
            self.batch_queue
                .iter()
                .find(|i| i.project_id.as_deref() == Some(project_id))
                .and_then(|i| i.transcript.clone())
        });
        let Some(mut transcript) = loaded_tr else {
            self.set_notice(
                InfoSeverity::Warning,
                "Saved subtitle file for this project is missing or unreadable.",
            );
            return false;
        };

        transcript.title = proj.title.clone();
        transcript.source_language = proj.source_lang.clone();
        let max_end = transcript.timeline_end();
        self.editor = EditorState {
            home: false,
            revision: self.editor.revision.wrapping_add(1),
            ..Default::default()
        };
        self.editor.transcript = transcript;
        self.editor.duration_ms = proj.duration_ms.max(max_end + 1000).max(1000);
        self.editor.media_filename = proj
            .media_path
            .as_deref()
            .and_then(|p| {
                PathBuf::from(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
            })
            .or_else(|| Some(proj.title.clone()));
        self.editor.selected_index = if self.editor.transcript.segments.is_empty() {
            None
        } else {
            Some(0)
        };
        self.editor.playhead_ms = self
            .editor
            .transcript
            .segments
            .first()
            .map(|s| s.start_ms)
            .unwrap_or(0);
        self.active_editor_project_id = Some(proj.id.clone());

        self.editor.transcript.media_path = proj.media_path.clone();
        let now = chrono::Utc::now().to_rfc3339();
        proj.last_opened_at = Some(now.clone());
        if proj.status == MediaProjectStatus::Unreviewed {
            proj.status = MediaProjectStatus::InProgress;
        }
        proj.updated_at = now;
        self.editor.synced_updated_at = Some(proj.updated_at.clone());
        self.save_media_project(proj);
        true
    }

    /// Returns the effective TTS settings from the active TTS profile (synced fallback to `config.tts_studio`).
    pub fn active_tts_settings(&self) -> st_core::TtsStudioSettings {
        self.profiles
            .active_tts()
            .map(|p| p.to_studio_settings())
            .unwrap_or_else(|| self.config.tts_studio.clone())
    }

    /// Mirrors the currently active TTS profile into `config.tts_studio` so legacy readers & backups stay aligned.
    pub fn sync_active_tts_to_config(&mut self) {
        if let Some(active) = self.profiles.active_tts() {
            self.config.tts_studio = active.to_studio_settings();
        }
    }

    /// Keeps an open/cached Editor synced when Hub project metadata changes (rename, source lang, tags).
    pub fn sync_editor_metadata_from_hub(&mut self, project_id: &str) {
        if self.active_editor_project_id.as_deref() != Some(project_id) {
            return;
        }
        let Some(proj) = self.media_projects.iter().find(|p| p.id == project_id) else {
            return;
        };
        if self.editor.transcript.title != proj.title
            || self.editor.transcript.source_language != proj.source_lang
        {
            self.editor.transcript.title = proj.title.clone();
            self.editor.transcript.source_language = proj.source_lang.clone();
            self.editor.synced_updated_at = Some(proj.updated_at.clone());
            self.editor.changed();
            self.notify_ui();
        }
    }

    /// Applies a completed in-place batch reprocess into `editor` (whether open or closed) so the
    /// Subtitle Editor never shows stale data.
    pub fn sync_editor_from_reprocess(
        &mut self,
        project_id: &str,
        updated_at: &str,
        merged: Transcript,
    ) {
        if self.active_editor_project_id.as_deref() != Some(project_id) {
            return;
        }
        let max_end = merged.timeline_end();
        self.editor.push_undo();
        self.editor.transcript = merged.clone();
        self.editor.checkpoint = Some(merged);
        self.editor.synced_updated_at = Some(updated_at.to_string());
        self.editor.duration_ms = self.editor.duration_ms.max(max_end + 1000).max(1000);
        self.editor.external_update_notice = None;
        self.editor.message = "Updated from batch reprocess (locked cues preserved).".into();
        self.editor.changed();
        self.notify_ui();
    }

    /// Reloads the active editor project from disk if Hub holds a newer `updated_at` timestamp
    /// (for example after a batch reprocess finished while the Editor window was closed).
    pub fn check_editor_freshness(state: &Arc<Mutex<Self>>) {
        let (pid, path, hub_updated, dirty) = {
            let mut s = state.lock();
            let Some(pid) = s.active_editor_project_id.clone() else {
                return;
            };
            let Some(proj) = s.media_projects.iter().find(|p| p.id == pid).cloned() else {
                // Project was deleted from Hub while editor was closed
                s.active_editor_project_id = None;
                s.editor.synced_updated_at = None;
                return;
            };
            if s.editor.synced_updated_at.as_deref() == Some(proj.updated_at.as_str()) {
                return;
            }
            (
                pid,
                proj.subtitle_json_path,
                proj.updated_at,
                s.editor.dirty(),
            )
        };
        if dirty {
            let mut s = state.lock();
            s.editor.external_update_notice = Some(
                "A newer version of this project is saved in Hub. Reopen it from Home to reload."
                    .into(),
            );
            s.notify_ui();
            return;
        }
        let Some(path) = path else { return };
        let st = Arc::clone(state);
        std::thread::spawn(move || {
            let Ok(raw) = std::fs::read_to_string(&path) else {
                return;
            };
            let Ok(fresh) = Transcript::from_json_compat(&raw) else {
                return;
            };
            let mut s = st.lock();
            if s.active_editor_project_id.as_deref() != Some(pid.as_str()) || s.editor.dirty() {
                return;
            }
            let max_end = fresh.timeline_end();
            s.editor.transcript = fresh.clone();
            s.editor.checkpoint = Some(fresh);
            s.editor.synced_updated_at = Some(hub_updated);
            s.editor.duration_ms = s.editor.duration_ms.max(max_end + 1000).max(1000);
            s.editor.external_update_notice = None;
            s.editor.message = "Synced latest project data from Hub.".into();
            s.editor.changed();
            s.notify_ui();
        });
    }

    /// Decodes a `MediaProject`'s referenced audio/video file off-thread and attaches its PCM + waveform
    /// peaks into the Subtitle Editor when the project is still active.
    pub fn load_project_media_in_background(state: Arc<Mutex<Self>>, project_id: String) {
        let path = {
            let s = state.lock();
            if s.active_editor_project_id.as_ref() != Some(&project_id) {
                return;
            }
            s.editor.transcript.media_path.clone()
        };
        if let Some(path) = path {
            Self::attach_audio(state, PathBuf::from(path), 0);
        }
    }

    pub fn attach_audio(state: Arc<Mutex<Self>>, path: PathBuf, index: usize) {
        let request = Arc::new(());
        let device = {
            let mut s = state.lock();
            let media = path.display().to_string();
            let ed = &mut s.editor;
            if ed.transcript.media_path.as_ref() != Some(&media) {
                // Video must be available even if there is no audio stream or device.
                ed.remember_saved();
                ed.transcript.media_path = Some(media);
                ed.media_filename = path.file_name().map(|n| n.to_string_lossy().into_owned());
                ed.clock = None;
                ed.player.pause();
                ed.player = AudioPlayer::new();
                ed.audio_loaded = false;
                ed.audio_index = 0;
                ed.streams.clear();
                ed.waveform_peaks.clear();
                ed.video_duration_ms = 0;
                ed.duration_ms = ed.transcript.timeline_end().saturating_add(1000);
            }
            s.editor.audio_request = Some(request.clone());
            s.editor.message = "Loading audio...".into();
            s.editor.changed();
            s.config.audio.preferred_output_device.clone()
        };
        std::thread::spawn(move || {
            let probed = st_audio::decode::probe_audio_streams(&path);
            if probed.as_ref().is_some_and(Vec::is_empty) {
                let mut s = state.lock();
                let ed = &mut s.editor;
                if ed
                    .audio_request
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &request))
                {
                    ed.audio_request = None;
                    ed.message = "No audio stream. Previewing silently.".into();
                    ed.changed();
                    s.notify_ui();
                }
                return;
            }
            let streams = probed.unwrap_or_default();
            let result = if streams.len() > 1 || index > 0 {
                st_audio::decode_audio_stream(&path, index)
            } else {
                st_audio::decode_file_to_16khz_mono(&path)
            };
            let mut player = AudioPlayer::new();
            let loaded = result.map(|dec| {
                let ready = player.load_pcm(&dec.pcm_16khz, dec.sample_rate, device.as_deref());
                (dec, ready)
            });
            let mut s = state.lock();
            let ed = &mut s.editor;
            if !ed
                .audio_request
                .as_ref()
                .is_some_and(|r| Arc::ptr_eq(r, &request))
            {
                return;
            }
            ed.audio_request = None;
            match loaded {
                Ok((dec, ready)) => {
                    ed.player.pause();
                    ed.audio_loaded = ready.is_ok();
                    ed.message = ready.err().unwrap_or_default();
                    ed.player = player;
                    if ed.clock.is_some() && ed.audio_loaded && !ed.muted {
                        ed.player.seek_ms(ed.playhead_ms);
                        ed.player.play();
                    }
                    ed.streams = streams;
                    ed.audio_index = index;
                    ed.media_filename = path.file_name().map(|n| n.to_string_lossy().into_owned());
                    ed.waveform_peaks = dec.peaks;
                    ed.duration_ms = dec.duration_ms.max(ed.video_duration_ms).max(1000);
                }
                Err(e) => ed.message = format!("Audio unavailable: {e}"),
            }
            ed.changed();
            let ready = ed.audio_loaded;
            let streams = ed.streams.len();
            if ready {
                s.log_event(
                    "INFO",
                    "editor",
                    &format!("Audio ready · {streams} streams"),
                );
            } else {
                s.log_event(
                    "WARN",
                    "editor",
                    "Audio unavailable. Using the subtitle playback clock.",
                );
            }
            s.notify_ui();
        });
    }

    /// Called on a worker. Keep serialization and project file writes outside the UI lock.
    pub fn save_editor_snapshot(state: &Arc<Mutex<Self>>, tr: &Transcript) -> Result<(), String> {
        let (previous, dir, duration) = {
            let s = state.lock();
            let previous = s
                .active_editor_project_id
                .as_ref()
                .map(|id| {
                    s.media_projects
                        .iter()
                        .find(|p| &p.id == id)
                        .cloned()
                        .ok_or_else(|| "Project no longer exists.".to_owned())
                })
                .transpose()?;
            (
                previous,
                s.paths.exports_dir.join("projects"),
                s.editor.duration_ms,
            )
        };
        let now = chrono::Utc::now().to_rfc3339();
        let mut project = previous.unwrap_or_else(|| MediaProject {
            import_path: None,
            source_sha256: None,
            batch_run: tr.batch_run.clone(),
            id: format!("proj-{}", Transcript::new("", "").id.simple()),
            title: tr.title.clone(),
            source_lang: tr.source_language.clone(),
            target_lang: tr.target_language.clone(),
            media_path: None,
            subtitle_json_path: None,
            exported_paths: vec![],
            asr_engine: "Editor".into(),
            translator: tr.translator_id.clone(),
            diarized: false,
            speaker_count: 0,
            cue_count: 0,
            duration_ms: 0,
            favorite: false,
            status: MediaProjectStatus::Unreviewed,
            tags: vec![],
            notes: String::new(),
            created_at: now.clone(),
            updated_at: now.clone(),
            last_opened_at: None,
        });
        let dest = dir.join(format!("{}.json", project.id));
        let temp = dest.with_extension("json.tmp");
        let raw = serde_json::to_vec_pretty(tr).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&temp, raw))
            .and_then(|_| std::fs::rename(&temp, &dest))
            .map_err(|e| e.to_string())?;
        project.subtitle_json_path = Some(dest.display().to_string());
        project.title = tr.title.clone();
        project.source_lang = tr.source_language.clone();
        project.target_lang = tr.target_language.clone();
        if tr.translator_id.is_some() {
            project.translator = tr.translator_id.clone();
        }
        if tr.batch_run.is_some() {
            project.batch_run = tr.batch_run.clone();
        }
        project.media_path = tr.media_path.clone();
        project.cue_count = tr.segments.len();
        project.speaker_count = tr.speakers.len();
        project.diarized = !tr.speakers.is_empty();
        project.duration_ms = duration;
        project.updated_at = now.clone();
        let mut s = state.lock();
        s.db.as_ref()
            .ok_or("Hub database unavailable.")?
            .upsert_media_project(&project)
            .map_err(|e| e.to_string())?;
        s.active_editor_project_id = Some(project.id.clone());
        s.editor.synced_updated_at = Some(now);
        s.editor.external_update_notice = None;
        s.update_project_list(project);
        s.notify_ui();
        Ok(())
    }
}
