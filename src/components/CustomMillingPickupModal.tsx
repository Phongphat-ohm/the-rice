import { useEffect, useState } from "react";
import { Banknote, CheckCircle2, PackageCheck } from "lucide-react";
import { api } from "../lib/api";
import { formatMoney, formatThaiDateTime, formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type { CmOrder, CmOrderStatus } from "../types/models";
import { Spinner } from "./Loading";
import { Modal } from "./Modal";

const ORDER_STATUS_TH: Record<CmOrderStatus, string> = {
  queued: "รอสีข้าว",
  milling: "กำลังสีข้าว",
  ready: "พร้อมรับข้าวคืน",
  partial_pickup: "รับบางส่วนแล้ว",
  picked_up: "รับข้าวครบแล้ว",
  voided: "ยกเลิกแล้ว",
};

interface Props {
  order: CmOrder | null;
  onClose: () => void;
  onCompleted: (updated: CmOrder) => void;
}

export function CustomMillingPickupModal({ order, onClose, onCompleted }: Props) {
  const [pickupMode, setPickupMode] = useState<"full" | "partial">("full");
  const [pickupKg, setPickupKg] = useState("");
  const [pickupBags, setPickupBags] = useState("");
  const [receiverName, setReceiverName] = useState("");
  const [payFee, setPayFee] = useState(false);
  const [paymentMethod, setPaymentMethod] = useState("cash");
  const [paymentReference, setPaymentReference] = useState("");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);

  const remainingBags =
    order && order.milled_rice_bags != null
      ? Math.max(0, order.milled_rice_bags - order.picked_up_bags)
      : 0;

  useEffect(() => {
    if (!order) return;
    setPickupMode("full");
    setPickupKg(String(order.remaining_pickup_kg));
    setPickupBags(String(remainingBags));
    setReceiverName(order.customer_name);
    setPayFee(order.fee_mode === "paid" && order.payment_status === "unpaid");
    setPaymentMethod("cash");
    setPaymentReference("");
    setNote("");
  }, [order, remainingBags]);

  if (!order) return null;

  const canPickup = order.status === "ready" || order.status === "partial_pickup";
  const needsFeePayment = order.fee_mode === "paid" && order.payment_status === "unpaid";

  const handleModeChange = (mode: "full" | "partial") => {
    setPickupMode(mode);
    if (mode === "full") {
      setPickupKg(String(order.remaining_pickup_kg));
      setPickupBags(String(remainingBags));
    } else {
      setPickupKg("");
      setPickupBags("");
    }
  };

  const handleSubmit = async () => {
    if (saving || !canPickup) return;
    const kg = Number(pickupKg) || 0;
    const bags = Math.max(0, Math.floor(Number(pickupBags) || 0));

    if (kg <= 0 && bags <= 0) {
      swal.toastError("กรุณาระบุน้ำหนักหรือจำนวนถุงข้าวสารที่รับคืน");
      return;
    }
    if (kg > order.remaining_pickup_kg + 0.01) {
      swal.toastError(
        `น้ำหนักที่รับคืน (${formatWeight(kg)} กก.) เกินยอดคงเหลือ (${formatWeight(order.remaining_pickup_kg)} กก.)`
      );
      return;
    }

    setSaving(true);
    try {
      const updated = await api.recordCmPickup(order.id, {
        pickup_kg: kg,
        pickup_bags: bags,
        receiver_name: receiverName.trim() || order.customer_name,
        pay_fee: needsFeePayment && payFee,
        payment_method: needsFeePayment && payFee ? paymentMethod : "",
        payment_reference: needsFeePayment && payFee ? paymentReference.trim() : "",
        note: note.trim(),
      });
      swal.toastSuccess(
        updated.status === "picked_up"
          ? `ส่งมอบข้าวครบแล้ว (${updated.queue_code})`
          : `บันทึกการรับข้าวบางส่วนแล้ว คงเหลือ ${formatWeight(updated.remaining_pickup_kg)} กก.`
      );
      onCompleted(updated);
    } catch (err) {
      swal.alertError(
        "ไม่สามารถบันทึกการรับข้าวคืนได้",
        err instanceof Error ? err.message : String(err)
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={Boolean(order)}
      title={`ส่งมอบข้าวสารคืน: คิว ${order.queue_code || order.order_no}`}
      subtitle={`${order.order_no} | ${order.customer_name} | ${order.rice_variety}`}
      onClose={() => {
        if (!saving) onClose();
      }}
      onSubmit={() => {
        if (!saving) void handleSubmit();
      }}
      maxWidth="lg"
      footer={
        <div className="flex w-full items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            disabled={saving}
            className="min-h-[44px] rounded-lg border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-50 cursor-pointer"
          >
            ยกเลิก
          </button>
          <button
            type="submit"
            disabled={saving || !canPickup}
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
          >
            {saving ? (
              <Spinner className="h-4 w-4" />
            ) : (
              <PackageCheck className="h-4 w-4" aria-hidden="true" />
            )}
            {saving ? "กำลังบันทึก..." : "ยืนยันส่งมอบข้าวคืน"}
          </button>
        </div>
      }
    >
      <div className="space-y-4">
        {/* Order Balance Summary */}
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">ข้าวสารที่ได้</div>
            <div className="mt-1 font-mono-num text-lg font-bold text-stone-900">
              {formatWeight(order.milled_rice_kg)} กก.
            </div>
            {order.milled_rice_bags != null && (
              <div className="text-xs text-stone-500">{order.milled_rice_bags} ถุง</div>
            )}
          </div>
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">รับคืนไปแล้ว</div>
            <div className="mt-1 font-mono-num text-lg font-bold text-stone-700">
              {formatWeight(order.picked_up_kg)} กก.
            </div>
            <div className="text-xs text-stone-500">{order.picked_up_bags} ถุง</div>
          </div>
          <div className="rounded-xl border border-amber-200 bg-amber-50 p-3">
            <div className="text-xs font-semibold text-amber-800">คงเหลือรอรับ</div>
            <div className="mt-1 font-mono-num text-lg font-bold text-amber-900">
              {formatWeight(order.remaining_pickup_kg)} กก.
            </div>
            {order.milled_rice_bags != null && (
              <div className="text-xs text-amber-800">{remainingBags} ถุง</div>
            )}
          </div>
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">ค่าบริการฝากสี</div>
            <div className="mt-1 font-mono-num text-lg font-bold text-stone-900">
              {order.fee_mode === "byproduct_exchange"
                ? "ฟรี"
                : `${formatMoney(order.service_fee)} ฿`}
            </div>
            <div className="text-xs text-stone-500">
              {order.payment_status === "paid"
                ? "ชำระแล้ว"
                : order.payment_status === "waived"
                ? "โรงสีเก็บผลพลอยได้"
                : "ยังไม่ชำระ"}
            </div>
          </div>
        </div>

        {!canPickup ? (
          <div className="rounded-xl border border-amber-300 bg-amber-50 p-4 text-sm text-amber-900">
            ใบฝากสีนี้อยู่ในสถานะ <strong>{ORDER_STATUS_TH[order.status] ?? order.status}</strong>{" "}
            ยังไม่พร้อมสำหรับการส่งมอบข้าวคืน
          </div>
        ) : (
          <>
            {/* Full vs Partial Selector */}
            <div className="grid grid-cols-2 gap-2">
              <button
                type="button"
                onClick={() => handleModeChange("full")}
                className={`min-h-[44px] rounded-xl border px-4 py-2 text-sm font-semibold transition-colors cursor-pointer ${
                  pickupMode === "full"
                    ? "border-amber-700 bg-amber-50 text-amber-900"
                    : "border-stone-200 bg-white text-stone-700 hover:bg-stone-50"
                }`}
              >
                รับครบทั้งหมด ({formatWeight(order.remaining_pickup_kg)} กก.)
              </button>
              <button
                type="button"
                onClick={() => handleModeChange("partial")}
                className={`min-h-[44px] rounded-xl border px-4 py-2 text-sm font-semibold transition-colors cursor-pointer ${
                  pickupMode === "partial"
                    ? "border-amber-700 bg-amber-50 text-amber-900"
                    : "border-stone-200 bg-white text-stone-700 hover:bg-stone-50"
                }`}
              >
                รับบางส่วน (ทยอยรับ)
              </button>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <div>
                <label htmlFor="cm-pk-kg" className="mb-1 block text-xs font-semibold text-stone-700">
                  น้ำหนักที่รับครั้งนี้ (กก.)
                </label>
                <input
                  id="cm-pk-kg"
                  type="number"
                  step="0.01"
                  min="0"
                  max={order.remaining_pickup_kg}
                  value={pickupKg}
                  onChange={(e) => setPickupKg(e.target.value)}
                  className="min-h-[44px] w-full rounded-lg border border-stone-300 bg-white px-3 font-mono-num text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
                  required
                />
              </div>
              <div>
                <label htmlFor="cm-pk-bags" className="mb-1 block text-xs font-semibold text-stone-700">
                  จำนวนถุง (ถ้ามี)
                </label>
                <input
                  id="cm-pk-bags"
                  type="number"
                  min="0"
                  value={pickupBags}
                  onChange={(e) => setPickupBags(e.target.value)}
                  className="min-h-[44px] w-full rounded-lg border border-stone-300 bg-white px-3 font-mono-num text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
                />
              </div>
              <div>
                <label htmlFor="cm-pk-receiver" className="mb-1 block text-xs font-semibold text-stone-700">
                  ชื่อผู้มารับข้าว
                </label>
                <input
                  id="cm-pk-receiver"
                  type="text"
                  value={receiverName}
                  onChange={(e) => setReceiverName(e.target.value)}
                  className="min-h-[44px] w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
                />
              </div>
            </div>

            {/* Optional Service Fee Payment */}
            {needsFeePayment && (
              <div className="space-y-3 rounded-xl border border-emerald-200 bg-emerald-50/70 p-3.5">
                <label className="flex items-center gap-2.5 text-sm font-semibold text-emerald-950 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={payFee}
                    onChange={(e) => setPayFee(e.target.checked)}
                    className="h-4 w-4 accent-emerald-700 cursor-pointer"
                  />
                  <Banknote className="h-4 w-4 text-emerald-700" aria-hidden="true" />
                  รับชำระค่าบริการฝากสีพร้อมกัน ({formatMoney(order.service_fee)} บาท)
                </label>

                {payFee && (
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <div>
                      <label htmlFor="cm-pay-method" className="mb-1 block text-xs font-semibold text-stone-700">
                        ช่องทางชำระเงิน
                      </label>
                      <select
                        id="cm-pay-method"
                        value={paymentMethod}
                        onChange={(e) => setPaymentMethod(e.target.value)}
                        className="min-h-[44px] w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 cursor-pointer"
                      >
                        <option value="cash">เงินสด</option>
                        <option value="transfer">โอนเงิน</option>
                        <option value="cheque">เช็ค</option>
                      </select>
                    </div>
                    <div>
                      <label htmlFor="cm-pay-ref" className="mb-1 block text-xs font-semibold text-stone-700">
                        เลขอ้างอิง / สลิป (ไม่บังคับ)
                      </label>
                      <input
                        id="cm-pay-ref"
                        type="text"
                        value={paymentReference}
                        onChange={(e) => setPaymentReference(e.target.value)}
                        placeholder="เช่น เลขท้ายสลิป"
                        className="min-h-[44px] w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900"
                      />
                    </div>
                  </div>
                )}
              </div>
            )}

            <div>
              <label htmlFor="cm-pk-note" className="mb-1 block text-xs font-semibold text-stone-700">
                หมายเหตุการรับคืน (ไม่บังคับ)
              </label>
              <input
                id="cm-pk-note"
                type="text"
                value={note}
                onChange={(e) => setNote(e.target.value)}
                placeholder="บันทึกเพิ่มเติม..."
                className="min-h-[44px] w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900"
              />
            </div>
          </>
        )}

        {/* Previous Pickups History */}
        {order.pickups && order.pickups.length > 0 && (
          <div className="space-y-1.5 border-t border-stone-200 pt-3">
            <div className="text-xs font-semibold text-stone-600">ประวัติการรับข้าวคืนก่อนหน้า</div>
            <ul className="space-y-1.5">
              {order.pickups.map((pk) => (
                <li
                  key={pk.id}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-700"
                >
                  <span className="inline-flex items-center gap-1.5 font-medium text-stone-900">
                    <CheckCircle2 className="h-3.5 w-3.5 text-emerald-700" aria-hidden="true" />
                    {formatWeight(pk.pickup_kg)} กก.
                    {pk.pickup_bags > 0 ? ` (${pk.pickup_bags} ถุง)` : ""} โดย {pk.receiver_name || "-"}
                  </span>
                  <span className="text-stone-500">{formatThaiDateTime(pk.created_at)}</span>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    </Modal>
  );
}
