use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::ai::{FileAnalysisResult, ProviderConfigRecord};
use crate::dedupe::{DuplicateGroupDto, DuplicateMemberDto};
use crate::error::{AppError, AppResult};
use crate::ops::{OperationBatchDto, OperationHistoryItemDto, OrganizationSuggestionDto};

pub const DEFAULT_CATEGORIES: &[&str] = &[
    "Projects",
    "Research",
    "Documentation",
    "Finance",
    "Education",
    "Personal",
    "Development",
    "Media",
    "Other",
    "Unknown",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderRecord {
    pub id: i64,
    pub path: String,
    pub enabled: bool,
    pub exclude_patterns: Vec<String>,
    pub last_scanned_at: Option<String>,
    pub created_at: String,
    pub file_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    pub id: i64,
    pub folder_id: i64,
    pub path: String,
    pub filename: String,
    pub extension: String,
    pub size_bytes: i64,
    pub mime_type: Option<String>,
    pub created_at_fs: Option<String>,
    pub modified_at_fs: String,
    pub blake3_hash: String,
    pub index_status: String,
    pub ai_status: String,
    pub error_message: Option<String>,
    pub updated_at: String,
    pub category: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedChunk {
    pub chunk_index: i64,
    pub content_text: String,
    pub page_or_section: Option<String>,
    pub char_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexJobRecord {
    pub id: i64,
    pub job_type: String,
    pub target_id: Option<i64>,
    pub status: String,
    pub attempts: i64,
    pub next_run_at: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexingStatusSummary {
    pub state: String,
    pub total_files: i64,
    pub indexed_files: i64,
    pub metadata_only_files: i64,
    pub error_files: i64,
    pub pending_jobs: i64,
    pub running_jobs: i64,
    pub failed_jobs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagRecord {
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryRecord {
    pub id: i64,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileAnalysisRecord {
    pub analyzed_hash: String,
    pub description: String,
    pub category: String,
    pub project_or_subject: Option<String>,
    pub document_type: Option<String>,
    pub model_used: String,
    pub analyzed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRelationshipRecord {
    pub target_file_id: i64,
    pub target_filename: String,
    pub target_path: String,
    pub relation_type: String,
    pub confidence: f64,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybookRecord {
    pub id: i64,
    pub folder_id: i64,
    pub name: String,
    pub mode: String,
    pub instruction: String,
    pub last_run_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderAliasRecord {
    pub id: i64,
    pub folder_id: i64,
    pub alias_term: String,
    pub canonical_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedViewRecord {
    pub id: i64,
    pub name: String,
    pub query: String,
    pub folder_id: Option<i64>,
    pub category: String,
    pub extension: String,
    pub date_preset: String,
    pub min_size_bytes: Option<i64>,
    pub is_builtin: bool,
    pub created_at: String,
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::init_connection(conn)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> AppResult<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA cache_size = -32000;
             PRAGMA temp_store = MEMORY;
             PRAGMA mmap_size = 268435456;",
        )?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.run_migrations()?;
        Ok(db)
    }

    pub fn with_conn<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&Connection) -> AppResult<T>,
    {
        let guard = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database mutex poisoned".to_string()))?;
        f(&guard)
    }

    pub fn with_conn_mut<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&mut Connection) -> AppResult<T>,
    {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database mutex poisoned".to_string()))?;
        f(&mut guard)
    }

    fn run_migrations(&self) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS folders (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    path TEXT NOT NULL UNIQUE,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    exclude_patterns_json TEXT NOT NULL DEFAULT '[]',
                    last_scanned_at TEXT,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS files (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                    path TEXT NOT NULL UNIQUE,
                    filename TEXT NOT NULL,
                    extension TEXT NOT NULL DEFAULT '',
                    size_bytes INTEGER NOT NULL,
                    mime_type TEXT,
                    created_at_fs TEXT,
                    modified_at_fs TEXT NOT NULL,
                    blake3_hash TEXT NOT NULL,
                    index_status TEXT NOT NULL DEFAULT 'pending',
                    ai_status TEXT NOT NULL DEFAULT 'pending',
                    error_message TEXT,
                    updated_at TEXT NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_files_hash ON files(blake3_hash);
                CREATE INDEX IF NOT EXISTS idx_files_folder ON files(folder_id);
                CREATE INDEX IF NOT EXISTS idx_files_ext ON files(extension);
                CREATE INDEX IF NOT EXISTS idx_files_modified ON files(modified_at_fs DESC);
                CREATE INDEX IF NOT EXISTS idx_files_status ON files(index_status);

                CREATE TABLE IF NOT EXISTS extracted_contents (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                    chunk_index INTEGER NOT NULL DEFAULT 0,
                    content_text TEXT NOT NULL,
                    page_or_section TEXT,
                    char_count INTEGER NOT NULL,
                    extracted_hash TEXT NOT NULL,
                    UNIQUE(file_id, chunk_index)
                );

                CREATE INDEX IF NOT EXISTS idx_extracted_file ON extracted_contents(file_id);

                CREATE VIRTUAL TABLE IF NOT EXISTS extracted_contents_fts USING fts5(
                    file_id UNINDEXED,
                    filename,
                    path,
                    content_text,
                    description,
                    tags_text,
                    tokenize = 'unicode61 remove_diacritics 2'
                );

                CREATE TABLE IF NOT EXISTS file_analyses (
                    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
                    analyzed_hash TEXT NOT NULL,
                    description TEXT NOT NULL,
                    category TEXT NOT NULL,
                    project_or_subject TEXT,
                    document_type TEXT,
                    model_used TEXT NOT NULL,
                    analyzed_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS tags (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL UNIQUE
                );

                CREATE TABLE IF NOT EXISTS file_tags (
                    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
                    source TEXT NOT NULL DEFAULT 'user',
                    PRIMARY KEY (file_id, tag_id)
                );

                CREATE TABLE IF NOT EXISTS file_relationships (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    source_file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                    target_file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                    relation_type TEXT NOT NULL,
                    confidence REAL NOT NULL,
                    rationale TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    UNIQUE(source_file_id, target_file_id, relation_type)
                );

                CREATE TABLE IF NOT EXISTS duplicate_groups (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    group_type TEXT NOT NULL,
                    group_key TEXT NOT NULL,
                    similarity_score REAL,
                    reviewed INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS duplicate_members (
                    group_id INTEGER NOT NULL REFERENCES duplicate_groups(id) ON DELETE CASCADE,
                    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                    role_hint TEXT,
                    PRIMARY KEY (group_id, file_id)
                );

                CREATE TABLE IF NOT EXISTS index_jobs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    job_type TEXT NOT NULL,
                    target_id INTEGER,
                    status TEXT NOT NULL DEFAULT 'pending',
                    attempts INTEGER NOT NULL DEFAULT 0,
                    next_run_at TEXT,
                    last_error TEXT,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_jobs_status ON index_jobs(status, job_type);
                CREATE INDEX IF NOT EXISTS idx_jobs_lookup ON index_jobs(job_type, target_id, status);

                CREATE TABLE IF NOT EXISTS organization_suggestions (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                    action_type TEXT NOT NULL,
                    proposed_path TEXT,
                    reason TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'pending',
                    file_hash_at_suggestion TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS operation_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    batch_id TEXT NOT NULL,
                    op_type TEXT NOT NULL,
                    file_id INTEGER,
                    source_path TEXT NOT NULL,
                    target_path TEXT,
                    pre_op_hash TEXT NOT NULL,
                    undone INTEGER NOT NULL DEFAULT 0,
                    executed_at TEXT NOT NULL,
                    run_label TEXT
                );

                CREATE TABLE IF NOT EXISTS provider_configs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL DEFAULT '',
                    preset TEXT NOT NULL,
                    base_url TEXT NOT NULL,
                    model_name TEXT NOT NULL,
                    timeout_secs INTEGER NOT NULL DEFAULT 30,
                    max_concurrency INTEGER NOT NULL DEFAULT 3,
                    enabled INTEGER NOT NULL DEFAULT 0
                );

                CREATE TABLE IF NOT EXISTS app_settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS categories (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL UNIQUE,
                    is_default INTEGER NOT NULL DEFAULT 0
                );

                CREATE TABLE IF NOT EXISTS organization_playbooks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                    name TEXT NOT NULL,
                    mode TEXT NOT NULL DEFAULT 'organize',
                    instruction TEXT NOT NULL,
                    last_run_at TEXT,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS folder_aliases (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                    alias_term TEXT NOT NULL,
                    canonical_name TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    UNIQUE(folder_id, alias_term)
                );

                CREATE TABLE IF NOT EXISTS saved_views (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL UNIQUE,
                    query TEXT NOT NULL DEFAULT '',
                    folder_id INTEGER,
                    category TEXT NOT NULL DEFAULT '',
                    extension TEXT NOT NULL DEFAULT '',
                    date_preset TEXT NOT NULL DEFAULT '',
                    min_size_bytes INTEGER,
                    is_builtin INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL
                );
                ",
            )?;

            // Non-destructive column upgrade for existing sortwise.db files
            let _ = conn.execute(
                "ALTER TABLE provider_configs ADD COLUMN name TEXT NOT NULL DEFAULT ''",
                [],
            );
            let _ = conn.execute(
                "ALTER TABLE operation_history ADD COLUMN run_label TEXT",
                [],
            );

            for cat in DEFAULT_CATEGORIES {
                conn.execute(
                    "INSERT OR IGNORE INTO categories (name, is_default) VALUES (?1, 1)",
                    params![cat],
                )?;
            }

            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT OR IGNORE INTO saved_views
                 (name, query, folder_id, category, extension, date_preset, min_size_bytes, is_builtin, created_at)
                 VALUES ('Added this week', '', NULL, '', '', 'week', NULL, 1, ?1)",
                params![now],
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO saved_views
                 (name, query, folder_id, category, extension, date_preset, min_size_bytes, is_builtin, created_at)
                 VALUES ('Large files (>100 MB)', '', NULL, '', '', '', 104857600, 1, ?1)",
                params![now],
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO saved_views
                 (name, query, folder_id, category, extension, date_preset, min_size_bytes, is_builtin, created_at)
                 VALUES ('All PDFs', '', NULL, '', 'pdf', '', NULL, 1, ?1)",
                params![now],
            )?;

            Ok(())
        })
    }

    // --- Folder operations ---

    pub fn add_folder(&self, canonical_path: &str, exclude_patterns: &[String]) -> AppResult<FolderRecord> {
        let now = Utc::now().to_rfc3339();
        let patterns_json = serde_json::to_string(exclude_patterns)?;

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO folders (path, enabled, exclude_patterns_json, created_at)
                 VALUES (?1, 1, ?2, ?3)
                 ON CONFLICT(path) DO UPDATE SET enabled = 1",
                params![canonical_path, patterns_json, now],
            )?;

            let mut stmt = conn.prepare(
                "SELECT f.id, f.path, f.enabled, f.exclude_patterns_json, f.last_scanned_at, f.created_at,
                        (SELECT COUNT(*) FROM files WHERE folder_id = f.id AND index_status != 'excluded')
                 FROM folders f WHERE f.path = ?1",
            )?;

            let folder = stmt.query_row(params![canonical_path], |row| {
                let raw_patterns: String = row.get(3)?;
                let patterns: Vec<String> = serde_json::from_str(&raw_patterns).unwrap_or_default();
                Ok(FolderRecord {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    enabled: row.get::<_, i64>(2)? != 0,
                    exclude_patterns: patterns,
                    last_scanned_at: row.get(4)?,
                    created_at: row.get(5)?,
                    file_count: row.get(6)?,
                })
            })?;

            Ok(folder)
        })
    }

    pub fn list_folders(&self) -> AppResult<Vec<FolderRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT f.id, f.path, f.enabled, f.exclude_patterns_json, f.last_scanned_at, f.created_at,
                        (SELECT COUNT(*) FROM files WHERE folder_id = f.id AND index_status != 'excluded')
                 FROM folders f
                 ORDER BY f.created_at ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                let raw_patterns: String = row.get(3)?;
                let patterns: Vec<String> = serde_json::from_str(&raw_patterns).unwrap_or_default();
                Ok(FolderRecord {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    enabled: row.get::<_, i64>(2)? != 0,
                    exclude_patterns: patterns,
                    last_scanned_at: row.get(4)?,
                    created_at: row.get(5)?,
                    file_count: row.get(6)?,
                })
            })?;

            let mut folders = Vec::new();
            for row in rows {
                folders.push(row?);
            }
            Ok(folders)
        })
    }

    pub fn get_folder(&self, folder_id: i64) -> AppResult<Option<FolderRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT f.id, f.path, f.enabled, f.exclude_patterns_json, f.last_scanned_at, f.created_at,
                        (SELECT COUNT(*) FROM files WHERE folder_id = f.id AND index_status != 'excluded')
                 FROM folders f WHERE f.id = ?1",
            )?;
            let folder = stmt
                .query_row(params![folder_id], |row| {
                    let raw_patterns: String = row.get(3)?;
                    let patterns: Vec<String> = serde_json::from_str(&raw_patterns).unwrap_or_default();
                    Ok(FolderRecord {
                        id: row.get(0)?,
                        path: row.get(1)?,
                        enabled: row.get::<_, i64>(2)? != 0,
                        exclude_patterns: patterns,
                        last_scanned_at: row.get(4)?,
                        created_at: row.get(5)?,
                        file_count: row.get(6)?,
                    })
                })
                .optional()?;
            Ok(folder)
        })
    }

    pub fn remove_folder(&self, folder_id: i64) -> AppResult<()> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM extracted_contents_fts WHERE file_id IN (SELECT id FROM files WHERE folder_id = ?1)",
                params![folder_id],
            )?;
            tx.execute(
                "DELETE FROM index_jobs WHERE (job_type = 'scan_folder' AND target_id = ?1)
                 OR (job_type IN ('extract_file', 'ai_analyze') AND target_id IN (SELECT id FROM files WHERE folder_id = ?1))",
                params![folder_id],
            )?;
            tx.execute("DELETE FROM folders WHERE id = ?1", params![folder_id])?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn update_folder_exclusions(&self, folder_id: i64, patterns: &[String]) -> AppResult<()> {
        let json = serde_json::to_string(patterns)?;
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE folders SET exclude_patterns_json = ?1 WHERE id = ?2",
                params![json, folder_id],
            )?;
            Ok(())
        })
    }

    pub fn mark_folder_scanned(&self, folder_id: i64) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE folders SET last_scanned_at = ?1 WHERE id = ?2",
                params![now, folder_id],
            )?;
            Ok(())
        })
    }

    // --- File & Extraction operations ---

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_discovered_file(
        &self,
        folder_id: i64,
        path: &str,
        filename: &str,
        extension: &str,
        size_bytes: i64,
        mime_type: Option<&str>,
        created_at_fs: Option<&str>,
        modified_at_fs: &str,
        blake3_hash: &str,
    ) -> AppResult<(i64, bool)> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let existing: Option<(i64, String, String)> = conn
                .query_row(
                    "SELECT id, blake3_hash, index_status FROM files WHERE path = ?1",
                    params![path],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;

            if let Some((file_id, existing_hash, existing_status)) = existing {
                if existing_status == "excluded" {
                    return Ok((file_id, false));
                }
                if existing_hash == blake3_hash
                    && (existing_status == "indexed" || existing_status == "metadata_only")
                {
                    // Idempotent: hash unchanged, only refresh timestamps if needed
                    conn.execute(
                        "UPDATE files SET modified_at_fs = ?1, size_bytes = ?2, updated_at = ?3 WHERE id = ?4",
                        params![modified_at_fs, size_bytes, now, file_id],
                    )?;
                    return Ok((file_id, false));
                }

                conn.execute(
                    "UPDATE files
                     SET folder_id = ?1, filename = ?2, extension = ?3, size_bytes = ?4,
                         mime_type = ?5, created_at_fs = ?6, modified_at_fs = ?7,
                         blake3_hash = ?8, index_status = 'pending', ai_status = 'pending',
                         error_message = NULL, updated_at = ?9
                     WHERE id = ?10",
                    params![
                        folder_id,
                        filename,
                        extension,
                        size_bytes,
                        mime_type,
                        created_at_fs,
                        modified_at_fs,
                        blake3_hash,
                        now,
                        file_id
                    ],
                )?;
                return Ok((file_id, true));
            }

            conn.execute(
                "INSERT INTO files (
                    folder_id, path, filename, extension, size_bytes, mime_type,
                    created_at_fs, modified_at_fs, blake3_hash, index_status, ai_status, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', 'pending', ?10)",
                params![
                    folder_id,
                    path,
                    filename,
                    extension,
                    size_bytes,
                    mime_type,
                    created_at_fs,
                    modified_at_fs,
                    blake3_hash,
                    now
                ],
            )?;
            Ok((conn.last_insert_rowid(), true))
        })
    }

    pub fn remove_missing_files_in_folder(&self, folder_id: i64, present_paths: &[String]) -> AppResult<usize> {
        self.with_conn_mut(|conn| {
            let mut stmt = conn.prepare("SELECT id, path FROM files WHERE folder_id = ?1")?;
            let existing: Vec<(i64, String)> = stmt
                .query_map(params![folder_id], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            let present: std::collections::HashSet<&str> =
                present_paths.iter().map(|s| s.as_str()).collect();

            let mut removed = 0usize;
            let tx = conn.transaction()?;
            for (file_id, path) in existing {
                if !present.contains(path.as_str()) {
                    tx.execute("DELETE FROM extracted_contents_fts WHERE file_id = ?1", params![file_id])?;
                    tx.execute("DELETE FROM files WHERE id = ?1", params![file_id])?;
                    removed += 1;
                }
            }
            tx.commit()?;
            Ok(removed)
        })
    }

    pub fn delete_file_by_path(&self, path: &str) -> AppResult<()> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            let file_id: Option<i64> = tx
                .query_row("SELECT id FROM files WHERE path = ?1", params![path], |r| r.get(0))
                .optional()?;
            if let Some(id) = file_id {
                tx.execute("DELETE FROM extracted_contents_fts WHERE file_id = ?1", params![id])?;
                tx.execute("DELETE FROM files WHERE id = ?1", params![id])?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn get_file_by_id(&self, file_id: i64) -> AppResult<Option<FileRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT f.id, f.folder_id, f.path, f.filename, f.extension, f.size_bytes,
                        f.mime_type, f.created_at_fs, f.modified_at_fs, f.blake3_hash,
                        f.index_status, f.ai_status, f.error_message, f.updated_at,
                        a.category, a.description
                 FROM files f
                 LEFT JOIN file_analyses a ON a.file_id = f.id
                 WHERE f.id = ?1",
            )?;
            let rec = stmt
                .query_row(params![file_id], Self::map_file_row)
                .optional()?;
            Ok(rec)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn store_extracted_chunks(
        &self,
        file_id: i64,
        file_hash: &str,
        filename: &str,
        path: &str,
        chunks: &[ExtractedChunk],
        index_status: &str,
        error_message: Option<&str>,
    ) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM extracted_contents WHERE file_id = ?1", params![file_id])?;
            tx.execute("DELETE FROM extracted_contents_fts WHERE file_id = ?1", params![file_id])?;

            let mut combined_text = String::new();
            for chunk in chunks {
                tx.execute(
                    "INSERT INTO extracted_contents (file_id, chunk_index, content_text, page_or_section, char_count, extracted_hash)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        file_id,
                        chunk.chunk_index,
                        chunk.content_text,
                        chunk.page_or_section,
                        chunk.char_count,
                        file_hash
                    ],
                )?;
                if !combined_text.is_empty() {
                    combined_text.push('\n');
                }
                combined_text.push_str(&chunk.content_text);
            }

            // Always index filename + path in FTS5 even for metadata_only files so filename search works
            tx.execute(
                "INSERT INTO extracted_contents_fts (file_id, filename, path, content_text, description, tags_text)
                 VALUES (?1, ?2, ?3, ?4, '', '')",
                params![file_id, filename, path, combined_text],
            )?;

            tx.execute(
                "UPDATE files SET index_status = ?1, error_message = ?2, updated_at = ?3 WHERE id = ?4",
                params![index_status, error_message, now, file_id],
            )?;

            tx.commit()?;
            Ok(())
        })
    }

    pub fn get_extracted_chunks(&self, file_id: i64, limit: i64) -> AppResult<Vec<ExtractedChunk>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT chunk_index, content_text, page_or_section, char_count
                 FROM extracted_contents
                 WHERE file_id = ?1
                 ORDER BY chunk_index ASC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![file_id, limit], |row| {
                Ok(ExtractedChunk {
                    chunk_index: row.get(0)?,
                    content_text: row.get(1)?,
                    page_or_section: row.get(2)?,
                    char_count: row.get(3)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn exclude_file(&self, file_id: i64) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM extracted_contents WHERE file_id = ?1", params![file_id])?;
            tx.execute("DELETE FROM extracted_contents_fts WHERE file_id = ?1", params![file_id])?;
            tx.execute(
                "UPDATE files SET index_status = 'excluded', ai_status = 'skipped', updated_at = ?1 WHERE id = ?2",
                params![now, file_id],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_files(&self, folder_id: Option<i64>, extension: Option<&str>, limit: i64, offset: i64) -> AppResult<Vec<FileRecord>> {
        self.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT f.id, f.folder_id, f.path, f.filename, f.extension, f.size_bytes,
                        f.mime_type, f.created_at_fs, f.modified_at_fs, f.blake3_hash,
                        f.index_status, f.ai_status, f.error_message, f.updated_at,
                        a.category, a.description
                 FROM files f
                 LEFT JOIN file_analyses a ON a.file_id = f.id
                 WHERE f.index_status != 'excluded'",
            );
            let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();

            if let Some(fid) = folder_id {
                sql.push_str(" AND f.folder_id = ?");
                bind_values.push(fid.into());
            }
            if let Some(ext) = extension {
                if !ext.is_empty() {
                    sql.push_str(" AND LOWER(f.extension) = LOWER(?)");
                    bind_values.push(ext.to_string().into());
                }
            }

            sql.push_str(" ORDER BY f.modified_at_fs DESC LIMIT ? OFFSET ?");
            bind_values.push(limit.into());
            bind_values.push(offset.into());

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(bind_values.iter()), Self::map_file_row)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn list_error_files(&self, limit: i64) -> AppResult<Vec<FileRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT f.id, f.folder_id, f.path, f.filename, f.extension, f.size_bytes,
                        f.mime_type, f.created_at_fs, f.modified_at_fs, f.blake3_hash,
                        f.index_status, f.ai_status, f.error_message, f.updated_at,
                        a.category, a.description
                 FROM files f
                 LEFT JOIN file_analyses a ON a.file_id = f.id
                 WHERE f.index_status = 'error'
                 ORDER BY f.updated_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit], Self::map_file_row)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    // --- Job queue operations ---

    pub fn enqueue_job(&self, job_type: &str, target_id: Option<i64>) -> AppResult<i64> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM index_jobs
                     WHERE job_type = ?1 AND target_id IS ?2 AND status IN ('pending', 'running', 'paused')",
                    params![job_type, target_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = existing {
                return Ok(id);
            }
            conn.execute(
                "INSERT INTO index_jobs (job_type, target_id, status, attempts, created_at, updated_at)
                 VALUES (?1, ?2, 'pending', 0, ?3, ?3)",
                params![job_type, target_id, now],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn reset_interrupted_jobs(&self) -> AppResult<usize> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let count = conn.execute(
                "UPDATE index_jobs SET status = 'pending', updated_at = ?1 WHERE status = 'running'",
                params![now],
            )?;
            Ok(count)
        })
    }

    pub fn claim_next_job(&self) -> AppResult<Option<IndexJobRecord>> {
        let now = Utc::now().to_rfc3339();
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            let job: Option<IndexJobRecord> = tx
                .query_row(
                    "SELECT id, job_type, target_id, status, attempts, next_run_at, last_error, created_at, updated_at
                     FROM index_jobs
                     WHERE status = 'pending'
                     ORDER BY CASE WHEN job_type = 'scan_folder' THEN 0 ELSE 1 END, id ASC
                     LIMIT 1",
                    [],
                    |row| {
                        Ok(IndexJobRecord {
                            id: row.get(0)?,
                            job_type: row.get(1)?,
                            target_id: row.get(2)?,
                            status: row.get(3)?,
                            attempts: row.get(4)?,
                            next_run_at: row.get(5)?,
                            last_error: row.get(6)?,
                            created_at: row.get(7)?,
                            updated_at: row.get(8)?,
                        })
                    },
                )
                .optional()?;

            if let Some(mut j) = job {
                tx.execute(
                    "UPDATE index_jobs SET status = 'running', attempts = attempts + 1, updated_at = ?1 WHERE id = ?2",
                    params![now, j.id],
                )?;
                tx.commit()?;
                j.status = "running".to_string();
                j.attempts += 1;
                return Ok(Some(j));
            }
            tx.commit()?;
            Ok(None)
        })
    }

    pub fn finish_job(&self, job_id: i64, status: &str, error: Option<&str>) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE index_jobs SET status = ?1, last_error = ?2, updated_at = ?3 WHERE id = ?4",
                params![status, error, now, job_id],
            )?;
            Ok(())
        })
    }

    pub fn cancel_pending_jobs(&self) -> AppResult<usize> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let count = conn.execute(
                "UPDATE index_jobs SET status = 'failed', last_error = 'Cancelled by user', updated_at = ?1
                 WHERE status IN ('pending', 'paused')",
                params![now],
            )?;
            Ok(count)
        })
    }

    pub fn get_indexing_status(&self, paused: bool) -> AppResult<IndexingStatusSummary> {
        self.with_conn(|conn| {
            let total_files: i64 = conn.query_row(
                "SELECT COUNT(*) FROM files WHERE index_status != 'excluded'",
                [],
                |r| r.get(0),
            )?;
            let indexed_files: i64 = conn.query_row(
                "SELECT COUNT(*) FROM files WHERE index_status = 'indexed'",
                [],
                |r| r.get(0),
            )?;
            let metadata_only_files: i64 = conn.query_row(
                "SELECT COUNT(*) FROM files WHERE index_status = 'metadata_only'",
                [],
                |r| r.get(0),
            )?;
            let error_files: i64 = conn.query_row(
                "SELECT COUNT(*) FROM files WHERE index_status = 'error'",
                [],
                |r| r.get(0),
            )?;
            let pending_jobs: i64 = conn.query_row(
                "SELECT COUNT(*) FROM index_jobs WHERE status = 'pending'",
                [],
                |r| r.get(0),
            )?;
            let running_jobs: i64 = conn.query_row(
                "SELECT COUNT(*) FROM index_jobs WHERE status = 'running'",
                [],
                |r| r.get(0),
            )?;
            let failed_jobs: i64 = conn.query_row(
                "SELECT COUNT(*) FROM index_jobs WHERE status = 'failed'",
                [],
                |r| r.get(0),
            )?;

            let state = if paused {
                "paused"
            } else if running_jobs > 0 || pending_jobs > 0 {
                "indexing"
            } else {
                "idle"
            };

            Ok(IndexingStatusSummary {
                state: state.to_string(),
                total_files,
                indexed_files,
                metadata_only_files,
                error_files,
                pending_jobs,
                running_jobs,
                failed_jobs,
            })
        })
    }

    // --- AI Provider, Categories, Analyses & Tags ---

    pub fn is_ai_enabled(&self) -> AppResult<bool> {
        self.with_conn(|conn| {
            let val: Option<String> = conn
                .query_row(
                    "SELECT value FROM app_settings WHERE key = 'ai_enabled'",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(v) = val {
                return Ok(v == "true" || v == "1");
            }
            // Fallback for databases created before app_settings: enabled if any provider is active
            let active_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM provider_configs WHERE enabled = 1",
                [],
                |r| r.get(0),
            )?;
            Ok(active_count > 0)
        })
    }

    pub fn set_ai_enabled(&self, enabled: bool) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES ('ai_enabled', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![if enabled { "true" } else { "false" }],
            )?;
            Ok(())
        })
    }

    pub fn list_providers(&self) -> AppResult<Vec<ProviderConfigRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, preset, base_url, model_name, timeout_secs, max_concurrency, enabled
                 FROM provider_configs
                 ORDER BY enabled DESC, id ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                let preset: String = r.get(2)?;
                let raw_name: String = r.get(1)?;
                let name = if raw_name.trim().is_empty() {
                    preset.clone()
                } else {
                    raw_name
                };
                Ok(ProviderConfigRecord {
                    id: r.get(0)?,
                    name,
                    preset,
                    base_url: r.get(3)?,
                    model_name: r.get(4)?,
                    timeout_secs: r.get(5)?,
                    max_concurrency: r.get(6)?,
                    enabled: r.get::<_, i64>(7)? != 0,
                    has_api_key: false,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn create_provider(&self, cfg: &ProviderConfigRecord, set_active: bool) -> AppResult<ProviderConfigRecord> {
        let display_name = if cfg.name.trim().is_empty() {
            cfg.preset.clone()
        } else {
            cfg.name.trim().to_string()
        };
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            let existing_count: i64 = tx.query_row("SELECT COUNT(*) FROM provider_configs", [], |r| r.get(0))?;
            let make_active = set_active || existing_count == 0;
            if make_active {
                tx.execute("UPDATE provider_configs SET enabled = 0", [])?;
            }
            tx.execute(
                "INSERT INTO provider_configs (name, preset, base_url, model_name, timeout_secs, max_concurrency, enabled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    display_name,
                    cfg.preset,
                    cfg.base_url.trim(),
                    cfg.model_name.trim(),
                    cfg.timeout_secs.clamp(5, 180),
                    cfg.max_concurrency.clamp(1, 16),
                    if make_active { 1 } else { 0 }
                ],
            )?;
            let id = tx.last_insert_rowid();
            if make_active {
                tx.execute(
                    "INSERT INTO app_settings (key, value) VALUES ('ai_enabled', 'true')
                     ON CONFLICT(key) DO NOTHING",
                    [],
                )?;
            }
            tx.commit()?;
            Ok(ProviderConfigRecord {
                id,
                name: display_name,
                preset: cfg.preset.clone(),
                base_url: cfg.base_url.trim().to_string(),
                model_name: cfg.model_name.trim().to_string(),
                timeout_secs: cfg.timeout_secs.clamp(5, 180),
                max_concurrency: cfg.max_concurrency.clamp(1, 16),
                enabled: make_active,
                has_api_key: cfg.has_api_key,
            })
        })
    }

    pub fn update_provider(&self, cfg: &ProviderConfigRecord) -> AppResult<ProviderConfigRecord> {
        let display_name = if cfg.name.trim().is_empty() {
            cfg.preset.clone()
        } else {
            cfg.name.trim().to_string()
        };
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            if cfg.enabled {
                tx.execute("UPDATE provider_configs SET enabled = 0 WHERE id != ?1", params![cfg.id])?;
            }
            tx.execute(
                "UPDATE provider_configs
                 SET name = ?1, preset = ?2, base_url = ?3, model_name = ?4,
                     timeout_secs = ?5, max_concurrency = ?6, enabled = ?7
                 WHERE id = ?8",
                params![
                    display_name,
                    cfg.preset,
                    cfg.base_url.trim(),
                    cfg.model_name.trim(),
                    cfg.timeout_secs.clamp(5, 180),
                    cfg.max_concurrency.clamp(1, 16),
                    if cfg.enabled { 1 } else { 0 },
                    cfg.id
                ],
            )?;
            tx.commit()?;
            Ok(ProviderConfigRecord {
                name: display_name,
                ..cfg.clone()
            })
        })
    }

    pub fn set_active_provider(&self, provider_id: i64) -> AppResult<()> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute("UPDATE provider_configs SET enabled = 0", [])?;
            tx.execute(
                "UPDATE provider_configs SET enabled = 1 WHERE id = ?1",
                params![provider_id],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn delete_provider(&self, provider_id: i64) -> AppResult<()> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            let was_active: bool = tx
                .query_row(
                    "SELECT enabled FROM provider_configs WHERE id = ?1",
                    params![provider_id],
                    |r| Ok(r.get::<_, i64>(0)? != 0),
                )
                .optional()?
                .unwrap_or(false);
            tx.execute("DELETE FROM provider_configs WHERE id = ?1", params![provider_id])?;
            if was_active {
                // Promote the next remaining provider if any exist
                tx.execute(
                    "UPDATE provider_configs SET enabled = 1
                     WHERE id = (SELECT id FROM provider_configs ORDER BY id ASC LIMIT 1)",
                    [],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn get_provider_config(&self, has_api_key: bool) -> AppResult<ProviderConfigRecord> {
        let ai_enabled = self.is_ai_enabled()?;
        self.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, name, preset, base_url, model_name, timeout_secs, max_concurrency, enabled
                     FROM provider_configs ORDER BY enabled DESC, id DESC LIMIT 1",
                    [],
                    |r| {
                        let preset: String = r.get(2)?;
                        let raw_name: String = r.get(1)?;
                        let is_active = r.get::<_, i64>(7)? != 0;
                        Ok(ProviderConfigRecord {
                            id: r.get(0)?,
                            name: if raw_name.trim().is_empty() { preset.clone() } else { raw_name },
                            preset,
                            base_url: r.get(3)?,
                            model_name: r.get(4)?,
                            timeout_secs: r.get(5)?,
                            max_concurrency: r.get(6)?,
                            enabled: ai_enabled && is_active,
                            has_api_key,
                        })
                    },
                )
                .optional()?;

            Ok(row.unwrap_or_else(|| ProviderConfigRecord {
                has_api_key,
                ..ProviderConfigRecord::default()
            }))
        })
    }

    pub fn save_provider_config(&self, cfg: &ProviderConfigRecord) -> AppResult<()> {
        self.set_ai_enabled(cfg.enabled)?;
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM provider_configs", [])?;
            let display_name = if cfg.name.trim().is_empty() {
                cfg.preset.clone()
            } else {
                cfg.name.trim().to_string()
            };
            tx.execute(
                "INSERT INTO provider_configs (name, preset, base_url, model_name, timeout_secs, max_concurrency, enabled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    display_name,
                    cfg.preset,
                    cfg.base_url,
                    cfg.model_name,
                    cfg.timeout_secs.clamp(5, 180),
                    cfg.max_concurrency.clamp(1, 16),
                    if cfg.enabled { 1 } else { 0 }
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_categories(&self) -> AppResult<Vec<CategoryRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, is_default FROM categories ORDER BY is_default DESC, name ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(CategoryRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    is_default: r.get::<_, i64>(2)? != 0,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn add_category(&self, name: &str) -> AppResult<CategoryRecord> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidPath("Category name cannot be empty".to_string()));
        }
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO categories (name, is_default) VALUES (?1, 0)",
                params![trimmed],
            )?;
            let rec = conn.query_row(
                "SELECT id, name, is_default FROM categories WHERE name = ?1",
                params![trimmed],
                |r| {
                    Ok(CategoryRecord {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        is_default: r.get::<_, i64>(2)? != 0,
                    })
                },
            )?;
            Ok(rec)
        })
    }

    pub fn delete_category(&self, category_id: i64) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM categories WHERE id = ?1 AND is_default = 0",
                params![category_id],
            )?;
            Ok(())
        })
    }

    pub fn get_file_analysis(&self, file_id: i64) -> AppResult<Option<FileAnalysisRecord>> {
        self.with_conn(|conn| {
            let rec = conn
                .query_row(
                    "SELECT analyzed_hash, description, category, project_or_subject, document_type, model_used, analyzed_at
                     FROM file_analyses WHERE file_id = ?1",
                    params![file_id],
                    |r| {
                        Ok(FileAnalysisRecord {
                            analyzed_hash: r.get(0)?,
                            description: r.get(1)?,
                            category: r.get(2)?,
                            project_or_subject: r.get(3)?,
                            document_type: r.get(4)?,
                            model_used: r.get(5)?,
                            analyzed_at: r.get(6)?,
                        })
                    },
                )
                .optional()?;
            Ok(rec)
        })
    }

    pub fn save_file_analysis_and_tags(
        &self,
        file_id: i64,
        analyzed_hash: &str,
        model_used: &str,
        analysis: &FileAnalysisResult,
    ) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO file_analyses (file_id, analyzed_hash, description, category, project_or_subject, document_type, model_used, analyzed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(file_id) DO UPDATE SET
                    analyzed_hash = excluded.analyzed_hash,
                    description = excluded.description,
                    category = excluded.category,
                    project_or_subject = excluded.project_or_subject,
                    document_type = excluded.document_type,
                    model_used = excluded.model_used,
                    analyzed_at = excluded.analyzed_at",
                params![
                    file_id,
                    analyzed_hash,
                    analysis.description,
                    analysis.category,
                    analysis.project_or_subject,
                    analysis.document_type,
                    model_used,
                    now
                ],
            )?;

            // Replace AI-generated tags while preserving user-assigned tags
            tx.execute(
                "DELETE FROM file_tags WHERE file_id = ?1 AND source = 'ai'",
                params![file_id],
            )?;

            for tag in &analysis.tags {
                let norm = tag.trim().to_lowercase();
                if norm.is_empty() {
                    continue;
                }
                tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", params![norm])?;
                let tag_id: i64 = tx.query_row(
                    "SELECT id FROM tags WHERE name = ?1",
                    params![norm],
                    |r| r.get(0),
                )?;
                tx.execute(
                    "INSERT OR IGNORE INTO file_tags (file_id, tag_id, source) VALUES (?1, ?2, 'ai')",
                    params![file_id, tag_id],
                )?;
            }

            tx.execute(
                "UPDATE files SET ai_status = 'enriched', updated_at = ?1 WHERE id = ?2",
                params![now, file_id],
            )?;

            Self::refresh_fts_row_tx(&tx, file_id)?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn mark_file_ai_status(&self, file_id: i64, status: &str) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE files SET ai_status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status, now, file_id],
            )?;
            Ok(())
        })
    }

    pub fn get_file_tags(&self, file_id: i64) -> AppResult<Vec<TagRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT t.name, ft.source
                 FROM file_tags ft
                 JOIN tags t ON t.id = ft.tag_id
                 WHERE ft.file_id = ?1
                 ORDER BY ft.source DESC, t.name ASC",
            )?;
            let rows = stmt.query_map(params![file_id], |r| {
                Ok(TagRecord {
                    name: r.get(0)?,
                    source: r.get(1)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn add_file_tag(&self, file_id: i64, tag_name: &str, source: &str) -> AppResult<Vec<TagRecord>> {
        let norm = tag_name.trim().to_lowercase();
        if norm.is_empty() {
            return self.get_file_tags(file_id);
        }
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", params![norm])?;
            let tag_id: i64 = tx.query_row(
                "SELECT id FROM tags WHERE name = ?1",
                params![norm],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO file_tags (file_id, tag_id, source) VALUES (?1, ?2, ?3)
                 ON CONFLICT(file_id, tag_id) DO UPDATE SET source = excluded.source",
                params![file_id, tag_id, source],
            )?;
            Self::refresh_fts_row_tx(&tx, file_id)?;
            tx.commit()?;
            Ok(())
        })?;
        self.get_file_tags(file_id)
    }

    pub fn remove_file_tag(&self, file_id: i64, tag_name: &str) -> AppResult<Vec<TagRecord>> {
        let norm = tag_name.trim().to_lowercase();
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM file_tags
                 WHERE file_id = ?1 AND tag_id IN (SELECT id FROM tags WHERE name = ?2)",
                params![file_id, norm],
            )?;
            Self::refresh_fts_row_tx(&tx, file_id)?;
            tx.commit()?;
            Ok(())
        })?;
        self.get_file_tags(file_id)
    }

    /// Rebuilds a single file's FTS5 row with its latest extracted text, AI description, and tags.
    fn refresh_fts_row_tx(tx: &rusqlite::Transaction<'_>, file_id: i64) -> AppResult<()> {
        let file_info: Option<(String, String)> = tx
            .query_row(
                "SELECT filename, path FROM files WHERE id = ?1",
                params![file_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((filename, path)) = file_info else {
            return Ok(());
        };

        let mut chunk_stmt = tx.prepare(
            "SELECT content_text FROM extracted_contents WHERE file_id = ?1 ORDER BY chunk_index ASC",
        )?;
        let chunks: Vec<String> = chunk_stmt
            .query_map(params![file_id], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(chunk_stmt);
        let combined_text = chunks.join("\n");

        let description: String = tx
            .query_row(
                "SELECT description FROM file_analyses WHERE file_id = ?1",
                params![file_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();

        let mut tag_stmt = tx.prepare(
            "SELECT t.name FROM file_tags ft JOIN tags t ON t.id = ft.tag_id WHERE ft.file_id = ?1",
        )?;
        let tags: Vec<String> = tag_stmt
            .query_map(params![file_id], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(tag_stmt);
        let tags_text = tags.join(" ");

        tx.execute(
            "DELETE FROM extracted_contents_fts WHERE file_id = ?1",
            params![file_id],
        )?;
        tx.execute(
            "INSERT INTO extracted_contents_fts (file_id, filename, path, content_text, description, tags_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![file_id, filename, path, combined_text, description, tags_text],
        )?;
        Ok(())
    }

    /// Enqueues `ai_analyze` jobs only for indexed files whose content hash has not been analyzed yet.
    pub fn enqueue_pending_ai_jobs(&self) -> AppResult<usize> {
        let file_ids: Vec<i64> = self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT f.id
                 FROM files f
                 LEFT JOIN file_analyses a ON a.file_id = f.id
                 WHERE f.index_status = 'indexed'
                   AND (a.analyzed_hash IS NULL OR a.analyzed_hash != f.blake3_hash)",
            )?;
            let ids = stmt
                .query_map([], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ids)
        })?;

        let mut enqueued = 0usize;
        for fid in file_ids {
            self.enqueue_job("ai_analyze", Some(fid))?;
            enqueued += 1;
        }
        Ok(enqueued)
    }

    // --- Duplicates, Relationships & Operation History ---

    pub fn list_duplicate_groups(
        &self,
        group_type: Option<&str>,
        include_reviewed: bool,
    ) -> AppResult<Vec<DuplicateGroupDto>> {
        self.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT id, group_type, group_key, similarity_score, reviewed, created_at
                 FROM duplicate_groups WHERE 1=1",
            );
            let mut bind: Vec<rusqlite::types::Value> = Vec::new();
            if let Some(gt) = group_type {
                if !gt.is_empty() {
                    sql.push_str(" AND group_type = ?");
                    bind.push(gt.to_string().into());
                }
            }
            if !include_reviewed {
                sql.push_str(" AND reviewed = 0");
            }
            sql.push_str(" ORDER BY similarity_score DESC, id ASC");

            let mut stmt = conn.prepare(&sql)?;
            let raw_groups: Vec<(i64, String, String, Option<f64>, bool, String)> = stmt
                .query_map(rusqlite::params_from_iter(bind.iter()), |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get::<_, i64>(4)? != 0,
                        r.get(5)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            let mut groups = Vec::new();
            let mut m_stmt = conn.prepare(
                "SELECT f.id, f.folder_id, f.path, f.filename, f.extension, f.size_bytes,
                        f.mime_type, f.created_at_fs, f.modified_at_fs, f.blake3_hash,
                        f.index_status, f.ai_status, f.error_message, f.updated_at,
                        a.category, a.description,
                        dm.role_hint,
                        COALESCE((SELECT SUM(char_count) FROM extracted_contents WHERE file_id = f.id), 0)
                 FROM duplicate_members dm
                 JOIN files f ON f.id = dm.file_id
                 LEFT JOIN file_analyses a ON a.file_id = f.id
                 WHERE dm.group_id = ?1 AND f.index_status != 'excluded'
                 ORDER BY f.modified_at_fs DESC",
            )?;

            for (id, gtype, gkey, sim, reviewed, created_at) in raw_groups {
                let members: Vec<DuplicateMemberDto> = m_stmt
                    .query_map(params![id], |r| {
                        let file = Self::map_file_row(r)?;
                        let role_hint: Option<String> = r.get(16)?;
                        let char_count: i64 = r.get(17)?;
                        Ok(DuplicateMemberDto {
                            file,
                            role_hint,
                            char_count,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;

                if members.len() >= 2 {
                    groups.push(DuplicateGroupDto {
                        id,
                        group_type: gtype,
                        group_key: gkey,
                        similarity_score: sim,
                        reviewed,
                        created_at,
                        members,
                    });
                }
            }

            Ok(groups)
        })
    }

    pub fn mark_duplicate_group_reviewed(&self, group_id: i64) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE duplicate_groups SET reviewed = 1 WHERE id = ?1",
                params![group_id],
            )?;
            Ok(())
        })
    }

    pub fn count_unreviewed_duplicate_groups(&self) -> AppResult<i64> {
        self.with_conn(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM duplicate_groups g
                 WHERE g.reviewed = 0
                   AND (SELECT COUNT(*) FROM duplicate_members dm WHERE dm.group_id = g.id) >= 2",
                [],
                |r| r.get(0),
            )?;
            Ok(count)
        })
    }

    pub fn get_file_relationships(&self, file_id: i64) -> AppResult<Vec<FileRelationshipRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT r.target_file_id, f.filename, f.path, r.relation_type, r.confidence, r.rationale
                 FROM file_relationships r
                 JOIN files f ON f.id = r.target_file_id
                 WHERE r.source_file_id = ?1 AND f.index_status != 'excluded'
                 ORDER BY r.confidence DESC
                 LIMIT 20",
            )?;
            let rows = stmt.query_map(params![file_id], |r| {
                Ok(FileRelationshipRecord {
                    target_file_id: r.get(0)?,
                    target_filename: r.get(1)?,
                    target_path: r.get(2)?,
                    relation_type: r.get(3)?,
                    confidence: r.get(4)?,
                    rationale: r.get(5)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn log_operation_history(
        &self,
        batch_id: &str,
        op_type: &str,
        file_id: Option<i64>,
        source_path: &str,
        target_path: Option<&str>,
        pre_op_hash: &str,
    ) -> AppResult<i64> {
        self.log_operation_history_with_label(
            batch_id,
            op_type,
            file_id,
            source_path,
            target_path,
            pre_op_hash,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log_operation_history_with_label(
        &self,
        batch_id: &str,
        op_type: &str,
        file_id: Option<i64>,
        source_path: &str,
        target_path: Option<&str>,
        pre_op_hash: &str,
        run_label: Option<&str>,
    ) -> AppResult<i64> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO operation_history (batch_id, op_type, file_id, source_path, target_path, pre_op_hash, undone, executed_at, run_label)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8)",
                params![batch_id, op_type, file_id, source_path, target_path, pre_op_hash, now, run_label],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn update_file_path(&self, file_id: i64, new_path: &str, new_filename: &str) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE files SET path = ?1, filename = ?2, updated_at = ?3 WHERE id = ?4",
                params![new_path, new_filename, now, file_id],
            )?;
            Self::refresh_fts_row_tx(&tx, file_id)?;
            tx.commit()?;
            Ok(())
        })
    }

    // --- Organization Suggestions & Operation Batches ---

    pub fn list_organization_suggestions(
        &self,
        status_filter: Option<&str>,
    ) -> AppResult<Vec<OrganizationSuggestionDto>> {
        self.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT s.id, s.file_id, f.filename, f.path, s.action_type, s.proposed_path,
                        s.reason, s.status, a.category, s.created_at
                 FROM organization_suggestions s
                 JOIN files f ON f.id = s.file_id
                 LEFT JOIN file_analyses a ON a.file_id = f.id
                 WHERE f.index_status != 'excluded'",
            );
            let mut bind: Vec<rusqlite::types::Value> = Vec::new();
            if let Some(st) = status_filter {
                if !st.is_empty() {
                    sql.push_str(" AND s.status = ?");
                    bind.push(st.to_string().into());
                }
            }
            sql.push_str(" ORDER BY s.created_at DESC, s.id DESC");

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(bind.iter()), |r| {
                Ok(OrganizationSuggestionDto {
                    id: r.get(0)?,
                    file_id: r.get(1)?,
                    filename: r.get(2)?,
                    current_path: r.get(3)?,
                    action_type: r.get(4)?,
                    proposed_path: r.get(5)?,
                    reason: r.get(6)?,
                    status: r.get(7)?,
                    category: r.get(8)?,
                    created_at: r.get(9)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn update_suggestion_status(&self, suggestion_id: i64, status: &str) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE organization_suggestions SET status = ?1 WHERE id = ?2",
                params![status, suggestion_id],
            )?;
            Ok(())
        })
    }

    pub fn update_suggestion_path(&self, suggestion_id: i64, proposed_path: &str) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE organization_suggestions SET proposed_path = ?1 WHERE id = ?2",
                params![proposed_path, suggestion_id],
            )?;
            Ok(())
        })
    }

    pub fn count_pending_suggestions(&self) -> AppResult<i64> {
        self.with_conn(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM organization_suggestions s
                 JOIN files f ON f.id = s.file_id
                 WHERE s.status IN ('pending', 'approved') AND f.index_status != 'excluded'",
                [],
                |r| r.get(0),
            )?;
            Ok(count)
        })
    }

    // --- App Key-Value Settings ---

    pub fn get_app_setting(&self, key: &str) -> AppResult<Option<String>> {
        self.with_conn(|conn| {
            let val: Option<String> = conn
                .query_row(
                    "SELECT value FROM app_settings WHERE key = ?1",
                    params![key],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(val)
        })
    }

    pub fn set_app_setting(&self, key: &str, value: Option<&str>) -> AppResult<()> {
        self.with_conn(|conn| {
            match value {
                Some(v) if !v.is_empty() => {
                    conn.execute(
                        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                        params![key, v],
                    )?;
                }
                _ => {
                    conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])?;
                }
            }
            Ok(())
        })
    }

    // --- Playbooks & Folder Aliases (#1) ---

    pub fn list_playbooks(&self, folder_id: Option<i64>) -> AppResult<Vec<PlaybookRecord>> {
        self.with_conn(|conn| {
            let mut out = Vec::new();
            if let Some(fid) = folder_id {
                let mut stmt = conn.prepare(
                    "SELECT id, folder_id, name, mode, instruction, last_run_at, created_at
                     FROM organization_playbooks
                     WHERE folder_id = ?1
                     ORDER BY id DESC",
                )?;
                let rows = stmt.query_map(params![fid], Self::map_playbook_row)?;
                for r in rows {
                    out.push(r?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, folder_id, name, mode, instruction, last_run_at, created_at
                     FROM organization_playbooks
                     ORDER BY id DESC",
                )?;
                let rows = stmt.query_map([], Self::map_playbook_row)?;
                for r in rows {
                    out.push(r?);
                }
            }
            Ok(out)
        })
    }

    pub fn get_playbook(&self, id: i64) -> AppResult<Option<PlaybookRecord>> {
        self.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, folder_id, name, mode, instruction, last_run_at, created_at
                     FROM organization_playbooks WHERE id = ?1",
                    params![id],
                    Self::map_playbook_row,
                )
                .optional()?;
            Ok(row)
        })
    }

    pub fn create_playbook(
        &self,
        folder_id: i64,
        name: &str,
        mode: &str,
        instruction: &str,
    ) -> AppResult<PlaybookRecord> {
        let now = Utc::now().to_rfc3339();
        let clean_name = name.trim();
        let clean_instr = instruction.trim();
        let clean_mode = if mode == "rename" { "rename" } else { "organize" };
        if clean_name.is_empty() || clean_instr.is_empty() {
            return Err(AppError::InvalidPath(
                "Playbook name and instruction are required.".to_string(),
            ));
        }
        let id = self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO organization_playbooks (folder_id, name, mode, instruction, last_run_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
                params![folder_id, clean_name, clean_mode, clean_instr, now],
            )?;
            Ok(conn.last_insert_rowid())
        })?;
        self.get_playbook(id)?
            .ok_or_else(|| AppError::Internal("Playbook missing after insert".to_string()))
    }

    pub fn touch_playbook_last_run(&self, id: i64) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE organization_playbooks SET last_run_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            Ok(())
        })
    }

    pub fn delete_playbook(&self, id: i64) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM organization_playbooks WHERE id = ?1", params![id])?;
            Ok(())
        })
    }

    fn map_playbook_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PlaybookRecord> {
        Ok(PlaybookRecord {
            id: r.get(0)?,
            folder_id: r.get(1)?,
            name: r.get(2)?,
            mode: r.get(3)?,
            instruction: r.get(4)?,
            last_run_at: r.get(5)?,
            created_at: r.get(6)?,
        })
    }

    pub fn list_folder_aliases(&self, folder_id: i64) -> AppResult<Vec<FolderAliasRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, folder_id, alias_term, canonical_name, created_at
                 FROM folder_aliases
                 WHERE folder_id = ?1
                 ORDER BY alias_term ASC",
            )?;
            let rows = stmt.query_map(params![folder_id], |r| {
                Ok(FolderAliasRecord {
                    id: r.get(0)?,
                    folder_id: r.get(1)?,
                    alias_term: r.get(2)?,
                    canonical_name: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn upsert_folder_alias(
        &self,
        folder_id: i64,
        alias_term: &str,
        canonical_name: &str,
    ) -> AppResult<Vec<FolderAliasRecord>> {
        let a = alias_term.trim();
        let c = canonical_name.trim();
        if a.is_empty() || c.is_empty() {
            return Err(AppError::InvalidPath(
                "Both alias and canonical folder name are required.".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO folder_aliases (folder_id, alias_term, canonical_name, created_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(folder_id, alias_term) DO UPDATE SET canonical_name = excluded.canonical_name",
                params![folder_id, a, c, now],
            )?;
            Ok(())
        })?;
        self.list_folder_aliases(folder_id)
    }

    pub fn delete_folder_alias(&self, alias_id: i64) -> AppResult<()> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM folder_aliases WHERE id = ?1", params![alias_id])?;
            Ok(())
        })
    }

    pub fn list_files_since(
        &self,
        folder_id: i64,
        since_iso: &str,
        limit: i64,
    ) -> AppResult<Vec<FileRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT f.id, f.folder_id, f.path, f.filename, f.extension, f.size_bytes,
                        f.mime_type, f.created_at_fs, f.modified_at_fs, f.blake3_hash,
                        f.index_status, f.analysis_status, f.error_message,
                        a.category, a.description
                 FROM files f
                 LEFT JOIN file_analyses a ON a.file_id = f.id
                 WHERE f.folder_id = ?1
                   AND f.index_status != 'excluded'
                   AND (f.updated_at > ?2 OR f.modified_at_fs > ?2)
                 ORDER BY f.modified_at_fs DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![folder_id, since_iso, limit], Self::map_file_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn get_first_chunk_text(&self, file_id: i64) -> AppResult<Option<String>> {
        self.with_conn(|conn| {
            let text: Option<String> = conn
                .query_row(
                    "SELECT content_text FROM extracted_contents
                     WHERE file_id = ?1
                     ORDER BY chunk_index ASC
                     LIMIT 1",
                    params![file_id],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(text)
        })
    }

    // --- Saved Views (#7) ---

    pub fn list_saved_views(&self) -> AppResult<Vec<SavedViewRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, query, folder_id, category, extension, date_preset,
                        min_size_bytes, is_builtin, created_at
                 FROM saved_views
                 ORDER BY is_builtin DESC, name ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(SavedViewRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    query: r.get(2)?,
                    folder_id: r.get(3)?,
                    category: r.get(4)?,
                    extension: r.get(5)?,
                    date_preset: r.get(6)?,
                    min_size_bytes: r.get(7)?,
                    is_builtin: r.get::<_, i64>(8)? != 0,
                    created_at: r.get(9)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_saved_view(
        &self,
        name: &str,
        query: &str,
        folder_id: Option<i64>,
        category: &str,
        extension: &str,
        date_preset: &str,
        min_size_bytes: Option<i64>,
    ) -> AppResult<Vec<SavedViewRecord>> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err(AppError::InvalidPath("View name cannot be empty.".to_string()));
        }
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO saved_views
                 (name, query, folder_id, category, extension, date_preset, min_size_bytes, is_builtin, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)
                 ON CONFLICT(name) DO UPDATE SET
                   query = excluded.query,
                   folder_id = excluded.folder_id,
                   category = excluded.category,
                   extension = excluded.extension,
                   date_preset = excluded.date_preset,
                   min_size_bytes = excluded.min_size_bytes",
                params![clean, query, folder_id, category, extension, date_preset, min_size_bytes, now],
            )?;
            Ok(())
        })?;
        self.list_saved_views()
    }

    pub fn delete_saved_view(&self, view_id: i64) -> AppResult<Vec<SavedViewRecord>> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM saved_views WHERE id = ?1 AND is_builtin = 0",
                params![view_id],
            )?;
            Ok(())
        })?;
        self.list_saved_views()
    }

    pub fn list_operation_batches(&self, limit: i64) -> AppResult<Vec<OperationBatchDto>> {
        self.with_conn(|conn| {
            let mut b_stmt = conn.prepare(
                "SELECT batch_id, MAX(executed_at) AS last_at, MAX(run_label) AS label
                 FROM operation_history
                 GROUP BY batch_id
                 ORDER BY last_at DESC
                 LIMIT ?1",
            )?;
            let batch_rows: Vec<(String, String, Option<String>)> = b_stmt
                .query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(b_stmt);

            let mut op_stmt = conn.prepare(
                "SELECT id, batch_id, op_type, file_id, source_path, target_path, undone, executed_at
                 FROM operation_history
                 WHERE batch_id = ?1
                 ORDER BY id ASC",
            )?;

            let mut batches = Vec::new();
            for (batch_id, executed_at, run_label) in batch_rows {
                let ops: Vec<OperationHistoryItemDto> = op_stmt
                    .query_map(params![batch_id], |r| {
                        Ok(OperationHistoryItemDto {
                            id: r.get(0)?,
                            batch_id: r.get(1)?,
                            op_type: r.get(2)?,
                            file_id: r.get(3)?,
                            source_path: r.get(4)?,
                            target_path: r.get(5)?,
                            undone: r.get::<_, i64>(6)? != 0,
                            executed_at: r.get(7)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;

                let all_undone = !ops.is_empty() && ops.iter().all(|o| o.undone);
                let has_undoable = ops.iter().any(|o| !o.undone && o.op_type != "trash");
                batches.push(OperationBatchDto {
                    batch_id,
                    executed_at,
                    run_label,
                    undone: all_undone,
                    can_undo: has_undoable,
                    operations: ops,
                });
            }

            Ok(batches)
        })
    }

    pub fn map_file_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<FileRecord> {
        Ok(FileRecord {
            id: row.get(0)?,
            folder_id: row.get(1)?,
            path: row.get(2)?,
            filename: row.get(3)?,
            extension: row.get(4)?,
            size_bytes: row.get(5)?,
            mime_type: row.get(6)?,
            created_at_fs: row.get(7)?,
            modified_at_fs: row.get(8)?,
            blake3_hash: row.get(9)?,
            index_status: row.get(10)?,
            ai_status: row.get(11)?,
            error_message: row.get(12)?,
            updated_at: row.get(13)?,
            category: row.get(14)?,
            description: row.get(15)?,
        })
    }
}
