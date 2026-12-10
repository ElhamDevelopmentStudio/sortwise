use std::fs;
use std::path::Path;

use tempfile::TempDir;

use sortwise_lib::ai::FileAnalysisResult;
use sortwise_lib::db::Database;
use sortwise_lib::jobs::JobRunner;
use sortwise_lib::ops::{
    execute_batch, generate_organization_suggestions, preflight_operations, undo_batch,
    ProposedOperation,
};
use sortwise_lib::scanner::{canonicalize_clean, default_exclude_patterns};

#[test]
fn phase4_suggestions_collision_sandbox_transactions_and_safe_undo() {
    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();

    fs::write(
        root.join("qwen3_benchmark.md"),
        "# Qwen3-TTS Benchmark\nRTF improved to 0.16 with dynamic batching.\n",
    )
    .unwrap();
    fs::write(
        root.join("existing_target.md"),
        "# Existing file that must never be overwritten\n",
    )
    .unwrap();

    let outside_dir = TempDir::new().unwrap();
    let outside_root = canonicalize_clean(outside_dir.path()).unwrap();

    let db = Database::open_in_memory().unwrap();
    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();
    db.enqueue_job("scan_folder", Some(folder.id)).unwrap();
    let runner = JobRunner::new(db.clone()).unwrap();
    runner.drain_all().unwrap();

    let files = db.list_files(Some(folder.id), None, 20, 0).unwrap();
    let bench = files
        .iter()
        .find(|f| f.filename == "qwen3_benchmark.md")
        .unwrap();

    // Seed AI analysis so suggestion generator proposes Research/TTS
    db.save_file_analysis_and_tags(
        bench.id,
        &bench.blake3_hash,
        "test-model",
        &FileAnalysisResult {
            description: "Benchmark results for Qwen3-TTS batching.".to_string(),
            category: "Research".to_string(),
            project_or_subject: Some("TTS".to_string()),
            document_type: Some("Benchmark".to_string()),
            tags: vec!["qwen3".to_string(), "tts".to_string()],
        },
    )
    .unwrap();

    // 1. Generate suggestions: must remain `pending` and NEVER move files automatically
    let count = generate_organization_suggestions(&db).unwrap();
    assert_eq!(count, 1);
    assert!(
        Path::new(&bench.path).exists(),
        "Generating suggestions must never touch disk"
    );

    let suggestions = db.list_organization_suggestions(Some("pending")).unwrap();
    assert_eq!(suggestions.len(), 1);
    let proposed_path = suggestions[0].proposed_path.clone().unwrap();
    assert!(proposed_path.contains("Research"));
    assert!(proposed_path.contains("TTS"));

    // Unconfirmed execution must be rejected
    let proposed_op = ProposedOperation {
        suggestion_id: Some(suggestions[0].id),
        file_id: bench.id,
        op_type: "move".to_string(),
        target_path: proposed_path.clone(),
    };
    assert!(execute_batch(&db, std::slice::from_ref(&proposed_op), false).is_err());
    assert!(Path::new(&bench.path).exists());

    // 2. Destination collision must block silent overwrite
    let collision_op = ProposedOperation {
        suggestion_id: None,
        file_id: bench.id,
        op_type: "rename".to_string(),
        target_path: root.join("existing_target.md").to_string_lossy().to_string(),
    };
    let preflight_collision = preflight_operations(&db, std::slice::from_ref(&collision_op)).unwrap();
    assert!(!preflight_collision.all_valid);
    assert!(preflight_collision.items[0]
        .conflict_reason
        .as_deref()
        .unwrap_or("")
        .contains("already exists"));
    assert!(execute_batch(&db, &[collision_op], true).is_err());

    // 3. Sandbox must reject moves outside indexed roots (and `..` traversal)
    let escape_op = ProposedOperation {
        suggestion_id: None,
        file_id: bench.id,
        op_type: "move".to_string(),
        target_path: outside_root
            .join("escaped.md")
            .to_string_lossy()
            .to_string(),
    };
    assert!(execute_batch(&db, &[escape_op], true).is_err());

    let traversal_op = ProposedOperation {
        suggestion_id: None,
        file_id: bench.id,
        op_type: "move".to_string(),
        target_path: format!("{}\\..\\escaped.md", root.display()),
    };
    assert!(execute_batch(&db, &[traversal_op], true).is_err());

    // 4. Confirmed execution succeeds, updates SQLite + FTS5, and Undo restores cleanly
    let batch = execute_batch(&db, &[proposed_op], true).unwrap();
    assert_eq!(batch.applied_count, 1);
    assert!(!Path::new(&bench.path).exists());
    assert!(Path::new(&proposed_path).exists());

    let updated = db.get_file_by_id(bench.id).unwrap().unwrap();
    assert_eq!(updated.path, proposed_path);

    let restored = undo_batch(&db, &batch.batch_id).unwrap();
    assert_eq!(restored, 1);
    assert!(Path::new(&bench.path).exists());
    assert!(!Path::new(&proposed_path).exists());

    // 5. Undo MUST refuse if the target file was modified externally after moving
    let rename_target = root.join("qwen3_benchmark_renamed.md").to_string_lossy().to_string();
    let batch2 = execute_batch(
        &db,
        &[ProposedOperation {
            suggestion_id: None,
            file_id: bench.id,
            op_type: "rename".to_string(),
            target_path: rename_target.clone(),
        }],
        true,
    )
    .unwrap();
    fs::write(&rename_target, "Externally modified content!").unwrap();
    let undo_err = undo_batch(&db, &batch2.batch_id);
    assert!(
        undo_err.is_err(),
        "Undo must refuse when file hash changed externally"
    );
}

#[test]
fn phase4_organize_folder_by_instruction_groups_novels_into_subfolders_and_supports_undo() {
    use sortwise_lib::ai::{
        LlmProvider, OrgPlanFileInput, OrgPlanProposal, QueryExpansionResult, RerankCandidate,
        RerankedHit,
    };
    use sortwise_lib::error::AppResult;
    use sortwise_lib::ops::generate_suggestions_by_instruction;

    struct NovelPlannerMock;
    impl LlmProvider for NovelPlannerMock {
        fn analyze_file(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &[String],
        ) -> AppResult<FileAnalysisResult> {
            unreachable!()
        }
        fn expand_query(&self, _: &str, _: &[String]) -> AppResult<QueryExpansionResult> {
            unreachable!()
        }
        fn rerank_candidates(&self, _: &str, _: &[RerankCandidate]) -> AppResult<Vec<RerankedHit>> {
            unreachable!()
        }
        fn plan_folder_organization(
            &self,
            _instruction: &str,
            files: &[OrgPlanFileInput],
        ) -> AppResult<Vec<OrgPlanProposal>> {
            let mut out = Vec::new();
            for f in files {
                let lower = f.filename.to_lowercase();
                if lower.starts_with("shadow slave") {
                    out.push(OrgPlanProposal {
                        file_id: f.file_id,
                        relative_target_path: format!("Shadow Slave/{}", f.filename),
                        reason: "Belongs to the Shadow Slave novel series.".to_string(),
                    });
                } else if lower.starts_with("lotm") {
                    out.push(OrgPlanProposal {
                        file_id: f.file_id,
                        relative_target_path: format!("Lotm/{}", f.filename),
                        reason: "Belongs to the Lotm novel series.".to_string(),
                    });
                }
            }
            Ok(out)
        }
        fn test_connection(&self) -> AppResult<String> {
            Ok("OK".to_string())
        }
    }

    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();

    let novel_files = [
        "shadow slave ch 1 - 1000.txt",
        "shadow slave ch 1001 - 2000.txt",
        "shadow slave ch 2001 - 3000.txt",
        "lotm ch 1 - 500.txt",
        "lotm ch 501 - 1000.txt",
    ];
    for name in &novel_files {
        fs::write(root.join(name), format!("Chapters for {name}")).unwrap();
    }

    let db = Database::open_in_memory().unwrap();
    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();
    db.enqueue_job("scan_folder", Some(folder.id)).unwrap();
    JobRunner::new(db.clone()).unwrap().drain_all().unwrap();

    let planned = generate_suggestions_by_instruction(
        &db,
        folder.id,
        "Put each novel into its own subfolder named after the novel",
        &NovelPlannerMock,
    )
    .unwrap();
    assert_eq!(planned, 5);

    let pending = db.list_organization_suggestions(Some("pending")).unwrap();
    assert_eq!(pending.len(), 5);

    let ops: Vec<ProposedOperation> = pending
        .iter()
        .map(|s| ProposedOperation {
            suggestion_id: Some(s.id),
            file_id: s.file_id,
            op_type: "move".to_string(),
            target_path: s.proposed_path.clone().unwrap(),
        })
        .collect();

    let batch = execute_batch(&db, &ops, true).unwrap();
    assert_eq!(batch.applied_count, 5);

    assert!(root.join("Shadow Slave").join("shadow slave ch 1 - 1000.txt").exists());
    assert!(root.join("Shadow Slave").join("shadow slave ch 1001 - 2000.txt").exists());
    assert!(root.join("Shadow Slave").join("shadow slave ch 2001 - 3000.txt").exists());
    assert!(root.join("Lotm").join("lotm ch 1 - 500.txt").exists());
    assert!(root.join("Lotm").join("lotm ch 501 - 1000.txt").exists());

    // Undo restores all 5 files back to the root folder
    let undone = undo_batch(&db, &batch.batch_id).unwrap();
    assert_eq!(undone, 5);
    for name in &novel_files {
        assert!(root.join(name).exists());
    }
}

#[test]
fn upgrades_conflict_resolution_playbooks_aliases_and_json_extraction() {
    use sortwise_lib::ai::strip_json_fences;
    use sortwise_lib::ops::{execute_batch_with_options, ConflictStrategy};

    // #8: Robust JSON extraction with <think> blocks and surrounding prose
    let raw_llm = "<think>Let me organize these files carefully.</think>\nHere is the plan:\n```json\n{\"run_label\":\"Anime sorted by season\",\"target_folders\":[\"One Piece\"]}\n```\nHope this helps!";
    let extracted = strip_json_fences(raw_llm);
    let parsed: serde_json::Value = serde_json::from_str(extracted).unwrap();
    assert_eq!(parsed["run_label"], "Anime sorted by season");

    // #5: ConflictStrategy::AutoRename & Skip + #1 Playbooks & Aliases
    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();
    let dest = root.join("Shows");
    fs::create_dir_all(&dest).unwrap();

    fs::write(dest.join("ep1.mkv"), "existing episode 1").unwrap();
    fs::write(root.join("ep1.mkv"), "new episode 1").unwrap();
    fs::write(root.join("ep2.mkv"), "new episode 2").unwrap();

    let db = Database::open_in_memory().unwrap();
    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();
    db.enqueue_job("scan_folder", Some(folder.id)).unwrap();
    JobRunner::new(db.clone()).unwrap().drain_all().unwrap();

    // Playbooks & Aliases persistence
    let pb = db
        .create_playbook(folder.id, "Weekly Anime", "organize", "Sort anime by season")
        .unwrap();
    assert_eq!(db.list_playbooks(Some(folder.id)).unwrap().len(), 1);
    db.touch_playbook_last_run(pb.id).unwrap();
    assert!(db.get_playbook(pb.id).unwrap().unwrap().last_run_at.is_some());

    let aliases = db
        .upsert_folder_alias(folder.id, "G.A.M.F.M", "George and Mandy's First Marriage")
        .unwrap();
    assert_eq!(aliases.len(), 1);
    assert_eq!(aliases[0].canonical_name, "George and Mandy's First Marriage");

    // AutoRename resolves collision on ep1.mkv -> ep1 (2).mkv and moves ep2.mkv cleanly
    let all_files = db.list_files(Some(folder.id), None, 50, 0).unwrap();
    let ep1 = all_files
        .iter()
        .find(|f| f.path == root.join("ep1.mkv").to_string_lossy())
        .unwrap();
    let ep2 = all_files
        .iter()
        .find(|f| f.path == root.join("ep2.mkv").to_string_lossy())
        .unwrap();

    let ops = vec![
        ProposedOperation {
            suggestion_id: None,
            file_id: ep1.id,
            op_type: "move".to_string(),
            target_path: dest.join("ep1.mkv").to_string_lossy().to_string(),
        },
        ProposedOperation {
            suggestion_id: None,
            file_id: ep2.id,
            op_type: "move".to_string(),
            target_path: dest.join("ep2.mkv").to_string_lossy().to_string(),
        },
    ];

    let res = execute_batch_with_options(
        &db,
        &ops,
        true,
        Some("Shows organized cleanly"),
        ConflictStrategy::AutoRename,
        None,
    )
    .unwrap();
    assert_eq!(res.applied_count, 2);
    assert_eq!(res.skipped_count, 0);
    assert!(dest.join("ep1 (2).mkv").exists());
    assert!(dest.join("ep2.mkv").exists());

    // Undo cleanly restores ep1 (2).mkv back to root/ep1.mkv
    let undone = undo_batch(&db, &res.batch_id).unwrap();
    assert_eq!(undone, 2);
    assert!(root.join("ep1.mkv").exists());
    assert!(!dest.join("ep1 (2).mkv").exists());
}
