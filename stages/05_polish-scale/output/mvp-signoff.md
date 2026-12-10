# Sortwise MVP Signoff Report (Phase 5)

## Performance & Reliability Benchmarks
- **25,000-file SQLite + FTS5 synthetic corpus:**
  - Batch insert: `459ms`
  - Natural-language offline FTS5 query latency: **`1ms`** (target: `< 150ms`)
- **SQLite Tuning ([db/mod.rs](../../../src-tauri/src/db/mod.rs)):** WAL mode, 32 MB page cache (`cache_size = -32000`), in-memory temp store, 256 MB `mmap_size`, plus `idx_files_status` and `idx_jobs_lookup`.
- **Watcher Storm Protection ([scanner/mod.rs](../../../src-tauri/src/scanner/mod.rs)):** 300ms per-path event debounce with bounded cache eviction.
- **Ranking Calibration ([search/mod.rs](../../../src-tauri/src/search/mod.rs)):** Calibrated BM25 column weights (`filename=6.0`, `tags=4.5`, `description=3.5`, `content=2.5`, `path=1.5`) + conversational stop-word filtering for offline natural-language queries + safe relaxation of LLM-inferred filters.
- **Crash/Restart Recovery ([phase5_scale_and_recovery.rs](../../../src-tauri/tests/phase5_scale_and_recovery.rs)):** Verified interrupted `running` jobs reset cleanly to `pending` on restart and complete extraction.

## PRD Section 9 — MVP Acceptance Criteria Audit

| # | Acceptance Criterion | Verification | Status |
|---|---|---|---|
| 1 | Add/remove multiple folders & exclude subfolders/files | `phase1_integration.rs` (`node_modules` excluded, sandbox enforced) | PASS |
| 2 | Background indexing with Pause, Resume, and crash recovery | `phase1_integration.rs` + `phase5_scale_and_recovery.rs` | PASS |
| 3 | Re-indexing unchanged files skips extraction & LLM calls | `phase1_integration.rs` + `phase2_integration.rs` (BLAKE3 hash idempotency) | PASS |
| 4 | Supported formats extracted (`PDF`, `TXT`, `MD`, `DOCX`, `XLSX`, `PPTX`, `JSON`, `CSV`); errors surfaced | `phase1_integration.rs` (all 8 formats + corrupt PDF error + PNG metadata-only) | PASS |
| 5 | AI categorization (`Unknown` allowed), descriptions & tags via DeepSeek/GLM/OpenAI-compatible endpoint + Keychain | `phase2_integration.rs` + live `.env` smoke test (`deepseek-v4.1-flash-1017`) | PASS |
| 6 | Natural-language search returns relevant files with verbatim excerpts & original paths | `phase2_integration.rs` + live `.env` smoke test + `phase5_scale_and_recovery.rs` | PASS |
| 7 | Exact duplicates grouped by hash; near duplicates & version candidates separated with text diff & zero auto-delete | `phase3_integration.rs` (OS Trash confirmation required) | PASS |
| 8 | Review/edit/approve/reject organization suggestions, pre-execution preview, transactional apply, and Undo | `phase4_integration.rs` (collision blocking, sandbox check, hash-verified Undo) | PASS |
| 9 | Browsing, FTS5 search, exact duplicates, and manual ops work 100% offline | `phase1_integration.rs` + `phase2_integration.rs` (offline fallback) + `phase5_scale_and_recovery.rs` | PASS |

## Launch Command for Interactive Desktop Verification
```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
npm run tauri dev
```
