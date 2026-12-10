import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FileText, Search, CornerDownLeft, ArrowRight } from "lucide-react";
import { sortwiseApi } from "../api/sortwise";
import { Kbd } from "../components/UiPrimitives";
import type { SearchResultItem } from "../types/sortwise";

export function QuickSearchWindow() {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResultItem[]>([]);
  const [activeIdx, setActiveIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const hideWindow = async () => {
    try {
      await getCurrentWindow().hide();
    } catch {
      // Ignore outside Tauri
    }
  };

  useEffect(() => {
    inputRef.current?.focus();
    const onFocus = () => {
      inputRef.current?.focus();
      inputRef.current?.select();
    };
    const onBlur = () => {
      void hideWindow();
    };
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const t = window.setTimeout(async () => {
      try {
        const res = await sortwiseApi.searchFiles(query, {
          mode: "local",
          limit: 12,
        });
        if (!cancelled) {
          setResults(res.results);
          setActiveIdx(0);
        }
      } catch {
        if (!cancelled) setResults([]);
      }
    }, 30);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [query]);

  const handleOpenSelected = async (fileId: number) => {
    await sortwiseApi.openFileInOs(fileId);
    await hideWindow();
  };

  const handleInspectSelected = async (fileId: number) => {
    await sortwiseApi.focusMainFile(fileId);
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      void hideWindow();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      setActiveIdx((i) => (results.length === 0 ? 0 : (i + 1) % results.length));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActiveIdx((i) =>
        results.length === 0 ? 0 : (i - 1 + results.length) % results.length,
      );
    } else if (e.key === "Enter" && results[activeIdx]) {
      e.preventDefault();
      void handleOpenSelected(results[activeIdx].file.id);
    } else if (e.key === "Tab" && results[activeIdx]) {
      e.preventDefault();
      void handleInspectSelected(results[activeIdx].file.id);
    }
  };

  return (
    <div
      onKeyDown={handleKeyDown}
      className="h-screen w-screen bg-[#0D0D10] text-[#EDEDEF] border border-white/[0.12] rounded-2xl overflow-hidden flex flex-col shadow-2xl"
    >
      <div className="px-4 py-3.5 border-b border-white/[0.07] flex items-center gap-3">
        <Search className="w-4 h-4 text-sky-400 shrink-0" />
        <input
          ref={inputRef}
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search Sortwise files instantly..."
          className="flex-1 bg-transparent text-[14px] text-[#FFFFFF] placeholder:text-[#5A5A63] focus:outline-none"
        />
        <Kbd>Esc</Kbd>
      </div>

      <div className="flex-1 overflow-y-auto divide-y divide-white/[0.04]">
        {results.length === 0 ? (
          <div className="py-16 text-center text-[12px] text-[#6A6A74]">
            {query.trim() ? "No matching files." : "Start typing to find any indexed file."}
          </div>
        ) : (
          results.map((item, idx) => {
            const active = idx === activeIdx;
            return (
              <button
                key={item.file.id}
                type="button"
                onMouseEnter={() => setActiveIdx(idx)}
                onClick={() => void handleOpenSelected(item.file.id)}
                className={`w-full px-4 py-2.5 flex items-center justify-between gap-3 text-left transition-colors ${
                  active ? "bg-sky-500/14" : "hover:bg-white/[0.03]"
                }`}
              >
                <div className="flex items-center gap-2.5 min-w-0">
                  <FileText
                    className={`w-4 h-4 shrink-0 ${
                      active ? "text-sky-400" : "text-[#6A6A74]"
                    }`}
                  />
                  <div className="min-w-0">
                    <div className="text-[13px] font-medium text-[#EDEDEF] truncate">
                      {item.file.filename}
                    </div>
                    <div className="text-[11px] text-[#6A6A74] truncate">{item.file.path}</div>
                  </div>
                </div>
                <span className="text-[10px] uppercase text-[#7A7A84] shrink-0">
                  {item.file.extension}
                </span>
              </button>
            );
          })
        )}
      </div>

      <div className="px-4 py-2 border-t border-white/[0.07] bg-[#09090B] flex items-center justify-between text-[11px] text-[#6A6A74]">
        <span className="inline-flex items-center gap-1.5">
          <CornerDownLeft className="w-3 h-3" /> Enter to open
        </span>
        <span className="inline-flex items-center gap-1.5">
          <ArrowRight className="w-3 h-3" /> Tab to inspect in Sortwise
        </span>
      </div>
    </div>
  );
}
