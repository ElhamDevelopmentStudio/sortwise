<div align="center">

<img src="src-tauri/icons/128x128.png" alt="Sortwise" width="88" height="88" />

# Sortwise

**Find any file by what's inside — a local-first intelligent desktop file manager.**

[![CI](https://github.com/ElhamDevelopmentStudio/sortwise/actions/workflows/ci.yml/badge.svg)](https://github.com/ElhamDevelopmentStudio/sortwise/actions/workflows/ci.yml)
[![Release Installers](https://github.com/ElhamDevelopmentStudio/sortwise/actions/workflows/release.yml/badge.svg)](https://github.com/ElhamDevelopmentStudio/sortwise/actions/workflows/release.yml)
[![Latest Release](https://img.shields.io/github/v/release/ElhamDevelopmentStudio/sortwise?display_name=tag&color=2563eb)](https://github.com/ElhamDevelopmentStudio/sortwise/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-slate)](https://github.com/ElhamDevelopmentStudio/sortwise/releases/latest)

[Download Latest Installer](#downloads) · [Watch Walkthrough](#video-walkthrough) · [Feature Tour](#how-it-works) · [Development](#development--release-workflow)

</div>

---

Traditional file managers force you to remember *where* you saved a file and *what* you named it. **Sortwise** indexes only the folders you choose on your machine, extracts text locally with **SQLite FTS5 + BLAKE3**, and lets you search, deduplicate, and organize files with full preview and one-click undo.

- **Find before organize** — natural-language and full-text search with verbatim excerpts and global Quick Search (`Ctrl+Shift+Space`).
- **100% local-first privacy** — scanning, hashing, text extraction, OCR, FTS5 search, and exact duplicate detection run entirely offline.
- **Bring your own AI (optional)** — plug in DeepSeek, OpenAI, GLM, or local Ollama/LM Studio for summaries, semantic reranking, and folder organization.
- **Never surprise the user** — nothing is ever moved, renamed, or deleted silently; every batch shows a preflight preview and supports one-click undo.

---

## Video Walkthrough

<div align="center">

![Sortwise Interactive Walkthrough](docs/assets/sortwise-demo.gif)

**[Download / Watch Full HD Walkthrough (MP4, 1280×820)](docs/assets/sortwise-walkthrough.mp4)**

</div>

---

## Downloads

Direct executable installers are built and published automatically whenever changes are merged into `main`.

<!-- RELEASES:LATEST:START -->
**Latest Release:** [View Latest Release on GitHub](https://github.com/ElhamDevelopmentStudio/sortwise/releases/latest)

> Direct executable installers (`.exe`, `.msi`, `.dmg`, `.AppImage`, `.deb`) are automatically populated here by CI/CD on every merge to `main`.
<!-- RELEASES:LATEST:END -->

<details>
<summary><strong>Older Versions</strong></summary>

<!-- RELEASES:OLDER:START -->
_No older versions yet. Previous releases will automatically appear here when new versions are merged to `main`._
<!-- RELEASES:OLDER:END -->

</details>

---

## How It Works

### 1. Home Dashboard — Everything at a Glance
Pick which folders to index (Sortwise never scans your whole disk). The Dashboard surfaces searchable file counts, recent files, duplicate alerts, and pending organization suggestions — with one-click Dark and Light themes.

![Sortwise Dashboard](docs/assets/screenshots/01-dashboard.png)

<details>
<summary>Preview Light Theme</summary>

![Sortwise Dashboard Light Theme](docs/assets/screenshots/06-dashboard-light.png)

</details>

---

### 2. Natural-Language Search, Inspector & Global Quick Search
Search by topic, content, or filename across PDFs, Markdown, Word docs, spreadsheets, code, and OCR'd images. Click any result to inspect its metadata, AI summary, tags, related files, and extracted text preview in the right-hand panel.

![Search & Explorer with File Details Inspector](docs/assets/screenshots/02-search-explorer.png)

Need a file while working in another app? Press **`Ctrl+Shift+Space`** from anywhere to launch the floating **Quick Search** palette:

<div align="center">
  <img src="docs/assets/screenshots/07-quick-search.png" alt="Sortwise Global Quick Search" width="600" />
</div>

---

### 3. Exact Duplicates & Version Candidates
Sortwise separates **Exact copies** (bit-for-bit BLAKE3 hash matches) from **Versions** and **Similar files** so you never accidentally delete a newer draft. Compare revisions side-by-side and safely archive or send redundant copies to the OS Recycle Bin.

![Duplicates & Versions](docs/assets/screenshots/03-duplicates-versions.png)

---

### 4. AI-Assisted Organization Review & One-Click Undo
Describe how you want a messy folder (like `Downloads`) organized, save reusable **Playbooks**, or let Sortwise auto-suggest destinations based on file contents. Review every proposed move or rename in a grouped tree before anything touches disk — and undo any executed batch in one click.

![Organization Review](docs/assets/screenshots/04-organization-review.png)

---

### 5. Local-First Settings & Flexible AI Providers
Manage indexed folders, exclusion patterns, custom categories, OCR, global shortcuts, and AI providers (DeepSeek, OpenAI, GLM, or local Ollama) with API keys stored securely in your OS keychain.

![Settings & AI Providers](docs/assets/screenshots/05-settings.png)

---

## Development & Release Workflow

Sortwise uses a two-branch workflow:

| Branch | Purpose | Automation |
|---|---|---|
| `dev` | Active day-to-day development | Runs typecheck, frontend build, and Rust tests ([`ci.yml`](.github/workflows/ci.yml)) |
| `main` | Stable releases | Verifies tests, auto-versions, builds Windows/macOS/Linux installers, publishes GitHub Release assets, and updates this README's **Downloads** & **Older Versions** accordion ([`release.yml`](.github/workflows/release.yml)) |

### Run Locally

**Prerequisites:** [Node.js 20+](https://nodejs.org/) and [Rust (stable)](https://rustup.rs/)

```bash
# 1. Switch to dev branch
git checkout dev

# 2. Install frontend dependencies
npm install

# 3. Launch the desktop app in development mode
npm run tauri dev
```

### Build an Installer Locally

```bash
npm run tauri build
```

Built installers are output to `src-tauri/target/release/bundle/`.

---

<div align="center">
  <sub>Built with <a href="https://v2.tauri.app/">Tauri v2</a>, <a href="https://www.rust-lang.org/">Rust</a>, <a href="https://react.dev/">React</a>, and <a href="https://www.sqlite.org/fts5.html">SQLite FTS5</a>.</sub>
</div>
