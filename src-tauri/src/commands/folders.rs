use std::path::Path;

use tauri::State;

use crate::db::{FolderRecord, IndexingStatusSummary};
use crate::error::{AppError, AppResult};
use crate::scanner::{canonicalize_clean, default_exclude_patterns};
use crate::AppState;

#[tauri::command]
pub fn list_folders(state: State<'_, AppState>) -> AppResult<Vec<FolderRecord>> {
    state.db.list_folders()
}

#[tauri::command]
pub fn add_folder(
    state: State<'_, AppState>,
    path: String,
    exclude_patterns: Option<Vec<String>>,
) -> AppResult<FolderRecord> {
    let raw_path = Path::new(&path);
    if !raw_path.exists() || !raw_path.is_dir() {
        return Err(AppError::InvalidPath(format!(
            "Selected path is not an existing directory: {path}"
        )));
    }
    let canon = canonicalize_clean(raw_path)?;
    let patterns = exclude_patterns.unwrap_or_else(default_exclude_patterns);
    let folder = state
        .db
        .add_folder(&canon.to_string_lossy(), &patterns)?;

    let _ = state.watcher.watch_folder(&canon);
    state.db.enqueue_job("scan_folder", Some(folder.id))?;
    state.jobs.notify_new_work();

    Ok(folder)
}

#[tauri::command]
pub fn remove_folder(state: State<'_, AppState>, folder_id: i64) -> AppResult<()> {
    if let Some(folder) = state.db.get_folder(folder_id)? {
        let _ = state.watcher.unwatch_folder(Path::new(&folder.path));
    }
    state.db.remove_folder(folder_id)
}

#[tauri::command]
pub fn update_folder_exclusions(
    state: State<'_, AppState>,
    folder_id: i64,
    patterns: Vec<String>,
) -> AppResult<()> {
    state.db.update_folder_exclusions(folder_id, &patterns)?;
    state.db.enqueue_job("scan_folder", Some(folder_id))?;
    state.jobs.notify_new_work();
    Ok(())
}

#[tauri::command]
pub fn trigger_rescan(state: State<'_, AppState>, folder_id: Option<i64>) -> AppResult<()> {
    if let Some(fid) = folder_id {
        state.db.enqueue_job("scan_folder", Some(fid))?;
    } else {
        for f in state.db.list_folders()? {
            if f.enabled {
                state.db.enqueue_job("scan_folder", Some(f.id))?;
            }
        }
    }
    state.jobs.notify_new_work();
    Ok(())
}

#[tauri::command]
pub fn pause_indexing(state: State<'_, AppState>) -> AppResult<IndexingStatusSummary> {
    state.jobs.pause();
    state.jobs.status()
}

#[tauri::command]
pub fn resume_indexing(state: State<'_, AppState>) -> AppResult<IndexingStatusSummary> {
    state.jobs.resume();
    state.jobs.status()
}

#[tauri::command]
pub fn cancel_indexing(state: State<'_, AppState>) -> AppResult<IndexingStatusSummary> {
    state.jobs.cancel_pending()?;
    state.jobs.status()
}

#[tauri::command]
pub fn get_indexing_status(state: State<'_, AppState>) -> AppResult<IndexingStatusSummary> {
    state.jobs.status()
}
