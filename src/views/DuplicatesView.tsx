import { useCallback, useEffect, useState } from "react";
import {
  RefreshCw,
  Trash2,
  Archive,
  FileText,
  ExternalLink,
  X,
} from "lucide-react";
import { pickFolderDialog, sortwiseApi } from "../api/sortwise";
import { ConfirmDialog, InfoHint, Select } from "../components/UiPrimitives";
import type { DuplicateGroupDto, FileComparisonDto, FileRecord } from "../types/sortwise";

interface DuplicatesViewProps {
  onSelectFile: (fileId: number) => void;
  onDataChanged: () => void;
}

type GroupTab = "exact" | "version_candidate" | "near";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function shortFolder(fullPath: string): string {
  const parts = fullPath.replace(/\\/g, "/").split("/").filter(Boolean);
  return parts.length > 2 ? parts.slice(-3, -1).join(" / ") : parts.slice(0, -1).join(" / ");
}

export function DuplicatesView({ onSelectFile, onDataChanged }: DuplicatesViewProps) {
  const [activeTab, setActiveTab] = useState<GroupTab>("exact");
  const [groups, setGroups] = useState<DuplicateGroupDto[]>([]);
  const [selectedGroupId, setSelectedGroupId] = useState<number | null>(null);
  const [leftId, setLeftId] = useState<number | null>(null);
  const [rightId, setRightId] = useState<number | null>(null);
  const [comparison, setComparison] = useState<FileComparisonDto | null>(null);
  const [scanning, setScanning] = useState(false);
  const [confirmTrashFile, setConfirmTrashFile] = useState<FileRecord | null>(null);
  const [confirmArchive, setConfirmArchive] = useState<{ file: FileRecord; dir: string } | null>(
    null,
  );
  const [actionBusy, setActionBusy] = useState(false);
  const [banner, setBanner] = useState<string | null>(null);

  const loadGroups = useCallback(async () => {
    const res = await sortwiseApi.listDuplicateGroups(null, false);
    setGroups(res);
  }, []);

  useEffect(() => {
    void loadGroups();
  }, [loadGroups]);

  const filteredGroups = groups.filter((g) => g.group_type === activeTab);
  const selectedGroup =
    filteredGroups.find((g) => g.id === selectedGroupId) ?? filteredGroups[0] ?? null;

  useEffect(() => {
    if (!selectedGroup || selectedGroup.group_type === "exact") {
      setLeftId(null);
      setRightId(null);
      setComparison(null);
      return;
    }
    const members = selectedGroup.members;
    if (members.length >= 2) {
      setLeftId(members[members.length - 1].file.id);
      setRightId(members[0].file.id);
    }
  }, [selectedGroup?.id, selectedGroup?.group_type]);

  useEffect(() => {
    if (leftId === null || rightId === null || leftId === rightId) {
      setComparison(null);
      return;
    }
    let cancelled = false;
    sortwiseApi
      .compareFiles(leftId, rightId)
      .then((res) => {
        if (!cancelled) setComparison(res);
      })
      .catch(() => {
        if (!cancelled) setComparison(null);
      });
    return () => {
      cancelled = true;
    };
  }, [leftId, rightId]);

  const handleScan = async () => {
    setScanning(true);
    setBanner(null);
    try {
      const summary = await sortwiseApi.runDuplicateScan();
      await loadGroups();
      onDataChanged();
      const total = summary.exact_groups + summary.version_groups + summary.near_groups;
      setBanner(
        total > 0
          ? `Found ${summary.exact_groups} exact, ${summary.version_groups} version, and ${summary.near_groups} similar groups.`
          : "No duplicates or version groups found.",
      );
    } finally {
      setScanning(false);
    }
  };

  const handleDismiss = async (groupId: number) => {
    await sortwiseApi.dismissDuplicateGroup(groupId);
    await loadGroups();
    onDataChanged();
  };

  const handleArchive = async (file: FileRecord) => {
    const dir = await pickFolderDialog();
    if (!dir) return;
    setConfirmArchive({ file, dir });
  };

  const handleConfirmArchive = async () => {
    if (!confirmArchive || actionBusy) return;
    setActionBusy(true);
    try {
      await sortwiseApi.archiveDuplicateFile(confirmArchive.file.id, confirmArchive.dir, true);
      setBanner(`Moved "${confirmArchive.file.filename}" to archive.`);
      setConfirmArchive(null);
      await sortwiseApi.runDuplicateScan();
      await loadGroups();
      onDataChanged();
    } catch {
      setBanner("Couldn't archive that file—pick a folder inside your indexed folders.");
      setConfirmArchive(null);
    } finally {
      setActionBusy(false);
    }
  };

  const handleConfirmTrash = async () => {
    if (!confirmTrashFile || actionBusy) return;
    setActionBusy(true);
    try {
      await sortwiseApi.trashDuplicateFile(confirmTrashFile.id, true);
      setBanner(`Moved "${confirmTrashFile.filename}" to Recycle Bin.`);
      setConfirmTrashFile(null);
      await sortwiseApi.runDuplicateScan();
      await loadGroups();
      onDataChanged();
    } catch {
      setBanner("Couldn't move that file to the Recycle Bin.");
      setConfirmTrashFile(null);
    } finally {
      setActionBusy(false);
    }
  };

  const counts = {
    exact: groups.filter((g) => g.group_type === "exact").length,
    version_candidate: groups.filter((g) => g.group_type === "version_candidate").length,
    near: groups.filter((g) => g.group_type === "near").length,
  };

  return (
    <div className="flex-1 flex flex-col min-w-0 h-full overflow-hidden bg-[#09090B]">
      {/* Clean Header */}
      <header className="px-7 pt-6 pb-4 flex items-center justify-between gap-4">
        <div className="space-y-0.5">
          <div className="flex items-center gap-2">
            <h1 className="text-[18px] font-semibold tracking-[-0.02em] text-[#FFFFFF]">
              Duplicates &amp; Versions
            </h1>
            <InfoHint
              align="left"
              text="Exact copies are kept separate from document versions so you never accidentally remove a newer draft. Nothing is ever deleted automatically."
            />
          </div>
          <p className="text-[12px] text-[#7A7A84]">
            Clean up identical copies and compare different versions of your documents.
          </p>
        </div>

        <button
          type="button"
          onClick={handleScan}
          disabled={scanning}
          className="btn-primary inline-flex items-center gap-1.5 px-3.5 py-2 rounded-lg text-[12px] disabled:opacity-40 shrink-0"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${scanning ? "animate-spin" : ""}`} />
          {scanning ? "Scanning..." : "Scan now"}
        </button>
      </header>

      {/* Clean Underline Tabs */}
      <div className="px-7 border-b border-white/[0.06] flex items-center gap-6 text-[13px]">
        {(
          [
            ["exact", "Exact copies"],
            ["version_candidate", "Versions"],
            ["near", "Similar files"],
          ] as const
        ).map(([key, label]) => (
          <button
            key={key}
            type="button"
            onClick={() => {
              setActiveTab(key);
              setSelectedGroupId(null);
            }}
            className={`py-2.5 border-b-2 -mb-px transition-colors flex items-center gap-2 ${
              activeTab === key
                ? "border-sky-400 text-sky-300 font-medium"
                : "border-transparent text-[#7A7A84] hover:text-[#D4D4D8]"
            }`}
          >
            <span>{label}</span>
            {counts[key] > 0 && (
              <span className="text-[11px] text-[#6A6A74] tabular-nums">{counts[key]}</span>
            )}
          </button>
        ))}
      </div>

      {banner && (
        <div className="px-7 py-2.5 border-b border-sky-500/20 bg-sky-500/[0.06] text-sky-200 text-[12px] flex items-center justify-between">
          <span>{banner}</span>
          <button onClick={() => setBanner(null)} className="opacity-60 hover:opacity-100">
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      {/* Flat Master-Detail Content */}
      {filteredGroups.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center p-8 text-center space-y-3">
          <p className="text-[14px] font-medium text-[#D4D4D8]">
            {activeTab === "exact"
              ? "No exact duplicates found"
              : activeTab === "version_candidate"
                ? "No document versions detected"
                : "No similar files detected"}
          </p>
          <p className="text-[12px] text-[#6A6A74] max-w-sm">
            Click Scan now anytime after adding new folders to check for duplicates and revisions.
          </p>
        </div>
      ) : (
        <div className="flex-1 flex min-h-0 overflow-hidden">
          {/* Group List */}
          <aside className="w-64 shrink-0 border-r border-white/[0.06] overflow-y-auto divide-y divide-white/[0.04]">
            {filteredGroups.map((group) => {
              const isSelected = selectedGroup?.id === group.id;
              return (
                <button
                  key={group.id}
                  onClick={() => setSelectedGroupId(group.id)}
                  className={`w-full text-left px-5 py-3.5 transition-colors border-l-2 space-y-1 ${
                    isSelected
                      ? "bg-sky-500/[0.08] border-l-sky-400"
                      : "border-l-transparent hover:bg-white/[0.02]"
                  }`}
                >
                  <div className="text-[13px] font-medium text-[#EDEDEF] truncate">
                    {group.members[0]?.file.filename ?? "Group"}
                  </div>
                  <div className="text-[11px] text-[#6A6A74] tabular-nums">
                    {group.members.length} files
                    {group.group_type !== "exact" && group.similarity_score
                      ? ` · ${Math.round(group.similarity_score * 100)}% similar`
                      : ""}
                  </div>
                </button>
              );
            })}
          </aside>

          {/* Selected Group Detail */}
          {selectedGroup && (
            <div className="flex-1 flex flex-col min-w-0 overflow-hidden">
              <div className="px-6 py-4 border-b border-white/[0.06] flex items-center justify-between gap-4">
                <p className="text-[12px] text-[#8A8A93]">
                  {selectedGroup.group_type === "exact"
                    ? `These ${selectedGroup.members.length} files are 100% identical. Keep one and move extra copies to Recycle Bin.`
                    : `These ${selectedGroup.members.length} files appear to be different versions of the same document.`}
                </p>
                <button
                  type="button"
                  onClick={() => handleDismiss(selectedGroup.id)}
                  className="text-[12px] text-[#7A7A84] hover:text-[#EDEDEF] shrink-0 transition-colors"
                >
                  Keep all &amp; ignore
                </button>
              </div>

              {/* Clean Flat File Rows */}
              <div className="divide-y divide-white/[0.05] border-b border-white/[0.06] max-h-64 overflow-y-auto">
                {selectedGroup.members.map((m) => (
                  <div
                    key={m.file.id}
                    className="px-6 py-3 hover:bg-white/[0.02] transition-colors flex items-center justify-between gap-4 group"
                  >
                    <button
                      type="button"
                      onClick={() => onSelectFile(m.file.id)}
                      className="flex items-center gap-3 min-w-0 text-left flex-1"
                    >
                      <FileText className="w-4 h-4 text-sky-400/90 shrink-0" />
                      <div className="min-w-0 space-y-0.5">
                        <div className="flex items-center gap-2">
                          <span className="text-[13px] font-medium text-[#EDEDEF] truncate">
                            {m.file.filename}
                          </span>
                          {m.role_hint === "likely_newest" && (
                            <span className="text-[10px] px-1.5 py-0.5 rounded bg-emerald-500/12 text-emerald-300 font-medium shrink-0">
                              Newest
                            </span>
                          )}
                        </div>
                        <div className="text-[11px] text-[#6A6A74] truncate">
                          {shortFolder(m.file.path)} ·{" "}
                          {new Date(m.file.modified_at_fs).toLocaleDateString()} ·{" "}
                          {formatBytes(m.file.size_bytes)}
                        </div>
                      </div>
                    </button>

                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={() => sortwiseApi.openFileInOs(m.file.id)}
                        className="p-1.5 rounded-md text-[#7A7A84] hover:text-[#FFFFFF] hover:bg-white/[0.06]"
                        title="Open file"
                      >
                        <ExternalLink className="w-3.5 h-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => handleArchive(m.file)}
                        className="p-1.5 rounded-md text-[#7A7A84] hover:text-[#FFFFFF] hover:bg-white/[0.06]"
                        title="Move to archive folder"
                      >
                        <Archive className="w-3.5 h-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmTrashFile(m.file)}
                        className="p-1.5 rounded-md text-[#6A6A74] hover:text-red-400 hover:bg-red-500/10"
                        title="Move to Recycle Bin"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>

              {/* Clean Text Comparison (Only for Versions / Similar — never clutters Exact Copies!) */}
              {selectedGroup.group_type !== "exact" && (
                <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
                  <div className="px-6 py-2.5 border-b border-white/[0.06] bg-[#0C0C0F] flex flex-wrap items-center justify-between gap-3 text-[12px]">
                    <div className="flex items-center gap-2">
                      <span className="text-[#6A6A74]">Compare</span>
                      <Select
                        variant="ghost"
                        value={leftId !== null ? String(leftId) : ""}
                        onChange={(v) => setLeftId(Number(v))}
                        ariaLabel="First file to compare"
                        options={selectedGroup.members.map((m) => ({
                          value: String(m.file.id),
                          label: m.file.filename,
                        }))}
                      />
                      <span className="text-[#5A5A63]">with</span>
                      <Select
                        variant="ghost"
                        value={rightId !== null ? String(rightId) : ""}
                        onChange={(v) => setRightId(Number(v))}
                        ariaLabel="Second file to compare"
                        options={selectedGroup.members.map((m) => ({
                          value: String(m.file.id),
                          label: m.file.filename,
                        }))}
                      />
                    </div>

                    {comparison && (
                      <div className="text-[11px] text-[#7A7A84] tabular-nums">
                        <span className="text-emerald-400">+{comparison.added_lines} added</span>
                        <span className="mx-1.5 text-white/15">·</span>
                        <span className="text-red-400">-{comparison.removed_lines} removed</span>
                      </div>
                    )}
                  </div>

                  <div className="flex-1 overflow-y-auto px-6 py-4 space-y-1 text-[12px] leading-relaxed">
                    {!comparison || comparison.lines.length === 0 ? (
                      <p className="text-[#6A6A74]">
                        Pick two different files above to see what changed between them.
                      </p>
                    ) : (
                      comparison.lines.slice(0, 300).map((line, idx) => (
                        <div
                          key={idx}
                          className={`px-3 py-0.5 rounded whitespace-pre-wrap break-words ${
                            line.kind === "insert"
                              ? "bg-emerald-500/12 text-emerald-200 border-l-2 border-emerald-400"
                              : line.kind === "delete"
                                ? "bg-red-500/12 text-red-200 border-l-2 border-red-400 line-through decoration-red-400/50"
                                : "text-[#7A7A84]"
                          }`}
                        >
                          {line.content || " "}
                        </div>
                      ))
                    )}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      )}

      <ConfirmDialog
        open={confirmTrashFile !== null}
        title="Move file to Recycle Bin?"
        description="You can always restore this file from your system Recycle Bin later."
        details={
          confirmTrashFile && (
            <>
              <div className="font-medium text-[#EDEDEF] truncate">{confirmTrashFile.filename}</div>
              <div className="text-[11px] text-[#7A7A84] break-all">{confirmTrashFile.path}</div>
            </>
          )
        }
        confirmLabel="Move to Recycle Bin"
        busyLabel="Moving..."
        tone="danger"
        busy={actionBusy}
        onConfirm={handleConfirmTrash}
        onCancel={() => setConfirmTrashFile(null)}
      />

      <ConfirmDialog
        open={confirmArchive !== null}
        title="Archive this file?"
        description="The file will be moved into the selected archive folder. You can undo this anytime from Organization History."
        details={
          confirmArchive && (
            <>
              <div className="font-medium text-[#EDEDEF] truncate">
                {confirmArchive.file.filename}
              </div>
              <div className="text-[11px] text-[#7A7A84] break-all">
                To: {confirmArchive.dir}
              </div>
            </>
          )
        }
        confirmLabel="Archive file"
        busyLabel="Archiving..."
        busy={actionBusy}
        onConfirm={handleConfirmArchive}
        onCancel={() => setConfirmArchive(null)}
      />
    </div>
  );
}
