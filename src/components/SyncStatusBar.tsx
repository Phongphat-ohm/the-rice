import { AlertTriangle, Cloud, CloudOff, RefreshCw } from "lucide-react";
import type { SyncStatus } from "../types/models";

interface Props {
  status: SyncStatus;
  syncingNow: boolean;
  canManageSync: boolean;
  canViewConflicts: boolean;
  showSyncButton?: boolean;
  onSyncNow: () => void;
  onOpenSyncSettings: (section: "sync" | "conflicts") => void;
}

function formatSyncTime(iso: string | null): string {
  if (!iso) return "ยังไม่เคยซิงค์";
  try {
    const d = new Date(iso);
    return d.toLocaleTimeString("th-TH", {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return iso;
  }
}

export function SyncStatusBar({
  status,
  syncingNow,
  canManageSync,
  canViewConflicts,
  showSyncButton = true,
  onSyncNow,
  onOpenSyncSettings,
}: Props) {
  const isOnline = status.mode === "online";
  const isSyncing = syncingNow || status.state === "syncing";
  const isError = isOnline && status.state === "error";

  const statusMeta = !isOnline
    ? {
        dot: "bg-stone-400",
        text: "text-stone-700",
        label: "โหมดออฟไลน์ล้วน",
      }
    : isSyncing
      ? {
          dot: "bg-amber-600",
          text: "text-amber-800",
          label: "กำลังซิงค์ข้อมูล...",
        }
      : isError
        ? {
            dot: "bg-red-600",
            text: "text-red-700",
            label: "ขาดการเชื่อมต่อ Cloud",
          }
        : {
            dot: "bg-emerald-600",
            text: "text-emerald-800",
            label: "ออนไลน์",
          };

  return (
    <footer
      role="status"
      aria-live="polite"
      className="flex h-8 shrink-0 select-none items-center justify-between border-t border-stone-200/90 bg-[#efede8] px-4 text-xs text-stone-700"
    >
      <div className="flex items-center gap-3 min-w-0">
        <button
          type="button"
          onClick={() => canManageSync && onOpenSyncSettings("sync")}
          disabled={!canManageSync}
          title={
            canManageSync
              ? "เปิดหน้าตั้งค่า Online Sync"
              : "สถานะการซิงค์ข้อมูล"
          }
          className={`flex items-center gap-1.5 rounded-md px-1.5 py-0.5 font-semibold transition ${
            canManageSync
              ? "cursor-pointer hover:bg-stone-200/70 focus-visible:outline-2 focus-visible:outline-amber-700"
              : "cursor-default"
          } ${statusMeta.text}`}
        >
          {isOnline ? (
            <Cloud className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          ) : (
            <CloudOff className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          )}
          <span
            className={`h-2 w-2 rounded-full shrink-0 ${statusMeta.dot}`}
            aria-hidden="true"
          />
          <span>{statusMeta.label}</span>
        </button>

        {isOnline && status.station_code && (
          <span className="rounded bg-white/80 border border-stone-300/80 px-1.5 py-0.5 font-mono-num text-[11px] font-semibold text-stone-800">
            สถานี {status.station_code}
          </span>
        )}

        {isOnline && status.pending_count > 0 && (
          <span className="rounded bg-amber-100 border border-amber-300 px-1.5 py-0.5 font-mono-num text-[11px] font-semibold text-amber-900">
            ค้างส่ง {status.pending_count} รายการ
          </span>
        )}

        {status.conflict_count > 0 && (
          <button
            type="button"
            onClick={() => canViewConflicts && onOpenSyncSettings("conflicts")}
            disabled={!canViewConflicts}
            className={`flex items-center gap-1 rounded bg-red-100 border border-red-300 px-2 py-0.5 font-mono-num text-[11px] font-semibold text-red-800 transition ${
              canViewConflicts
                ? "cursor-pointer hover:bg-red-200 focus-visible:outline-2 focus-visible:outline-red-600"
                : "cursor-default"
            }`}
          >
            <AlertTriangle className="h-3 w-3 shrink-0" aria-hidden="true" />
            <span>พบข้อขัดแย้ง {status.conflict_count} รายการ</span>
          </button>
        )}

        {isError && status.last_error && (
          <span
            className="truncate max-w-[360px] text-[11px] text-red-700"
            title={status.last_error}
          >
            {status.last_error}
          </span>
        )}
      </div>

      <div className="flex items-center gap-3 shrink-0">
        {isOnline && (
          <>
            <span className="hidden sm:inline text-[11px] text-stone-600 font-mono-num">
              ซิงค์ล่าสุด: {formatSyncTime(status.last_synced_at)}
            </span>
            {showSyncButton && (
              <button
                type="button"
                onClick={onSyncNow}
                disabled={isSyncing}
                className="flex items-center gap-1 rounded-md border border-stone-300 bg-white px-2 py-0.5 text-[11px] font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer transition focus-visible:outline-2 focus-visible:outline-amber-700"
              >
                <RefreshCw
                  className={`h-3 w-3 ${isSyncing ? "animate-spin" : ""}`}
                  aria-hidden="true"
                />
                <span>ซิงค์เดี๋ยวนี้</span>
              </button>
            )}
          </>
        )}
        {!isOnline && canManageSync && (
          <button
            type="button"
            onClick={() => onOpenSyncSettings("sync")}
            className="rounded-md border border-stone-300 bg-white px-2 py-0.5 text-[11px] font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer transition focus-visible:outline-2 focus-visible:outline-amber-700"
          >
            ตั้งค่า Online Sync
          </button>
        )}
      </div>
    </footer>
  );
}
