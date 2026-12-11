import { type FormEvent, type ReactNode, useEffect } from "react";
import { createPortal } from "react-dom";
import { X } from "lucide-react";

interface Props {
  open: boolean;
  title: string;
  subtitle?: string;
  onClose: () => void;
  onSubmit?: () => void;
  maxWidth?: "sm" | "md" | "lg" | "xl" | "2xl" | "4xl";
  children: ReactNode;
  footer?: ReactNode;
}

const WIDTH_MAP = {
  sm: "max-w-sm",
  md: "max-w-md",
  lg: "max-w-lg",
  xl: "max-w-xl",
  "2xl": "max-w-2xl",
  "4xl": "max-w-4xl",
};

export function Modal({
  open,
  title,
  subtitle,
  onClose,
  onSubmit,
  maxWidth = "lg",
  children,
  footer,
}: Props) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && onSubmit) {
        e.preventDefault();
        onSubmit();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose, onSubmit]);

  if (!open) return null;

  const handleFormSubmit = (e: FormEvent) => {
    e.preventDefault();
    onSubmit?.();
  };

  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-stone-950/45 p-4 backdrop-blur-xs animate-in fade-in duration-150"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <form
        onSubmit={handleFormSubmit}
        className={`flex max-h-[90vh] w-full ${WIDTH_MAP[maxWidth]} flex-col overflow-hidden rounded-2xl border border-stone-200 bg-white shadow-2xl`}
      >
        <div className="flex items-center justify-between border-b border-stone-200/80 px-6 py-4 bg-stone-50/60">
          <div>
            <h3 className="text-base font-bold text-stone-900">{title}</h3>
            {subtitle && <p className="text-xs text-stone-500 mt-0.5">{subtitle}</p>}
          </div>
          <button
            type="button"
            onClick={onClose}
            title="ปิด (Esc)"
            className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-stone-400 hover:bg-stone-200/70 hover:text-stone-700 transition cursor-pointer"
            aria-label="ปิดหน้าต่าง"
          >
            <span className="text-[10px] font-mono-num font-semibold hidden sm:inline">Esc</span>
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="overflow-y-auto px-6 py-5">{children}</div>

        {/* Hidden submit button enables native Enter-to-submit inside form inputs */}
        {onSubmit && <button type="submit" className="hidden" tabIndex={-1} aria-hidden="true" />}

        {footer && (
          <div className="flex items-center justify-end gap-2.5 border-t border-stone-200/80 bg-stone-50/70 px-6 py-3.5">
            {footer}
          </div>
        )}
      </form>
    </div>,
    document.body
  );
}
