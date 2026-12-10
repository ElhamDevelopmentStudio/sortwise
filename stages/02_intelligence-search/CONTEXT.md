# 02_intelligence-search - add AI enrichment and hybrid search

One job: add the OpenAI-compatible AI provider layer, async file categorization/tagging, and natural-language hybrid search with verbatim evidence excerpts.

## Inputs
- Working (this run): `../01_file-infrastructure/output/phase1-report.md`
- Working (this run): `../01_file-infrastructure/output/check.md`
- Reference (every run): `../../PRD.md` (FR-04, FR-05, FR-10)
- Reference (every run): `../../flows.md` (Flow B)
- Reference (every run): `../../_shared/architecture.md`
- Reference (every run): `../../_shared/data-model.md`
- Reference (every run): `../../_shared/coding-standards.md`

Do NOT load: stages 03–05 contracts; duplicate detection or organization suggestion specs.

## Process
1. Verify `../01_file-infrastructure/output/check.md` starts with `pass`; if not, stop and report.
2. Implement `ai/` OpenAI-compatible Chat Completions adapter with presets (`deepseek`, `glm`, `openai`, `custom`), retry/backoff, timeout, concurrency limits, and OS Keychain (`keyring`) API key storage.
3. Add `ai_analyze` job handler to generate grounded descriptions, primary category (allowing `Unknown`), project/subject, document type, and tags—keyed by `blake3_hash` so unchanged files are never re-sent.
4. Build `search/` hybrid pipeline: LLM intent & keyword expansion -> SQLite FTS5 + metadata filter retrieval -> LLM reranking & match explanation -> verbatim excerpt extraction. Ensure instant offline fallback to local FTS5 when AI is unavailable.
5. Wire Settings UI (AI provider config + category management), Search & Explorer filters (type, folder, date, size, category, exact vs. semantic), and File Details panel (AI overview + editable user/AI tags).
6. Record provider test notes and sample natural-language query results in `output/phase2-report.md`.

## Outputs
- AI enrichment & hybrid search modules (`src-tauri/src/ai/`, `src-tauri/src/search/`, UI updates)
- `phase2-report.md` -> `output/`
- `check.md` -> `output/`

## Check
Run `cargo test`, `cargo clippy -- -D warnings`, `npm run typecheck`, and `npm run build`, plus tests verifying: (1) Keychain storage (zero plaintext keys in SQLite), (2) `Unknown` category handling, (3) grounded verbatim excerpts on natural-language queries, and (4) full offline FTS5 fallback with AI disabled/unreachable. Write `output/check.md` with first line `pass` or `fail: <why>`.
