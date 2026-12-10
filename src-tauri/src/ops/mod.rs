use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::ai::{
    LlmProvider, OrgPlanFileInput, OrgPlanProposal, OrgRefineDecision, OrgRefineItemInput,
    RenameFileInput, RenameProposal,
};
use crate::db::{Database, FileRecord, FolderRecord};
use crate::error::{AppError, AppResult};
use crate::scanner::{canonicalize_clean, ensure_within_roots, hash_file_blake3};

pub const ORG_PROGRESS_EVENT: &str = "organization:progress";
pub const ORG_APPLY_PROGRESS_EVENT: &str = "organization:apply_progress";
const ORG_CHUNK_SIZE: usize = 25;
const REFINE_CHUNK_SIZE: usize = 35;
const RENAME_CHUNK_SIZE: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictStrategy {
    Abort,
    AutoRename,
    Skip,
}

impl ConflictStrategy {
    pub fn from_opt_str(s: Option<&str>) -> Self {
        match s.map(|v| v.trim().to_lowercase()).as_deref() {
            Some("auto_rename") => Self::AutoRename,
            Some("skip") => Self::Skip,
            _ => Self::Abort,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyProgressEvent {
    pub completed: usize,
    pub total: usize,
    pub current_filename: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizationSuggestionDto {
    pub id: i64,
    pub file_id: i64,
    pub filename: String,
    pub current_path: String,
    pub action_type: String, // "move" | "rename" | "move_and_rename" | "review_obsolete"
    pub proposed_path: Option<String>,
    pub reason: String,
    pub status: String, // "pending" | "approved" | "rejected" | "applied"
    pub category: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedOperation {
    pub suggestion_id: Option<i64>,
    pub file_id: i64,
    pub op_type: String, // "move" | "rename" | "move_and_rename"
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreflightItem {
    pub suggestion_id: Option<i64>,
    pub file_id: i64,
    pub filename: String,
    pub source_path: String,
    pub target_path: String,
    pub op_type: String,
    pub valid: bool,
    pub conflict_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreflightReport {
    pub all_valid: bool,
    pub items: Vec<PreflightItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecutedBatchResult {
    pub batch_id: String,
    pub applied_count: usize,
    pub skipped_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct OperationHistoryItemDto {
    pub id: i64,
    pub batch_id: String,
    pub op_type: String,
    pub file_id: Option<i64>,
    pub source_path: String,
    pub target_path: Option<String>,
    pub undone: bool,
    pub executed_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OperationBatchDto {
    pub batch_id: String,
    pub executed_at: String,
    pub run_label: Option<String>,
    pub undone: bool,
    pub can_undo: bool,
    pub operations: Vec<OperationHistoryItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizationRunSnapshot {
    pub run_id: String,
    pub folder_id: i64,
    /// "idle" | "planning" | "running" | "completed" | "cancelled" | "failed"
    pub status: String,
    pub run_label: Option<String>,
    pub total_files: usize,
    pub processed_files: usize,
    pub suggestions_found: usize,
    pub failed_chunks: usize,
    pub error: Option<String>,
}

impl Default for OrganizationRunSnapshot {
    fn default() -> Self {
        Self {
            run_id: String::new(),
            folder_id: 0,
            status: "idle".to_string(),
            run_label: None,
            total_files: 0,
            processed_files: 0,
            suggestions_found: 0,
            failed_chunks: 0,
            error: None,
        }
    }
}

struct ActiveRunState {
    snapshot: OrganizationRunSnapshot,
    cancel_flag: Arc<AtomicBool>,
}

/// Manages a live, cancellable, chunked AI organization run with real-time progress events.
#[derive(Clone)]
pub struct OrganizationRunManager {
    inner: Arc<Mutex<ActiveRunState>>,
}

impl Default for OrganizationRunManager {
    fn default() -> Self {
        Self::new()
    }
}

impl OrganizationRunManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(ActiveRunState {
                snapshot: OrganizationRunSnapshot::default(),
                cancel_flag: Arc::new(AtomicBool::new(false)),
            })),
        }
    }

    pub fn snapshot(&self) -> OrganizationRunSnapshot {
        self.inner
            .lock()
            .map(|g| g.snapshot.clone())
            .unwrap_or_default()
    }

    pub fn cancel_run(&self, app: &AppHandle) -> OrganizationRunSnapshot {
        let snap = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.cancel_flag.store(true, Ordering::SeqCst);
            if matches!(guard.snapshot.status.as_str(), "planning" | "running") {
                guard.snapshot.status = "cancelled".to_string();
            }
            guard.snapshot.clone()
        };
        let _ = app.emit(ORG_PROGRESS_EVENT, &snap);
        snap
    }

    pub fn start_instruction_run(
        &self,
        app: AppHandle,
        db: Database,
        provider: Arc<dyn LlmProvider>,
        max_concurrency: usize,
        folder_id: i64,
        instruction: String,
    ) -> AppResult<OrganizationRunSnapshot> {
        self.start_instruction_run_with_options(
            app,
            db,
            provider,
            max_concurrency,
            folder_id,
            instruction,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_instruction_run_with_options(
        &self,
        app: AppHandle,
        db: Database,
        provider: Arc<dyn LlmProvider>,
        max_concurrency: usize,
        folder_id: i64,
        instruction: String,
        only_new_since: Option<String>,
    ) -> AppResult<OrganizationRunSnapshot> {
        let trimmed_instruction = instruction.trim().to_string();
        if trimmed_instruction.is_empty() {
            return Err(AppError::InvalidPath(
                "Please describe how you want to organize this folder.".to_string(),
            ));
        }

        let folder = db
            .get_folder(folder_id)?
            .ok_or_else(|| AppError::NotFound(format!("Folder {folder_id} not found")))?;
        let files = if let Some(ref since) = only_new_since {
            db.list_files_since(folder_id, since, 10_000)?
        } else {
            db.list_files(Some(folder_id), None, 10_000, 0)?
        };
        let aliases: Vec<(String, String)> = db
            .list_folder_aliases(folder_id)
            .unwrap_or_default()
            .into_iter()
            .map(|a| (a.alias_term, a.canonical_name))
            .collect();

        let run_id = Uuid::new_v4().to_string();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let total_files = files.len();

        let initial_status = if total_files == 0 {
            "completed".to_string()
        } else {
            "planning".to_string()
        };

        let initial_snapshot = OrganizationRunSnapshot {
            run_id: run_id.clone(),
            folder_id,
            status: initial_status,
            run_label: None,
            total_files,
            processed_files: 0,
            suggestions_found: 0,
            failed_chunks: 0,
            error: None,
        };

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            // Cancel any previous in-flight run cleanly
            guard.cancel_flag.store(true, Ordering::SeqCst);
            guard.cancel_flag = cancel_flag.clone();
            guard.snapshot = initial_snapshot.clone();
        }
        let _ = app.emit(ORG_PROGRESS_EVENT, &initial_snapshot);

        if total_files == 0 {
            return Ok(initial_snapshot);
        }

        let manager = self.clone();
        let concurrency = max_concurrency.clamp(1, 4);

        tauri::async_runtime::spawn(async move {
            let root_path = PathBuf::from(&folder.path);
            let roots = Arc::new(vec![folder.clone()]);
            let file_map: Arc<HashMap<i64, FileRecord>> =
                Arc::new(files.iter().cloned().map(|f| (f.id, f)).collect());

            let plan_inputs: Vec<OrgPlanFileInput> = files
                .iter()
                .map(|f| {
                    let rel = Path::new(&f.path)
                        .strip_prefix(&root_path)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| f.filename.clone());
                    OrgPlanFileInput {
                        file_id: f.id,
                        filename: f.filename.clone(),
                        relative_path: rel,
                        extension: f.extension.clone(),
                        category: f.category.clone(),
                        description: f.description.clone(),
                    }
                })
                .collect();

            // Gather existing immediate subfolders + evenly-spaced filename samples (up to 70)
            let mut existing_subfolders: HashSet<String> = HashSet::new();
            for item in &plan_inputs {
                if let Some((first, _)) = item.relative_path.split_once('/') {
                    if !first.is_empty() {
                        existing_subfolders.insert(first.to_string());
                    }
                }
            }
            let existing_list: Vec<String> = existing_subfolders.into_iter().take(40).collect();

            let sample_count = plan_inputs.len().min(70);
            let step = (plan_inputs.len() as f64 / sample_count.max(1) as f64).max(1.0);
            let mut sample_filenames = Vec::with_capacity(sample_count);
            for i in 0..sample_count {
                let idx = ((i as f64) * step).floor() as usize;
                if let Some(item) = plan_inputs.get(idx.min(plan_inputs.len() - 1)) {
                    sample_filenames.push(item.relative_path.clone());
                }
            }

            // Stage 1: Fast Taxonomy + Run Label Pass (1 lightweight call)
            let overview_provider = provider.clone();
            let overview_instr = trimmed_instruction.clone();
            let aliases_arc = Arc::new(aliases);
            let overview_aliases = aliases_arc.clone();
            let overview_res = tauri::async_runtime::spawn_blocking(move || {
                overview_provider.plan_folder_overview(
                    &overview_instr,
                    &sample_filenames,
                    &existing_list,
                    &overview_aliases,
                )
            })
            .await;

            if cancel_flag.load(Ordering::SeqCst) {
                manager.finish_if_current(&app, &run_id, "cancelled", None);
                return;
            }

            let (mut run_label, target_folders, overview_ok) = match overview_res {
                Ok(Ok(ov)) => {
                    let label = ov.run_label.trim().to_string();
                    let ok = !label.is_empty();
                    let final_label = if ok {
                        label
                    } else {
                        fallback_run_label(&trimmed_instruction)
                    };
                    (final_label, Arc::new(ov.target_folders), ok)
                }
                _ => (fallback_run_label(&trimmed_instruction), Arc::new(Vec::new()), false),
            };

            // If Stage 1 overview failed to return a clean label, do a dedicated ultra-fast label call
            if !overview_ok && !cancel_flag.load(Ordering::SeqCst) {
                let lbl_provider = provider.clone();
                let lbl_instr = trimmed_instruction.clone();
                if let Ok(Ok(better)) = tauri::async_runtime::spawn_blocking(move || {
                    lbl_provider.summarize_run_label(&lbl_instr, &[])
                })
                .await
                {
                    if !better.trim().is_empty() {
                        run_label = better.trim().to_string();
                    }
                }
            }

            // Transition to "running" with the generated run label
            manager.update_if_current(&app, &run_id, |s| {
                s.status = "running".to_string();
                s.run_label = Some(run_label.clone());
            });

            // Stage 2: Parallel Chunked Assignment (25 files per chunk, bounded concurrency)
            let sem = Arc::new(Semaphore::new(concurrency));
            let chunks: Vec<Vec<OrgPlanFileInput>> = plan_inputs
                .chunks(ORG_CHUNK_SIZE)
                .map(|c| c.to_vec())
                .collect();
            let total_chunks = chunks.len();
            let mut handles = Vec::with_capacity(total_chunks);

            for chunk in chunks {
                if cancel_flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(permit) = sem.clone().acquire_owned().await else {
                    break;
                };
                if cancel_flag.load(Ordering::SeqCst) {
                    drop(permit);
                    break;
                }

                let c_provider = provider.clone();
                let c_db = db.clone();
                let c_roots = roots.clone();
                let c_root_path = root_path.clone();
                let c_file_map = file_map.clone();
                let c_instr = trimmed_instruction.clone();
                let c_folders = target_folders.clone();
                let c_aliases = aliases_arc.clone();
                let c_cancel = cancel_flag.clone();
                let c_manager = manager.clone();
                let c_app = app.clone();
                let c_run_id = run_id.clone();

                handles.push(tauri::async_runtime::spawn(async move {
                    let _permit = permit;
                    let chunk_len = chunk.len();
                    if c_cancel.load(Ordering::SeqCst) {
                        return;
                    }

                    let res = tauri::async_runtime::spawn_blocking(move || {
                        let proposals = c_provider.plan_folder_organization_with_taxonomy(
                            &c_instr,
                            &c_folders,
                            &c_aliases,
                            &chunk,
                        )?;
                        if c_cancel.load(Ordering::SeqCst) {
                            return Ok::<usize, AppError>(0);
                        }
                        commit_proposals_to_db(
                            &c_db,
                            &c_root_path,
                            &c_roots,
                            &c_file_map,
                            &c_instr,
                            proposals,
                        )
                    })
                    .await;

                    if cancel_flag_still_set(&c_manager, &c_run_id) {
                        return;
                    }

                    match res {
                        Ok(Ok(inserted)) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.suggestions_found += inserted;
                            });
                        }
                        Ok(Err(err)) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.failed_chunks += 1;
                                if s.error.is_none() {
                                    s.error = Some(err.to_string());
                                }
                            });
                        }
                        Err(join_err) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.failed_chunks += 1;
                                if s.error.is_none() {
                                    s.error = Some(format!("Chunk worker failed: {join_err}"));
                                }
                            });
                        }
                    }
                }));
            }

            for h in handles {
                let _ = h.await;
            }

            if cancel_flag.load(Ordering::SeqCst) {
                manager.finish_if_current(&app, &run_id, "cancelled", None);
            } else {
                let snap = manager.snapshot();
                if snap.run_id == run_id {
                    let final_status = if snap.failed_chunks == total_chunks && total_chunks > 0 {
                        "failed"
                    } else {
                        "completed"
                    };
                    manager.finish_if_current(&app, &run_id, final_status, None);
                }
            }
        });

        Ok(initial_snapshot)
    }

    fn update_if_current<F: FnOnce(&mut OrganizationRunSnapshot)>(
        &self,
        app: &AppHandle,
        run_id: &str,
        f: F,
    ) {
        let maybe_snap = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.snapshot.run_id == run_id {
                f(&mut guard.snapshot);
                Some(guard.snapshot.clone())
            } else {
                None
            }
        };
        if let Some(snap) = maybe_snap {
            let _ = app.emit(ORG_PROGRESS_EVENT, &snap);
        }
    }

    fn finish_if_current(
        &self,
        app: &AppHandle,
        run_id: &str,
        status: &str,
        error: Option<String>,
    ) {
        self.update_if_current(app, run_id, |s| {
            s.status = status.to_string();
            if let Some(err) = error {
                s.error = Some(err);
            }
        });
    }

    /// Streams follow-up modifications (merge aliases, split folders, exclude items, rename patterns)
    /// across all currently pending/approved suggestions in parallel 35-item chunks.
    pub fn start_refinement_run(
        &self,
        app: AppHandle,
        db: Database,
        provider: Arc<dyn LlmProvider>,
        max_concurrency: usize,
        refinement_instruction: String,
    ) -> AppResult<OrganizationRunSnapshot> {
        let trimmed = refinement_instruction.trim().to_string();
        if trimmed.is_empty() {
            return Err(AppError::InvalidPath(
                "Please describe how you want to adjust the plan.".to_string(),
            ));
        }

        let all_sugs = db.list_organization_suggestions(None)?;
        let active_sugs: Vec<OrganizationSuggestionDto> = all_sugs
            .into_iter()
            .filter(|s| {
                (s.status == "pending" || s.status == "approved") && s.proposed_path.is_some()
            })
            .collect();

        let run_id = Uuid::new_v4().to_string();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let total_items = active_sugs.len();

        let prev_label = self.snapshot().run_label;
        let initial_snapshot = OrganizationRunSnapshot {
            run_id: run_id.clone(),
            folder_id: 0,
            status: if total_items == 0 {
                "completed".to_string()
            } else {
                "running".to_string()
            },
            run_label: prev_label.or_else(|| Some(fallback_run_label(&trimmed))),
            total_files: total_items,
            processed_files: 0,
            suggestions_found: 0,
            failed_chunks: 0,
            error: None,
        };

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.cancel_flag.store(true, Ordering::SeqCst);
            guard.cancel_flag = cancel_flag.clone();
            guard.snapshot = initial_snapshot.clone();
        }
        let _ = app.emit(ORG_PROGRESS_EVENT, &initial_snapshot);

        if total_items == 0 {
            return Ok(initial_snapshot);
        }

        let manager = self.clone();
        let concurrency = max_concurrency.clamp(1, 4);

        tauri::async_runtime::spawn(async move {
            let roots = Arc::new(db.list_folders().unwrap_or_default());

            // Map each suggestion to its owning root folder so we compute clean relative paths
            let mut sug_root_map: HashMap<i64, (PathBuf, String)> = HashMap::new();
            let mut refine_inputs: Vec<OrgRefineItemInput> = Vec::with_capacity(active_sugs.len());
            let mut folder_set: HashSet<String> = HashSet::new();

            for s in &active_sugs {
                let Some(ref prop) = s.proposed_path else {
                    continue;
                };
                let prop_path = Path::new(prop);
                let owner_root = roots
                    .iter()
                    .find(|r| prop_path.starts_with(Path::new(&r.path)))
                    .or_else(|| {
                        let cur_path = Path::new(&s.current_path);
                        roots.iter().find(|r| cur_path.starts_with(Path::new(&r.path)))
                    });
                let Some(root) = owner_root else {
                    continue;
                };
                let root_pb = PathBuf::from(&root.path);
                let rel = prop_path
                    .strip_prefix(&root_pb)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| s.filename.clone());

                if let Some((dir, _)) = rel.rsplit_once('/') {
                    if !dir.is_empty() {
                        folder_set.insert(dir.to_string());
                    }
                }
                sug_root_map.insert(s.id, (root_pb, s.current_path.clone()));
                refine_inputs.push(OrgRefineItemInput {
                    suggestion_id: s.id,
                    filename: s.filename.clone(),
                    current_relative_target: rel,
                });
            }

            let mut existing_folders: Vec<String> = folder_set.into_iter().collect();
            existing_folders.sort();
            let existing_folders = Arc::new(existing_folders);
            let sug_root_map = Arc::new(sug_root_map);

            let sem = Arc::new(Semaphore::new(concurrency));
            let chunks: Vec<Vec<OrgRefineItemInput>> = refine_inputs
                .chunks(REFINE_CHUNK_SIZE)
                .map(|c| c.to_vec())
                .collect();
            let total_chunks = chunks.len();
            let mut handles = Vec::with_capacity(total_chunks);

            for chunk in chunks {
                if cancel_flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(permit) = sem.clone().acquire_owned().await else {
                    break;
                };
                if cancel_flag.load(Ordering::SeqCst) {
                    drop(permit);
                    break;
                }

                let c_provider = provider.clone();
                let c_db = db.clone();
                let c_roots = roots.clone();
                let c_root_map = sug_root_map.clone();
                let c_folders = existing_folders.clone();
                let c_instr = trimmed.clone();
                let c_cancel = cancel_flag.clone();
                let c_manager = manager.clone();
                let c_app = app.clone();
                let c_run_id = run_id.clone();

                handles.push(tauri::async_runtime::spawn(async move {
                    let _permit = permit;
                    let chunk_len = chunk.len();
                    if c_cancel.load(Ordering::SeqCst) {
                        return;
                    }

                    let res = tauri::async_runtime::spawn_blocking(move || {
                        let decisions = c_provider.refine_organization_plan(
                            &c_instr,
                            &c_folders,
                            &chunk,
                        )?;
                        if c_cancel.load(Ordering::SeqCst) {
                            return Ok::<usize, AppError>(0);
                        }
                        apply_refinement_decisions(&c_db, &c_roots, &c_root_map, decisions)
                    })
                    .await;

                    if cancel_flag_still_set(&c_manager, &c_run_id) {
                        return;
                    }

                    match res {
                        Ok(Ok(changed)) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.suggestions_found += changed;
                            });
                        }
                        Ok(Err(err)) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.failed_chunks += 1;
                                if s.error.is_none() {
                                    s.error = Some(err.to_string());
                                }
                            });
                        }
                        Err(join_err) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.failed_chunks += 1;
                                if s.error.is_none() {
                                    s.error = Some(format!("Refine worker failed: {join_err}"));
                                }
                            });
                        }
                    }
                }));
            }

            for h in handles {
                let _ = h.await;
            }

            if cancel_flag.load(Ordering::SeqCst) {
                manager.finish_if_current(&app, &run_id, "cancelled", None);
            } else {
                let snap = manager.snapshot();
                if snap.run_id == run_id {
                    let final_status = if snap.failed_chunks == total_chunks && total_chunks > 0 {
                        "failed"
                    } else {
                        "completed"
                    };
                    manager.finish_if_current(&app, &run_id, final_status, None);
                }
            }
        });

        Ok(initial_snapshot)
    }

    /// Streams content-aware batch rename proposals across files in a folder using 20-file chunks
    /// with extracted document excerpts, strict extension preservation, and live progress events.
    #[allow(clippy::too_many_arguments)]
    pub fn start_rename_run(
        &self,
        app: AppHandle,
        db: Database,
        provider: Arc<dyn LlmProvider>,
        max_concurrency: usize,
        folder_id: i64,
        instruction: String,
        only_new_since: Option<String>,
    ) -> AppResult<OrganizationRunSnapshot> {
        let trimmed_instruction = instruction.trim().to_string();
        if trimmed_instruction.is_empty() {
            return Err(AppError::InvalidPath(
                "Please describe how you want files renamed.".to_string(),
            ));
        }

        let folder = db
            .get_folder(folder_id)?
            .ok_or_else(|| AppError::NotFound(format!("Folder {folder_id} not found")))?;
        let files = if let Some(ref since) = only_new_since {
            db.list_files_since(folder_id, since, 10_000)?
        } else {
            db.list_files(Some(folder_id), None, 10_000, 0)?
        };

        let run_id = Uuid::new_v4().to_string();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let total_files = files.len();

        let initial_snapshot = OrganizationRunSnapshot {
            run_id: run_id.clone(),
            folder_id,
            status: if total_files == 0 {
                "completed".to_string()
            } else {
                "planning".to_string()
            },
            run_label: None,
            total_files,
            processed_files: 0,
            suggestions_found: 0,
            failed_chunks: 0,
            error: None,
        };

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.cancel_flag.store(true, Ordering::SeqCst);
            guard.cancel_flag = cancel_flag.clone();
            guard.snapshot = initial_snapshot.clone();
        }
        let _ = app.emit(ORG_PROGRESS_EVENT, &initial_snapshot);

        if total_files == 0 {
            return Ok(initial_snapshot);
        }

        let manager = self.clone();
        let concurrency = max_concurrency.clamp(1, 4);

        tauri::async_runtime::spawn(async move {
            let root_path = PathBuf::from(&folder.path);
            let roots = Arc::new(vec![folder.clone()]);
            let file_map: Arc<HashMap<i64, FileRecord>> =
                Arc::new(files.iter().cloned().map(|f| (f.id, f)).collect());

            // Generate crisp history label first
            let lbl_provider = provider.clone();
            let lbl_instr = trimmed_instruction.clone();
            let run_label = match tauri::async_runtime::spawn_blocking(move || {
                lbl_provider.summarize_run_label(&lbl_instr, &[])
            })
            .await
            {
                Ok(Ok(lbl)) if !lbl.trim().is_empty() => lbl.trim().to_string(),
                _ => format!("Renamed files: {}", fallback_run_label(&trimmed_instruction)),
            };

            if cancel_flag.load(Ordering::SeqCst) {
                manager.finish_if_current(&app, &run_id, "cancelled", None);
                return;
            }

            manager.update_if_current(&app, &run_id, |s| {
                s.status = "running".to_string();
                s.run_label = Some(run_label.clone());
            });

            let rename_inputs: Vec<RenameFileInput> = files
                .iter()
                .map(|f| {
                    let rel = Path::new(&f.path)
                        .strip_prefix(&root_path)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| f.filename.clone());
                    let excerpt = db.get_first_chunk_text(f.id).ok().flatten();
                    RenameFileInput {
                        file_id: f.id,
                        filename: f.filename.clone(),
                        extension: f.extension.clone(),
                        relative_path: rel,
                        content_excerpt: excerpt,
                    }
                })
                .collect();

            let sem = Arc::new(Semaphore::new(concurrency));
            let chunks: Vec<Vec<RenameFileInput>> = rename_inputs
                .chunks(RENAME_CHUNK_SIZE)
                .map(|c| c.to_vec())
                .collect();
            let total_chunks = chunks.len();
            let mut handles = Vec::with_capacity(total_chunks);

            for chunk in chunks {
                if cancel_flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(permit) = sem.clone().acquire_owned().await else {
                    break;
                };
                if cancel_flag.load(Ordering::SeqCst) {
                    drop(permit);
                    break;
                }

                let c_provider = provider.clone();
                let c_db = db.clone();
                let c_roots = roots.clone();
                let c_file_map = file_map.clone();
                let c_instr = trimmed_instruction.clone();
                let c_cancel = cancel_flag.clone();
                let c_manager = manager.clone();
                let c_app = app.clone();
                let c_run_id = run_id.clone();

                handles.push(tauri::async_runtime::spawn(async move {
                    let _permit = permit;
                    let chunk_len = chunk.len();
                    if c_cancel.load(Ordering::SeqCst) {
                        return;
                    }

                    let res = tauri::async_runtime::spawn_blocking(move || {
                        let proposals = c_provider.plan_batch_rename(&c_instr, &chunk)?;
                        if c_cancel.load(Ordering::SeqCst) {
                            return Ok::<usize, AppError>(0);
                        }
                        commit_rename_proposals_to_db(
                            &c_db,
                            &c_roots,
                            &c_file_map,
                            &c_instr,
                            proposals,
                        )
                    })
                    .await;

                    if cancel_flag_still_set(&c_manager, &c_run_id) {
                        return;
                    }

                    match res {
                        Ok(Ok(inserted)) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.suggestions_found += inserted;
                            });
                        }
                        Ok(Err(err)) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.failed_chunks += 1;
                                if s.error.is_none() {
                                    s.error = Some(err.to_string());
                                }
                            });
                        }
                        Err(join_err) => {
                            c_manager.update_if_current(&c_app, &c_run_id, |s| {
                                s.processed_files = (s.processed_files + chunk_len).min(s.total_files);
                                s.failed_chunks += 1;
                                if s.error.is_none() {
                                    s.error = Some(format!("Rename worker failed: {join_err}"));
                                }
                            });
                        }
                    }
                }));
            }

            for h in handles {
                let _ = h.await;
            }

            if cancel_flag.load(Ordering::SeqCst) {
                manager.finish_if_current(&app, &run_id, "cancelled", None);
            } else {
                let snap = manager.snapshot();
                if snap.run_id == run_id {
                    let final_status = if snap.failed_chunks == total_chunks && total_chunks > 0 {
                        "failed"
                    } else {
                        "completed"
                    };
                    manager.finish_if_current(&app, &run_id, final_status, None);
                }
            }
        });

        Ok(initial_snapshot)
    }
}

fn sanitize_rename_filename(proposed: &str, original_ext: &str) -> Option<String> {
    let base = proposed
        .trim()
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], " ");
    let collapsed = base.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        return None;
    }
    if original_ext.is_empty() {
        return Some(trimmed.to_string());
    }
    let ext_suffix = format!(".{}", original_ext.to_lowercase());
    if trimmed.to_lowercase().ends_with(&ext_suffix) {
        Some(trimmed.to_string())
    } else {
        Some(format!("{trimmed}.{original_ext}"))
    }
}

fn commit_rename_proposals_to_db(
    db: &Database,
    roots: &[FolderRecord],
    file_map: &HashMap<i64, FileRecord>,
    trimmed_instruction: &str,
    proposals: Vec<RenameProposal>,
) -> AppResult<usize> {
    let now = Utc::now().to_rfc3339();
    let mut created = 0usize;

    for prop in proposals {
        let Some(file) = file_map.get(&prop.file_id) else {
            continue;
        };
        let Some(clean_name) = sanitize_rename_filename(&prop.new_filename, &file.extension) else {
            continue;
        };
        if clean_name == file.filename {
            continue;
        }
        let Some(parent) = Path::new(&file.path).parent() else {
            continue;
        };
        let target = parent.join(&clean_name);
        let Ok(validated_target) = validate_target_inside_roots(&target, roots) else {
            continue;
        };
        let target_str = validated_target.to_string_lossy().to_string();
        let reason = if prop.reason.trim().is_empty() {
            format!("Renamed per rule: {trimmed_instruction}")
        } else {
            prop.reason.trim().to_string()
        };

        db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM organization_suggestions WHERE file_id = ?1 AND status = 'pending'",
                params![file.id],
            )?;
            conn.execute(
                "INSERT INTO organization_suggestions
                 (file_id, action_type, proposed_path, reason, status, file_hash_at_suggestion, created_at)
                 VALUES (?1, 'rename', ?2, ?3, 'pending', ?4, ?5)",
                params![file.id, target_str, reason, file.blake3_hash, now],
            )?;
            Ok(())
        })?;
        created += 1;
    }

    Ok(created)
}

fn apply_refinement_decisions(
    db: &Database,
    roots: &[FolderRecord],
    sug_root_map: &HashMap<i64, (PathBuf, String)>,
    decisions: Vec<OrgRefineDecision>,
) -> AppResult<usize> {
    let mut changed = 0usize;
    for d in decisions {
        let Some((root_path, current_path)) = sug_root_map.get(&d.suggestion_id) else {
            continue;
        };
        if d.action.eq_ignore_ascii_case("remove") {
            db.update_suggestion_status(d.suggestion_id, "rejected")?;
            changed += 1;
            continue;
        }
        if !d.action.eq_ignore_ascii_case("update") {
            continue;
        }
        let Some(rel_raw) = d.relative_target_path else {
            continue;
        };
        let rel_clean = rel_raw.trim().trim_start_matches(['/', '\\']);
        if rel_clean.is_empty() {
            continue;
        }

        let mut target = root_path.clone();
        let mut invalid = false;
        for seg in rel_clean.split(['/', '\\']) {
            let s = seg.trim();
            if s.is_empty() || s == "." {
                continue;
            }
            if s == ".." {
                invalid = true;
                break;
            }
            target.push(s);
        }
        if invalid {
            continue;
        }
        let Ok(validated_target) = validate_target_inside_roots(&target, roots) else {
            continue;
        };
        if validated_target == Path::new(current_path) {
            // Refined to stay in place -> remove from pending moves
            db.update_suggestion_status(d.suggestion_id, "rejected")?;
            changed += 1;
            continue;
        }

        let target_str = validated_target.to_string_lossy().to_string();
        db.with_conn(|conn| {
            if let Some(ref reason) = d.reason {
                if !reason.trim().is_empty() {
                    conn.execute(
                        "UPDATE organization_suggestions SET proposed_path = ?1, reason = ?2 WHERE id = ?3",
                        params![target_str, reason.trim(), d.suggestion_id],
                    )?;
                    return Ok(());
                }
            }
            conn.execute(
                "UPDATE organization_suggestions SET proposed_path = ?1 WHERE id = ?2",
                params![target_str, d.suggestion_id],
            )?;
            Ok(())
        })?;
        changed += 1;
    }
    Ok(changed)
}

fn cancel_flag_still_set(manager: &OrganizationRunManager, run_id: &str) -> bool {
    let guard = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
    guard.snapshot.run_id != run_id || guard.cancel_flag.load(Ordering::SeqCst)
}

fn fallback_run_label(instruction: &str) -> String {
    let trimmed = instruction.trim();
    if trimmed.is_empty() {
        return "Organized files".to_string();
    }
    if trimmed.chars().count() > 60 {
        format!("{}…", trimmed.chars().take(59).collect::<String>())
    } else {
        trimmed.to_string()
    }
}

fn commit_proposals_to_db(
    db: &Database,
    root_path: &Path,
    roots: &[FolderRecord],
    file_map: &HashMap<i64, FileRecord>,
    trimmed_instruction: &str,
    proposals: Vec<OrgPlanProposal>,
) -> AppResult<usize> {
    let now = Utc::now().to_rfc3339();
    let mut created = 0usize;

    for prop in proposals {
        let Some(file) = file_map.get(&prop.file_id) else {
            continue;
        };
        let rel_clean = prop
            .relative_target_path
            .trim()
            .trim_start_matches(['/', '\\']);
        if rel_clean.is_empty() {
            continue;
        }

        let mut target = root_path.to_path_buf();
        let mut invalid_segment = false;
        for seg in rel_clean.split(['/', '\\']) {
            let s = seg.trim();
            if s.is_empty() || s == "." {
                continue;
            }
            if s == ".." {
                invalid_segment = true;
                break;
            }
            target.push(s);
        }
        if invalid_segment {
            continue;
        }

        let Ok(validated_target) = validate_target_inside_roots(&target, roots) else {
            continue;
        };
        if validated_target == Path::new(&file.path) {
            continue;
        }

        let target_str = validated_target.to_string_lossy().to_string();
        let target_filename = validated_target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| file.filename.clone());
        let action_type = if target_filename != file.filename {
            "move_and_rename"
        } else {
            "move"
        };

        let reason = if prop.reason.trim().is_empty() {
            format!("Matches instruction: {trimmed_instruction}")
        } else {
            prop.reason.trim().to_string()
        };

        db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM organization_suggestions WHERE file_id = ?1 AND status = 'pending'",
                params![file.id],
            )?;
            conn.execute(
                "INSERT INTO organization_suggestions
                 (file_id, action_type, proposed_path, reason, status, file_hash_at_suggestion, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?6)",
                params![
                    file.id,
                    action_type,
                    target_str,
                    reason,
                    file.blake3_hash,
                    now
                ],
            )?;
            Ok(())
        })?;
        created += 1;
    }

    Ok(created)
}

/// Validates a target path deterministically without requiring the target file or parent dirs to exist yet:
/// rejects `..` traversal and verifies the path resolves inside an enabled indexed root folder.
pub fn validate_target_inside_roots(target: &Path, roots: &[FolderRecord]) -> AppResult<PathBuf> {
    if target
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(AppError::OutsideSandbox(format!(
            "Path traversal not allowed: {}",
            target.display()
        )));
    }

    // Walk up to the nearest existing ancestor, canonicalize it, and verify it stays inside an enabled root
    let mut existing = target.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            return Err(AppError::InvalidPath(format!(
                "Invalid target path: {}",
                target.display()
            )));
        };
        tail.push(name.to_os_string());
        let Some(parent) = existing.parent() else {
            return Err(AppError::InvalidPath(format!(
                "Invalid target path: {}",
                target.display()
            )));
        };
        existing = parent.to_path_buf();
    }

    let canon_ancestor = ensure_within_roots(&existing, roots)?;
    let mut resolved = canon_ancestor;
    for part in tail.into_iter().rev() {
        resolved.push(part);
    }

    let inside = roots
        .iter()
        .filter(|r| r.enabled)
        .any(|r| resolved.starts_with(Path::new(&r.path)));
    if !inside {
        return Err(AppError::OutsideSandbox(resolved.display().to_string()));
    }
    Ok(resolved)
}

fn sanitize_folder_segment(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let collapsed = cleaned.trim().to_string();
    if collapsed.is_empty() || collapsed == "." || collapsed == ".." {
        "Other".to_string()
    } else {
        collapsed
    }
}

/// Generates reviewable organization suggestions grounded in AI categorization, project metadata,
/// and version candidate status. Never executes any filesystem operation.
pub fn generate_organization_suggestions(db: &Database) -> AppResult<usize> {
    let now = Utc::now().to_rfc3339();
    let roots = db.list_folders()?;
    let root_by_id: std::collections::HashMap<i64, &FolderRecord> =
        roots.iter().map(|r| (r.id, r)).collect();

    let files = db.list_files(None, None, 5_000, 0)?;
    let mut created = 0usize;

    for file in files {
        let Some(root) = root_by_id.get(&file.folder_id) else {
            continue;
        };
        if !root.enabled {
            continue;
        }

        // Skip if a pending or rejected suggestion already exists for this exact content hash
        let already_exists: bool = db.with_conn(|conn| {
            let found: Option<i64> = conn
                .query_row(
                    "SELECT id FROM organization_suggestions
                     WHERE file_id = ?1 AND file_hash_at_suggestion = ?2
                       AND status IN ('pending', 'approved', 'rejected')",
                    params![file.id, file.blake3_hash],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(found.is_some())
        })?;
        if already_exists {
            continue;
        }

        // Check if this file is marked as an older version candidate
        let is_older_version: bool = db.with_conn(|conn| {
            let found: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM duplicate_members dm
                     JOIN duplicate_groups dg ON dg.id = dm.group_id
                     WHERE dm.file_id = ?1 AND dg.group_type = 'version_candidate'
                       AND dm.role_hint = 'older' AND dg.reviewed = 0
                     LIMIT 1",
                    params![file.id],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(found.is_some())
        })?;

        let root_path = Path::new(&root.path);
        let current_path = Path::new(&file.path);

        if is_older_version {
            let proposed = root_path.join("Archive").join(&file.filename);
            if proposed != current_path
                && validate_target_inside_roots(&proposed, &roots).is_ok()
            {
                db.with_conn(|conn| {
                    conn.execute(
                        "INSERT INTO organization_suggestions
                         (file_id, action_type, proposed_path, reason, status, file_hash_at_suggestion, created_at)
                         VALUES (?1, 'move', ?2, ?3, 'pending', ?4, ?5)",
                        params![
                            file.id,
                            proposed.to_string_lossy().to_string(),
                            "Identified as an older revision candidate; moving to Archive keeps your active workspace clean.",
                            file.blake3_hash,
                            now
                        ],
                    )?;
                    Ok(())
                })?;
                created += 1;
                continue;
            }
        }

        // Use AI analysis category + project/subject to propose destination folder inside the file's root
        if let Some(analysis) = db.get_file_analysis(file.id)? {
            if analysis.category.eq_ignore_ascii_case("Unknown")
                || analysis.category.eq_ignore_ascii_case("Other")
            {
                continue;
            }

            let cat_dir = sanitize_folder_segment(&analysis.category);
            let target_dir = if let Some(ref proj) = analysis.project_or_subject {
                if !proj.trim().is_empty() {
                    root_path.join(&cat_dir).join(sanitize_folder_segment(proj))
                } else {
                    root_path.join(&cat_dir)
                }
            } else {
                root_path.join(&cat_dir)
            };

            let proposed = target_dir.join(&file.filename);
            if proposed == current_path {
                continue;
            }
            if validate_target_inside_roots(&proposed, &roots).is_err() {
                continue;
            }

            let reason = match analysis.project_or_subject {
                Some(ref proj) if !proj.trim().is_empty() => format!(
                    "Classified as '{}' for project '{}': {}",
                    analysis.category, proj, analysis.description
                ),
                _ => format!(
                    "Classified as '{}': {}",
                    analysis.category, analysis.description
                ),
            };

            db.with_conn(|conn| {
                conn.execute(
                    "INSERT INTO organization_suggestions
                     (file_id, action_type, proposed_path, reason, status, file_hash_at_suggestion, created_at)
                     VALUES (?1, 'move', ?2, ?3, 'pending', ?4, ?5)",
                    params![
                        file.id,
                        proposed.to_string_lossy().to_string(),
                        reason,
                        file.blake3_hash,
                        now
                    ],
                )?;
                Ok(())
            })?;
            created += 1;
        }
    }

    Ok(created)
}

/// Uses the configured LLM to plan folder organization according to a custom user instruction
/// (e.g. "Put each novel into its own subfolder named after the novel").
/// All proposed paths are deterministically validated inside the selected folder root and queued
/// as `pending` suggestions for user review—never executed automatically.
pub fn generate_suggestions_by_instruction(
    db: &Database,
    folder_id: i64,
    instruction: &str,
    provider: &dyn LlmProvider,
) -> AppResult<usize> {
    let trimmed_instruction = instruction.trim();
    if trimmed_instruction.is_empty() {
        return Err(AppError::InvalidPath(
            "Please enter an organization instruction.".to_string(),
        ));
    }

    let folder = db
        .get_folder(folder_id)?
        .ok_or_else(|| AppError::NotFound(format!("Folder {folder_id} not found")))?;
    let root_path = Path::new(&folder.path);
    let roots = vec![folder.clone()];

    let files = db.list_files(Some(folder_id), None, 500, 0)?;
    if files.is_empty() {
        return Ok(0);
    }

    let file_map: HashMap<i64, FileRecord> =
        files.iter().cloned().map(|f| (f.id, f)).collect();

    let plan_inputs: Vec<OrgPlanFileInput> = files
        .iter()
        .map(|f| {
            let rel = Path::new(&f.path)
                .strip_prefix(root_path)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| f.filename.clone());
            OrgPlanFileInput {
                file_id: f.id,
                filename: f.filename.clone(),
                relative_path: rel,
                extension: f.extension.clone(),
                category: f.category.clone(),
                description: f.description.clone(),
            }
        })
        .collect();

    let mut created = 0usize;

    for chunk in plan_inputs.chunks(ORG_CHUNK_SIZE) {
        let proposals = provider.plan_folder_organization(trimmed_instruction, chunk)?;
        created += commit_proposals_to_db(
            db,
            root_path,
            &roots,
            &file_map,
            trimmed_instruction,
            proposals,
        )?;
    }

    Ok(created)
}

/// Runs pre-flight validation on a list of proposed file operations without touching disk.
pub fn preflight_operations(
    db: &Database,
    ops: &[ProposedOperation],
) -> AppResult<PreflightReport> {
    let roots = db.list_folders()?;
    let mut seen_targets: HashSet<String> = HashSet::new();
    let mut items = Vec::with_capacity(ops.len());
    let mut all_valid = true;

    for op in ops {
        let Some(file) = db.get_file_by_id(op.file_id)? else {
            all_valid = false;
            items.push(PreflightItem {
                suggestion_id: op.suggestion_id,
                file_id: op.file_id,
                filename: "<missing>".to_string(),
                source_path: String::new(),
                target_path: op.target_path.clone(),
                op_type: op.op_type.clone(),
                valid: false,
                conflict_reason: Some("File record no longer exists in index.".to_string()),
            });
            continue;
        };

        let src = Path::new(&file.path);
        let target = Path::new(&op.target_path);

        let mut conflict: Option<String> = None;

        if !src.exists() {
            conflict = Some("Source file no longer exists on disk.".to_string());
        } else if let Err(e) = ensure_within_roots(src, &roots) {
            conflict = Some(e.to_string());
        } else if let Err(e) = validate_target_inside_roots(target, &roots) {
            conflict = Some(e.to_string());
        } else if target == src {
            conflict = Some("Destination is identical to current path.".to_string());
        } else if target.exists() {
            conflict = Some("Destination already exists (silent overwrite blocked).".to_string());
        } else {
            let key = op.target_path.to_lowercase();
            if !seen_targets.insert(key) {
                conflict = Some("Duplicate destination path within the same batch.".to_string());
            }
        }

        let valid = conflict.is_none();
        if !valid {
            all_valid = false;
        }

        items.push(PreflightItem {
            suggestion_id: op.suggestion_id,
            file_id: file.id,
            filename: file.filename,
            source_path: file.path,
            target_path: op.target_path.clone(),
            op_type: op.op_type.clone(),
            valid,
            conflict_reason: conflict,
        });
    }

    Ok(PreflightReport { all_valid, items })
}

/// Executes a confirmed batch of move/rename operations transactionally, verifying each on disk,
/// updating SQLite + FTS5, and logging `operation_history` for Undo.
pub fn execute_batch(
    db: &Database,
    ops: &[ProposedOperation],
    confirmed: bool,
) -> AppResult<ExecutedBatchResult> {
    execute_batch_with_label(db, ops, confirmed, None)
}

pub fn execute_batch_with_label(
    db: &Database,
    ops: &[ProposedOperation],
    confirmed: bool,
    run_label: Option<&str>,
) -> AppResult<ExecutedBatchResult> {
    execute_batch_with_progress(db, ops, confirmed, run_label, None)
}

pub fn execute_batch_with_progress(
    db: &Database,
    ops: &[ProposedOperation],
    confirmed: bool,
    run_label: Option<&str>,
    app: Option<&AppHandle>,
) -> AppResult<ExecutedBatchResult> {
    execute_batch_with_options(db, ops, confirmed, run_label, ConflictStrategy::Abort, app)
}

/// Finds a non-colliding sibling path (`stem (2).ext`, `stem (3).ext`, ...) inside the allowed roots.
fn resolve_unique_target_path(
    target: &Path,
    roots: &[FolderRecord],
    claimed: &HashSet<String>,
) -> AppResult<PathBuf> {
    let parent = target
        .parent()
        .ok_or_else(|| AppError::InvalidPath("Target path has no parent directory".to_string()))?;
    let stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let ext = target
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    for idx in 2..=9_999u32 {
        let candidate = parent.join(format!("{stem} ({idx}){ext}"));
        let key = candidate.to_string_lossy().to_lowercase();
        if !candidate.exists() && !claimed.contains(&key) {
            return validate_target_inside_roots(&candidate, roots);
        }
    }
    Err(AppError::Internal(
        "Could not find a unique destination filename after 9,999 attempts.".to_string(),
    ))
}

pub fn execute_batch_with_options(
    db: &Database,
    ops: &[ProposedOperation],
    confirmed: bool,
    run_label: Option<&str>,
    conflict_strategy: ConflictStrategy,
    app: Option<&AppHandle>,
) -> AppResult<ExecutedBatchResult> {
    if !confirmed {
        return Err(AppError::InvalidPath(
            "Explicit user confirmation is required before executing file operations.".to_string(),
        ));
    }
    if ops.is_empty() {
        return Err(AppError::InvalidPath(
            "No operations provided to execute.".to_string(),
        ));
    }

    let preflight = preflight_operations(db, ops)?;
    if !preflight.all_valid && conflict_strategy == ConflictStrategy::Abort {
        let reasons: Vec<String> = preflight
            .items
            .iter()
            .filter_map(|i| i.conflict_reason.as_ref().map(|r| format!("{}: {r}", i.filename)))
            .collect();
        return Err(AppError::InvalidPath(format!(
            "Pre-flight check failed: {}",
            reasons.join("; ")
        )));
    }

    let roots = db.list_folders()?;
    let batch_id = Uuid::new_v4().to_string();
    let total = preflight.items.len();
    let mut applied_count = 0usize;
    let mut skipped_count = 0usize;
    let mut claimed_targets: HashSet<String> = HashSet::new();

    for item in &preflight.items {
        let src = Path::new(&item.source_path);
        if !src.exists() {
            if conflict_strategy == ConflictStrategy::Skip || conflict_strategy == ConflictStrategy::AutoRename {
                skipped_count += 1;
                continue;
            }
            return Err(AppError::NotFound(format!(
                "Source file missing: {}",
                item.source_path
            )));
        }

        let mut dst_buf = PathBuf::from(&item.target_path);
        let dst_key = dst_buf.to_string_lossy().to_lowercase();
        let has_collision = !item.valid || dst_buf.exists() || claimed_targets.contains(&dst_key);

        if has_collision {
            match conflict_strategy {
                ConflictStrategy::Skip => {
                    skipped_count += 1;
                    continue;
                }
                ConflictStrategy::AutoRename => {
                    // Only auto-rename if target stays within roots (never bypass sandbox errors)
                    if validate_target_inside_roots(&dst_buf, &roots).is_err() {
                        skipped_count += 1;
                        continue;
                    }
                    dst_buf = resolve_unique_target_path(&dst_buf, &roots, &claimed_targets)?;
                }
                ConflictStrategy::Abort => {
                    return Err(AppError::InvalidPath(format!(
                        "Destination conflict for {}",
                        item.filename
                    )));
                }
            }
        }

        claimed_targets.insert(dst_buf.to_string_lossy().to_lowercase());
        let dst = dst_buf.as_path();

        // Reuse the already-indexed BLAKE3 hash when size matches so moving hundreds of large
        // video files on the same drive is near-instant instead of re-reading gigabytes off disk.
        let pre_op_hash = match db.get_file_by_id(item.file_id)? {
            Some(f)
                if !f.blake3_hash.is_empty()
                    && std::fs::metadata(src)
                        .map(|m| m.len() == f.size_bytes as u64)
                        .unwrap_or(false) =>
            {
                f.blake3_hash
            }
            _ => hash_file_blake3(src)?,
        };

        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
            ensure_within_roots(parent, &roots)?;
        }

        if let Err(_rename_err) = std::fs::rename(src, dst) {
            // Cross-device fallback: copy, verify hash, then remove original
            let verified_src_hash = hash_file_blake3(src)?;
            std::fs::copy(src, dst)?;
            let copied_hash = hash_file_blake3(dst)?;
            if copied_hash != verified_src_hash {
                let _ = std::fs::remove_file(dst);
                return Err(AppError::Internal(
                    "Cross-volume copy hash verification failed; aborted safely.".to_string(),
                ));
            }
            std::fs::remove_file(src)?;
        }

        if !dst.exists() {
            return Err(AppError::Internal(format!(
                "Post-operation verification failed: {} missing on disk",
                dst.display()
            )));
        }

        let canon_dst = canonicalize_clean(dst)?;
        let dst_str = canon_dst.to_string_lossy().to_string();
        let new_filename = canon_dst
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| item.filename.clone());

        db.update_file_path(item.file_id, &dst_str, &new_filename)?;
        db.log_operation_history_with_label(
            &batch_id,
            &item.op_type,
            Some(item.file_id),
            &item.source_path,
            Some(&dst_str),
            &pre_op_hash,
            run_label,
        )?;

        if let Some(sid) = item.suggestion_id {
            db.update_suggestion_status(sid, "applied")?;
        }

        applied_count += 1;
        if let Some(handle) = app {
            let _ = handle.emit(
                ORG_APPLY_PROGRESS_EVENT,
                &ApplyProgressEvent {
                    completed: applied_count + skipped_count,
                    total,
                    current_filename: new_filename,
                },
            );
        }
    }

    Ok(ExecutedBatchResult {
        batch_id,
        applied_count,
        skipped_count,
    })
}

struct UndoOpRow {
    id: i64,
    op_type: String,
    file_id: Option<i64>,
    source_path: String,
    target_path: Option<String>,
    pre_op_hash: String,
}

/// Reverses a logged operation batch in reverse order ONLY after verifying every target file
/// still matches its `pre_op_hash` and its original `source_path` is unoccupied.
pub fn undo_batch(db: &Database, batch_id: &str) -> AppResult<usize> {
    let roots = db.list_folders()?;
    let rows: Vec<UndoOpRow> = db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, op_type, file_id, source_path, target_path, pre_op_hash
             FROM operation_history
             WHERE batch_id = ?1 AND undone = 0
             ORDER BY id DESC",
        )?;
        let list = stmt
            .query_map(params![batch_id], |r| {
                Ok(UndoOpRow {
                    id: r.get(0)?,
                    op_type: r.get(1)?,
                    file_id: r.get(2)?,
                    source_path: r.get(3)?,
                    target_path: r.get(4)?,
                    pre_op_hash: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(list)
    })?;

    if rows.is_empty() {
        return Err(AppError::NotFound(format!(
            "No undoable operations found for batch {batch_id}"
        )));
    }

    // Phase A: Pre-flight verify EVERY file before touching disk
    for row in &rows {
        if row.op_type == "trash" {
            return Err(AppError::InvalidPath(
                "Trashed files must be restored from your OS Trash / Recycle Bin.".to_string(),
            ));
        }
        let Some(ref tgt_str) = row.target_path else {
            return Err(AppError::InvalidPath(
                "Missing target path in operation history.".to_string(),
            ));
        };
        let tgt = Path::new(tgt_str);
        let src = Path::new(&row.source_path);

        if !tgt.exists() {
            return Err(AppError::InvalidPath(format!(
                "Cannot undo: file no longer exists at {}",
                tgt.display()
            )));
        }
        ensure_within_roots(tgt, &roots)?;
        validate_target_inside_roots(src, &roots)?;

        let current_hash = hash_file_blake3(tgt)?;
        if current_hash != row.pre_op_hash {
            return Err(AppError::InvalidPath(format!(
                "Cannot undo: '{}' was modified externally after the operation.",
                tgt.display()
            )));
        }
        if src.exists() {
            return Err(AppError::InvalidPath(format!(
                "Cannot undo: original location '{}' is already occupied.",
                src.display()
            )));
        }
    }

    // Phase B: Restore in reverse order and update SQLite + FTS5
    let mut restored = 0usize;
    for row in &rows {
        let tgt_str = row.target_path.as_deref().unwrap_or_default();
        let tgt = Path::new(tgt_str);
        let src = Path::new(&row.source_path);

        if let Some(parent) = src.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(tgt, src)?;

        let canon_src = canonicalize_clean(src)?;
        let src_str = canon_src.to_string_lossy().to_string();
        let orig_filename = canon_src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        if let Some(fid) = row.file_id {
            let _ = db.update_file_path(fid, &src_str, &orig_filename);
        }

        db.with_conn(|conn| {
            conn.execute(
                "UPDATE operation_history SET undone = 1 WHERE id = ?1",
                params![row.id],
            )?;
            Ok(())
        })?;
        restored += 1;
    }

    Ok(restored)
}
