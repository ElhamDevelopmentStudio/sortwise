import { FormEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Wand2,
  RotateCcw,
  Pencil,
  CheckCircle2,
  AlertCircle,
  History,
  FileText,
  Sparkles,
  X,
  Folder,
  FolderOpen,
  ChevronRight,
  ChevronDown,
  Square,
  Loader2,
  SlidersHorizontal,
  Bookmark,
  Link2,
  Play,
  ArrowRight,
  Trash2,
} from "lucide-react";
import { sortwiseApi } from "../api/sortwise";
import { Checkbox, ConfirmDialog, InfoHint, Select } from "../components/UiPrimitives";
import type {
  ApplyProgressEvent,
  ConflictStrategy,
  FolderAliasRecord,
  FolderRecord,
  OperationBatchDto,
  OrganizationRunSnapshot,
  OrganizationSuggestionDto,
  PlaybookRecord,
  PreflightReport,
  ProposedOperation,
} from "../types/sortwise";

interface OrganizationViewProps {
  folders: FolderRecord[];
  onSelectFile: (fileId: number) => void;
  onDataChanged: () => void;
}

type OrgViewMode = "plan" | "history";

function shortRelativePath(fullPath: string, folders: FolderRecord[]): string {
  const norm = fullPath.replace(/\\/g, "/");
  for (const f of folders) {
    const fNorm = f.path.replace(/\\/g, "/").replace(/\/$/, "");
    const fName = fNorm.split("/").filter(Boolean).pop() ?? fNorm;
    if (norm.toLowerCase().startsWith(`${fNorm.toLowerCase()}/`)) {
      return `${fName} / ${norm.slice(fNorm.length + 1).replace(/\//g, " / ")}`;
    }
  }
  const parts = norm.split("/").filter(Boolean);
  return parts.slice(-3).join(" / ");
}

function parentFolderLabel(fullPath: string, folders: FolderRecord[]): string {
  const rel = shortRelativePath(fullPath, folders);
  const parts = rel.split(" / ");
  return parts.length > 1 ? parts.slice(0, -1).join(" / ") : rel;
}

function fileBasename(fullPath: string): string {
  const parts = fullPath.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? fullPath;
}

interface GroupedItems<T> {
  folder: string;
  items: T[];
}

function groupByDestination<T>(
  items: T[],
  getDestPath: (item: T) => string | null,
  folders: FolderRecord[],
): GroupedItems<T>[] {
  const map = new Map<string, T[]>();
  for (const item of items) {
    const dest = getDestPath(item);
    const label = dest ? parentFolderLabel(dest, folders) : "Manual review";
    const list = map.get(label);
    if (list) list.push(item);
    else map.set(label, [item]);
  }
  return Array.from(map.entries())
    .sort((a, b) => a[0].localeCompare(b[0]))
    .map(([folder, grouped]) => ({ folder, items: grouped }));
}

export function OrganizationView({
  folders,
  onSelectFile,
  onDataChanged,
}: OrganizationViewProps) {
  const [viewMode, setViewMode] = useState<OrgViewMode>("plan");
  const [suggestions, setSuggestions] = useState<OrganizationSuggestionDto[]>([]);
  const [history, setHistory] = useState<OperationBatchDto[]>([]);
  const [uncheckedIds, setUncheckedIds] = useState<Set<number>>(new Set());
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editPath, setEditPath] = useState("");
  const [targetFolderId, setTargetFolderId] = useState<number | "">(folders[0]?.id ?? "");
  const [planMode, setPlanMode] = useState<"organize" | "rename">("organize");
  const [instruction, setInstruction] = useState("");
  const [refineInstruction, setRefineInstruction] = useState("");
  const [playbooks, setPlaybooks] = useState<PlaybookRecord[]>([]);
  const [savingPlaybook, setSavingPlaybook] = useState(false);
  const [playbookName, setPlaybookName] = useState("");
  const [confirmDeletePlaybook, setConfirmDeletePlaybook] = useState<PlaybookRecord | null>(null);
  const [aliases, setAliases] = useState<FolderAliasRecord[]>([]);
  const [showAliases, setShowAliases] = useState(false);
  const [newAliasTerm, setNewAliasTerm] = useState("");
  const [newAliasCanonical, setNewAliasCanonical] = useState("");
  const [autoSuggesting, setAutoSuggesting] = useState(false);
  const [isPreparingPreview, setIsPreparingPreview] = useState(false);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [conflictStrategy, setConflictStrategy] = useState<ConflictStrategy>("abort");
  const [confirmUndoBatch, setConfirmUndoBatch] = useState<OperationBatchDto | null>(null);
  const [isUndoing, setIsUndoing] = useState(false);
  const [applyProgress, setApplyProgress] = useState<ApplyProgressEvent | null>(null);
  const [runState, setRunState] = useState<OrganizationRunSnapshot | null>(null);
  const [activeRunLabel, setActiveRunLabel] = useState<string | null>(null);
  const [banner, setBanner] = useState<{ ok: boolean; text: string } | null>(null);
  const [preview, setPreview] = useState<{
    ops: ProposedOperation[];
    report: PreflightReport;
  } | null>(null);
  const [expandedPlanFolders, setExpandedPlanFolders] = useState<Set<string>>(new Set());
  const [expandedHistoryKeys, setExpandedHistoryKeys] = useState<Set<string>>(new Set());
  const [expandedPreviewFolders, setExpandedPreviewFolders] = useState<Set<string>>(new Set());
  const lastFetchedCountRef = useRef<number>(-1);
  const isRefiningRunRef = useRef<boolean>(false);

  const suggestionGroups = useMemo(
    () => groupByDestination(suggestions, (s) => s.proposed_path, folders),
    [suggestions, folders],
  );

  const previewGroups = useMemo(
    () =>
      preview
        ? groupByDestination(preview.report.items, (item) => item.target_path, folders)
        : [],
    [preview, folders],
  );

  const toggleSetKey = (
    setter: React.Dispatch<React.SetStateAction<Set<string>>>,
    key: string,
  ) => {
    setter((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const toggleGroupCheck = (groupItems: OrganizationSuggestionDto[]) => {
    const allChecked = groupItems.every((s) => !uncheckedIds.has(s.id));
    setUncheckedIds((prev) => {
      const next = new Set(prev);
      for (const s of groupItems) {
        if (allChecked) next.add(s.id);
        else next.delete(s.id);
      }
      return next;
    });
  };

  const isStreaming = runState?.status === "planning" || runState?.status === "running";
  const planning = isStreaming || autoSuggesting;

  const loadSuggestionsOnly = useCallback(async () => {
    const sug = await sortwiseApi.listSuggestions(null);
    const active = sug.filter((s) => s.status === "pending" || s.status === "approved");
    setSuggestions(active);
  }, []);

  const loadAll = useCallback(async () => {
    const [sug, hist] = await Promise.all([
      sortwiseApi.listSuggestions(null),
      sortwiseApi.listOperationHistory(),
    ]);
    const active = sug.filter((s) => s.status === "pending" || s.status === "approved");
    setSuggestions(active);
    setHistory(hist);
  }, []);

  useEffect(() => {
    void loadAll();
    void sortwiseApi
      .getOrganizationPlanStatus()
      .then((snap) => {
        if (snap && snap.status !== "idle") {
          setRunState(snap);
          if (snap.run_label) setActiveRunLabel(snap.run_label);
          lastFetchedCountRef.current = snap.suggestions_found;
        }
      })
      .catch(() => {});
  }, [loadAll]);

  // Subscribe to real-time chunk progress events from the Rust planner
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    void sortwiseApi
      .onOrganizationProgress((snap) => {
        if (!active) return;
        setRunState(snap);
        if (snap.run_label) {
          setActiveRunLabel(snap.run_label);
        }

        // Stream newly discovered suggestions into the UI in real time
        if (snap.suggestions_found !== lastFetchedCountRef.current) {
          lastFetchedCountRef.current = snap.suggestions_found;
          void loadSuggestionsOnly();
        }

        if (snap.status === "completed") {
          void loadAll();
          onDataChanged();
          const wasRefine = isRefiningRunRef.current;
          isRefiningRunRef.current = false;
          setBanner({
            ok: true,
            text: wasRefine
              ? snap.suggestions_found > 0
                ? `Updated ${snap.suggestions_found} item${snap.suggestions_found === 1 ? "" : "s"} in your plan.`
                : "No items in the current plan needed changes for that request."
              : snap.suggestions_found > 0
                ? `Plan complete — ${snap.suggestions_found} move${snap.suggestions_found === 1 ? "" : "s"} ready to review.${snap.failed_chunks > 0 ? ` (${snap.failed_chunks} small batch${snap.failed_chunks === 1 ? "" : "es"} skipped due to a temporary error.)` : ""}`
                : "Your files already match that structure.",
          });
        } else if (snap.status === "cancelled") {
          void loadAll();
          onDataChanged();
          const wasRefine = isRefiningRunRef.current;
          isRefiningRunRef.current = false;
          setBanner({
            ok: true,
            text: wasRefine
              ? `Stopped refining at ${snap.processed_files} of ${snap.total_files} items.`
              : snap.suggestions_found > 0
                ? `Stopped at ${snap.processed_files} of ${snap.total_files} files. You can now review and move the ${snap.suggestions_found} ready item${snap.suggestions_found === 1 ? "" : "s"}.`
                : `Stopped at ${snap.processed_files} of ${snap.total_files} files.`,
          });
        } else if (snap.status === "failed") {
          void loadAll();
          isRefiningRunRef.current = false;
          setBanner({
            ok: false,
            text: "Couldn't finish the plan right now. Check your AI provider in Settings.",
          });
        }
      })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});

    return () => {
      active = false;
      if (unlisten) unlisten();
    };
  }, [loadAll, loadSuggestionsOnly, onDataChanged]);

  useEffect(() => {
    if (targetFolderId === "" && folders.length > 0) {
      setTargetFolderId(folders[0].id);
    }
  }, [folders, targetFolderId]);

  const loadFolderMemory = useCallback(async (fid: number) => {
    try {
      const [pbs, als] = await Promise.all([
        sortwiseApi.listPlaybooks(fid),
        sortwiseApi.listFolderAliases(fid),
      ]);
      setPlaybooks(pbs);
      setAliases(als);
    } catch {
      // Ignore in web-only preview
    }
  }, []);

  useEffect(() => {
    if (targetFolderId !== "") {
      void loadFolderMemory(Number(targetFolderId));
    } else {
      setPlaybooks([]);
      setAliases([]);
    }
  }, [targetFolderId, loadFolderMemory]);

  const handlePlanByInstruction = async (e: FormEvent) => {
    e.preventDefault();
    if (targetFolderId === "" || !instruction.trim() || planning) return;
    setBanner(null);
    setUncheckedIds(new Set());
    lastFetchedCountRef.current = 0;
    isRefiningRunRef.current = false;
    try {
      const snap =
        planMode === "rename"
          ? await sortwiseApi.startRenamePlan(Number(targetFolderId), instruction.trim())
          : await sortwiseApi.startOrganizationPlan(Number(targetFolderId), instruction.trim());
      setRunState(snap);
      setViewMode("plan");
    } catch (err: unknown) {
      setBanner({
        ok: false,
        text: String(err).includes("Enable an AI provider")
          ? "Turn on an AI provider in Settings to organize with custom instructions."
          : "Couldn't start the plan right now. Check your AI provider in Settings.",
      });
    }
  };

  const handleSavePlaybook = async (e: FormEvent) => {
    e.preventDefault();
    if (targetFolderId === "" || !playbookName.trim() || !instruction.trim()) return;
    try {
      await sortwiseApi.savePlaybook(
        Number(targetFolderId),
        playbookName.trim(),
        planMode,
        instruction.trim(),
      );
      setPlaybookName("");
      setSavingPlaybook(false);
      await loadFolderMemory(Number(targetFolderId));
      setBanner({ ok: true, text: "Playbook saved for this folder." });
    } catch {
      setBanner({ ok: false, text: "Couldn't save playbook." });
    }
  };

  const handleRunPlaybook = async (pb: PlaybookRecord, onlyNew: boolean) => {
    if (planning) return;
    setBanner(null);
    setUncheckedIds(new Set());
    lastFetchedCountRef.current = 0;
    isRefiningRunRef.current = false;
    setInstruction(pb.instruction);
    setPlanMode(pb.mode === "rename" ? "rename" : "organize");
    try {
      const snap = await sortwiseApi.runPlaybook(pb.id, onlyNew);
      setRunState(snap);
      setViewMode("plan");
      await loadFolderMemory(pb.folder_id);
    } catch {
      setBanner({ ok: false, text: "Couldn't run playbook. Check your AI provider in Settings." });
    }
  };

  const handleConfirmDeletePlaybook = async () => {
    if (!confirmDeletePlaybook) return;
    const fid = confirmDeletePlaybook.folder_id;
    await sortwiseApi.deletePlaybook(confirmDeletePlaybook.id);
    setConfirmDeletePlaybook(null);
    await loadFolderMemory(fid);
  };

  const handleAddAlias = async (e: FormEvent) => {
    e.preventDefault();
    if (targetFolderId === "" || !newAliasTerm.trim() || !newAliasCanonical.trim()) return;
    const updated = await sortwiseApi.saveFolderAlias(
      Number(targetFolderId),
      newAliasTerm.trim(),
      newAliasCanonical.trim(),
    );
    setAliases(updated);
    setNewAliasTerm("");
    setNewAliasCanonical("");
  };

  const handleDeleteAlias = async (aliasId: number) => {
    if (targetFolderId === "") return;
    await sortwiseApi.deleteFolderAlias(aliasId);
    await loadFolderMemory(Number(targetFolderId));
  };

  const handleRefinePlan = async (e: FormEvent) => {
    e.preventDefault();
    if (!refineInstruction.trim() || planning || suggestions.length === 0) return;
    setBanner(null);
    lastFetchedCountRef.current = 0;
    isRefiningRunRef.current = true;
    const text = refineInstruction.trim();
    try {
      const snap = await sortwiseApi.startOrganizationRefinement(text);
      setRunState(snap);
      setRefineInstruction("");
    } catch (err: unknown) {
      isRefiningRunRef.current = false;
      setBanner({
        ok: false,
        text: String(err).includes("Enable an AI provider")
          ? "Turn on an AI provider in Settings to refine plans with AI."
          : "Couldn't refine the plan right now. Check your AI provider in Settings.",
      });
    }
  };

  const handleCancelPlan = async () => {
    try {
      const snap = await sortwiseApi.cancelOrganizationPlan();
      setRunState(snap);
    } catch {
      // Ignore
    }
  };

  const handleAutoSuggest = async () => {
    setAutoSuggesting(true);
    setBanner(null);
    setActiveRunLabel("Organized files by category");
    try {
      const created = await sortwiseApi.generateSuggestions();
      await loadAll();
      onDataChanged();
      setViewMode("plan");
      setBanner({
        ok: true,
        text:
          created > 0
            ? `Found ${created} organization idea${created === 1 ? "" : "s"} to review.`
            : "No automatic suggestions yet. Try describing how you want a folder arranged above.",
      });
    } finally {
      setAutoSuggesting(false);
    }
  };

  const handleDismiss = async (id: number) => {
    await sortwiseApi.updateSuggestion(id, "rejected", null);
    await loadAll();
    onDataChanged();
  };

  const handleSaveEdit = async (id: number) => {
    if (!editPath.trim()) return;
    await sortwiseApi.updateSuggestion(id, null, editPath.trim());
    setEditingId(null);
    await loadAll();
  };

  const toggleCheck = (id: number) => {
    setUncheckedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const openConfirmModal = async () => {
    if (isStreaming || isPreparingPreview) return;
    const selected = suggestions.filter((s) => !uncheckedIds.has(s.id) && s.proposed_path);
    if (selected.length === 0) return;
    setIsPreparingPreview(true);
    try {
      const ops: ProposedOperation[] = selected.map((s) => ({
        suggestion_id: s.id,
        file_id: s.file_id,
        op_type: s.action_type === "rename" ? "rename" : "move",
        target_path: s.proposed_path as string,
      }));
      const report = await sortwiseApi.previewOperations(ops);
      setApplyProgress(null);
      setConflictStrategy(report.all_valid ? "abort" : "auto_rename");
      // Auto-expand any destination folder that has a conflict so it's immediately visible
      const conflictFolders = new Set<string>();
      for (const item of report.items) {
        if (!item.valid) {
          conflictFolders.add(parentFolderLabel(item.target_path, folders));
        }
      }
      setExpandedPreviewFolders(conflictFolders);
      setPreview({ ops, report });
    } finally {
      setIsPreparingPreview(false);
    }
  };

  const handleConfirmMove = async () => {
    if (!preview || isSubmitting) return;
    setIsSubmitting(true);
    setApplyProgress({
      completed: 0,
      total: preview.ops.length,
      current_filename: preview.report.items[0]?.filename ?? "",
    });
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await sortwiseApi.onApplyProgress((p) => {
        setApplyProgress(p);
      });
    } catch {
      // Ignore if event listener unavailable in web preview
    }

    try {
      const res = await sortwiseApi.applyOperations(
        preview.ops,
        true,
        activeRunLabel,
        preview.report.all_valid ? "abort" : conflictStrategy,
      );
      setPreview(null);
      setUncheckedIds(new Set());
      await loadAll();
      onDataChanged();
      const skipNote =
        res.skipped_count > 0
          ? ` (${res.skipped_count} conflict${res.skipped_count === 1 ? "" : "s"} skipped)`
          : "";
      setBanner({
        ok: true,
        text: `Applied ${res.applied_count} change${res.applied_count === 1 ? "" : "s"}${skipNote}. You can undo this anytime in History.`,
      });
    } catch {
      setBanner({
        ok: false,
        text: "Some files couldn't be moved because a file with the same name already exists or is currently open.",
      });
      setPreview(null);
    } finally {
      if (unlisten) unlisten();
      setIsSubmitting(false);
      setApplyProgress(null);
    }
  };

  const handleConfirmUndo = async () => {
    if (!confirmUndoBatch || isUndoing) return;
    setIsUndoing(true);
    try {
      const restored = await sortwiseApi.undoOperationBatch(confirmUndoBatch.batch_id);
      setConfirmUndoBatch(null);
      await loadAll();
      onDataChanged();
      setBanner({
        ok: true,
        text: `Restored ${restored} file${restored === 1 ? "" : "s"} back to where they were.`,
      });
    } catch {
      setConfirmUndoBatch(null);
      setBanner({
        ok: false,
        text: "Couldn't undo this move because one of the files was changed or moved outside Sortwise.",
      });
    } finally {
      setIsUndoing(false);
    }
  };

  const checkedCount = suggestions.filter((s) => !uncheckedIds.has(s.id)).length;
  const progressPct =
    runState && runState.total_files > 0
      ? Math.round((runState.processed_files / runState.total_files) * 100)
      : 0;

  return (
    <div className="flex-1 flex flex-col min-w-0 h-full overflow-hidden bg-[#09090B]">
      {/* Clean Header */}
      <header className="px-7 pt-6 pb-4 border-b border-white/[0.06] flex items-center justify-between gap-4">
        <div className="space-y-0.5">
          <div className="flex items-center gap-2">
            <h1 className="text-[18px] font-semibold tracking-[-0.02em] text-[#FFFFFF]">
              Organize
            </h1>
            <InfoHint
              align="left"
              text="Describe how you want a folder arranged. Sortwise previews every move before touching your files, and every move can be undone."
            />
          </div>
          <p className="text-[12px] text-[#7A7A84]">
            Tell Sortwise how to sort a folder—review before anything moves.
          </p>
        </div>

        {/* Simple 2-way switcher: Plan vs History */}
        <div className="inline-flex items-center gap-1 p-0.5 rounded-lg bg-white/[0.04] text-[12px]">
          <button
            type="button"
            onClick={() => setViewMode("plan")}
            className={`px-3 py-1.5 rounded-md transition-colors ${
              viewMode === "plan"
                ? "bg-sky-500/15 text-sky-300 font-medium"
                : "text-[#8A8A93] hover:text-[#EDEDEF]"
            }`}
          >
            Suggestions{suggestions.length > 0 ? ` (${suggestions.length})` : ""}
          </button>
          <button
            type="button"
            onClick={() => setViewMode("history")}
            className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md transition-colors ${
              viewMode === "history"
                ? "bg-sky-500/15 text-sky-300 font-medium"
                : "text-[#8A8A93] hover:text-[#EDEDEF]"
            }`}
          >
            <History className="w-3.5 h-3.5" />
            History
          </button>
        </div>
      </header>

      {/* Flat Natural-Language Instruction Strip (No Card-in-Card!) */}
      {viewMode === "plan" && (
        <div className="px-7 py-4 border-b border-white/[0.06] space-y-3 bg-[#0B0B0E]">
          {/* Mode Switch + Folder Memory Controls */}
          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
            <div className="inline-flex items-center gap-1 p-0.5 rounded-lg bg-white/[0.04]">
              <button
                type="button"
                disabled={planning}
                onClick={() => setPlanMode("organize")}
                className={`px-2.5 py-1 rounded-md transition-colors ${
                  planMode === "organize"
                    ? "bg-sky-500/15 text-sky-300 font-medium"
                    : "text-[#8A8A93] hover:text-[#EDEDEF]"
                }`}
              >
                Sort into folders
              </button>
              <button
                type="button"
                disabled={planning}
                onClick={() => setPlanMode("rename")}
                className={`px-2.5 py-1 rounded-md transition-colors ${
                  planMode === "rename"
                    ? "bg-sky-500/15 text-sky-300 font-medium"
                    : "text-[#8A8A93] hover:text-[#EDEDEF]"
                }`}
              >
                Smart rename
              </button>
            </div>

            <div className="flex items-center gap-3">
              {targetFolderId !== "" && (
                <button
                  type="button"
                  onClick={() => setShowAliases((v) => !v)}
                  className={`inline-flex items-center gap-1 transition-colors ${
                    showAliases || aliases.length > 0
                      ? "text-sky-300"
                      : "text-[#8A8A93] hover:text-[#EDEDEF]"
                  }`}
                >
                  <Link2 className="w-3 h-3" />
                  Aliases{aliases.length > 0 ? ` (${aliases.length})` : ""}
                </button>
              )}
              {instruction.trim() && targetFolderId !== "" && !savingPlaybook && (
                <button
                  type="button"
                  onClick={() => setSavingPlaybook(true)}
                  className="inline-flex items-center gap-1 text-[#8A8A93] hover:text-sky-300 transition-colors"
                >
                  <Bookmark className="w-3 h-3" />
                  Save as playbook
                </button>
              )}
              <button
                type="button"
                onClick={handleAutoSuggest}
                disabled={planning}
                className="inline-flex items-center gap-1 text-[#8A8A93] hover:text-sky-300 transition-colors"
              >
                <Sparkles className="w-3 h-3 text-sky-400" />
                Auto-suggest
              </button>
            </div>
          </div>

          <form onSubmit={handlePlanByInstruction} className="flex flex-wrap items-center gap-2">
            <Select
              value={targetFolderId === "" ? "" : String(targetFolderId)}
              onChange={(val) => setTargetFolderId(val ? Number(val) : "")}
              placeholder="No folders yet"
              icon={<Folder className="w-3.5 h-3.5 text-sky-400" />}
              ariaLabel="Folder to organize"
              searchable
              searchPlaceholder="Search folders..."
              disabled={planning}
              className="min-w-[160px] max-w-[240px]"
              options={folders.map((f) => ({
                value: String(f.id),
                label: f.path.split(/[\\/]/).filter(Boolean).pop() || f.path,
                hint: `${f.file_count}`,
              }))}
            />

            <input
              type="text"
              value={instruction}
              disabled={planning}
              onChange={(e) => setInstruction(e.target.value)}
              placeholder={
                planMode === "rename"
                  ? 'e.g. "Rename PDFs using YYYY-MM-DD_Author_Title from their content"'
                  : 'e.g. "Put each novel into its own folder named after the novel"'
              }
              className="obsidian-input flex-1 min-w-[260px] px-3.5 py-2 rounded-xl text-[13px] placeholder:text-[#5A5A63] disabled:opacity-50"
            />

            {isStreaming ? (
              <button
                type="button"
                onClick={handleCancelPlan}
                className="btn-secondary inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[12px] font-medium text-amber-300 shrink-0"
              >
                <Square className="w-3 h-3 fill-current" />
                Stop planning
              </button>
            ) : (
              <button
                type="submit"
                disabled={planning || targetFolderId === "" || !instruction.trim()}
                className="btn-primary inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[12px] disabled:opacity-40 shrink-0"
              >
                <Wand2 className="w-3.5 h-3.5" />
                {planMode === "rename" ? "Preview renames" : "Create plan"}
              </button>
            )}
          </form>

          {/* Quick Rename Presets */}
          {planMode === "rename" && !isStreaming && (
            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
              <span className="text-[#6A6A74] mr-1">Templates:</span>
              {[
                ["Date + Title", "Rename documents as YYYY-MM-DD_Title using the date and title from their content"],
                ["Author - Title", "Rename documents as Author - Title using the author and title from their content"],
                ["Show S01E01", "Clean video filenames to Show Name S01E01 format while keeping original extension"],
              ].map(([label, prompt]) => (
                <button
                  key={label}
                  type="button"
                  onClick={() => setInstruction(prompt)}
                  className="px-2 py-0.5 rounded-md bg-white/[0.04] hover:bg-white/[0.08] text-[#A1A1AA] hover:text-[#EDEDEF] transition-colors"
                >
                  {label}
                </button>
              ))}
            </div>
          )}

          {/* Inline Save Playbook Form */}
          {savingPlaybook && (
            <form
              onSubmit={handleSavePlaybook}
              className="flex items-center gap-2 pt-1 animate-view-in"
            >
              <input
                type="text"
                autoFocus
                value={playbookName}
                onChange={(e) => setPlaybookName(e.target.value)}
                onKeyDown={(e) => e.key === "Escape" && setSavingPlaybook(false)}
                placeholder="Playbook name (e.g. Weekly Anime Sort)..."
                className="obsidian-input flex-1 max-w-xs px-3 py-1.5 rounded-lg text-[12px]"
              />
              <button
                type="submit"
                disabled={!playbookName.trim()}
                className="btn-primary px-3 py-1.5 rounded-lg text-[12px] disabled:opacity-40"
              >
                Save
              </button>
              <button
                type="button"
                onClick={() => setSavingPlaybook(false)}
                className="px-2 py-1.5 text-[12px] text-[#7A7A84] hover:text-[#EDEDEF]"
              >
                Cancel
              </button>
            </form>
          )}

          {/* Saved Playbooks Row */}
          {playbooks.length > 0 && !isStreaming && (
            <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
              <span className="text-[11px] text-[#6A6A74] mr-1">Playbooks:</span>
              {playbooks.map((pb) => (
                <div
                  key={pb.id}
                  className="inline-flex items-center gap-1 pl-2.5 pr-1 py-1 rounded-lg bg-white/[0.035] border border-white/[0.07] text-[11px]"
                >
                  <button
                    type="button"
                    onClick={() => handleRunPlaybook(pb, false)}
                    className="inline-flex items-center gap-1.5 text-[#D4D4D8] hover:text-sky-300 font-medium transition-colors"
                    title={pb.instruction}
                  >
                    <Play className="w-2.5 h-2.5 text-sky-400 fill-current" />
                    {pb.name}
                  </button>
                  {pb.last_run_at && (
                    <button
                      type="button"
                      onClick={() => handleRunPlaybook(pb, true)}
                      className="px-1.5 py-0.5 rounded bg-sky-500/12 text-sky-300 hover:bg-sky-500/20 text-[10px] transition-colors"
                      title="Run only on files added since last run"
                    >
                      New only
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setConfirmDeletePlaybook(pb)}
                    className="p-0.5 rounded text-[#6A6A74] hover:text-red-400 transition-colors"
                    title="Delete playbook"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </div>
              ))}
            </div>
          )}

          {/* Folder Memory / Aliases Drawer */}
          {showAliases && targetFolderId !== "" && (
            <div className="pt-2 border-t border-white/[0.06] space-y-2 animate-view-in">
              <div className="text-[11px] text-[#7A7A84]">
                Remembered folder aliases are automatically applied every time you organize this folder.
              </div>
              <form onSubmit={handleAddAlias} className="flex flex-wrap items-center gap-2">
                <input
                  type="text"
                  value={newAliasTerm}
                  onChange={(e) => setNewAliasTerm(e.target.value)}
                  placeholder='Short name (e.g. G.A.M.F.M)'
                  className="obsidian-input px-2.5 py-1 rounded-lg text-[12px] w-44"
                />
                <ArrowRight className="w-3.5 h-3.5 text-[#6A6A74]" />
                <input
                  type="text"
                  value={newAliasCanonical}
                  onChange={(e) => setNewAliasCanonical(e.target.value)}
                  placeholder="Canonical folder (e.g. George and Mandy's First Marriage)"
                  className="obsidian-input flex-1 min-w-[220px] px-2.5 py-1 rounded-lg text-[12px]"
                />
                <button
                  type="submit"
                  disabled={!newAliasTerm.trim() || !newAliasCanonical.trim()}
                  className="btn-secondary px-3 py-1 rounded-lg text-[12px] disabled:opacity-40"
                >
                  Add alias
                </button>
              </form>
              {aliases.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {aliases.map((a) => (
                    <span
                      key={a.id}
                      className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-white/[0.04] border border-white/[0.07] text-[11px] text-[#D4D4D8]"
                    >
                      <span>{a.alias_term}</span>
                      <ArrowRight className="w-3 h-3 text-sky-400" />
                      <span className="font-medium text-sky-300">{a.canonical_name}</span>
                      <button
                        type="button"
                        onClick={() => handleDeleteAlias(a.id)}
                        className="text-[#6A6A74] hover:text-red-400 ml-0.5"
                        aria-label={`Remove alias ${a.alias_term}`}
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </span>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* Real-Time Streaming Progress Bar */}
          {isStreaming && runState && (
            <div className="pt-1.5 space-y-2 animate-view-in">
              <div className="flex items-center justify-between gap-4 text-[12px]">
                <div className="flex items-center gap-2 min-w-0">
                  <Loader2 className="w-3.5 h-3.5 text-sky-400 animate-spin shrink-0" />
                  <span className="font-medium text-[#EDEDEF] truncate">
                    {runState.status === "planning"
                      ? "Understanding folder structure..."
                      : runState.run_label || "Organizing files..."}
                  </span>
                </div>
                <div className="flex items-center gap-3 shrink-0 text-[11px] text-[#8A8A93] tabular-nums">
                  <span>
                    {runState.processed_files} / {runState.total_files} files
                  </span>
                  <span className="text-white/15">·</span>
                  <span className="text-sky-300 font-medium">
                    {runState.suggestions_found} ready
                  </span>
                </div>
              </div>
              <div className="w-full h-1.5 rounded-full bg-white/[0.06] overflow-hidden">
                <div
                  className="h-full bg-sky-500 rounded-full transition-all duration-300 ease-out"
                  style={{
                    width:
                      runState.status === "planning"
                        ? "8%"
                        : `${Math.max(8, progressPct)}%`,
                  }}
                />
              </div>
            </div>
          )}
        </div>
      )}

      {banner && (
        <div
          className={`px-7 py-2.5 border-b text-[12px] flex items-center justify-between gap-3 ${
            banner.ok
              ? "bg-emerald-500/[0.06] border-emerald-500/15 text-emerald-200"
              : "bg-red-500/[0.06] border-red-500/20 text-red-200"
          }`}
        >
          <span className="flex items-center gap-2">
            {banner.ok ? (
              <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
            ) : (
              <AlertCircle className="w-3.5 h-3.5 text-red-400 shrink-0" />
            )}
            {banner.text}
          </span>
          <button onClick={() => setBanner(null)} className="opacity-60 hover:opacity-100">
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      {/* Main Content */}
      <div className="flex-1 overflow-y-auto">
        {viewMode === "history" ? (
          history.length === 0 ? (
            <div className="py-20 text-center text-[13px] text-[#6A6A74]">
              No moves yet. Everything you organize will show up here with an Undo button.
            </div>
          ) : (
            <div className="divide-y divide-white/[0.07]">
              {history.map((batch) => {
                const groups = groupByDestination(
                  batch.operations,
                  (op) => op.target_path,
                  folders,
                );
                return (
                  <div key={batch.batch_id} className="px-7 py-5 space-y-3">
                    <div className="flex items-start justify-between gap-4">
                      <div className="space-y-0.5 min-w-0">
                        <div className="text-[14px] font-medium text-[#EDEDEF] leading-snug">
                          {batch.run_label ||
                            `Moved ${batch.operations.length} file${batch.operations.length === 1 ? "" : "s"}`}
                        </div>
                        <div className="flex items-center gap-2 text-[11px] text-[#6A6A74] tabular-nums">
                          <span>
                            {batch.operations.length} file
                            {batch.operations.length === 1 ? "" : "s"}
                          </span>
                          <span className="text-white/15">·</span>
                          <span>
                            {groups.length} folder{groups.length === 1 ? "" : "s"}
                          </span>
                          <span className="text-white/15">·</span>
                          <span>{new Date(batch.executed_at).toLocaleString()}</span>
                          {batch.undone && (
                            <>
                              <span className="text-white/15">·</span>
                              <span>Undone</span>
                            </>
                          )}
                        </div>
                      </div>
                      {batch.can_undo && (
                        <button
                          onClick={() => setConfirmUndoBatch(batch)}
                          className="btn-secondary inline-flex items-center gap-1.5 px-3 py-1 rounded-lg text-[12px] shrink-0"
                        >
                          <RotateCcw className="w-3 h-3" /> Undo
                        </button>
                      )}
                    </div>

                    {/* Grouped Destination Folders (Clean, Scannable, Zero Path Repetition) */}
                    <div className="rounded-xl border border-white/[0.06] divide-y divide-white/[0.05] overflow-hidden">
                      {groups.map((grp) => {
                        const key = `${batch.batch_id}::${grp.folder}`;
                        const isOpen = expandedHistoryKeys.has(key);
                        return (
                          <div key={key}>
                            <button
                              type="button"
                              onClick={() => toggleSetKey(setExpandedHistoryKeys, key)}
                              className="w-full px-3.5 py-2.5 flex items-center justify-between gap-3 text-left hover:bg-white/[0.025] transition-colors"
                            >
                              <span className="flex items-center gap-2 min-w-0 text-[12px]">
                                {isOpen ? (
                                  <ChevronDown className="w-3.5 h-3.5 text-[#6A6A74] shrink-0" />
                                ) : (
                                  <ChevronRight className="w-3.5 h-3.5 text-[#6A6A74] shrink-0" />
                                )}
                                {isOpen ? (
                                  <FolderOpen className="w-3.5 h-3.5 text-sky-400 shrink-0" />
                                ) : (
                                  <Folder className="w-3.5 h-3.5 text-sky-400/90 shrink-0" />
                                )}
                                <span className="font-medium text-[#D4D4D8] truncate">
                                  {grp.folder}
                                </span>
                              </span>
                              <span className="text-[11px] text-[#6A6A74] tabular-nums shrink-0">
                                {grp.items.length} file{grp.items.length === 1 ? "" : "s"}
                              </span>
                            </button>

                            {isOpen && (
                              <div className="bg-white/[0.015] border-t border-white/[0.05] divide-y divide-white/[0.04]">
                                {grp.items.map((op) => {
                                  const fromDir = parentFolderLabel(op.source_path, folders);
                                  const name = fileBasename(op.target_path || op.source_path);
                                  return (
                                    <div
                                      key={op.id}
                                      className="pl-10 pr-4 py-2 flex items-center justify-between gap-4 text-[12px]"
                                    >
                                      <span className="flex items-center gap-2 min-w-0 text-[#D4D4D8]">
                                        <FileText className="w-3 h-3 text-[#6A6A74] shrink-0" />
                                        <span className="truncate">{name}</span>
                                      </span>
                                      <span className="text-[11px] text-[#6A6A74] truncate shrink-0 max-w-[200px]">
                                        from {fromDir}
                                      </span>
                                    </div>
                                  );
                                })}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </div>
                );
              })}
            </div>
          )
        ) : suggestions.length === 0 ? (
          <div className="py-20 px-6 text-center space-y-2 max-w-md mx-auto">
            <p className="text-[14px] font-medium text-[#D4D4D8]">Nothing waiting to be moved</p>
            <p className="text-[12px] text-[#6A6A74] leading-relaxed">
              Pick a folder above and describe how you&apos;d like it sorted—for example, putting
              each novel or project into its own folder.
            </p>
          </div>
        ) : (
          <div>
            {/* Follow-up Plan Refinement Strip */}
            {!isStreaming && (
              <form
                onSubmit={handleRefinePlan}
                className="px-7 py-3 border-b border-white/[0.06] bg-white/[0.015] flex items-center gap-2.5"
              >
                <SlidersHorizontal className="w-3.5 h-3.5 text-sky-400 shrink-0" />
                <input
                  type="text"
                  value={refineInstruction}
                  onChange={(e) => setRefineInstruction(e.target.value)}
                  disabled={planning}
                  placeholder='Refine this plan—e.g. "G.A.M.F.M and George and Mandy&#39;s First Marriage are the same show" or "Exclude PDFs"'
                  className="obsidian-input flex-1 px-3 py-1.5 rounded-lg text-[12px] placeholder:text-[#5A5A63]"
                />
                <button
                  type="submit"
                  disabled={planning || !refineInstruction.trim()}
                  className="btn-secondary inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[12px] font-medium disabled:opacity-35 shrink-0"
                >
                  <Sparkles className="w-3 h-3 text-sky-400" />
                  Refine plan
                </button>
              </form>
            )}

            {/* Group Summary Subheader with Expand/Collapse All */}
            <div className="px-7 py-2.5 border-b border-white/[0.05] flex items-center justify-between text-[11px] text-[#6A6A74]">
              <span className="tabular-nums">
                {suggestionGroups.length} destination folder
                {suggestionGroups.length === 1 ? "" : "s"} · {suggestions.length} file
                {suggestions.length === 1 ? "" : "s"}
              </span>
              {suggestionGroups.length > 1 && (
                <button
                  type="button"
                  onClick={() =>
                    setExpandedPlanFolders(
                      expandedPlanFolders.size === suggestionGroups.length
                        ? new Set()
                        : new Set(suggestionGroups.map((g) => g.folder)),
                    )
                  }
                  className="text-[#8A8A93] hover:text-[#EDEDEF] transition-colors"
                >
                  {expandedPlanFolders.size === suggestionGroups.length
                    ? "Collapse all"
                    : "Expand all"}
                </button>
              )}
            </div>

            {/* Destination Folder Groups */}
            <div className="divide-y divide-white/[0.06]">
              {suggestionGroups.map((grp) => {
                const isOpen =
                  expandedPlanFolders.has(grp.folder) ||
                  (suggestions.length <= 12 && expandedPlanFolders.size === 0);
                const groupCheckedCount = grp.items.filter((s) => !uncheckedIds.has(s.id)).length;
                const allGroupChecked = groupCheckedCount === grp.items.length;

                return (
                  <div key={grp.folder}>
                    {/* Folder Group Header Row */}
                    <div className="px-7 py-3 flex items-center justify-between gap-4 hover:bg-white/[0.02] transition-colors">
                      <div className="flex items-center gap-3 min-w-0 flex-1">
                        <Checkbox
                          checked={allGroupChecked}
                          onChange={() => toggleGroupCheck(grp.items)}
                          ariaLabel={`Select all files in ${grp.folder}`}
                        />
                        <button
                          type="button"
                          onClick={() => toggleSetKey(setExpandedPlanFolders, grp.folder)}
                          className="flex items-center gap-2 min-w-0 flex-1 text-left"
                        >
                          {isOpen ? (
                            <ChevronDown className="w-3.5 h-3.5 text-[#6A6A74] shrink-0" />
                          ) : (
                            <ChevronRight className="w-3.5 h-3.5 text-[#6A6A74] shrink-0" />
                          )}
                          {isOpen ? (
                            <FolderOpen className="w-4 h-4 text-sky-400 shrink-0" />
                          ) : (
                            <Folder className="w-4 h-4 text-sky-400/90 shrink-0" />
                          )}
                          <span className="text-[13px] font-medium text-[#EDEDEF] truncate">
                            {grp.folder}
                          </span>
                        </button>
                      </div>

                      <div className="flex items-center gap-3 shrink-0 text-[11px] tabular-nums">
                        <span className="text-[#7A7A84]">
                          {groupCheckedCount < grp.items.length
                            ? `${groupCheckedCount} / ${grp.items.length} selected`
                            : `${grp.items.length} file${grp.items.length === 1 ? "" : "s"}`}
                        </span>
                      </div>
                    </div>

                    {/* Expanded Files Inside This Destination Folder */}
                    {isOpen && (
                      <div className="bg-white/[0.012] border-t border-white/[0.04] divide-y divide-white/[0.04]">
                        {grp.items.map((s) => {
                          const isChecked = !uncheckedIds.has(s.id);
                          const fromFolder = parentFolderLabel(s.current_path, folders);

                          return (
                            <div
                              key={s.id}
                              className="pl-14 pr-7 py-2.5 hover:bg-white/[0.025] transition-colors flex items-center justify-between gap-4 group"
                            >
                              <div className="flex items-center gap-3 min-w-0 flex-1">
                                <Checkbox
                                  checked={isChecked}
                                  onChange={() => toggleCheck(s.id)}
                                  ariaLabel={`Select ${s.filename}`}
                                />
                                <div className="min-w-0 flex-1 space-y-0.5">
                                  <div className="flex items-center gap-2 min-w-0">
                                    <FileText className="w-3.5 h-3.5 text-[#6A6A74] shrink-0" />
                                    <button
                                      type="button"
                                      onClick={() => onSelectFile(s.file_id)}
                                      className="text-[12.5px] font-medium text-[#D4D4D8] hover:text-sky-300 truncate text-left"
                                    >
                                      {s.filename}
                                    </button>
                                    {s.action_type === "rename" && s.proposed_path && (
                                      <>
                                        <ArrowRight className="w-3 h-3 text-sky-400 shrink-0" />
                                        <span className="text-[12.5px] font-medium text-sky-300 truncate">
                                          {fileBasename(s.proposed_path)}
                                        </span>
                                      </>
                                    )}
                                  </div>

                                  {editingId === s.id ? (
                                    <div className="flex items-center gap-1.5 pt-1 max-w-xl">
                                      <input
                                        type="text"
                                        autoFocus
                                        value={editPath}
                                        onChange={(e) => setEditPath(e.target.value)}
                                        onKeyDown={(e) => e.key === "Escape" && setEditingId(null)}
                                        className="obsidian-input flex-1 px-2.5 py-1 rounded-md text-[11px] font-mono"
                                      />
                                      <button
                                        onClick={() => handleSaveEdit(s.id)}
                                        className="btn-primary px-2.5 py-1 rounded-md text-[11px]"
                                      >
                                        Save
                                      </button>
                                    </div>
                                  ) : (
                                    <div className="text-[11px] text-[#6A6A74] truncate pl-5">
                                      from {fromFolder}
                                    </div>
                                  )}
                                </div>
                              </div>

                              <div className="flex items-center gap-1 shrink-0 opacity-60 group-hover:opacity-100 transition-opacity">
                                <button
                                  type="button"
                                  onClick={() => {
                                    setEditingId(s.id);
                                    setEditPath(s.proposed_path ?? s.current_path);
                                  }}
                                  className="p-1.5 rounded-md text-[#8A8A93] hover:text-[#FFFFFF] hover:bg-white/[0.06]"
                                  title="Change destination"
                                >
                                  <Pencil className="w-3.5 h-3.5" />
                                </button>
                                <button
                                  type="button"
                                  onClick={() => handleDismiss(s.id)}
                                  className="p-1.5 rounded-md text-[#6A6A74] hover:text-[#EDEDEF] hover:bg-white/[0.06]"
                                  title="Skip this file"
                                >
                                  <X className="w-3.5 h-3.5" />
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>

      {/* Clean Sticky Bottom Bar when Suggestions are Present */}
      {viewMode === "plan" && suggestions.length > 0 && (
        <div className="px-7 py-3.5 border-t border-white/[0.07] bg-[#0D0D10] flex items-center justify-between gap-4">
          <div className="flex items-center gap-3 text-[12px] text-[#8A8A93]">
            <button
              type="button"
              onClick={() =>
                setUncheckedIds(
                  checkedCount === suggestions.length
                    ? new Set(suggestions.map((s) => s.id))
                    : new Set(),
                )
              }
              className="text-[#A1A1AA] hover:text-[#FFFFFF] transition-colors"
            >
              {checkedCount === suggestions.length ? "Deselect all" : "Select all"}
            </button>
            <span className="text-white/15">·</span>
            <span className="tabular-nums">
              {checkedCount} of {suggestions.length} selected
            </span>
          </div>

          <div className="flex items-center gap-3">
            {isStreaming && (
              <span className="text-[11px] text-[#7A7A84]">
                Wait for plan to finish or stop to move what&apos;s ready
              </span>
            )}
            <button
              type="button"
              disabled={isStreaming || isPreparingPreview || checkedCount === 0}
              onClick={openConfirmModal}
              className="btn-primary inline-flex items-center gap-1.5 px-4 py-2 rounded-lg text-[12px] disabled:opacity-35"
            >
              {isPreparingPreview && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {isPreparingPreview
                ? "Checking..."
                : `Review & move ${checkedCount > 0 ? `(${checkedCount})` : ""}`}
            </button>
          </div>
        </div>
      )}

      {/* Simple Confirmation Sheet */}
      {preview && (
        <div
          onClick={(e) => {
            if (!isSubmitting && e.target === e.currentTarget) setPreview(null);
          }}
          className="fixed inset-0 bg-black/75 backdrop-blur-sm flex items-center justify-center z-50 p-4 animate-backdrop-in"
        >
          <div className="obsidian-modal w-full max-w-xl rounded-2xl overflow-hidden flex flex-col max-h-[82vh] animate-modal-in">
            <div className="px-5 py-4 border-b border-white/[0.07] flex items-center justify-between">
              <div>
                <h2 className="text-[14px] font-semibold text-[#FFFFFF]">
                  {isSubmitting
                    ? `Moving ${applyProgress?.completed ?? 0} of ${preview.report.items.length} files...`
                    : `Move ${preview.report.items.length} file${preview.report.items.length === 1 ? "" : "s"} into ${previewGroups.length} folder${previewGroups.length === 1 ? "" : "s"}?`}
                </h2>
                <p className="text-[12px] text-[#7A7A84] mt-0.5 truncate max-w-[440px]">
                  {isSubmitting && applyProgress?.current_filename
                    ? applyProgress.current_filename
                    : "You can undo this anytime from History."}
                </p>
              </div>
              <button
                onClick={() => setPreview(null)}
                disabled={isSubmitting}
                className="p-1 rounded-md text-[#6A6A74] hover:text-[#EDEDEF] disabled:opacity-30"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {isSubmitting && applyProgress && (
              <div className="px-5 py-2.5 border-b border-white/[0.06] bg-white/[0.02]">
                <div className="w-full h-1.5 rounded-full bg-white/[0.08] overflow-hidden">
                  <div
                    className="h-full bg-sky-500 rounded-full transition-all duration-150 ease-out"
                    style={{
                      width: `${Math.max(
                        4,
                        Math.round(
                          (applyProgress.completed / Math.max(1, applyProgress.total)) * 100,
                        ),
                      )}%`,
                    }}
                  />
                </div>
              </div>
            )}

            {!preview.report.all_valid && !isSubmitting && (
              <div className="px-5 py-3 border-b border-amber-500/20 bg-amber-500/[0.06] space-y-2 text-[12px]">
                <div className="text-amber-300 font-medium">
                  Some destinations already exist. Choose how to handle conflicts:
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setConflictStrategy("auto_rename")}
                    className={`px-3 py-1 rounded-lg border text-[11px] font-medium transition-colors ${
                      conflictStrategy === "auto_rename"
                        ? "bg-sky-500/15 border-sky-500/50 text-sky-300"
                        : "border-white/[0.1] text-[#A1A1AA] hover:text-[#EDEDEF]"
                    }`}
                  >
                    Auto-number conflicts (file (2).ext)
                  </button>
                  <button
                    type="button"
                    onClick={() => setConflictStrategy("skip")}
                    className={`px-3 py-1 rounded-lg border text-[11px] font-medium transition-colors ${
                      conflictStrategy === "skip"
                        ? "bg-sky-500/15 border-sky-500/50 text-sky-300"
                        : "border-white/[0.1] text-[#A1A1AA] hover:text-[#EDEDEF]"
                    }`}
                  >
                    Skip conflicting files
                  </button>
                </div>
              </div>
            )}

            <div className="flex-1 overflow-y-auto divide-y divide-white/[0.05]">
              {previewGroups.map((grp) => {
                const isOpen = expandedPreviewFolders.has(grp.folder);
                const conflictCount = grp.items.filter((i) => !i.valid).length;
                return (
                  <div key={grp.folder}>
                    <button
                      type="button"
                      onClick={() => toggleSetKey(setExpandedPreviewFolders, grp.folder)}
                      className="w-full px-5 py-3 flex items-center justify-between gap-3 text-left hover:bg-white/[0.025] transition-colors"
                    >
                      <span className="flex items-center gap-2 min-w-0 text-[12px]">
                        {isOpen ? (
                          <ChevronDown className="w-3.5 h-3.5 text-[#6A6A74] shrink-0" />
                        ) : (
                          <ChevronRight className="w-3.5 h-3.5 text-[#6A6A74] shrink-0" />
                        )}
                        <Folder className="w-3.5 h-3.5 text-sky-400 shrink-0" />
                        <span className="font-medium text-[#EDEDEF] truncate">{grp.folder}</span>
                      </span>
                      <span className="flex items-center gap-2.5 shrink-0 text-[11px] tabular-nums">
                        <span className="text-[#7A7A84]">
                          {grp.items.length} file{grp.items.length === 1 ? "" : "s"}
                        </span>
                        {conflictCount > 0 ? (
                          <span className="text-red-400 font-medium">
                            {conflictCount} conflict{conflictCount === 1 ? "" : "s"}
                          </span>
                        ) : (
                          <span className="text-emerald-400">Ready</span>
                        )}
                      </span>
                    </button>

                    {isOpen && (
                      <div className="bg-white/[0.015] border-t border-white/[0.04] divide-y divide-white/[0.04]">
                        {grp.items.map((item, idx) => (
                          <div key={idx} className="pl-11 pr-5 py-2 space-y-0.5 text-[12px]">
                            <div className="flex items-center justify-between gap-3">
                              <span className="text-[#D4D4D8] truncate">{item.filename}</span>
                              {!item.valid && (
                                <span className="text-[11px] text-red-400 shrink-0">Conflict</span>
                              )}
                            </div>
                            {item.conflict_reason && (
                              <div className="text-[11px] text-red-300">{item.conflict_reason}</div>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>

            <div className="px-5 py-3.5 border-t border-white/[0.07] bg-white/[0.015] flex items-center justify-end gap-2">
              <button
                onClick={() => setPreview(null)}
                disabled={isSubmitting}
                className="px-3.5 py-1.5 rounded-lg text-[12px] text-[#8A8A93] hover:text-[#EDEDEF] disabled:opacity-35"
              >
                Cancel
              </button>
              <button
                onClick={handleConfirmMove}
                disabled={
                  isSubmitting || (!preview.report.all_valid && conflictStrategy === "abort")
                }
                className="btn-primary inline-flex items-center gap-1.5 px-4 py-1.5 rounded-lg text-[12px] disabled:opacity-45"
              >
                {isSubmitting && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                {isSubmitting ? "Applying changes..." : "Apply changes"}
              </button>
            </div>
          </div>
        </div>
      )}
      <ConfirmDialog
        open={confirmUndoBatch !== null}
        title="Undo this organization run?"
        description="Every file from this run will be moved back to its previous folder. Files that were modified or moved outside Sortwise won't be overwritten."
        details={
          confirmUndoBatch && (
            <>
              <div className="font-medium text-[#EDEDEF]">
                {confirmUndoBatch.run_label ||
                  `Moved ${confirmUndoBatch.operations.length} file${confirmUndoBatch.operations.length === 1 ? "" : "s"}`}
              </div>
              <div className="text-[11px] text-[#7A7A84] tabular-nums">
                {confirmUndoBatch.operations.length} file
                {confirmUndoBatch.operations.length === 1 ? "" : "s"} ·{" "}
                {new Date(confirmUndoBatch.executed_at).toLocaleString()}
              </div>
            </>
          )
        }
        confirmLabel="Undo & restore files"
        busyLabel="Restoring files..."
        busy={isUndoing}
        onConfirm={handleConfirmUndo}
        onCancel={() => setConfirmUndoBatch(null)}
      />
      <ConfirmDialog
        open={confirmDeletePlaybook !== null}
        title="Delete playbook?"
        description="This removes the saved playbook shortcut. Your files and folder history are unaffected."
        details={
          confirmDeletePlaybook && (
            <div className="font-medium text-[#EDEDEF]">{confirmDeletePlaybook.name}</div>
          )
        }
        confirmLabel="Delete playbook"
        tone="danger"
        onConfirm={handleConfirmDeletePlaybook}
        onCancel={() => setConfirmDeletePlaybook(null)}
      />
    </div>
  );
}
