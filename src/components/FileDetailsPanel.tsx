import { FormEvent, useEffect, useState } from "react";
import {
  ExternalLink,
  EyeOff,
  FolderOpen,
  AlertCircle,
  X,
  Sparkles,
  Plus,
  FolderInput,
  Pencil,
} from "lucide-react";
import { pickFolderDialog, sortwiseApi } from "../api/sortwise";
import { ConfirmDialog, InfoHint } from "./UiPrimitives";
import type { FileDetailsDto } from "../types/sortwise";

interface FileDetailsPanelProps {
  fileId: number | null;
  onClose: () => void;
  onFileExcluded: (fileId: number) => void;
  onSelectFile?: (fileId: number) => void;
  onFileMutated?: () => void;
}

type InspectorTab = "info" | "ai" | "text";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function FileDetailsPanel({
  fileId,
  onClose,
  onFileExcluded,
  onSelectFile,
  onFileMutated,
}: FileDetailsPanelProps) {
  const [details, setDetails] = useState<FileDetailsDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<InspectorTab>("info");
  const [addingTag, setAddingTag] = useState(false);
  const [newTag, setNewTag] = useState("");
  const [renaming, setRenaming] = useState(false);
  const [renameInput, setRenameInput] = useState("");
  const [opFeedback, setOpFeedback] = useState<{ batchId?: string; text: string } | null>(null);
  const [confirmAction, setConfirmAction] = useState<
    | { kind: "move"; destDir: string; targetPath: string }
    | { kind: "undo"; batchId: string }
    | { kind: "exclude" }
    | null
  >(null);
  const [confirmBusy, setConfirmBusy] = useState(false);
  const [analyzing, setAnalyzing] = useState(false);

  useEffect(() => {
    if (fileId === null) {
      setDetails(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    setActiveTab("info");
    setAddingTag(false);
    setRenaming(false);
    setOpFeedback(null);
    sortwiseApi
      .getFileDetails(fileId)
      .then((res) => {
        if (!cancelled) setDetails(res);
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [fileId]);

  if (fileId === null) return null;

  const reloadDetails = async (id: number) => {
    const fresh = await sortwiseApi.getFileDetails(id);
    setDetails(fresh);
  };

  const handleExclude = () => {
    setConfirmAction({ kind: "exclude" });
  };

  const handleAddTag = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = newTag.trim();
    if (!trimmed || !details) {
      setAddingTag(false);
      return;
    }
    const updatedTags = await sortwiseApi.addFileTag(details.file.id, trimmed);
    setDetails({ ...details, tags: updatedTags });
    setNewTag("");
    setAddingTag(false);
  };

  const handleRemoveTag = async (tagName: string) => {
    if (!details) return;
    const updatedTags = await sortwiseApi.removeFileTag(details.file.id, tagName);
    setDetails({ ...details, tags: updatedTags });
  };

  const handleAnalyzeNow = async () => {
    if (!details) return;
    setAnalyzing(true);
    setError(null);
    try {
      await sortwiseApi.analyzeSingleFile(details.file.id);
      await reloadDetails(details.file.id);
      onFileMutated?.();
    } catch (err: unknown) {
      setError(String(err));
    } finally {
      setAnalyzing(false);
    }
  };

  const handleRenameSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!details || !renameInput.trim() || renameInput.trim() === details.file.filename) {
      setRenaming(false);
      return;
    }
    setError(null);
    const sep = details.file.path.includes("\\") ? "\\" : "/";
    const idx = details.file.path.lastIndexOf(sep);
    const parent = idx >= 0 ? details.file.path.slice(0, idx) : "";
    const targetPath = parent ? `${parent}${sep}${renameInput.trim()}` : renameInput.trim();
    try {
      const res = await sortwiseApi.applyOperations(
        [{ file_id: details.file.id, op_type: "rename", target_path: targetPath }],
        true,
      );
      setRenaming(false);
      setOpFeedback({ batchId: res.batch_id, text: `Renamed to ${renameInput.trim()}` });
      await reloadDetails(details.file.id);
      onFileMutated?.();
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleMoveFile = async () => {
    if (!details) return;
    const destDir = await pickFolderDialog();
    if (!destDir) return;
    setError(null);
    const sep = destDir.includes("\\") ? "\\" : "/";
    const targetPath = `${destDir.replace(/[\\/]$/, "")}${sep}${details.file.filename}`;
    setConfirmAction({ kind: "move", destDir, targetPath });
  };

  const handleUndoInline = () => {
    if (!opFeedback?.batchId || !details) return;
    setConfirmAction({ kind: "undo", batchId: opFeedback.batchId });
  };

  const executeConfirmedAction = async () => {
    if (!confirmAction || !details || confirmBusy) return;
    setConfirmBusy(true);
    setError(null);
    try {
      if (confirmAction.kind === "move") {
        const res = await sortwiseApi.applyOperations(
          [{ file_id: details.file.id, op_type: "move", target_path: confirmAction.targetPath }],
          true,
        );
        setOpFeedback({
          batchId: res.batch_id,
          text: `Moved to ${confirmAction.destDir.split(/[\\/]/).pop()}`,
        });
        setConfirmAction(null);
        await reloadDetails(details.file.id);
        onFileMutated?.();
      } else if (confirmAction.kind === "undo") {
        await sortwiseApi.undoOperationBatch(confirmAction.batchId);
        setOpFeedback({ text: "Restored to original location" });
        setConfirmAction(null);
        await reloadDetails(details.file.id);
        onFileMutated?.();
      } else if (confirmAction.kind === "exclude") {
        await sortwiseApi.excludeFile(details.file.id);
        setConfirmAction(null);
        onFileExcluded(details.file.id);
        onClose();
      }
    } catch (err: unknown) {
      setConfirmAction(null);
      setError(String(err));
    } finally {
      setConfirmBusy(false);
    }
  };

  return (
    <aside className="w-[360px] shrink-0 border-l border-white/[0.07] bg-[#0C0C0F] flex flex-col h-full overflow-hidden animate-panel-in">
      {loading && (
        <div className="p-5 space-y-5 animate-pulse">
          <div className="flex items-start justify-between gap-3">
            <div className="space-y-2 flex-1">
              <div className="h-4 w-44 rounded bg-white/[0.07]" />
              <div className="h-3 w-28 rounded bg-white/[0.04]" />
            </div>
            <button
              onClick={onClose}
              className="p-1 rounded-md text-[#6A6A74] hover:text-[#EDEDEF]"
              aria-label="Close inspector"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
          <div className="flex items-center gap-2">
            <div className="h-8 w-20 rounded-lg bg-white/[0.06]" />
            <div className="h-8 w-8 rounded-lg bg-white/[0.03]" />
            <div className="h-8 w-8 rounded-lg bg-white/[0.03]" />
          </div>
          <div className="space-y-3 pt-4 border-t border-white/[0.06]">
            <div className="h-3 w-20 rounded bg-white/[0.04]" />
            <div className="h-3 w-full rounded bg-white/[0.05]" />
            <div className="h-3 w-3/4 rounded bg-white/[0.04]" />
          </div>
        </div>
      )}

      {details && !loading && (
        <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
          {/* Flat Header: Filename + Subtitle + Close + Single-Row Actions */}
          <div className="px-5 pt-4 pb-3.5 space-y-3">
            <div className="flex items-start justify-between gap-3">
              {renaming ? (
                <form onSubmit={handleRenameSubmit} className="flex-1 flex items-center gap-1.5">
                  <input
                    type="text"
                    autoFocus
                    value={renameInput}
                    onChange={(e) => setRenameInput(e.target.value)}
                    onKeyDown={(e) => e.key === "Escape" && setRenaming(false)}
                    className="obsidian-input flex-1 px-2.5 py-1 rounded-md text-[13px]"
                  />
                  <button type="submit" className="btn-primary px-2.5 py-1 rounded-md text-[11px]">
                    Save
                  </button>
                </form>
              ) : (
                <div className="space-y-1 min-w-0">
                  <h2 className="text-[14px] font-semibold tracking-[-0.015em] text-[#FFFFFF] leading-snug break-words">
                    {details.file.filename}
                  </h2>
                  <div className="flex items-center gap-1.5 text-[11px] text-[#7A7A84] tabular-nums">
                    <span className="uppercase font-medium text-[#A1A1AA]">
                      {details.file.extension || "file"}
                    </span>
                    <span className="text-white/20">·</span>
                    <span>{formatBytes(details.file.size_bytes)}</span>
                    <span className="text-white/20">·</span>
                    <span>{new Date(details.file.modified_at_fs).toLocaleDateString()}</span>
                  </div>
                </div>
              )}

              <button
                onClick={onClose}
                className="p-1 rounded-md text-[#6A6A74] hover:text-[#EDEDEF] hover:bg-white/[0.06] transition-colors shrink-0"
                aria-label="Close inspector"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {/* Single-Row Clean Action Strip */}
            <div className="flex items-center justify-between gap-2">
              <button
                onClick={() => sortwiseApi.openFileInOs(details.file.id)}
                className="btn-primary inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[12px]"
              >
                <ExternalLink className="w-3.5 h-3.5" />
                Open
              </button>

              <div className="flex items-center gap-0.5">
                <button
                  onClick={() => sortwiseApi.revealFileInOs(details.file.id)}
                  className="p-1.5 rounded-md text-[#8A8A93] hover:text-[#FFFFFF] hover:bg-white/[0.06] transition-colors"
                  title="Reveal in Explorer"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                </button>
                <button
                  onClick={handleMoveFile}
                  className="p-1.5 rounded-md text-[#8A8A93] hover:text-[#FFFFFF] hover:bg-white/[0.06] transition-colors"
                  title="Move file"
                >
                  <FolderInput className="w-3.5 h-3.5" />
                </button>
                <button
                  onClick={() => {
                    setRenameInput(details.file.filename);
                    setRenaming(true);
                  }}
                  className="p-1.5 rounded-md text-[#8A8A93] hover:text-[#FFFFFF] hover:bg-white/[0.06] transition-colors"
                  title="Rename file"
                >
                  <Pencil className="w-3.5 h-3.5" />
                </button>
                <button
                  onClick={handleExclude}
                  className="p-1.5 rounded-md text-[#6A6A74] hover:text-red-400 hover:bg-red-500/10 transition-colors"
                  title="Exclude from index"
                >
                  <EyeOff className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>

            {opFeedback && (
              <div className="flex items-center justify-between text-[11px] text-emerald-300 pt-0.5">
                <span className="truncate">{opFeedback.text}</span>
                {opFeedback.batchId && (
                  <button
                    onClick={handleUndoInline}
                    className="text-sky-400 hover:underline shrink-0 ml-2 font-medium"
                  >
                    Undo
                  </button>
                )}
              </div>
            )}

            {error && (
              <div className="flex items-start gap-2 text-[11px] text-red-300 pt-0.5">
                <AlertCircle className="w-3.5 h-3.5 shrink-0 mt-0.5" />
                <span className="break-words">{error}</span>
              </div>
            )}
          </div>

          {/* Unmistakable Full-Width Underline Tab Bar Right Below Actions */}
          <div className="px-5 border-b border-white/[0.07] grid grid-cols-3 text-[12px]">
            {(
              [
                ["info", "Details"],
                ["ai", "AI Summary"],
                ["text", "Preview"],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                onClick={() => setActiveTab(key)}
                className={`py-2.5 text-center border-b-2 -mb-px transition-colors ${
                  activeTab === key
                    ? "border-sky-400 text-sky-300 font-medium"
                    : "border-transparent text-[#7A7A84] hover:text-[#D4D4D8]"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          {/* Tab Content Area — Completely Flat, Zero Nested Cards */}
          <div key={activeTab} className="flex-1 overflow-y-auto animate-view-in">
            {/* TAB 1: INFO */}
            {activeTab === "info" && (
              <div className="divide-y divide-white/[0.06] text-[12px]">
                {/* Location */}
                <div className="px-5 py-4 space-y-1.5">
                  <div className="text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                    Location
                  </div>
                  <button
                    type="button"
                    onClick={() => sortwiseApi.revealFileInOs(details.file.id)}
                    className="text-left font-mono text-[11px] text-[#8A8A93] hover:text-sky-300 break-all leading-relaxed transition-colors"
                    title="Click to reveal in folder"
                  >
                    {details.file.path}
                  </button>
                </div>

                {/* Properties (flat key-value rows) */}
                <div className="px-5 py-4 space-y-2.5">
                  <div className="text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                    Properties
                  </div>
                  <dl className="space-y-2 text-[12px]">
                    <div className="flex items-center justify-between gap-4">
                      <dt className="text-[#6A6A74]">Status</dt>
                      <dd className="text-[#D4D4D8] capitalize">
                        {details.file.index_status.replace("_", " ")}
                      </dd>
                    </div>
                    <div className="flex items-center justify-between gap-4">
                      <dt className="text-[#6A6A74]">Modified</dt>
                      <dd className="text-[#D4D4D8] tabular-nums">
                        {new Date(details.file.modified_at_fs).toLocaleString()}
                      </dd>
                    </div>
                    <div className="flex items-center justify-between gap-4">
                      <dt className="text-[#6A6A74]">Category</dt>
                      <dd className="text-sky-300">
                        {details.analysis?.category ?? "Unassigned"}
                      </dd>
                    </div>
                  </dl>
                </div>

                {/* Tags (inline + click-to-add, zero permanent form clutter) */}
                <div className="px-5 py-4 space-y-2.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                      Tags
                    </span>
                    {!addingTag && (
                      <button
                        type="button"
                        onClick={() => setAddingTag(true)}
                        className="inline-flex items-center gap-1 text-[11px] text-[#7A7A84] hover:text-sky-300 transition-colors"
                      >
                        <Plus className="w-3 h-3" /> Add
                      </button>
                    )}
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {details.tags.length === 0 && !addingTag && (
                      <span className="text-[12px] text-[#5A5A63]">No tags</span>
                    )}
                    {details.tags.map((t) => (
                      <span
                        key={t.name}
                        className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[11px] ${
                          t.source === "user"
                            ? "bg-sky-500/12 text-sky-300"
                            : "bg-white/[0.05] text-[#A1A1AA]"
                        }`}
                      >
                        #{t.name}
                        <button
                          type="button"
                          onClick={() => handleRemoveTag(t.name)}
                          className="opacity-50 hover:opacity-100"
                          aria-label={`Remove tag ${t.name}`}
                        >
                          <X className="w-2.5 h-2.5" />
                        </button>
                      </span>
                    ))}
                  </div>

                  {addingTag && (
                    <form onSubmit={handleAddTag} className="flex items-center gap-1.5 pt-1">
                      <input
                        type="text"
                        autoFocus
                        value={newTag}
                        onChange={(e) => setNewTag(e.target.value)}
                        onKeyDown={(e) => e.key === "Escape" && setAddingTag(false)}
                        placeholder="Tag name..."
                        className="obsidian-input flex-1 px-2.5 py-1 rounded-md text-[12px] placeholder:text-[#5A5A63]"
                      />
                      <button
                        type="submit"
                        className="btn-primary px-2.5 py-1 rounded-md text-[11px]"
                      >
                        Add
                      </button>
                    </form>
                  )}
                </div>

                {details.file.error_message && (
                  <div className="px-5 py-4 space-y-1 text-amber-300">
                    <div className="text-[10px] font-medium uppercase tracking-[0.08em]">
                      Extraction error
                    </div>
                    <p className="text-[12px] text-amber-200/80">{details.file.error_message}</p>
                  </div>
                )}
              </div>
            )}

            {/* TAB 2: VOLUNTARY AI SUMMARY & RELATIONS */}
            {activeTab === "ai" && (
              <div className="divide-y divide-white/[0.06] text-[12px]">
                <div className="px-5 py-5 space-y-3">
                  {details.analysis ? (
                    <>
                      <div className="flex items-center justify-between">
                        <span className="text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                          Summary
                        </span>
                        <span className="text-[11px] text-sky-300 font-medium">
                          {details.analysis.category}
                        </span>
                      </div>
                      <p className="text-[13px] text-[#E4E4E7] leading-relaxed">
                        {details.analysis.description}
                      </p>
                      {(details.analysis.project_or_subject || details.analysis.document_type) && (
                        <dl className="pt-2 space-y-1.5 text-[12px]">
                          {details.analysis.project_or_subject && (
                            <div className="flex justify-between gap-4">
                              <dt className="text-[#6A6A74]">Project</dt>
                              <dd className="text-[#D4D4D8]">
                                {details.analysis.project_or_subject}
                              </dd>
                            </div>
                          )}
                          {details.analysis.document_type && (
                            <div className="flex justify-between gap-4">
                              <dt className="text-[#6A6A74]">Document type</dt>
                              <dd className="text-[#D4D4D8]">{details.analysis.document_type}</dd>
                            </div>
                          )}
                        </dl>
                      )}
                    </>
                  ) : (
                    <div className="py-6 text-center space-y-3">
                      <p className="text-[12px] text-[#7A7A84]">
                        No AI summary generated for this file yet.
                      </p>
                      <button
                        type="button"
                        onClick={handleAnalyzeNow}
                        disabled={analyzing}
                        className="btn-primary inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-[12px] disabled:opacity-40"
                      >
                        <Sparkles className="w-3.5 h-3.5" />
                        {analyzing ? "Analyzing..." : "Analyze with AI"}
                      </button>
                    </div>
                  )}
                </div>

                {details.relationships.length > 0 && (
                  <div className="px-5 py-4 space-y-2.5">
                    <div className="flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                      <span>Related files</span>
                      <InfoHint text="Suggested links based on filename similarity and text overlap." />
                    </div>
                    <div className="space-y-2">
                      {details.relationships.map((rel) => (
                        <button
                          key={`${rel.target_file_id}-${rel.relation_type}`}
                          type="button"
                          onClick={() => onSelectFile?.(rel.target_file_id)}
                          className="w-full text-left py-1.5 hover:text-sky-300 transition-colors space-y-0.5"
                        >
                          <div className="text-[12px] font-medium text-[#EDEDEF] truncate">
                            {rel.target_filename}
                          </div>
                          <div className="text-[11px] text-[#6A6A74]">
                            {rel.relation_type.replace(/_/g, " ")} ·{" "}
                            {Math.round(rel.confidence * 100)}%
                          </div>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* TAB 3: VOLUNTARY EXTRACTED TEXT (Unobstructed Flat Reading Pane) */}
            {activeTab === "text" && (
              <div className="px-5 py-4 space-y-5">
                {details.preview_chunks.length === 0 ? (
                  <p className="py-8 text-center text-[12px] text-[#6A6A74]">
                    Text preview isn&apos;t available for this file type.
                  </p>
                ) : (
                  details.preview_chunks.map((chunk) => (
                    <div key={chunk.chunk_index} className="space-y-1.5">
                      <p className="text-[12px] text-[#B4B4BC] whitespace-pre-wrap leading-[1.7]">
                        {chunk.content_text.slice(0, 2000)}
                        {chunk.content_text.length > 2000 ? "..." : ""}
                      </p>
                    </div>
                  ))
                )}
              </div>
            )}
          </div>
        </div>
      )}
      <ConfirmDialog
        open={confirmAction !== null && details !== null}
        title={
          confirmAction?.kind === "move"
            ? "Move this file?"
            : confirmAction?.kind === "undo"
              ? "Restore file to previous location?"
              : "Exclude file from Sortwise?"
        }
        description={
          confirmAction?.kind === "move"
            ? "You can undo this move anytime from Organization History."
            : confirmAction?.kind === "undo"
              ? "This will move the file back to where it was before."
              : "This file will be hidden from search and organization. The original file on your computer will not be deleted."
        }
        details={
          details && confirmAction ? (
            confirmAction.kind === "move" ? (
              <>
                <div className="font-medium text-[#EDEDEF] truncate">{details.file.filename}</div>
                <div className="text-[11px] text-[#7A7A84] break-all">
                  To: {confirmAction.destDir}
                </div>
              </>
            ) : (
              <div className="font-medium text-[#EDEDEF] truncate">{details.file.filename}</div>
            )
          ) : null
        }
        confirmLabel={
          confirmAction?.kind === "move"
            ? "Move file"
            : confirmAction?.kind === "undo"
              ? "Restore file"
              : "Exclude file"
        }
        busyLabel={
          confirmAction?.kind === "move"
            ? "Moving..."
            : confirmAction?.kind === "undo"
              ? "Restoring..."
              : "Excluding..."
        }
        tone={confirmAction?.kind === "exclude" ? "danger" : "primary"}
        busy={confirmBusy}
        onConfirm={executeConfirmedAction}
        onCancel={() => setConfirmAction(null)}
      />
    </aside>
  );
}
