import { useEffect, useId, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, Search, X } from "lucide-react";

export interface AutocompleteOption {
  value: string | number;
  label: string;
  sublabel?: string;
  keywords?: string;
}

interface Props {
  options: AutocompleteOption[];
  value: string | number | "";
  onChange: (value: string) => void;
  placeholder?: string;
  emptyText?: string;
  clearable?: boolean;
  disabled?: boolean;
  size?: "sm" | "md";
  id?: string;
  ariaLabel?: string;
  className?: string;
}

export function Autocomplete({
  options,
  value,
  onChange,
  placeholder = "พิมพ์เพื่อค้นหา...",
  emptyText = "ไม่พบรายการที่ค้นหา",
  clearable = true,
  disabled = false,
  size = "md",
  id,
  ariaLabel,
  className = "",
}: Props) {
  const listboxId = useId();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);

  const selectedOption = useMemo(() => {
    const strVal = value === "" ? "" : String(value);
    if (!strVal) return undefined;
    return options.find((o) => String(o.value) === strVal);
  }, [options, value]);

  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const [menuStyle, setMenuStyle] = useState<{
    top: number;
    left: number;
    width: number;
    maxHeight: number;
  } | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter((o) => {
      const hay = `${o.label} ${o.sublabel ?? ""} ${o.keywords ?? ""}`.toLowerCase();
      return hay.includes(q);
    });
  }, [options, query]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query, open]);

  // Compute portal menu position with viewport flip awareness.
  const updatePosition = () => {
    const el = containerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom - 12;
    const spaceAbove = rect.top - 12;
    const preferredMax = 260;

    let top = rect.bottom + 4;
    let maxHeight = Math.min(preferredMax, Math.max(120, spaceBelow));

    if (spaceBelow < 180 && spaceAbove > spaceBelow) {
      maxHeight = Math.min(preferredMax, Math.max(120, spaceAbove));
      top = Math.max(8, rect.top - maxHeight - 4);
    }

    setMenuStyle({
      top,
      left: rect.left,
      width: Math.max(rect.width, 220),
      maxHeight,
    });
  };

  useEffect(() => {
    if (!open) return;
    updatePosition();
    const onScrollOrResize = () => updatePosition();
    window.addEventListener("scroll", onScrollOrResize, true);
    window.addEventListener("resize", onScrollOrResize);
    return () => {
      window.removeEventListener("scroll", onScrollOrResize, true);
      window.removeEventListener("resize", onScrollOrResize);
    };
  }, [open]);

  // Close on outside click.
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        containerRef.current?.contains(target) ||
        menuRef.current?.contains(target)
      ) {
        return;
      }
      setOpen(false);
      setQuery("");
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, [open]);

  // Intercept Escape in capture phase so closing the dropdown does not close a parent Modal.
  useEffect(() => {
    if (!open) return;
    const onKeyCapture = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        setOpen(false);
        setQuery("");
        inputRef.current?.blur();
      }
    };
    window.addEventListener("keydown", onKeyCapture, true);
    return () => window.removeEventListener("keydown", onKeyCapture, true);
  }, [open]);

  // Scroll active item into view when navigating with arrow keys.
  useEffect(() => {
    if (!open || !menuRef.current) return;
    const activeEl = menuRef.current.querySelector<HTMLElement>(
      `[data-ac-index="${activeIndex}"]`
    );
    activeEl?.scrollIntoView({ block: "nearest" });
  }, [activeIndex, open]);

  const selectOption = (opt: AutocompleteOption) => {
    onChange(String(opt.value));
    setOpen(false);
    setQuery("");
  };

  const handleClear = (e: React.MouseEvent) => {
    e.stopPropagation();
    onChange("");
    setQuery("");
    inputRef.current?.focus();
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (disabled) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (!open) {
        setOpen(true);
      } else if (filtered.length > 0) {
        setActiveIndex((i) => (i + 1) % filtered.length);
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) {
        setOpen(true);
      } else if (filtered.length > 0) {
        setActiveIndex((i) => (i - 1 + filtered.length) % filtered.length);
      }
    } else if (e.key === "Enter" && open) {
      e.preventDefault();
      if (filtered[activeIndex]) {
        selectOption(filtered[activeIndex]);
      }
    } else if (e.key === "Tab" && open) {
      setOpen(false);
      setQuery("");
    }
  };

  const inputValue = open ? query : selectedOption?.label ?? "";
  const isCompact = size === "sm";

  return (
    <div ref={containerRef} className={`relative w-full ${className}`}>
      <div className="relative flex items-center">
        <Search
          aria-hidden="true"
          className={`pointer-events-none absolute text-stone-400 ${
            isCompact ? "left-2.5 h-3.5 w-3.5" : "left-3 h-4 w-4"
          }`}
        />
        <input
          ref={inputRef}
          id={id}
          type="text"
          role="combobox"
          aria-expanded={open}
          aria-controls={listboxId}
          aria-autocomplete="list"
          aria-label={ariaLabel}
          disabled={disabled}
          value={inputValue}
          placeholder={
            open
              ? selectedOption?.label || placeholder
              : placeholder
          }
          onFocus={() => {
            if (disabled) return;
            setOpen(true);
            setQuery("");
          }}
          onChange={(e) => {
            if (!open) setOpen(true);
            setQuery(e.target.value);
          }}
          onKeyDown={handleKeyDown}
          className={`w-full border border-stone-300 bg-white text-stone-900 transition placeholder:text-stone-400 focus:border-amber-600 focus:outline-none disabled:cursor-not-allowed disabled:bg-stone-100 disabled:text-stone-400 ${
            isCompact
              ? "rounded-lg py-1.5 pl-7 pr-12 text-xs"
              : "h-10 rounded-xl pl-9 pr-14 text-sm"
          }`}
        />
        <div
          className={`absolute flex items-center gap-0.5 ${
            isCompact ? "right-1.5" : "right-2"
          }`}
        >
          {clearable && selectedOption && !disabled && (
            <button
              type="button"
              tabIndex={-1}
              onClick={handleClear}
              aria-label="ล้างค่าที่เลือก"
              className="rounded-md p-1 text-stone-400 hover:bg-stone-100 hover:text-stone-700 cursor-pointer"
            >
              <X className={isCompact ? "h-3 w-3" : "h-3.5 w-3.5"} />
            </button>
          )}
          <button
            type="button"
            tabIndex={-1}
            disabled={disabled}
            onClick={() => {
              if (disabled) return;
              if (open) {
                setOpen(false);
                setQuery("");
              } else {
                setOpen(true);
                setQuery("");
                inputRef.current?.focus();
              }
            }}
            aria-label="เปิดรายการตัวเลือก"
            className="rounded-md p-1 text-stone-400 hover:bg-stone-100 hover:text-stone-700 disabled:cursor-not-allowed cursor-pointer"
          >
            <ChevronDown
              className={`transition-transform duration-150 ${
                open ? "rotate-180" : ""
              } ${isCompact ? "h-3.5 w-3.5" : "h-4 w-4"}`}
            />
          </button>
        </div>
      </div>

      {open &&
        menuStyle &&
        createPortal(
          <div
            ref={menuRef}
            id={listboxId}
            role="listbox"
            style={{
              position: "fixed",
              top: menuStyle.top,
              left: menuStyle.left,
              width: menuStyle.width,
              maxHeight: menuStyle.maxHeight,
            }}
            className="z-[70] overflow-y-auto rounded-xl border border-stone-200 bg-white p-1 shadow-xl"
          >
            {filtered.length === 0 ? (
              <div className="px-3 py-4 text-center text-xs text-stone-500">
                {emptyText}
              </div>
            ) : (
              filtered.map((opt, idx) => {
                const isSelected =
                  selectedOption && String(selectedOption.value) === String(opt.value);
                const isActive = idx === activeIndex;
                return (
                  <button
                    key={String(opt.value)}
                    type="button"
                    role="option"
                    aria-selected={Boolean(isSelected)}
                    data-ac-index={idx}
                    onMouseEnter={() => setActiveIndex(idx)}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      selectOption(opt);
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs transition cursor-pointer ${
                      isActive
                        ? "bg-amber-50 text-amber-950"
                        : "text-stone-800 hover:bg-stone-50"
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="truncate font-semibold">{opt.label}</div>
                      {opt.sublabel && (
                        <div className="truncate text-[11px] text-stone-500">
                          {opt.sublabel}
                        </div>
                      )}
                    </div>
                    {isSelected && (
                      <Check className="h-3.5 w-3.5 shrink-0 text-amber-700" />
                    )}
                  </button>
                );
              })
            )}
          </div>,
          document.body
        )}
    </div>
  );
}
