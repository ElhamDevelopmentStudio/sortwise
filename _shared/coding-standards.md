# Sortwise Coding & Safety Standards

Engineering rules applied across every build phase. Architecture lives in [architecture.md](architecture.md); schema lives in [data-model.md](data-model.md).

## 1. Rust Backend Standards (`src-tauri/`)
- **Error handling:** Use `thiserror` for typed domain errors (`AppError`) serialized cleanly across Tauri IPC (`serde::Serialize`). Never `.unwrap()` or `.expect()` on filesystem, SQLite, or network I/O in production paths.
- **Thin IPC commands:** `commands/*.rs` validate input, call domain services, and return DTOs. Keep SQL, parsing, and filesystem logic inside dedicated service modules.
- **Non-blocking I/O:** Run scanning, hashing, text extraction, and LLM requests on background Tokio tasks / worker threads so the Tauri event loop and UI remain responsive.
- **Deterministic path validation:** Canonicalize paths and verify every operation stays within an enabled `folders.path` root before touching disk. Reject path traversal (`..`) and cross-root escapes.
- **SQLite discipline:** Use parameterized queries exclusively; wrap multi-table updates (e.g., file move + FTS5 update + operation history) in explicit SQLite transactions.

## 2. Frontend Standards (`src/`)
- **Strict TypeScript:** `strict: true`, no `any`. Mirror every Rust IPC payload in `src/types/`.
- **Single IPC layer:** All `invoke(...)` and `listen(...)` calls live in `src/hooks/` or `src/api/`, never scattered inside presentation components.
- **Search-first UI:** Keep the Dashboard uncluttered—global search bar is the primary focal point. File Details stays a slide-over/right inspector panel, not a separate route.
- **Honest AI presentation:** Always display verbatim text excerpts for search hits; label AI relationships and version candidates explicitly as *suggested*; allow `Unknown` categories cleanly.

## 3. AI Provider & Prompt Safety
- **Grounded prompts:** Instruct the LLM to return structured JSON and explicitly permit `"category": "Unknown"` when text is insufficient. Never ask the LLM to invent file contents.
- **Bounded payloads:** Truncate/sample extracted text before sending to the LLM (e.g., first ~6k–8k chars + headings) so large files never blow context limits or stall indexing.
- **Resilient execution:** Implement exponential backoff on HTTP 429/5xx, respect `timeout_secs` and `max_concurrency`, and mark failed jobs `retryable` without blocking local search.
- **Keychain only:** Read/write API keys via `keyring`. Never log API keys or write them to SQLite or frontend localStorage.

## 4. Verification & Check Standard
Every stage in `stages/` ends at a concrete check recorded in `stages/<stage>/output/check.md` (first line `pass` or `fail: <reason>`):
- Rust: `cargo test` and `cargo clippy -- -D warnings` pass with zero warnings.
- Frontend: `npm run typecheck` and `npm run build` succeed cleanly.
- Functional acceptance: stage-specific tests verify the phase's PRD acceptance criteria against real fixture files (including offline mode and crash/resume where applicable).
