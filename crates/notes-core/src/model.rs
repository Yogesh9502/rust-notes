use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Full note record stored inside an encrypted `.rnote` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Stable unique identifier used as the remote cloud filename (`<id>.rnote`).
    pub id: Uuid,
    /// Note title (kept inside encrypted payload so cloud storage never sees it).
    pub title: String,
    /// Free-form tags for organization and filtering.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Markdown body text.
    pub body: String,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp (UTC) used for sync comparisons.
    pub updated_at: DateTime<Utc>,
    /// Soft-delete tombstone flag so deletions propagate safely during cloud sync.
    #[serde(default)]
    pub deleted: bool,
    /// Optional content hash (SHA-256 hex) for fast change detection during sync.
    #[serde(default)]
    pub content_hash: String,
}

/// Lightweight metadata returned when listing notes in CLI/UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSummary {
    pub id: Uuid,
    pub title: String,
    pub tags: Vec<String>,
    pub updated_at: DateTime<Utc>,
    pub snippet: String,
}

impl Note {
    /// Creates a new note with a fresh UUID v4, normalized tags, and UTC timestamps.
    pub fn new(title: impl Into<String>, body: impl Into<String>, tags: Vec<String>) -> Self {
        let now = Utc::now();
        let mut note = Self {
            id: Uuid::new_v4(),
            title: title.into().trim().to_string(),
            tags: normalize_tags(tags),
            body: body.into(),
            created_at: now,
            updated_at: now,
            deleted: false,
            content_hash: String::new(),
        };
        note.refresh_hash();
        note
    }

    /// Updates note fields, bumps `updated_at`, and recomputes `content_hash`.
    pub fn update(
        &mut self,
        title: Option<String>,
        body: Option<String>,
        tags: Option<Vec<String>>,
    ) {
        if let Some(t) = title {
            self.title = t.trim().to_string();
        }
        if let Some(b) = body {
            self.body = b;
        }
        if let Some(new_tags) = tags {
            self.tags = normalize_tags(new_tags);
        }
        self.updated_at = Utc::now();
        self.refresh_hash();
    }

    /// Marks the note as deleted (tombstone) for conflict-safe cloud sync.
    pub fn mark_deleted(&mut self) {
        self.deleted = true;
        self.updated_at = Utc::now();
        self.refresh_hash();
    }

    /// Computes a deterministic SHA-256 hash of title, tags, body, and deleted state.
    pub fn refresh_hash(&mut self) {
        let mut hasher = Sha256::new();
        hasher.update(self.title.as_bytes());
        hasher.update([0u8]);
        for tag in &self.tags {
            hasher.update(tag.as_bytes());
            hasher.update([0x1fu8]);
        }
        hasher.update([0u8]);
        hasher.update(self.body.as_bytes());
        hasher.update([0u8, u8::from(self.deleted)]);
        self.content_hash = format!("{:x}", hasher.finalize());
    }

    /// Produces a short plain-text summary for list views.
    pub fn summary(&self) -> NoteSummary {
        let snippet = self
            .body
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("")
            .chars()
            .take(80)
            .collect::<String>();

        NoteSummary {
            id: self.id,
            title: self.title.clone(),
            tags: self.tags.clone(),
            updated_at: self.updated_at,
            snippet,
        }
    }

    /// Exports the note as portable Markdown with simple YAML frontmatter.
    pub fn to_markdown(&self) -> String {
        let tags_line = if self.tags.is_empty() {
            "[]".to_string()
        } else {
            let quoted: Vec<String> = self
                .tags
                .iter()
                .map(|t| format!("\"{}\"", t.replace('"', "\\\"")))
                .collect();
            format!("[{}]", quoted.join(", "))
        };

        format!(
            "---\nid: {}\ntitle: \"{}\"\ntags: {}\ncreated_at: {}\nupdated_at: {}\n---\n\n{}\n",
            self.id,
            self.title.replace('"', "\\\""),
            tags_line,
            self.created_at.to_rfc3339(),
            self.updated_at.to_rfc3339(),
            self.body.trim_end(),
        )
    }
}

/// Cleans, lowercases, sorts, and deduplicates tags.
pub fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut cleaned: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().trim_start_matches('#').to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    cleaned.sort();
    cleaned.dedup();
    cleaned
}
