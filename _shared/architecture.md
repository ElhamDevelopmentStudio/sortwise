# Sortwise Architecture Blueprint

Authoritative technical architecture for **Sortwise** (modular monolith). Product requirements live in [PRD.md](../PRD.md); user/system flows live in [flows.md](../flows.md).

## 1. Runtime Stack

- **Desktop Shell & IPC:** Tauri v2 (Rust backend + WebView frontend)
- **Frontend:** React 19 + TypeScript (strict) + Tailwind CSS + Vite
- **Storage & Full-Text Search:** SQLite (WAL mode, `rusqlite` bundled) + SQLite FTS5
- **Filesystem & Hashing:** `walkdir`, `notify` (debounced OS watcher), `blake3` (streaming chunked hashing)
- **Document Extraction (Rust-native):** `pdf-extract` / `lopdf` (PDF), `zip` + `quick-xml` (DOCX/PPTX), `calamine` (XLSX), `csv`, `serde_json`
- **Secrets:** OS Keychain via `keyring` (API keys never stored in plaintext SQLite)
- **AI Client:** `reqwest` OpenAI-compatible Chat Completions adapter (presets: DeepSeek, GLM, OpenAI, Custom/Local)
- **Optional Phase 5 Semantic Vectors:** `fastembed-rs` (local ONNX) + `sqlite-vec`

## 2. Target Codebase Layout

```text
src-tauri/src/
├── main.rs                 # Tauri bootstrap & plugin setup
├── lib.rs                  # AppState wiring & command registration
├── commands/               # Thin Tauri IPC handlers (no business logic)
│   ├── folders.rs          # Add/remove/exclude/pause/resume folders
│   ├── search.rs           # Hybrid & FTS5 search, file detail queries
│   ├── duplicates.rs       # Exact, near, version groups & text diff
│   ├── organization.rs     # Suggestions, batch preview, apply, undo
│   └── settings.rs         # AI provider config (keychain) & categories
├── db/                     # SQLite pool, migrations, typed queries
├── scanner/                # Recursive walk, BLAKE3 hashing, notify watcher
├── extractor/              # Format-specific parsers & text chunker
├── jobs/                   # Persistent SQLite job queue (pause/resume/retry)
├── search/                 # FTS5 query builder, intent expansion, reranker
├── ai/                     # OpenAI-compatible client, prompts, JSON parsers
├── dedupe/                 # Exact hash groups, MinHash/SimHash, version diff
└── ops/                    # Transactional move/rename, pre-flight, Trash, undo

src/
├── App.tsx                 # App shell, navigation rail, global status bar
├── views/
│   ├── DashboardView.tsx   # Global search, indexing status, recent, alerts
│   ├── SearchExplorerView.tsx # Unified NL search + folder/category browser
│   ├── DuplicatesView.tsx  # Exact, near, version tabs + diff viewer
│   ├── OrganizationView.tsx # Suggestion queue, batch preview, history/undo
│   └── SettingsView.tsx    # Folders, AI provider, categories
├── components/
│   ├── FileDetailsPanel.tsx # Slide-over inspector (preview, AI, tags, actions)
│   └── ...                 # Shared UI primitives
├── hooks/                  # Tauri IPC hooks & event listeners
└── types/                  # TypeScript types mirroring Rust IPC DTOs
```

## 3. Architectural Invariants

1. **Deterministic first, LLM second:** Scanning, BLAKE3 hashing, local text extraction, SQLite FTS5 search, and exact duplicate grouping never call an LLM.
2. **Two-stage indexing:** Basic indexing (metadata + hash + extraction + FTS5) makes files searchable immediately. AI enrichment runs asynchronously in a separate queue stage.
3. **Offline-first degradation:** If the AI provider is unconfigured, unreachable, or rate-limited, browsing, FTS5 search, exact duplicate detection, and manual file operations continue uninterrupted.
4. **Strict folder sandbox:** Every filesystem read, watch, move, rename, or Trash call must validate that source and destination paths resolve inside user-approved root folders (canonicalized, symlink-checked).
5. **Transactional file operations:** Every batch move/rename runs pre-flight conflict checks, executes on disk, verifies post-op presence, updates SQLite atomically, and logs an undo record.
6. **Zero automatic deletion:** No background job or AI suggestion may delete a file. User-initiated duplicate removal uses the OS Trash/Recycle Bin (`trash` crate) only.
