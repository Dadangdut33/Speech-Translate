use crate::config::AppConfig;
use crate::custom_tasks::{CustomTask, OverlayToolbarItem};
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

/// Persistent session/translation history entry stored in SQLite (`speech_translate.db`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub created_at: String,
    pub from_lang: String,
    pub to_lang: String,
    pub asr_engine: String,
    pub translator: String,
    pub query: String,
    pub result: String,
}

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
                result TEXT NOT NULL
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
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(
            "
            CREATE TABLE kv_settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL, updated_at TEXT NOT NULL);
            CREATE TABLE history (id INTEGER PRIMARY KEY AUTOINCREMENT, created_at TEXT NOT NULL, from_lang TEXT NOT NULL, to_lang TEXT NOT NULL, asr_engine TEXT NOT NULL, translator TEXT NOT NULL, query TEXT NOT NULL, result TEXT NOT NULL);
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

    // ---- History CRUD ----

    pub fn insert_history(
        &self,
        from_lang: &str,
        to_lang: &str,
        asr_engine: &str,
        translator: &str,
        query: &str,
        result: &str,
    ) -> Result<HistoryEntry, DbError> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO history (created_at, from_lang, to_lang, asr_engine, translator, query, result)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![now, from_lang, to_lang, asr_engine, translator, query, result],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(HistoryEntry {
            id,
            created_at: now,
            from_lang: from_lang.into(),
            to_lang: to_lang.into(),
            asr_engine: asr_engine.into(),
            translator: translator.into(),
            query: query.into(),
            result: result.into(),
        })
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, created_at, from_lang, to_lang, asr_engine, translator, query, result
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
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn delete_history(&self, id: i64) -> Result<(), DbError> {
        self.conn.execute("DELETE FROM history WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<(), DbError> {
        self.conn.execute("DELETE FROM history", [])?;
        Ok(())
    }

    // ---- Hallucination Filter Packs ----

    pub fn load_or_seed_hallucination_packs(&self) -> Result<Vec<HallucinationFilterPack>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM hallucination_packs ORDER BY sort_order ASC, id ASC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut packs = Vec::new();
        for raw in rows {
            if let Ok(p) = serde_json::from_str::<HallucinationFilterPack>(&raw?) {
                packs.push(p);
            }
        }
        if packs.is_empty() || !packs.iter().any(|p| p.id == "base-filter") {
            let mut next = vec![HallucinationFilterPack::default_base_pack()];
            for p in packs {
                if !matches!(p.id.as_str(), "global-whisper" | "en-broadcast" | "ja-stream") {
                    next.push(p);
                }
            }
            self.save_hallucination_packs(&next)?;
            return Ok(next);
        }
        Ok(packs)
    }

    pub fn save_hallucination_packs(&self, packs: &[HallucinationFilterPack]) -> Result<(), DbError> {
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
        for raw in rows {
            if let Ok(it) = serde_json::from_str::<OverlayToolbarItem>(&raw?) {
                items.push(it);
            }
        }
        if items.is_empty() {
            let defaults = OverlayToolbarItem::default_toolbar();
            self.save_overlay_toolbar(&defaults)?;
            return Ok(defaults);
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
        assert!(packs[0].rules.len() > 200);
        let toolbar = db.load_or_seed_overlay_toolbar().unwrap();
        assert!(toolbar.len() >= 10);
        let tasks = db.load_or_seed_custom_tasks().unwrap();
        assert!(tasks.is_empty());
        db.save_custom_tasks(&[CustomTask::default()]).unwrap();
        assert_eq!(db.load_or_seed_custom_tasks().unwrap().len(), 1);
    }
}
