# 03_duplicates-versions - detect duplicates, versions, and diffs

One job: detect exact duplicates, near duplicates, and version candidates with extracted-text comparison and safe user-approved resolution.

## Inputs
- Working (this run): `../02_intelligence-search/output/phase2-report.md`
- Working (this run): `../02_intelligence-search/output/check.md`
- Reference (every run): `../../PRD.md` (FR-06, FR-07)
- Reference (every run): `../../flows.md` (Flow D)
- Reference (every run): `../../_shared/architecture.md`
- Reference (every run): `../../_shared/data-model.md`
- Reference (every run): `../../_shared/coding-standards.md`

Do NOT load: stages 01, 04, 05 contracts; organization suggestion generator specs.

## Process
1. Verify `../02_intelligence-search/output/check.md` starts with `pass`; if not, stop and report.
2. Implement `dedupe/` exact duplicate grouping via `files.blake3_hash` into `duplicate_groups` and `duplicate_members`.
3. Implement near-duplicate detection (MinHash/SimHash over normalized extracted text) and version candidate heuristics (filename stem + shared topic/project + text overlap, optionally refined by LLM) stored in `file_relationships` and `duplicate_groups`.
4. Build extracted-text diff service returning added, removed, and modified sections plus metadata differences.
5. Build Duplicates & Versions UI (`DuplicatesView.tsx`) with separate Exact, Near, and Version Candidate tabs, side-by-side text diff viewer, and safe actions (Keep/Dismiss, Archive, or Move to OS Trash with preview & confirmation).
6. Wire File Details panel Relationships section (clearly labeled as *suggested*) and Dashboard duplicate alerts.
7. Record duplicate/version test coverage and sample diff verification in `output/phase3-report.md`.

## Outputs
- Deduplication, version detection & diff modules (`src-tauri/src/dedupe/`, `src/views/DuplicatesView.tsx`)
- `phase3-report.md` -> `output/`
- `check.md` -> `output/`

## Check
Run `cargo test`, `cargo clippy -- -D warnings`, `npm run typecheck`, and `npm run build`, plus fixture tests proving: (1) exact duplicates group regardless of filename, (2) version drafts (`v1`, `final`, `revised`) never auto-group as exact duplicates, (3) diff highlights real text changes, and (4) removal uses OS Trash only after confirmation. Write `output/check.md` with first line `pass` or `fail: <why>`.
