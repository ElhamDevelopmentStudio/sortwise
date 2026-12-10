# Sortwise

Local-first intelligent desktop file manager (Tauri v2 + Rust + React + SQLite FTS5); this workspace builds the application through five gated phases.

## Where things live

| Path | What it holds |
|---|---|
| [CONTEXT.md](CONTEXT.md) | the five-phase build pipeline in one screen |
| [PRD.md](PRD.md) | product requirements, scope, and acceptance criteria |
| [flows.md](flows.md) | user journeys, system pipelines, and screen map |
| `_shared/` | factory: architecture blueprint, SQLite schema, coding & safety rules |
| `stages/` | the five build phases in execution order (`01_` to `05_`) |
| `_templates/` | blank starters for stages, checks, and ADRs |
| `_tools/` | validation scripts (`links.py`, `index.py`) |

## Route by what just happened

| If | Go to | Then stop at |
|---|---|---|
| starting the build | [01_file-infrastructure](stages/01_file-infrastructure/CONTEXT.md) | stage `check.md` says `pass` |
| previous phase passed its check | next numbered folder in `stages/` | that stage's check |
| checking architecture or schema rules | [architecture.md](_shared/architecture.md) or [data-model.md](_shared/data-model.md) | before writing code |
| asked for project status | scan `stages/*/output/` and any `check.md` | report what exists on disk |
| verifying workspace integrity | run `python -I _tools/links.py` | exit code 0 |

## The one rule

Nothing moves to the next phase until the current phase's check passes (`output/check.md` starts with `pass` or human approval is recorded).
