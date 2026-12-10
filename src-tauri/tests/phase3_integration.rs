use std::fs;
use std::thread;
use std::time::Duration;

use tempfile::TempDir;

use sortwise_lib::db::Database;
use sortwise_lib::dedupe::{
    archive_file_to_dir, compare_two_files, run_duplicate_and_version_scan,
    trash_file_with_confirmation,
};
use sortwise_lib::jobs::JobRunner;
use sortwise_lib::scanner::{canonicalize_clean, default_exclude_patterns};
use sortwise_lib::search::get_file_details;

#[test]
fn phase3_exact_duplicates_version_candidates_diff_and_safe_trash_confirmation() {
    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();

    // 1. Exact duplicates with completely different filenames
    let identical_body = "# Quarterly Benchmark\nLatency dropped by 42% after batching.\n";
    fs::write(root.join("benchmark_original.md"), identical_body).unwrap();
    fs::write(root.join("downloaded_copy_99.md"), identical_body).unwrap();

    // 2. Version candidates (distinct hashes, same normalized stem, evolving text)
    fs::write(
        root.join("Novelova_SRS_v1.md"),
        "# Novelova SRS\nSection 1: Overview\nSection 2: Polling Job Queue\nSection 3: Audio Synthesis\n",
    )
    .unwrap();
    thread::sleep(Duration::from_millis(25));
    fs::write(
        root.join("Novelova_SRS_final.md"),
        "# Novelova SRS\nSection 1: Overview\nSection 2: SSE Streaming Job Queue\nSection 3: Audio Synthesis\nSection 4: Checkpoints\n",
    )
    .unwrap();
    thread::sleep(Duration::from_millis(25));
    fs::write(
        root.join("Novelova_SRS_revised.md"),
        "# Novelova SRS\nSection 1: Overview\nSection 2: SSE Streaming Job Queue\nSection 3: Audio Synthesis\nSection 4: Checkpoints\nSection 5: Resumable Playback\n",
    )
    .unwrap();

    let db = Database::open_in_memory().unwrap();
    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();
    db.enqueue_job("scan_folder", Some(folder.id)).unwrap();

    let runner = JobRunner::new(db.clone()).unwrap();
    runner.drain_all().unwrap();

    let scan = run_duplicate_and_version_scan(&db).unwrap();
    assert_eq!(scan.exact_groups, 1, "Expected exactly 1 exact duplicate group");
    assert_eq!(scan.version_groups, 1, "Expected exactly 1 version candidate group");

    // Verify exact duplicates group regardless of filename
    let exact = db.list_duplicate_groups(Some("exact"), false).unwrap();
    assert_eq!(exact.len(), 1);
    let exact_names: Vec<&str> = exact[0]
        .members
        .iter()
        .map(|m| m.file.filename.as_str())
        .collect();
    assert!(exact_names.contains(&"benchmark_original.md"));
    assert!(exact_names.contains(&"downloaded_copy_99.md"));

    // Verify version drafts never auto-group as exact duplicates
    assert!(!exact_names.contains(&"Novelova_SRS_v1.md"));

    let versions = db
        .list_duplicate_groups(Some("version_candidate"), false)
        .unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].members.len(), 3);
    let newest = versions[0]
        .members
        .iter()
        .find(|m| m.role_hint.as_deref() == Some("likely_newest"))
        .expect("Expected a likely_newest hint");
    assert_eq!(newest.file.filename, "Novelova_SRS_revised.md");

    // Verify suggested relationships appear in File Details
    let v1 = versions[0]
        .members
        .iter()
        .find(|m| m.file.filename == "Novelova_SRS_v1.md")
        .unwrap();
    let details = get_file_details(&db, v1.file.id).unwrap().unwrap();
    assert!(
        !details.relationships.is_empty(),
        "Expected suggested version relationships in file details"
    );

    // 3. Verify extracted-text diff highlights real additions and removals
    let diff = compare_two_files(&db, v1.file.id, newest.file.id).unwrap();
    assert!(!diff.same_hash);
    assert!(diff.added_lines >= 3, "Expected added sections in revised SRS");
    assert!(diff.removed_lines >= 1, "Expected removed polling line");
    assert!(diff
        .lines
        .iter()
        .any(|l| l.kind == "insert" && l.content.contains("Resumable Playback")));
    assert!(diff
        .lines
        .iter()
        .any(|l| l.kind == "delete" && l.content.contains("Polling Job Queue")));

    // 4. Verify safe archive & Trash require explicit confirmation
    let copy_member = exact[0]
        .members
        .iter()
        .find(|m| m.file.filename == "downloaded_copy_99.md")
        .unwrap();
    assert!(
        trash_file_with_confirmation(&db, copy_member.file.id, false).is_err(),
        "Trash must be rejected without explicit confirmation"
    );
    assert!(
        Path::new(&copy_member.file.path).exists(),
        "Unconfirmed trash must leave file untouched"
    );

    // Verify safe archive inside indexed root
    let archive_dir = root.join("_old_versions");
    let archived_path =
        archive_file_to_dir(&db, v1.file.id, &archive_dir.to_string_lossy(), true).unwrap();
    assert!(std::path::Path::new(&archived_path).exists());
    assert!(!std::path::Path::new(&v1.file.path).exists());

    // Confirm OS Trash succeeds and logs operation_history
    trash_file_with_confirmation(&db, copy_member.file.id, true).unwrap();
    assert!(!std::path::Path::new(&copy_member.file.path).exists());
    assert!(db.get_file_by_id(copy_member.file.id).unwrap().is_none());
}

use std::path::Path;
