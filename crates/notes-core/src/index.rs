use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use uuid::Uuid;

use crate::{
    error::{NotesError, Result},
    model::{Note, NoteSummary},
};

/// SQLite FTS5 full-text search index.
///
/// By default, `VaultSession` opens this **in memory** so no decrypted note text
/// is ever persisted to disk outside the encrypted `.rnote` files.
pub struct SearchIndex {
    conn: Connection,
}

impl SearchIndex {
    /// Opens an ephemeral in-memory FTS5 search index (recommended for zero-knowledge vaults).
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let index = Self { conn };
        index.init_schema()?;
        Ok(index)
    }

    /// Opens a persistent SQLite FTS5 index at `path` (optional for non-sensitive/dev use).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        let index = Self { conn };
        index.init_schema()?;
        Ok(index)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS notes_meta (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                folder TEXT,
                tags_json TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                snippet TEXT NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                open_tasks INTEGER NOT NULL DEFAULT 0,
                has_attachments INTEGER NOT NULL DEFAULT 0
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                id UNINDEXED,
                title,
                tags,
                body,
                tokenize = 'unicode61'
            );
            "#,
        )?;
        Ok(())
    }

    /// Rebuilds the entire index from a slice of decrypted notes.
    pub fn rebuild(&mut self, notes: &[Note]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM notes_meta", [])?;
        tx.execute("DELETE FROM notes_fts", [])?;
        for note in notes {
            if !note.deleted {
                Self::upsert_in_tx(&tx, note)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Inserts or replaces a note in the index (removes it automatically if soft-deleted).
    pub fn upsert(&mut self, note: &Note) -> Result<()> {
        if note.deleted {
            return self.remove(note.id);
        }
        let tx = self.conn.transaction()?;
        Self::upsert_in_tx(&tx, note)?;
        tx.commit()?;
        Ok(())
    }

    fn upsert_in_tx(tx: &rusqlite::Transaction<'_>, note: &Note) -> Result<()> {
        let id_str = note.id.to_string();
        let summary = note.summary();
        let tags_json = serde_json::to_string(&note.tags)?;
        let tags_text = match &note.folder {
            Some(f) => format!("{} {}", f, note.tags.join(" ")),
            None => note.tags.join(" "),
        };

        tx.execute(
            r#"
            INSERT INTO notes_meta (id, title, folder, tags_json, updated_at, snippet, pinned, open_tasks, has_attachments)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                folder = excluded.folder,
                tags_json = excluded.tags_json,
                updated_at = excluded.updated_at,
                snippet = excluded.snippet,
                pinned = excluded.pinned,
                open_tasks = excluded.open_tasks,
                has_attachments = excluded.has_attachments
            "#,
            params![
                id_str,
                note.title,
                note.folder,
                tags_json,
                note.updated_at.to_rfc3339(),
                summary.snippet,
                i32::from(note.pinned),
                summary.open_tasks as i64,
                i32::from(summary.has_attachments),
            ],
        )?;

        tx.execute("DELETE FROM notes_fts WHERE id = ?1", params![id_str])?;
        tx.execute(
            "INSERT INTO notes_fts (id, title, tags, body) VALUES (?1, ?2, ?3, ?4)",
            params![id_str, note.title, tags_text, note.body],
        )?;
        Ok(())
    }

    /// Removes a note from the search index.
    pub fn remove(&mut self, id: Uuid) -> Result<()> {
        let id_str = id.to_string();
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM notes_meta WHERE id = ?1", params![id_str])?;
        tx.execute("DELETE FROM notes_fts WHERE id = ?1", params![id_str])?;
        tx.commit()?;
        Ok(())
    }

    /// Performs a ranked full-text search across title, tags, and body (pinned first).
    pub fn search(&self, query: &str) -> Result<Vec<NoteSummary>> {
        let fts_query = build_fts_query(query);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = self.conn.prepare(
            r#"
            SELECT m.id, m.title, m.folder, m.tags_json, m.updated_at, m.snippet, m.pinned, m.open_tasks, m.has_attachments
            FROM notes_fts f
            INNER JOIN notes_meta m ON m.id = f.id
            WHERE notes_fts MATCH ?1
            ORDER BY m.pinned DESC, bm25(notes_fts, 0.0, 10.0, 5.0, 1.0), m.updated_at DESC
            "#,
        )?;

        let rows = stmt.query_map(params![fts_query], |row| {
            let id_str: String = row.get(0)?;
            let title: String = row.get(1)?;
            let folder: Option<String> = row.get(2)?;
            let tags_json: String = row.get(3)?;
            let updated_str: String = row.get(4)?;
            let snippet: String = row.get(5)?;
            let pinned: i32 = row.get(6)?;
            let open_tasks: i64 = row.get(7)?;
            let has_attachments: i32 = row.get(8)?;
            Ok((
                id_str,
                title,
                folder,
                tags_json,
                updated_str,
                snippet,
                pinned != 0,
                open_tasks.max(0) as usize,
                has_attachments != 0,
            ))
        })?;

        let mut results = Vec::new();
        for row in rows {
            let (
                id_str,
                title,
                folder,
                tags_json,
                updated_str,
                snippet,
                pinned,
                open_tasks,
                has_attachments,
            ) = row?;
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| NotesError::InvalidNoteFormat(format!("invalid UUID in index: {e}")))?;
            let tags: Vec<String> = serde_json::from_str(&tags_json)?;
            let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| {
                    NotesError::InvalidNoteFormat(format!("invalid timestamp in index: {e}"))
                })?;

            results.push(NoteSummary {
                id,
                title,
                folder,
                tags,
                updated_at,
                snippet,
                pinned,
                open_tasks,
                has_attachments,
            });
        }

        Ok(results)
    }
}

/// Converts raw user search text into a safe FTS5 prefix query so punctuation
/// (like `rust-notes` or `c++`) never causes a syntax error.
fn build_fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .map(|term| {
            let escaped = term.replace('"', "\"\"");
            format!("\"{escaped}\"*")
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}
