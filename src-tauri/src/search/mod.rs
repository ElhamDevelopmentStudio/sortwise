use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::ai::{LlmProvider, RerankCandidate};
use crate::db::{
    Database, ExtractedChunk, FileAnalysisRecord, FileRecord, FileRelationshipRecord, TagRecord,
};
use crate::error::AppResult;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchFilters {
    pub folder_id: Option<i64>,
    pub extension: Option<String>,
    pub category: Option<String>,
    pub modified_after: Option<String>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub mode: Option<String>, // "auto" | "exact" | "semantic"
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResultItem {
    pub file: FileRecord,
    pub excerpt: String,
    pub match_reason: String,
    pub rank_score: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HybridSearchResponse {
    pub results: Vec<SearchResultItem>,
    pub mode_used: String, // "hybrid_ai" | "local_fts5" | "offline_fallback"
    pub interpreted_terms: Vec<String>,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDetailsDto {
    pub file: FileRecord,
    pub analysis: Option<FileAnalysisRecord>,
    pub tags: Vec<TagRecord>,
    pub relationships: Vec<FileRelationshipRecord>,
    pub preview_chunks: Vec<ExtractedChunk>,
    pub total_chunks: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardSummaryDto {
    pub total_files: i64,
    pub indexed_files: i64,
    pub metadata_only_files: i64,
    pub error_files: i64,
    pub folder_count: i64,
    pub duplicate_group_count: i64,
    pub pending_suggestion_count: i64,
    pub recent_files: Vec<FileRecord>,
    pub error_records: Vec<FileRecord>,
}

const QUERY_STOP_WORDS: &[&str] = &[
    "find", "show", "me", "the", "a", "an", "and", "or", "of", "in", "on", "to", "for", "with",
    "from", "by", "at", "is", "are", "was", "were", "where", "which", "that", "this", "my", "i",
    "we", "all", "its", "it", "how", "what", "does", "do", "file", "files", "document",
    "documents", "doc", "docs", "folder", "discussed", "discuss", "about", "related", "probably",
    "latest", "version",
];

/// Converts a raw user query into a safe FTS5 MATCH expression.
/// Filters conversational stop-words when the query looks like a natural-language sentence
/// so offline FTS5 search stays effective without an LLM.
pub fn build_fts5_query(raw: &str) -> Option<String> {
    let all_tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(|t| t.replace('"', ""))
        .collect();

    if all_tokens.is_empty() {
        return None;
    }

    let content_tokens: Vec<String> = if all_tokens.len() >= 4 {
        all_tokens
            .iter()
            .filter(|t| !QUERY_STOP_WORDS.contains(&t.to_lowercase().as_str()))
            .cloned()
            .collect()
    } else {
        all_tokens.clone()
    };

    let chosen = if content_tokens.is_empty() {
        all_tokens
    } else {
        content_tokens
    };

    let quoted: Vec<String> = chosen.into_iter().map(|t| format!("\"{t}\"*")).collect();
    Some(quoted.join(" AND "))
}

/// Builds a broader OR FTS5 query from expanded semantic keywords so natural-language queries
/// recall relevant files even when exact phrasing differs.
pub fn build_fts5_or_query(terms: &[String]) -> Option<String> {
    let mut tokens = Vec::new();
    for term in terms {
        for piece in term.split(|c: char| !c.is_alphanumeric() && c != '_') {
            let trimmed = piece.trim();
            if trimmed.len() >= 2 {
                let quoted = format!("\"{}\"*", trimmed.replace('"', ""));
                if !tokens.contains(&quoted) {
                    tokens.push(quoted);
                }
            }
        }
    }
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" OR "))
    }
}

pub fn search_local_fts5(
    db: &Database,
    raw_query: &str,
    filters: &SearchFilters,
) -> AppResult<Vec<SearchResultItem>> {
    let limit = filters.limit.unwrap_or(50).clamp(1, 200);
    let Some(fts_query) = build_fts5_query(raw_query) else {
        let files = db.list_files(filters.folder_id, filters.extension.as_deref(), limit, 0)?;
        return Ok(files
            .into_iter()
            .filter(|f| {
                if let Some(ref cat) = filters.category {
                    if !cat.is_empty() {
                        return f.category.as_deref().unwrap_or("") == cat;
                    }
                }
                true
            })
            .map(|file| SearchResultItem {
                file,
                excerpt: String::new(),
                match_reason: "Recent file".to_string(),
                rank_score: 0.0,
            })
            .collect());
    };

    execute_fts5_query(db, &fts_query, filters, limit)
}

fn execute_fts5_query(
    db: &Database,
    fts_query: &str,
    filters: &SearchFilters,
    limit: i64,
) -> AppResult<Vec<SearchResultItem>> {
    db.with_conn(|conn| {
        let mut sql = String::from(
            "SELECT f.id, f.folder_id, f.path, f.filename, f.extension, f.size_bytes,
                    f.mime_type, f.created_at_fs, f.modified_at_fs, f.blake3_hash,
                    f.index_status, f.ai_status, f.error_message, f.updated_at,
                    a.category, a.description,
                    snippet(extracted_contents_fts, 3, '[[', ']]', ' ... ', 28) AS content_excerpt,
                    bm25(extracted_contents_fts, 0.0, 6.0, 1.5, 2.5, 3.5, 4.5) AS score
             FROM extracted_contents_fts
             JOIN files f ON f.id = extracted_contents_fts.file_id
             LEFT JOIN file_analyses a ON a.file_id = f.id
             WHERE extracted_contents_fts MATCH ?
               AND f.index_status != 'excluded'",
        );

        let mut params: Vec<rusqlite::types::Value> = vec![fts_query.to_string().into()];

        if let Some(fid) = filters.folder_id {
            sql.push_str(" AND f.folder_id = ?");
            params.push(fid.into());
        }
        if let Some(ref ext) = filters.extension {
            if !ext.is_empty() {
                sql.push_str(" AND LOWER(f.extension) = LOWER(?)");
                params.push(ext.clone().into());
            }
        }
        if let Some(ref cat) = filters.category {
            if !cat.is_empty() {
                sql.push_str(" AND a.category = ?");
                params.push(cat.clone().into());
            }
        }
        if let Some(ref after) = filters.modified_after {
            if !after.is_empty() {
                sql.push_str(" AND f.modified_at_fs >= ?");
                params.push(after.clone().into());
            }
        }
        if let Some(min_s) = filters.min_size {
            sql.push_str(" AND f.size_bytes >= ?");
            params.push(min_s.into());
        }
        if let Some(max_s) = filters.max_size {
            sql.push_str(" AND f.size_bytes <= ?");
            params.push(max_s.into());
        }

        sql.push_str(" ORDER BY score ASC LIMIT ?");
        params.push(limit.into());

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let file = Database::map_file_row(row)?;
            let excerpt: String = row.get(16).unwrap_or_default();
            let score: f64 = row.get(17).unwrap_or(0.0);
            let match_reason = if !excerpt.trim().is_empty() {
                "Matched extracted document content (FTS5)".to_string()
            } else {
                "Matched filename, path, or tags (FTS5)".to_string()
            };
            Ok(SearchResultItem {
                file,
                excerpt,
                match_reason,
                rank_score: score,
            })
        })?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r?);
        }
        Ok(results)
    })
}

/// Hybrid natural-language search:
/// 1. If mode == "exact" or query is empty -> local SQLite FTS5.
/// 2. If AI provider is available -> LLM expands query intent -> FTS5 retrieves candidates ->
///    LLM reranks & explains matches while preserving verbatim FTS5 excerpts.
/// 3. If AI provider is unavailable or errors -> instant fallback to local SQLite FTS5.
pub fn search_hybrid(
    db: &Database,
    raw_query: &str,
    filters: &SearchFilters,
    provider: Option<&dyn LlmProvider>,
) -> AppResult<HybridSearchResponse> {
    let trimmed = raw_query.trim();
    let requested_mode = filters.mode.as_deref().unwrap_or("auto");

    if trimmed.is_empty() || requested_mode == "exact" {
        let results = search_local_fts5(db, trimmed, filters)?;
        return Ok(HybridSearchResponse {
            results,
            mode_used: "local_fts5".to_string(),
            interpreted_terms: vec![],
            fallback_reason: None,
        });
    }

    let Some(llm) = provider else {
        let results = search_local_fts5(db, trimmed, filters)?;
        return Ok(HybridSearchResponse {
            results,
            mode_used: "local_fts5".to_string(),
            interpreted_terms: vec![],
            fallback_reason: if requested_mode == "semantic" {
                Some("AI provider not enabled; using local FTS5 search.".to_string())
            } else {
                None
            },
        });
    };

    let categories: Vec<String> = db
        .list_categories()?
        .into_iter()
        .map(|c| c.name)
        .collect();

    let expansion = match llm.expand_query(trimmed, &categories) {
        Ok(exp) => exp,
        Err(e) => {
            // Instant offline fallback
            let results = search_local_fts5(db, trimmed, filters)?;
            return Ok(HybridSearchResponse {
                results,
                mode_used: "offline_fallback".to_string(),
                interpreted_terms: vec![],
                fallback_reason: Some(format!("AI unavailable ({e}); fell back to local FTS5.")),
            });
        }
    };

    let mut effective_filters = filters.clone();
    if effective_filters.extension.is_none() {
        effective_filters.extension = expansion.inferred_extension.clone();
    }
    if effective_filters.category.is_none() {
        effective_filters.category = expansion.inferred_category.clone();
    }

    // Retrieve candidates using expanded OR query; if LLM-inferred filters are too strict,
    // immediately relax back to the user's explicit filters before falling back to raw FTS5.
    let mut candidates = if let Some(or_q) = build_fts5_or_query(&expansion.keywords) {
        let mut hits = execute_fts5_query(db, &or_q, &effective_filters, 25)?;
        if hits.is_empty()
            && (expansion.inferred_category.is_some() || expansion.inferred_extension.is_some())
        {
            hits = execute_fts5_query(db, &or_q, filters, 25)?;
        }
        hits
    } else {
        vec![]
    };
    if candidates.is_empty() {
        candidates = search_local_fts5(db, trimmed, filters)?;
    }

    // Ensure every candidate has a verbatim excerpt from extracted_contents if FTS5 snippet was empty
    for item in &mut candidates {
        if item.excerpt.trim().is_empty() {
            if let Ok(chunks) = db.get_extracted_chunks(item.file.id, 1) {
                if let Some(first) = chunks.first() {
                    let snippet: String = first.content_text.chars().take(240).collect();
                    item.excerpt = snippet;
                }
            }
        }
    }

    let rerank_inputs: Vec<RerankCandidate> = candidates
        .iter()
        .take(15)
        .map(|c| RerankCandidate {
            file_id: c.file.id,
            filename: c.file.filename.clone(),
            path: c.file.path.clone(),
            category: c.file.category.clone(),
            description: c.file.description.clone(),
            excerpt: c.excerpt.clone(),
        })
        .collect();

    match llm.rerank_candidates(trimmed, &rerank_inputs) {
        Ok(reranked) if !reranked.is_empty() => {
            let mut by_id: HashMap<i64, SearchResultItem> = candidates
                .into_iter()
                .map(|item| (item.file.id, item))
                .collect();

            let mut ordered = Vec::new();
            for hit in reranked {
                if let Some(mut item) = by_id.remove(&hit.file_id) {
                    item.rank_score = hit.score;
                    if !hit.reason.trim().is_empty() {
                        item.match_reason = hit.reason;
                    }
                    ordered.push(item);
                }
            }
            // Append any remaining candidates below reranked hits
            for (_, rem) in by_id {
                ordered.push(rem);
            }
            ordered.sort_by(|a, b| {
                b.rank_score
                    .partial_cmp(&a.rank_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            Ok(HybridSearchResponse {
                results: ordered,
                mode_used: "hybrid_ai".to_string(),
                interpreted_terms: expansion.keywords,
                fallback_reason: None,
            })
        }
        Ok(_) => Ok(HybridSearchResponse {
            results: candidates,
            mode_used: "hybrid_ai".to_string(),
            interpreted_terms: expansion.keywords,
            fallback_reason: None,
        }),
        Err(e) => Ok(HybridSearchResponse {
            results: candidates,
            mode_used: "offline_fallback".to_string(),
            interpreted_terms: expansion.keywords,
            fallback_reason: Some(format!("AI rerank failed ({e}); showing FTS5 order.")),
        }),
    }
}

pub fn get_file_details(db: &Database, file_id: i64) -> AppResult<Option<FileDetailsDto>> {
    let Some(file) = db.get_file_by_id(file_id)? else {
        return Ok(None);
    };
    let analysis = db.get_file_analysis(file_id)?;
    let tags = db.get_file_tags(file_id)?;
    let relationships = db.get_file_relationships(file_id)?;
    let preview_chunks = db.get_extracted_chunks(file_id, 5)?;
    let total_chunks: i64 = db.with_conn(|conn| {
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM extracted_contents WHERE file_id = ?1",
            rusqlite::params![file_id],
            |r| r.get(0),
        )?;
        Ok(count)
    })?;

    Ok(Some(FileDetailsDto {
        file,
        analysis,
        tags,
        relationships,
        preview_chunks,
        total_chunks,
    }))
}
