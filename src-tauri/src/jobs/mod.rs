use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Notify;

use crate::ai::{LlmProvider, OpenAiCompatibleClient, OsKeychainStore, SecretStore};
use crate::db::{Database, IndexJobRecord, IndexingStatusSummary};
use crate::error::AppResult;
use crate::extractor::{extract_file_content_with_options, ExtractionOutcome};
use crate::scanner::scan_folder;

#[derive(Clone)]
pub struct JobRunner {
    db: Database,
    secrets: Arc<dyn SecretStore>,
    paused: Arc<AtomicBool>,
    wakeup: Arc<Notify>,
}

impl JobRunner {
    pub fn new(db: Database) -> AppResult<Self> {
        Self::with_secrets(db, Arc::new(OsKeychainStore))
    }

    pub fn with_secrets(db: Database, secrets: Arc<dyn SecretStore>) -> AppResult<Self> {
        // Crash recovery: any job left in `running` state from a prior crash returns to `pending`
        db.reset_interrupted_jobs()?;
        Ok(Self {
            db,
            secrets,
            paused: Arc::new(AtomicBool::new(false)),
            wakeup: Arc::new(Notify::new()),
        })
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
        self.wakeup.notify_one();
    }

    pub fn notify_new_work(&self) {
        self.wakeup.notify_one();
    }

    pub fn cancel_pending(&self) -> AppResult<usize> {
        self.db.cancel_pending_jobs()
    }

    pub fn status(&self) -> AppResult<IndexingStatusSummary> {
        self.db.get_indexing_status(self.is_paused())
    }

    /// Processes a single pending job synchronously (used by the worker loop and integration tests).
    pub fn process_one_job(&self) -> AppResult<bool> {
        self.process_one_job_with_provider(None)
    }

    /// Processes one job, optionally injecting a custom `LlmProvider` for deterministic testing.
    pub fn process_one_job_with_provider(
        &self,
        override_provider: Option<&dyn LlmProvider>,
    ) -> AppResult<bool> {
        if self.is_paused() {
            return Ok(false);
        }

        let Some(job) = self.db.claim_next_job()? else {
            return Ok(false);
        };

        let result = execute_job(&self.db, self.secrets.as_ref(), &job, override_provider);
        match result {
            Ok(()) => {
                self.db.finish_job(job.id, "done", None)?;
            }
            Err(e) => {
                let msg = e.to_string();
                self.db.finish_job(job.id, "failed", Some(&msg))?;
            }
        }
        Ok(true)
    }

    /// Drains all currently pending jobs (respecting pause). Useful for deterministic testing.
    pub fn drain_all(&self) -> AppResult<usize> {
        self.drain_all_with_provider(None)
    }

    pub fn drain_all_with_provider(
        &self,
        override_provider: Option<&dyn LlmProvider>,
    ) -> AppResult<usize> {
        let mut count = 0;
        while self.process_one_job_with_provider(override_provider)? {
            count += 1;
        }
        Ok(count)
    }

    /// Spawns a non-blocking background worker loop on Tauri's managed async runtime.
    pub fn spawn_background_loop(&self) {
        let runner = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                if runner.is_paused() {
                    tokio::select! {
                        _ = runner.wakeup.notified() => {}
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                    }
                    continue;
                }

                let runner_blocking = runner.clone();
                let did_work = tauri::async_runtime::spawn_blocking(move || runner_blocking.process_one_job())
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .unwrap_or(false);

                if !did_work {
                    tokio::select! {
                        _ = runner.wakeup.notified() => {}
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                    }
                }
            }
        });
    }
}

fn execute_job(
    db: &Database,
    secrets: &dyn SecretStore,
    job: &IndexJobRecord,
    override_provider: Option<&dyn LlmProvider>,
) -> AppResult<()> {
    match job.job_type.as_str() {
        "scan_folder" => {
            let Some(folder_id) = job.target_id else {
                return Ok(());
            };
            let Some(folder) = db.get_folder(folder_id)? else {
                return Ok(());
            };
            if !folder.enabled {
                return Ok(());
            }
            scan_folder(db, &folder)?;
            Ok(())
        }
        "extract_file" => {
            let Some(file_id) = job.target_id else {
                return Ok(());
            };
            let Some(file) = db.get_file_by_id(file_id)? else {
                return Ok(());
            };
            if file.index_status == "excluded" {
                return Ok(());
            }

            let path = Path::new(&file.path);
            if !path.exists() {
                db.delete_file_by_path(&file.path)?;
                return Ok(());
            }

            let ocr_enabled = db
                .get_app_setting("ocr_enabled")
                .ok()
                .flatten()
                .map(|v| v == "true")
                .unwrap_or(false);
            match extract_file_content_with_options(path, &file.extension, ocr_enabled) {
                ExtractionOutcome::Extracted(chunks) => {
                    db.store_extracted_chunks(
                        file.id,
                        &file.blake3_hash,
                        &file.filename,
                        &file.path,
                        &chunks,
                        "indexed",
                        None,
                    )?;
                    // Automatically enqueue async AI analysis if AI provider is enabled
                    let has_key = secrets.get_api_key().ok().flatten().is_some();
                    if let Ok(cfg) = db.get_provider_config(has_key) {
                        if cfg.enabled {
                            let _ = db.enqueue_job("ai_analyze", Some(file.id));
                        }
                    }
                }
                ExtractionOutcome::MetadataOnly => {
                    db.store_extracted_chunks(
                        file.id,
                        &file.blake3_hash,
                        &file.filename,
                        &file.path,
                        &[],
                        "metadata_only",
                        None,
                    )?;
                }
                ExtractionOutcome::Error(err_msg) => {
                    db.store_extracted_chunks(
                        file.id,
                        &file.blake3_hash,
                        &file.filename,
                        &file.path,
                        &[],
                        "error",
                        Some(&err_msg),
                    )?;
                }
            }
            Ok(())
        }
        "ai_analyze" => {
            let Some(file_id) = job.target_id else {
                return Ok(());
            };
            let Some(file) = db.get_file_by_id(file_id)? else {
                return Ok(());
            };
            if file.index_status != "indexed" {
                db.mark_file_ai_status(file.id, "skipped")?;
                return Ok(());
            }

            // Idempotency check: never re-analyze unchanged content hash
            if let Some(existing) = db.get_file_analysis(file.id)? {
                if existing.analyzed_hash == file.blake3_hash {
                    db.mark_file_ai_status(file.id, "enriched")?;
                    return Ok(());
                }
            }

            let cfg = db.get_provider_config(false)?;
            let api_key = if cfg.id > 0 {
                secrets.get_provider_key(cfg.id).ok().flatten()
            } else {
                secrets.get_api_key().ok().flatten()
            };
            if !cfg.enabled && override_provider.is_none() {
                db.mark_file_ai_status(file.id, "skipped")?;
                return Ok(());
            }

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

            let analysis_res = if let Some(provider) = override_provider {
                provider.analyze_file(&file.filename, &file.extension, &sample, &categories)
            } else {
                let client = OpenAiCompatibleClient::new(cfg.clone(), api_key)?;
                client.analyze_file(&file.filename, &file.extension, &sample, &categories)
            };

            match analysis_res {
                Ok(result) => {
                    db.save_file_analysis_and_tags(
                        file.id,
                        &file.blake3_hash,
                        &cfg.model_name,
                        &result,
                    )?;
                    Ok(())
                }
                Err(e) => {
                    db.mark_file_ai_status(file.id, "error")?;
                    Err(e)
                }
            }
        }
        _ => Ok(()),
    }
}
