use crate::config::AppConfig;
use crate::custom_tasks::{CustomTask, OverlayToolbarAction, OverlayToolbarItem};
use crate::filter::HallucinationFilterPack;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Persistent utterance record stored in SQLite (`speech_translate.db`), grouped under a `HistorySession`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    #[serde(default)]
    pub session_id: String,
    pub created_at: String,
    pub from_lang: String,
    pub to_lang: String,
    pub asr_engine: String,
    pub translator: String,
    #[serde(default)]
    pub speaker_label: String,
    pub query: String,
    pub result: String,
}

/// Session-level grouping for transcription & translation history (live mic, system audio, batch job, manual).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistorySession {
    pub id: String,
    pub title: String,
    /// `"live_mic"`, `"live_speaker"`, `"batch"`, or `"manual"`.
    pub kind: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub from_lang: String,
    pub to_lang: String,
    pub asr_engine: String,
    pub translator: String,
    pub diarized: bool,
    pub media_path: Option<String>,
}

/// Workflow status for projects tracked in the Media & Subtitle Hub.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaProjectStatus {
    #[default]
    Unreviewed,
    InProgress,
    Completed,
    Archived,
}

impl MediaProjectStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unreviewed => "Unreviewed",
            Self::InProgress => "In Progress",
            Self::Completed => "Completed",
            Self::Archived => "Archived",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Unreviewed => Self::InProgress,
            Self::InProgress => Self::Completed,
            Self::Completed => Self::Archived,
            Self::Archived => Self::Unreviewed,
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Unreviewed,
            Self::InProgress,
            Self::Completed,
            Self::Archived,
        ]
    }
}

/// Persistent reference linking Batch Process outputs or imported media/subtitles to the Subtitle Editor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaProject {
    /// Original selection retained even when the project links to a managed copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_path: Option<String>,
    /// SHA-256 of the original bytes. Independent of the file name or location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_run: Option<crate::BatchRun>,
    pub id: String,
    pub title: String,
    pub media_path: Option<String>,
    pub subtitle_json_path: Option<String>,
    #[serde(default)]
    pub exported_paths: Vec<String>,
    pub source_lang: String,
    pub target_lang: Option<String>,
    pub asr_engine: String,
    pub translator: Option<String>,
    #[serde(default)]
    pub diarized: bool,
    #[serde(default)]
    pub speaker_count: usize,
    #[serde(default)]
    pub cue_count: usize,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub status: MediaProjectStatus,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
    pub last_opened_at: Option<String>,
}

impl MediaProject {
    pub fn media_missing(&self) -> bool {
        self.media_path
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty() && !Path::new(p).exists())
    }

    pub fn subtitle_missing(&self) -> bool {
        self.subtitle_json_path
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty() && !Path::new(p).exists())
    }

    pub fn has_missing_files(&self) -> bool {
        self.media_missing() || self.subtitle_missing()
    }

    pub fn file_ext_badge(&self) -> String {
        if let Some(p) = &self.media_path {
            if let Some(ext) = Path::new(p).extension().and_then(|e| e.to_str()) {
                return ext.to_uppercase();
            }
        }
        if let Some(p) = &self.subtitle_json_path {
            if let Some(ext) = Path::new(p).extension().and_then(|e| e.to_str()) {
                return ext.to_uppercase();
            }
        }
        "SUB".into()
    }
}

pub const DB_SCHEMA_VERSION: u32 = 2;

/// SQLite-backed application database (`{base_dir}/speech_translate.db`).
/// Stores settings, history, hallucination filter packs, overlay toolbar layouts, and custom tasks,
/// while keeping transparent JSON exports for profiles and custom models in `{base_dir}/config/`.
pub struct AppDatabase {
    conn: Connection,
}

impl AppDatabase {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS kv_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at TEXT NOT NULL,
                from_lang TEXT NOT NULL,
                to_lang TEXT NOT NULL,
                asr_engine TEXT NOT NULL,
                translator TEXT NOT NULL,
                query TEXT NOT NULL,
                result TEXT NOT NULL,
                session_id TEXT NOT NULL DEFAULT '',
                speaker_label TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS history_sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                kind TEXT NOT NULL,
                started_at TEXT NOT NULL,
                ended_at TEXT,
                from_lang TEXT NOT NULL,
                to_lang TEXT NOT NULL,
                asr_engine TEXT NOT NULL,
                translator TEXT NOT NULL,
                diarized INTEGER NOT NULL DEFAULT 0,
                media_path TEXT
            );

            CREATE TABLE IF NOT EXISTS media_projects (
                id TEXT PRIMARY KEY,
                updated_at TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS hallucination_packs (
                id TEXT PRIMARY KEY,
                sort_order INTEGER NOT NULL DEFAULT 0,
                payload_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS overlay_toolbar (
                id TEXT PRIMARY KEY,
                sort_order INTEGER NOT NULL DEFAULT 0,
                payload_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS custom_tasks (
                id TEXT PRIMARY KEY,
                sort_order INTEGER NOT NULL DEFAULT 0,
                payload_json TEXT NOT NULL
            );
            ",
        )?;
        // Safe migrations for existing SQLite databases created before session-grouped history.
        let _ = conn.execute(
            "ALTER TABLE history ADD COLUMN session_id TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE history ADD COLUMN speaker_label TEXT NOT NULL DEFAULT ''",
            [],
        );
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(
            "
            CREATE TABLE kv_settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL, updated_at TEXT NOT NULL);
            CREATE TABLE history (id INTEGER PRIMARY KEY AUTOINCREMENT, created_at TEXT NOT NULL, from_lang TEXT NOT NULL, to_lang TEXT NOT NULL, asr_engine TEXT NOT NULL, translator TEXT NOT NULL, query TEXT NOT NULL, result TEXT NOT NULL, session_id TEXT NOT NULL DEFAULT '', speaker_label TEXT NOT NULL DEFAULT '');
            CREATE TABLE history_sessions (id TEXT PRIMARY KEY, title TEXT NOT NULL, kind TEXT NOT NULL, started_at TEXT NOT NULL, ended_at TEXT, from_lang TEXT NOT NULL, to_lang TEXT NOT NULL, asr_engine TEXT NOT NULL, translator TEXT NOT NULL, diarized INTEGER NOT NULL DEFAULT 0, media_path TEXT);
            CREATE TABLE media_projects (id TEXT PRIMARY KEY, updated_at TEXT NOT NULL, payload_json TEXT NOT NULL);
            CREATE TABLE hallucination_packs (id TEXT PRIMARY KEY, sort_order INTEGER NOT NULL DEFAULT 0, payload_json TEXT NOT NULL);
            CREATE TABLE overlay_toolbar (id TEXT PRIMARY KEY, sort_order INTEGER NOT NULL DEFAULT 0, payload_json TEXT NOT NULL);
            CREATE TABLE custom_tasks (id TEXT PRIMARY KEY, sort_order INTEGER NOT NULL DEFAULT 0, payload_json TEXT NOT NULL);
            ",
        )?;
        Ok(Self { conn })
    }

    // ---- AppConfig KV ----

    pub fn load_config(&self) -> Result<Option<AppConfig>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value_json FROM kv_settings WHERE key = 'app_config'")?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let raw: String = row.get(0)?;
            let cfg = serde_json::from_str(&raw)?;
            Ok(Some(cfg))
        } else {
            Ok(None)
        }
    }

    pub fn save_config(&self, cfg: &AppConfig) -> Result<(), DbError> {
        let json = serde_json::to_string(cfg)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO kv_settings (key, value_json, updated_at) VALUES ('app_config', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![json, now],
        )?;
        Ok(())
    }

    pub fn integrity_check(&self) -> Result<String, DbError> {
        let status: String = self
            .conn
            .query_row("PRAGMA integrity_check;", [], |row| row.get(0))?;
        Ok(status)
    }

    // ---- History & Sessions CRUD ----

    pub fn upsert_history_session(&self, session: &HistorySession) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO history_sessions (id, title, kind, started_at, ended_at, from_lang, to_lang, asr_engine, translator, diarized, media_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
               title = excluded.title,
               ended_at = excluded.ended_at,
               from_lang = excluded.from_lang,
               to_lang = excluded.to_lang,
               asr_engine = excluded.asr_engine,
               translator = excluded.translator,
               diarized = excluded.diarized,
               media_path = excluded.media_path",
            params![
                session.id,
                session.title,
                session.kind,
                session.started_at,
                session.ended_at,
                session.from_lang,
                session.to_lang,
                session.asr_engine,
                session.translator,
                if session.diarized { 1i64 } else { 0i64 },
                session.media_path,
            ],
        )?;
        Ok(())
    }

    pub fn list_history_sessions(&self, limit: usize) -> Result<Vec<HistorySession>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, kind, started_at, ended_at, from_lang, to_lang, asr_engine, translator, diarized, media_path
             FROM history_sessions ORDER BY started_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let diar: i64 = r.get(9)?;
            Ok(HistorySession {
                id: r.get(0)?,
                title: r.get(1)?,
                kind: r.get(2)?,
                started_at: r.get(3)?,
                ended_at: r.get(4)?,
                from_lang: r.get(5)?,
                to_lang: r.get(6)?,
                asr_engine: r.get(7)?,
                translator: r.get(8)?,
                diarized: diar != 0,
                media_path: r.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn delete_history_session(&self, session_id: &str) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        if let Some(day) = session_id.strip_prefix("legacy-") {
            tx.execute(
                "DELETE FROM history WHERE session_id = '' AND substr(created_at, 1, 10) = ?1",
                params![day],
            )?;
        } else {
            tx.execute(
                "DELETE FROM history WHERE session_id = ?1",
                params![session_id],
            )?;
            tx.execute(
                "DELETE FROM history_sessions WHERE id = ?1",
                params![session_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn insert_history(
        &self,
        from_lang: &str,
        to_lang: &str,
        asr_engine: &str,
        translator: &str,
        query: &str,
        result: &str,
    ) -> Result<HistoryEntry, DbError> {
        self.insert_history_in_session(
            "", "", from_lang, to_lang, asr_engine, translator, query, result,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_history_in_session(
        &self,
        session_id: &str,
        speaker_label: &str,
        from_lang: &str,
        to_lang: &str,
        asr_engine: &str,
        translator: &str,
        query: &str,
        result: &str,
    ) -> Result<HistoryEntry, DbError> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO history (created_at, from_lang, to_lang, asr_engine, translator, query, result, session_id, speaker_label)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                now,
                from_lang,
                to_lang,
                asr_engine,
                translator,
                query,
                result,
                session_id,
                speaker_label
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(HistoryEntry {
            id,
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
    }

    /// A translation may finish after the user deleted or edited the original.
    pub fn finish_history_translation(
        &self,
        id: i64,
        session: &str,
        query: &str,
        result: &str,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE history SET result = ?1 WHERE id = ?2 AND session_id = ?3 AND query = ?4 AND result = ''",
            params![result,id,session,query],
        )?;
        Ok(())
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, created_at, from_lang, to_lang, asr_engine, translator, query, result, session_id, speaker_label
             FROM history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                created_at: r.get(1)?,
                from_lang: r.get(2)?,
                to_lang: r.get(3)?,
                asr_engine: r.get(4)?,
                translator: r.get(5)?,
                query: r.get(6)?,
                result: r.get(7)?,
                session_id: r.get(8)?,
                speaker_label: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn delete_history(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM history WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM history", [])?;
        tx.execute("DELETE FROM history_sessions", [])?;
        tx.commit()?;
        Ok(())
    }

    // ---- Media & Subtitle Hub Projects ----

    pub fn upsert_media_project(&self, project: &MediaProject) -> Result<(), DbError> {
        let json = serde_json::to_string(project)?;
        self.conn.execute(
            "INSERT INTO media_projects (id, updated_at, payload_json) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at, payload_json = excluded.payload_json",
            params![project.id, project.updated_at, json],
        )?;
        Ok(())
    }

    pub fn list_media_projects(&self) -> Result<Vec<MediaProject>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM media_projects ORDER BY updated_at DESC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for raw in rows {
            if let Ok(p) = serde_json::from_str::<MediaProject>(&raw?) {
                out.push(p);
            }
        }
        Ok(out)
    }

    pub fn delete_media_project(&self, id: &str) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM media_projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---- Hallucination Filter Packs ----

    pub fn load_or_seed_hallucination_packs(
        &self,
    ) -> Result<Vec<HallucinationFilterPack>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT payload_json FROM hallucination_packs ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut packs = Vec::new();
        for raw in rows {
            if let Ok(mut p) = serde_json::from_str::<HallucinationFilterPack>(&raw?) {
                if p.id == "base-filter" && p.name == "Base Filter" {
                    p.name = "Whisper Hallucination Filters".into();
                }
                packs.push(p);
            }
        }
        if packs.is_empty() || !packs.iter().any(|p| p.id == "base-filter") {
            let mut next = vec![HallucinationFilterPack::default_base_pack()];
            for p in packs {
                if !matches!(
                    p.id.as_str(),
                    "global-whisper" | "en-broadcast" | "ja-stream"
                ) {
                    next.push(p);
                }
            }
            self.save_hallucination_packs(&next)?;
            return Ok(next);
        }
        Ok(packs)
    }

    pub fn save_hallucination_packs(
        &self,
        packs: &[HallucinationFilterPack],
    ) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM hallucination_packs", [])?;
        for (idx, p) in packs.iter().enumerate() {
            let json = serde_json::to_string(p)?;
            tx.execute(
                "INSERT INTO hallucination_packs (id, sort_order, payload_json) VALUES (?1, ?2, ?3)",
                params![p.id, idx as i64, json],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ---- Overlay Toolbar Items ----

    pub fn load_or_seed_overlay_toolbar(&self) -> Result<Vec<OverlayToolbarItem>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM overlay_toolbar ORDER BY sort_order ASC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut items = Vec::new();
        let upgrade: bool = self.conn.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM kv_settings WHERE key = 'overlay_translate_v1')",
            [],
            |row| row.get(0),
        )?;
        let mut migrated = false;
        for raw in rows {
            if let Ok(mut it) = serde_json::from_str::<OverlayToolbarItem>(&raw?) {
                if upgrade
                    && it.action == OverlayToolbarAction::ToggleClickThrough
                    && it.icon == "sliders"
                {
                    it.icon = "click-through".into();
                    migrated = true;
                }
                items.push(it);
            }
        }
        drop(stmt);
        // Migrate old default mode selectors once. A later removal is intentional.
        let add_both: bool = self.conn.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM kv_settings WHERE key = 'overlay_both_v1')",
            [],
            |row| row.get(0),
        )?;
        if items.is_empty() {
            items = OverlayToolbarItem::default_toolbar();
            migrated = true;
        } else if add_both
            && items
                .iter()
                .any(|i| i.id == "tb-mic" && i.action == OverlayToolbarAction::RecordMic)
            && !items
                .iter()
                .any(|i| i.action == OverlayToolbarAction::RecordBoth || i.id == "tb-both")
            && let Some(idx) = items
                .iter()
                .position(|i| i.id == "tb-spk" && i.action == OverlayToolbarAction::RecordSpeaker)
            && let Some(mut both) = OverlayToolbarItem::default_toolbar()
                .into_iter()
                .find(|i| i.action == OverlayToolbarAction::RecordBoth)
        {
            both.row = items[idx].row;
            both.enabled = items[idx].enabled;
            both.show_text = items[idx].show_text;
            items.insert(idx + 1, both);
            migrated = true;
        }
        // Repair previously appended items without changing the order inside a row.
        if !items.is_sorted_by_key(|item| item.row)
            || items.iter().any(|item| !(1..=4).contains(&item.row))
        {
            OverlayToolbarItem::group_rows(&mut items);
            migrated = true;
        }
        if upgrade
            && !items.iter().any(|item| {
                item.action == OverlayToolbarAction::ToggleTranslate || item.id == "tb-translate"
            })
            && items.iter().any(|item| {
                item.row == 1
                    && matches!(
                        item.id.as_str(),
                        "tb-mode" | "tb-substyle" | "tb-s2s" | "tb-run"
                    )
            })
        {
            let index = items
                .iter()
                .position(|item| item.row > 1 || item.id == "tb-s2s")
                .unwrap_or(items.len());
            items.insert(index, OverlayToolbarItem::translation_button());
            migrated = true;
        }
        if migrated {
            self.save_overlay_toolbar(&items)?;
        }
        if upgrade {
            self.conn.execute("INSERT OR IGNORE INTO kv_settings (key, value_json, updated_at) VALUES ('overlay_translate_v1', 'true', CURRENT_TIMESTAMP)", [])?;
        }
        if add_both {
            self.conn.execute("INSERT OR IGNORE INTO kv_settings (key, value_json, updated_at) VALUES ('overlay_both_v1', 'true', CURRENT_TIMESTAMP)", [])?;
        }
        Ok(items)
    }

    pub fn save_overlay_toolbar(&self, items: &[OverlayToolbarItem]) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM overlay_toolbar", [])?;
        for (idx, it) in items.iter().enumerate() {
            let json = serde_json::to_string(it)?;
            tx.execute(
                "INSERT INTO overlay_toolbar (id, sort_order, payload_json) VALUES (?1, ?2, ?3)",
                params![it.id, idx as i64, json],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ---- ShareX-style Custom Tasks ----

    pub fn load_or_seed_custom_tasks(&self) -> Result<Vec<CustomTask>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM custom_tasks ORDER BY sort_order ASC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut tasks = Vec::new();
        for raw in rows {
            if let Ok(t) = serde_json::from_str::<CustomTask>(&raw?) {
                tasks.push(t);
            }
        }
        if tasks.is_empty() {
            let defaults = CustomTask::default_tasks();
            self.save_custom_tasks(&defaults)?;
            return Ok(defaults);
        }
        Ok(tasks)
    }

    pub fn save_custom_tasks(&self, tasks: &[CustomTask]) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM custom_tasks", [])?;
        for (idx, t) in tasks.iter().enumerate() {
            let json = serde_json::to_string(t)?;
            tx.execute(
                "INSERT INTO custom_tasks (id, sort_order, payload_json) VALUES (?1, ?2, ?3)",
                params![t.id, idx as i64, json],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_groups_old_rows_and_upgrades_translate_once() {
        let db = AppDatabase::open_in_memory().unwrap();
        let mut legacy = OverlayToolbarItem::default_toolbar();
        legacy.retain(|item| item.action != OverlayToolbarAction::ToggleTranslate);
        let mut extra = OverlayToolbarItem::new_button();
        extra.icon = "heart".into();
        extra.toggle = Some(true);
        legacy.push(extra.clone());
        db.save_overlay_toolbar(&legacy).unwrap();
        let mut items = db.load_or_seed_overlay_toolbar().unwrap();
        assert!(items.is_sorted_by_key(|i| i.row));
        assert_eq!(items.iter().rfind(|i| i.row == 1), Some(&extra));
        let translation = items
            .iter()
            .find(|i| i.action == OverlayToolbarAction::ToggleTranslate)
            .unwrap();
        assert!(translation.is_toggle() && translation.enabled && translation.row == 1);
        items.retain(|item| item.id != "tb-translate");
        db.save_overlay_toolbar(&items).unwrap();
        assert_eq!(db.load_or_seed_overlay_toolbar().unwrap(), items);
    }

    #[test]
    fn toolbar_preserves_existing_translation_and_moves_to_end_of_row() {
        let db = AppDatabase::open_in_memory().unwrap();
        let mut items = OverlayToolbarItem::default_toolbar();
        items.retain(|item| item.id != "tb-translate");
        let mut custom = OverlayToolbarItem::translation_button();
        custom.id = "custom-translate".into();
        custom.icon = "star".into();
        custom.toggle = Some(false);
        custom.row = 2;
        items.push(custom.clone());
        db.save_overlay_toolbar(&items).unwrap();
        assert_eq!(db.load_or_seed_overlay_toolbar().unwrap(), items);
        custom.row = 1;
        custom.clone().place(&mut items);
        let index = items.iter().rposition(|item| item.row == 1).unwrap();
        assert_eq!(items[index], custom);
        assert!(!items[index].is_toggle());
        assert!(items.is_sorted_by_key(|item| item.row));
        let mut json = serde_json::to_value(custom).unwrap();
        json.as_object_mut().unwrap().remove("toggle");
        assert!(
            serde_json::from_value::<OverlayToolbarItem>(json)
                .unwrap()
                .is_toggle()
        );
    }

    #[test]
    fn upgrade_toolbar_keeps_custom_rows_and_respects_later_removal() {
        let db = AppDatabase::open_in_memory().unwrap();
        let mut legacy = OverlayToolbarItem::default_toolbar();
        legacy.retain(|i| i.action != OverlayToolbarAction::RecordBoth);
        legacy.iter_mut().find(|i| i.id == "tb-spk").unwrap().row = 3;
        db.save_overlay_toolbar(&legacy).unwrap();
        let upgraded = db.load_or_seed_overlay_toolbar().unwrap();
        assert_eq!(upgraded.len(), legacy.len() + 1);
        assert_eq!(
            upgraded
                .iter()
                .find(|i| i.action == OverlayToolbarAction::RecordBoth)
                .unwrap()
                .row,
            3
        );
        db.save_overlay_toolbar(&legacy).unwrap();
        assert_eq!(
            db.load_or_seed_overlay_toolbar().unwrap().len(),
            legacy.len()
        );
    }

    #[test]
    fn sqlite_roundtrips_history_packs_toolbar_and_tasks() {
        let db = AppDatabase::open_in_memory().unwrap();
        let cfg = AppConfig::default();
        db.save_config(&cfg).unwrap();
        assert!(db.load_config().unwrap().is_some());

        let h = db
            .insert_history("EN", "JA", "whisper.cpp", "Google", "Hello", "こんにちは")
            .unwrap();
        assert_eq!(db.list_history(50).unwrap().len(), 1);
        db.delete_history(h.id).unwrap();
        assert!(db.list_history(50).unwrap().is_empty());

        let packs = db.load_or_seed_hallucination_packs().unwrap();
        assert_eq!(packs[0].id, "base-filter");
        let mut legacy = packs.clone();
        legacy[0].name = "Base Filter".into();
        legacy[0].enabled = false;
        db.save_hallucination_packs(&legacy).unwrap();
        let upgraded = db.load_or_seed_hallucination_packs().unwrap();
        assert_eq!(upgraded[0].name, "Whisper Hallucination Filters");
        assert!(!upgraded[0].enabled);
        assert_eq!(upgraded[0].rules.len(), packs[0].rules.len());
        assert!(packs[0].rules.len() > 200);
        let toolbar = db.load_or_seed_overlay_toolbar().unwrap();
        assert!(toolbar.len() >= 10);
        let click_tb = toolbar
            .iter()
            .find(|i| i.action == OverlayToolbarAction::ToggleClickThrough)
            .unwrap();
        assert_eq!(click_tb.icon, "click-through");

        let sess = HistorySession {
            id: "sess-1".into(),
            title: "Meeting".into(),
            kind: "live_speaker".into(),
            started_at: Utc::now().to_rfc3339(),
            ended_at: None,
            from_lang: "EN".into(),
            to_lang: "JA".into(),
            asr_engine: "whisper".into(),
            translator: "Google".into(),
            diarized: true,
            media_path: None,
        };
        db.upsert_history_session(&sess).unwrap();
        db.insert_history_in_session(
            "sess-1",
            "Speaker 1",
            "EN",
            "JA",
            "whisper",
            "Google",
            "Hi",
            "こんにちは",
        )
        .unwrap();
        assert_eq!(db.list_history_sessions(10).unwrap().len(), 1);
        assert_eq!(db.list_history(10).unwrap()[0].speaker_label, "Speaker 1");
        db.delete_history_session("sess-1").unwrap();
        assert!(db.list_history_sessions(10).unwrap().is_empty());
        assert!(db.list_history(10).unwrap().is_empty());

        let proj = MediaProject {
            import_path: None,
            source_sha256: None,
            batch_run: None,
            id: "proj-1".into(),
            title: "Demo".into(),
            media_path: Some("demo.mp4".into()),
            subtitle_json_path: None,
            exported_paths: Vec::new(),
            source_lang: "en".into(),
            target_lang: Some("ja".into()),
            asr_engine: "whisper".into(),
            translator: Some("Google".into()),
            diarized: false,
            speaker_count: 0,
            cue_count: 5,
            duration_ms: 12000,
            favorite: true,
            status: MediaProjectStatus::InProgress,
            tags: vec!["podcast".into()],
            notes: String::new(),
            created_at: Utc::now().to_rfc3339(),
            updated_at: Utc::now().to_rfc3339(),
            last_opened_at: None,
        };
        db.upsert_media_project(&proj).unwrap();
        assert_eq!(db.list_media_projects().unwrap().len(), 1);
        db.delete_media_project("proj-1").unwrap();
        assert!(db.list_media_projects().unwrap().is_empty());

        let tasks = db.load_or_seed_custom_tasks().unwrap();
        assert!(tasks.is_empty());
        db.save_custom_tasks(&[CustomTask::default()]).unwrap();
        assert_eq!(db.load_or_seed_custom_tasks().unwrap().len(), 1);
    }
}
