import { ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, Info, Loader2, Minus, Plus, Search, X } from "lucide-react";

const VIEWPORT_PADDING = 12;

interface InfoHintProps {
  text: string;
  align?: "left" | "center" | "right";
}

export function InfoHint({ text, align = "center" }: InfoHintProps) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  const hoverTimerRef = useRef<number | null>(null);
  const [pos, setPos] = useState<{ top: number; left: number; ready: boolean }>({
    top: 0,
    left: 0,
    ready: false,
  });

  useEffect(() => {
    return () => {
      if (hoverTimerRef.current !== null) window.clearTimeout(hoverTimerRef.current);
    };
  }, []);

  const scheduleOpen = (delayMs: number) => {
    if (hoverTimerRef.current !== null) window.clearTimeout(hoverTimerRef.current);
    if (delayMs === 0) {
      setPos((p) => ({ ...p, ready: false }));
      setOpen(true);
      return;
    }
    hoverTimerRef.current = window.setTimeout(() => {
      setPos((p) => ({ ...p, ready: false }));
      setOpen(true);
    }, delayMs);
  };

  const closeNow = () => {
    if (hoverTimerRef.current !== null) {
      window.clearTimeout(hoverTimerRef.current);
      hoverTimerRef.current = null;
    }
    setOpen(false);
  };

  useLayoutEffect(() => {
    if (!open || !triggerRef.current || !tipRef.current) return;

    const updatePosition = () => {
      const trigger = triggerRef.current?.getBoundingClientRect();
      const tip = tipRef.current?.getBoundingClientRect();
      if (!trigger || !tip) return;

      const gap = 8;
      // Prefer above; flip below if there isn't enough room at the top
      const spaceAbove = trigger.top - VIEWPORT_PADDING;
      const spaceBelow = window.innerHeight - trigger.bottom - VIEWPORT_PADDING;
      let top: number;
      if (spaceAbove >= tip.height + gap || spaceAbove >= spaceBelow) {
        top = Math.max(VIEWPORT_PADDING, trigger.top - tip.height - gap);
      } else {
        top = Math.min(window.innerHeight - tip.height - VIEWPORT_PADDING, trigger.bottom + gap);
      }

      let left: number;
      if (align === "left") {
        left = trigger.left;
      } else if (align === "right") {
        left = trigger.right - tip.width;
      } else {
        left = trigger.left + trigger.width / 2 - tip.width / 2;
      }

      // Clamp horizontally inside viewport
      left = Math.max(
        VIEWPORT_PADDING,
        Math.min(left, window.innerWidth - tip.width - VIEWPORT_PADDING)
      );

      setPos({ top, left, ready: true });
    };

    updatePosition();
    const close = () => setOpen(false);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [open, align, text]);

  return (
    <span className="inline-flex items-center">
      <button
        ref={triggerRef}
        type="button"
        onMouseEnter={() => scheduleOpen(90)}
        onMouseLeave={closeNow}
        onFocus={() => scheduleOpen(0)}
        onBlur={closeNow}
        className="inline-flex items-center justify-center rounded-full p-0.5 text-[#5A5A63] hover:text-[#B4B4BC] focus:text-[#EDEDEF] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/40 transition-colors"
        aria-label={text}
      >
        <Info className="w-3.5 h-3.5" />
      </button>
      {open &&
        createPortal(
          <div
            ref={tipRef}
            role="tooltip"
            style={{
              position: "fixed",
              top: pos.top,
              left: pos.left,
              visibility: pos.ready ? "visible" : "hidden",
            }}
            className={`pointer-events-none z-[100] w-64 max-w-[calc(100vw-24px)] px-3 py-2 rounded-lg bg-[#1A1A20] border border-white/12 text-[11px] leading-relaxed text-[#D4D4D8] shadow-[0_16px_40px_-8px_rgba(0,0,0,0.85)] font-normal normal-case tracking-normal text-left ${
              pos.ready ? "animate-popover-in" : ""
            }`}
          >
            {text}
          </div>,
          document.body
        )}
    </span>
  );
}

interface ToggleSwitchProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  label: string;
}

export function ToggleSwitch({ checked, onChange, disabled, label }: ToggleSwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-[20px] w-[36px] shrink-0 cursor-pointer items-center rounded-full border transition-all duration-150 focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/40 disabled:opacity-35 disabled:cursor-not-allowed ${
        checked
          ? "bg-sky-500 border-sky-400/40"
          : "bg-white/[0.06] border-white/[0.1]"
      }`}
    >
      <span
        className={`inline-block h-[14px] w-[14px] transform rounded-full transition-transform duration-150 ${
          checked
            ? "translate-x-[18px] bg-white shadow"
            : "translate-x-[2px] bg-[#7A7A84]"
        }`}
      />
    </button>
  );
}

export function Kbd({ children }: { children: string }) {
  return (
    <kbd className="inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-mono text-[#7A7A84] bg-white/[0.04] border border-white/[0.08] leading-none">
      {children}
    </kbd>
  );
}

export interface SelectOption {
  value: string;
  label: string;
  hint?: string;
}

interface SelectProps {
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  placeholder?: string;
  icon?: ReactNode;
  variant?: "field" | "ghost";
  className?: string;
  ariaLabel?: string;
  searchable?: boolean;
  searchPlaceholder?: string;
  disabled?: boolean;
}

export function Select({
  value,
  options,
  onChange,
  placeholder = "Select...",
  icon,
  variant = "field",
  className = "",
  ariaLabel,
  searchable = false,
  searchPlaceholder = "Search...",
  disabled = false,
}: SelectProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const [menuPos, setMenuPos] = useState<{
    top: number;
    left: number;
    minWidth: number;
    ready: boolean;
  }>({ top: 0, left: 0, minWidth: 180, ready: false });

  const filteredOptions = searchable && query.trim()
    ? options.filter((o) => {
        const q = query.trim().toLowerCase();
        return (
          o.label.toLowerCase().includes(q) ||
          (o.hint ? o.hint.toLowerCase().includes(q) : false)
        );
      })
    : options;

  useEffect(() => {
    if (open) {
      setQuery("");
      const idx = options.findIndex((o) => o.value === value);
      setActiveIndex(idx >= 0 ? idx : 0);
      if (searchable) {
        requestAnimationFrame(() => searchInputRef.current?.focus());
      }
    }
  }, [open, options, value, searchable]);

  useEffect(() => {
    if (activeIndex >= filteredOptions.length) {
      setActiveIndex(0);
    }
  }, [filteredOptions.length, activeIndex]);

  useLayoutEffect(() => {
    if (!open || !rootRef.current || !menuRef.current) return;

    const updatePosition = () => {
      const trigger = rootRef.current?.getBoundingClientRect();
      const menu = menuRef.current?.getBoundingClientRect();
      if (!trigger || !menu) return;

      const gap = 6;
      const minWidth = Math.max(180, trigger.width);
      const effectiveWidth = Math.max(minWidth, menu.width);

      // Prefer below; flip above if there isn't enough room below
      const spaceBelow = window.innerHeight - trigger.bottom - VIEWPORT_PADDING;
      const spaceAbove = trigger.top - VIEWPORT_PADDING;
      let top: number;
      if (spaceBelow >= menu.height + gap || spaceBelow >= spaceAbove) {
        top = Math.min(window.innerHeight - menu.height - VIEWPORT_PADDING, trigger.bottom + gap);
      } else {
        top = Math.max(VIEWPORT_PADDING, trigger.top - menu.height - gap);
      }

      // Clamp horizontally inside viewport
      const left = Math.max(
        VIEWPORT_PADDING,
        Math.min(trigger.left, window.innerWidth - effectiveWidth - VIEWPORT_PADDING)
      );

      setMenuPos({ top, left, minWidth, ready: true });
    };

    updatePosition();
    const onResize = () => updatePosition();
    const onScroll = (e: Event) => {
      if (menuRef.current && menuRef.current.contains(e.target as Node)) return;
      setOpen(false);
    };
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open, options.length]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        rootRef.current &&
        !rootRef.current.contains(target) &&
        menuRef.current &&
        !menuRef.current.contains(target)
      ) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setOpen(false);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIndex((i) =>
          filteredOptions.length === 0 ? 0 : (i + 1) % filteredOptions.length
        );
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIndex((i) =>
          filteredOptions.length === 0
            ? 0
            : (i - 1 + filteredOptions.length) % filteredOptions.length
        );
      } else if (e.key === "Home" && !searchable) {
        e.preventDefault();
        setActiveIndex(0);
      } else if (e.key === "End" && !searchable) {
        e.preventDefault();
        setActiveIndex(Math.max(0, filteredOptions.length - 1));
      } else if (e.key === "Enter" || (e.key === " " && !searchable)) {
        e.preventDefault();
        const opt = filteredOptions[activeIndex];
        if (opt) {
          onChange(opt.value);
          setOpen(false);
        }
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open, activeIndex, filteredOptions, onChange, searchable]);

  const selected = options.find((o) => o.value === value);

  const triggerClass =
    variant === "ghost"
      ? `inline-flex items-center justify-between gap-2 px-2.5 py-1 rounded-lg text-[12px] transition-colors ${
          open
            ? "bg-white/[0.07] text-[#FFFFFF]"
            : "text-[#8A8A93] hover:text-[#EDEDEF] hover:bg-white/[0.04]"
        }`
      : `inline-flex items-center justify-between gap-2.5 px-3 py-2 rounded-xl text-[12px] bg-[#0B0B0E] border transition-all ${
          open
            ? "border-sky-500/60 ring-2 ring-sky-500/15 text-[#FFFFFF]"
            : "border-white/[0.09] hover:border-white/[0.16] text-[#EDEDEF]"
        }`;

  return (
    <div ref={rootRef} className={`relative inline-block ${className}`}>
      <button
        type="button"
        disabled={disabled}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => {
          if (disabled) return;
          setMenuPos((p) => ({ ...p, ready: false }));
          setOpen((o) => !o);
        }}
        className={`${triggerClass} w-full cursor-pointer focus:outline-none disabled:opacity-45 disabled:cursor-not-allowed`}
      >
        <span className="flex items-center gap-2 min-w-0">
          {icon && <span className="shrink-0 flex items-center">{icon}</span>}
          <span className="truncate">{selected?.label ?? placeholder}</span>
        </span>
        <ChevronDown
          className={`w-3.5 h-3.5 text-[#7A7A84] shrink-0 transition-transform duration-150 ${
            open ? "rotate-180 text-sky-400" : ""
          }`}
        />
      </button>

      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="listbox"
            style={{
              position: "fixed",
              top: menuPos.top,
              left: menuPos.left,
              minWidth: menuPos.minWidth,
              visibility: menuPos.ready ? "visible" : "hidden",
            }}
            className={`z-[100] w-max max-w-[min(300px,calc(100vw-24px))] rounded-xl bg-[#15151A] border border-white/[0.1] p-1 shadow-[0_16px_48px_-8px_rgba(0,0,0,0.85)] ${
              menuPos.ready ? "animate-popover-in" : ""
            }`}
          >
            {searchable && (
              <div className="px-1.5 pt-1 pb-1.5 mb-1 border-b border-white/[0.07]">
                <div className="relative flex items-center">
                  <Search className="w-3.5 h-3.5 text-[#6A6A74] absolute left-2 pointer-events-none" />
                  <input
                    ref={searchInputRef}
                    type="text"
                    value={query}
                    onChange={(e) => {
                      setQuery(e.target.value);
                      setActiveIndex(0);
                    }}
                    placeholder={searchPlaceholder}
                    className="obsidian-input w-full pl-7 pr-2 py-1 rounded-lg text-[12px] placeholder:text-[#5A5A63]"
                  />
                </div>
              </div>
            )}
            <div className="max-h-60 overflow-y-auto">
              {filteredOptions.length === 0 ? (
                <div className="px-3 py-2 text-[12px] text-[#6A6A74]">
                  {query.trim() ? "No matching folders" : "No options"}
                </div>
              ) : (
                filteredOptions.map((opt, idx) => {
                  const isSelected = opt.value === value;
                  const isHighlighted = idx === activeIndex;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      role="option"
                      aria-selected={isSelected}
                      onMouseEnter={() => setActiveIndex(idx)}
                      onClick={() => {
                        onChange(opt.value);
                        setOpen(false);
                      }}
                      className={`w-full flex items-center justify-between gap-3 px-2.5 py-1.5 rounded-lg text-left text-[12px] transition-colors ${
                        isSelected
                          ? "bg-sky-500/14 text-sky-300 font-medium"
                          : isHighlighted
                            ? "bg-white/[0.06] text-[#FFFFFF]"
                            : "text-[#D4D4D8] hover:bg-white/[0.06] hover:text-[#FFFFFF]"
                      }`}
                    >
                      <span className="truncate">{opt.label}</span>
                      <span className="flex items-center gap-2 shrink-0">
                        {opt.hint && (
                          <span className="text-[10px] text-[#6A6A74] tabular-nums">{opt.hint}</span>
                        )}
                        {isSelected && <Check className="w-3.5 h-3.5 text-sky-400" />}
                      </span>
                    </button>
                  );
                })
              )}
            </div>
          </div>,
          document.body
        )}
    </div>
  );
}

interface CheckboxProps {
  checked: boolean;
  onChange: () => void;
  ariaLabel?: string;
}

export function Checkbox({ checked, onChange, ariaLabel }: CheckboxProps) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      aria-label={ariaLabel}
      onClick={onChange}
      className={`w-4 h-4 rounded-[5px] border flex items-center justify-center shrink-0 transition-all duration-150 active:scale-90 cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/40 ${
        checked
          ? "bg-sky-500 border-sky-400 text-white shadow-[0_0_8px_rgba(14,165,233,0.3)]"
          : "bg-white/[0.03] border-white/[0.16] hover:border-white/[0.3] text-transparent"
      }`}
    >
      <Check className="w-3 h-3 stroke-[3]" />
    </button>
  );
}

interface NumberStepperProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (next: number) => void;
  suffix?: string;
}

export function NumberStepper({
  value,
  min,
  max,
  step = 1,
  onChange,
  suffix,
}: NumberStepperProps) {
  const clamp = (n: number) => Math.max(min, Math.min(max, n));
  return (
    <div className="inline-flex items-center justify-between w-full rounded-lg bg-[#0B0B0E] border border-white/[0.08] px-1 py-1">
      <button
        type="button"
        onClick={() => onChange(clamp(value - step))}
        disabled={value <= min}
        className="p-1 rounded-md text-[#8A8A93] hover:text-[#FFFFFF] hover:bg-white/[0.06] disabled:opacity-30 transition-colors"
        aria-label="Decrease"
      >
        <Minus className="w-3 h-3" />
      </button>
      <span className="text-[12px] text-[#EDEDEF] tabular-nums select-none">
        {value}
        {suffix ? <span className="text-[#6A6A74] ml-0.5">{suffix}</span> : null}
      </span>
      <button
        type="button"
        onClick={() => onChange(clamp(value + step))}
        disabled={value >= max}
        className="p-1 rounded-md text-[#8A8A93] hover:text-[#FFFFFF] hover:bg-white/[0.06] disabled:opacity-30 transition-colors"
        aria-label="Increase"
      >
        <Plus className="w-3 h-3" />
      </button>
    </div>
  );
}

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  description: string;
  details?: ReactNode;
  confirmLabel: string;
  busyLabel?: string;
  cancelLabel?: string;
  tone?: "primary" | "danger";
  busy?: boolean;
  onConfirm: () => void | Promise<void>;
  onCancel: () => void;
}

export function ConfirmDialog({
  open,
  title,
  description,
  details,
  confirmLabel,
  busyLabel,
  cancelLabel = "Cancel",
  tone = "primary",
  busy = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) {
        e.preventDefault();
        onCancel();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, busy, onCancel]);

  if (!open) return null;

  return createPortal(
    <div
      onClick={(e) => {
        if (!busy && e.target === e.currentTarget) onCancel();
      }}
      className="fixed inset-0 bg-black/75 backdrop-blur-sm flex items-center justify-center z-[110] p-4 animate-backdrop-in"
    >
      <div
        role="dialog"
        aria-modal="true"
        className="obsidian-modal w-full max-w-[440px] rounded-2xl overflow-hidden animate-modal-in"
      >
        <div className="px-5 pt-5 pb-4 space-y-3">
          <div className="flex items-start justify-between gap-3">
            <h2 className="text-[15px] font-semibold tracking-[-0.015em] text-[#FFFFFF]">
              {title}
            </h2>
            <button
              type="button"
              onClick={onCancel}
              disabled={busy}
              aria-label="Close"
              className="p-1 -mr-1 -mt-1 rounded-md text-[#6A6A74] hover:text-[#EDEDEF] hover:bg-white/[0.06] transition-colors disabled:opacity-30"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
          <p className="text-[12.5px] text-[#8A8A93] leading-relaxed">{description}</p>
          {details && (
            <div className="rounded-lg bg-white/[0.03] border border-white/[0.07] px-3 py-2.5 text-[12px] text-[#D4D4D8] space-y-1">
              {details}
            </div>
          )}
        </div>

        <div className="px-5 py-3.5 border-t border-white/[0.07] bg-white/[0.015] flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            disabled={busy}
            className="px-3.5 py-1.5 rounded-lg text-[12px] text-[#8A8A93] hover:text-[#EDEDEF] transition-colors disabled:opacity-35"
          >
            {cancelLabel}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            disabled={busy}
            className={`inline-flex items-center gap-1.5 px-4 py-1.5 rounded-lg text-[12px] font-medium transition-all disabled:opacity-45 ${
              tone === "danger"
                ? "bg-red-600 hover:bg-red-500 text-white shadow-sm active:scale-[0.985]"
                : "btn-primary"
            }`}
          >
            {busy && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
            {busy ? busyLabel || confirmLabel : confirmLabel}
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
}
