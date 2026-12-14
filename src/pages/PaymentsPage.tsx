import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDownLeft,
  ArrowUpRight,
  Banknote,
  CheckCircle2,
  Clock,
  FileText,
  RefreshCw,
  ScanLine,
} from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { formatMoney, formatThaiDateTime, formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type { SessionUser, WeighTicket } from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Loading";

interface Props {
  user: SessionUser;
  refreshSignal?: number;
  onOpenPdf: (ticket: WeighTicket, justPaid?: boolean) => void;
}

function methodLabel(m: string) {
  if (m === "transfer") return "โอนเงินธนาคาร";
  if (m === "cheque") return "เช็ค";
  return "เงินสด";
}

export function PaymentsPage({ user, refreshSignal = 0, onOpenPdf }: Props) {
  const caps = useCapabilities();
  const canPay = caps.canWritePayments && hasPermission(user, "payments.pay");
  const [tab, setTab] = useState<"unpaid" | "paid">("unpaid");
  const [typeFilter, setTypeFilter] = useState<"" | "buy" | "sell">("");
  const [loading, setLoading] = useState(true);
  const [tickets, setTickets] = useState<WeighTicket[]>([]);

  const [codeInput, setCodeInput] = useState("");
  const [searching, setSearching] = useState(false);
  const codeInputRef = useRef<HTMLInputElement>(null);

  const [payingTicket, setPayingTicket] = useState<WeighTicket | null>(null);
  const [payMethod, setPayMethod] = useState<"cash" | "transfer" | "cheque">("cash");
  const [payRef, setPayRef] = useState("");
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (payingTicket) return;
      if (e.key === "F3" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k")) {
        e.preventDefault();
        codeInputRef.current?.focus();
        codeInputRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [payingTicket]);

  const loadTickets = async () => {
    setLoading(true);
    try {
      const list = await api.listTickets({ status: "completed", limit: 1000 });
      setTickets(list);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadTickets();
  }, [refreshSignal]);

  const unpaidList = useMemo(
    () =>
      tickets.filter(
        (t) =>
          t.status === "completed" &&
          t.payment_status === "unpaid" &&
          (!typeFilter || t.transaction_type === typeFilter)
      ),
    [tickets, typeFilter]
  );

  const paidList = useMemo(
    () =>
      tickets.filter(
        (t) =>
          t.status === "completed" &&
          t.payment_status === "paid" &&
          (!typeFilter || t.transaction_type === typeFilter)
      ),
    [tickets, typeFilter]
  );

  const kpi = useMemo(() => {
    let unpaidBuyAmt = 0;
    let unpaidBuyCnt = 0;
    let unpaidSellAmt = 0;
    let unpaidSellCnt = 0;
    let paidAmt = 0;
    let paidCnt = 0;

    for (const t of tickets) {
      if (t.status !== "completed" || t.payment_status === "voided") {
        continue;
      }
      if (t.payment_status === "paid") {
        paidAmt += t.net_amount;
        paidCnt += 1;
      } else if (t.transaction_type === "buy") {
        unpaidBuyAmt += t.net_amount;
        unpaidBuyCnt += 1;
      } else {
        unpaidSellAmt += t.net_amount;
        unpaidSellCnt += 1;
      }
    }
    return {
      unpaidBuyAmt,
      unpaidBuyCnt,
      unpaidSellAmt,
      unpaidSellCnt,
      paidAmt,
      paidCnt,
    };
  }, [tickets]);

  const openPayModal = (t: WeighTicket) => {
    setPayingTicket(t);
    setPayMethod("cash");
    setPayRef("");
  };

  const handleLookupByCode = async () => {
    const code = codeInput.trim();
    if (!code) return;
    setSearching(true);
    try {
      const found = await api.findCompletedByCode(code);
      setCodeInput("");
      if (found.payment_status === "paid" || !canPay) {
        if (found.payment_status === "paid") {
          void swal.toastInfo(
            `บิล ${found.ticket_no} ${
              found.transaction_type === "buy" ? "จ่ายเงินแล้ว" : "รับเงินแล้ว"
            } — เปิดใบเสร็จ PDF`
          );
        }
        onOpenPdf(found, false);
      } else {
        openPayModal(found);
      }
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setSearching(false);
    }
  };

  const handleConfirmPayment = async () => {
    if (!canPay || !payingTicket) return;
    setSubmitting(true);
    try {
      const updated = await api.markTicketPaid({
        ticket_id: payingTicket.id,
        payment_method: payMethod,
        payment_reference: payRef,
      });
      setPayingTicket(null);
      void loadTickets();
      void swal.toastSuccess(
        updated.transaction_type === "buy"
          ? `จ่ายเงินบิล ${updated.ticket_no} เรียบร้อยแล้ว`
          : `รับเงินบิล ${updated.ticket_no} เรียบร้อยแล้ว`
      );
      onOpenPdf(updated, true);
    } catch (err) {
      void swal.alertError("ไม่สามารถบันทึกการชำระเงินได้", String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const unpaidColumns: ColumnDef<WeighTicket>[] = [
    {
      key: "ticket_no",
      header: "รหัสบิล / เวลาออก",
      sortable: true,
      searchValue: (t) => `${t.ticket_no} ${t.queue_code}`,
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
      key: "transaction_type",
      header: "ประเภท",
      sortable: true,
      render: (t) => (
        <span
          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            t.transaction_type === "buy"
              ? "bg-red-100 text-red-800"
              : "bg-emerald-100 text-emerald-800"
          }`}
        >
          {t.transaction_type === "buy" ? (
            <>
              <ArrowDownLeft className="h-3 w-3" />
              รอจ่ายเงิน (รับซื้อ)
            </>
          ) : (
            <>
              <ArrowUpRight className="h-3 w-3" />
              รอรับเงิน (ขายออก)
            </>
          )}
        </span>
      ),
    },
    {
      key: "license_plate",
      header: "ทะเบียนรถ",
      sortable: true,
      render: (t) => <span className="font-semibold text-stone-900">{t.license_plate}</span>,
    },
    {
      key: "company_name_snapshot",
      header: "บริษัท / สินค้า",
      sortable: true,
      searchValue: (t) =>
        `${t.company_code} ${t.company_name_snapshot} ${t.product_code} ${t.product_name_snapshot}`,
      render: (t) => (
        <div>
          <div className="font-medium text-stone-900">
            {t.company_code ? `${t.company_code} - ` : ""}
            {t.company_name_snapshot}
          </div>
          <div className="text-xs text-stone-500">
            {t.product_code ? `${t.product_code} - ` : ""}
            {t.product_name_snapshot} ({formatWeight(t.remaining_weight)} กก.)
          </div>
        </div>
      ),
    },
    {
      key: "net_amount",
      header: "ยอดคงเหลือ (บาท)",
      align: "right",
      sortable: true,
      render: (t) => (
        <span className="font-mono-num text-base font-extrabold text-stone-900">
          {formatMoney(t.net_amount)}
        </span>
      ),
    },
    {
      key: "actions",
      header: "ดำเนินการ",
      align: "right",
      render: (t) => (
        <div className="flex justify-end gap-1.5">
          {canPay && (
            <button
              onClick={() => openPayModal(t)}
              className={`inline-flex items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-bold text-white shadow-2xs cursor-pointer ${
                t.transaction_type === "buy"
                  ? "bg-red-700 hover:bg-red-800"
                  : "bg-emerald-700 hover:bg-emerald-800"
              }`}
            >
              <Banknote className="h-3.5 w-3.5" />
              {t.transaction_type === "buy" ? "จ่ายเงิน" : "รับเงิน"}
            </button>
          )}
          <button
            onClick={() => onOpenPdf(t, false)}
            className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-2.5 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
          >
            <FileText className="h-3.5 w-3.5 text-amber-700" />
            PDF
          </button>
        </div>
      ),
    },
  ];

  const paidColumns: ColumnDef<WeighTicket>[] = [
    {
      key: "ticket_no",
      header: "รหัสบิล / เวลาชำระ",
      sortable: true,
      render: (t) => (
        <div>
          <div className="font-mono-num font-bold text-stone-900">{t.ticket_no}</div>
          <div className="text-[11px] text-stone-500">{formatThaiDateTime(t.paid_at)}</div>
        </div>
      ),
    },
    {
      key: "transaction_type",
      header: "สถานะการเงิน",
      sortable: true,
      render: (t) => (
        <span
          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-bold ${
            t.transaction_type === "buy"
              ? "bg-red-100 text-red-800"
              : "bg-emerald-100 text-emerald-800"
          }`}
        >
          <CheckCircle2 className="h-3 w-3" />
          {t.transaction_type === "buy" ? "จ่ายเงินแล้ว" : "รับเงินแล้ว"}
        </span>
      ),
    },
    {
      key: "company_name_snapshot",
      header: "บริษัท / สินค้า",
      sortable: true,
      render: (t) => (
        <div>
          <div className="font-medium text-stone-900">
            {t.company_code ? `${t.company_code} - ` : ""}
            {t.company_name_snapshot}
          </div>
          <div className="text-xs text-stone-500">
            {t.license_plate} • {t.product_name_snapshot}
          </div>
        </div>
      ),
    },
    {
      key: "payment_method",
      header: "ช่องทาง / ผู้ทำรายการ",
      render: (t) => (
        <div className="text-xs">
          <div className="font-semibold text-stone-800">
            {methodLabel(t.payment_method)}
            {t.payment_reference ? ` (${t.payment_reference})` : ""}
          </div>
          <div className="text-stone-500">โดย {t.paid_by || "-"}</div>
        </div>
      ),
    },
    {
      key: "net_amount",
      header: "ยอดเงิน (บาท)",
      align: "right",
      sortable: true,
      render: (t) => (
        <span className="font-mono-num font-bold text-stone-900">
          {formatMoney(t.net_amount)}
        </span>
      ),
    },
    {
      key: "actions",
      header: "ใบเสร็จ PDF",
      align: "right",
      render: (t) => (
        <button
          onClick={() => onOpenPdf(t, false)}
          className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
        >
          <FileText className="h-3.5 w-3.5 text-amber-700" />
          ดูใบเสร็จ (มีตราปั๊ม)
        </button>
      ),
    },
  ];

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-amber-100 text-amber-800">
            <Banknote className="h-6 w-6" />
          </div>
          <div>
            <h1 className="text-2xl font-bold text-stone-900">การเงิน (จ่ายเงิน / รับเงินตามบิล)</h1>
            <p className="text-sm text-stone-500">
              กรอกรหัสบิลเพื่อตรวจสอบยอด จ่าย/รับเงิน และประทับตราลงใบเสร็จ PDF อัตโนมัติ
            </p>
          </div>
        </div>
        <button
          onClick={() => void loadTickets()}
          className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-medium text-stone-700 hover:bg-stone-50 cursor-pointer"
        >
          <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          รีเฟรช
        </button>
      </div>

      <div className="rounded-2xl border-2 border-amber-300/80 bg-white p-4 shadow-xs flex flex-wrap items-center gap-3">
        <div className="flex items-center gap-2 text-sm font-bold text-amber-900">
          <ScanLine className="h-5 w-5 text-amber-700" />
          {canPay ? "กรอกรหัสบิลเพื่อจ่าย / รับเงิน:" : "ค้นหาบิลด้วยรหัสเพื่อดูใบเสร็จ:"}
        </div>
        <div className="flex flex-1 min-w-[260px] max-w-lg items-center gap-2">
          <input
            ref={codeInputRef}
            type="text"
            value={codeInput}
            onChange={(e) => setCodeInput(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && void handleLookupByCode()}
            placeholder="เช่น BUY-256912-0001, SELL-256912-0001, Q001 หรือทะเบียนรถ (F3)"
            autoFocus
            className="w-full rounded-xl border border-stone-300 bg-stone-50/70 px-3.5 py-2 text-sm font-mono-num font-semibold focus:border-amber-600 focus:bg-white focus:outline-none"
          />
          <button
            type="button"
            disabled={searching || !codeInput.trim()}
            onClick={() => void handleLookupByCode()}
            className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-4 py-2 text-sm font-bold text-white hover:bg-amber-800 disabled:opacity-40 cursor-pointer shrink-0"
          >
            {searching ? <Spinner className="h-4 w-4" /> : <Banknote className="h-4 w-4" />}
            ค้นหาบิล
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <div className="rounded-2xl border border-red-200/80 bg-white p-4 shadow-xs">
          <div className="text-xs font-semibold text-red-700">ยอดรอจ่ายเงิน (ฝั่งรับซื้อ)</div>
          <div className="mt-1 text-2xl font-bold font-mono-num text-stone-900">
            {formatMoney(kpi.unpaidBuyAmt)} <span className="text-xs font-normal">บาท</span>
          </div>
          <div className="text-xs text-stone-500 mt-0.5">{kpi.unpaidBuyCnt} บิลรอจ่าย</div>
        </div>
        <div className="rounded-2xl border border-emerald-200/80 bg-white p-4 shadow-xs">
          <div className="text-xs font-semibold text-emerald-700">ยอดรอรับเงิน (ฝั่งขายออก)</div>
          <div className="mt-1 text-2xl font-bold font-mono-num text-stone-900">
            {formatMoney(kpi.unpaidSellAmt)} <span className="text-xs font-normal">บาท</span>
          </div>
          <div className="text-xs text-stone-500 mt-0.5">{kpi.unpaidSellCnt} บิลรอรับเงิน</div>
        </div>
        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs">
          <div className="text-xs font-semibold text-stone-600">ชำระเงินเรียบร้อยแล้ว</div>
          <div className="mt-1 text-2xl font-bold font-mono-num text-stone-900">
            {formatMoney(kpi.paidAmt)} <span className="text-xs font-normal">บาท</span>
          </div>
          <div className="text-xs text-stone-500 mt-0.5">{kpi.paidCnt} บิล (ประทับตราแล้ว)</div>
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex rounded-xl bg-stone-200/80 p-1">
          <button
            onClick={() => setTab("unpaid")}
            className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold cursor-pointer ${
              tab === "unpaid" ? "bg-white text-stone-900 shadow-2xs" : "text-stone-600"
            }`}
          >
            <Clock className="h-4 w-4 text-amber-700" />
            รอจ่าย / รอรับเงิน
            <span className="rounded-full bg-amber-700 px-2 py-0.5 text-xs text-white">
              {unpaidList.length}
            </span>
          </button>
          <button
            onClick={() => setTab("paid")}
            className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold cursor-pointer ${
              tab === "paid" ? "bg-white text-stone-900 shadow-2xs" : "text-stone-600"
            }`}
          >
            <CheckCircle2 className="h-4 w-4 text-emerald-700" />
            จ่าย / รับเงินแล้ว ({paidList.length})
          </button>
        </div>

        <select
          value={typeFilter}
          onChange={(e) => setTypeFilter(e.target.value as "" | "buy" | "sell")}
          className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-semibold"
        >
          <option value="">ทุกประเภท (รับซื้อ + ขายออก)</option>
          <option value="buy">เฉพาะฝั่งรับซื้อ (จ่ายเงิน)</option>
          <option value="sell">เฉพาะฝั่งขายออก (รับเงิน)</option>
        </select>
      </div>

      {tab === "unpaid" ? (
        <DataTable
          data={unpaidList}
          columns={unpaidColumns}
          rowKey={(t) => t.id}
          loading={loading}
          searchPlaceholder="ค้นหารหัสบิล, ทะเบียนรถ, บริษัท, สินค้า..."
          emptyText="ไม่มีรายการรอจ่าย / รอรับเงินในขณะนี้"
        />
      ) : (
        <DataTable
          data={paidList}
          columns={paidColumns}
          rowKey={(t) => t.id}
          loading={loading}
          searchPlaceholder="ค้นหารหัสบิล, ทะเบียนรถ, บริษัท, ผู้ทำรายการ..."
          emptyText="ยังไม่มีประวัติการจ่าย / รับเงิน"
        />
      )}

      {payingTicket && (
        <Modal
          open
          onClose={() => setPayingTicket(null)}
          onSubmit={() => {
            if (!submitting) void handleConfirmPayment();
          }}
          maxWidth="lg"
          title={
            payingTicket.transaction_type === "buy"
              ? `ยืนยันการจ่ายเงินค่าข้าว — ${payingTicket.ticket_no}`
              : `ยืนยันการรับเงินค่าสินค้า — ${payingTicket.ticket_no}`
          }
          subtitle="หลังยืนยัน ระบบจะประทับตราลงใบเสร็จ PDF ให้อัตโนมัติพร้อมบันทึก Audit Log"
          footer={
            <>
              <button
                type="button"
                onClick={() => setPayingTicket(null)}
                className="rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 cursor-pointer"
              >
                ยกเลิก
              </button>
              <button
                type="button"
                disabled={submitting}
                onClick={() => void handleConfirmPayment()}
                className={`inline-flex items-center gap-2 rounded-xl px-5 py-2.5 text-sm font-bold text-white cursor-pointer ${
                  payingTicket.transaction_type === "buy"
                    ? "bg-red-700 hover:bg-red-800"
                    : "bg-emerald-700 hover:bg-emerald-800"
                }`}
              >
                {submitting ? <Spinner /> : <CheckCircle2 className="h-4 w-4" />}
                {payingTicket.transaction_type === "buy"
                  ? "ยืนยันจ่ายเงิน & ปั๊มตราลง PDF"
                  : "ยืนยันรับเงิน & ปั๊มตราลง PDF"}
              </button>
            </>
          }
        >
          <div className="space-y-4">
            <div className="rounded-2xl border border-stone-200 bg-stone-50 p-4 space-y-2 text-sm">
              <div className="flex justify-between">
                <span className="text-stone-500">รหัสบิล / ทะเบียนรถ:</span>
                <span className="font-bold font-mono-num text-stone-900">
                  {payingTicket.ticket_no} ({payingTicket.license_plate})
                </span>
              </div>
              <div className="flex justify-between">
                <span className="text-stone-500">บริษัท / คู่ค้า:</span>
                <span className="font-semibold text-stone-900">
                  {payingTicket.company_code ? `${payingTicket.company_code} - ` : ""}
                  {payingTicket.company_name_snapshot}
                </span>
              </div>
              <div className="flex justify-between">
                <span className="text-stone-500">สินค้า / น้ำหนักคงเหลือ:</span>
                <span className="font-semibold text-stone-900">
                  {payingTicket.product_code ? `${payingTicket.product_code} - ` : ""}
                  {payingTicket.product_name_snapshot} ({formatWeight(payingTicket.remaining_weight)} กก.)
                </span>
              </div>
              <div className="border-t border-stone-200 pt-2.5 mt-2 flex items-center justify-between">
                <span className="font-bold text-stone-700">
                  ยอด{payingTicket.transaction_type === "buy" ? "จ่ายสุทธิ" : "รับสุทธิ"} (ข้อ 17):
                </span>
                <span
                  className={`text-2xl font-extrabold font-mono-num ${
                    payingTicket.transaction_type === "buy"
                      ? "text-red-700"
                      : "text-emerald-700"
                  }`}
                >
                  {formatMoney(payingTicket.net_amount)} บาท
                </span>
              </div>
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-700 mb-2">
                ช่องทางการชำระเงิน *
              </label>
              <div className="grid grid-cols-3 gap-2.5">
                {(
                  [
                    { id: "cash", label: "เงินสด" },
                    { id: "transfer", label: "โอนเงินธนาคาร" },
                    { id: "cheque", label: "เช็ค" },
                  ] as const
                ).map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => setPayMethod(m.id)}
                    className={`rounded-xl border-2 py-2.5 text-sm font-bold transition cursor-pointer ${
                      payMethod === m.id
                        ? "border-amber-600 bg-amber-50 text-amber-900"
                        : "border-stone-200 bg-white text-stone-600 hover:bg-stone-50"
                    }`}
                  >
                    {m.label}
                  </button>
                ))}
              </div>
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-700 mb-1">
                เลขอ้างอิงการโอน / เลขเช็ค / หมายเหตุ (ถ้ามี)
              </label>
              <input
                type="text"
                value={payRef}
                onChange={(e) => setPayRef(e.target.value)}
                placeholder="เช่น กสิกรไทย 123456 / สลิปโอนเวลา 14:30"
                className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm focus:border-amber-600 focus:outline-none"
              />
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
