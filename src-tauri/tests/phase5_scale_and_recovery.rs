use std::fs;
use std::time::Instant;

use chrono::Utc;
use rusqlite::params;
use tempfile::TempDir;

use sortwise_lib::db::Database;
use sortwise_lib::jobs::JobRunner;
use sortwise_lib::scanner::{canonicalize_clean, default_exclude_patterns};
use sortwise_lib::search::{search_local_fts5, SearchFilters};

#[test]
fn phase5_benchmark_25k_files_fts5_under_150ms() {
    let db = Database::open_in_memory().unwrap();
    let folder = db
        .add_folder("C:\\synthetic_corpus", &default_exclude_patterns())
        .unwrap();
    let now = Utc::now().to_rfc3339();

    let insert_start = Instant::now();
    db.with_conn_mut(|conn| {
        let tx = conn.transaction()?;
        let mut f_stmt = tx.prepare(
            "INSERT INTO files (
                folder_id, path, filename, extension, size_bytes, mime_type,
                modified_at_fs, blake3_hash, index_status, ai_status, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, 'text/markdown', ?6, ?7, 'indexed', 'pending', ?6)",
        )?;
        let mut fts_stmt = tx.prepare(
            "INSERT INTO extracted_contents_fts (file_id, filename, path, content_text, description, tags_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;

        for i in 0..25_000i64 {
            let filename = if i == 17_420 {
                "novelova_qwen3_batching_spec.md".to_string()
            } else {
                format!("document_{i:05}.md")
            };
            let path = format!("C:\\synthetic_corpus\\batch_{}\\{filename}", i / 500);
            let hash = format!("hash_{i:016x}");
            f_stmt.execute(params![
                folder.id,
                path,
                filename,
                "md",
                2048 + (i % 4096),
                now,
                hash
            ])?;
            let file_id = tx.last_insert_rowid();

            let body = if i == 17_420 {
                "Detailed Qwen3-TTS dynamic batching optimization study showing RTF reduction on audiobook synthesis."
            } else if i % 100 == 0 {
                "Quarterly engineering sprint retrospective covering backend latency, caching, and database indices."
            } else {
                "Routine project notes covering architecture diagrams, meeting minutes, and release checklists."
            };
            let tags = if i == 17_420 { "qwen3 tts batching rtf" } else { "notes archive" };
            fts_stmt.execute(params![file_id, filename, path, body, "", tags])?;
        }
        drop(f_stmt);
        drop(fts_stmt);
        tx.commit()?;
        Ok(())
    })
    .unwrap();
    let insert_ms = insert_start.elapsed().as_millis();

    // Measure FTS5 search latency over 25,000 indexed files
    let q_start = Instant::now();
    let hits = search_local_fts5(
        &db,
        "Find the document where I discussed Qwen3-TTS batching optimization and RTF",
        &SearchFilters::default(),
    )
    .unwrap();
    let query_ms = q_start.elapsed().as_millis();

    println!(
        "25,000-file synthetic corpus: batch insert = {insert_ms}ms | FTS5 NL query = {query_ms}ms | hits = {}",
        hits.len()
    );

    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].file.filename, "novelova_qwen3_batching_spec.md");
    assert!(
        query_ms < 150,
        "FTS5 search over 25k files must be <150ms, got {query_ms}ms"
    );
}

#[test]
fn phase5_crash_restart_recovery_resumes_interrupted_jobs() {
    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();
    fs::write(
        root.join("crash_recovery_doc.md"),
        "# Recovery Test\nInterrupted jobs must resume cleanly after restart.",
    )
    .unwrap();

    let db = Database::open_in_memory().unwrap();
    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();
    let job_id = db.enqueue_job("scan_folder", Some(folder.id)).unwrap();

    // Simulate an app crash while the job was mid-execution (`running`)
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE index_jobs SET status = 'running' WHERE id = ?1",
            params![job_id],
        )?;
        Ok(())
    })
    .unwrap();

    // Creating a new JobRunner simulates restarting Sortwise
    let restarted_runner = JobRunner::new(db.clone()).unwrap();
    let processed = restarted_runner.drain_all().unwrap();
    assert!(
        processed >= 2,
        "Restarted runner must recover running scan_folder and extract the discovered file"
    );

    let hits = search_local_fts5(&db, "Interrupted jobs resume", &SearchFilters::default()).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].file.filename, "crash_recovery_doc.md");
}
