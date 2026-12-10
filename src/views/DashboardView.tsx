import { FormEvent, useState } from "react";
import {
  Search,
  FolderPlus,
  Pause,
  Play,
  RefreshCw,
  AlertTriangle,
  FileText,
  Folder,
  ArrowUpRight,
} from "lucide-react";
import type { DashboardSummaryDto, FolderRecord, IndexingStatusSummary } from "../types/sortwise";

interface DashboardViewProps {
  summary: DashboardSummaryDto | null;
  status: IndexingStatusSummary | null;
  folders: FolderRecord[];
  onSubmitSearch: (query: string) => void;
  onAddFolder: () => void;
  onPauseResume: () => void;
  onRescanAll: () => void;
  onSelectFile: (fileId: number) => void;
  onOpenDuplicates: () => void;
  onOpenOrganization: () => void;
}

export function DashboardView({
  summary,
  status,
  folders,
  onSubmitSearch,
  onAddFolder,
  onPauseResume,
  onRescanAll,
  onSelectFile,
  onOpenDuplicates,
  onOpenOrganization,
}: DashboardViewProps) {
  const [query, setQuery] = useState("");

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    onSubmitSearch(query);
  };

  const isBusy = status?.state === "indexing" || status?.state === "paused";

  return (
    <div className="flex-1 overflow-y-auto bg-[#09090B]">
      <div className="max-w-4xl mx-auto px-8 py-10 space-y-10">
        {/* Dominant Search Hero */}
        <section className="space-y-3 pt-2">
          <h1 className="text-[22px] font-semibold tracking-[-0.025em] text-[#FFFFFF]">
            Find any file by what&apos;s inside
          </h1>
          <form onSubmit={handleSubmit} className="relative flex items-center">
            <Search className="w-4 h-4 text-[#6A6A74] absolute left-4 pointer-events-none" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder='Search by topic, content, or filename...'
              className="obsidian-input w-full pl-11 pr-24 py-3 rounded-xl text-[14px] placeholder:text-[#5A5A63]"
            />
            <button
              type="submit"
              className="btn-primary absolute right-2 px-4 py-1.5 rounded-lg text-[12px]"
            >
              Search
            </button>
          </form>
        </section>

        {/* Quiet Flat Metrics Strip (No Card Soup!) */}
        <section className="grid grid-cols-2 md:grid-cols-4 border-y border-white/[0.06] divide-x divide-white/[0.06]">
          <div className="py-4 pr-4">
            <div className="text-[11px] text-[#6A6A74]">Files</div>
            <div className="text-[22px] font-semibold text-[#FFFFFF] tabular-nums mt-0.5">
              {summary?.total_files ?? 0}
            </div>
          </div>
          <div className="py-4 px-5">
            <div className="text-[11px] text-[#6A6A74]">Searchable</div>
            <div className="text-[22px] font-semibold text-[#EDEDEF] tabular-nums mt-0.5">
              {summary?.indexed_files ?? 0}
            </div>
          </div>
          <button
            type="button"
            onClick={onOpenDuplicates}
            className="py-4 px-5 text-left hover:bg-white/[0.02] transition-colors group"
          >
            <div className="flex items-center justify-between text-[11px] text-[#6A6A74] group-hover:text-[#A1A1AA]">
              <span>Duplicates &amp; versions</span>
              <ArrowUpRight className="w-3 h-3 opacity-0 group-hover:opacity-100 transition-opacity" />
            </div>
            <div className="text-[22px] font-semibold text-amber-400 tabular-nums mt-0.5">
              {summary?.duplicate_group_count ?? 0}
            </div>
          </button>
          <button
            type="button"
            onClick={onOpenOrganization}
            className="py-4 pl-5 text-left hover:bg-white/[0.02] transition-colors group"
          >
            <div className="flex items-center justify-between text-[11px] text-[#6A6A74] group-hover:text-[#A1A1AA]">
              <span>Ready to organize</span>
              <ArrowUpRight className="w-3 h-3 opacity-0 group-hover:opacity-100 transition-opacity" />
            </div>
            <div className="text-[22px] font-semibold text-sky-400 tabular-nums mt-0.5">
              {summary?.pending_suggestion_count ?? 0}
            </div>
          </button>
        </section>

        {/* Active Progress Bar (Only visible when actually scanning or paused) */}
        {isBusy && status && (
          <div className="px-4 py-3 rounded-xl bg-sky-500/[0.06] border border-sky-500/20 flex items-center justify-between gap-4 text-[12px]">
            <span className="text-sky-200">
              {status.state === "paused"
                ? "Scanning paused"
                : `Updating your library (${status.pending_jobs} remaining)...`}
            </span>
            <button
              onClick={onPauseResume}
              className="btn-secondary inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-[11px]"
            >
              {status.state === "paused" ? (
                <>
                  <Play className="w-3 h-3" /> Resume
                </>
              ) : (
                <>
                  <Pause className="w-3 h-3" /> Pause
                </>
              )}
            </button>
          </div>
        )}

        {/* Two Clean Flat Columns: Folders & Recent Files */}
        <section className="grid md:grid-cols-2 gap-10">
          {/* Folders */}
          <div className="space-y-3">
            <div className="flex items-center justify-between pb-2 border-b border-white/[0.06]">
              <h2 className="text-[11px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                Folders
              </h2>
              <div className="flex items-center gap-2">
                {folders.length > 0 && (
                  <button
                    onClick={onRescanAll}
                    className="p-1 rounded-md text-[#7A7A84] hover:text-[#EDEDEF] hover:bg-white/[0.05] transition-colors"
                    title="Refresh folders"
                  >
                    <RefreshCw className="w-3.5 h-3.5" />
                  </button>
                )}
                <button
                  onClick={onAddFolder}
                  className="inline-flex items-center gap-1 text-[12px] text-sky-400 hover:text-sky-300 font-medium transition-colors"
                >
                  <FolderPlus className="w-3.5 h-3.5" />
                  Add folder
                </button>
              </div>
            </div>

            {folders.length === 0 ? (
              <div className="py-8 text-center space-y-2.5">
                <p className="text-[12px] text-[#6A6A74]">
                  No folders added yet. Sortwise only reads folders you choose.
                </p>
                <button
                  onClick={onAddFolder}
                  className="btn-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-[12px]"
                >
                  <FolderPlus className="w-3.5 h-3.5" /> Choose your first folder
                </button>
              </div>
            ) : (
              <ul className="divide-y divide-white/[0.04]">
                {folders.map((f) => {
                  const name = f.path.split(/[\\/]/).filter(Boolean).pop() || f.path;
                  return (
                    <li
                      key={f.id}
                      className="py-2.5 flex items-center justify-between gap-3"
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        <Folder className="w-4 h-4 text-sky-400/90 shrink-0" />
                        <div className="min-w-0">
                          <div className="text-[13px] font-medium text-[#EDEDEF] truncate">
                            {name}
                          </div>
                          <div className="text-[11px] text-[#5A5A63] truncate">{f.path}</div>
                        </div>
                      </div>
                      <span className="text-[11px] text-[#6A6A74] tabular-nums shrink-0">
                        {f.file_count} files
                      </span>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>

          {/* Recent Files */}
          <div className="space-y-3">
            <div className="pb-2 border-b border-white/[0.06]">
              <h2 className="text-[11px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                Recent files
              </h2>
            </div>

            {!summary || summary.recent_files.length === 0 ? (
              <p className="py-8 text-center text-[12px] text-[#6A6A74]">
                Your recently updated files will appear here.
              </p>
            ) : (
              <ul className="divide-y divide-white/[0.04]">
                {summary.recent_files.slice(0, 7).map((file) => (
                  <li key={file.id}>
                    <button
                      onClick={() => onSelectFile(file.id)}
                      className="w-full py-2.5 flex items-center justify-between gap-3 text-left hover:bg-white/[0.025] px-2 -mx-2 rounded-lg transition-colors"
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        <FileText className="w-3.5 h-3.5 text-sky-400/80 shrink-0" />
                        <span className="text-[13px] text-[#EDEDEF] truncate">
                          {file.filename}
                        </span>
                      </div>
                      <span className="text-[10px] uppercase text-[#6A6A74] shrink-0">
                        {file.extension || "file"}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </section>

        {/* Unreadable Files (only shown when errors exist) */}
        {summary && summary.error_records.length > 0 && (
          <section className="pt-4 border-t border-white/[0.06] space-y-2.5">
            <div className="flex items-center gap-2 text-amber-300 text-[12px] font-medium">
              <AlertTriangle className="w-3.5 h-3.5" />
              {summary.error_records.length} file{summary.error_records.length === 1 ? "" : "s"}{" "}
              couldn&apos;t be read
            </div>
            <ul className="space-y-1 text-[12px]">
              {summary.error_records.slice(0, 5).map((errFile) => (
                <li key={errFile.id}>
                  <button
                    onClick={() => onSelectFile(errFile.id)}
                    className="text-[#8A8A93] hover:text-amber-200 truncate block text-left"
                  >
                    {errFile.filename}
                  </button>
                </li>
              ))}
            </ul>
          </section>
        )}
      </div>
    </div>
  );
}
