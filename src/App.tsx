import { useCallback, useEffect, useState } from "react";
import {
  LayoutDashboard,
  Search,
  Copy,
  FolderKanban,
  Settings,
  Folder,
  ChevronDown,
  ChevronRight,
  Sun,
  Moon,
  Bookmark,
  X,
} from "lucide-react";
import { pickFolderDialog, sortwiseApi } from "./api/sortwise";
import { FileDetailsPanel } from "./components/FileDetailsPanel";
import { useTheme } from "./hooks/useTheme";
import { DashboardView } from "./views/DashboardView";
import { DuplicatesView } from "./views/DuplicatesView";
import { OrganizationView } from "./views/OrganizationView";
import { SearchExplorerView } from "./views/SearchExplorerView";
import { SettingsView } from "./views/SettingsView";
import type {
  CategoryRecord,
  DashboardSummaryDto,
  FolderRecord,
  IndexingStatusSummary,
  SavedViewRecord,
} from "./types/sortwise";

type ActiveTab = "dashboard" | "search" | "duplicates" | "organization" | "settings";

export default function App() {
  const { theme, toggleTheme } = useTheme();
  const [tab, setTab] = useState<ActiveTab>("dashboard");
  const [previousTab, setPreviousTab] = useState<Exclude<ActiveTab, "settings">>("dashboard");
  const [searchQuery, setSearchQuery] = useState("");
  const [searchFocusSignal, setSearchFocusSignal] = useState(0);
  const [activeFolderFilter, setActiveFolderFilter] = useState<number | null>(null);
  const [activeCategoryFilter, setActiveCategoryFilter] = useState<string>("");
  const [activeSavedView, setActiveSavedView] = useState<SavedViewRecord | null>(null);
  const [savedViews, setSavedViews] = useState<SavedViewRecord[]>([]);
  const [showCategoriesNav, setShowCategoriesNav] = useState(true);
  const [selectedFileId, setSelectedFileId] = useState<number | null>(null);
  const [folders, setFolders] = useState<FolderRecord[]>([]);
  const [categories, setCategories] = useState<CategoryRecord[]>([]);
  const [status, setStatus] = useState<IndexingStatusSummary | null>(null);
  const [summary, setSummary] = useState<DashboardSummaryDto | null>(null);

  const refreshState = useCallback(async () => {
    try {
      const [f, cats, st, sum, views] = await Promise.all([
        sortwiseApi.listFolders(),
        sortwiseApi.listCategories(),
        sortwiseApi.getIndexingStatus(),
        sortwiseApi.getDashboardSummary(),
        sortwiseApi.listSavedViews(),
      ]);
      setFolders(f);
      setCategories(cats);
      setStatus(st);
      setSummary(sum);
      setSavedViews(views);
    } catch {
      // Ignore transient errors during web-only preview
    }
  }, []);

  useEffect(() => {
    void refreshState();
    const timer = window.setInterval(() => {
      void refreshState();
    }, 2500);
    return () => window.clearInterval(timer);
  }, [refreshState]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void sortwiseApi
      .onFocusFile((fileId) => {
        if (!active) return;
        setTab("search");
        setSelectedFileId(fileId);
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
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const isEditable =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target?.isContentEditable;

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setTab("search");
        setSearchFocusSignal((n) => n + 1);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        if (tab !== "settings") setPreviousTab(tab);
        setTab("settings");
        return;
      }

      if (!isEditable && e.key === "/" && tab !== "settings") {
        e.preventDefault();
        setTab("search");
        setSearchFocusSignal((n) => n + 1);
        return;
      }

      if (!isEditable && e.key === "Escape" && selectedFileId !== null && tab !== "settings") {
        setSelectedFileId(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [tab, selectedFileId]);

  const handleAddFolder = async () => {
    const path = await pickFolderDialog();
    if (!path) return;
    await sortwiseApi.addFolder(path);
    await refreshState();
  };

  const handleRemoveFolder = async (folderId: number) => {
    await sortwiseApi.removeFolder(folderId);
    if (activeFolderFilter === folderId) setActiveFolderFilter(null);
    await refreshState();
  };

  const handleRescan = async (folderId?: number) => {
    await sortwiseApi.triggerRescan(folderId);
    await refreshState();
  };

  const handlePauseResume = async () => {
    if (status?.state === "paused") {
      await sortwiseApi.resumeIndexing();
    } else {
      await sortwiseApi.pauseIndexing();
    }
    await refreshState();
  };

  const handleDashboardSearch = (q: string) => {
    setSearchQuery(q);
    setTab("search");
  };

  const openSettings = () => {
    if (tab !== "settings") {
      setPreviousTab(tab);
    }
    setTab("settings");
  };

  const selectFolderInExplorer = (folderId: number | null) => {
    setActiveSavedView(null);
    setActiveFolderFilter(folderId);
    setTab("search");
  };

  const selectCategoryInExplorer = (catName: string) => {
    setActiveSavedView(null);
    setActiveCategoryFilter(activeCategoryFilter === catName && tab === "search" ? "" : catName);
    setTab("search");
  };

  const applySavedView = (view: SavedViewRecord) => {
    setActiveSavedView(view);
    setSearchQuery(view.query);
    setActiveFolderFilter(view.folder_id);
    setActiveCategoryFilter(view.category);
    setTab("search");
  };

  const handleDeleteSavedView = async (viewId: number) => {
    const updated = await sortwiseApi.deleteSavedView(viewId);
    setSavedViews(updated);
    if (activeSavedView?.id === viewId) setActiveSavedView(null);
  };

  // Dedicated Linear-style Settings mode (single sidebar, never double)
  if (tab === "settings") {
    return (
      <div className="h-screen w-screen overflow-hidden animate-view-in">
        <SettingsView
          folders={folders}
          categories={categories}
          theme={theme}
          onToggleTheme={toggleTheme}
          onBack={() => setTab(previousTab)}
          onAddFolder={handleAddFolder}
          onRemoveFolder={handleRemoveFolder}
          onRescanFolder={(id) => handleRescan(id)}
          onCategoriesChanged={() => {
            void refreshState();
          }}
          onFoldersChanged={() => {
            void refreshState();
          }}
        />
      </div>
    );
  }

  return (
    <div className="h-screen w-screen flex bg-[#09090B] text-[#EDEDEF] overflow-hidden">
      {/* Single Unified Navigation Rail (No Double Sidebar Anywhere) */}
      <nav className="w-56 shrink-0 border-r border-white/[0.07] bg-[#0D0D10] flex flex-col justify-between p-3.5 overflow-hidden">
        <div className="flex flex-col min-h-0 flex-1 space-y-5 overflow-hidden">
          <div className="px-2.5 pt-1 flex items-center gap-2 shrink-0">
            <span className="w-2 h-2 rounded-full bg-sky-400 shadow-[0_0_8px_rgba(56,189,248,0.6)]" />
            <span className="text-[14px] font-semibold tracking-[-0.02em] text-[#FFFFFF]">
              Sortwise
            </span>
          </div>

          <div className="space-y-0.5 shrink-0">
            <button
              onClick={() => setTab("dashboard")}
              className={`w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                tab === "dashboard"
                  ? "bg-sky-500/12 text-sky-300 font-medium"
                  : "text-[#8A8A93] hover:bg-white/[0.035] hover:text-[#D4D4D8]"
              }`}
            >
              <LayoutDashboard className="w-3.5 h-3.5 opacity-80" />
              Dashboard
            </button>
            <button
              onClick={() => {
                setActiveFolderFilter(null);
                setActiveCategoryFilter("");
                setTab("search");
              }}
              title="Search & Explorer (Ctrl+K)"
              className={`w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                tab === "search" && activeFolderFilter === null && activeCategoryFilter === ""
                  ? "bg-sky-500/12 text-sky-300 font-medium"
                  : "text-[#8A8A93] hover:bg-white/[0.035] hover:text-[#D4D4D8]"
              }`}
            >
              <Search className="w-3.5 h-3.5 opacity-80" />
              Search &amp; Explorer
            </button>
            <button
              onClick={() => setTab("duplicates")}
              className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                tab === "duplicates"
                  ? "bg-sky-500/12 text-sky-300 font-medium"
                  : "text-[#8A8A93] hover:bg-white/[0.035] hover:text-[#D4D4D8]"
              }`}
            >
              <span className="flex items-center gap-2.5">
                <Copy className="w-3.5 h-3.5 opacity-80" />
                Duplicates
              </span>
              {(summary?.duplicate_group_count ?? 0) > 0 && (
                <span className="text-[11px] text-amber-400/90 tabular-nums">
                  {summary?.duplicate_group_count}
                </span>
              )}
            </button>
            <button
              onClick={() => setTab("organization")}
              className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                tab === "organization"
                  ? "bg-sky-500/12 text-sky-300 font-medium"
                  : "text-[#8A8A93] hover:bg-white/[0.035] hover:text-[#D4D4D8]"
              }`}
            >
              <span className="flex items-center gap-2.5">
                <FolderKanban className="w-3.5 h-3.5 opacity-80" />
                Organization
              </span>
              {(summary?.pending_suggestion_count ?? 0) > 0 && (
                <span className="text-[11px] text-[#D4D4D8] tabular-nums">
                  {summary?.pending_suggestion_count}
                </span>
              )}
            </button>
          </div>

          {/* Unified Folders & Categories directly inside the single rail */}
          <div className="flex-1 overflow-y-auto space-y-5 pt-3 border-t border-white/[0.06] pr-0.5">
            {savedViews.length > 0 && (
              <div className="space-y-0.5">
                <div className="px-2.5 pb-1 text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                  Saved Views
                </div>
                {savedViews.map((v) => {
                  const isActive = tab === "search" && activeSavedView?.id === v.id;
                  return (
                    <div
                      key={v.id}
                      className={`group flex items-center justify-between gap-1 px-2.5 py-1.5 rounded-lg text-[12px] transition-colors ${
                        isActive
                          ? "bg-sky-500/12 text-sky-300 font-medium"
                          : "text-[#8A8A93] hover:bg-white/[0.035] hover:text-[#D4D4D8]"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => applySavedView(v)}
                        className="flex items-center gap-2 min-w-0 flex-1 text-left"
                      >
                        <Bookmark className="w-3 h-3 shrink-0 opacity-75" />
                        <span className="truncate">{v.name}</span>
                      </button>
                      {!v.is_builtin && (
                        <button
                          type="button"
                          onClick={() => void handleDeleteSavedView(v.id)}
                          className="opacity-0 group-hover:opacity-100 p-0.5 text-[#6A6A74] hover:text-red-400 transition-opacity"
                          title="Delete view"
                        >
                          <X className="w-3 h-3" />
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            )}

            {folders.length > 0 && (
              <div className="space-y-0.5">
                <div className="px-2.5 pb-1 text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                  Folders
                </div>
                {folders.map((f) => {
                  const isActive = tab === "search" && activeFolderFilter === f.id;
                  return (
                    <button
                      key={f.id}
                      onClick={() => selectFolderInExplorer(isActive ? null : f.id)}
                      className={`w-full flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg text-[12px] transition-colors ${
                        isActive
                          ? "bg-sky-500/12 text-sky-300 font-medium"
                          : "text-[#8A8A93] hover:bg-white/[0.035] hover:text-[#D4D4D8]"
                      }`}
                      title={f.path}
                    >
                      <span className="flex items-center gap-2 min-w-0">
                        <Folder className="w-3.5 h-3.5 shrink-0 opacity-75" />
                        <span className="truncate">
                          {f.path.split(/[\\/]/).filter(Boolean).pop() || f.path}
                        </span>
                      </span>
                      <span className="text-[10px] text-[#5A5A63] tabular-nums shrink-0">
                        {f.file_count}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}

            {categories.length > 0 && (
              <div className="space-y-0.5">
                <button
                  type="button"
                  onClick={() => setShowCategoriesNav(!showCategoriesNav)}
                  className="w-full px-2.5 pb-1 flex items-center justify-between text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63] hover:text-[#8A8A93] transition-colors"
                >
                  <span>Categories</span>
                  {showCategoriesNav ? (
                    <ChevronDown className="w-3 h-3" />
                  ) : (
                    <ChevronRight className="w-3 h-3" />
                  )}
                </button>
                {showCategoriesNav &&
                  categories.map((cat) => {
                    const isActive = tab === "search" && activeCategoryFilter === cat.name;
                    return (
                      <button
                        key={cat.id}
                        onClick={() => selectCategoryInExplorer(cat.name)}
                        className={`w-full text-left px-2.5 py-1 rounded-lg text-[12px] transition-colors truncate ${
                          isActive
                            ? "bg-sky-500/12 text-sky-300 font-medium"
                            : "text-[#7A7A84] hover:bg-white/[0.035] hover:text-[#D4D4D8]"
                        }`}
                      >
                        {cat.name}
                      </button>
                    );
                  })}
              </div>
            )}
          </div>
        </div>

        <div className="border-t border-white/[0.06] pt-2.5 shrink-0 flex items-center gap-1">
          <button
            onClick={openSettings}
            title="Settings (Ctrl+,)"
            className="flex-1 flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-[13px] text-[#8A8A93] hover:bg-white/[0.035] hover:text-[#D4D4D8] transition-colors"
          >
            <Settings className="w-3.5 h-3.5 opacity-80" />
            Settings
          </button>
          <button
            type="button"
            onClick={toggleTheme}
            title={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
            aria-label={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
            className="p-1.5 rounded-lg text-[#8A8A93] hover:bg-white/[0.05] hover:text-[#EDEDEF] transition-colors shrink-0"
          >
            {theme === "dark" ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
          </button>
        </div>
      </nav>

      {/* Main Workspace + File Details Side Panel */}
      <main className="flex-1 flex min-w-0 h-full overflow-hidden">
        <div key={tab} className="flex-1 flex min-w-0 h-full overflow-hidden animate-view-in">
          {tab === "dashboard" && (
            <DashboardView
              summary={summary}
              status={status}
              folders={folders}
              onSubmitSearch={handleDashboardSearch}
              onAddFolder={handleAddFolder}
              onPauseResume={handlePauseResume}
              onRescanAll={() => handleRescan()}
              onSelectFile={setSelectedFileId}
              onOpenDuplicates={() => setTab("duplicates")}
              onOpenOrganization={() => setTab("organization")}
            />
          )}

          {tab === "search" && (
            <SearchExplorerView
              initialQuery={searchQuery}
              focusSignal={searchFocusSignal}
              folders={folders}
              folderFilter={activeFolderFilter}
              categoryFilter={activeCategoryFilter}
              activeSavedView={activeSavedView}
              onSavedViewsChanged={() => {
                void refreshState();
              }}
              onChangeFolderFilter={setActiveFolderFilter}
              onChangeCategoryFilter={setActiveCategoryFilter}
              selectedFileId={selectedFileId}
              onSelectFile={setSelectedFileId}
            />
          )}

          {tab === "duplicates" && (
            <DuplicatesView
              onSelectFile={setSelectedFileId}
              onDataChanged={() => {
                void refreshState();
              }}
            />
          )}

          {tab === "organization" && (
            <OrganizationView
              folders={folders}
              onSelectFile={setSelectedFileId}
              onDataChanged={() => {
                void refreshState();
              }}
            />
          )}
        </div>

        <FileDetailsPanel
          fileId={selectedFileId}
          onClose={() => setSelectedFileId(null)}
          onSelectFile={setSelectedFileId}
          onFileMutated={() => {
            void refreshState();
          }}
          onFileExcluded={() => {
            void refreshState();
          }}
        />
      </main>
    </div>
  );
}
