# Sortwise Data Model (SQLite + FTS5)

Authoritative schema specification for the local SQLite database (`sortwise.db`). Runs in **WAL mode** with `foreign_keys = ON`. Large extracted text is isolated from hot file metadata so browsing and filtering stay fast at 50k+ files.

## 1. Core Tables

### `folders`
User-selected root directories and watch configuration.
- `id` INTEGER PK
- `path` TEXT UNIQUE NOT NULL (canonicalized absolute path)
- `enabled` INTEGER NOT NULL DEFAULT 1
- `exclude_patterns_json` TEXT NOT NULL DEFAULT `'[]'` (glob patterns, e.g., `node_modules`, `.git`)
- `last_scanned_at` TEXT (ISO-8601 UTC)
- `created_at` TEXT NOT NULL

### `files`
Hot metadata for every discovered file inside indexed folders.
- `id` INTEGER PK
- `folder_id` INTEGER NOT NULL REFERENCES `folders(id)` ON DELETE CASCADE
- `path` TEXT UNIQUE NOT NULL
- `filename` TEXT NOT NULL
- `extension` TEXT NOT NULL DEFAULT `''`
- `size_bytes` INTEGER NOT NULL
- `mime_type` TEXT
- `created_at_fs` TEXT
- `modified_at_fs` TEXT NOT NULL
- `blake3_hash` TEXT NOT NULL
- `index_status` TEXT NOT NULL (`pending` | `indexed` | `metadata_only` | `error` | `excluded`)
- `ai_status` TEXT NOT NULL (`pending` | `enriched` | `skipped` | `error`)
- `error_message` TEXT
- `updated_at` TEXT NOT NULL
- **Indexes:** `idx_files_hash (blake3_hash)`, `idx_files_folder (folder_id)`, `idx_files_ext (extension)`, `idx_files_modified (modified_at_fs DESC)`

### `extracted_contents`
Cold text payload separated from `files`.
- `id` INTEGER PK
- `file_id` INTEGER NOT NULL REFERENCES `files(id)` ON DELETE CASCADE
- `chunk_index` INTEGER NOT NULL DEFAULT 0
- `content_text` TEXT NOT NULL
- `page_or_section` TEXT (e.g., `"page 4"`, `"Sheet1"`)
- `char_count` INTEGER NOT NULL
- `extracted_hash` TEXT NOT NULL (matches `files.blake3_hash` at extraction time)
- **Unique:** `(file_id, chunk_index)`

### `extracted_contents_fts` (Virtual FTS5 Table)
Full-text index synchronized with `files` + `extracted_contents` + `file_analyses`.
- Columns: `file_id UNINDEXED`, `filename`, `path`, `content_text`, `description`, `tags_text`
- Tokenizer: `unicode61 remove_diacritics 2`

### `file_analyses`
AI enrichment tied to a specific content hash (idempotency anchor).
- `file_id` INTEGER PK REFERENCES `files(id)` ON DELETE CASCADE
- `analyzed_hash` TEXT NOT NULL
- `description` TEXT NOT NULL
- `category` TEXT NOT NULL (default set + `Unknown` + user-defined)
- `project_or_subject` TEXT
- `document_type` TEXT
- `model_used` TEXT NOT NULL
- `analyzed_at` TEXT NOT NULL

### `tags` & `file_tags`
- `tags`: `id` INTEGER PK, `name` TEXT UNIQUE NOT NULL (normalized lowercase)
- `file_tags`: `file_id` INTEGER REFERENCES `files(id)` ON DELETE CASCADE, `tag_id` INTEGER REFERENCES `tags(id)` ON DELETE CASCADE, `source` TEXT NOT NULL (`ai` | `user`), PK `(file_id, tag_id)`

### `file_relationships`
Candidate links between files (always surfaced as suggestions, never facts).
- `id` INTEGER PK
- `source_file_id` INTEGER NOT NULL REFERENCES `files(id)` ON DELETE CASCADE
- `target_file_id` INTEGER NOT NULL REFERENCES `files(id)` ON DELETE CASCADE
- `relation_type` TEXT NOT NULL (`same_project` | `same_subject` | `similar_content` | `possible_previous_version` | `possible_updated_version` | `related_doc`)
- `confidence` REAL NOT NULL (0.0–1.0)
- `rationale` TEXT NOT NULL
- `created_at` TEXT NOT NULL
- **Unique:** `(source_file_id, target_file_id, relation_type)`

### `duplicate_groups` & `duplicate_members`
- `duplicate_groups`: `id` INTEGER PK, `group_type` TEXT NOT NULL (`exact` | `near` | `version_candidate`), `group_key` TEXT NOT NULL, `similarity_score` REAL, `reviewed` INTEGER NOT NULL DEFAULT 0, `created_at` TEXT NOT NULL
- `duplicate_members`: `group_id` INTEGER REFERENCES `duplicate_groups(id)` ON DELETE CASCADE, `file_id` INTEGER REFERENCES `files(id)` ON DELETE CASCADE, `role_hint` TEXT (`likely_newest` | `older` | `copy` | `null`), PK `(group_id, file_id)`

### `index_jobs`
Persistent resumable background queue.
- `id` INTEGER PK
- `job_type` TEXT NOT NULL (`scan_folder` | `extract_file` | `ai_analyze` | `dedupe_scan` | `suggest_org`)
- `target_id` INTEGER (folder_id or file_id)
- `status` TEXT NOT NULL (`pending` | `running` | `paused` | `retryable` | `done` | `failed`)
- `attempts` INTEGER NOT NULL DEFAULT 0
- `next_run_at` TEXT
- `last_error` TEXT
- `created_at` TEXT NOT NULL, `updated_at` TEXT NOT NULL

### `organization_suggestions`
Pending and historical AI organization recommendations.
- `id` INTEGER PK
- `file_id` INTEGER NOT NULL REFERENCES `files(id)` ON DELETE CASCADE
- `action_type` TEXT NOT NULL (`move` | `rename` | `move_and_rename` | `review_obsolete`)
- `proposed_path` TEXT
- `reason` TEXT NOT NULL
- `status` TEXT NOT NULL (`pending` | `approved` | `rejected` | `applied`)
- `file_hash_at_suggestion` TEXT NOT NULL
- `created_at` TEXT NOT NULL

### `operation_history`
Transactional audit log enabling safe Undo.
- `id` INTEGER PK
- `batch_id` TEXT NOT NULL (UUID grouping a confirmed batch)
- `op_type` TEXT NOT NULL (`move` | `rename` | `trash`)
- `file_id` INTEGER
- `source_path` TEXT NOT NULL
- `target_path` TEXT
- `pre_op_hash` TEXT NOT NULL
- `undone` INTEGER NOT NULL DEFAULT 0
- `executed_at` TEXT NOT NULL

### `provider_configs` & `categories`
- `provider_configs`: `id` INTEGER PK, `preset` TEXT NOT NULL (`deepseek` | `glm` | `openai` | `custom`), `base_url` TEXT NOT NULL, `model_name` TEXT NOT NULL, `timeout_secs` INTEGER NOT NULL DEFAULT 30, `max_concurrency` INTEGER NOT NULL DEFAULT 3, `enabled` INTEGER NOT NULL DEFAULT 0 *(API key stored in OS Keychain under service `sortwise`, never in SQLite)*
- `categories`: `id` INTEGER PK, `name` TEXT UNIQUE NOT NULL, `is_default` INTEGER NOT NULL DEFAULT 0

## 2. Idempotency & Integrity Rules
- Skip re-extraction when `files.blake3_hash == extracted_contents.extracted_hash`.
- Skip AI re-analysis when `files.blake3_hash == file_analyses.analyzed_hash`.
- Reject undo if the file at `target_path` no longer matches `pre_op_hash` or if `source_path` is already occupied.
