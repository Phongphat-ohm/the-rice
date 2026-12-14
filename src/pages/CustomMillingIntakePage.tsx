import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  Ban,
  PackageCheck,
  Plus,
  Printer,
  QrCode,
  RefreshCw,
  ScanLine,
  Tag,
} from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { formatMoney, formatThaiDateTime, formatWeight } from "../lib/format";
import { CUSTOM_MILLING_PERMISSIONS, hasPermission } from "../lib/permissions";
import { swal } from "../lib/swal";
import { useBarcodeScanner } from "../hooks/useBarcodeScanner";
import type {
  AppSettings,
  CmOrder,
  CmOrderStatus,
  Product,
  SessionUser,
} from "../types/models";
import { CustomMillingIntakeModal } from "../components/CustomMillingIntakeModal";
import { CustomMillingPickupModal } from "../components/CustomMillingPickupModal";
import { CustomMillingPrintModal } from "../components/CustomMillingPrintModal";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Spinner } from "../components/Loading";

interface Props {
  user: SessionUser;
  settings: AppSettings;
  syncRefreshTick?: number;
}

const STATUS_META: Record<CmOrderStatus, { label: string; className: string }> = {
  queued: {
    label: "รอสีข้าว",
    className: "border-stone-300 bg-stone-100 text-stone-800",
  },
  milling: {
    label: "กำลังสี",
    className: "border-amber-300 bg-amber-50 text-amber-900",
  },
  ready: {
    label: "พร้อมรับข้าว",
    className: "border-emerald-300 bg-emerald-50 text-emerald-900",
  },
  partial_pickup: {
    label: "รับบางส่วนแล้ว",
    className: "border-sky-300 bg-sky-50 text-sky-900",
  },
  picked_up: {
    label: "รับข้าวครบแล้ว",
    className: "border-emerald-200 bg-emerald-100/70 text-emerald-900",
  },
  voided: {
    label: "ยกเลิกแล้ว",
    className: "border-red-200 bg-red-50 text-red-800",
  },
};

type RowAction = "slip" | "tags" | "pickup" | "void";

export function CustomMillingIntakePage({ user, settings, syncRefreshTick = 0 }: Props) {
  const caps = useCapabilities();
  const canIntake =
    hasPermission(user, CUSTOM_MILLING_PERMISSIONS.INTAKE) && caps.canWriteCustomMilling;
  const canPickup =
    hasPermission(user, CUSTOM_MILLING_PERMISSIONS.PICKUP) && caps.canWriteCustomMilling;
  const canVoid =
    hasPermission(user, CUSTOM_MILLING_PERMISSIONS.VOID) && caps.canWriteCustomMilling;

  // Queue & master data state
  const [orders, setOrders] = useState<CmOrder[]>([]);
  const [loading, setLoading] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [statusFilter, setStatusFilter] = useState<string>("all");
  const [paddyProducts, setPaddyProducts] = useState<Product[]>([]);

  // Quick QR / Queue code lookup bar
  const [lookupCode, setLookupCode] = useState("");
  const [searchingCode, setSearchingCode] = useState(false);
  const lookupInputRef = useRef<HTMLInputElement>(null);

  // Row-level loading indicator
  const [busyAction, setBusyAction] = useState<{
    orderId: number;
    action: RowAction;
  } | null>(null);

  // Modals
  const [intakeOpen, setIntakeOpen] = useState(false);
  const [pickupOrder, setPickupOrder] = useState<CmOrder | null>(null);
  const [printState, setPrintState] = useState<{
    order: CmOrder;
    doc: "slip" | "tags";
  } | null>(null);

  const loadOrders = useCallback(async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const list = await api.listCmOrders({
        status: statusFilter === "all" ? null : statusFilter,
        limit: 200,
      });
      setOrders(list);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "โหลดคิวฝากสีข้าวไม่สำเร็จ";
      setErrorMsg(msg);
      swal.toastError(msg);
    } finally {
      setLoading(false);
    }
  }, [statusFilter]);

  useEffect(() => {
    void loadOrders();
  }, [loadOrders, syncRefreshTick]);

  useEffect(() => {
    void api
      .listProducts(true)
      .then((list) => setPaddyProducts(list.filter((p) => p.category === "paddy")))
      .catch(() => {});
  }, []);

  const anyModalOpen = intakeOpen || Boolean(pickupOrder) || Boolean(printState);

  // Page keyboard shortcuts: F2 / Ctrl+N = New Intake Modal, F3 / Ctrl+K = Focus QR Lookup
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (anyModalOpen) return;
      if (e.key === "F2" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n")) {
        if (!canIntake) return;
        e.preventDefault();
        setIntakeOpen(true);
      } else if (e.key === "F3" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k")) {
        if (!canPickup) return;
        e.preventDefault();
        lookupInputRef.current?.focus();
        lookupInputRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [anyModalOpen, canIntake, canPickup]);

  const handleOpenPickupByCode = useCallback(async (code: string) => {
    const order = await api.getCmOrderByQr(code);
    setPickupOrder(order);
    return {
      status: "success" as const,
      message: `พบใบฝาก คิว ${order.queue_code || order.order_no} (${order.customer_name})`,
    };
  }, []);

  const handleLookupSubmit = async () => {
    const trimmed = lookupCode.trim();
    if (!trimmed || searchingCode) return;
    setSearchingCode(true);
    try {
      const res = await handleOpenPickupByCode(trimmed);
      setLookupCode("");
      swal.toastSuccess(res.message);
    } catch (err) {
      swal.toastError(err instanceof Error ? err.message : "ไม่พบใบฝากสีจากรหัสที่ระบุ");
    } finally {
      setSearchingCode(false);
    }
  };

  // Allow direct USB scanner on the queue screen when no modal is active
  useBarcodeScanner({
    enabled: canPickup && !anyModalOpen,
    onScan: (code) => {
      void handleOpenPickupByCode(code).catch((err) => {
        swal.toastError(err instanceof Error ? err.message : "ไม่พบใบฝากสีจากรหัสที่สแกน");
      });
    },
  });

  const handleOpenPrint = useCallback(async (row: CmOrder, doc: "slip" | "tags") => {
    setBusyAction({ orderId: row.id, action: doc });
    try {
      const full = await api.getCmOrder(row.id);
      setPrintState({ order: full, doc });
    } catch (err) {
      swal.toastError(err instanceof Error ? err.message : "โหลดรายละเอียดใบฝากไม่สำเร็จ");
    } finally {
      setBusyAction(null);
    }
  }, []);

  const handleOpenPickupRow = useCallback(async (row: CmOrder) => {
    setBusyAction({ orderId: row.id, action: "pickup" });
    try {
      const full = await api.getCmOrder(row.id);
      setPickupOrder(full);
    } catch (err) {
      swal.toastError(err instanceof Error ? err.message : "โหลดข้อมูลใบฝากไม่สำเร็จ");
    } finally {
      setBusyAction(null);
    }
  }, []);

  const handleVoidOrder = useCallback(
    async (row: CmOrder) => {
      const reason = await swal.promptReason(
        `ยกเลิกใบฝากสี คิว ${row.queue_code || row.order_no}`,
        "ระบุเหตุผลการยกเลิก (สต๊อกฝากสีจะถูกตีกลับอัตโนมัติ)"
      );
      if (!reason) return;
      setBusyAction({ orderId: row.id, action: "void" });
      try {
        await api.voidCmOrder(row.id, reason);
        swal.toastSuccess("ยกเลิกใบฝากสีและคืนยอดสต๊อกเรียบร้อยแล้ว");
        await loadOrders();
      } catch (err) {
        swal.alertError("ยกเลิกไม่สำเร็จ", err instanceof Error ? err.message : String(err));
      } finally {
        setBusyAction(null);
      }
    },
    [loadOrders]
  );

  // Summary counters
  const stats = useMemo(() => {
    let queued = 0;
    let milling = 0;
    let ready = 0;
    for (const o of orders) {
      if (o.status === "queued") queued++;
      else if (o.status === "milling") milling++;
      else if (o.status === "ready" || o.status === "partial_pickup") ready++;
    }
    return { queued, milling, ready };
  }, [orders]);

  const showKpiSkeleton = loading && orders.length === 0;

  const columns: ColumnDef<CmOrder>[] = useMemo(
    () => [
      {
        key: "queue_code",
        header: "คิว / เลขใบฝาก",
        sortable: true,
        sortValue: (r) => r.created_at,
        searchValue: (r) => `${r.queue_code} ${r.order_no}`,
        render: (r) => (
          <div>
            <div className="font-mono-num text-sm font-bold text-amber-800">
              {r.queue_code || "-"}
            </div>
            <div className="font-mono-num text-[11px] text-stone-500">{r.order_no}</div>
          </div>
        ),
      },
      {
        key: "customer_name",
        header: "ลูกค้า",
        sortable: true,
        sortValue: (r) => r.customer_name,
        searchValue: (r) => `${r.customer_name} ${r.customer_phone}`,
        render: (r) => (
          <div>
            <div className="font-medium text-stone-900">{r.customer_name}</div>
            {r.customer_phone && (
              <div className="font-mono-num text-xs text-stone-500">{r.customer_phone}</div>
            )}
          </div>
        ),
      },
      {
        key: "rice_variety",
        header: "พันธุ์ข้าว",
        sortable: true,
        sortValue: (r) => r.rice_variety,
        render: (r) => <span className="text-stone-800">{r.rice_variety}</span>,
      },
      {
        key: "paddy_bags",
        header: "ถุง / ข้าวเปลือก",
        align: "right",
        sortable: true,
        sortValue: (r) => r.paddy_bags,
        className: "font-mono-num",
        render: (r) => (
          <div>
            <div className="font-semibold text-stone-900">{r.paddy_bags} ถุง</div>
            <div className="text-xs text-stone-500">
              {r.paddy_weight_kg != null && r.paddy_weight_kg > 0
                ? `${formatWeight(r.paddy_weight_kg)} กก.`
                : "ไม่ระบุ นน."}
            </div>
          </div>
        ),
      },
      {
        key: "milled_rice_kg",
        header: "ข้าวสาร / คงเหลือ",
        align: "right",
        sortable: true,
        sortValue: (r) => r.milled_rice_kg,
        className: "font-mono-num",
        render: (r) =>
          r.milled_rice_kg > 0 ? (
            <div>
              <div className="font-semibold text-stone-900">
                {formatWeight(r.milled_rice_kg)} กก.
              </div>
              {r.remaining_pickup_kg > 0 && (
                <div className="text-xs font-medium text-amber-800">
                  รอรับ {formatWeight(r.remaining_pickup_kg)} กก.
                </div>
              )}
            </div>
          ) : (
            <span className="text-stone-400">-</span>
          ),
      },
      {
        key: "service_fee",
        header: "ค่าบริการ",
        align: "right",
        sortable: true,
        sortValue: (r) => r.service_fee,
        className: "font-mono-num",
        render: (r) =>
          r.fee_mode === "byproduct_exchange" ? (
            <span className="text-xs font-medium text-stone-600">ฟรี (เก็บผลพลอยได้)</span>
          ) : (
            <div>
              <div className="font-semibold text-stone-900">{formatMoney(r.service_fee)} ฿</div>
              <div className="text-[11px] text-stone-500">
                {r.payment_status === "paid" ? "ชำระแล้ว" : "ยังไม่ชำระ"}
              </div>
            </div>
          ),
      },
      {
        key: "status",
        header: "สถานะ",
        sortable: true,
        sortValue: (r) => r.status,
        render: (r) => {
          const meta = STATUS_META[r.status] ?? STATUS_META.queued;
          return (
            <span
              className={`inline-flex items-center rounded-md border px-2 py-0.5 text-xs font-semibold ${meta.className}`}
            >
              {meta.label}
            </span>
          );
        },
      },
      {
        key: "created_at",
        header: "เวลารับฝาก",
        sortable: true,
        sortValue: (r) => r.created_at,
        render: (r) => (
          <span className="text-xs text-stone-600">{formatThaiDateTime(r.created_at)}</span>
        ),
      },
      {
        key: "actions",
        header: "จัดการ",
        align: "right",
        render: (r) => {
          const isRowBusy = busyAction?.orderId === r.id;
          return (
            <div className="flex items-center justify-end gap-1.5">
              <button
                type="button"
                disabled={isRowBusy}
                onClick={() => void handleOpenPrint(r, "slip")}
                title="พิมพ์ใบรับฝาก (QR)"
                aria-label={`พิมพ์ใบรับฝาก ${r.queue_code}`}
                className="inline-flex h-9 w-9 items-center justify-center rounded-lg border border-stone-200 bg-white text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer"
              >
                {isRowBusy && busyAction.action === "slip" ? (
                  <Spinner className="h-3.5 w-3.5" />
                ) : (
                  <Printer className="h-4 w-4" aria-hidden="true" />
                )}
              </button>
              <button
                type="button"
                disabled={isRowBusy}
                onClick={() => void handleOpenPrint(r, "tags")}
                title="พิมพ์ Tag รายถุง"
                aria-label={`พิมพ์ Tag ถุง ${r.queue_code}`}
                className="inline-flex h-9 w-9 items-center justify-center rounded-lg border border-stone-200 bg-white text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer"
              >
                {isRowBusy && busyAction.action === "tags" ? (
                  <Spinner className="h-3.5 w-3.5" />
                ) : (
                  <Tag className="h-4 w-4" aria-hidden="true" />
                )}
              </button>
              {canPickup && (r.status === "ready" || r.status === "partial_pickup") && (
                <button
                  type="button"
                  disabled={isRowBusy}
                  onClick={() => void handleOpenPickupRow(r)}
                  className="inline-flex h-9 items-center gap-1 rounded-lg bg-emerald-700 px-2.5 text-xs font-semibold text-white hover:bg-emerald-800 disabled:opacity-50 cursor-pointer"
                >
                  {isRowBusy && busyAction.action === "pickup" ? (
                    <Spinner className="h-3.5 w-3.5" />
                  ) : (
                    <PackageCheck className="h-3.5 w-3.5" aria-hidden="true" />
                  )}
                  ส่งมอบ
                </button>
              )}
              {canVoid && r.status !== "voided" && (
                <button
                  type="button"
                  disabled={isRowBusy}
                  onClick={() => void handleVoidOrder(r)}
                  title="ยกเลิกใบฝากสี"
                  aria-label={`ยกเลิกใบฝาก ${r.queue_code}`}
                  className="inline-flex h-9 w-9 items-center justify-center rounded-lg border border-red-200 bg-red-50 text-red-700 hover:bg-red-100 disabled:opacity-50 cursor-pointer"
                >
                  {isRowBusy && busyAction.action === "void" ? (
                    <Spinner className="h-3.5 w-3.5" />
                  ) : (
                    <Ban className="h-4 w-4" aria-hidden="true" />
                  )}
                </button>
              )}
            </div>
          );
        },
      },
    ],
    [busyAction, canPickup, canVoid, handleOpenPickupRow, handleOpenPrint, handleVoidOrder]
  );

  return (
    <div className="space-y-5">
      {/* Page Header (aligned with TradePage & MillingPage) */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-amber-100 text-amber-800">
            <QrCode className="h-6 w-6" aria-hidden="true" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-stone-900">รับฝากสีข้าวและจัดการคิว</h1>
            <p className="text-xs text-stone-500 mt-0.5">
              ออกใบรับฝากพร้อม QR และ Tag รายถุง ติดตามสถานะคิว และสแกนส่งมอบข้าวสารคืนลูกค้า
            </p>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void loadOrders()}
            disabled={loading}
            className="inline-flex min-h-[40px] items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-60 cursor-pointer transition"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
              aria-hidden="true"
            />
            รีเฟรช
          </button>
          {canIntake && (
            <button
              type="button"
              onClick={() => setIntakeOpen(true)}
              title="รับฝากสีข้าวใหม่ (F2 หรือ Ctrl+N)"
              className="inline-flex min-h-[40px] items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-bold text-white shadow-xs hover:bg-amber-800 cursor-pointer transition"
            >
              <Plus className="h-4 w-4" aria-hidden="true" />
              รับฝากสีข้าวใหม่
              <kbd className="rounded bg-black/20 px-1.5 py-0.5 text-[10px] font-mono-num">
                F2
              </kbd>
            </button>
          )}
        </div>
      </div>

      {/* Live Queue Status Counters with Skeleton Loading */}
      <div className="grid grid-cols-3 gap-3">
        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
          <div className="text-xs font-semibold text-stone-500">คิวรอสีข้าว</div>
          {showKpiSkeleton ? (
            <div className="mt-2 h-7 w-16 animate-pulse rounded-md bg-stone-200" />
          ) : (
            <div className="mt-1 font-mono-num text-2xl font-bold text-stone-900">
              {stats.queued}
            </div>
          )}
        </div>
        <div className="rounded-2xl border border-amber-200 bg-amber-50/70 p-4 shadow-2xs">
          <div className="text-xs font-semibold text-amber-800">กำลังสีข้าว</div>
          {showKpiSkeleton ? (
            <div className="mt-2 h-7 w-16 animate-pulse rounded-md bg-amber-200/80" />
          ) : (
            <div className="mt-1 font-mono-num text-2xl font-bold text-amber-900">
              {stats.milling}
            </div>
          )}
        </div>
        <div className="rounded-2xl border border-emerald-200 bg-emerald-50/70 p-4 shadow-2xs">
          <div className="text-xs font-semibold text-emerald-800">พร้อมรับข้าวคืน</div>
          {showKpiSkeleton ? (
            <div className="mt-2 h-7 w-16 animate-pulse rounded-md bg-emerald-200/80" />
          ) : (
            <div className="mt-1 font-mono-num text-2xl font-bold text-emerald-900">
              {stats.ready}
            </div>
          )}
        </div>
      </div>

      {/* Quick QR / Queue Code Lookup Bar (matches TradePage scan bar) */}
      {canPickup && (
        <div className="flex flex-wrap items-center gap-3 rounded-2xl border border-amber-200/90 bg-white p-3.5 shadow-2xs">
          <div className="flex items-center gap-2 text-xs font-bold text-amber-900">
            <ScanLine className="h-4 w-4 text-amber-700" aria-hidden="true" />
            ส่งมอบข้าวสารคืนด้วย QR / เลขใบฝาก:
          </div>
          <div className="flex flex-1 min-w-[240px] max-w-lg items-center gap-2">
            <input
              ref={lookupInputRef}
              type="text"
              value={lookupCode}
              onChange={(e) => setLookupCode(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleLookupSubmit();
              }}
              placeholder="สแกน USB หรือพิมพ์เลขคิว / เลขใบฝาก แล้วกด Enter (F3)"
              className="h-9 w-full rounded-xl border border-stone-300 bg-stone-50/70 px-3.5 text-sm font-mono-num focus:border-amber-600 focus:bg-white focus:outline-none"
            />
            <button
              type="button"
              disabled={searchingCode || !lookupCode.trim()}
              onClick={() => void handleLookupSubmit()}
              className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-xl bg-stone-900 px-3.5 text-xs font-semibold text-white hover:bg-stone-800 disabled:opacity-40 cursor-pointer"
            >
              {searchingCode ? (
                <Spinner className="h-3.5 w-3.5" />
              ) : (
                <PackageCheck className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              เปิดส่งมอบ
            </button>
          </div>
        </div>
      )}

      {/* Error State Banner */}
      {errorMsg && (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-800"
        >
          <span className="inline-flex items-center gap-2">
            <AlertCircle className="h-4 w-4 shrink-0" aria-hidden="true" />
            {errorMsg}
          </span>
          <button
            type="button"
            onClick={() => void loadOrders()}
            className="rounded-lg border border-red-300 bg-white px-3 py-1 text-xs font-semibold text-red-800 hover:bg-red-100 cursor-pointer"
          >
            ลองใหม่
          </button>
        </div>
      )}

      {/* Queue DataTable */}
      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-2xs">
        <DataTable
          data={orders}
          columns={columns}
          rowKey={(r) => r.id}
          loading={loading}
          searchable
          searchPlaceholder="ค้นหาเลขคิว, เลขใบฝาก, ชื่อลูกค้า, เบอร์โทร..."
          emptyText="ยังไม่มีรายการรับฝากสีข้าว"
          filterSlot={
            <select
              aria-label="กรองตามสถานะใบฝากสี"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
              className="min-h-[38px] rounded-lg border border-stone-300 bg-white px-3 text-xs font-semibold text-stone-800 cursor-pointer"
            >
              <option value="all">ทุกสถานะ</option>
              <option value="queued">รอสีข้าว</option>
              <option value="milling">กำลังสี</option>
              <option value="ready">พร้อมรับข้าว</option>
              <option value="partial_pickup">รับบางส่วนแล้ว</option>
              <option value="picked_up">รับข้าวครบแล้ว</option>
              <option value="voided">ยกเลิกแล้ว</option>
            </select>
          }
        />
      </section>

      {/* Modals */}
      <CustomMillingIntakeModal
        open={intakeOpen}
        settings={settings}
        paddyProducts={paddyProducts}
        onClose={() => setIntakeOpen(false)}
        onCreated={(created) => {
          setIntakeOpen(false);
          void loadOrders();
          setPrintState({ order: created, doc: "slip" });
        }}
      />

      <CustomMillingPickupModal
        order={pickupOrder}
        onClose={() => setPickupOrder(null)}
        onCompleted={() => {
          setPickupOrder(null);
          void loadOrders();
        }}
      />

      <CustomMillingPrintModal
        order={printState?.order ?? null}
        settings={settings}
        initialDoc={printState?.doc ?? "slip"}
        onClose={() => setPrintState(null)}
      />
    </div>
  );
}
