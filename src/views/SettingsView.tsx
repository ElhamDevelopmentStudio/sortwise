import { FormEvent, useCallback, useEffect, useState } from "react";
import {
  ArrowLeft,
  FolderPlus,
  Trash2,
  RefreshCw,
  KeyRound,
  Folder,
  Tag,
  Sparkles,
  CheckCircle2,
  AlertCircle,
  Plus,
  Pencil,
  Lock,
  ChevronDown,
  ChevronRight,
  SlidersHorizontal,
  X,
  Sun,
  Moon,
  Keyboard,
  ScanText,
  Radar,
} from "lucide-react";
import { sortwiseApi } from "../api/sortwise";
import {
  ConfirmDialog,
  InfoHint,
  Kbd,
  NumberStepper,
  Select,
  ToggleSwitch,
} from "../components/UiPrimitives";
import type { ThemeMode } from "../hooks/useTheme";
import type {
  CategoryRecord,
  FolderRecord,
  OcrSettingsDto,
  ProviderConfigRecord,
  ProvidersOverviewDto,
} from "../types/sortwise";

interface SettingsViewProps {
  folders: FolderRecord[];
  categories: CategoryRecord[];
  theme: ThemeMode;
  onToggleTheme: () => void;
  onBack: () => void;
  onAddFolder: () => void;
  onRemoveFolder: (folderId: number) => void;
  onRescanFolder: (folderId: number) => void;
  onCategoriesChanged: () => void;
  onFoldersChanged: () => void;
}

type SettingsSection = "ai" | "folders" | "categories" | "shortcuts";

interface ProviderPreset {
  key: "deepseek" | "glm" | "openai" | "ollama" | "lmstudio" | "custom";
  label: string;
  subtitle: string;
  base_url: string;
  model_name: string;
  isLocal?: boolean;
}

const PROVIDER_PRESETS: ProviderPreset[] = [
  {
    key: "deepseek",
    label: "DeepSeek",
    subtitle: "DeepSeek or ModelArts",
    base_url: "https://api.deepseek.com/v1",
    model_name: "deepseek-chat",
  },
  {
    key: "glm",
    label: "GLM",
    subtitle: "Zhipu BigModel API",
    base_url: "https://open.bigmodel.cn/api/paas/v4",
    model_name: "glm-4-flash",
  },
  {
    key: "openai",
    label: "OpenAI",
    subtitle: "GPT-4o & compatible",
    base_url: "https://api.openai.com/v1",
    model_name: "gpt-4o-mini",
  },
  {
    key: "ollama",
    label: "Ollama",
    subtitle: "100% offline local",
    base_url: "http://localhost:11434/v1",
    model_name: "llama3.2",
    isLocal: true,
  },
  {
    key: "lmstudio",
    label: "LM Studio",
    subtitle: "Local desktop server",
    base_url: "http://localhost:1234/v1",
    model_name: "local-model",
    isLocal: true,
  },
  {
    key: "custom",
    label: "Custom",
    subtitle: "Any OpenAI-compatible",
    base_url: "http://localhost:8000/v1",
    model_name: "default",
  },
];

function formatShortcutFromEvent(e: KeyboardEvent): string | null {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");

  const k = e.key;
  if (["Control", "Alt", "Shift", "Meta"].includes(k)) return null;
  if (mods.length === 0) return null;

  let keyName = k;
  if (k === " ") keyName = "Space";
  else if (k.length === 1) keyName = k.toUpperCase();
  return [...mods, keyName].join("+");
}

function presetLabel(key: string): string {
  return PROVIDER_PRESETS.find((p) => p.key === key)?.label ?? key;
}

interface ProviderDraft {
  id: number | null;
  name: string;
  preset: string;
  base_url: string;
  model_name: string;
  timeout_secs: number;
  max_concurrency: number;
  enabled: boolean;
  has_api_key: boolean;
  api_key: string;
}

function emptyDraft(makeActive: boolean): ProviderDraft {
  const def = PROVIDER_PRESETS[0];
  return {
    id: null,
    name: def.label,
    preset: def.key,
    base_url: def.base_url,
    model_name: def.model_name,
    timeout_secs: 30,
    max_concurrency: 3,
    enabled: makeActive,
    has_api_key: false,
    api_key: "",
  };
}

export function SettingsView({
  folders,
  categories,
  theme,
  onToggleTheme,
  onBack,
  onAddFolder,
  onRemoveFolder,
  onRescanFolder,
  onCategoriesChanged,
  onFoldersChanged,
}: SettingsViewProps) {
  const [section, setSection] = useState<SettingsSection>("ai");
  const [overview, setOverview] = useState<ProvidersOverviewDto>({
    ai_enabled: false,
    providers: [],
  });
  const [draft, setDraft] = useState<ProviderDraft | null>(null);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [testingId, setTestingId] = useState<number | "modal" | null>(null);
  const [rowFeedback, setRowFeedback] = useState<Record<number, { ok: boolean; text: string }>>({});
  const [modalFeedback, setModalFeedback] = useState<{ ok: boolean; text: string } | null>(null);
  const [pageBanner, setPageBanner] = useState<{ ok: boolean; text: string } | null>(null);

  const [expandedFolderId, setExpandedFolderId] = useState<number | null>(null);
  const [newPattern, setNewPattern] = useState("");
  const [newCategory, setNewCategory] = useState("");
  const [localModels, setLocalModels] = useState<string[]>([]);
  const [detectingModels, setDetectingModels] = useState(false);
  const [ocrSettings, setOcrSettings] = useState<OcrSettingsDto>({
    enabled: false,
    available: false,
  });
  const [globalShortcut, setGlobalShortcut] = useState<string | null>(null);
  const [recordingShortcut, setRecordingShortcut] = useState(false);
  const [shortcutFeedback, setShortcutFeedback] = useState<{ ok: boolean; text: string } | null>(
    null,
  );
  const [confirmDelete, setConfirmDelete] = useState<
    | { kind: "folder"; folder: FolderRecord }
    | { kind: "provider"; provider: ProviderConfigRecord }
    | { kind: "category"; category: CategoryRecord }
    | null
  >(null);
  const [confirmBusy, setConfirmBusy] = useState(false);

  useEffect(() => {
    void sortwiseApi
      .getOcrSettings()
      .then(setOcrSettings)
      .catch(() => {});
    void sortwiseApi
      .getGlobalShortcut()
      .then(setGlobalShortcut)
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!recordingShortcut) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecordingShortcut(false);
        return;
      }
      const combo = formatShortcutFromEvent(e);
      if (!combo) return;
      setRecordingShortcut(false);
      setShortcutFeedback(null);
      void sortwiseApi
        .setGlobalShortcut(combo)
        .then((saved) => {
          setGlobalShortcut(saved);
          setShortcutFeedback({
            ok: true,
            text: `Global Quick Search enabled (${saved}). Press it from any app.`,
          });
        })
        .catch((err) => {
          setShortcutFeedback({
            ok: false,
            text: String(err).replace(/^Invalid path:\s*/i, ""),
          });
        });
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [recordingShortcut]);

  const handleDisableShortcut = async () => {
    setShortcutFeedback(null);
    await sortwiseApi.setGlobalShortcut(null);
    setGlobalShortcut(null);
    setShortcutFeedback({ ok: true, text: "Global Quick Search hotkey disabled." });
  };

  const handleToggleOcr = async (next: boolean) => {
    const updated = await sortwiseApi.setOcrEnabled(next);
    setOcrSettings(updated);
    setPageBanner({
      ok: true,
      text: next
        ? "Offline OCR enabled. Rescan a folder to read text from scanned PDFs and screenshots."
        : "Offline OCR disabled.",
    });
  };

  const handleDetectLocalModels = async () => {
    if (!draft) return;
    setDetectingModels(true);
    setModalFeedback(null);
    try {
      const models = await sortwiseApi.discoverLocalModels(draft.base_url);
      setLocalModels(models);
      if (models.length > 0) {
        if (!models.includes(draft.model_name)) {
          setDraft({ ...draft, model_name: models[0] });
        }
        setModalFeedback({
          ok: true,
          text: `Found ${models.length} local model${models.length === 1 ? "" : "s"}.`,
        });
      } else {
        setModalFeedback({
          ok: false,
          text: "Connected, but no models are installed yet. Pull a model in Ollama or load one in LM Studio.",
        });
      }
    } catch {
      setLocalModels([]);
      setModalFeedback({
        ok: false,
        text: "Couldn't reach local server. Make sure Ollama or LM Studio is running.",
      });
    } finally {
      setDetectingModels(false);
    }
  };

  const loadProviders = useCallback(async () => {
    try {
      const res = await sortwiseApi.listProvidersOverview();
      setOverview(res);
    } catch {
      // ignore in web-only preview
    }
  }, []);

  useEffect(() => {
    void loadProviders();
  }, [loadProviders]);

  // Esc closes modal first, or exits Settings back to app (Linear-style)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (draft) {
        setDraft(null);
      } else {
        onBack();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [draft, onBack]);

  const handleToggleAi = async (next: boolean) => {
    setPageBanner(null);
    const updated = await sortwiseApi.setAiEnabled(next);
    setOverview(updated);
  };

  const handleAnalyzePending = async () => {
    setPageBanner(null);
    try {
      const queued = await sortwiseApi.triggerAiEnrichment();
      setPageBanner({
        ok: true,
        text:
          queued > 0
            ? `Queued ${queued} pending file${queued === 1 ? "" : "s"} for background analysis.`
            : "Every indexed file is already analyzed.",
      });
    } catch (err: unknown) {
      setPageBanner({ ok: false, text: String(err) });
    }
  };

  const openAddModal = () => {
    setModalFeedback(null);
    setShowAdvanced(false);
    setDraft(emptyDraft(overview.providers.length === 0));
  };

  const openEditModal = (p: ProviderConfigRecord) => {
    setModalFeedback(null);
    setShowAdvanced(false);
    setDraft({
      id: p.id,
      name: p.name,
      preset: p.preset,
      base_url: p.base_url,
      model_name: p.model_name,
      timeout_secs: p.timeout_secs,
      max_concurrency: p.max_concurrency,
      enabled: p.enabled,
      has_api_key: p.has_api_key,
      api_key: "",
    });
  };

  const selectPresetInDraft = (preset: ProviderPreset) => {
    if (!draft) return;
    const prevLabel = presetLabel(draft.preset);
    const shouldUpdateName = !draft.name.trim() || draft.name === prevLabel;
    setDraft({
      ...draft,
      preset: preset.key,
      name: shouldUpdateName ? preset.label : draft.name,
      base_url: preset.base_url,
      model_name: preset.model_name,
    });
  };

  const handleSaveDraft = async (e: FormEvent) => {
    e.preventDefault();
    if (!draft) return;
    setModalFeedback(null);
    try {
      const updated = await sortwiseApi.upsertProvider({
        id: draft.id,
        name: draft.name.trim() || presetLabel(draft.preset),
        preset: draft.preset,
        base_url: draft.base_url.trim(),
        model_name: draft.model_name.trim(),
        timeout_secs: draft.timeout_secs,
        max_concurrency: draft.max_concurrency,
        enabled: draft.enabled,
        api_key: draft.api_key.trim() ? draft.api_key.trim() : null,
      });
      setOverview(updated);
      setDraft(null);
      setPageBanner({
        ok: true,
        text: "Provider saved securely on your device.",
      });
    } catch (err: unknown) {
      setModalFeedback({ ok: false, text: String(err) });
    }
  };

  const handleTestDraft = async () => {
    if (!draft) return;
    setTestingId("modal");
    setModalFeedback(null);
    try {
      const reply = await sortwiseApi.testAiConnection({
        id: draft.id,
        name: draft.name,
        preset: draft.preset,
        base_url: draft.base_url.trim(),
        model_name: draft.model_name.trim(),
        timeout_secs: draft.timeout_secs,
        max_concurrency: draft.max_concurrency,
        enabled: draft.enabled,
        api_key: draft.api_key.trim() ? draft.api_key.trim() : null,
      });
      setModalFeedback({ ok: true, text: `Connected · ${reply || "OK"}` });
    } catch (err: unknown) {
      setModalFeedback({ ok: false, text: String(err) });
    } finally {
      setTestingId(null);
    }
  };

  const handleTestSavedProvider = async (p: ProviderConfigRecord) => {
    setTestingId(p.id);
    setRowFeedback((prev) => {
      const next = { ...prev };
      delete next[p.id];
      return next;
    });
    try {
      const reply = await sortwiseApi.testAiConnection({
        id: p.id,
        name: p.name,
        preset: p.preset,
        base_url: p.base_url,
        model_name: p.model_name,
        timeout_secs: p.timeout_secs,
        max_concurrency: p.max_concurrency,
        enabled: p.enabled,
        api_key: null,
      });
      setRowFeedback((prev) => ({
        ...prev,
        [p.id]: { ok: true, text: `Connected · ${reply || "OK"}` },
      }));
    } catch (err: unknown) {
      setRowFeedback((prev) => ({
        ...prev,
        [p.id]: { ok: false, text: String(err) },
      }));
    } finally {
      setTestingId(null);
    }
  };

  const handleSetActive = async (providerId: number) => {
    const updated = await sortwiseApi.setActiveProvider(providerId);
    setOverview(updated);
  };

  const executeConfirmDelete = async () => {
    if (!confirmDelete || confirmBusy) return;
    setConfirmBusy(true);
    try {
      if (confirmDelete.kind === "folder") {
        await Promise.resolve(onRemoveFolder(confirmDelete.folder.id));
      } else if (confirmDelete.kind === "provider") {
        const updated = await sortwiseApi.deleteProvider(confirmDelete.provider.id);
        setOverview(updated);
      } else if (confirmDelete.kind === "category") {
        await sortwiseApi.deleteCategory(confirmDelete.category.id);
        onCategoriesChanged();
      }
      setConfirmDelete(null);
    } finally {
      setConfirmBusy(false);
    }
  };

  const handleClearSavedKey = async (providerId: number) => {
    const updated = await sortwiseApi.deleteProviderKey(providerId);
    setOverview(updated);
    if (draft && draft.id === providerId) {
      setDraft({ ...draft, has_api_key: false });
    }
  };

  const handleAddExclusion = async (folder: FolderRecord, e: FormEvent) => {
    e.preventDefault();
    const pat = newPattern.trim();
    if (!pat || folder.exclude_patterns.includes(pat)) return;
    await sortwiseApi.updateFolderExclusions(folder.id, [...folder.exclude_patterns, pat]);
    setNewPattern("");
    onFoldersChanged();
  };

  const handleRemoveExclusion = async (folder: FolderRecord, pattern: string) => {
    const next = folder.exclude_patterns.filter((p) => p !== pattern);
    await sortwiseApi.updateFolderExclusions(folder.id, next);
    onFoldersChanged();
  };

  const handleAddCategory = async (e: FormEvent) => {
    e.preventDefault();
    if (!newCategory.trim()) return;
    await sortwiseApi.addCategory(newCategory.trim());
    setNewCategory("");
    onCategoriesChanged();
  };

  const customCategories = categories.filter((c) => !c.is_default);
  const defaultCategories = categories.filter((c) => c.is_default);
  const activeProvider = overview.providers.find((p) => p.enabled) ?? null;

  return (
    <div className="h-screen w-screen flex bg-[#09090B] text-[#EDEDEF] overflow-hidden">
      {/* Dedicated Linear-Style Settings Sidebar (Single Rail — No Double Sidebar) */}
      <aside className="w-60 shrink-0 border-r border-white/[0.07] bg-[#0D0D10] flex flex-col justify-between p-3.5">
        <div className="space-y-6">
          <button
            type="button"
            onClick={onBack}
            className="w-full flex items-center justify-between px-2.5 py-2 rounded-lg text-[13px] font-medium text-[#A1A1AA] hover:text-[#EDEDEF] hover:bg-white/[0.045] transition-colors group"
          >
            <span className="flex items-center gap-2">
              <ArrowLeft className="w-3.5 h-3.5 text-[#71717A] group-hover:text-[#EDEDEF] group-hover:-translate-x-0.5 transition-all" />
              Back to Sortwise
            </span>
            <Kbd>Esc</Kbd>
          </button>

          <div className="space-y-5">
            <div className="space-y-1">
              <div className="px-2.5 pb-1 text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                Intelligence
              </div>
              <button
                type="button"
                onClick={() => {
                  setSection("ai");
                  setPageBanner(null);
                }}
                className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                  section === "ai"
                    ? "bg-sky-500/12 text-sky-300 font-medium"
                    : "text-[#8A8A93] hover:text-[#D4D4D8] hover:bg-white/[0.035]"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <KeyRound className="w-3.5 h-3.5 opacity-80" />
                  AI Providers
                </span>
                {overview.providers.length > 0 && (
                  <span className="text-[11px] text-[#6A6A74] tabular-nums">
                    {overview.providers.length}
                  </span>
                )}
              </button>
            </div>

            <div className="space-y-1">
              <div className="px-2.5 pb-1 text-[10px] font-medium uppercase tracking-[0.08em] text-[#5A5A63]">
                Workspace
              </div>
              <button
                type="button"
                onClick={() => {
                  setSection("folders");
                  setPageBanner(null);
                }}
                className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                  section === "folders"
                    ? "bg-sky-500/12 text-sky-300 font-medium"
                    : "text-[#8A8A93] hover:text-[#D4D4D8] hover:bg-white/[0.035]"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Folder className="w-3.5 h-3.5 opacity-80" />
                  Indexed Folders
                </span>
                <span className="text-[11px] text-[#6A6A74] tabular-nums">{folders.length}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setSection("categories");
                  setPageBanner(null);
                }}
                className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                  section === "categories"
                    ? "bg-sky-500/12 text-sky-300 font-medium"
                    : "text-[#8A8A93] hover:text-[#D4D4D8] hover:bg-white/[0.035]"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Tag className="w-3.5 h-3.5 opacity-80" />
                  Categories
                </span>
                <span className="text-[11px] text-[#6A6A74] tabular-nums">
                  {categories.length}
                </span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setSection("shortcuts");
                  setPageBanner(null);
                }}
                className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                  section === "shortcuts"
                    ? "bg-sky-500/12 text-sky-300 font-medium"
                    : "text-[#8A8A93] hover:text-[#D4D4D8] hover:bg-white/[0.035]"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Keyboard className="w-3.5 h-3.5 opacity-80" />
                  Shortcuts
                </span>
                {globalShortcut && (
                  <span className="text-[10px] text-sky-300 font-mono">On</span>
                )}
              </button>
            </div>
          </div>
        </div>

        <div className="px-2 py-2 border-t border-white/[0.06] flex items-center justify-between gap-2">
          <span className="px-1 text-[11px] text-[#5A5A63]">Sortwise v0.1</span>
          <button
            type="button"
            onClick={onToggleTheme}
            title={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
            className="inline-flex items-center gap-1.5 px-2 py-1 rounded-md text-[11px] text-[#8A8A93] hover:text-[#EDEDEF] hover:bg-white/[0.05] transition-colors"
          >
            {theme === "dark" ? (
              <>
                <Sun className="w-3.5 h-3.5" />
                Light
              </>
            ) : (
              <>
                <Moon className="w-3.5 h-3.5" />
                Dark
              </>
            )}
          </button>
        </div>
      </aside>

      {/* Main Content Canvas */}
      <main className="flex-1 overflow-y-auto px-12 py-10">
        <div className="max-w-[660px] mx-auto space-y-9">
          {/* ================= AI PROVIDERS ================= */}
          {section === "ai" && (
            <>
              <header className="flex items-end justify-between gap-4 pb-1">
                <div className="space-y-1">
                  <div className="flex items-center gap-2">
                    <h1 className="text-[20px] font-semibold tracking-[-0.02em] text-[#FFFFFF]">
                      AI Providers
                    </h1>
                    <InfoHint
                      align="left"
                      text="Connect as many AI models as you want. Only one is active at a time, and your API keys stay stored securely on your device."
                    />
                  </div>
                  <p className="text-[13px] text-[#7A7A84]">
                    Choose which model powers search, summaries, and folder organization.
                  </p>
                </div>

                <button
                  type="button"
                  onClick={openAddModal}
                  className="btn-primary inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-[12px] shrink-0"
                >
                  <Plus className="w-3.5 h-3.5 stroke-[2.2]" />
                  Add provider
                </button>
              </header>

              {pageBanner && (
                <div
                  className={`px-3.5 py-2.5 rounded-xl border text-xs flex items-center justify-between gap-3 ${
                    pageBanner.ok
                      ? "bg-emerald-500/[0.07] border-emerald-500/20 text-emerald-200"
                      : "bg-red-500/[0.07] border-red-500/25 text-red-200"
                  }`}
                >
                  <span className="flex items-center gap-2">
                    {pageBanner.ok ? (
                      <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                    ) : (
                      <AlertCircle className="w-3.5 h-3.5 text-red-400 shrink-0" />
                    )}
                    {pageBanner.text}
                  </span>
                  <button
                    type="button"
                    onClick={() => setPageBanner(null)}
                    className="text-white/40 hover:text-white/90"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              )}

              {/* Runtime Controls */}
              <section className="space-y-2.5">
                <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[#5A5A63] px-0.5">
                  Runtime
                </h2>
                <div className="obsidian-surface rounded-xl divide-y divide-white/[0.06]">
                  <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                    <div className="space-y-0.5">
                      <div className="text-[13px] font-medium text-[#EDEDEF]">AI features</div>
                      <div className="text-[12px] text-[#7A7A84]">
                        {overview.ai_enabled
                          ? activeProvider
                            ? `Active · ${activeProvider.name} (${activeProvider.model_name})`
                            : "Enabled · add a provider below to start"
                          : "Paused · Search still works offline on your device"}
                      </div>
                    </div>
                    <ToggleSwitch
                      checked={overview.ai_enabled}
                      onChange={handleToggleAi}
                      label="Toggle AI features"
                    />
                  </div>

                  <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                    <div className="flex items-center gap-2">
                      <span className="text-[13px] font-medium text-[#EDEDEF]">
                        Analyze pending files
                      </span>
                      <InfoHint text="Reads extracted text from indexed files that don't have an AI summary, category, or tags yet. Files whose content hasn't changed are skipped automatically." />
                    </div>
                    <button
                      type="button"
                      onClick={handleAnalyzePending}
                      disabled={!overview.ai_enabled || !activeProvider}
                      className="btn-secondary inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[12px] font-medium disabled:opacity-35 disabled:cursor-not-allowed"
                    >
                      <Sparkles className="w-3.5 h-3.5 text-sky-400" />
                      Run analysis
                    </button>
                  </div>
                </div>
              </section>

              {/* Providers List */}
              <section className="space-y-2.5">
                <div className="flex items-center justify-between px-0.5">
                  <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[#5A5A63]">
                    Connections
                  </h2>
                  <span className="text-[11px] text-[#5A5A63]">One active at a time</span>
                </div>

                {overview.providers.length === 0 ? (
                  <div className="obsidian-surface rounded-xl py-12 px-6 text-center space-y-3">
                    <p className="text-[13px] text-[#8A8A93]">No providers connected yet.</p>
                    <button
                      type="button"
                      onClick={openAddModal}
                      className="btn-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-[12px] font-medium"
                    >
                      <Plus className="w-3.5 h-3.5" /> Add your first provider
                    </button>
                  </div>
                ) : (
                  <div className="obsidian-surface rounded-xl divide-y divide-white/[0.06]">
                    {overview.providers.map((p) => {
                      const fb = rowFeedback[p.id];
                      return (
                        <div
                          key={p.id}
                          className="px-4 py-3.5 hover:bg-white/[0.015] transition-colors space-y-2.5 group"
                        >
                          <div className="flex items-center justify-between gap-4">
                            <div className="flex items-center gap-3.5 min-w-0">
                              <button
                                type="button"
                                onClick={() => !p.enabled && handleSetActive(p.id)}
                                className={`w-4 h-4 rounded-full border flex items-center justify-center shrink-0 transition-all ${
                                  p.enabled
                                    ? "border-sky-400/90 bg-sky-500/15"
                                    : "border-white/20 hover:border-sky-400/50"
                                }`}
                                title={p.enabled ? "Active provider" : "Set as active"}
                                aria-label={`Set ${p.name} as active`}
                              >
                                {p.enabled && (
                                  <span className="w-1.5 h-1.5 rounded-full bg-sky-400" />
                                )}
                              </button>

                              <div className="min-w-0 space-y-0.5">
                                <div className="flex items-center gap-2">
                                  <span className="text-[13px] font-medium text-[#EDEDEF] truncate">
                                    {p.name}
                                  </span>
                                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/[0.05] text-[#8A8A93]">
                                    {presetLabel(p.preset)}
                                  </span>
                                  {p.enabled && (
                                    <span className="inline-flex items-center gap-1 text-[10px] text-sky-400 font-medium">
                                      Active
                                    </span>
                                  )}
                                </div>
                                <div className="flex items-center gap-2 text-[11px] text-[#6A6A74] font-mono truncate">
                                  <span className="truncate">{p.model_name}</span>
                                  <span className="text-white/15">·</span>
                                  {p.has_api_key ? (
                                    <span className="inline-flex items-center gap-1 text-[#8A8A93] font-sans">
                                      <Lock className="w-2.5 h-2.5 text-emerald-400/80" /> Key saved
                                    </span>
                                  ) : (
                                    <span className="text-[#5A5A63] font-sans">No key</span>
                                  )}
                                </div>
                              </div>
                            </div>

                            <div className="flex items-center gap-1 shrink-0">
                              {!p.enabled && (
                                <button
                                  type="button"
                                  onClick={() => handleSetActive(p.id)}
                                  className="btn-secondary px-2.5 py-1 rounded-md text-[11px] font-medium"
                                >
                                  Use
                                </button>
                              )}
                              <button
                                type="button"
                                onClick={() => handleTestSavedProvider(p)}
                                disabled={testingId === p.id}
                                className="px-2.5 py-1 rounded-md text-[11px] text-[#8A8A93] hover:text-[#EDEDEF] hover:bg-white/[0.06] disabled:opacity-40 transition-colors"
                              >
                                {testingId === p.id ? "Testing..." : "Test"}
                              </button>
                              <button
                                type="button"
                                onClick={() => openEditModal(p)}
                                className="p-1.5 rounded-md text-[#6A6A74] hover:text-[#EDEDEF] hover:bg-white/[0.06] transition-colors"
                                title="Edit"
                              >
                                <Pencil className="w-3.5 h-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={() => setConfirmDelete({ kind: "provider", provider: p })}
                                className="p-1.5 rounded-md text-[#5A5A63] hover:text-red-400 hover:bg-red-500/10 transition-colors"
                                title="Delete"
                              >
                                <Trash2 className="w-3.5 h-3.5" />
                              </button>
                            </div>
                          </div>

                          {fb && (
                            <div
                              className={`ml-7 text-[11px] px-2.5 py-1.5 rounded-lg border ${
                                fb.ok
                                  ? "bg-emerald-500/[0.06] border-emerald-500/20 text-emerald-300"
                                  : "bg-red-500/[0.06] border-red-500/20 text-red-300"
                              }`}
                            >
                              {fb.text}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </section>
            </>
          )}

          {/* ================= INDEXED FOLDERS ================= */}
          {section === "folders" && (
            <>
              <header className="flex items-end justify-between gap-4 pb-1">
                <div className="space-y-1">
                  <div className="flex items-center gap-2">
                    <h1 className="text-[20px] font-semibold tracking-[-0.02em] text-[#FFFFFF]">
                      Indexed Folders
                    </h1>
                    <InfoHint
                      align="left"
                      text="Sortwise only reads folders listed here. Removing a folder removes it from the index and never deletes files on disk."
                    />
                  </div>
                  <p className="text-[13px] text-[#7A7A84]">
                    Directories watched in real time for search and organization.
                  </p>
                </div>

                <button
                  type="button"
                  onClick={onAddFolder}
                  className="btn-primary inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-[12px] shrink-0"
                >
                  <FolderPlus className="w-3.5 h-3.5 stroke-[2.2]" />
                  Add folder
                </button>
              </header>

              {/* Offline OCR Option */}
              <div className="obsidian-surface rounded-xl px-4 py-3.5 flex items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0">
                  <div className="w-8 h-8 rounded-lg bg-sky-500/10 border border-sky-500/20 flex items-center justify-center shrink-0 mt-0.5">
                    <ScanText className="w-4 h-4 text-sky-400" />
                  </div>
                  <div className="space-y-0.5">
                    <div className="flex items-center gap-2">
                      <span className="text-[13px] font-medium text-[#EDEDEF]">
                        Read text from scanned PDFs &amp; screenshots
                      </span>
                      <InfoHint
                        align="left"
                        text="Runs 100% offline using your computer's built-in text recognition. No images or PDFs are ever uploaded."
                      />
                    </div>
                    <p className="text-[12px] text-[#7A7A84]">
                      {ocrSettings.available
                        ? "Offline text recognition is ready on this device."
                        : "Offline text recognition is not available on this OS yet."}
                    </p>
                  </div>
                </div>
                <ToggleSwitch
                  checked={ocrSettings.enabled}
                  disabled={!ocrSettings.available}
                  onChange={handleToggleOcr}
                  label="Toggle offline OCR"
                />
              </div>

              {folders.length === 0 ? (
                <div className="obsidian-surface rounded-xl py-14 px-6 text-center space-y-3">
                  <p className="text-[13px] text-[#8A8A93]">
                    No folders selected. Sortwise never scans your drive without permission.
                  </p>
                  <button
                    type="button"
                    onClick={onAddFolder}
                    className="btn-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-[12px] font-medium"
                  >
                    <FolderPlus className="w-3.5 h-3.5" /> Choose a folder
                  </button>
                </div>
              ) : (
                <div className="obsidian-surface rounded-xl divide-y divide-white/[0.06]">
                  {folders.map((folder) => {
                    const folderName =
                      folder.path.split(/[\\/]/).filter(Boolean).pop() || folder.path;
                    const isExpanded = expandedFolderId === folder.id;
                    return (
                      <div key={folder.id} className="px-4 py-3.5 space-y-3">
                        <div className="flex items-center justify-between gap-4">
                          <div className="flex items-center gap-3 min-w-0">
                            <div className="w-8 h-8 rounded-lg bg-sky-500/10 border border-sky-500/20 flex items-center justify-center shrink-0">
                              <Folder className="w-4 h-4 text-sky-400" />
                            </div>
                            <div className="min-w-0 space-y-0.5">
                              <div className="flex items-center gap-2">
                                <span className="text-[13px] font-medium text-[#EDEDEF] truncate">
                                  {folderName}
                                </span>
                                <span className="text-[11px] text-[#6A6A74] tabular-nums shrink-0">
                                  {folder.file_count} files
                                </span>
                              </div>
                              <div
                                className="text-[11px] font-mono text-[#5A5A63] truncate"
                                title={folder.path}
                              >
                                {folder.path}
                              </div>
                            </div>
                          </div>

                          <div className="flex items-center gap-1 shrink-0">
                            <button
                              type="button"
                              onClick={() =>
                                setExpandedFolderId(isExpanded ? null : folder.id)
                              }
                              className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-[11px] transition-colors ${
                                isExpanded
                                  ? "bg-white/[0.09] text-[#FFFFFF]"
                                  : "text-[#8A8A93] hover:text-[#EDEDEF] hover:bg-white/[0.05]"
                              }`}
                            >
                              <SlidersHorizontal className="w-3 h-3" />
                              Exclusions
                              <span className="text-[#6A6A74] tabular-nums">
                                {folder.exclude_patterns.length}
                              </span>
                            </button>
                            <button
                              type="button"
                              onClick={() => onRescanFolder(folder.id)}
                              className="p-1.5 rounded-md text-[#6A6A74] hover:text-[#EDEDEF] hover:bg-white/[0.06] transition-colors"
                              title="Rescan folder"
                            >
                              <RefreshCw className="w-3.5 h-3.5" />
                            </button>
                            <button
                              type="button"
                              onClick={() => setConfirmDelete({ kind: "folder", folder })}
                              className="p-1.5 rounded-md text-[#5A5A63] hover:text-red-400 hover:bg-red-500/10 transition-colors"
                              title="Remove from index (files stay on disk)"
                            >
                              <Trash2 className="w-3.5 h-3.5" />
                            </button>
                          </div>
                        </div>

                        {isExpanded && (
                          <div className="ml-11 pt-2.5 border-t border-white/[0.06] space-y-2.5">
                            <div className="flex items-center gap-1.5 text-[11px] text-[#7A7A84]">
                              <span>Ignored patterns</span>
                              <InfoHint text="Matching folders and file types are skipped automatically." />
                            </div>
                            <div className="flex flex-wrap gap-1.5">
                              {folder.exclude_patterns.map((pat) => (
                                <span
                                  key={pat}
                                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-white/[0.04] border border-white/[0.08] text-[11px] font-mono text-[#D4D4D8]"
                                >
                                  {pat}
                                  <button
                                    type="button"
                                    onClick={() => handleRemoveExclusion(folder, pat)}
                                    className="text-[#6A6A74] hover:text-red-300"
                                    aria-label={`Remove ${pat}`}
                                  >
                                    <X className="w-3 h-3" />
                                  </button>
                                </span>
                              ))}
                            </div>
                            <form
                              onSubmit={(e) => handleAddExclusion(folder, e)}
                              className="flex gap-1.5 max-w-xs"
                            >
                              <input
                                type="text"
                                value={newPattern}
                                onChange={(e) => setNewPattern(e.target.value)}
                                placeholder="Skip folder or type (e.g. temp, *.log)"
                                className="obsidian-input flex-1 px-2.5 py-1 rounded-md text-[11px] font-mono placeholder:text-[#5A5A63]"
                              />
                              <button
                                type="submit"
                                className="btn-secondary px-2.5 py-1 rounded-md text-[11px]"
                              >
                                Add
                              </button>
                            </form>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </>
          )}

          {/* ================= CATEGORIES ================= */}
          {section === "categories" && (
            <>
              <header className="space-y-1 pb-1">
                <div className="flex items-center gap-2">
                  <h1 className="text-[20px] font-semibold tracking-[-0.02em] text-[#FFFFFF]">
                    Categories
                  </h1>
                  <InfoHint
                    align="left"
                    text="AI maps each analyzed file to one of these categories. Files without enough text are always labeled Unknown."
                  />
                </div>
                <p className="text-[13px] text-[#7A7A84]">
                  Define custom categories to match how you think about your files.
                </p>
              </header>

              <form onSubmit={handleAddCategory} className="flex gap-2">
                <input
                  type="text"
                  value={newCategory}
                  onChange={(e) => setNewCategory(e.target.value)}
                  placeholder="Add a category (e.g. Novels, Legal, Receipts)..."
                  className="obsidian-input flex-1 px-3.5 py-2 rounded-lg text-[13px] placeholder:text-[#5A5A63]"
                />
                <button
                  type="submit"
                  disabled={!newCategory.trim()}
                  className="btn-primary inline-flex items-center gap-1.5 px-3.5 py-2 rounded-lg text-[12px] disabled:opacity-35"
                >
                  <Plus className="w-3.5 h-3.5 stroke-[2.2]" /> Add
                </button>
              </form>

              <section className="space-y-2.5">
                <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[#5A5A63] px-0.5">
                  Custom · {customCategories.length}
                </h2>
                {customCategories.length === 0 ? (
                  <div className="obsidian-surface rounded-xl px-4 py-7 text-center text-[12px] text-[#6A6A74]">
                    No custom categories yet.
                  </div>
                ) : (
                  <div className="obsidian-surface rounded-xl divide-y divide-white/[0.06]">
                    {customCategories.map((cat) => (
                      <div
                        key={cat.id}
                        className="px-4 py-2.5 flex items-center justify-between text-[13px] group hover:bg-white/[0.015] transition-colors"
                      >
                        <span className="text-[#EDEDEF] font-medium">{cat.name}</span>
                        <button
                          type="button"
                          onClick={() => setConfirmDelete({ kind: "category", category: cat })}
                          className="p-1 rounded-md text-[#5A5A63] hover:text-red-400 hover:bg-red-500/10 opacity-0 group-hover:opacity-100 focus:opacity-100 transition-all"
                          title="Delete category"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </section>

              <section className="space-y-2.5">
                <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[#5A5A63] px-0.5">
                  Built-in · {defaultCategories.length}
                </h2>
                <div className="obsidian-surface rounded-xl p-4 flex flex-wrap gap-1.5">
                  {defaultCategories.map((cat) => (
                    <span
                      key={cat.id}
                      className="px-2.5 py-1 rounded-md bg-white/[0.035] border border-white/[0.07] text-[12px] text-[#B4B4BC]"
                    >
                      {cat.name}
                    </span>
                  ))}
                </div>
              </section>
            </>
          )}

          {/* ================= SHORTCUTS (#2) ================= */}
          {section === "shortcuts" && (
            <>
              <header className="space-y-1 pb-1">
                <h1 className="text-[20px] font-semibold tracking-[-0.02em] text-[#FFFFFF]">
                  Shortcuts
                </h1>
                <p className="text-[13px] text-[#7A7A84]">
                  Summon Quick Search from anywhere on your computer with your own hotkey.
                </p>
              </header>

              <div className="obsidian-surface rounded-xl p-5 space-y-4">
                <div className="space-y-1">
                  <div className="text-[14px] font-medium text-[#EDEDEF]">
                    Global Quick Search hotkey
                  </div>
                  <p className="text-[12px] text-[#7A7A84] leading-relaxed">
                    Off by default. Set any shortcut with a modifier key (for example{" "}
                    <span className="font-mono text-[#D4D4D8]">Ctrl+Shift+Space</span> or{" "}
                    <span className="font-mono text-[#D4D4D8]">Alt+Space</span>) to search files
                    instantly from any window.
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-2.5 pt-1">
                  <button
                    type="button"
                    onClick={() => {
                      setShortcutFeedback(null);
                      setRecordingShortcut(true);
                    }}
                    className={`px-4 py-2 rounded-xl border text-[12.5px] font-medium transition-all ${
                      recordingShortcut
                        ? "bg-sky-500/15 border-sky-400 text-sky-300 ring-2 ring-sky-500/20"
                        : "obsidian-input hover:border-white/20 text-[#EDEDEF]"
                    }`}
                  >
                    {recordingShortcut
                      ? "Press your key combination... (Esc to cancel)"
                      : globalShortcut
                        ? `Current: ${globalShortcut} — click to change`
                        : "Off — click to record a shortcut"}
                  </button>

                  {globalShortcut && !recordingShortcut && (
                    <button
                      type="button"
                      onClick={handleDisableShortcut}
                      className="btn-secondary px-3 py-2 rounded-xl text-[12px]"
                    >
                      Disable
                    </button>
                  )}
                </div>

                {shortcutFeedback && (
                  <div
                    className={`text-[12px] ${
                      shortcutFeedback.ok ? "text-emerald-400" : "text-red-400"
                    }`}
                  >
                    {shortcutFeedback.text}
                  </div>
                )}
              </div>

              <div className="obsidian-surface rounded-xl divide-y divide-white/[0.06] text-[12px]">
                {[
                  ["Jump to Search", "Ctrl + K  or  /"],
                  ["Step through search results", "↑  /  ↓"],
                  ["Open Settings", "Ctrl + ,"],
                  ["Close inspector or modal", "Esc"],
                ].map(([label, keys]) => (
                  <div key={label} className="px-4 py-3 flex items-center justify-between">
                    <span className="text-[#A1A1AA]">{label}</span>
                    <Kbd>{keys}</Kbd>
                  </div>
                ))}
              </div>
            </>
          )}
        </div>
      </main>

      {/* ================= ADD / EDIT PROVIDER SHEET ================= */}
      {draft && (
        <div
          onClick={(e) => {
            if (e.target === e.currentTarget) setDraft(null);
          }}
          className="fixed inset-0 bg-black/75 backdrop-blur-sm flex items-center justify-center z-50 p-4 animate-backdrop-in"
        >
          <form
            onSubmit={handleSaveDraft}
            className="obsidian-modal w-full max-w-[460px] rounded-2xl overflow-hidden flex flex-col max-h-[90vh] animate-modal-in"
          >
            <div className="px-5 py-4 border-b border-white/[0.07] flex items-center justify-between">
              <h2 className="text-[14px] font-semibold tracking-[-0.01em] text-[#FFFFFF]">
                {draft.id ? "Edit provider" : "Add provider"}
              </h2>
              <button
                type="button"
                onClick={() => setDraft(null)}
                className="p-1 rounded-md text-[#6A6A74] hover:text-[#EDEDEF] hover:bg-white/[0.06] transition-colors"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-5 overflow-y-auto space-y-4 text-xs">
              <div className="space-y-1.5">
                <label className="text-[11px] font-medium text-[#8A8A93]">Provider</label>
                <div className="grid grid-cols-2 gap-2">
                  {PROVIDER_PRESETS.map((preset) => {
                    const selected = draft.preset === preset.key;
                    return (
                      <button
                        key={preset.key}
                        type="button"
                        onClick={() => selectPresetInDraft(preset)}
                        className={`px-3 py-2.5 rounded-xl border text-left transition-all ${
                          selected
                            ? "bg-sky-500/12 border-sky-500/60 text-[#FFFFFF]"
                            : "bg-white/[0.02] border-white/[0.07] text-[#8A8A93] hover:border-white/15 hover:text-[#D4D4D8]"
                        }`}
                      >
                        <div className="font-medium text-[12px]">{preset.label}</div>
                        <div className="text-[11px] text-[#6A6A74] mt-0.5">{preset.subtitle}</div>
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className="space-y-1.5">
                <label className="text-[11px] font-medium text-[#8A8A93]">Name</label>
                <input
                  type="text"
                  value={draft.name}
                  onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  placeholder="e.g. DeepSeek Flash, Local Ollama"
                  className="obsidian-input w-full px-3 py-2 rounded-lg text-[12px] placeholder:text-[#5A5A63]"
                />
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-1.5">
                  <label className="text-[11px] font-medium text-[#8A8A93]">Base URL</label>
                  <input
                    type="text"
                    required
                    value={draft.base_url}
                    onChange={(e) => setDraft({ ...draft, base_url: e.target.value })}
                    className="obsidian-input w-full px-3 py-2 rounded-lg font-mono text-[11px]"
                  />
                </div>
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <label className="text-[11px] font-medium text-[#8A8A93]">Model</label>
                    {(draft.preset === "ollama" ||
                      draft.preset === "lmstudio" ||
                      draft.base_url.includes("localhost") ||
                      draft.base_url.includes("127.0.0.1")) && (
                      <button
                        type="button"
                        onClick={handleDetectLocalModels}
                        disabled={detectingModels}
                        className="inline-flex items-center gap-1 text-[10.5px] text-sky-400 hover:text-sky-300 disabled:opacity-40"
                      >
                        <Radar className="w-3 h-3" />
                        {detectingModels ? "Detecting..." : "Detect local"}
                      </button>
                    )}
                  </div>
                  {localModels.length > 0 ? (
                    <Select
                      value={draft.model_name}
                      onChange={(val) => setDraft({ ...draft, model_name: val })}
                      searchable
                      searchPlaceholder="Filter local models..."
                      className="w-full"
                      options={localModels.map((m) => ({ value: m, label: m }))}
                    />
                  ) : (
                    <input
                      type="text"
                      required
                      value={draft.model_name}
                      onChange={(e) => setDraft({ ...draft, model_name: e.target.value })}
                      className="obsidian-input w-full px-3 py-2 rounded-lg font-mono text-[11px]"
                    />
                  )}
                </div>
              </div>

              <div className="space-y-1.5">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-1.5 text-[11px] font-medium text-[#8A8A93]">
                    API key
                    <InfoHint
                      align="left"
                      text="Saved securely on your device. Never uploaded or shared."
                    />
                  </span>
                  {draft.has_api_key && draft.id && (
                    <button
                      type="button"
                      onClick={() => handleClearSavedKey(draft.id as number)}
                      className="text-[11px] text-[#7A7A84] hover:text-red-300 underline"
                    >
                      Remove saved key
                    </button>
                  )}
                </div>
                <input
                  type="password"
                  value={draft.api_key}
                  onChange={(e) => setDraft({ ...draft, api_key: e.target.value })}
                  placeholder={
                    draft.has_api_key
                      ? "Saved securely (leave blank to keep)"
                      : "Paste API key (optional for local models)"
                  }
                  className="obsidian-input w-full px-3 py-2 rounded-lg font-mono text-[11px] placeholder:font-sans placeholder:text-[#5A5A63]"
                />
              </div>

              <div className="flex items-center justify-between pt-1">
                <span className="text-[12px] text-[#D4D4D8]">Set as active provider</span>
                <ToggleSwitch
                  checked={draft.enabled}
                  onChange={(next) => setDraft({ ...draft, enabled: next })}
                  label="Set as active provider"
                />
              </div>

              <div className="pt-2 border-t border-white/[0.06]">
                <button
                  type="button"
                  onClick={() => setShowAdvanced(!showAdvanced)}
                  className="inline-flex items-center gap-1 text-[11px] text-[#7A7A84] hover:text-[#D4D4D8] transition-colors"
                >
                  {showAdvanced ? (
                    <ChevronDown className="w-3.5 h-3.5" />
                  ) : (
                    <ChevronRight className="w-3.5 h-3.5" />
                  )}
                  Advanced limits
                </button>
                {showAdvanced && (
                  <div className="grid grid-cols-2 gap-3 mt-3">
                    <div className="space-y-1.5">
                      <label className="text-[11px] text-[#7A7A84]">Timeout</label>
                      <NumberStepper
                        value={draft.timeout_secs}
                        min={5}
                        max={180}
                        step={5}
                        suffix="s"
                        onChange={(v) => setDraft({ ...draft, timeout_secs: v })}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <label className="text-[11px] text-[#7A7A84]">Parallel requests</label>
                      <NumberStepper
                        value={draft.max_concurrency}
                        min={1}
                        max={16}
                        onChange={(v) => setDraft({ ...draft, max_concurrency: v })}
                      />
                    </div>
                  </div>
                )}
              </div>

              {modalFeedback && (
                <div
                  className={`p-2.5 rounded-lg border flex items-center gap-2 text-[11px] ${
                    modalFeedback.ok
                      ? "bg-emerald-500/[0.08] border-emerald-500/25 text-emerald-200"
                      : "bg-red-500/[0.08] border-red-500/25 text-red-200"
                  }`}
                >
                  {modalFeedback.ok ? (
                    <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                  ) : (
                    <AlertCircle className="w-3.5 h-3.5 text-red-400 shrink-0" />
                  )}
                  <span className="break-all">{modalFeedback.text}</span>
                </div>
              )}
            </div>

            <div className="px-5 py-3.5 border-t border-white/[0.07] bg-white/[0.015] flex items-center justify-between gap-2">
              <button
                type="button"
                onClick={handleTestDraft}
                disabled={testingId === "modal"}
                className="btn-secondary px-3 py-1.5 rounded-lg text-[12px] font-medium disabled:opacity-40"
              >
                {testingId === "modal" ? "Testing..." : "Test connection"}
              </button>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setDraft(null)}
                  className="px-3 py-1.5 rounded-lg text-[12px] text-[#8A8A93] hover:text-[#EDEDEF] transition-colors"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="btn-primary px-4 py-1.5 rounded-lg text-[12px]"
                >
                  Save
                </button>
              </div>
            </div>
          </form>
        </div>
      )}
      <ConfirmDialog
        open={confirmDelete !== null}
        title={
          confirmDelete?.kind === "folder"
            ? "Stop indexing this folder?"
            : confirmDelete?.kind === "provider"
              ? "Delete AI provider?"
              : "Delete category?"
        }
        description={
          confirmDelete?.kind === "folder"
            ? "Sortwise will stop watching this folder and remove it from search. Your files on disk will never be deleted."
            : confirmDelete?.kind === "provider"
              ? "This removes the saved provider configuration and its stored API key from your device."
              : "This custom category will be removed from your category list."
        }
        details={
          confirmDelete ? (
            confirmDelete.kind === "folder" ? (
              <>
                <div className="font-medium text-[#EDEDEF] truncate">
                  {confirmDelete.folder.path.split(/[\\/]/).filter(Boolean).pop() ||
                    confirmDelete.folder.path}
                </div>
                <div className="text-[11px] text-[#7A7A84] break-all">
                  {confirmDelete.folder.path}
                </div>
              </>
            ) : confirmDelete.kind === "provider" ? (
              <div className="font-medium text-[#EDEDEF] truncate">
                {confirmDelete.provider.name || confirmDelete.provider.model_name}
              </div>
            ) : (
              <div className="font-medium text-[#EDEDEF] truncate">
                {confirmDelete.category.name}
              </div>
            )
          ) : null
        }
        confirmLabel={
          confirmDelete?.kind === "folder"
            ? "Stop indexing"
            : confirmDelete?.kind === "provider"
              ? "Delete provider"
              : "Delete category"
        }
        busyLabel="Removing..."
        tone="danger"
        busy={confirmBusy}
        onConfirm={executeConfirmDelete}
        onCancel={() => setConfirmDelete(null)}
      />
    </div>
  );
}
