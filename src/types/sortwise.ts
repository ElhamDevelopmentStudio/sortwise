export interface FolderRecord {
  id: number;
  path: string;
  enabled: boolean;
  exclude_patterns: string[];
  last_scanned_at: string | null;
  created_at: string;
  file_count: number;
}

export interface FileRecord {
  id: number;
  folder_id: number;
  path: string;
  filename: string;
  extension: string;
  size_bytes: number;
  mime_type: string | null;
  created_at_fs: string | null;
  modified_at_fs: string;
  blake3_hash: string;
  index_status: "pending" | "indexed" | "metadata_only" | "error" | "excluded" | string;
  ai_status: "pending" | "enriched" | "skipped" | "error" | string;
  error_message: string | null;
  updated_at: string;
  category: string | null;
  description: string | null;
}

export interface ExtractedChunk {
  chunk_index: number;
  content_text: string;
  page_or_section: string | null;
  char_count: number;
}

export interface TagRecord {
  name: string;
  source: "ai" | "user" | string;
}

export interface CategoryRecord {
  id: number;
  name: string;
  is_default: boolean;
}

export interface FileAnalysisRecord {
  analyzed_hash: string;
  description: string;
  category: string;
  project_or_subject: string | null;
  document_type: string | null;
  model_used: string;
  analyzed_at: string;
}

export interface ProviderConfigRecord {
  id: number;
  name: string;
  preset: "deepseek" | "glm" | "openai" | "custom" | string;
  base_url: string;
  model_name: string;
  timeout_secs: number;
  max_concurrency: number;
  enabled: boolean;
  has_api_key: boolean;
}

export interface ProvidersOverviewDto {
  ai_enabled: boolean;
  providers: ProviderConfigRecord[];
}

export interface SaveProviderInput {
  id?: number | null;
  name?: string | null;
  preset: string;
  base_url: string;
  model_name: string;
  timeout_secs: number;
  max_concurrency: number;
  enabled: boolean;
  api_key?: string | null;
}

export interface IndexingStatusSummary {
  state: "idle" | "indexing" | "paused" | string;
  total_files: number;
  indexed_files: number;
  metadata_only_files: number;
  error_files: number;
  pending_jobs: number;
  running_jobs: number;
  failed_jobs: number;
}

export interface SearchFilters {
  folder_id?: number | null;
  extension?: string | null;
  category?: string | null;
  modified_after?: string | null;
  min_size?: number | null;
  max_size?: number | null;
  mode?: "auto" | "exact" | "semantic" | string;
  limit?: number;
}

export interface SearchResultItem {
  file: FileRecord;
  excerpt: string;
  match_reason: string;
  rank_score: number;
}

export interface HybridSearchResponse {
  results: SearchResultItem[];
  mode_used: "hybrid_ai" | "local_fts5" | "offline_fallback" | string;
  interpreted_terms: string[];
  fallback_reason: string | null;
}

export interface FileRelationshipRecord {
  target_file_id: number;
  target_filename: string;
  target_path: string;
  relation_type: string;
  confidence: number;
  rationale: string;
}

export interface DuplicateMemberDto {
  file: FileRecord;
  role_hint: "likely_newest" | "older" | "copy" | string | null;
  char_count: number;
}

export interface DuplicateGroupDto {
  id: number;
  group_type: "exact" | "near" | "version_candidate" | string;
  group_key: string;
  similarity_score: number | null;
  reviewed: boolean;
  created_at: string;
  members: DuplicateMemberDto[];
}

export interface DuplicateScanSummary {
  exact_groups: number;
  near_groups: number;
  version_groups: number;
  relationships_found: number;
}

export interface DiffLineDto {
  kind: "equal" | "delete" | "insert" | string;
  old_line: number | null;
  new_line: number | null;
  content: string;
}

export interface FileComparisonDto {
  left_file: FileRecord;
  right_file: FileRecord;
  same_hash: boolean;
  size_diff_bytes: number;
  left_char_count: number;
  right_char_count: number;
  added_lines: number;
  removed_lines: number;
  unchanged_lines: number;
  lines: DiffLineDto[];
}

export interface FileDetailsDto {
  file: FileRecord;
  analysis: FileAnalysisRecord | null;
  tags: TagRecord[];
  relationships: FileRelationshipRecord[];
  preview_chunks: ExtractedChunk[];
  total_chunks: number;
}

export interface OrganizationSuggestionDto {
  id: number;
  file_id: number;
  filename: string;
  current_path: string;
  action_type: "move" | "rename" | "move_and_rename" | "review_obsolete" | string;
  proposed_path: string | null;
  reason: string;
  status: "pending" | "approved" | "rejected" | "applied" | string;
  category: string | null;
  created_at: string;
}

export interface ProposedOperation {
  suggestion_id?: number | null;
  file_id: number;
  op_type: string;
  target_path: string;
}

export interface PreflightItem {
  suggestion_id: number | null;
  file_id: number;
  filename: string;
  source_path: string;
  target_path: string;
  op_type: string;
  valid: boolean;
  conflict_reason: string | null;
}

export interface PreflightReport {
  all_valid: boolean;
  items: PreflightItem[];
}

export interface ExecutedBatchResult {
  batch_id: string;
  applied_count: number;
  skipped_count: number;
}

export type ConflictStrategy = "abort" | "auto_rename" | "skip";

export interface PlaybookRecord {
  id: number;
  folder_id: number;
  name: string;
  mode: "organize" | "rename" | string;
  instruction: string;
  last_run_at: string | null;
  created_at: string;
}

export interface FolderAliasRecord {
  id: number;
  folder_id: number;
  alias_term: string;
  canonical_name: string;
  created_at: string;
}

export interface SavedViewRecord {
  id: number;
  name: string;
  query: string;
  folder_id: number | null;
  category: string;
  extension: string;
  date_preset: string;
  min_size_bytes: number | null;
  is_builtin: boolean;
  created_at: string;
}

export interface OcrSettingsDto {
  enabled: boolean;
  available: boolean;
}

export interface OperationHistoryItemDto {
  id: number;
  batch_id: string;
  op_type: string;
  file_id: number | null;
  source_path: string;
  target_path: string | null;
  undone: boolean;
  executed_at: string;
}

export interface OperationBatchDto {
  batch_id: string;
  executed_at: string;
  run_label: string | null;
  undone: boolean;
  can_undo: boolean;
  operations: OperationHistoryItemDto[];
}

export interface OrganizationRunSnapshot {
  run_id: string;
  folder_id: number;
  status: "idle" | "planning" | "running" | "completed" | "cancelled" | "failed" | string;
  run_label: string | null;
  total_files: number;
  processed_files: number;
  suggestions_found: number;
  failed_chunks: number;
  error: string | null;
}

export interface ApplyProgressEvent {
  completed: number;
  total: number;
  current_filename: string;
}

export interface DashboardSummaryDto {
  total_files: number;
  indexed_files: number;
  metadata_only_files: number;
  error_files: number;
  folder_count: number;
  duplicate_group_count: number;
  pending_suggestion_count: number;
  recent_files: FileRecord[];
  error_records: FileRecord[];
}
