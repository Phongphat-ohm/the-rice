import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import {
  Calendar,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Clock,
} from "lucide-react";

const THAI_MONTHS = [
  "มกราคม",
  "กุมภาพันธ์",
  "มีนาคม",
  "เมษายน",
  "พฤษภาคม",
  "มิถุนายน",
  "กรกฎาคม",
  "สิงหาคม",
  "กันยายน",
  "ตุลาคม",
  "พฤศจิกายน",
  "ธันวาคม",
];

const THAI_MONTHS_SHORT = [
  "ม.ค.",
  "ก.พ.",
  "มี.ค.",
  "เม.ย.",
  "พ.ค.",
  "มิ.ย.",
  "ก.ค.",
  "ส.ค.",
  "ก.ย.",
  "ต.ค.",
  "พ.ย.",
  "ธ.ค.",
];

const THAI_DAYS = ["อา", "จ", "อ", "พ", "พฤ", "ศ", "ส"];

interface Props {
  value: string; // "YYYY-MM-DD" (date) or "YYYY-MM-DDTHH:mm" (datetime)
  onChange: (val: string) => void;
  mode?: "date" | "datetime";
  placeholder?: string;
  className?: string;
}

function pad2(n: number) {
  return String(n).padStart(2, "0");
}

function parseValue(val: string, mode: "date" | "datetime"): Date {
  if (!val) return new Date();
  const normalized =
    mode === "date" ? `${val}T00:00:00` : val.length === 16 ? `${val}:00` : val;
  const d = new Date(normalized);
  return Number.isNaN(d.getTime()) ? new Date() : d;
}

function formatOutput(d: Date, mode: "date" | "datetime"): string {
  const base = `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
  if (mode === "date") return base;
  return `${base}T${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

export function ThaiDateInput({
  value,
  onChange,
  mode = "date",
  placeholder = "เลือกวันที่",
  className = "",
}: Props) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const monthInputRef = useRef<HTMLInputElement>(null);
  const yearInputRef = useRef<HTMLInputElement>(null);

  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);

  const selectedDate = useMemo(() => parseValue(value, mode), [value, mode]);
  const [viewYear, setViewYear] = useState(selectedDate.getFullYear());
  const [viewMonth, setViewMonth] = useState(selectedDate.getMonth());

  const [monthOpen, setMonthOpen] = useState(false);
  const [monthQuery, setMonthQuery] = useState("");
  const [monthHi, setMonthHi] = useState(0);

  const [yearOpen, setYearOpen] = useState(false);
  const [yearQuery, setYearQuery] = useState("");
  const [yearHi, setYearHi] = useState(0);

  const computePosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    const popoverWidth = 368;
    const popoverHeight = mode === "datetime" ? 470 : 405;
    const gap = 6;

    const spaceBelow = window.innerHeight - rect.bottom;
    const top =
      spaceBelow >= popoverHeight + gap || spaceBelow >= rect.top
        ? Math.min(rect.bottom + gap, window.innerHeight - popoverHeight - 8)
        : Math.max(8, rect.top - popoverHeight - gap);

    const left = Math.max(
      8,
      Math.min(rect.left, window.innerWidth - popoverWidth - 8)
    );
    return { top, left };
  }, [mode]);

  const closeAll = useCallback(() => {
    setMonthOpen(false);
    setYearOpen(false);
    setMonthQuery("");
    setYearQuery("");
    setOpen(false);
  }, []);

  const handleToggle = () => {
    if (open) {
      closeAll();
    } else {
      const nextPos = computePosition();
      if (nextPos) setPos(nextPos);
      setViewYear(selectedDate.getFullYear());
      setViewMonth(selectedDate.getMonth());
      setMonthOpen(false);
      setYearOpen(false);
      setMonthQuery("");
      setYearQuery("");
      setOpen(true);
    }
  };

  useLayoutEffect(() => {
    if (!open) return;
    const nextPos = computePosition();
    if (nextPos) setPos(nextPos);
  }, [open, computePosition]);

  useEffect(() => {
    if (!open) return;

    // Use capture phase and composedPath so clicks on popover items that unmount on mousedown do not trigger outside-close.
    const handlePointerDownOutside = (e: PointerEvent) => {
      const path = e.composedPath();
      const insideTrigger =
        triggerRef.current !== null && path.includes(triggerRef.current);
      const insidePopover =
        popoverRef.current !== null && path.includes(popoverRef.current);
      if (!insideTrigger && !insidePopover) {
        closeAll();
      }
    };

    const handleReposition = () => {
      const nextPos = computePosition();
      if (nextPos) setPos(nextPos);
    };

    // Capture Escape so parent Modal doesn't close while DatePicker is open
    const handleKeyCapture = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        if (monthOpen) {
          setMonthOpen(false);
          setMonthQuery("");
          monthInputRef.current?.blur();
        } else if (yearOpen) {
          setYearOpen(false);
          setYearQuery("");
          yearInputRef.current?.blur();
        } else {
          closeAll();
        }
      }
    };

    document.addEventListener("pointerdown", handlePointerDownOutside, true);
    window.addEventListener("resize", handleReposition);
    window.addEventListener("scroll", handleReposition, true);
    window.addEventListener("keydown", handleKeyCapture, true);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDownOutside, true);
      window.removeEventListener("resize", handleReposition);
      window.removeEventListener("scroll", handleReposition, true);
      window.removeEventListener("keydown", handleKeyCapture, true);
    };
  }, [open, monthOpen, yearOpen, computePosition, closeAll]);

  const calendarCells = useMemo(() => {
    const firstDay = new Date(viewYear, viewMonth, 1).getDay();
    const daysInMonth = new Date(viewYear, viewMonth + 1, 0).getDate();
    const cells: (number | null)[] = [];
    for (let i = 0; i < firstDay; i++) cells.push(null);
    for (let d = 1; d <= daysInMonth; d++) cells.push(d);
    return cells;
  }, [viewYear, viewMonth]);

  const displayLabel = useMemo(() => {
    if (!value) return placeholder;
    const d = selectedDate;
    const thaiYear = d.getFullYear() + 543;
    const datePart = `${d.getDate()} ${THAI_MONTHS_SHORT[d.getMonth()]} ${thaiYear}`;
    if (mode === "date") return datePart;
    return `${datePart}  ${pad2(d.getHours())}:${pad2(d.getMinutes())} น.`;
  }, [value, selectedDate, mode, placeholder]);

  const filteredMonths = useMemo(() => {
    const q = monthQuery.trim().toLowerCase();
    return THAI_MONTHS.map((name, idx) => ({
      idx,
      name,
      short: THAI_MONTHS_SHORT[idx],
      num: String(idx + 1),
    })).filter(
      (m) =>
        !q ||
        m.name.includes(q) ||
        m.short.includes(q) ||
        m.num === q ||
        pad2(m.idx + 1) === q
    );
  }, [monthQuery]);

  const allYears = useMemo(() => {
    const cur = new Date().getFullYear();
    const list: number[] = [];
    for (let y = cur + 10; y >= cur - 30; y--) list.push(y);
    return list;
  }, []);

  const filteredYears = useMemo(() => {
    const q = yearQuery.trim();
    if (!q) return allYears;
    return allYears.filter(
      (y) => String(y + 543).includes(q) || String(y).includes(q)
    );
  }, [allYears, yearQuery]);

  const selectMonth = (idx: number) => {
    setViewMonth(idx);
    setMonthOpen(false);
    setMonthQuery("");
    monthInputRef.current?.blur();
  };

  const selectYear = (ceYear: number) => {
    setViewYear(ceYear);
    setYearOpen(false);
    setYearQuery("");
    yearInputRef.current?.blur();
  };

  const handleSelectDay = (day: number) => {
    const next = new Date(
      viewYear,
      viewMonth,
      day,
      selectedDate.getHours(),
      selectedDate.getMinutes()
    );
    onChange(formatOutput(next, mode));
    if (mode === "date") {
      closeAll();
    }
  };

  const handleTimeChange = (hour: number, minute: number) => {
    const next = new Date(
      selectedDate.getFullYear(),
      selectedDate.getMonth(),
      selectedDate.getDate(),
      hour,
      minute
    );
    onChange(formatOutput(next, mode));
  };

  const handleSetNow = () => {
    const now = new Date();
    onChange(formatOutput(now, mode));
    setViewYear(now.getFullYear());
    setViewMonth(now.getMonth());
    if (mode === "date") closeAll();
  };

  const prevMonth = () => {
    setMonthOpen(false);
    setYearOpen(false);
    if (viewMonth === 0) {
      setViewMonth(11);
      setViewYear((y) => y - 1);
    } else {
      setViewMonth((m) => m - 1);
    }
  };

  const nextMonth = () => {
    setMonthOpen(false);
    setYearOpen(false);
    if (viewMonth === 11) {
      setViewMonth(0);
      setViewYear((y) => y + 1);
    } else {
      setViewMonth((m) => m + 1);
    }
  };

  const today = new Date();

  const popover =
    open && pos
      ? createPortal(
          <div
            ref={popoverRef}
            style={{ top: pos.top, left: pos.left }}
            onMouseDown={(e) => e.stopPropagation()}
            className="fixed z-[9999] w-[368px] rounded-2xl border border-stone-200 bg-white p-4 shadow-2xl select-none"
          >
            <div className="mb-3.5 flex items-center justify-between gap-1.5">
              <button
                type="button"
                onClick={prevMonth}
                className="flex h-10 w-9 shrink-0 items-center justify-center rounded-xl border border-stone-200 bg-stone-50 text-stone-700 hover:bg-stone-100 cursor-pointer"
                aria-label="เดือนก่อนหน้า"
              >
                <ChevronLeft className="h-4 w-4" />
              </button>

              <div className="relative flex-1">
                <div className="relative flex items-center">
                  <input
                    ref={monthInputRef}
                    type="text"
                    value={monthOpen ? monthQuery : THAI_MONTHS[viewMonth]}
                    onFocus={() => {
                      setMonthQuery("");
                      setMonthHi(0);
                      setMonthOpen(true);
                      setYearOpen(false);
                    }}
                    onBlur={() => {
                      // Revert cleanly to last selected month when leaving focus
                      setMonthOpen(false);
                      setMonthQuery("");
                    }}
                    onChange={(e) => {
                      setMonthQuery(e.target.value);
                      setMonthHi(0);
                      setMonthOpen(true);
                    }}
                    onKeyDown={(e) => {
                      if (!monthOpen) return;
                      if (e.key === "ArrowDown") {
                        e.preventDefault();
                        setMonthHi((h) =>
                          filteredMonths.length === 0 ? 0 : (h + 1) % filteredMonths.length
                        );
                      } else if (e.key === "ArrowUp") {
                        e.preventDefault();
                        setMonthHi((h) =>
                          filteredMonths.length === 0
                            ? 0
                            : (h - 1 + filteredMonths.length) % filteredMonths.length
                        );
                      } else if (e.key === "Enter") {
                        e.preventDefault();
                        if (filteredMonths.length > 0) {
                          const target = filteredMonths[monthHi] ?? filteredMonths[0];
                          selectMonth(target.idx);
                        } else {
                          setMonthOpen(false);
                          setMonthQuery("");
                          monthInputRef.current?.blur();
                        }
                      }
                    }}
                    placeholder={THAI_MONTHS[viewMonth]}
                    className="w-full h-10 rounded-xl border border-stone-300 bg-stone-50/80 pl-3 pr-7 text-sm font-bold text-stone-900 placeholder:text-stone-400 focus:border-amber-600 focus:bg-white focus:outline-none transition"
                  />
                  <ChevronDown
                    className={`pointer-events-none absolute right-2 h-4 w-4 text-stone-400 transition-transform ${
                      monthOpen ? "rotate-180 text-amber-700" : ""
                    }`}
                  />
                </div>

                {monthOpen && (
                  <div className="absolute left-0 top-full z-30 mt-1.5 max-h-60 w-full overflow-y-auto rounded-xl border border-stone-200 bg-white py-1 shadow-xl">
                    {filteredMonths.length === 0 ? (
                      <div className="px-3 py-2.5 text-center text-xs text-stone-400">
                        ไม่พบเดือนที่ค้นหา
                      </div>
                    ) : (
                      filteredMonths.map((m, i) => {
                        const isCurrent = m.idx === viewMonth;
                        const isHighlighted = i === monthHi;
                        return (
                          <button
                            key={m.idx}
                            type="button"
                            // preventDefault keeps input from blurring before click fires
                            onMouseDown={(e) => {
                              e.preventDefault();
                              selectMonth(m.idx);
                            }}
                            onMouseEnter={() => setMonthHi(i)}
                            className={`flex w-full items-center justify-between px-3 py-2 text-left text-sm transition cursor-pointer ${
                              isCurrent
                                ? "bg-amber-100 font-bold text-amber-900"
                                : isHighlighted
                                ? "bg-stone-100 text-stone-900"
                                : "text-stone-800 hover:bg-stone-50"
                            }`}
                          >
                            <span>{m.name}</span>
                            <span className="flex items-center gap-1.5 text-xs font-mono-num text-stone-400">
                              {pad2(m.idx + 1)}
                              {isCurrent && <Check className="h-3.5 w-3.5 text-amber-700" />}
                            </span>
                          </button>
                        );
                      })
                    )}
                  </div>
                )}
              </div>

              <div className="relative w-26 shrink-0">
                <div className="relative flex items-center">
                  <input
                    ref={yearInputRef}
                    type="text"
                    value={yearOpen ? yearQuery : String(viewYear + 543)}
                    onFocus={() => {
                      setYearQuery("");
                      setYearHi(0);
                      setYearOpen(true);
                      setMonthOpen(false);
                    }}
                    onBlur={() => {
                      // Revert cleanly to last selected year when leaving focus
                      setYearOpen(false);
                      setYearQuery("");
                    }}
                    onChange={(e) => {
                      setYearQuery(e.target.value);
                      setYearHi(0);
                      setYearOpen(true);
                    }}
                    onKeyDown={(e) => {
                      if (!yearOpen) return;
                      if (e.key === "ArrowDown") {
                        e.preventDefault();
                        setYearHi((h) =>
                          filteredYears.length === 0 ? 0 : (h + 1) % filteredYears.length
                        );
                      } else if (e.key === "ArrowUp") {
                        e.preventDefault();
                        setYearHi((h) =>
                          filteredYears.length === 0
                            ? 0
                            : (h - 1 + filteredYears.length) % filteredYears.length
                        );
                      } else if (e.key === "Enter") {
                        e.preventDefault();
                        const typed = parseInt(yearQuery.trim(), 10);
                        if (!Number.isNaN(typed) && typed >= 2400 && typed <= 2700) {
                          selectYear(typed - 543);
                        } else if (filteredYears.length > 0) {
                          const target = filteredYears[yearHi] ?? filteredYears[0];
                          selectYear(target);
                        } else {
                          setYearOpen(false);
                          setYearQuery("");
                          yearInputRef.current?.blur();
                        }
                      }
                    }}
                    placeholder={String(viewYear + 543)}
                    className="w-full h-10 rounded-xl border border-stone-300 bg-stone-50/80 pl-3 pr-6 text-sm font-bold font-mono-num text-stone-900 placeholder:text-stone-400 focus:border-amber-600 focus:bg-white focus:outline-none transition"
                  />
                  <ChevronDown
                    className={`pointer-events-none absolute right-2 h-4 w-4 text-stone-400 transition-transform ${
                      yearOpen ? "rotate-180 text-amber-700" : ""
                    }`}
                  />
                </div>

                {yearOpen && (
                  <div className="absolute right-0 top-full z-30 mt-1.5 max-h-60 w-32 overflow-y-auto rounded-xl border border-stone-200 bg-white py-1 shadow-xl">
                    {filteredYears.length === 0 ? (
                      <div className="px-3 py-2.5 text-center text-xs text-stone-400">
                        ไม่พบปี พ.ศ.
                      </div>
                    ) : (
                      filteredYears.map((y, i) => {
                        const isCurrent = y === viewYear;
                        const isHighlighted = i === yearHi;
                        return (
                          <button
                            key={y}
                            type="button"
                            onMouseDown={(e) => {
                              e.preventDefault();
                              selectYear(y);
                            }}
                            onMouseEnter={() => setYearHi(i)}
                            className={`flex w-full items-center justify-between px-3 py-2 text-sm font-mono-num transition cursor-pointer ${
                              isCurrent
                                ? "bg-amber-100 font-bold text-amber-900"
                                : isHighlighted
                                ? "bg-stone-100 text-stone-900"
                                : "text-stone-800 hover:bg-stone-50"
                            }`}
                          >
                            <span>พ.ศ. {y + 543}</span>
                            {isCurrent && <Check className="h-3.5 w-3.5 text-amber-700" />}
                          </button>
                        );
                      })
                    )}
                  </div>
                )}
              </div>

              <button
                type="button"
                onClick={nextMonth}
                className="flex h-10 w-9 shrink-0 items-center justify-center rounded-xl border border-stone-200 bg-stone-50 text-stone-700 hover:bg-stone-100 cursor-pointer"
                aria-label="เดือนถัดไป"
              >
                <ChevronRight className="h-4 w-4" />
              </button>
            </div>

            <div className="mb-1.5 grid grid-cols-7 text-center text-xs font-bold text-stone-500">
              {THAI_DAYS.map((d) => (
                <div key={d} className="py-1">
                  {d}
                </div>
              ))}
            </div>

            <div className="grid grid-cols-7 gap-1 text-center text-sm">
              {calendarCells.map((day, idx) => {
                if (day === null) return <div key={`empty-${idx}`} />;
                const isSelected =
                  value &&
                  selectedDate.getFullYear() === viewYear &&
                  selectedDate.getMonth() === viewMonth &&
                  selectedDate.getDate() === day;
                const isToday =
                  today.getFullYear() === viewYear &&
                  today.getMonth() === viewMonth &&
                  today.getDate() === day;

                return (
                  <button
                    key={day}
                    type="button"
                    onClick={() => handleSelectDay(day)}
                    className={`h-10 w-10 mx-auto rounded-xl font-mono-num font-semibold transition cursor-pointer ${
                      isSelected
                        ? "bg-amber-700 font-bold text-white shadow-sm"
                        : isToday
                        ? "border-2 border-amber-400 bg-amber-50 font-bold text-amber-900"
                        : "text-stone-800 hover:bg-stone-100"
                    }`}
                  >
                    {day}
                  </button>
                );
              })}
            </div>

            {mode === "datetime" && (
              <div className="mt-4 flex items-center justify-between border-t border-stone-200/80 pt-3.5">
                <div className="flex items-center gap-1.5 text-sm font-semibold text-stone-700">
                  <Clock className="h-4 w-4 text-amber-700" />
                  เวลา:
                </div>
                <div className="flex items-center gap-1.5">
                  <select
                    value={selectedDate.getHours()}
                    onChange={(e) =>
                      handleTimeChange(Number(e.target.value), selectedDate.getMinutes())
                    }
                    className="rounded-xl border border-stone-300 bg-stone-50 px-2.5 py-1.5 text-sm font-bold font-mono-num"
                  >
                    {Array.from({ length: 24 }, (_, h) => (
                      <option key={h} value={h}>
                        {pad2(h)}
                      </option>
                    ))}
                  </select>
                  <span className="font-bold text-stone-500">:</span>
                  <select
                    value={selectedDate.getMinutes()}
                    onChange={(e) =>
                      handleTimeChange(selectedDate.getHours(), Number(e.target.value))
                    }
                    className="rounded-xl border border-stone-300 bg-stone-50 px-2.5 py-1.5 text-sm font-bold font-mono-num"
                  >
                    {Array.from({ length: 60 }, (_, m) => (
                      <option key={m} value={m}>
                        {pad2(m)}
                      </option>
                    ))}
                  </select>
                  <span className="text-sm text-stone-600 ml-0.5">น.</span>
                </div>
              </div>
            )}

            <div className="mt-4 flex items-center justify-between border-t border-stone-100 pt-3">
              <button
                type="button"
                onClick={handleSetNow}
                className="text-sm font-semibold text-amber-700 hover:underline cursor-pointer"
              >
                {mode === "datetime" ? "เวลาปัจจุบัน" : "วันนี้"}
              </button>
              <button
                type="button"
                onClick={closeAll}
                className="rounded-xl bg-stone-900 px-4 py-1.5 text-sm font-semibold text-white hover:bg-stone-800 cursor-pointer"
              >
                ตกลง
              </button>
            </div>
          </div>,
          document.body
        )
      : null;

  return (
    <div className={`relative ${className}`}>
      <button
        ref={triggerRef}
        type="button"
        onClick={handleToggle}
        className="flex w-full items-center justify-between gap-2 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-left text-sm font-medium text-stone-800 hover:border-amber-500 focus:border-amber-600 focus:outline-none transition cursor-pointer"
      >
        <span className="truncate font-mono-num">{displayLabel}</span>
        <Calendar className="h-4 w-4 shrink-0 text-amber-700" />
      </button>
      {popover}
    </div>
  );
}
