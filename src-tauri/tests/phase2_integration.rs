use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use sortwise_lib::ai::{
    FileAnalysisResult, LlmProvider, ProviderConfigRecord, QueryExpansionResult, RerankCandidate,
    RerankedHit, SecretStore,
};
use sortwise_lib::db::Database;
use sortwise_lib::error::{AppError, AppResult};
use sortwise_lib::jobs::JobRunner;
use sortwise_lib::scanner::{canonicalize_clean, default_exclude_patterns};
use sortwise_lib::search::{get_file_details, search_hybrid, SearchFilters};

#[derive(Default)]
struct InMemorySecretStore {
    key: Mutex<Option<String>>,
}

impl SecretStore for InMemorySecretStore {
    fn set_api_key(&self, key: &str) -> AppResult<()> {
        *self.key.lock().unwrap() = Some(key.to_string());
        Ok(())
    }
    fn get_api_key(&self) -> AppResult<Option<String>> {
        Ok(self.key.lock().unwrap().clone())
    }
    fn delete_api_key(&self) -> AppResult<()> {
        *self.key.lock().unwrap() = None;
        Ok(())
    }
}

struct MockLlmProvider {
    analyze_calls: AtomicUsize,
    fail_mode: bool,
}

impl LlmProvider for MockLlmProvider {
    fn analyze_file(
        &self,
        _filename: &str,
        _extension: &str,
        content_sample: &str,
        _categories: &[String],
    ) -> AppResult<FileAnalysisResult> {
        self.analyze_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_mode {
            return Err(AppError::Internal("Simulated API outage".to_string()));
        }
        if content_sample.trim().len() < 15 {
            return Ok(FileAnalysisResult {
                description: "Insufficient content to classify.".to_string(),
                category: "Unknown".to_string(),
                project_or_subject: None,
                document_type: None,
                tags: vec![],
            });
        }
        if content_sample.contains("SSE") {
            return Ok(FileAnalysisResult {
                description: "Engineering note covering Novelova migration from polling to Server-Sent Events.".to_string(),
                category: "Projects".to_string(),
                project_or_subject: Some("Novelova".to_string()),
                document_type: Some("Architecture Note".to_string()),
                tags: vec!["novelova".to_string(), "sse".to_string(), "streaming".to_string()],
            });
        }
        Ok(FileAnalysisResult {
            description: "General project overview for Novelova.".to_string(),
            category: "Projects".to_string(),
            project_or_subject: Some("Novelova".to_string()),
            document_type: Some("Overview".to_string()),
            tags: vec!["novelova".to_string()],
        })
    }

    fn expand_query(
        &self,
        _user_query: &str,
        _categories: &[String],
    ) -> AppResult<QueryExpansionResult> {
        if self.fail_mode {
            return Err(AppError::Internal("Connection refused".to_string()));
        }
        Ok(QueryExpansionResult {
            keywords: vec![
                "Novelova".to_string(),
                "polling".to_string(),
                "SSE".to_string(),
                "streaming".to_string(),
            ],
            inferred_extension: None,
            inferred_category: None,
        })
    }

    fn rerank_candidates(
        &self,
        _user_query: &str,
        candidates: &[RerankCandidate],
    ) -> AppResult<Vec<RerankedHit>> {
        if self.fail_mode {
            return Err(AppError::Internal("Connection refused".to_string()));
        }
        let mut hits = Vec::new();
        for c in candidates {
            if c.excerpt.contains("SSE") || c.filename.contains("migration") {
                hits.push(RerankedHit {
                    file_id: c.file_id,
                    score: 0.96,
                    reason: "Directly discusses migrating Novelova from polling to SSE.".to_string(),
                });
            } else {
                hits.push(RerankedHit {
                    file_id: c.file_id,
                    score: 0.35,
                    reason: "Mentions Novelova generally without SSE migration details.".to_string(),
                });
            }
        }
        Ok(hits)
    }

    fn plan_folder_organization(
        &self,
        _instruction: &str,
        _files: &[sortwise_lib::ai::OrgPlanFileInput],
    ) -> AppResult<Vec<sortwise_lib::ai::OrgPlanProposal>> {
        Ok(vec![])
    }

    fn test_connection(&self) -> AppResult<String> {
        if self.fail_mode {
            Err(AppError::Internal("Offline".to_string()))
        } else {
            Ok("OK".to_string())
        }
    }
}

#[test]
fn phase2_keychain_isolation_unknown_category_hybrid_excerpts_and_offline_fallback() {
    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();

    fs::write(
        root.join("novelova_overview.md"),
        "# Novelova\nNovelova is an audiobook synthesis application.",
    )
    .unwrap();
    fs::write(
        root.join("novelova_sse_migration.md"),
        "# Transport Refactor\nWe migrated Novelova job updates from HTTP polling to SSE streaming for lower latency.",
    )
    .unwrap();
    fs::write(root.join("tiny_note.txt"), "todo").unwrap();

    let db = Database::open_in_memory().unwrap();
    let secrets = Arc::new(InMemorySecretStore::default());
    secrets.set_api_key("sk-super-secret-test-key").unwrap();

    // 1. Verify provider config stores NO plaintext API key in SQLite
    let cfg = ProviderConfigRecord {
        id: 0,
        name: "DeepSeek Test".to_string(),
        preset: "deepseek".to_string(),
        base_url: "https://api.deepseek.com/v1".to_string(),
        model_name: "deepseek-chat".to_string(),
        timeout_secs: 30,
        max_concurrency: 3,
        enabled: true,
        has_api_key: true,
    };
    db.save_provider_config(&cfg).unwrap();
    db.with_conn(|conn| {
        let mut stmt = conn.prepare("PRAGMA table_info(provider_configs)")?;
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get(1))?
            .collect::<Result<Vec<_>, _>>()?;
        assert!(
            !cols.iter().any(|c| c.contains("key") || c.contains("secret")),
            "provider_configs table must never have an API key column"
        );
        Ok(())
    })
    .unwrap();

    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();
    db.enqueue_job("scan_folder", Some(folder.id)).unwrap();

    let runner = JobRunner::with_secrets(db.clone(), secrets.clone()).unwrap();
    let mock_llm = MockLlmProvider {
        analyze_calls: AtomicUsize::new(0),
        fail_mode: false,
    };
    runner.drain_all_with_provider(Some(&mock_llm)).unwrap();
    assert_eq!(mock_llm.analyze_calls.load(Ordering::SeqCst), 3);

    // 2. Verify Unknown category on insufficient content & idempotency on re-enqueue
    let all_files = db.list_files(Some(folder.id), None, 20, 0).unwrap();
    let tiny = all_files.iter().find(|f| f.filename == "tiny_note.txt").unwrap();
    let tiny_details = get_file_details(&db, tiny.id).unwrap().unwrap();
    assert_eq!(tiny_details.analysis.as_ref().unwrap().category, "Unknown");

    // Re-running enqueue_pending_ai_jobs should enqueue 0 because all hashes are already analyzed
    let re_enqueued = db.enqueue_pending_ai_jobs().unwrap();
    assert_eq!(re_enqueued, 0, "Unchanged hashes must never be re-analyzed");

    // Verify user tag editing preserves AI tags and updates FTS5
    let mig = all_files
        .iter()
        .find(|f| f.filename == "novelova_sse_migration.md")
        .unwrap();
    let tags = db.add_file_tag(mig.id, "priority-review", "user").unwrap();
    assert!(tags.iter().any(|t| t.name == "priority-review" && t.source == "user"));
    assert!(tags.iter().any(|t| t.name == "sse" && t.source == "ai"));

    // 3. Verify natural-language hybrid search ranks SSE doc #1 with verbatim excerpt
    let hybrid = search_hybrid(
        &db,
        "Find the document where I discussed migrating Novelova from polling to SSE",
        &SearchFilters::default(),
        Some(&mock_llm),
    )
    .unwrap();
    assert_eq!(hybrid.mode_used, "hybrid_ai");
    assert!(!hybrid.results.is_empty());
    assert_eq!(hybrid.results[0].file.filename, "novelova_sse_migration.md");
    assert!(
        hybrid.results[0].excerpt.contains("polling") || hybrid.results[0].excerpt.contains("SSE"),
        "Excerpt must be grounded verbatim from the file"
    );

    // 4. Verify instant offline FTS5 fallback when AI provider is unreachable
    let offline_llm = MockLlmProvider {
        analyze_calls: AtomicUsize::new(0),
        fail_mode: true,
    };
    let fallback = search_hybrid(
        &db,
        "polling SSE",
        &SearchFilters::default(),
        Some(&offline_llm),
    )
    .unwrap();
    assert_eq!(fallback.mode_used, "offline_fallback");
    assert!(fallback.fallback_reason.is_some());
    assert_eq!(fallback.results.len(), 1);
    assert_eq!(fallback.results[0].file.filename, "novelova_sse_migration.md");
}

fn load_dotenv_var(key: &str) -> Option<String> {
    if let Ok(v) = std::env::var(key) {
        if !v.trim().is_empty() {
            return Some(v);
        }
    }
    let env_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()?
        .join(".env");
    let text = fs::read_to_string(env_path).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == key {
                let unquoted = v.trim().trim_matches('"').trim_matches('\'');
                if !unquoted.is_empty() {
                    return Some(unquoted.to_string());
                }
            }
        }
    }
    None
}

#[test]
#[ignore = "Live LLM smoke test using workspace .env"]
fn live_llm_smoke_test_from_dotenv() {
    use sortwise_lib::ai::OpenAiCompatibleClient;

    let api_key = load_dotenv_var("LLM_API_KEY").expect("LLM_API_KEY missing in .env");
    let base_url = load_dotenv_var("LLM_BASE_URL").expect("LLM_BASE_URL missing in .env");
    let model_name = load_dotenv_var("LLM_MODEL").expect("LLM_MODEL missing in .env");

    println!("Testing live endpoint: {base_url} | model: {model_name}");

    let cfg = ProviderConfigRecord {
        id: 0,
        name: "Live Dotenv".to_string(),
        preset: "custom".to_string(),
        base_url,
        model_name,
        timeout_secs: 45,
        max_concurrency: 2,
        enabled: true,
        has_api_key: true,
    };
    let client = OpenAiCompatibleClient::new(cfg.clone(), Some(api_key)).unwrap();

    // 1. Ping
    let ping = client.test_connection().expect("Live test_connection failed");
    println!("Ping reply: {ping}");

    // 2. Analyze + Hybrid Search on real fixture files
    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();
    fs::write(
        root.join("novelova_overview.md"),
        "# Novelova\nNovelova is a local-first audiobook synthesis studio supporting multiple voices.",
    )
    .unwrap();
    fs::write(
        root.join("novelova_sse_migration.md"),
        "# Transport Refactor\nWe migrated Novelova job status updates from HTTP polling to Server-Sent Events (SSE) streaming to reduce latency and server load.",
    )
    .unwrap();

    let db = Database::open_in_memory().unwrap();
    db.save_provider_config(&cfg).unwrap();
    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();
    db.enqueue_job("scan_folder", Some(folder.id)).unwrap();

    let runner = JobRunner::with_secrets(db.clone(), Arc::new(InMemorySecretStore::default())).unwrap();
    runner.drain_all_with_provider(Some(&client)).unwrap();

    let files = db.list_files(Some(folder.id), None, 10, 0).unwrap();
    for f in &files {
        let d = get_file_details(&db, f.id).unwrap().unwrap();
        let a = d.analysis.as_ref().expect("Expected live AI analysis");
        println!(
            "Analyzed {}: category={}, project={:?}, tags={:?}, desc={}",
            f.filename,
            a.category,
            a.project_or_subject,
            d.tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            a.description
        );
    }

    let hybrid = search_hybrid(
        &db,
        "Find the document where I discussed migrating Novelova from polling to SSE",
        &SearchFilters::default(),
        Some(&client),
    )
    .expect("Live search_hybrid failed");

    println!("Hybrid mode: {} | expanded terms: {:?}", hybrid.mode_used, hybrid.interpreted_terms);
    for (idx, hit) in hybrid.results.iter().enumerate() {
        println!(
            "  #{} {} (score={:.2}) -> {} | excerpt={}",
            idx + 1,
            hit.file.filename,
            hit.rank_score,
            hit.match_reason,
            hit.excerpt
        );
    }

    assert_eq!(hybrid.mode_used, "hybrid_ai");
    assert_eq!(hybrid.results[0].file.filename, "novelova_sse_migration.md");
}
