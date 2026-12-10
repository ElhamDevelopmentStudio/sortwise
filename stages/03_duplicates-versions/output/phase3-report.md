# Phase 3 Report — Duplicates, Versions & Diffs

## Implemented Modules

### Rust Backend (`src-tauri/`)
- [dedupe/mod.rs](../../../src-tauri/src/dedupe/mod.rs):
  - **Exact duplicate detection:** Deterministic grouping by identical `blake3_hash` across all non-excluded files regardless of filename.
  - **Near-duplicate detection:** Word 3-shingle Jaccard similarity (`>= 0.85`) over normalized extracted text for distinct hashes.
  - **Version candidate detection:** Filename stem normalization (`_v1`, `_final`, `_revised`, `_draft`, etc.) + content overlap heuristics (`>= 0.35` with matching stem, or `>= 0.55` with shared project), chronological ordering with `likely_newest` / `older` hints, and candidate `file_relationships` persistence.
  - **Extracted-text diff:** Line-level diff via `similar::TextDiff::from_lines` returning added, removed, and unchanged lines plus metadata deltas (`same_hash`, `size_diff_bytes`, char counts).
  - **Safe resolution:** `trash_file_with_confirmation` (requires `confirmed: true`, enforces folder sandbox, uses OS Trash / Recycle Bin via `trash` crate, logs `operation_history`) and `archive_file_to_dir` (sandboxed, refuses silent overwrite, updates SQLite + FTS5, logs `operation_history`).
- [db/mod.rs](../../../src-tauri/src/db/mod.rs) & [commands/duplicates.rs](../../../src-tauri/src/commands/duplicates.rs): Duplicate group queries, review dismissal, unreviewed group counts, relationship queries, operation history logging, and 6 new Tauri IPC commands.
- [phase3_integration.rs](../../../src-tauri/tests/phase3_integration.rs): Integration test proving filename-independent exact duplicate grouping, separation of version drafts (`v1`, `final`, `revised`), real added/removed diff lines, unconfirmed Trash rejection, safe archiving, and confirmed OS Trash + history logging.

### React Frontend (`src/`) — Mobbin UX/UI References Applied
- [DuplicatesView.tsx](../../../src/views/DuplicatesView.tsx): Separate **Exact Duplicates**, **Version Candidates**, and **Near Duplicates** tabs; `Likely newest` / `Older?` pills; side-by-side comparison selectors and color-coded extracted-text diff viewer (informed by Mintlify, Neon, and Graphite diff screens on Mobbin); and mandatory confirmation modal before moving any file to OS Trash.
- [FileDetailsPanel.tsx](../../../src/components/FileDetailsPanel.tsx): Clickable **Suggested Relationships** section labeled explicitly as *Not guaranteed*.
- [DashboardView.tsx](../../../src/views/DashboardView.tsx) & [App.tsx](../../../src/App.tsx): Live Duplicate & Version Groups alert card and navigation badge.

## Verification Status
- `cargo test --manifest-path src-tauri/Cargo.toml`: **PASS** (`phase1_integration`, `phase2_integration`, `phase3_integration`)
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`: **PASS** (0 warnings)
- `npm run typecheck` & `npm run build`: **PASS** (0 errors)
- `python -I _tools/links.py`: **PASS** (0 broken links)
