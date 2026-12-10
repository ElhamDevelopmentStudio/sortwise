import { FormEvent, useEffect, useRef, useState } from "react";
import {
  Search,
  FileText,
  Sparkles,
  WifiOff,
  RotateCcw,
  AlignLeft,
  X,
  BookmarkPlus,
  Tag,
  FolderInput,
  EyeOff,
} from "lucide-react";
import { pickFolderDialog, sortwiseApi } from "../api/sortwise";
import { Checkbox, ConfirmDialog, InfoHint, Kbd, Select } from "../components/UiPrimitives";
import type {
  FolderRecord,
  HybridSearchResponse,
  ProposedOperation,
  SavedViewRecord,
} from "../types/sortwise";

interface SearchExplorerViewProps {
  initialQuery: string;
  focusSignal?: number;
  folders: FolderRecord[];
  folderFilter: number | null;
  categoryFilter: string;
  activeSavedView?: SavedViewRecord | null;
  onSavedViewsChanged?: () => void;
  onChangeFolderFilter: (folderId: number | null) => void;
  onChangeCategoryFilter: (category: string) => void;
  selectedFileId: number | null;
  onSelectFile: (fileId: number) => void;
}

const COMMON_EXTENSIONS = ["pdf", "md", "txt", "docx", "xlsx", "pptx", "json", "csv"];

type DatePreset = "" | "day" | "week" | "month" | "year";

function datePresetToIso(preset: DatePreset): string | null {
  if (!preset) return null;
  const now = new Date();
  if (preset === "day") now.setDate(now.getDate() - 1);
  if (preset === "week") now.setDate(now.getDate() - 7);
  if (preset === "month") now.setMonth(now.getMonth() - 1);
  if (preset === "year") now.setFullYear(now.getFullYear() - 1);
  return now.toISOString();
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/// Returns only the clean parent folder trail (e.g. `Documents / Overgeared`), never repeating the filename.
function parentBreadcrumb(fullPath: string, folders: FolderRecord[]): string {
  const norm = fullPath.replace(/\\/g, "/");
  const lastSlash = norm.lastIndexOf("/");
  const parent = lastSlash > 0 ? norm.slice(0, lastSlash) : "";

  for (const f of folders) {
    const fNorm = f.path.replace(/\\/g, "/").replace(/\/$/, "");
    const fName = fNorm.split("/").filter(Boolean).pop() ?? fNorm;
    if (parent.toLowerCase() === fNorm.toLowerCase()) {
      return fName;
    }
    if (parent.toLowerCase().startsWith(`${fNorm.toLowerCase()}/`)) {
      const rest = parent.slice(fNorm.length + 1).replace(/\//g, " / ");
      return `${fName} / ${rest}`;
    }
  }
  const parts = parent.split("/").filter(Boolean);
  return parts.slice(-2).join(" / ");
}

function renderHighlightedExcerpt(excerpt: string) {
  const parts = excerpt.split(/(\[\[.*?\]\])/g);
  return parts.map((part, i) => {
    if (part.startsWith("[[") && part.endsWith("]]")) {
      return (
        <mark key={i} className="bg-sky-500/25 text-sky-200 font-medium rounded px-1">
          {part.slice(2, -2)}
        </mark>
      );
    }
    return <span key={i}>{part}</span>;
  });
}

export function SearchExplorerView({
  initialQuery,
  focusSignal = 0,
  folders,
  folderFilter,
  categoryFilter,
  activeSavedView = null,
  onSavedViewsChanged,
  onChangeFolderFilter,
  onChangeCategoryFilter,
  selectedFileId,
  onSelectFile,
}: SearchExplorerViewProps) {
  const [query, setQuery] = useState(initialQuery);
  const [extFilter, setExtFilter] = useState<string>("");
  const [datePreset, setDatePreset] = useState<DatePreset>("");
  const [minSizeBytes, setMinSizeBytes] = useState<number | null>(null);
  const [showExcerpts, setShowExcerpts] = useState(false);
  const [response, setResponse] = useState<HybridSearchResponse | null>(null);
  const [aiSearching, setAiSearching] = useState(false);
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [savingView, setSavingView] = useState(false);
  const [newViewName, setNewViewName] = useState("");
  const [multiSelectedIds, setMultiSelectedIds] = useState<Set<number>>(new Set());
  const [lastClickedIdx, setLastClickedIdx] = useState<number | null>(null);
  const [batchTagInput, setBatchTagInput] = useState("");
  const [showBatchTag, setShowBatchTag] = useState(false);
  const [batchFeedback, setBatchFeedback] = useState<string | null>(null);
  const [confirmBatch, setConfirmBatch] = useState<
    | { kind: "exclude"; ids: number[] }
    | { kind: "move"; ids: number[]; destDir: string }
    | null
  >(null);
  const [batchBusy, setBatchBusy] = useState(false);
  const searchInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (activeSavedView) {
      setQuery(activeSavedView.query);
      setExtFilter(activeSavedView.extension);
      setDatePreset((activeSavedView.date_preset as DatePreset) || "");
      setMinSizeBytes(activeSavedView.min_size_bytes);
    } else {
      setMinSizeBytes(null);
    }
  }, [activeSavedView]);

  useEffect(() => {
    if (focusSignal > 0) {
      searchInputRef.current?.focus();
      searchInputRef.current?.select();
    }
  }, [focusSignal]);

  const hasActiveFilters =
    folderFilter !== null ||
    extFilter !== "" ||
    categoryFilter !== "" ||
    datePreset !== "" ||
    minSizeBytes !== null;

  const activeFolderName =
    folders
      .find((f) => f.id === folderFilter)
      ?.path.split(/[\\/]/)
      .filter(Boolean)
      .pop() ?? null;

  const runInstantSearch = async (
    q: string,
    fId: number | null,
    ext: string,
    cat: string,
    dp: DatePreset,
  ) => {
    const t0 = performance.now();
    try {
      const res = await sortwiseApi.searchFiles(q, {
        folder_id: fId,
        extension: ext || null,
        category: cat || null,
        modified_after: datePresetToIso(dp),
        min_size: minSizeBytes,
        mode: "exact",
        limit: 150,
      });
      setResponse(res);
      setLatencyMs(Math.max(1, Math.round(performance.now() - t0)));
    } catch {
      // ignore transient errors
    }
  };

  const runAiSearch = async () => {
    if (!query.trim()) return;
    setAiSearching(true);
    const t0 = performance.now();
    try {
      const res = await sortwiseApi.searchFiles(query, {
        folder_id: folderFilter,
        extension: extFilter || null,
        category: categoryFilter || null,
        modified_after: datePresetToIso(datePreset),
        mode: "semantic",
        limit: 100,
      });
      setResponse(res);
      setShowExcerpts(true);
      setLatencyMs(Math.max(1, Math.round(performance.now() - t0)));
    } finally {
      setAiSearching(false);
    }
  };

  useEffect(() => {
    setQuery(initialQuery);
  }, [initialQuery]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void runInstantSearch(query, folderFilter, extFilter, categoryFilter, datePreset);
    }, 100);
    return () => window.clearTimeout(timer);
  }, [query, folderFilter, extFilter, categoryFilter, datePreset, minSizeBytes]);

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    void runInstantSearch(query, folderFilter, extFilter, categoryFilter, datePreset);
  };

  const resetFilters = () => {
    onChangeFolderFilter(null);
    onChangeCategoryFilter("");
    setExtFilter("");
    setDatePreset("");
    setMinSizeBytes(null);
  };

  const handleSaveView = async (e: FormEvent) => {
    e.preventDefault();
    if (!newViewName.trim()) return;
    await sortwiseApi.createSavedView({
      name: newViewName.trim(),
      query,
      folderId: folderFilter,
      category: categoryFilter,
      extension: extFilter,
      datePreset,
      minSizeBytes,
    });
    setNewViewName("");
    setSavingView(false);
    onSavedViewsChanged?.();
  };

  const toggleMultiSelect = (fileId: number, idx: number, shiftKey: boolean) => {
    setMultiSelectedIds((prev) => {
      const next = new Set(prev);
      if (shiftKey && lastClickedIdx !== null) {
        const start = Math.min(lastClickedIdx, idx);
        const end = Math.max(lastClickedIdx, idx);
        for (let i = start; i <= end; i++) {
          if (results[i]) next.add(results[i].file.id);
        }
      } else if (next.has(fileId)) {
        next.delete(fileId);
      } else {
        next.add(fileId);
      }
      return next;
    });
    setLastClickedIdx(idx);
  };

  const handleBatchAddTag = async (e: FormEvent) => {
    e.preventDefault();
    const tag = batchTagInput.trim();
    const ids = Array.from(multiSelectedIds);
    if (!tag || ids.length === 0) return;
    await sortwiseApi.batchAddTag(ids, tag);
    setBatchTagInput("");
    setShowBatchTag(false);
    setBatchFeedback(`Tagged ${ids.length} file${ids.length === 1 ? "" : "s"} with #${tag}.`);
    void runInstantSearch(query, folderFilter, extFilter, categoryFilter, datePreset);
  };

  const handleStartBatchMove = async () => {
    const ids = Array.from(multiSelectedIds);
    if (ids.length === 0) return;
    const destDir = await pickFolderDialog();
    if (!destDir) return;
    setConfirmBatch({ kind: "move", ids, destDir });
  };

  const executeBatchConfirm = async () => {
    if (!confirmBatch || batchBusy) return;
    setBatchBusy(true);
    try {
      if (confirmBatch.kind === "exclude") {
        await sortwiseApi.batchExcludeFiles(confirmBatch.ids);
        setBatchFeedback(`Excluded ${confirmBatch.ids.length} files from Sortwise.`);
      } else {
        const sep = confirmBatch.destDir.includes("\\") ? "\\" : "/";
        const base = confirmBatch.destDir.replace(/[\\/]$/, "");
        const ops: ProposedOperation[] = results
          .filter((r) => confirmBatch.ids.includes(r.file.id))
          .map((r) => ({
            file_id: r.file.id,
            op_type: "move",
            target_path: `${base}${sep}${r.file.filename}`,
          }));
        const res = await sortwiseApi.applyOperations(
          ops,
          true,
          `Moved ${ops.length} files from Search`,
          "auto_rename",
        );
        setBatchFeedback(`Moved ${res.applied_count} file${res.applied_count === 1 ? "" : "s"}.`);
      }
      setConfirmBatch(null);
      setMultiSelectedIds(new Set());
      void runInstantSearch(query, folderFilter, extFilter, categoryFilter, datePreset);
      onSavedViewsChanged?.();
    } finally {
      setBatchBusy(false);
    }
  };

  const results = response?.results ?? [];

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (results.length === 0) return;
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      const target = e.target as HTMLElement | null;
      const isOtherInput =
        (target instanceof HTMLInputElement && target !== searchInputRef.current) ||
        target instanceof HTMLTextAreaElement ||
        target?.isContentEditable;
      if (isOtherInput) return;

      e.preventDefault();
      const idx = results.findIndex((r) => r.file.id === selectedFileId);
      const nextIdx =
        e.key === "ArrowDown"
          ? idx < 0
            ? 0
            : Math.min(results.length - 1, idx + 1)
          : idx < 0
            ? results.length - 1
            : Math.max(0, idx - 1);
      onSelectFile(results[nextIdx].file.id);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [results, selectedFileId, onSelectFile]);

  return (
    <div className="flex-1 flex flex-col min-w-0 h-full overflow-hidden bg-[#09090B]">
      {/* Top Search & Streamlined Filter Header */}
      <header className="px-6 pt-5 pb-3.5 border-b border-white/[0.06] space-y-3">
        <form onSubmit={handleSubmit} className="flex items-center gap-2.5">
          <div className="relative flex-1">
            <Search className="w-4 h-4 text-[#6A6A74] absolute left-3.5 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              ref={searchInputRef}
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search files instantly..."
              className="obsidian-input w-full pl-10 pr-10 py-2.5 rounded-xl text-[13px] placeholder:text-[#5A5A63]"
            />
            {query ? (
              <button
                type="button"
                onClick={() => {
                  setQuery("");
                  searchInputRef.current?.focus();
                }}
                className="absolute right-3 top-1/2 -translate-y-1/2 p-0.5 rounded text-[#5A5A63] hover:text-[#D4D4D8] transition-colors"
                aria-label="Clear search"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            ) : (
              <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2">
                <Kbd>/</Kbd>
              </span>
            )}
          </div>

          <div className="inline-flex items-center gap-1.5">
            <button
              type="button"
              onClick={runAiSearch}
              disabled={aiSearching || !query.trim()}
              className="btn-secondary inline-flex items-center gap-1.5 px-3.5 py-2.5 rounded-xl text-[12px] font-medium disabled:opacity-35"
            >
              <Sparkles
                className={`w-3.5 h-3.5 text-sky-400 ${aiSearching ? "animate-pulse" : ""}`}
              />
              {aiSearching ? "Searching..." : "AI Search"}
            </button>
            <InfoHint
              align="right"
              text="Typing finds files instantly on your device. Click AI Search when you want AI to find files from a rough description."
            />
          </div>
        </form>

        {/* Quiet Filter Bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 text-[12px]">
          <div className="flex flex-wrap items-center gap-2">
            {activeFolderName && (
              <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-sky-500/12 text-sky-300 text-[11px] font-medium">
                {activeFolderName}
                <button
                  type="button"
                  onClick={() => onChangeFolderFilter(null)}
                  className="hover:text-white"
                >
                  <X className="w-3 h-3" />
                </button>
              </span>
            )}

            {categoryFilter && (
              <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-sky-500/12 text-sky-300 text-[11px] font-medium">
                {categoryFilter}
                <button
                  type="button"
                  onClick={() => onChangeCategoryFilter("")}
                  className="hover:text-white"
                >
                  <X className="w-3 h-3" />
                </button>
              </span>
            )}

            <Select
              variant="ghost"
              value={extFilter}
              onChange={setExtFilter}
              ariaLabel="Filter by file type"
              options={[
                { value: "", label: "All types" },
                ...COMMON_EXTENSIONS.map((ext) => ({
                  value: ext,
                  label: `.${ext.toUpperCase()}`,
                })),
              ]}
            />

            <Select
              variant="ghost"
              value={datePreset}
              onChange={(v) => setDatePreset(v as DatePreset)}
              ariaLabel="Filter by modified date"
              options={[
                { value: "", label: "Any time" },
                { value: "day", label: "Last 24 hours" },
                { value: "week", label: "Last 7 days" },
                { value: "month", label: "Last 30 days" },
                { value: "year", label: "Last year" },
              ]}
            />

            <button
              type="button"
              onClick={() => setShowExcerpts(!showExcerpts)}
              className={`inline-flex items-center gap-1.5 px-2 py-1 rounded-md text-[12px] transition-colors ${
                showExcerpts
                  ? "bg-sky-500/12 text-sky-300"
                  : "text-[#8A8A93] hover:text-[#EDEDEF] hover:bg-white/[0.04]"
              }`}
            >
              <AlignLeft className="w-3.5 h-3.5" />
              Excerpts
            </button>

            {hasActiveFilters && (
              <button
                type="button"
                onClick={resetFilters}
                className="inline-flex items-center gap-1 px-2 py-1 text-[11px] text-[#6A6A74] hover:text-[#EDEDEF] transition-colors"
              >
                <RotateCcw className="w-3 h-3" /> Reset
              </button>
            )}

            {(hasActiveFilters || query.trim()) && !savingView && (
              <button
                type="button"
                onClick={() => setSavingView(true)}
                className="inline-flex items-center gap-1 px-2 py-1 text-[11px] text-[#8A8A93] hover:text-sky-300 transition-colors"
              >
                <BookmarkPlus className="w-3 h-3" /> Save view
              </button>
            )}
          </div>

          <div className="flex items-center gap-2.5 text-[11px] text-[#6A6A74] tabular-nums">
            <span>
              {results.length} {results.length === 1 ? "file" : "files"}
              {latencyMs !== null ? ` · ${latencyMs}ms` : ""}
            </span>
            {response?.mode_used === "hybrid_ai" && (
              <span className="inline-flex items-center gap-1 text-sky-300 font-medium">
                <Sparkles className="w-3 h-3" /> AI Ranked
              </span>
            )}
            {response?.mode_used === "offline_fallback" && (
              <span
                className="inline-flex items-center gap-1 text-amber-300"
                title="AI is currently unavailable; showing local results."
              >
                <WifiOff className="w-3 h-3" /> Offline
              </span>
            )}
          </div>
        </div>

        {savingView && (
          <form onSubmit={handleSaveView} className="flex items-center gap-2 pt-1 animate-view-in">
            <input
              type="text"
              autoFocus
              value={newViewName}
              onChange={(e) => setNewViewName(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setSavingView(false)}
              placeholder="Name this saved view (e.g. Recent PDFs)..."
              className="obsidian-input flex-1 max-w-xs px-3 py-1.5 rounded-lg text-[12px]"
            />
            <button
              type="submit"
              disabled={!newViewName.trim()}
              className="btn-primary px-3 py-1.5 rounded-lg text-[12px] disabled:opacity-40"
            >
              Save
            </button>
            <button
              type="button"
              onClick={() => setSavingView(false)}
              className="px-2 py-1.5 text-[12px] text-[#7A7A84] hover:text-[#EDEDEF]"
            >
              Cancel
            </button>
          </form>
        )}

        {batchFeedback && (
          <div className="flex items-center justify-between text-[11px] text-emerald-300 pt-0.5">
            <span>{batchFeedback}</span>
            <button type="button" onClick={() => setBatchFeedback(null)} className="opacity-70 hover:opacity-100">
              <X className="w-3 h-3" />
            </button>
          </div>
        )}

        {response?.fallback_reason && (
          <div className="text-[11px] text-amber-300/90 pt-0.5">{response.fallback_reason}</div>
        )}
      </header>

      {/* Subtle Table Column Header */}
      <div className="px-6 py-2 border-b border-white/[0.05] grid grid-cols-[minmax(0,1fr)_120px_96px_76px] gap-4 text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63] select-none">
        <span>Name</span>
        <span>Category</span>
        <span className="text-right">Modified</span>
        <span className="text-right">Size</span>
      </div>

      {/* Comfortable, Spacious File Rows */}
      <div className="flex-1 overflow-y-auto divide-y divide-white/[0.04]">
        {response === null ? (
          <div className="divide-y divide-white/[0.04]">
            {[0, 1, 2, 3, 4].map((i) => (
              <div
                key={i}
                className="px-6 py-3.5 grid grid-cols-[minmax(0,1fr)_120px_96px_76px] gap-4 items-center animate-pulse"
              >
                <div className="flex items-center gap-3">
                  <div className="w-8 h-8 rounded-lg bg-white/[0.04]" />
                  <div className="space-y-2 flex-1">
                    <div className="h-3 w-48 rounded bg-white/[0.06]" />
                    <div className="h-2.5 w-32 rounded bg-white/[0.03]" />
                  </div>
                </div>
                <div className="h-2.5 w-16 rounded bg-white/[0.04]" />
                <div className="h-2.5 w-14 rounded bg-white/[0.04] ml-auto" />
                <div className="h-2.5 w-10 rounded bg-white/[0.04] ml-auto" />
              </div>
            ))}
          </div>
        ) : results.length === 0 ? (
          <div className="py-16 px-6 text-center space-y-3">
            <p className="text-[13px] text-[#7A7A84]">No matching files found.</p>
            {query.trim() && (
              <button
                type="button"
                onClick={runAiSearch}
                disabled={aiSearching}
                className="btn-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-xs"
              >
                <Sparkles className="w-3.5 h-3.5 text-sky-400" />
                Try AI semantic search
              </button>
            )}
          </div>
        ) : (
          results.map((item, idx) => {
            const isSelected = selectedFileId === item.file.id;
            const isMultiChecked = multiSelectedIds.has(item.file.id);
            const folderTrail = parentBreadcrumb(item.file.path, folders);
            const showCategory =
              item.file.category && item.file.category !== "Unknown" ? item.file.category : null;

            return (
              <div
                key={item.file.id}
                onClick={(e) => {
                  if (e.shiftKey || e.ctrlKey || e.metaKey) {
                    toggleMultiSelect(item.file.id, idx, e.shiftKey);
                  } else {
                    onSelectFile(item.file.id);
                    setLastClickedIdx(idx);
                  }
                }}
                className={`w-full text-left px-6 py-3.5 transition-colors border-l-2 cursor-pointer group ${
                  isSelected || isMultiChecked
                    ? "bg-sky-500/[0.08] border-l-sky-400"
                    : "border-l-transparent hover:bg-white/[0.025]"
                }`}
              >
                <div className="grid grid-cols-[minmax(0,1fr)_120px_96px_76px] gap-4 items-center">
                  {/* Name + Clean Folder Trail (no repeated filename!) */}
                  <div className="flex items-center gap-3 min-w-0">
                    <div
                      onClick={(e) => {
                        e.stopPropagation();
                        toggleMultiSelect(item.file.id, idx, e.shiftKey);
                      }}
                      className={`transition-opacity ${
                        isMultiChecked || multiSelectedIds.size > 0
                          ? "opacity-100"
                          : "opacity-0 group-hover:opacity-100"
                      }`}
                    >
                      <Checkbox
                        checked={isMultiChecked}
                        onChange={() => {}}
                        ariaLabel={`Select ${item.file.filename}`}
                      />
                    </div>
                    <div className="w-8 h-8 rounded-lg bg-white/[0.035] border border-white/[0.06] flex flex-col items-center justify-center shrink-0">
                      <FileText className="w-3.5 h-3.5 text-sky-400/90" />
                    </div>
                    <div className="min-w-0 space-y-0.5">
                      <div className="text-[13px] font-medium text-[#EDEDEF] truncate">
                        {item.file.filename}
                      </div>
                      <div className="flex items-center gap-1.5 text-[11px] text-[#6A6A74] truncate">
                        <span className="uppercase text-[10px] text-[#8A8A93]">
                          {item.file.extension || "file"}
                        </span>
                        {folderTrail && (
                          <>
                            <span className="text-white/15">·</span>
                            <span className="truncate">{folderTrail}</span>
                          </>
                        )}
                      </div>
                    </div>
                  </div>

                  {/* Category */}
                  <div className="truncate text-[12px]">
                    {showCategory ? (
                      <span className="text-[#A1A1AA]">{showCategory}</span>
                    ) : (
                      <span className="text-[#45454D]">—</span>
                    )}
                  </div>

                  {/* Modified */}
                  <div className="text-right text-[12px] text-[#7A7A84] tabular-nums">
                    {new Date(item.file.modified_at_fs).toLocaleDateString()}
                  </div>

                  {/* Size */}
                  <div className="text-right text-[12px] text-[#6A6A74] tabular-nums">
                    {formatBytes(item.file.size_bytes)}
                  </div>
                </div>

                {/* Optional Excerpt & AI Rationale below the grid row */}
                {showExcerpts && item.excerpt && (
                  <p className="mt-2.5 ml-11 text-[12px] text-[#A1A1AA] leading-relaxed pl-3 border-l-2 border-sky-500/40 line-clamp-2">
                    {renderHighlightedExcerpt(item.excerpt)}
                  </p>
                )}

                {response?.mode_used === "hybrid_ai" && item.match_reason && (
                  <div className="mt-1.5 ml-11 text-[11px] text-sky-300/80 truncate">
                    {item.match_reason}
                  </div>
                )}
              </div>
            );
          })
        )}
      </div>

      {/* Multi-Select Sticky Batch Action Bar (#7) */}
      {multiSelectedIds.size > 0 && (
        <div className="px-6 py-3 border-t border-white/[0.07] bg-[#0D0D10] flex flex-wrap items-center justify-between gap-3 animate-view-in">
          <div className="flex items-center gap-3 text-[12px]">
            <span className="font-medium text-[#EDEDEF] tabular-nums">
              {multiSelectedIds.size} selected
            </span>
            <button
              type="button"
              onClick={() => setMultiSelectedIds(new Set())}
              className="text-[#7A7A84] hover:text-[#EDEDEF]"
            >
              Clear
            </button>
          </div>

          <div className="flex items-center gap-2">
            {showBatchTag ? (
              <form onSubmit={handleBatchAddTag} className="flex items-center gap-1.5">
                <input
                  type="text"
                  autoFocus
                  value={batchTagInput}
                  onChange={(e) => setBatchTagInput(e.target.value)}
                  onKeyDown={(e) => e.key === "Escape" && setShowBatchTag(false)}
                  placeholder="Tag name..."
                  className="obsidian-input px-2.5 py-1 rounded-lg text-[12px] w-36"
                />
                <button type="submit" className="btn-primary px-2.5 py-1 rounded-lg text-[12px]">
                  Add
                </button>
              </form>
            ) : (
              <button
                type="button"
                onClick={() => setShowBatchTag(true)}
                className="btn-secondary inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[12px]"
              >
                <Tag className="w-3.5 h-3.5" /> Add tag
              </button>
            )}
            <button
              type="button"
              onClick={handleStartBatchMove}
              className="btn-secondary inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[12px]"
            >
              <FolderInput className="w-3.5 h-3.5" /> Move
            </button>
            <button
              type="button"
              onClick={() =>
                setConfirmBatch({ kind: "exclude", ids: Array.from(multiSelectedIds) })
              }
              className="btn-secondary inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[12px] text-red-300"
            >
              <EyeOff className="w-3.5 h-3.5" /> Exclude
            </button>
          </div>
        </div>
      )}

      <ConfirmDialog
        open={confirmBatch !== null}
        title={
          confirmBatch?.kind === "move"
            ? `Move ${confirmBatch.ids.length} files?`
            : `Exclude ${confirmBatch?.ids.length ?? 0} files from Sortwise?`
        }
        description={
          confirmBatch?.kind === "move"
            ? "Files will be moved into the selected folder (any duplicate filenames are auto-numbered). You can undo this anytime in History."
            : "Selected files will be hidden from search and organization. Original files on your computer are never deleted."
        }
        details={
          confirmBatch?.kind === "move" ? (
            <div className="text-[11px] text-[#7A7A84] break-all">To: {confirmBatch.destDir}</div>
          ) : null
        }
        confirmLabel={confirmBatch?.kind === "move" ? "Move files" : "Exclude files"}
        busyLabel={confirmBatch?.kind === "move" ? "Moving..." : "Excluding..."}
        tone={confirmBatch?.kind === "exclude" ? "danger" : "primary"}
        busy={batchBusy}
        onConfirm={executeBatchConfirm}
        onCancel={() => setConfirmBatch(null)}
      />
    </div>
  );
}
