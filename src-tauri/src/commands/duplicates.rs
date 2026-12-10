use tauri::State;

use crate::dedupe::{
    archive_file_to_dir, compare_two_files, run_duplicate_and_version_scan,
    trash_file_with_confirmation, DuplicateGroupDto, DuplicateScanSummary, FileComparisonDto,
};
use crate::error::{AppError, AppResult};
use crate::AppState;

#[tauri::command]
pub async fn run_duplicate_scan(state: State<'_, AppState>) -> AppResult<DuplicateScanSummary> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || run_duplicate_and_version_scan(&db))
        .await
        .map_err(|e| AppError::Internal(format!("Duplicate scan task failed: {e}")))?
}

#[tauri::command]
pub fn list_duplicate_groups(
    state: State<'_, AppState>,
    group_type: Option<String>,
    include_reviewed: Option<bool>,
) -> AppResult<Vec<DuplicateGroupDto>> {
    state
        .db
        .list_duplicate_groups(group_type.as_deref(), include_reviewed.unwrap_or(false))
}

#[tauri::command]
pub fn dismiss_duplicate_group(state: State<'_, AppState>, group_id: i64) -> AppResult<()> {
    state.db.mark_duplicate_group_reviewed(group_id)
}

#[tauri::command]
pub async fn compare_files(
    state: State<'_, AppState>,
    left_file_id: i64,
    right_file_id: i64,
) -> AppResult<FileComparisonDto> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || compare_two_files(&db, left_file_id, right_file_id))
        .await
        .map_err(|e| AppError::Internal(format!("Compare task failed: {e}")))?
}

#[tauri::command]
pub async fn trash_duplicate_file(
    state: State<'_, AppState>,
    file_id: i64,
    confirmed: bool,
) -> AppResult<()> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        trash_file_with_confirmation(&db, file_id, confirmed)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Trash task failed: {e}")))?
}

#[tauri::command]
pub async fn archive_duplicate_file(
    state: State<'_, AppState>,
    file_id: i64,
    archive_dir: String,
    confirmed: bool,
) -> AppResult<String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        archive_file_to_dir(&db, file_id, &archive_dir, confirmed)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Archive task failed: {e}")))?
}
