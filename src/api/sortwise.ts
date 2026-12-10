import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  ApplyProgressEvent,
  CategoryRecord,
  ConflictStrategy,
  DashboardSummaryDto,
  DuplicateGroupDto,
  DuplicateScanSummary,
  ExecutedBatchResult,
  FileComparisonDto,
  FileDetailsDto,
  FileRecord,
  FolderAliasRecord,
  FolderRecord,
  HybridSearchResponse,
  IndexingStatusSummary,
  OcrSettingsDto,
  OperationBatchDto,
  OrganizationRunSnapshot,
  OrganizationSuggestionDto,
  PlaybookRecord,
  PreflightReport,
  ProposedOperation,
  ProviderConfigRecord,
  ProvidersOverviewDto,
  SavedViewRecord,
  SaveProviderInput,
  SearchFilters,
  TagRecord,
} from "../types/sortwise";

export async function pickFolderDialog(): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title: "Select folder to index",
  });
  return typeof selected === "string" ? selected : null;
}

export const sortwiseApi = {
  listFolders: () => invoke<FolderRecord[]>("list_folders"),
  addFolder: (path: string, excludePatterns?: string[]) =>
    invoke<FolderRecord>("add_folder", { path, excludePatterns: excludePatterns ?? null }),
  removeFolder: (folderId: number) => invoke<void>("remove_folder", { folderId }),
  updateFolderExclusions: (folderId: number, patterns: string[]) =>
    invoke<void>("update_folder_exclusions", { folderId, patterns }),
  triggerRescan: (folderId?: number) =>
    invoke<void>("trigger_rescan", { folderId: folderId ?? null }),
  pauseIndexing: () => invoke<IndexingStatusSummary>("pause_indexing"),
  resumeIndexing: () => invoke<IndexingStatusSummary>("resume_indexing"),
  cancelIndexing: () => invoke<IndexingStatusSummary>("cancel_indexing"),
  getIndexingStatus: () => invoke<IndexingStatusSummary>("get_indexing_status"),

  searchFiles: (query: string, filters?: SearchFilters) =>
    invoke<HybridSearchResponse>("search_files", { query, filters: filters ?? null }),
  listFiles: (folderId?: number | null, extension?: string | null, limit = 150, offset = 0) =>
    invoke<FileRecord[]>("list_files", {
      folderId: folderId ?? null,
      extension: extension ?? null,
      limit,
      offset,
    }),
  getFileDetails: (fileId: number) => invoke<FileDetailsDto>("get_file_details", { fileId }),
  excludeFile: (fileId: number) => invoke<void>("exclude_file", { fileId }),
  getDashboardSummary: () => invoke<DashboardSummaryDto>("get_dashboard_summary"),
  openFileInOs: (fileId: number) => invoke<void>("open_file_in_os", { fileId }),
  revealFileInOs: (fileId: number) => invoke<void>("reveal_file_in_os", { fileId }),

  // Phase 2: AI Provider, Categories & Tags
  listProvidersOverview: () => invoke<ProvidersOverviewDto>("list_providers_overview"),
  setAiEnabled: (enabled: boolean) => invoke<ProvidersOverviewDto>("set_ai_enabled", { enabled }),
  upsertProvider: (input: SaveProviderInput) =>
    invoke<ProvidersOverviewDto>("upsert_provider", { input }),
  setActiveProvider: (providerId: number) =>
    invoke<ProvidersOverviewDto>("set_active_provider", { providerId }),
  deleteProvider: (providerId: number) =>
    invoke<ProvidersOverviewDto>("delete_provider", { providerId }),
  deleteProviderKey: (providerId: number) =>
    invoke<ProvidersOverviewDto>("delete_provider_key", { providerId }),
  getProviderConfig: () => invoke<ProviderConfigRecord>("get_provider_config"),
  saveProviderConfig: (input: SaveProviderInput) =>
    invoke<ProviderConfigRecord>("save_provider_config", { input }),
  deleteProviderApiKey: () => invoke<ProviderConfigRecord>("delete_provider_api_key"),
  testAiConnection: (input?: SaveProviderInput) =>
    invoke<string>("test_ai_connection", { input: input ?? null }),
  triggerAiEnrichment: () => invoke<number>("trigger_ai_enrichment"),
  analyzeSingleFile: (fileId: number) => invoke<void>("analyze_single_file", { fileId }),
  listCategories: () => invoke<CategoryRecord[]>("list_categories"),
  addCategory: (name: string) => invoke<CategoryRecord>("add_category", { name }),
  deleteCategory: (categoryId: number) => invoke<void>("delete_category", { categoryId }),
  addFileTag: (fileId: number, tagName: string) =>
    invoke<TagRecord[]>("add_file_tag", { fileId, tagName }),
  removeFileTag: (fileId: number, tagName: string) =>
    invoke<TagRecord[]>("remove_file_tag", { fileId, tagName }),

  // Phase 3: Duplicates, Versions & Diff
  runDuplicateScan: () => invoke<DuplicateScanSummary>("run_duplicate_scan"),
  listDuplicateGroups: (groupType?: string | null, includeReviewed = false) =>
    invoke<DuplicateGroupDto[]>("list_duplicate_groups", {
      groupType: groupType ?? null,
      includeReviewed,
    }),
  dismissDuplicateGroup: (groupId: number) =>
    invoke<void>("dismiss_duplicate_group", { groupId }),
  compareFiles: (leftFileId: number, rightFileId: number) =>
    invoke<FileComparisonDto>("compare_files", { leftFileId, rightFileId }),
  trashDuplicateFile: (fileId: number, confirmed: boolean) =>
    invoke<void>("trash_duplicate_file", { fileId, confirmed }),
  archiveDuplicateFile: (fileId: number, archiveDir: string, confirmed: boolean) =>
    invoke<string>("archive_duplicate_file", { fileId, archiveDir, confirmed }),

  // Phase 4: Organization Suggestions, Transactional Ops & Undo
  generateSuggestions: () => invoke<number>("generate_suggestions"),
  planFolderByInstruction: (folderId: number, instruction: string) =>
    invoke<number>("plan_folder_by_instruction", { folderId, instruction }),
  startOrganizationPlan: (folderId: number, instruction: string) =>
    invoke<OrganizationRunSnapshot>("start_organization_plan", { folderId, instruction }),
  startOrganizationRefinement: (instruction: string) =>
    invoke<OrganizationRunSnapshot>("start_organization_refinement", { instruction }),
  startRenamePlan: (folderId: number, instruction: string, onlyNewSince?: string | null) =>
    invoke<OrganizationRunSnapshot>("start_rename_plan", {
      folderId,
      instruction,
      onlyNewSince: onlyNewSince ?? null,
    }),
  listPlaybooks: (folderId?: number | null) =>
    invoke<PlaybookRecord[]>("list_playbooks", { folderId: folderId ?? null }),
  savePlaybook: (folderId: number, name: string, mode: "organize" | "rename", instruction: string) =>
    invoke<PlaybookRecord>("save_playbook", { folderId, name, mode, instruction }),
  deletePlaybook: (playbookId: number) =>
    invoke<void>("delete_playbook", { playbookId }),
  runPlaybook: (playbookId: number, onlyNew: boolean) =>
    invoke<OrganizationRunSnapshot>("run_playbook", { playbookId, onlyNew }),
  listFolderAliases: (folderId: number) =>
    invoke<FolderAliasRecord[]>("list_folder_aliases", { folderId }),
  saveFolderAlias: (folderId: number, aliasTerm: string, canonicalName: string) =>
    invoke<FolderAliasRecord[]>("save_folder_alias", { folderId, aliasTerm, canonicalName }),
  deleteFolderAlias: (aliasId: number) =>
    invoke<void>("delete_folder_alias", { aliasId }),
  cancelOrganizationPlan: () =>
    invoke<OrganizationRunSnapshot>("cancel_organization_plan"),
  getOrganizationPlanStatus: () =>
    invoke<OrganizationRunSnapshot>("get_organization_plan_status"),
  onOrganizationProgress: (
    handler: (snapshot: OrganizationRunSnapshot) => void,
  ): Promise<UnlistenFn> =>
    listen<OrganizationRunSnapshot>("organization:progress", (event) => {
      handler(event.payload);
    }),
  onApplyProgress: (
    handler: (progress: ApplyProgressEvent) => void,
  ): Promise<UnlistenFn> =>
    listen<ApplyProgressEvent>("organization:apply_progress", (event) => {
      handler(event.payload);
    }),
  listSuggestions: (status?: string | null) =>
    invoke<OrganizationSuggestionDto[]>("list_suggestions", { status: status ?? null }),
  updateSuggestion: (
    suggestionId: number,
    status?: string | null,
    proposedPath?: string | null,
  ) =>
    invoke<void>("update_suggestion", {
      suggestionId,
      status: status ?? null,
      proposedPath: proposedPath ?? null,
    }),
  previewOperations: (operations: ProposedOperation[]) =>
    invoke<PreflightReport>("preview_operations", { operations }),
  applyOperations: (
    operations: ProposedOperation[],
    confirmed: boolean,
    runLabel?: string | null,
    conflictStrategy?: ConflictStrategy,
  ) =>
    invoke<ExecutedBatchResult>("apply_operations", {
      operations,
      confirmed,
      runLabel: runLabel ?? null,
      conflictStrategy: conflictStrategy ?? "abort",
    }),
  listOperationHistory: () => invoke<OperationBatchDto[]>("list_operation_history"),
  undoOperationBatch: (batchId: string) =>
    invoke<number>("undo_operation_batch", { batchId }),

  // Local models, OCR, Global Shortcut, Saved Views & Batch Search Actions
  discoverLocalModels: (baseUrl: string) =>
    invoke<string[]>("discover_local_models", { baseUrl }),
  getOcrSettings: () => invoke<OcrSettingsDto>("get_ocr_settings"),
  setOcrEnabled: (enabled: boolean) => invoke<OcrSettingsDto>("set_ocr_enabled", { enabled }),
  getGlobalShortcut: () => invoke<string | null>("get_global_shortcut"),
  setGlobalShortcut: (shortcut: string | null) =>
    invoke<string | null>("set_global_shortcut", { shortcut }),
  listSavedViews: () => invoke<SavedViewRecord[]>("list_saved_views"),
  createSavedView: (input: {
    name: string;
    query: string;
    folderId: number | null;
    category: string;
    extension: string;
    datePreset: string;
    minSizeBytes: number | null;
  }) => invoke<SavedViewRecord[]>("create_saved_view", input),
  deleteSavedView: (viewId: number) => invoke<SavedViewRecord[]>("delete_saved_view", { viewId }),
  batchAddTag: (fileIds: number[], tag: string) =>
    invoke<number>("batch_add_tag", { fileIds, tag }),
  batchExcludeFiles: (fileIds: number[]) =>
    invoke<number>("batch_exclude_files", { fileIds }),
  focusMainFile: (fileId: number) => invoke<void>("focus_main_file", { fileId }),
  onFocusFile: (handler: (fileId: number) => void): Promise<UnlistenFn> =>
    listen<number>("app:focus_file", (event) => {
      handler(event.payload);
    }),
};
