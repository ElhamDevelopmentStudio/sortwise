# Sortwise — User & System Flows

This document defines the primary end-to-end user journeys, system pipelines, and screen navigation flows for the **Sortwise** MVP.

---

## 1. Screen & Navigation Map

Sortwise uses **4 core primary views**, a persistent/slide-over **File Details Inspector**, and a **Settings** area.

```mermaid
flowchart LR
    DASH["1. Dashboard\n(Global Search, Status, Alerts)"]
    SEARCH["2. Search & Explorer\n(NL Search + Folder/Category Tree)"]
    DUP["3. Duplicates & Versions\n(Exact, Near, Version Diff)"]
    ORG["4. Organization Review\n(Suggestions, Preview, Undo)"]
    DETAIL["File Details Side Panel\n(Preview, Metadata, Tags, Relations)"]
    SET["Settings\n(Folders, AI Provider, Categories)"]

    DASH -->|"Enter query"| SEARCH
    DASH -->|"Click duplicate alert"| DUP
    DASH -->|"Click pending suggestions"| ORG
    DASH -->|"Configure folders / AI"| SET

    SEARCH <-->|"Select file"| DETAIL
    DUP <-->|"Inspect file"| DETAIL
    ORG <-->|"Inspect file"| DETAIL
```

---

## 2. Flow A — First-Time Setup & Initial Indexing

**Goal:** Get the user from first launch to searching their files as quickly as possible, with explicit folder consent and non-blocking background indexing.

```mermaid
flowchart TD
    A["Launch Sortwise"] --> B["Welcome Screen"]
    B --> C["Select Folders to Index\n(Explicit Consent, No Whole-Disk Scan)"]
    C --> D["Configure File Types & Exclusions\n(Sensible Defaults Pre-Selected)"]
    D --> E{"Configure AI Provider Now?"}
    E -- "Yes (DeepSeek / GLM / Custom)" --> F["Enter Endpoint, Model & API Key\n(Saved to OS Keychain)"]
    E -- "Skip for Now (Offline Mode)" --> G["Start Background Indexing"]
    F --> G
    G --> H["Stage 1: Scan Metadata & Compute BLAKE3 Hashes"]
    H --> I["Stage 2: Extract Text (Supported Formats)"]
    I --> J["Stage 3: Build SQLite FTS5 Index\n(Files Immediately Searchable)"]
    J --> K{"AI Provider Configured?"}
    K -- "Yes" --> L["Stage 4: Async AI Analysis & Categorization"]
    K -- "No" --> M["Dashboard Ready (Local Mode)"]
    L --> N["Dashboard Ready (Full AI Mode)"]
```

### Key UX & System Rules
- The user can navigate to the **Dashboard** and start searching as soon as Stage 3 begins—no blocking splash screen.
- Indexing controls (**Pause**, **Resume**, **Cancel**) are always accessible from the status bar and Dashboard.
- Unreadable, password-protected, or unsupported files are logged in the Indexing Status drawer rather than silently skipped.

---

## 3. Flow B — Natural-Language Smart Search

**Goal:** Find a file by describing its contents or purpose, inspect grounded evidence, and open or act on it.

**Example Query:** *"Find the document where I discussed migrating Novelova from polling to SSE."*

```mermaid
flowchart TD
    A["Enter Natural-Language Query\n(Dashboard or Search Bar)"] --> B{"AI Provider Available?"}
    B -- "Yes" --> C["Interpret Search Intent\n(Extract Filters, Concepts & Synonyms)"]
    B -- "No (Offline Fallback)" --> D["Parse Keywords & Explicit Filters"]
    C --> E["Query Filenames, Metadata & SQLite FTS5\n(+ Local Embeddings if Enabled)"]
    D --> E
    E --> F["Retrieve Candidate Passages & Rank Results"]
    F --> G{"AI Provider Available?"}
    G -- "Yes" --> H["Rerank Top Candidates & Generate Match Explanation"]
    G -- "No" --> I["Rank by BM25 Relevance"]
    H --> J["Display Ranked Results with Verbatim Excerpts"]
    I --> J
    J --> K["Apply Optional Filters\n(Type, Folder, Date, Size, Category)"]
    K --> L["Select a Result"]
    L --> M["Inspect File Details Panel\n(Highlighted Evidence, Metadata, Related Files)"]
    M --> N{"User Action"}
    N --> O["Open Original in OS App"]
    N --> P["Reveal in OS File Manager"]
    N --> Q["Move / Rename / Tag"]
```

### Key UX & System Rules
- **Evidence-first ranking:** Documents that actually discuss the target topic outrank documents that merely mention the project name in the title.
- **Zero hallucination:** Every result displays a verbatim excerpt from the file's extracted text.
- **Graceful offline mode:** If the AI API times out or is unconfigured, Sortwise immediately falls back to local FTS5 search and displays a subtle offline indicator.

---

## 4. Flow C — Organization Review, Safe Execution & Undo

**Goal:** Turn AI understanding into clean folder organization without ever surprising the user or risking data loss.

```mermaid
flowchart TD
    A["AI Analyzes Enriched Files"] --> B["Identify Organization Opportunities\n(Move, Rename, Group, Review Obsolete)"]
    B --> C["Deterministic Safety Validation\n(Valid Paths, Within Allowed Roots)"]
    C --> D["Queue Pending Suggestions in Organization Review"]
    D --> E["User Reviews Suggestions\n(Destination + Content-Based Reason)"]
    E --> F{"Decision per Suggestion"}
    F -- "Reject" --> G["Mark Rejected\n(Do Not Re-Suggest Unless File Changes)"]
    F -- "Edit" --> H["User Edits Destination or Filename"]
    F -- "Approve" --> I["Add to Approved Batch"]
    H --> I
    I --> J["Show Pre-Execution Batch Preview\n(All Source -> Target Paths & Conflict Checks)"]
    J --> K{"User Confirms?"}
    K -- "Cancel" --> E
    K -- "Confirm" --> L["Execute Transactional File Operations"]
    L --> M["Verify on Disk & Update SQLite Index"]
    M --> N["Record Batch in Operation History"]
    N --> O{"User Triggers Undo?"}
    O -- "Yes" --> P["Verify Target Hash Unchanged & Restore Original Paths"]
    P --> Q["Update SQLite Index & Mark Undone"]
```

### Key UX & System Rules
- High AI confidence **never** triggers automatic execution.
- If a destination file already exists, the pre-execution preview flags the conflict and blocks overwriting unless the user resolves it (e.g., by renaming).
- Undo validates that files haven't been externally modified or moved before restoring them.

---

## 5. Flow D — Duplicate & Version Detection

**Goal:** Help users identify exact copies, near duplicates, and successive document revisions—and resolve them safely.

```mermaid
flowchart TD
    A["Indexed Files Available"] --> B["Compare BLAKE3 Content Hashes"]
    A --> C["Compare Extracted Text Similarity"]
    B --> D["Group Exact Duplicates\n(100% Identical Content)"]
    C --> E["Identify Near Duplicates\n(High Text Overlap / Format Exports)"]
    C --> F["Identify Version Candidates\n(Similar Stem + Topic + Partial/High Overlap)"]
    D --> G["Present Categorized Groups in Duplicates & Versions View"]
    E --> G
    F --> G
    G --> H["User Selects a Group"]
    H --> I["Open Extracted-Text Comparison View\n(Added, Removed, Modified Sections & Metadata Diff)"]
    I --> J{"Choose Action"}
    J -- "Keep All / Dismiss" --> K["Mark Group Reviewed"]
    J -- "Archive Older Versions" --> L["Select Archive Destination"]
    J -- "Remove Redundant Copy" --> M["Queue Move to OS Trash / Recycle Bin"]
    L --> N["Preview Changes & Confirm"]
    M --> N
    N --> O["Execute Operation, Update Index & Log History"]
```

### Key UX & System Rules
- **Exact duplicates ≠ Versions:** The UI visually separates identical copies from version candidates so users never accidentally trash a newer revision.
- **No permanent deletion:** Removing a file sends it to the **OS Trash / Recycle Bin** only after explicit preview and confirmation.

---

## 6. Flow E — Find and Organize an Unknown File (Daily Workflow)

**Goal:** Illustrate the signature everyday Sortwise loop—finding a forgotten file by memory and putting it where it belongs in seconds.

```mermaid
sequenceDiagram
    actor User
    participant UI as Sortwise UI
    participant Search as Hybrid Search Engine
    participant Ops as File Operations Service
    participant FS as Local Filesystem & Index

    User->>UI: Searches "benchmark PDF about Qwen3-TTS batching and RTF"
    UI->>Search: Execute natural-language query
    Search-->>UI: Returns `download_final_2.pdf` in ~/Downloads with matching excerpt
    User->>UI: Clicks result to open File Details panel
    UI-->>User: Shows excerpt, AI summary, and related files in `Research/TTS`
    User->>UI: Clicks "Move" -> selects `Research/TTS` (and renames to `qwen3_tts_benchmark.pdf`)
    UI-->>User: Displays confirmation preview
    User->>UI: Confirms move & rename
    UI->>Ops: Execute transactional move + rename
    Ops->>FS: Move file on disk, verify, update SQLite index & log undo entry
    FS-->>UI: Index updated immediately
    UI-->>User: Shows success toast with "Undo" button
```

---

## 7. Flow F — Incremental File Watching & Recovery

**Goal:** Keep the index accurate in real time as files change outside Sortwise, without wasting CPU or LLM tokens.

```mermaid
flowchart TD
    A["OS Watcher (notify) Detects Filesystem Event"] --> B{"Event Type"}
    B -- "Deleted" --> C["Mark File Removed in SQLite & Clean FTS5/Groups"]
    B -- "Renamed / Moved Internally" --> D["Update Path in SQLite (Preserve Hash & AI Analysis)"]
    B -- "Created or Modified" --> E["Debounce Event & Compute BLAKE3 Hash"]
    E --> F{"Hash Matches Existing Record?"}
    F -- "Yes (Metadata-Only Touch)" --> G["Update Timestamps Only (Skip Extraction & AI)"]
    F -- "No (New / Changed Content)" --> H["Re-Extract Text & Update FTS5"]
    H --> I["Enqueue Incremental AI Re-Analysis"]
    I --> J{"LLM Request Succeeds?"}
    J -- "Yes" --> K["Update FileAnalysis, Tags & Relationships"]
    J -- "No (API Down / Rate Limited)" --> L["Mark Job Retryable with Backoff\n(File Remains Searchable via FTS5)"]
```

### Key UX & System Rules
- Moving a file outside Sortwise within indexed folders preserves its existing AI analysis and user tags by matching its BLAKE3 hash.
- App restarts automatically resume any `pending` or `retryable` jobs stored in the `IndexJob` table.
