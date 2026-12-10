use std::path::Path;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::ai::OpenAiCompatibleClient;
use crate::db::{FileRecord, SavedViewRecord};
use crate::error::{AppError, AppResult};
use crate::scanner::ensure_within_roots;
use crate::search::{
    get_file_details as load_file_details, search_hybrid, DashboardSummaryDto, FileDetailsDto,
    HybridSearchResponse, SearchFilters,
};
use crate::AppState;

#[tauri::command]
pub async fn search_files(
    state: State<'_, AppState>,
    query: String,
    filters: Option<SearchFilters>,
) -> AppResult<HybridSearchResponse> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let f = filters.unwrap_or_default();

    tauri::async_runtime::spawn_blocking(move || {
        let cfg = db.get_provider_config(false)?;
        let api_key = if cfg.id > 0 {
            secrets.get_provider_key(cfg.id).ok().flatten()
        } else {
            secrets.get_api_key().ok().flatten()
        };

        if cfg.enabled {
            let client = OpenAiCompatibleClient::new(cfg, api_key)?;
            search_hybrid(&db, &query, &f, Some(&client))
        } else {
            search_hybrid(&db, &query, &f, None)
        }
    })
    .await
    .map_err(|e| AppError::Internal(format!("Search task failed: {e}")))?
}

#[tauri::command]
pub fn list_files(
    state: State<'_, AppState>,
    folder_id: Option<i64>,
    extension: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> AppResult<Vec<FileRecord>> {
    state.db.list_files(
        folder_id,
        extension.as_deref(),
        limit.unwrap_or(100).clamp(1, 500),
        offset.unwrap_or(0).max(0),
    )
}

#[tauri::command]
pub fn get_file_details(state: State<'_, AppState>, file_id: i64) -> AppResult<FileDetailsDto> {
    load_file_details(&state.db, file_id)?
        .ok_or_else(|| AppError::NotFound(format!("File id {file_id} not found")))
}

#[tauri::command]
pub fn exclude_file(state: State<'_, AppState>, file_id: i64) -> AppResult<()> {
    state.db.exclude_file(file_id)
}

#[tauri::command]
pub fn get_dashboard_summary(state: State<'_, AppState>) -> AppResult<DashboardSummaryDto> {
    let status = state.jobs.status()?;
    let folders = state.db.list_folders()?;
    let duplicate_group_count = state.db.count_unreviewed_duplicate_groups()?;
    let pending_suggestion_count = state.db.count_pending_suggestions()?;
    let recent_files = state.db.list_files(None, None, 10, 0)?;
    let error_records = state.db.list_error_files(20)?;

    Ok(DashboardSummaryDto {
        total_files: status.total_files,
        indexed_files: status.indexed_files,
        metadata_only_files: status.metadata_only_files,
        error_files: status.error_files,
        folder_count: folders.len() as i64,
        duplicate_group_count,
        pending_suggestion_count,
        recent_files,
        error_records,
    })
}

#[tauri::command]
pub fn open_file_in_os(state: State<'_, AppState>, file_id: i64) -> AppResult<()> {
    let file = state
        .db
        .get_file_by_id(file_id)?
        .ok_or_else(|| AppError::NotFound(format!("File id {file_id} not found")))?;
    let roots = state.db.list_folders()?;
    let safe_path = ensure_within_roots(Path::new(&file.path), &roots)?;

    tauri_plugin_opener::open_path(&safe_path, None::<&str>)
        .map_err(|e| AppError::Internal(format!("Failed to open file: {e}")))
}

#[tauri::command]
pub fn reveal_file_in_os(state: State<'_, AppState>, file_id: i64) -> AppResult<()> {
    let file = state
        .db
        .get_file_by_id(file_id)?
        .ok_or_else(|| AppError::NotFound(format!("File id {file_id} not found")))?;
    let roots = state.db.list_folders()?;
    let safe_path = ensure_within_roots(Path::new(&file.path), &roots)?;

    tauri_plugin_opener::reveal_item_in_dir(&safe_path)
        .map_err(|e| AppError::Internal(format!("Failed to reveal file: {e}")))
}

#[tauri::command]
pub fn list_saved_views(state: State<'_, AppState>) -> AppResult<Vec<SavedViewRecord>> {
    state.db.list_saved_views()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn create_saved_view(
    state: State<'_, AppState>,
    name: String,
    query: String,
    folder_id: Option<i64>,
    category: String,
    extension: String,
    date_preset: String,
    min_size_bytes: Option<i64>,
) -> AppResult<Vec<SavedViewRecord>> {
    state.db.create_saved_view(
        &name,
        &query,
        folder_id,
        &category,
        &extension,
        &date_preset,
        min_size_bytes,
    )
}

#[tauri::command]
pub fn delete_saved_view(
    state: State<'_, AppState>,
    view_id: i64,
) -> AppResult<Vec<SavedViewRecord>> {
    state.db.delete_saved_view(view_id)
}

#[tauri::command]
pub fn batch_add_tag(
    state: State<'_, AppState>,
    file_ids: Vec<i64>,
    tag: String,
) -> AppResult<usize> {
    let clean = tag.trim();
    if clean.is_empty() {
        return Ok(0);
    }
    let mut count = 0usize;
    for fid in file_ids {
        state.db.add_file_tag(fid, clean, "user")?;
        count += 1;
    }
    Ok(count)
}

#[tauri::command]
pub fn batch_exclude_files(state: State<'_, AppState>, file_ids: Vec<i64>) -> AppResult<usize> {
    let mut count = 0usize;
    for fid in file_ids {
        state.db.exclude_file(fid)?;
        count += 1;
    }
    Ok(count)
}

#[tauri::command]
pub fn focus_main_file(app: AppHandle, file_id: i64) -> AppResult<()> {
    if let Some(qs) = app.get_webview_window("quicksearch") {
        let _ = qs.hide();
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
        let _ = main.emit("app:focus_file", file_id);
    }
    Ok(())
}
