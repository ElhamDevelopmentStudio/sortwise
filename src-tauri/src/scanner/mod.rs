use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};
use globset::{Glob, GlobSet, GlobSetBuilder};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use walkdir::WalkDir;

use crate::db::{Database, FolderRecord};
use crate::error::{AppError, AppResult};

pub fn default_exclude_patterns() -> Vec<String> {
    vec![
        ".git".to_string(),
        "node_modules".to_string(),
        "target".to_string(),
        "*.tmp".to_string(),
        "~$*".to_string(),
        ".DS_Store".to_string(),
        "Thumbs.db".to_string(),
    ]
}

/// Canonicalizes a path and strips the Windows `\\?\` verbatim prefix for clean display & consistent DB keys.
pub fn canonicalize_clean(path: &Path) -> AppResult<PathBuf> {
    let canon = std::fs::canonicalize(path)
        .map_err(|e| AppError::InvalidPath(format!("{}: {}", path.display(), e)))?;
    let s = canon.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        Ok(PathBuf::from(stripped))
    } else {
        Ok(canon)
    }
}

/// Enforces the strict folder sandbox invariant: path must resolve inside one of the enabled root folders.
pub fn ensure_within_roots(path: &Path, roots: &[FolderRecord]) -> AppResult<PathBuf> {
    let target = canonicalize_clean(path)?;
    for root in roots.iter().filter(|r| r.enabled) {
        let root_path = PathBuf::from(&root.path);
        if target.starts_with(&root_path) {
            return Ok(target);
        }
    }
    Err(AppError::OutsideSandbox(target.display().to_string()))
}

/// Computes a streaming BLAKE3 hex hash using a 64KB buffer so large files never spike memory.
pub fn hash_file_blake3(path: &Path) -> AppResult<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub fn build_exclusion_matcher(patterns: &[String]) -> GlobSet {
    let mut builder = GlobSetBuilder::new();
    for pat in patterns {
        let trimmed = pat.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(g) = Glob::new(trimmed) {
            builder.add(g);
        }
        // Also match directory/filename anywhere in the relative tree
        let wrapped = format!("**/{trimmed}");
        if let Ok(g) = Glob::new(&wrapped) {
            builder.add(g);
        }
        let nested = format!("**/{trimmed}/**");
        if let Ok(g) = Glob::new(&nested) {
            builder.add(g);
        }
    }
    builder.build().unwrap_or_else(|_| GlobSet::empty())
}

fn system_time_to_rfc3339(t: SystemTime) -> String {
    let dt: DateTime<Utc> = t.into();
    dt.to_rfc3339()
}

pub fn index_single_path(db: &Database, folder: &FolderRecord, path: &Path) -> AppResult<Option<i64>> {
    if !path.is_file() {
        return Ok(None);
    }
    let root = Path::new(&folder.path);
    let canon = match canonicalize_clean(path) {
        Ok(c) => c,
        Err(_) => return Ok(None),
    };
    if !canon.starts_with(root) {
        return Ok(None);
    }

    let matcher = build_exclusion_matcher(&folder.exclude_patterns);
    if let Ok(rel) = canon.strip_prefix(root) {
        if matcher.is_match(rel) {
            return Ok(None);
        }
    }

    let meta = std::fs::metadata(&canon)?;
    let size_bytes = meta.len() as i64;
    let modified_at = meta
        .modified()
        .map(system_time_to_rfc3339)
        .unwrap_or_else(|_| Utc::now().to_rfc3339());
    let created_at = meta.created().ok().map(system_time_to_rfc3339);

    let filename = canon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let extension = canon
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mime_type = mime_guess::from_path(&canon)
        .first()
        .map(|m| m.essence_str().to_string());

    let hash = hash_file_blake3(&canon)?;
    let path_str = canon.to_string_lossy().to_string();

    let (file_id, needs_extract) = db.upsert_discovered_file(
        folder.id,
        &path_str,
        &filename,
        &extension,
        size_bytes,
        mime_type.as_deref(),
        created_at.as_deref(),
        &modified_at,
        &hash,
    )?;

    if needs_extract {
        db.enqueue_job("extract_file", Some(file_id))?;
    }

    Ok(Some(file_id))
}

#[derive(Debug, Default)]
pub struct ScanReport {
    pub discovered: usize,
    pub enqueued_extract: usize,
    pub removed: usize,
}

/// Recursively scans a single enabled folder, hashing files and enqueueing extraction for new/changed ones.
pub fn scan_folder(db: &Database, folder: &FolderRecord) -> AppResult<ScanReport> {
    let root = Path::new(&folder.path);
    if !root.exists() || !root.is_dir() {
        return Err(AppError::InvalidPath(format!(
            "Folder does not exist or is not a directory: {}",
            folder.path
        )));
    }

    let matcher = build_exclusion_matcher(&folder.exclude_patterns);
    let mut present_paths = Vec::new();
    let mut report = ScanReport::default();

    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            if let Ok(rel) = e.path().strip_prefix(root) {
                !matcher.is_match(rel)
            } else {
                true
            }
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let canon = match canonicalize_clean(entry.path()) {
            Ok(c) => c,
            Err(_) => continue,
        };
        if !canon.starts_with(root) {
            continue;
        }
        let path_str = canon.to_string_lossy().to_string();
        present_paths.push(path_str.clone());
        report.discovered += 1;

        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let size_bytes = meta.len() as i64;
        let modified_at = meta
            .modified()
            .map(system_time_to_rfc3339)
            .unwrap_or_else(|_| Utc::now().to_rfc3339());
        let created_at = meta.created().ok().map(system_time_to_rfc3339);
        let filename = canon
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let extension = canon
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let mime_type = mime_guess::from_path(&canon)
            .first()
            .map(|m| m.essence_str().to_string());

        let hash = match hash_file_blake3(&canon) {
            Ok(h) => h,
            Err(_) => continue,
        };

        let (file_id, needs_extract) = db.upsert_discovered_file(
            folder.id,
            &path_str,
            &filename,
            &extension,
            size_bytes,
            mime_type.as_deref(),
            created_at.as_deref(),
            &modified_at,
            &hash,
        )?;

        if needs_extract {
            db.enqueue_job("extract_file", Some(file_id))?;
            report.enqueued_extract += 1;
        }
    }

    report.removed = db.remove_missing_files_in_folder(folder.id, &present_paths)?;
    db.mark_folder_scanned(folder.id)?;
    Ok(report)
}

/// OS filesystem watcher keeping indexed folders synchronized incrementally.
pub struct FolderWatcher {
    watcher: Arc<Mutex<RecommendedWatcher>>,
}

impl FolderWatcher {
    pub fn new(db: Database) -> AppResult<Self> {
        let debounce_map: Arc<Mutex<HashMap<PathBuf, Instant>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                handle_fs_event(&db, &debounce_map, event);
            }
        })
        .map_err(|e| AppError::Watcher(e.to_string()))?;

        Ok(Self {
            watcher: Arc::new(Mutex::new(watcher)),
        })
    }

    pub fn watch_folder(&self, path: &Path) -> AppResult<()> {
        let mut guard = self
            .watcher
            .lock()
            .map_err(|_| AppError::Internal("Watcher mutex poisoned".to_string()))?;
        guard
            .watch(path, RecursiveMode::Recursive)
            .map_err(|e| AppError::Watcher(e.to_string()))
    }

    pub fn unwatch_folder(&self, path: &Path) -> AppResult<()> {
        let mut guard = self
            .watcher
            .lock()
            .map_err(|_| AppError::Internal("Watcher mutex poisoned".to_string()))?;
        let _ = guard.unwatch(path);
        Ok(())
    }
}

const WATCHER_DEBOUNCE_MS: u64 = 300;

fn handle_fs_event(db: &Database, debounce: &Arc<Mutex<HashMap<PathBuf, Instant>>>, event: Event) {
    let folders = match db.list_folders() {
        Ok(f) => f,
        Err(_) => return,
    };

    for path in event.paths {
        match event.kind {
            EventKind::Remove(_) => {
                let s = path.to_string_lossy();
                let cleaned = s.strip_prefix(r"\\?\").unwrap_or(&s);
                let _ = db.delete_file_by_path(cleaned);
            }
            EventKind::Create(_) | EventKind::Modify(_) => {
                if !path.is_file() {
                    continue;
                }
                // Debounce rapid duplicate OS events (watcher storms) per path
                if let Ok(mut map) = debounce.lock() {
                    let now = Instant::now();
                    if let Some(prev) = map.get(&path) {
                        if now.duration_since(*prev) < Duration::from_millis(WATCHER_DEBOUNCE_MS) {
                            continue;
                        }
                    }
                    map.insert(path.clone(), now);
                    if map.len() > 2048 {
                        map.retain(|_, t| now.duration_since(*t) < Duration::from_secs(5));
                    }
                }
                if let Ok(canon) = canonicalize_clean(&path) {
                    if let Some(folder) = folders
                        .iter()
                        .find(|f| f.enabled && canon.starts_with(Path::new(&f.path)))
                    {
                        let _ = index_single_path(db, folder, &canon);
                    }
                }
            }
            _ => {}
        }
    }
}
