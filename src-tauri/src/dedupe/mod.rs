use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::params;
use serde::Serialize;
use similar::{ChangeTag, TextDiff};
use uuid::Uuid;

use crate::db::{Database, FileRecord};
use crate::error::{AppError, AppResult};
use crate::scanner::{canonicalize_clean, ensure_within_roots};

const NEAR_DUPLICATE_THRESHOLD: f64 = 0.85;
const VERSION_STEM_SIMILARITY_THRESHOLD: f64 = 0.35;
const VERSION_TOPIC_SIMILARITY_THRESHOLD: f64 = 0.55;

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateMemberDto {
    pub file: FileRecord,
    pub role_hint: Option<String>,
    pub char_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateGroupDto {
    pub id: i64,
    pub group_type: String, // "exact" | "near" | "version_candidate"
    pub group_key: String,
    pub similarity_score: Option<f64>,
    pub reviewed: bool,
    pub created_at: String,
    pub members: Vec<DuplicateMemberDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateScanSummary {
    pub exact_groups: usize,
    pub near_groups: usize,
    pub version_groups: usize,
    pub relationships_found: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffLineDto {
    pub kind: String, // "equal" | "delete" | "insert"
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileComparisonDto {
    pub left_file: FileRecord,
    pub right_file: FileRecord,
    pub same_hash: bool,
    pub size_diff_bytes: i64,
    pub left_char_count: usize,
    pub right_char_count: usize,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub unchanged_lines: usize,
    pub lines: Vec<DiffLineDto>,
}

/// Normalizes a filename stem by removing common version/revision suffixes
/// (e.g. `Novelova_SRS_v1.docx`, `Novelova_SRS_final.docx`, `Novelova_SRS_revised.docx` -> `novelova_srs`).
pub fn normalize_version_stem(filename: &str) -> String {
    let stem = Path::new(filename)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| filename.to_lowercase());

    let tokens: Vec<&str> = stem
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    let mut kept: Vec<&str> = Vec::new();
    for tok in tokens {
        let is_version_tag = matches!(
            tok,
            "final" | "revised" | "rev" | "draft" | "copy" | "new" | "old" | "latest" | "updated" | "backup" | "bak"
        ) || (tok.starts_with('v')
            && tok.len() >= 2
            && tok[1..].chars().all(|c| c.is_ascii_digit()))
            || tok.chars().all(|c| c.is_ascii_digit());

        if !is_version_tag {
            kept.push(tok);
        }
    }

    if kept.is_empty() {
        stem
    } else {
        kept.join("_")
    }
}

/// Computes normalized word 3-shingles (or unigrams for short texts) for fast Jaccard text similarity.
fn build_shingles(text: &str) -> HashSet<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_lowercase())
        .filter(|w| w.len() >= 2)
        .take(2500)
        .collect();

    let mut set = HashSet::new();
    if words.len() < 3 {
        for w in words {
            set.insert(w);
        }
        return set;
    }
    for win in words.windows(3) {
        set.insert(format!("{} {} {}", win[0], win[1], win[2]));
    }
    set
}

pub fn jaccard_similarity(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

struct FileTextEntry {
    file: FileRecord,
    project: Option<String>,
    stem: String,
    shingles: HashSet<String>,
    char_count: i64,
}

/// Scans indexed files to rebuild exact duplicates, near duplicates, version candidates, and file relationships.
pub fn run_duplicate_and_version_scan(db: &Database) -> AppResult<DuplicateScanSummary> {
    let now = Utc::now().to_rfc3339();
    let files = db.list_files(None, None, 10_000, 0)?;

    // Load extracted text + project info for text-bearing files
    let mut text_entries: Vec<FileTextEntry> = Vec::new();
    for f in &files {
        let chunks = db.get_extracted_chunks(f.id, 10)?;
        let combined: String = chunks
            .iter()
            .map(|c| c.content_text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let char_count: i64 = chunks.iter().map(|c| c.char_count).sum();
        if !combined.trim().is_empty() {
            let project = db
                .get_file_analysis(f.id)?
                .and_then(|a| a.project_or_subject);
            text_entries.push(FileTextEntry {
                file: f.clone(),
                project,
                stem: normalize_version_stem(&f.filename),
                shingles: build_shingles(&combined),
                char_count,
            });
        }
    }

    // 1. Exact duplicates: identical BLAKE3 hash (count >= 2)
    let mut by_hash: HashMap<String, Vec<&FileRecord>> = HashMap::new();
    for f in &files {
        by_hash.entry(f.blake3_hash.clone()).or_default().push(f);
    }
    let exact_groups: Vec<(String, Vec<i64>)> = by_hash
        .into_iter()
        .filter(|(_, list)| list.len() >= 2)
        .map(|(hash, list)| (hash, list.into_iter().map(|f| f.id).collect()))
        .collect();

    // 2. Pairwise text comparison for Near Duplicates & Version Candidates (distinct hashes only!)
    let mut version_adj: HashMap<usize, HashSet<usize>> = HashMap::new();
    let mut near_adj: HashMap<usize, HashSet<usize>> = HashMap::new();
    let mut pair_scores: HashMap<(usize, usize), f64> = HashMap::new();
    let mut relationships: Vec<(i64, i64, String, f64, String)> = Vec::new();

    for i in 0..text_entries.len() {
        for j in (i + 1)..text_entries.len() {
            let a = &text_entries[i];
            let b = &text_entries[j];
            if a.file.blake3_hash == b.file.blake3_hash {
                continue; // Already captured as exact duplicates
            }

            let sim = jaccard_similarity(&a.shingles, &b.shingles);
            let same_stem = !a.stem.is_empty() && a.stem == b.stem;
            let same_project = a.project.is_some() && a.project == b.project;

            if same_stem && sim >= VERSION_STEM_SIMILARITY_THRESHOLD {
                version_adj.entry(i).or_default().insert(j);
                version_adj.entry(j).or_default().insert(i);
                pair_scores.insert((i, j), sim);

                let (older, newer) = if a.file.modified_at_fs <= b.file.modified_at_fs {
                    (&a.file, &b.file)
                } else {
                    (&b.file, &a.file)
                };
                relationships.push((
                    newer.id,
                    older.id,
                    "possible_updated_version".to_string(),
                    sim.clamp(0.5, 0.99),
                    format!(
                        "Similar filename stem ('{}') and {:.0}% text overlap (suggested).",
                        a.stem,
                        sim * 100.0
                    ),
                ));
                relationships.push((
                    older.id,
                    newer.id,
                    "possible_previous_version".to_string(),
                    sim.clamp(0.5, 0.99),
                    format!(
                        "Earlier revision candidate for '{}' ({:.0}% text overlap, suggested).",
                        newer.filename,
                        sim * 100.0
                    ),
                ));
            } else if sim >= NEAR_DUPLICATE_THRESHOLD {
                near_adj.entry(i).or_default().insert(j);
                near_adj.entry(j).or_default().insert(i);
                pair_scores.insert((i, j), sim);

                let reason = format!("Very high content overlap ({:.0}% text similarity).", sim * 100.0);
                relationships.push((
                    a.file.id,
                    b.file.id,
                    "similar_content".to_string(),
                    sim,
                    reason.clone(),
                ));
                relationships.push((
                    b.file.id,
                    a.file.id,
                    "similar_content".to_string(),
                    sim,
                    reason,
                ));
            } else if same_project && sim >= VERSION_TOPIC_SIMILARITY_THRESHOLD {
                version_adj.entry(i).or_default().insert(j);
                version_adj.entry(j).or_default().insert(i);
                pair_scores.insert((i, j), sim);

                relationships.push((
                    a.file.id,
                    b.file.id,
                    "same_project".to_string(),
                    sim,
                    format!(
                        "Shared project ({}) with {:.0}% text overlap (suggested).",
                        a.project.as_deref().unwrap_or(""),
                        sim * 100.0
                    ),
                ));
            }
        }
    }

    let version_components = connected_components(&version_adj);
    let near_components = connected_components(&near_adj);

    // Persist into SQLite transactionally (preserve previously reviewed group_keys)
    db.with_conn_mut(|conn| {
        let mut reviewed_keys: HashSet<String> = HashSet::new();
        {
            let mut stmt = conn.prepare(
                "SELECT group_type || ':' || group_key FROM duplicate_groups WHERE reviewed = 1",
            )?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for r in rows {
                reviewed_keys.insert(r?);
            }
        }

        let tx = conn.transaction()?;
        tx.execute("DELETE FROM duplicate_groups", [])?;
        tx.execute("DELETE FROM file_relationships", [])?;

        // Insert exact duplicate groups
        for (hash, member_ids) in &exact_groups {
            let reviewed = if reviewed_keys.contains(&format!("exact:{hash}")) { 1 } else { 0 };
            tx.execute(
                "INSERT INTO duplicate_groups (group_type, group_key, similarity_score, reviewed, created_at)
                 VALUES ('exact', ?1, 1.0, ?2, ?3)",
                params![hash, reviewed, now],
            )?;
            let gid = tx.last_insert_rowid();
            for fid in member_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO duplicate_members (group_id, file_id, role_hint)
                     VALUES (?1, ?2, 'copy')",
                    params![gid, fid],
                )?;
            }
        }

        // Insert version candidate groups (ordered chronologically: newest -> likely_newest)
        for comp in &version_components {
            let mut sorted = comp.clone();
            sorted.sort_by(|&a, &b| {
                text_entries[a]
                    .file
                    .modified_at_fs
                    .cmp(&text_entries[b].file.modified_at_fs)
                    .then_with(|| text_entries[a].char_count.cmp(&text_entries[b].char_count))
            });
            let key = format!("ver:{}", text_entries[sorted[0]].stem);
            let avg_sim = avg_component_score(&sorted, &pair_scores);
            let reviewed = if reviewed_keys.contains(&format!("version_candidate:{key}")) {
                1
            } else {
                0
            };
            tx.execute(
                "INSERT INTO duplicate_groups (group_type, group_key, similarity_score, reviewed, created_at)
                 VALUES ('version_candidate', ?1, ?2, ?3, ?4)",
                params![key, avg_sim, reviewed, now],
            )?;
            let gid = tx.last_insert_rowid();
            let last_idx = sorted.len().saturating_sub(1);
            for (pos, &idx) in sorted.iter().enumerate() {
                let role = if pos == last_idx { "likely_newest" } else { "older" };
                tx.execute(
                    "INSERT OR IGNORE INTO duplicate_members (group_id, file_id, role_hint)
                     VALUES (?1, ?2, ?3)",
                    params![gid, text_entries[idx].file.id, role],
                )?;
            }
        }

        // Insert near duplicate groups
        for comp in &near_components {
            let mut ids: Vec<i64> = comp.iter().map(|&idx| text_entries[idx].file.id).collect();
            ids.sort();
            let key = format!(
                "near:{}",
                ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join("-")
            );
            let avg_sim = avg_component_score(comp, &pair_scores);
            let reviewed = if reviewed_keys.contains(&format!("near:{key}")) { 1 } else { 0 };
            tx.execute(
                "INSERT INTO duplicate_groups (group_type, group_key, similarity_score, reviewed, created_at)
                 VALUES ('near', ?1, ?2, ?3, ?4)",
                params![key, avg_sim, reviewed, now],
            )?;
            let gid = tx.last_insert_rowid();
            for &idx in comp {
                tx.execute(
                    "INSERT OR IGNORE INTO duplicate_members (group_id, file_id, role_hint)
                     VALUES (?1, ?2, 'copy')",
                    params![gid, text_entries[idx].file.id],
                )?;
            }
        }

        // Insert candidate file relationships
        for (src, tgt, rtype, conf, rationale) in &relationships {
            tx.execute(
                "INSERT OR REPLACE INTO file_relationships
                 (source_file_id, target_file_id, relation_type, confidence, rationale, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![src, tgt, rtype, conf, rationale, now],
            )?;
        }

        tx.commit()?;
        Ok(())
    })?;

    Ok(DuplicateScanSummary {
        exact_groups: exact_groups.len(),
        near_groups: near_components.len(),
        version_groups: version_components.len(),
        relationships_found: relationships.len(),
    })
}

fn connected_components(adj: &HashMap<usize, HashSet<usize>>) -> Vec<Vec<usize>> {
    let mut visited = HashSet::new();
    let mut comps = Vec::new();
    for &start in adj.keys() {
        if visited.contains(&start) {
            continue;
        }
        let mut stack = vec![start];
        let mut comp = Vec::new();
        while let Some(node) = stack.pop() {
            if !visited.insert(node) {
                continue;
            }
            comp.push(node);
            if let Some(neighbors) = adj.get(&node) {
                for &n in neighbors {
                    if !visited.contains(&n) {
                        stack.push(n);
                    }
                }
            }
        }
        if comp.len() >= 2 {
            comps.push(comp);
        }
    }
    comps
}

fn avg_component_score(comp: &[usize], scores: &HashMap<(usize, usize), f64>) -> f64 {
    let mut total = 0.0;
    let mut count = 0usize;
    for i in 0..comp.len() {
        for j in (i + 1)..comp.len() {
            let (a, b) = if comp[i] < comp[j] {
                (comp[i], comp[j])
            } else {
                (comp[j], comp[i])
            };
            if let Some(&s) = scores.get(&(a, b)) {
                total += s;
                count += 1;
            }
        }
    }
    if count == 0 {
        0.0
    } else {
        total / count as f64
    }
}

/// Computes an extracted-text line diff and metadata comparison between two indexed files.
pub fn compare_two_files(
    db: &Database,
    left_file_id: i64,
    right_file_id: i64,
) -> AppResult<FileComparisonDto> {
    let left_file = db
        .get_file_by_id(left_file_id)?
        .ok_or_else(|| AppError::NotFound(format!("File {left_file_id} not found")))?;
    let right_file = db
        .get_file_by_id(right_file_id)?
        .ok_or_else(|| AppError::NotFound(format!("File {right_file_id} not found")))?;

    let left_text: String = db
        .get_extracted_chunks(left_file_id, 50)?
        .into_iter()
        .map(|c| c.content_text)
        .collect::<Vec<_>>()
        .join("\n");
    let right_text: String = db
        .get_extracted_chunks(right_file_id, 50)?
        .into_iter()
        .map(|c| c.content_text)
        .collect::<Vec<_>>()
        .join("\n");

    let diff = TextDiff::from_lines(&left_text, &right_text);
    let mut lines = Vec::new();
    let mut added_lines = 0usize;
    let mut removed_lines = 0usize;
    let mut unchanged_lines = 0usize;

    for change in diff.iter_all_changes() {
        let kind = match change.tag() {
            ChangeTag::Equal => {
                unchanged_lines += 1;
                "equal"
            }
            ChangeTag::Delete => {
                removed_lines += 1;
                "delete"
            }
            ChangeTag::Insert => {
                added_lines += 1;
                "insert"
            }
        };
        lines.push(DiffLineDto {
            kind: kind.to_string(),
            old_line: change.old_index().map(|i| i + 1),
            new_line: change.new_index().map(|i| i + 1),
            content: change.value().trim_end_matches(&['\r', '\n'][..]).to_string(),
        });
    }

    Ok(FileComparisonDto {
        same_hash: left_file.blake3_hash == right_file.blake3_hash,
        size_diff_bytes: right_file.size_bytes - left_file.size_bytes,
        left_char_count: left_text.chars().count(),
        right_char_count: right_text.chars().count(),
        left_file,
        right_file,
        added_lines,
        removed_lines,
        unchanged_lines,
        lines,
    })
}

/// Moves a user-confirmed duplicate file to the OS Trash / Recycle Bin (never permanent delete),
/// logs `operation_history`, and cleans up SQLite + FTS5.
pub fn trash_file_with_confirmation(
    db: &Database,
    file_id: i64,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::InvalidPath(
            "Explicit user confirmation is required before moving a file to Trash.".to_string(),
        ));
    }

    let file = db
        .get_file_by_id(file_id)?
        .ok_or_else(|| AppError::NotFound(format!("File {file_id} not found")))?;
    let roots = db.list_folders()?;
    let safe_path = ensure_within_roots(Path::new(&file.path), &roots)?;

    trash::delete(&safe_path)
        .map_err(|e| AppError::Internal(format!("Failed to move file to OS Trash: {e}")))?;

    let batch_id = Uuid::new_v4().to_string();
    db.log_operation_history(
        &batch_id,
        "trash",
        Some(file.id),
        &file.path,
        None,
        &file.blake3_hash,
    )?;
    db.delete_file_by_path(&file.path)?;
    Ok(())
}

/// Safely archives an older version into a target subfolder inside indexed roots (no silent overwrite).
pub fn archive_file_to_dir(
    db: &Database,
    file_id: i64,
    archive_dir: &str,
    confirmed: bool,
) -> AppResult<String> {
    if !confirmed {
        return Err(AppError::InvalidPath(
            "Explicit user confirmation is required before archiving a file.".to_string(),
        ));
    }

    let file = db
        .get_file_by_id(file_id)?
        .ok_or_else(|| AppError::NotFound(format!("File {file_id} not found")))?;
    let roots = db.list_folders()?;
    let safe_src = ensure_within_roots(Path::new(&file.path), &roots)?;

    let dest_dir = PathBuf::from(archive_dir);
    std::fs::create_dir_all(&dest_dir)?;
    let safe_dest_dir = ensure_within_roots(&dest_dir, &roots)?;
    let target_path = safe_dest_dir.join(&file.filename);

    if target_path.exists() {
        return Err(AppError::InvalidPath(format!(
            "Target already exists (refusing to overwrite): {}",
            target_path.display()
        )));
    }

    std::fs::rename(&safe_src, &target_path)?;
    let target_canon = canonicalize_clean(&target_path)?;
    let target_str = target_canon.to_string_lossy().to_string();

    let batch_id = Uuid::new_v4().to_string();
    db.log_operation_history(
        &batch_id,
        "move",
        Some(file.id),
        &file.path,
        Some(&target_str),
        &file.blake3_hash,
    )?;
    db.update_file_path(file.id, &target_str, &file.filename)?;

    Ok(target_str)
}
