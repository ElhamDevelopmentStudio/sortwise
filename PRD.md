# Sortwise — Product Requirements Document (PRD)

**Status:** Approved MVP Specification  
**Product Type:** Local-First Intelligent Desktop File Manager  
**Target Platforms:** Windows, macOS, Linux (Desktop)

---

## 1. Product Overview

### 1.1 Vision
Traditional file managers force users to remember *where* they saved a file, *what* they named it, and *which* copy is the latest. **Sortwise** is a local-first intelligent desktop file manager that understands files by their actual contents—not just filenames and extensions.

Users describe what they are looking for in natural language:
- *"Find the Novelova specification where I discussed resumable audiobook generation."*
- *"Show me all PDFs related to Qwen3-TTS."*
- *"Find duplicate copies of this document."*
- *"Which files in my Downloads folder are probably old project specifications?"*
- *"Find the latest version of my thesis proposal."*

Sortwise indexes user-selected folders locally, extracts content, enables fast natural-language and full-text search with grounded evidence, detects exact duplicates and version candidates, and recommends safe, user-approved organization actions.

### 1.2 Design Philosophy
Three non-negotiable principles guide every product and engineering decision:

1. **Find before organize:** Finding a file must always be faster and easier than organizing it. Search is the primary entry point.
2. **Understand before acting:** Sortwise must inspect and understand a file's actual content before suggesting categories, relationships, or destination folders.
3. **Never surprise the user:** No silent moves, renames, overwrites, or automatic deletions. Every filesystem mutation requires explicit preview and user approval, and is logged for undo.

### 1.3 Privacy & Local-First Guarantee
- Original files always remain on the user's local machine.
- Users explicitly select which folders to index—no whole-disk scanning by default.
- File scanning, hashing, text extraction, full-text indexing, and exact duplicate detection run 100% locally.
- Only extracted text snippets required for AI enrichment are sent to the user-configured LLM provider, and only when AI processing is enabled.
- Core browsing, full-text search, exact duplicate detection, and manual file operations remain fully functional offline or when the AI provider is unavailable.

---

## 2. Target Users & Core Use Cases

### 2.1 Primary Users
- Software developers and engineers
- Researchers and graduate students
- Technical professionals managing large, messy collections of documents, specs, PDFs, and project artifacts

### 2.2 Core Use Cases
- Locating old specifications, architecture notes, and implementation plans by topic or content
- Searching across dense technical documentation and downloaded research papers
- Cleaning up cluttered `Downloads` or `Documents` folders with reviewable destination suggestions
- Identifying exact duplicate files wasting space across folders
- Finding the newest revision among similarly named drafts (`v1`, `final`, `revised`)

---

## 3. MVP Scope & Application Structure

### 3.1 Priority Matrix
| Capability | Priority |
|---|---|
| Folder indexing, file watching & local content extraction | P0 |
| Natural-language & full-text search with grounded evidence | P0 |
| AI-assisted categorization, descriptions & tagging | P0 |
| Exact duplicate, near-duplicate & version candidate detection | P0 |
| Organization suggestions, batch preview, safe file operations & undo | P0 |

### 3.2 Screen Architecture (MVP Boundary)
To keep v1 focused and shippable, Sortwise uses **4 core primary views**, a **File Details inspector side panel**, and a **Settings view**:

1. **Dashboard (Home)**
   - **Dominant element:** Global natural-language search bar.
   - **Status & action cards:** Indexing progress & error count, indexed folders overview, recent files, pending organization suggestions count, and newly discovered duplicate groups.
   - *Design constraint:* Not an analytics dashboard—must answer only "What's happening with my files?", "Is there anything I should look at?", and "How do I find something quickly?"

2. **Search & Explorer (Unified Workspace)**
   - Supports both **Natural-Language Search mode** and **Conventional Folder/Category Browsing mode** in one cohesive workspace.
   - **Left sidebar:** Indexed folders tree, categories, and filters (file type, folder, modified date, size, category, exact vs. semantic match).
   - **Center pane:**
     - In *Search mode*: Ranked results displaying filename, type, original path, last modified date, highlighted **verbatim content excerpt**, match explanation, and related files link.
     - In *Browse mode*: Sortable file list showing name, type, size, modified date, category, and tags.
   - **Right panel (File Details Inspector):** Slide-over / persistent side panel displaying:
     - **Preview:** Extracted text preview (read-only; Sortwise is not a document editor).
     - **Overview:** AI-generated short description, category, project/subject, and document type.
     - **Metadata:** Full path, size, format, timestamps, content hash, indexing status.
     - **Tags:** AI-generated and user-assigned tags (editable).
     - **Relationships:** Similar files and possible version links (clearly marked as suggestions).
     - **Activity:** Indexing and file operation history.
     - **Quick actions:** Open in default OS app, Reveal in OS file manager, Rename, Move, Edit tags, Exclude from indexing.

3. **Duplicates & Versions**
   - Separates findings into three distinct tabs/groups:
     - **Exact Duplicates:** Identical content hash (regardless of filename).
     - **Near Duplicates:** High text similarity across slight edits or format exports.
     - **Version Candidates:** Files that appear to be successive revisions of the same document, ordered chronologically with size/length indicators (clearly labeled as *suggested*, not guaranteed).
   - **Comparison View:** Side-by-side extracted-text diff highlighting added content, removed content, modified sections, and metadata differences.
   - **Safe Resolution Actions:** Move to archive folder, keep selected copy, or send redundant copy to OS Trash/Recycle Bin (always with preview & confirmation; never automatic).

4. **Organization Review**
   - Queue of AI-generated suggestions (destination folder, optional rename, grouping, or obsolete-file review flag), each accompanied by a concise reason grounded in file content.
   - Users can **Approve**, **Reject**, **Edit destination/name**, or **Multi-select**.
   - **Pre-execution Summary:** Shows every proposed operation and any path conflicts before executing.
   - **Operation History & Undo:** Lists executed batches with one-click Undo where original state can be safely restored.

5. **Settings**
   - Manage indexed folders, exclusion patterns, and supported file types.
   - Configure AI provider (endpoint, API key stored in OS keychain, model name, timeout, max concurrency) and toggle AI enrichment on/off.
   - Manage custom categories.

---

## 4. Functional Requirements

### FR-01: Folder Management
- Add and remove folders for indexing (removing a folder from the index never deletes files on disk).
- Pause, resume, and cancel active indexing jobs.
- Exclude individual files, subfolders, or glob patterns (e.g., `node_modules`, `.git`, `*.tmp`).
- Configure enabled file types and maximum file size thresholds.
- View real-time indexing progress, queue counts, and explicit error reports for unreadable/unsupported files.
- Strictly sandbox filesystem access to user-selected folders only.

### FR-02: File Discovery & Incremental Indexing
- Recursively scan selected folders and record path, filename, extension, size, created/modified timestamps, and MIME type.
- Compute a streaming **BLAKE3** content hash for every discovered file.
- Monitor indexed folders via OS filesystem events (`notify`) to detect additions, modifications, moves, and deletions incrementally without full rescans.
- Guarantee idempotency: unchanged files (matching size, mtime, and hash) are skipped without re-extraction or re-analysis.
- Separate **Basic Indexing** (metadata + hash + text extraction + FTS5) from **AI Enrichment** so files are searchable immediately without waiting on LLM responses.

### FR-03: Content Extraction
Initial MVP supported formats:

| Format | Extraction Strategy |
|---|---|
| `PDF` | Local text extraction (page-aware) |
| `TXT`, `MD` | Direct UTF-8 text ingestion |
| `DOCX` | XML paragraph & heading text extraction |
| `XLSX` | Sheet names and cell text/values |
| `PPTX` | Slide titles and body text |
| `JSON` | Structured key/value text flattening |
| `CSV` | Header and tabular row sampling/text |
| `PNG`, `JPG`, `ZIP`, other | Metadata & hash only in MVP (marked as *Metadata Only*; OCR and archive extraction deferred) |

- Large text files are chunked into bounded segments for indexing and LLM context limits.
- Corrupted, password-protected, or unreadable files are logged with a clear status rather than silently ignored.

### FR-04: AI Categorization & Analysis
- Asynchronously analyze extracted content via the configured LLM to generate:
  - Short grounded description (1–3 sentences)
  - Primary category
  - Project or subject name (if identifiable)
  - Keywords and tags
  - Document type (e.g., specification, research paper, invoice, meeting notes)
- Default categories: `Projects`, `Research`, `Documentation`, `Finance`, `Education`, `Personal`, `Development`, `Media`, `Other`, and `Unknown`.
- Users can create, rename, and customize categories.
- The model **must** be allowed to return `Unknown` when content is too short or ambiguous—never fabricate certainty.
- Analysis is tied to the file's content hash; unchanged files are never re-sent to the LLM.

### FR-05: Natural-Language & Hybrid Search
- Combine:
  1. Filename & path matching
  2. Metadata filtering (type, folder, date range, size, category)
  3. Local full-text search (**SQLite FTS5** with BM25 ranking)
  4. Semantic retrieval (LLM query intent & keyword expansion + optional local ONNX vector embeddings)
- Every search result must display **verbatim evidence excerpts** from the actual file alongside a brief explanation of why it matched. The AI must never invent claims not grounded in extracted text.
- If the AI provider is offline or unconfigured, search degrades seamlessly to local FTS5 + metadata filtering.

### FR-06: Duplicate & Version Detection
- **Exact duplicates:** Deterministic grouping by identical BLAKE3 content hash.
- **Near duplicates:** Text similarity matching (MinHash/SimHash or local embedding cosine similarity above threshold) across extracted content.
- **Version candidates:** Heuristic grouping (similar filename stem + shared topic/project + moderate-to-high text overlap) optionally refined by LLM comparison.
- Provide an extracted-text comparison view showing additions, removals, modified sections, and metadata differences.
- Strictly no automatic deletion.

### FR-07: File Relationships
- Identify and store candidate relationships between files:
  - `same_project`, `same_subject`, `similar_content`, `possible_previous_version`, `possible_updated_version`, `related_doc`.
- Always present relationships as *suggestions* with a confidence/basis indicator, never as guaranteed facts.

### FR-08: Organization Recommendations
- Generate reviewable suggestions for:
  - Target destination folder (aligned with the user's existing folder structure and categories)
  - Optional filename normalization/rename
  - Grouping related loose files
  - Flagging potentially obsolete drafts for manual review
- Validate all LLM-proposed paths deterministically (must stay within allowed roots, no invalid characters, no silent overwrites).
- Require explicit user approval before any file is touched.

### FR-09: Safe File Operations & Undo
- Supported operations: `Move`, `Rename`, `Open` (OS default), `Reveal in folder`, `Add/Remove tags`, `Exclude from indexing`, and `Move to OS Trash` (explicitly initiated by user in Duplicates view only).
- Treat every move/rename batch as a **transaction**:
  1. Pre-flight validation (source exists, destination doesn't collide, permissions OK).
  2. Preview full operation list to user.
  3. Execute filesystem operation and verify result on disk.
  4. Update SQLite index atomically.
  5. Record `OperationHistory` entry with original path, new path, and file hash.
- **Undo:** Reverses a logged batch in reverse order after verifying the file still exists at the target path with an unchanged hash.

### FR-10: AI Provider Configuration
- Support any **OpenAI-compatible Chat Completions API** via a clean provider abstraction.
- Include built-in presets for **DeepSeek**, **GLM (Zhipu)**, **OpenAI**, and **Custom / Local (e.g., Ollama, LM Studio)**.
- Configurable fields: Provider preset, Base URL/Endpoint, API Key (stored in OS Keychain), Model name, Request timeout, Max concurrency.
- Support automatic exponential-backoff retries, clear failure reporting, and resumable job queues.

---

## 5. Non-Functional Requirements

| Requirement | Target Behavior |
|---|---|
| **Local-first** | Zero cloud storage; all files and indexes live locally. |
| **Privacy** | No file content leaves the machine unless an AI provider is explicitly configured and enabled. |
| **Performance** | Background indexing and AI workers never block UI responsiveness; FTS5 queries return in <150ms for 25k+ files. |
| **Reliability** | App crashes or restarts resume interrupted indexing and AI queues cleanly from persistent SQLite state. |
| **Idempotency** | Re-scanning unchanged files performs zero duplicate extraction or LLM calls. |
| **Safety** | Zero silent destructive operations; Trash-only deletion when user-initiated; full preview + undo for moves/renames. |
| **Scalability** | Smoothly handles 10,000–50,000+ indexed files on consumer hardware. |
| **Offline Availability** | Browsing, FTS5 search, exact duplicate detection, and manual organization work without internet access. |
| **Maintainability** | Strict separation between UI, application commands, filesystem/watcher, extraction, indexing/search, AI service, and file operations. |

---

## 6. Technical Architecture & Key Decisions

### 6.1 Chosen Tech Stack (Modular Monolith)
Sortwise is built as a single-binary **modular monolith**—no microservices, no Redis, no external vector DB, and no separate Python runtime required for MVP:

- **Desktop Shell & UI:** Tauri v2 + React + TypeScript + Tailwind CSS
- **Local Backend:** Rust (Tauri core)
- **Database & Full-Text Search:** SQLite (WAL mode) + SQLite FTS5
- **Filesystem & Hashing:** `walkdir`, `notify` (OS watcher), `blake3` (streaming hash)
- **Document Extraction:** Rust-native parsers (`pdf-extract`/`lopdf`, `zip` + `quick-xml` for DOCX/PPTX, `calamine` for XLSX, `csv`, `serde_json`)
- **Semantic Search & Embeddings:**
  - *MVP Core:* SQLite FTS5 + LLM query intent expansion & reranking (does **not** assume DeepSeek/GLM exposes an embeddings endpoint).
  - *Phase 2.5 Enhancement:* Optional local ONNX embeddings (`fastembed-rs` + `sqlite-vec`) for fully offline semantic search and near-duplicate clustering.
- **Secrets Storage:** OS Keychain (`keyring`) for AI provider API keys
- **Job Queue:** Persistent SQLite-backed background job queue with pause/resume/retry

### 6.2 System Architecture Diagram

```mermaid
flowchart TB
    UI["Desktop UI (React + TypeScript)"]
    APP["Application Layer (Tauri Commands & Events)"]
    SCAN["File Scanner & OS Watcher (walkdir / notify)"]
    EXT["Content Extraction Engine (PDF, DOCX, XLSX, PPTX, Text)"]
    IDX["Indexing & Search Service (SQLite FTS5 + Hybrid Ranker)"]
    AI["AI Processing Service (OpenAI-Compatible Adapter)"]
    OPS["Transactional File Operations & Undo Service"]
    DB[("Local SQLite Database + Persistent Job Queue")]
    API["Configured LLM API (DeepSeek / GLM / Custom)"]
    FS[("Local Filesystem (Selected Folders Only)")]

    UI <--> APP
    APP --> SCAN
    APP --> IDX
    APP --> OPS
    APP --> AI
    SCAN --> FS
    SCAN --> EXT
    EXT --> DB
    IDX <--> DB
    AI <--> DB
    AI <--> API
    OPS <--> FS
    OPS --> DB
```

### 6.3 Core Architectural Rules
1. **Deterministic first, LLM second:**
   - Metadata & hashing → Deterministic (Rust)
   - Exact duplicates → Deterministic (BLAKE3)
   - Text extraction → Deterministic (Local parsers)
   - Basic search → Deterministic (SQLite FTS5)
   - Categorization & descriptions → LLM
   - Relationships & version verification → Similarity heuristics + LLM
   - Organization suggestions → LLM + deterministic path/safety validation
2. **Incremental AI enrichment:** Never re-analyze a file whose content hash has not changed.
3. **Transactional file ops:** Always verify filesystem state before and after moving/renaming, update the index in the same flow, and log undo metadata.

---

## 7. Data Model

Large extracted text blobs are stored in a dedicated table (`ExtractedContent`) separate from hot metadata (`File`) to keep list queries and UI browsing fast.

| Entity | Purpose |
|---|---|
| `Folder` | User-selected root folders, inclusion/exclusion rules, watch state, last scan timestamp |
| `File` | Path, filename, extension, size, MIME type, timestamps, `blake3_hash`, `index_status`, `ai_status` |
| `ExtractedContent` | Extracted text chunks, page/sheet metadata, extraction error details (1:1 or 1:N with `File`) |
| `FileAnalysis` | AI-generated description, primary category, project/subject, document type, analyzed `blake3_hash`, model used |
| `Tag` & `FileTag` | Normalized tags with source flag (`ai` vs. `user`) |
| `FileRelationship` | Source/target `File` IDs, relationship type (`same_project`, `possible_version`, etc.), confidence, rationale |
| `DuplicateGroup` & `DuplicateMember` | Group type (`exact`, `near`, `version_candidate`), group hash/score, member file links |
| `IndexJob` | Persistent background queue for scanning, extraction, and AI enrichment (status, retries, error message) |
| `OrganizationSuggestion` | Target file, proposed destination/rename, rationale, status (`pending`, `approved`, `rejected`, `applied`) |
| `OperationHistory` | Batch ID, operation type, original path, new path, pre-op hash, timestamp, `undone` flag |
| `ProviderConfig` | Active provider preset, base URL, model name, timeout, max concurrency (API key stored in OS Keychain) |

---

## 8. Indexing Pipeline

```mermaid
flowchart TD
    A["File Discovered (Scan or OS Watcher)"] --> B["Read Metadata & Compute BLAKE3 Hash"]
    B --> C{"Already Indexed with Same Hash?"}
    C -- "Unchanged" --> D["Skip Processing"]
    C -- "New or Modified" --> E["Extract Text Locally (Supported Formats)"]
    E --> F["Store Extracted Text & Update SQLite FTS5"]
    F --> G["File Immediately Searchable (Basic Ready)"]
    G --> H{"AI Provider Enabled?"}
    H -- "No" --> I["Done (Local-Only Ready)"]
    H -- "Yes" --> J["Enqueue Async AI Analysis Job"]
    J --> K["Generate Description, Category, Tags"]
    K --> L["Store FileAnalysis & Update Relationships"]
    L --> M["Fully Enriched Ready"]
```

---

## 9. MVP Acceptance Criteria

The MVP is complete when all of the following are verified:
1. A user can add/remove multiple folders and exclude specific subfolders or files.
2. Indexing runs in the background without freezing the UI, and can be paused, resumed, and recovered after an app restart without losing progress.
3. Re-indexing unchanged files skips extraction and LLM calls.
4. Supported formats (`PDF`, `TXT`, `MD`, `DOCX`, `XLSX`, `PPTX`, `JSON`, `CSV`) have searchable extracted text; unsupported/unreadable files are surfaced clearly.
5. AI generates grounded descriptions, categories (including `Unknown` when appropriate), and tags using a user-configured DeepSeek, GLM, or OpenAI-compatible endpoint.
6. Natural-language search returns relevant files with verbatim content excerpts and original paths.
7. Exact duplicates are reliably grouped by content hash; near duplicates and version candidates are grouped separately with text comparison and zero automatic deletion.
8. Users can review, edit, approve, or reject organization suggestions, inspect a full pre-execution summary, apply batch changes, and undo supported operations.
9. Browsing, full-text search, exact duplicate detection, and manual file operations work completely offline.

---

## 10. Explicitly Out of Scope (v1)

- Cloud synchronization or hosted storage
- Multi-user accounts or authentication
- Mobile or web apps
- Automatic file deletion or automatic unattended folder restructuring
- Full document editing (Word/VS Code replacement)
- Autonomous desktop control or OS-wide agent frameworks
- Email, Google Drive, Dropbox, or Notion integrations
- Archive (`.zip`, `.tar`, `.rar`) content extraction
- OCR for images/scanned PDFs (deferred to post-MVP)
- Complex multi-step rule/workflow builders

---

## 11. Development Phases

| Phase | Focus | Key Deliverables |
|---|---|---|
| **Phase 1 — File Infrastructure** | Reliable local engine first | Tauri + React shell, folder selection, recursive scanner, `notify` watcher, BLAKE3 hashing, SQLite + FTS5 schema, local parsers, background job queue, basic Search & Explorer + File Details panel. |
| **Phase 2 — Intelligence & Search** | Make finding files magical | OpenAI-compatible AI provider config (DeepSeek/GLM + Keychain), async AI categorization/descriptions/tags, natural-language search with query expansion, reranking & verbatim evidence excerpts. |
| **Phase 3 — Duplicates & Versions** | Surface redundancy & revisions | Exact duplicate grouping, near-duplicate similarity, version candidate grouping, extracted-text diff viewer, safe OS-Trash/archive actions. |
| **Phase 4 — Organization & Safety** | Safe AI-assisted tidying | Organization suggestion generator, deterministic path validation, Organization Review queue, batch preview, transactional move/rename, Operation History & Undo. |
| **Phase 5 — Polish & Scale** | Speed, reliability & UX | Performance tuning for 50k+ files, search ranking calibration, optional local ONNX embeddings (`sqlite-vec`), error recovery polish, UI refinements. |

> **Build Priority:** Ship and validate **Phase 1 + Phase 2** (indexing + natural-language search) before investing in organization suggestions. The moment a user can type *"find the document where I discussed the Novelova batch synthesis optimization"* and immediately get the right file with evidence, Sortwise delivers daily value.
