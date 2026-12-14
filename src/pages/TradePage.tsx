import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDownLeft,
  ArrowUpRight,
  Ban,
  Clock,
  FileText,
  Plus,
  QrCode,
  RefreshCw,
  ScanLine,
  Truck,
} from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { formatMoney, formatThaiDateTime, formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type {
  AppSettings,
  Company,
  Product,
  SessionUser,
  TransactionType,
  Warehouse,
  WeighTicket,
} from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { WeighInModal } from "../components/WeighInModal";
import { WeighOutModal } from "../components/WeighOutModal";
import { QueueSlipModal } from "../components/QueueSlipModal";
import { Spinner } from "../components/Loading";

interface Props {
  transactionType: TransactionType;
  user: SessionUser;
  settings: AppSettings;
  onOpenPdf: (ticket: WeighTicket) => void;
}

export function TradePage({ transactionType, user, settings, onOpenPdf }: Props) {
  const caps = useCapabilities();
  const isBuy = transactionType === "buy";
  const canCreate = caps.canWeigh && hasPermission(user, `${transactionType}.create`);
  const canVoid = caps.canWeigh && hasPermission(user, `${transactionType}.void`);

  const [tab, setTab] = useState<"pending" | "history">(caps.canWeigh ? "pending" : "history");
  const [loading, setLoading] = useState(true);
  const [pending, setPending] = useState<WeighTicket[]>([]);
  const [history, setHistory] = useState<WeighTicket[]>([]);
  const [statusFilter, setStatusFilter] = useState<string>("");

  const [companies, setCompanies] = useState<Company[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);

  const [showWeighIn, setShowWeighIn] = useState(false);
  const [weighOutTicket, setWeighOutTicket] = useState<WeighTicket | null>(null);
  const [queueSlipTicket, setQueueSlipTicket] = useState<WeighTicket | null>(null);
  const [queueInput, setQueueInput] = useState("");
  const [searchingQueue, setSearchingQueue] = useState(false);
  const queueInputRef = useRef<HTMLInputElement>(null);

  // Page shortcuts: F2 / Ctrl+N = New Weigh-In (Step 1), F3 / Ctrl+K = Focus Queue Scan Input
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (showWeighIn || weighOutTicket || queueSlipTicket) return;
      if (e.key === "F2" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n")) {
        if (!canCreate) return;
        e.preventDefault();
        setShowWeighIn(true);
      } else if (e.key === "F3" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k")) {
        if (!canCreate) return;
        e.preventDefault();
        queueInputRef.current?.focus();
        queueInputRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [showWeighIn, weighOutTicket, queueSlipTicket, canCreate]);

  const loadAll = async () => {
    setLoading(true);
    try {
      const [pend, hist, c, p, w] = await Promise.all([
        api.listPendingTickets(transactionType),
        api.listTickets({ transaction_type: transactionType, limit: 500 }),
        api.listCompanies(true),
        api.listProducts(true),
        api.listWarehouses(true),
      ]);
      setPending(pend);
      setHistory(hist.filter((t) => t.status !== "pending_out"));
      setCompanies(c);
      setProducts(p);
      setWarehouses(w);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    setTab("pending");
    void loadAll();
  }, [transactionType]);

  const handleLookupQueue = async () => {
    if (!canCreate) return;
    const code = queueInput.trim();
    if (!code) return;
    setSearchingQueue(true);
    try {
      const found = await api.findPendingByCode(code, transactionType);
      setQueueInput("");
      setWeighOutTicket(found);
      void swal.toastSuccess(`พบรถทะเบียน ${found.license_plate} (${found.queue_code || found.ticket_no})`);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setSearchingQueue(false);
    }
  };

  const handleVoid = async (t: WeighTicket) => {
    if (!canVoid) return;
    const isPaid = t.payment_status === "paid";
    if (isPaid) {
      const confirmed = await swal.confirm({
        title: `บิล ${t.ticket_no} ชำระเงินแล้ว!`,
        text: "การยกเลิกบิลที่จ่าย/รับเงินแล้วจะเปลี่ยนสถานะการเงินเป็น 'ยกเลิกแล้ว' และคืนยอดสต็อก คุณต้องการดำเนินการต่อหรือไม่?",
        confirmText: "ดำเนินการยกเลิกและคืนเงิน",
        danger: true,
      });
      if (!confirmed) return;
    }

    const reason = await swal.promptReason(
      isPaid
        ? `ระบุเหตุผลการยกเลิกและคืนเงิน (${t.ticket_no})`
        : `ยืนยันยกเลิกใบเสร็จ ${t.ticket_no}`,
      isPaid
        ? "ระบุเหตุผลและรายละเอียดการคืนเงิน เช่น คืนเงินสดลูกค้าแล้ว / โอนคืนแล้ว"
        : "ระบุเหตุผลการยกเลิก เช่น กรอกราคาผิด / ชั่งน้ำหนักซ้ำ"
    );
    if (!reason) return;
    try {
      await api.voidTicket(t.id, reason, isPaid);
      void swal.toastSuccess(
        isPaid
          ? `ยกเลิกใบเสร็จ ${t.ticket_no} เปลี่ยนสถานะการเงินเป็นยกเลิก และคืนยอดสต็อกแล้ว`
          : `ยกเลิกใบเสร็จ ${t.ticket_no} และคืนยอดสต็อกแล้ว`
      );
      await loadAll();
    } catch (err) {
      void swal.alertError("ยกเลิกเอกสารไม่สำเร็จ", String(err));
    }
  };

  const pendingColumns: ColumnDef<WeighTicket>[] = useMemo(
    () => [
      {
        key: "queue_code",
        header: "บัตรคิว / เลขที่",
        sortable: true,
        searchValue: (t) => `${t.queue_code} ${t.ticket_no}`,
        render: (t) => (
          <div>
            <div className="flex items-center gap-1.5">
              {t.queue_code && (
                <span className="rounded-lg bg-amber-100 border border-amber-300 px-2 py-0.5 font-mono-num text-xs font-extrabold text-amber-900">
                  {t.queue_code}
                </span>
              )}
              <span className="font-mono-num font-bold text-stone-900 text-xs">{t.ticket_no}</span>
            </div>
            <div className="text-[11px] text-stone-500 mt-0.5">{formatThaiDateTime(t.time_in)}</div>
          </div>
        ),
      },
      {
        key: "license_plate",
        header: "ทะเบียนรถ",
        sortable: true,
        render: (t) => <span className="font-bold text-stone-900">{t.license_plate}</span>,
      },
      {
        key: "company_name_snapshot",
        header: "บริษัท / คู่ค้า",
        sortable: true,
        render: (t) => <span className="text-stone-800">{t.company_name_snapshot}</span>,
      },
      {
        key: "product_name_snapshot",
        header: "สินค้า / โกดัง",
        sortable: true,
        render: (t) => (
          <div>
            <div className="font-medium text-stone-900">{t.product_name_snapshot}</div>
            <div className="text-xs text-stone-500">{t.warehouse_name_snapshot || "-"}</div>
          </div>
        ),
      },
      {
        key: "weight_in",
        header: "น้ำหนักเข้า (กก.)",
        align: "right",
        sortable: true,
        render: (t) => (
          <span className="font-mono-num font-bold text-amber-800">
            {formatWeight(t.weight_in)}
          </span>
        ),
      },
      {
        key: "actions",
        header: "ดำเนินการ (Step 2)",
        align: "right",
        render: (t) => (
          <div className="flex justify-end gap-1.5">
            <button
              onClick={() => setQueueSlipTicket(t)}
              title="พิมพ์บัตรคิว 58/80mm"
              className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-2.5 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
            >
              <QrCode className="h-3.5 w-3.5 text-amber-700" />
              บัตรคิว
            </button>
            {canCreate && (
              <button
                onClick={() => setWeighOutTicket(t)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-amber-800 shadow-2xs cursor-pointer"
              >
                <Truck className="h-3.5 w-3.5" />
                ชั่งออก / คิดเงิน
              </button>
            )}
            {canVoid && (
              <button
                onClick={() => void handleVoid(t)}
                className="inline-flex items-center gap-1 rounded-xl border border-red-200 bg-red-50 px-2.5 py-1.5 text-xs font-medium text-red-700 hover:bg-red-100 cursor-pointer"
              >
                <Ban className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        ),
      },
    ],
    [canCreate, canVoid, transactionType]
  );

  const filteredHistory = useMemo(
    () =>
      statusFilter ? history.filter((t) => t.status === statusFilter) : history,
    [history, statusFilter]
  );

  const historyColumns: ColumnDef<WeighTicket>[] = useMemo(
    () => [
      {
        key: "ticket_no",
        header: "เลขที่ / เวลาออก",
        sortable: true,
        render: (t) => (
          <div>
            <div className="font-mono-num font-bold text-stone-900">{t.ticket_no}</div>
            <div className="text-[11px] text-stone-500">
              {formatThaiDateTime(t.time_out || t.created_at)}
            </div>
          </div>
        ),
      },
      {
        key: "license_plate",
        header: "ทะเบียนรถ",
        sortable: true,
        render: (t) => <span className="font-semibold">{t.license_plate}</span>,
      },
      {
        key: "company_name_snapshot",
        header: "บริษัท / สินค้า",
        sortable: true,
        searchValue: (t) => `${t.company_name_snapshot} ${t.product_name_snapshot} ${t.warehouse_name_snapshot}`,
        render: (t) => (
          <div>
            <div className="font-medium text-stone-900">{t.company_name_snapshot}</div>
            <div className="text-xs text-stone-500">
              {t.product_name_snapshot} • {t.warehouse_name_snapshot || "-"}
            </div>
          </div>
        ),
      },
      {
        key: "remaining_weight",
        header: "นน.คงเหลือ (กก.)",
        align: "right",
        sortable: true,
        render: (t) => (
          <span className="font-mono-num font-semibold">{formatWeight(t.remaining_weight)}</span>
        ),
      },
      {
        key: "net_amount",
        header: "คงเหลือ (บาท)",
        align: "right",
        sortable: true,
        render: (t) => (
          <span className="font-mono-num font-bold text-stone-900">
            {formatMoney(t.net_amount)}
          </span>
        ),
      },
      {
        key: "status",
        header: "สถานะ",
        sortable: true,
        render: (t) =>
          t.status === "completed" ? (
            <span className="rounded-full bg-emerald-100 px-2.5 py-0.5 text-xs font-semibold text-emerald-800">
              สำเร็จ
            </span>
          ) : (
            <div>
              <span className="rounded-full bg-red-100 px-2.5 py-0.5 text-xs font-semibold text-red-700">
                ยกเลิก
              </span>
              {t.void_reason && (
                <div className="text-[11px] text-red-600 mt-0.5 max-w-[160px] truncate">
                  {t.void_reason}
                </div>
              )}
            </div>
          ),
      },
      {
        key: "actions",
        header: "จัดการ",
        align: "right",
        render: (t) => (
          <div className="flex justify-end gap-1.5">
            <button
              onClick={() => onOpenPdf(t)}
              className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
            >
              <FileText className="h-3.5 w-3.5 text-amber-700" />
              ใบเสร็จ PDF
            </button>
            {canVoid && t.status !== "voided" && (
              <button
                onClick={() => void handleVoid(t)}
                className="inline-flex items-center gap-1 rounded-xl border border-red-200 bg-red-50 px-2.5 py-1.5 text-xs font-medium text-red-700 hover:bg-red-100 cursor-pointer"
              >
                <Ban className="h-3.5 w-3.5" />
                ยกเลิก
              </button>
            )}
          </div>
        ),
      },
    ],
    [canVoid, transactionType, onOpenPdf]
  );

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div
            className={`flex h-11 w-11 items-center justify-center rounded-2xl ${
              isBuy ? "bg-emerald-100 text-emerald-800" : "bg-blue-100 text-blue-800"
            }`}
          >
            {isBuy ? <ArrowDownLeft className="h-6 w-6" /> : <ArrowUpRight className="h-6 w-6" />}
          </div>
          <div>
            <h1 className="text-2xl font-bold text-stone-900">
              {isBuy ? "รับซื้อข้าวเข้าโรงสี (BUY)" : "ขายสินค้าออกจากโรงสี (SELL)"}
            </h1>
            <p className="text-sm text-stone-500">
              ขั้นตอนที่ 1 บันทึกรถเข้าชั่ง → ขั้นตอนที่ 2 กดชั่งออกเพื่อคำนวณเงินและออกใบเสร็จ PDF
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={() => void loadAll()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-medium text-stone-700 hover:bg-stone-50 cursor-pointer"
          >
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            รีเฟรช
          </button>
          {canCreate && (
            <button
              onClick={() => setShowWeighIn(true)}
              title="รับรถเข้าชั่ง (F2 หรือ Ctrl+N)"
              className={`inline-flex items-center gap-2 rounded-xl px-4 py-2 text-sm font-bold text-white shadow-xs cursor-pointer ${
                isBuy ? "bg-emerald-700 hover:bg-emerald-800" : "bg-blue-700 hover:bg-blue-800"
              }`}
            >
              <Plus className="h-4 w-4" />
              รับรถเข้าชั่ง (Step 1)
              <kbd className="rounded bg-black/20 px-1.5 py-0.5 text-[10px] font-mono-num">
                F2
              </kbd>
            </button>
          )}
        </div>
      </div>

      {canCreate && (
        <div className="rounded-2xl border border-amber-200/90 bg-white p-3.5 shadow-xs flex flex-wrap items-center gap-3">
          <div className="flex items-center gap-2 text-xs font-bold text-amber-900">
            <ScanLine className="h-4 w-4 text-amber-700" />
            เรียกรถชั่งออกด้วยรหัสบัตรคิว:
          </div>
          <div className="flex flex-1 min-w-[240px] max-w-md items-center gap-2">
            <input
              ref={queueInputRef}
              type="text"
              value={queueInput}
              onChange={(e) => setQueueInput(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && void handleLookupQueue()}
              placeholder="สแกน QR หรือพิมพ์รหัส เช่น Q001, 1, หรือทะเบียนรถ แล้วกด Enter (F3)"
              className="w-full rounded-xl border border-stone-300 bg-stone-50/70 px-3.5 py-1.5 text-sm font-mono-num focus:border-amber-600 focus:bg-white focus:outline-none"
            />
            <button
              type="button"
              disabled={searchingQueue || !queueInput.trim()}
              onClick={() => void handleLookupQueue()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-stone-900 px-4 py-1.5 text-xs font-semibold text-white hover:bg-stone-800 disabled:opacity-40 cursor-pointer shrink-0"
            >
              {searchingQueue ? <Spinner className="h-3.5 w-3.5" /> : <Truck className="h-3.5 w-3.5" />}
              ดึงข้อมูลชั่งออก
            </button>
          </div>
        </div>
      )}

      <div className="inline-flex rounded-xl bg-stone-200/80 p-1">
        <button
          onClick={() => setTab("pending")}
          className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition cursor-pointer ${
            tab === "pending"
              ? "bg-white text-stone-900 shadow-2xs"
              : "text-stone-600 hover:text-stone-900"
          }`}
        >
          <Clock className="h-4 w-4 text-amber-700" />
          รถค้างชั่ง (รอชั่งออก)
          <span className="rounded-full bg-amber-700 px-2 py-0.5 text-xs text-white">
            {pending.length}
          </span>
        </button>
        <button
          onClick={() => setTab("history")}
          className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition cursor-pointer ${
            tab === "history"
              ? "bg-white text-stone-900 shadow-2xs"
              : "text-stone-600 hover:text-stone-900"
          }`}
        >
          <FileText className="h-4 w-4" />
          รายการสำเร็จ / ยกเลิกแล้ว ({history.length})
        </button>
      </div>

      {tab === "pending" ? (
        <DataTable
          data={pending}
          columns={pendingColumns}
          rowKey={(t) => t.id}
          loading={loading}
          searchPlaceholder="ค้นหาเลขที่, ทะเบียนรถ, บริษัท, สินค้า..."
          emptyText="ไม่มีรถค้างชั่งในขณะนี้ — กดปุ่ม 'รับรถเข้าชั่ง (Step 1)' ด้านบนเพื่อเริ่มรายการใหม่"
        />
      ) : (
        <DataTable
          data={filteredHistory}
          columns={historyColumns}
          rowKey={(t) => t.id}
          loading={loading}
          searchPlaceholder="ค้นหาเลขที่, ทะเบียนรถ, บริษัท, สินค้า..."
          emptyText="ยังไม่มีประวัติรายการที่สำเร็จ"
          rowClassName={(t) =>
            t.status === "voided"
              ? "bg-red-50/40 text-stone-400"
              : "hover:bg-amber-50/35 transition-colors"
          }
          filterSlot={
            <select
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
              className="rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium"
            >
              <option value="">ทุกสถานะ</option>
              <option value="completed">เฉพาะสำเร็จ</option>
              <option value="voided">เฉพาะยกเลิกแล้ว</option>
            </select>
          }
        />
      )}

      {showWeighIn && (
        <WeighInModal
          open={showWeighIn}
          transactionType={transactionType}
          companies={companies}
          products={products}
          warehouses={warehouses}
          onClose={() => setShowWeighIn(false)}
          onSaved={(saved) => {
            void loadAll();
            if (settings.auto_open_queue_slip) {
              setQueueSlipTicket(saved);
            }
          }}
        />
      )}

      {queueSlipTicket && (
        <QueueSlipModal
          ticket={queueSlipTicket}
          settings={settings}
          onClose={() => setQueueSlipTicket(null)}
        />
      )}

      {canCreate && weighOutTicket && (
        <WeighOutModal
          ticket={weighOutTicket}
          settings={settings}
          onClose={() => setWeighOutTicket(null)}
          onCompleted={(completed) => {
            setWeighOutTicket(null);
            void loadAll();
            onOpenPdf(completed);
          }}
        />
      )}
    </div>
  );
}
