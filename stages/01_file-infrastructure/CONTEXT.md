# 01_file-infrastructure - build local indexing and explorer

One job: scaffold the Tauri v2 + React app and build the local scanner, watcher, BLAKE3 hasher, SQLite FTS5 store, document parsers, job queue, and basic explorer.

## Inputs
- Reference (every run): `../../PRD.md` (Sections 3.2, 4 FR-01 to FR-03, 7, 8)
- Reference (every run): `../../flows.md` (Flows A and F)
- Reference (every run): `../../_shared/architecture.md`
- Reference (every run): `../../_shared/data-model.md`
- Reference (every run): `../../_shared/coding-standards.md`

Do NOT load: stages 02–05 contracts or outputs; AI prompt designs; duplicate/organization logic.

## Process
1. Initialize the Tauri v2 (Rust) + React + TypeScript + Tailwind workspace (`src-tauri/`, `src/`) following `_shared/architecture.md`.
2. Implement SQLite WAL migrations and FTS5 tables (`folders`, `files`, `extracted_contents`, `extracted_contents_fts`, `index_jobs`, `categories`) from `_shared/data-model.md`.
3. Build `scanner/` (`walkdir`, streaming BLAKE3 hash, `notify` watcher) with folder sandbox enforcement and exclusion glob filtering.
4. Build `extractor/` local parsers for `PDF`, `TXT`, `MD`, `DOCX`, `XLSX`, `PPTX`, `JSON`, `CSV` (chunked for large files; unsupported/unreadable files recorded with explicit status).
5. Build `jobs/` persistent background worker supporting Pause, Resume, Cancel, and crash recovery without reprocessing unchanged hashes.
6. Build basic UI shell: Dashboard (search bar, indexing status, recent files, folder list), Search & Explorer (FTS5 search + folder tree), File Details side panel (preview, metadata, Open/Reveal/Exclude), and Settings (folder management).
7. Record implementation summary, migration notes, and fixture test results in `output/phase1-report.md`.

## Outputs
- Working Tauri app (`src-tauri/`, `src/`) with local indexing and FTS5 search
- `phase1-report.md` -> `output/`
- `check.md` -> `output/`

## Check
Run `cargo test`, `cargo clippy -- -D warnings`, `npm run typecheck`, and `npm run build`, plus an integration test over fixture files (PDF, DOCX, XLSX, PPTX, MD, JSON, CSV, corrupt PDF) verifying pause/resume, idempotent re-scan, and offline FTS5 search. Write `output/check.md` with first line `pass` or `fail: <why>`.
