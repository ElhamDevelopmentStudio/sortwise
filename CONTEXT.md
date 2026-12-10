# Sortwise - the build pipeline

The flow in one line: index locally, add hybrid search, detect duplicates and versions, enable safe organization, then polish for scale.

| Stage | Job |
|---|---|
| [01_file-infrastructure](stages/01_file-infrastructure/CONTEXT.md) | Build local scanner, SQLite FTS5, and basic explorer |
| [02_intelligence-search](stages/02_intelligence-search/CONTEXT.md) | Add AI enrichment and natural-language hybrid search |
| [03_duplicates-versions](stages/03_duplicates-versions/CONTEXT.md) | Detect exact/near duplicates, versions, and text diffs |
| [04_organization-safety](stages/04_organization-safety/CONTEXT.md) | Build suggestion review, transactional moves, and undo |
| [05_polish-scale](stages/05_polish-scale/CONTEXT.md) | Benchmark 50k+ files, calibrate ranking, and harden UX |

Each stage's own `CONTEXT.md` holds its exact inputs, process, outputs, and check.

- **Factory (stable, every phase):** [PRD.md](PRD.md), [flows.md](flows.md), `_shared/` ([architecture.md](_shared/architecture.md), [data-model.md](_shared/data-model.md), [coding-standards.md](_shared/coding-standards.md))
- **Product (new each phase):** source code under `src/` and `src-tauri/` plus each stage's `output/` verification artifact and `check.md`

Status is whatever exists on disk: a stage is complete when its `output/` holds its named deliverable and `output/check.md` starts with `pass`. Empty `.gitkeep` placeholders do not count.
