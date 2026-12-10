use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::ai::{
    discover_local_models as ai_discover_local_models, LlmProvider, OpenAiCompatibleClient,
    ProviderConfigRecord, ProvidersOverviewDto,
};
use crate::db::{CategoryRecord, TagRecord};
use crate::error::{AppError, AppResult};
use crate::extractor::ocr::default_ocr_engine;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct SaveProviderInput {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub preset: String,
    pub base_url: String,
    pub model_name: String,
    pub timeout_secs: i64,
    pub max_concurrency: i64,
    pub enabled: bool,
    pub api_key: Option<String>,
}

fn load_providers_overview(state: &State<'_, AppState>) -> AppResult<ProvidersOverviewDto> {
    let ai_enabled = state.db.is_ai_enabled()?;
    let mut providers = state.db.list_providers()?;
    for p in &mut providers {
        p.has_api_key = state.secrets.get_provider_key(p.id).ok().flatten().is_some();
    }
    Ok(ProvidersOverviewDto {
        ai_enabled,
        providers,
    })
}

#[tauri::command]
pub fn list_providers_overview(state: State<'_, AppState>) -> AppResult<ProvidersOverviewDto> {
    load_providers_overview(&state)
}

#[tauri::command]
pub fn set_ai_enabled(state: State<'_, AppState>, enabled: bool) -> AppResult<ProvidersOverviewDto> {
    state.db.set_ai_enabled(enabled)?;
    if enabled {
        let _ = state.db.enqueue_pending_ai_jobs();
        state.jobs.notify_new_work();
    }
    load_providers_overview(&state)
}

#[tauri::command]
pub fn upsert_provider(
    state: State<'_, AppState>,
    input: SaveProviderInput,
) -> AppResult<ProvidersOverviewDto> {
    let display_name = input
        .name
        .unwrap_or_default()
        .trim()
        .to_string();

    let saved = if let Some(existing_id) = input.id.filter(|&id| id > 0) {
        let cfg = ProviderConfigRecord {
            id: existing_id,
            name: display_name,
            preset: input.preset,
            base_url: input.base_url,
            model_name: input.model_name,
            timeout_secs: input.timeout_secs,
            max_concurrency: input.max_concurrency,
            enabled: input.enabled,
            has_api_key: false,
        };
        state.db.update_provider(&cfg)?
    } else {
        let cfg = ProviderConfigRecord {
            id: 0,
            name: display_name,
            preset: input.preset,
            base_url: input.base_url,
            model_name: input.model_name,
            timeout_secs: input.timeout_secs,
            max_concurrency: input.max_concurrency,
            enabled: input.enabled,
            has_api_key: false,
        };
        state.db.create_provider(&cfg, input.enabled)?
    };

    if let Some(ref key) = input.api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            state.secrets.set_provider_key(saved.id, trimmed)?;
        }
    }

    if state.db.is_ai_enabled()? && saved.enabled {
        let _ = state.db.enqueue_pending_ai_jobs();
        state.jobs.notify_new_work();
    }

    load_providers_overview(&state)
}

#[tauri::command]
pub fn set_active_provider(
    state: State<'_, AppState>,
    provider_id: i64,
) -> AppResult<ProvidersOverviewDto> {
    state.db.set_active_provider(provider_id)?;
    if state.db.is_ai_enabled()? {
        let _ = state.db.enqueue_pending_ai_jobs();
        state.jobs.notify_new_work();
    }
    load_providers_overview(&state)
}

#[tauri::command]
pub fn delete_provider(
    state: State<'_, AppState>,
    provider_id: i64,
) -> AppResult<ProvidersOverviewDto> {
    let _ = state.secrets.delete_provider_key(provider_id);
    state.db.delete_provider(provider_id)?;
    load_providers_overview(&state)
}

#[tauri::command]
pub fn delete_provider_key(
    state: State<'_, AppState>,
    provider_id: i64,
) -> AppResult<ProvidersOverviewDto> {
    state.secrets.delete_provider_key(provider_id)?;
    load_providers_overview(&state)
}

#[tauri::command]
pub fn get_provider_config(state: State<'_, AppState>) -> AppResult<ProviderConfigRecord> {
    let cfg = state.db.get_provider_config(false)?;
    let has_key = if cfg.id > 0 {
        state.secrets.get_provider_key(cfg.id).ok().flatten().is_some()
    } else {
        state.secrets.get_api_key().ok().flatten().is_some()
    };
    Ok(ProviderConfigRecord {
        has_api_key: has_key,
        ..cfg
    })
}

#[tauri::command]
pub fn save_provider_config(
    state: State<'_, AppState>,
    input: SaveProviderInput,
) -> AppResult<ProviderConfigRecord> {
    let _ = upsert_provider(state.clone(), input)?;
    get_provider_config(state)
}

#[tauri::command]
pub fn delete_provider_api_key(state: State<'_, AppState>) -> AppResult<ProviderConfigRecord> {
    let cfg = state.db.get_provider_config(false)?;
    if cfg.id > 0 {
        state.secrets.delete_provider_key(cfg.id)?;
    }
    state.secrets.delete_api_key()?;
    state.db.get_provider_config(false)
}

#[tauri::command]
pub async fn test_ai_connection(
    state: State<'_, AppState>,
    input: Option<SaveProviderInput>,
) -> AppResult<String> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (cfg, api_key) = if let Some(inp) = input {
            let stored_key = if let Some(pid) = inp.id.filter(|&id| id > 0) {
                secrets.get_provider_key(pid).ok().flatten()
            } else {
                None
            };
            let key = inp
                .api_key
                .filter(|k| !k.trim().is_empty())
                .or(stored_key);
            let cfg = ProviderConfigRecord {
                id: inp.id.unwrap_or(0),
                name: inp.name.unwrap_or_default(),
                preset: inp.preset,
                base_url: inp.base_url,
                model_name: inp.model_name,
                timeout_secs: inp.timeout_secs,
                max_concurrency: inp.max_concurrency,
                enabled: inp.enabled,
                has_api_key: key.is_some(),
            };
            (cfg, key)
        } else {
            let cfg = db.get_provider_config(false)?;
            let key = if cfg.id > 0 {
                secrets.get_provider_key(cfg.id).ok().flatten()
            } else {
                secrets.get_api_key().ok().flatten()
            };
            (cfg, key)
        };
        let client = OpenAiCompatibleClient::new(cfg, api_key)?;
        client.test_connection()
    })
    .await
    .map_err(|e| AppError::Internal(format!("Connection test task failed: {e}")))?
}

#[tauri::command]
pub fn trigger_ai_enrichment(state: State<'_, AppState>) -> AppResult<usize> {
    let count = state.db.enqueue_pending_ai_jobs()?;
    state.jobs.notify_new_work();
    Ok(count)
}

#[tauri::command]
pub async fn analyze_single_file(state: State<'_, AppState>, file_id: i64) -> AppResult<()> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let cfg = db.get_provider_config(false)?;
        if !cfg.enabled {
            return Err(AppError::InvalidPath(
                "Enable an AI provider in Settings to analyze files.".to_string(),
            ));
        }
        let file = db
            .get_file_by_id(file_id)?
            .ok_or_else(|| AppError::NotFound(format!("File {file_id} not found")))?;
        let chunks = db.get_extracted_chunks(file.id, 3)?;
        let sample = chunks
            .into_iter()
            .map(|c| c.content_text)
            .collect::<Vec<_>>()
            .join("\n");
        let categories: Vec<String> = db
            .list_categories()?
            .into_iter()
            .map(|c| c.name)
            .collect();
        let api_key = if cfg.id > 0 {
            secrets.get_provider_key(cfg.id).ok().flatten()
        } else {
            secrets.get_api_key().ok().flatten()
        };
        let client = OpenAiCompatibleClient::new(cfg.clone(), api_key)?;
        let result = client.analyze_file(&file.filename, &file.extension, &sample, &categories)?;
        db.save_file_analysis_and_tags(file.id, &file.blake3_hash, &cfg.model_name, &result)?;
        Ok(())
    })
    .await
    .map_err(|e| AppError::Internal(format!("Analysis task failed: {e}")))?
}

#[tauri::command]
pub fn list_categories(state: State<'_, AppState>) -> AppResult<Vec<CategoryRecord>> {
    state.db.list_categories()
}

#[tauri::command]
pub fn add_category(state: State<'_, AppState>, name: String) -> AppResult<CategoryRecord> {
    state.db.add_category(&name)
}

#[tauri::command]
pub fn delete_category(state: State<'_, AppState>, category_id: i64) -> AppResult<()> {
    state.db.delete_category(category_id)
}

#[tauri::command]
pub fn add_file_tag(
    state: State<'_, AppState>,
    file_id: i64,
    tag_name: String,
) -> AppResult<Vec<TagRecord>> {
    state.db.add_file_tag(file_id, &tag_name, "user")
}

#[tauri::command]
pub fn remove_file_tag(
    state: State<'_, AppState>,
    file_id: i64,
    tag_name: String,
) -> AppResult<Vec<TagRecord>> {
    state.db.remove_file_tag(file_id, &tag_name)
}

#[tauri::command]
pub async fn discover_local_models(base_url: String) -> AppResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || ai_discover_local_models(&base_url))
        .await
        .map_err(|e| AppError::Internal(format!("Model discovery task failed: {e}")))?
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrSettingsDto {
    pub enabled: bool,
    pub available: bool,
}

#[tauri::command]
pub fn get_ocr_settings(state: State<'_, AppState>) -> AppResult<OcrSettingsDto> {
    let enabled = state
        .db
        .get_app_setting("ocr_enabled")?
        .map(|v| v == "true")
        .unwrap_or(false);
    let available = default_ocr_engine().is_available();
    Ok(OcrSettingsDto { enabled, available })
}

#[tauri::command]
pub fn set_ocr_enabled(state: State<'_, AppState>, enabled: bool) -> AppResult<OcrSettingsDto> {
    state
        .db
        .set_app_setting("ocr_enabled", Some(if enabled { "true" } else { "false" }))?;
    let available = default_ocr_engine().is_available();
    Ok(OcrSettingsDto { enabled, available })
}

pub fn toggle_quicksearch_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("quicksearch") {
        let is_vis = win.is_visible().unwrap_or(false);
        if is_vis {
            let _ = win.hide();
        } else {
            let _ = win.center();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

pub fn apply_global_shortcut_binding(app: &AppHandle, shortcut: Option<&str>) -> AppResult<()> {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    if let Some(raw) = shortcut {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let handle = app.clone();
            manager
                .on_shortcut(trimmed, move |_app, _sc, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_quicksearch_window(&handle);
                    }
                })
                .map_err(|e| {
                    AppError::InvalidPath(format!(
                        "Could not register shortcut '{trimmed}' (it may be reserved by another app): {e}"
                    ))
                })?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn get_global_shortcut(state: State<'_, AppState>) -> AppResult<Option<String>> {
    state.db.get_app_setting("global_shortcut")
}

#[tauri::command]
pub fn set_global_shortcut(
    app: AppHandle,
    state: State<'_, AppState>,
    shortcut: Option<String>,
) -> AppResult<Option<String>> {
    let cleaned = shortcut
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    apply_global_shortcut_binding(&app, cleaned.as_deref())?;
    state
        .db
        .set_app_setting("global_shortcut", cleaned.as_deref())?;
    Ok(cleaned)
}
