use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::ai::{LlmProvider, OpenAiCompatibleClient};
use crate::db::{FolderAliasRecord, PlaybookRecord};
use crate::error::{AppError, AppResult};
use crate::ops::{
    execute_batch_with_options, generate_organization_suggestions,
    generate_suggestions_by_instruction, preflight_operations, undo_batch, ConflictStrategy,
    ExecutedBatchResult, OperationBatchDto, OrganizationRunSnapshot, OrganizationSuggestionDto,
    PreflightReport, ProposedOperation,
};
use crate::AppState;

#[tauri::command]
pub async fn generate_suggestions(state: State<'_, AppState>) -> AppResult<usize> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || generate_organization_suggestions(&db))
        .await
        .map_err(|e| AppError::Internal(format!("Suggestion task failed: {e}")))?
}

#[tauri::command]
pub async fn plan_folder_by_instruction(
    state: State<'_, AppState>,
    folder_id: i64,
    instruction: String,
) -> AppResult<usize> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let cfg = db.get_provider_config(false)?;
        if !cfg.enabled {
            return Err(AppError::InvalidPath(
                "Enable an AI provider in Settings to plan organization from custom instructions."
                    .to_string(),
            ));
        }
        let api_key = if cfg.id > 0 {
            secrets.get_provider_key(cfg.id).ok().flatten()
        } else {
            secrets.get_api_key().ok().flatten()
        };
        let client = OpenAiCompatibleClient::new(cfg, api_key)?;
        generate_suggestions_by_instruction(&db, folder_id, &instruction, &client)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Planning task failed: {e}")))?
}

#[tauri::command]
pub async fn start_organization_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_id: i64,
    instruction: String,
) -> AppResult<OrganizationRunSnapshot> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let org_runs = state.org_runs.clone();

    let (client, max_concurrency) = tauri::async_runtime::spawn_blocking(move || {
        let cfg = db.get_provider_config(false)?;
        if !cfg.enabled {
            return Err(AppError::InvalidPath(
                "Enable an AI provider in Settings to organize files with AI.".to_string(),
            ));
        }
        let max_conc = cfg.max_concurrency.max(1) as usize;
        let api_key = if cfg.id > 0 {
            secrets.get_provider_key(cfg.id).ok().flatten()
        } else {
            secrets.get_api_key().ok().flatten()
        };
        let client = OpenAiCompatibleClient::new(cfg, api_key)?;
        Ok::<(Arc<dyn LlmProvider>, usize), AppError>((Arc::new(client), max_conc))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Failed to initialize AI provider: {e}")))??;

    org_runs.start_instruction_run(
        app,
        state.db.clone(),
        client,
        max_concurrency,
        folder_id,
        instruction,
    )
}

#[tauri::command]
pub async fn start_organization_refinement(
    app: AppHandle,
    state: State<'_, AppState>,
    instruction: String,
) -> AppResult<OrganizationRunSnapshot> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let org_runs = state.org_runs.clone();

    let (client, max_concurrency) = tauri::async_runtime::spawn_blocking(move || {
        let cfg = db.get_provider_config(false)?;
        if !cfg.enabled {
            return Err(AppError::InvalidPath(
                "Enable an AI provider in Settings to refine plans with AI.".to_string(),
            ));
        }
        let max_conc = cfg.max_concurrency.max(1) as usize;
        let api_key = if cfg.id > 0 {
            secrets.get_provider_key(cfg.id).ok().flatten()
        } else {
            secrets.get_api_key().ok().flatten()
        };
        let client = OpenAiCompatibleClient::new(cfg, api_key)?;
        Ok::<(Arc<dyn LlmProvider>, usize), AppError>((Arc::new(client), max_conc))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Failed to initialize AI provider: {e}")))??;

    org_runs.start_refinement_run(
        app,
        state.db.clone(),
        client,
        max_concurrency,
        instruction,
    )
}

#[tauri::command]
pub async fn start_rename_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_id: i64,
    instruction: String,
    only_new_since: Option<String>,
) -> AppResult<OrganizationRunSnapshot> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let org_runs = state.org_runs.clone();

    let (client, max_concurrency) = tauri::async_runtime::spawn_blocking(move || {
        let cfg = db.get_provider_config(false)?;
        if !cfg.enabled {
            return Err(AppError::InvalidPath(
                "Enable an AI provider in Settings to rename files with AI.".to_string(),
            ));
        }
        let max_conc = cfg.max_concurrency.max(1) as usize;
        let api_key = if cfg.id > 0 {
            secrets.get_provider_key(cfg.id).ok().flatten()
        } else {
            secrets.get_api_key().ok().flatten()
        };
        let client = OpenAiCompatibleClient::new(cfg, api_key)?;
        Ok::<(Arc<dyn LlmProvider>, usize), AppError>((Arc::new(client), max_conc))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Failed to initialize AI provider: {e}")))??;

    org_runs.start_rename_run(
        app,
        state.db.clone(),
        client,
        max_concurrency,
        folder_id,
        instruction,
        only_new_since,
    )
}

#[tauri::command]
pub fn list_playbooks(
    state: State<'_, AppState>,
    folder_id: Option<i64>,
) -> AppResult<Vec<PlaybookRecord>> {
    state.db.list_playbooks(folder_id)
}

#[tauri::command]
pub fn save_playbook(
    state: State<'_, AppState>,
    folder_id: i64,
    name: String,
    mode: String,
    instruction: String,
) -> AppResult<PlaybookRecord> {
    state.db.create_playbook(folder_id, &name, &mode, &instruction)
}

#[tauri::command]
pub fn delete_playbook(state: State<'_, AppState>, playbook_id: i64) -> AppResult<()> {
    state.db.delete_playbook(playbook_id)
}

#[tauri::command]
pub async fn run_playbook(
    app: AppHandle,
    state: State<'_, AppState>,
    playbook_id: i64,
    only_new: bool,
) -> AppResult<OrganizationRunSnapshot> {
    let pb = state
        .db
        .get_playbook(playbook_id)?
        .ok_or_else(|| AppError::NotFound(format!("Playbook {playbook_id} not found")))?;
    let since = if only_new { pb.last_run_at.clone() } else { None };
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let org_runs = state.org_runs.clone();

    let (client, max_concurrency) = tauri::async_runtime::spawn_blocking(move || {
        let cfg = db.get_provider_config(false)?;
        if !cfg.enabled {
            return Err(AppError::InvalidPath(
                "Enable an AI provider in Settings to run AI playbooks.".to_string(),
            ));
        }
        let max_conc = cfg.max_concurrency.max(1) as usize;
        let api_key = if cfg.id > 0 {
            secrets.get_provider_key(cfg.id).ok().flatten()
        } else {
            secrets.get_api_key().ok().flatten()
        };
        let client = OpenAiCompatibleClient::new(cfg, api_key)?;
        Ok::<(Arc<dyn LlmProvider>, usize), AppError>((Arc::new(client), max_conc))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Failed to initialize AI provider: {e}")))??;

    state.db.touch_playbook_last_run(playbook_id)?;

    if pb.mode == "rename" {
        org_runs.start_rename_run(
            app,
            state.db.clone(),
            client,
            max_concurrency,
            pb.folder_id,
            pb.instruction,
            since,
        )
    } else {
        org_runs.start_instruction_run_with_options(
            app,
            state.db.clone(),
            client,
            max_concurrency,
            pb.folder_id,
            pb.instruction,
            since,
        )
    }
}

#[tauri::command]
pub fn list_folder_aliases(
    state: State<'_, AppState>,
    folder_id: i64,
) -> AppResult<Vec<FolderAliasRecord>> {
    state.db.list_folder_aliases(folder_id)
}

#[tauri::command]
pub fn save_folder_alias(
    state: State<'_, AppState>,
    folder_id: i64,
    alias_term: String,
    canonical_name: String,
) -> AppResult<Vec<FolderAliasRecord>> {
    state
        .db
        .upsert_folder_alias(folder_id, &alias_term, &canonical_name)
}

#[tauri::command]
pub fn delete_folder_alias(state: State<'_, AppState>, alias_id: i64) -> AppResult<()> {
    state.db.delete_folder_alias(alias_id)
}

#[tauri::command]
pub fn cancel_organization_plan(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<OrganizationRunSnapshot> {
    Ok(state.org_runs.cancel_run(&app))
}

#[tauri::command]
pub fn get_organization_plan_status(
    state: State<'_, AppState>,
) -> AppResult<OrganizationRunSnapshot> {
    Ok(state.org_runs.snapshot())
}

#[tauri::command]
pub fn list_suggestions(
    state: State<'_, AppState>,
    status: Option<String>,
) -> AppResult<Vec<OrganizationSuggestionDto>> {
    state.db.list_organization_suggestions(status.as_deref())
}

#[tauri::command]
pub fn update_suggestion(
    state: State<'_, AppState>,
    suggestion_id: i64,
    status: Option<String>,
    proposed_path: Option<String>,
) -> AppResult<()> {
    if let Some(ref p) = proposed_path {
        state.db.update_suggestion_path(suggestion_id, p)?;
    }
    if let Some(ref s) = status {
        state.db.update_suggestion_status(suggestion_id, s)?;
    }
    Ok(())
}

#[tauri::command]
pub fn preview_operations(
    state: State<'_, AppState>,
    operations: Vec<ProposedOperation>,
) -> AppResult<PreflightReport> {
    preflight_operations(&state.db, &operations)
}

#[tauri::command]
pub async fn apply_operations(
    app: AppHandle,
    state: State<'_, AppState>,
    operations: Vec<ProposedOperation>,
    confirmed: bool,
    run_label: Option<String>,
    conflict_strategy: Option<String>,
) -> AppResult<ExecutedBatchResult> {
    let db = state.db.clone();
    let strategy = ConflictStrategy::from_opt_str(conflict_strategy.as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        execute_batch_with_options(
            &db,
            &operations,
            confirmed,
            run_label.as_deref(),
            strategy,
            Some(&app),
        )
    })
    .await
    .map_err(|e| AppError::Internal(format!("Apply task failed: {e}")))?
}

#[tauri::command]
pub fn list_operation_history(state: State<'_, AppState>) -> AppResult<Vec<OperationBatchDto>> {
    state.db.list_operation_batches(30)
}

#[tauri::command]
pub async fn undo_operation_batch(state: State<'_, AppState>, batch_id: String) -> AppResult<usize> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || undo_batch(&db, &batch_id))
        .await
        .map_err(|e| AppError::Internal(format!("Undo task failed: {e}")))?
}
