use super::{AppState, HistoryRecord, InfoSeverity};
use st_core::{HistorySession, Transcript};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering;

impl AppState {
    pub fn record_history_entry(
        &mut self,
        from_lang: &str,
        to_lang: &str,
        asr_engine: &str,
        translator: &str,
        query: &str,
        result: &str,
    ) {
        let sid = self.active_history_session_id.clone().unwrap_or_default();
        self.record_history_entry_in_session(
            &sid, "", from_lang, to_lang, asr_engine, translator, query, result,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_history_entry_in_session(
        &mut self,
        session_id: &str,
        speaker_label: &str,
        from_lang: &str,
        to_lang: &str,
        asr_engine: &str,
        translator: &str,
        query: &str,
        result: &str,
    ) -> i64 {
        let now = chrono::Utc::now().to_rfc3339();
        let rec = if let Some(db) = &self.db {
            db.insert_history_in_session(
                session_id,
                speaker_label,
                from_lang,
                to_lang,
                asr_engine,
                translator,
                query,
                result,
            )
            .map(HistoryRecord::from)
            .unwrap_or_else(|_| HistoryRecord {
                id: (self.history.len() + 1) as i64,
                session_id: session_id.into(),
                created_at: now,
                from_lang: from_lang.into(),
                to_lang: to_lang.into(),
                asr_engine: asr_engine.into(),
                translator: translator.into(),
                speaker_label: speaker_label.into(),
                query: query.into(),
                result: result.into(),
            })
        } else {
            HistoryRecord {
                id: (self.history.len() + 1) as i64,
                session_id: session_id.into(),
                created_at: now,
                from_lang: from_lang.into(),
                to_lang: to_lang.into(),
                asr_engine: asr_engine.into(),
                translator: translator.into(),
                speaker_label: speaker_label.into(),
                query: query.into(),
                result: result.into(),
            }
        };
        let id = rec.id;
        self.history.insert(0, rec);
        id
    }

    pub fn start_history_session(
        &mut self,
        kind: &str,
        title: String,
        media_path: Option<String>,
        diarized: bool,
    ) -> String {
        let uid = Transcript::new("", "").id;
        let id = format!("sess-{}", uid.simple());
        let sess = HistorySession {
            id: id.clone(),
            title,
            kind: kind.to_string(),
            started_at: chrono::Utc::now().to_rfc3339(),
            ended_at: None,
            from_lang: self.config.source_language.to_uppercase(),
            to_lang: if self.config.enable_translate {
                self.config.target_language.to_uppercase()
            } else {
                String::new()
            },
            asr_engine: self
                .profiles
                .active_asr()
                .map(|a| a.dropdown_label())
                .unwrap_or_else(|| "None".into()),
            translator: if self.config.enable_translate {
                self.active_translator_display()
            } else {
                "ASR Only".into()
            },
            diarized,
            media_path,
        };
        if let Some(db) = &self.db {
            let _ = db.upsert_history_session(&sess);
        }
        self.history_sessions.insert(0, sess);
        id
    }

    pub fn end_history_session(&mut self, session_id: &str) {
        if let Some(sess) = self
            .history_sessions
            .iter_mut()
            .find(|s| s.id == session_id)
        {
            sess.ended_at = Some(chrono::Utc::now().to_rfc3339());
            let cloned = sess.clone();
            if let Some(db) = &self.db {
                let _ = db.upsert_history_session(&cloned);
            }
        }
    }

    /// Returns history grouped by session (newest first). Any legacy rows without `session_id`
    /// are automatically grouped cleanly by date (`legacy-YYYY-MM-DD`).
    pub fn grouped_history_sessions(&self) -> Vec<(HistorySession, Vec<HistoryRecord>)> {
        let mut by_session: BTreeMap<String, Vec<HistoryRecord>> = BTreeMap::new();
        for rec in &self.history {
            let key = if !rec.session_id.trim().is_empty() {
                rec.session_id.clone()
            } else {
                let day = rec.created_at.get(0..10).unwrap_or("earlier");
                format!("legacy-{day}")
            };
            by_session.entry(key).or_default().push(rec.clone());
        }

        let mut out: Vec<(HistorySession, Vec<HistoryRecord>)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for sess in &self.history_sessions {
            let mut entries = by_session.remove(&sess.id).unwrap_or_default();
            entries.sort_by_key(|r| r.id);
            seen.insert(sess.id.clone());
            out.push((sess.clone(), entries));
        }
        for (sid, mut entries) in by_session {
            if seen.contains(&sid) {
                continue;
            }
            entries.sort_by_key(|r| r.id);
            let first = entries.first();
            let last = entries.last();
            let day = sid.strip_prefix("legacy-").unwrap_or(&sid);
            let synth = HistorySession {
                id: sid.clone(),
                title: if sid.starts_with("legacy-") {
                    format!("Earlier Session ({day})")
                } else {
                    format!("Session {day}")
                },
                kind: "manual".into(),
                started_at: first.map(|r| r.created_at.clone()).unwrap_or_default(),
                ended_at: last.map(|r| r.created_at.clone()),
                from_lang: first.map(|r| r.from_lang.clone()).unwrap_or_default(),
                to_lang: first.map(|r| r.to_lang.clone()).unwrap_or_default(),
                asr_engine: first.map(|r| r.asr_engine.clone()).unwrap_or_default(),
                translator: first.map(|r| r.translator.clone()).unwrap_or_default(),
                diarized: entries.iter().any(|r| !r.speaker_label.is_empty()),
                media_path: None,
            };
            out.push((synth, entries));
        }
        out.sort_by(|a, b| b.0.started_at.cmp(&a.0.started_at));
        out
    }

    pub fn delete_history_session(&mut self, session_id: &str) {
        if let Some(db) = &self.db {
            let _ = db.delete_history_session(session_id);
        }
        if let Some(day) = session_id.strip_prefix("legacy-") {
            self.history
                .retain(|h| !(h.session_id.is_empty() && h.created_at.starts_with(day)));
        } else {
            self.history.retain(|h| h.session_id != session_id);
            self.history_sessions.retain(|s| s.id != session_id);
        }
        self.expanded_history_session_ids.remove(session_id);
        if self.selected_history_session_id.as_deref() == Some(session_id) {
            self.selected_history_session_id = None;
        }
        if self.history_modal_session_id.as_deref() == Some(session_id) {
            self.history_modal_session_id = None;
        }
    }

    pub fn rename_live_speaker(&mut self, speaker_id: &str, new_name: &str) {
        let trimmed = new_name.trim();
        if !trimmed.is_empty() {
            self.live_transcript.rename_speaker(speaker_id, trimmed);
        }
        self.editing_speaker_id = None;
    }

    pub fn reset_live_speakers(&mut self) {
        self.diarizer_reset_gen.fetch_add(1, Ordering::Relaxed);
        self.live_transcript.speakers.clear();
        self.editing_speaker_id = None;
        self.set_notice(
            InfoSeverity::Info,
            "Speaker clusters reset — next utterance starts fresh as Speaker 1.",
        );
    }

    pub fn delete_history_entry(&mut self, id: i64) {
        if let Some(db) = &self.db {
            let _ = db.delete_history(id);
        }
        self.history.retain(|h| h.id != id);
        if self.selected_history_id == Some(id) {
            self.selected_history_id = None;
        }
    }

    pub fn clear_all_history(&mut self) {
        if let Some(db) = &self.db {
            let _ = db.clear_history();
        }
        self.history.clear();
        self.history_sessions.clear();
        self.expanded_history_session_ids.clear();
        self.selected_history_session_id = None;
        self.history_modal_session_id = None;
        self.selected_history_id = None;
    }

    pub(crate) fn partial(
        &mut self,
        input: Option<st_core::AudioCaptureMode>,
        text: Option<String>,
        translated: bool,
    ) {
        use st_core::AudioCaptureMode::*;
        if let Some(mode) = input {
            let index = usize::from(mode == SystemLoopback);
            self.split_partials[index] = text;
            let lines = ["Mic", "Speaker"]
                .into_iter()
                .zip(&self.split_partials)
                .filter_map(|(name, text)| text.as_ref().map(|line| format!("{name} · {line}")))
                .collect::<Vec<_>>()
                .join("\n");
            self.live_partial_text = (!lines.is_empty()).then_some(lines);
        } else {
            self.split_partials = [None, None];
            self.live_partial_text = text;
        }
        self.live_partial_translated = if translated {
            self.live_partial_text.clone()
        } else {
            None
        };
    }

    pub fn clear_live_subtitles(&mut self) {
        self.live_transcript.segments.clear();
        self.live_transcript.speakers.clear();
        self.partial(None, None, false);
        self.editing_speaker_id = None;
        self.diarizer_reset_gen.fetch_add(1, Ordering::Relaxed);
        let _ = self.subtitle_broadcast.send(String::new());
        self.push_log("INFO", "st_ui::overlay", "Cleared live subtitles");
        self.notify_ui();
    }
}
