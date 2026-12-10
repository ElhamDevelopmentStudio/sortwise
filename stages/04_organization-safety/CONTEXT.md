# 04_organization-safety - build suggestions, safe ops, and undo

One job: generate reviewable organization suggestions and execute user-approved file moves and renames transactionally with full operation history and undo.

## Inputs
- Working (this run): `../03_duplicates-versions/output/phase3-report.md`
- Working (this run): `../03_duplicates-versions/output/check.md`
- Reference (every run): `../../PRD.md` (FR-08, FR-09)
- Reference (every run): `../../flows.md` (Flows C and E)
- Reference (every run): `../../_shared/architecture.md`
- Reference (every run): `../../_shared/data-model.md`
- Reference (every run): `../../_shared/coding-standards.md`

Do NOT load: stages 01–02 or 05 contracts.

## Process
1. Verify `../03_duplicates-versions/output/check.md` starts with `pass`; if not, stop and report.
2. Implement `ops/` transactional file operations service: pre-flight validation (source exists, destination collision check, allowed-root sandbox check), disk execution, post-op verification, atomic SQLite + FTS5 update, and `operation_history` logging.
3. Implement batch Undo service reversing logged operations in reverse order only after verifying `pre_op_hash` and unoccupied original paths.
4. Build AI organization suggestion job (`suggest_org`) proposing destination folders, optional renames, groupings, and obsolete-file review flags—filtered through deterministic path/safety validation.
5. Build Organization Review UI (`OrganizationView.tsx`): Approve, Reject, Edit destination/name, multi-select, mandatory Pre-Execution Batch Preview modal, and Operation History with one-click Undo.
6. Wire manual Move/Rename actions in File Details panel and Dashboard pending-suggestions card to the same transactional `ops/` service.
7. Record transaction/undo test results in `output/phase4-report.md`.

## Outputs
- Transactional file ops, undo & suggestion engine (`src-tauri/src/ops/`, `src/views/OrganizationView.tsx`)
- `phase4-report.md` -> `output/`
- `check.md` -> `output/`

## Check
Run `cargo test`, `cargo clippy -- -D warnings`, `npm run typecheck`, and `npm run build`, plus integration tests verifying: (1) zero automatic execution without approval, (2) destination collision blocks silent overwrite, (3) sandbox rejects moves outside indexed roots, and (4) Undo restores moved/renamed files and refuses undo if a file was modified externally. Write `output/check.md` with first line `pass` or `fail: <why>`.
