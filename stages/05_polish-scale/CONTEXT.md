# 05_polish-scale - benchmark scale, ranking, and MVP readiness

One job: verify performance at 50k+ files, calibrate search ranking, optionally add local ONNX embeddings, and run full MVP acceptance verification.

## Inputs
- Working (this run): `../04_organization-safety/output/phase4-report.md`
- Working (this run): `../04_organization-safety/output/check.md`
- Reference (every run): `../../PRD.md` (Sections 5, 9, 10)
- Reference (every run): `../../flows.md` (All flows)
- Reference (every run): `../../_shared/architecture.md`
- Reference (every run): `../../_shared/coding-standards.md`

Do NOT load: stages 01–03 contracts.

## Process
1. Verify `../04_organization-safety/output/check.md` starts with `pass`; if not, stop and report.
2. Benchmark SQLite + FTS5 indexing and search on a synthetic corpus of 25k–50k files; optimize queries and batch inserts until FTS5 search latency is <150ms and UI stays responsive.
3. Calibrate hybrid search ranking (BM25 weights, filename vs. body vs. description/tags boost) and optionally integrate local ONNX embeddings (`fastembed-rs` + `sqlite-vec`) behind a feature flag.
4. Harden crash/restart recovery for interrupted scans, watcher storms, and API rate-limit bursts.
5. Audit all 9 MVP acceptance criteria in `PRD.md` Section 9 and document results in `output/mvp-signoff.md`.

## Outputs
- Performance benchmarks, ranking tuning, and hardened MVP build
- `mvp-signoff.md` -> `output/`
- `check.md` -> `output/`

## Check
A person runs the app end-to-end against a real local folder (including offline mode and undo) and verifies all 9 criteria in `PRD.md` Section 9 plus `cargo test`, `cargo clippy -- -D warnings`, `npm run typecheck`, and `npm run build`. Write `output/check.md` with first line `pass` or `fail: <why>`.
