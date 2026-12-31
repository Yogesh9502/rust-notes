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
    /// Optional folder/notebook name (kept encrypted inside `.rnote`).
    #[serde(default)]
    pub folder: Option<String>,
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
    /// Keeps important notes sorted to the top of note lists and search results.
    #[serde(default)]
    pub pinned: bool,
    /// Optional content hash (SHA-256 hex) for fast change detection during sync.
    #[serde(default)]
    pub content_hash: String,
}

/// Lightweight metadata returned when listing notes in CLI/UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSummary {
    pub id: Uuid,
    pub title: String,
    #[serde(default)]
    pub folder: Option<String>,
    pub tags: Vec<String>,
    pub updated_at: DateTime<Utc>,
    pub snippet: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub open_tasks: usize,
    #[serde(default)]
    pub has_attachments: bool,
}

impl Note {
    /// Creates a new note with a fresh UUID v4, normalized tags, and UTC timestamps.
    pub fn new(title: impl Into<String>, body: impl Into<String>, tags: Vec<String>) -> Self {
        let now = Utc::now();
        let mut note = Self {
            id: Uuid::new_v4(),
            title: title.into().trim().to_string(),
            folder: None,
            tags: normalize_tags(tags),
            body: body.into(),
            created_at: now,
            updated_at: now,
            deleted: false,
            pinned: false,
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

    /// Assigns or clears the note's folder/notebook and refreshes `content_hash`.
    pub fn set_folder(&mut self, folder: Option<String>) {
        self.folder = normalize_folder(folder);
        self.updated_at = Utc::now();
        self.refresh_hash();
    }

    /// Pins or unpins the note, bumping `updated_at` and refreshing `content_hash`.
    pub fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
        self.updated_at = Utc::now();
        self.refresh_hash();
    }

    /// Marks the note as deleted (tombstone) for conflict-safe cloud sync.
    pub fn mark_deleted(&mut self) {
        self.deleted = true;
        self.pinned = false;
        self.updated_at = Utc::now();
        self.refresh_hash();
    }

    /// Restores a soft-deleted note from Trash so it becomes active and syncs back.
    pub fn restore(&mut self) {
        self.deleted = false;
        self.updated_at = Utc::now();
        self.refresh_hash();
    }

    /// Computes a deterministic SHA-256 hash of title, tags, body, deleted, pinned, and folder state.
    ///
    /// Note: `pinned` and `folder` are only hashed when active/set so existing `.rnote` files
    /// keep their exact original hash (zero unnecessary re-uploads on upgrade).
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
        if self.pinned {
            hasher.update([0u8, b'p']);
        }
        if let Some(ref f) = self.folder {
            hasher.update([0u8, b'f']);
            hasher.update(f.as_bytes());
        }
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

        let mut open_tasks = 0usize;
        let mut in_fence = false;
        for line in self.body.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if !in_fence
                && (trimmed.starts_with("- [ ]")
                    || trimmed.starts_with("* [ ]")
                    || trimmed.starts_with("+ [ ]"))
            {
                open_tasks += 1;
            }
        }
        let has_attachments = self.body.to_ascii_lowercase().contains("rattach://");

        NoteSummary {
            id: self.id,
            title: self.title.clone(),
            folder: self.folder.clone(),
            tags: self.tags.clone(),
            updated_at: self.updated_at,
            snippet,
            pinned: self.pinned,
            open_tasks,
            has_attachments,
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
        let folder_line = match &self.folder {
            Some(f) => format!("folder: \"{}\"\n", f.replace('"', "\\\"")),
            None => String::new(),
        };
        let pinned_line = if self.pinned { "pinned: true\n" } else { "" };

        format!(
            "---\nid: {}\ntitle: \"{}\"\n{}tags: {}\n{}created_at: {}\nupdated_at: {}\n---\n\n{}\n",
            self.id,
            self.title.replace('"', "\\\""),
            folder_line,
            tags_line,
            pinned_line,
            self.created_at.to_rfc3339(),
            self.updated_at.to_rfc3339(),
            self.body.trim_end(),
        )
    }
}

/// Cleans and normalizes an optional folder/notebook name.
pub fn normalize_folder(folder: Option<String>) -> Option<String> {
    folder
        .map(|f| f.trim().trim_matches('/').to_string())
        .filter(|f| !f.is_empty())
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
