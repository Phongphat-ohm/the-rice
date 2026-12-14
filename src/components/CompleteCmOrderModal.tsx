import { useEffect, useMemo, useState } from "react";
import { CheckCircle2 } from "lucide-react";
import { api } from "../lib/api";
import { formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type { CmOrder, CmRunOrder } from "../types/models";
import { Spinner } from "./Loading";
import { Modal } from "./Modal";

interface Props {
  runId: number | null;
  order: CmRunOrder | null;
  onClose: () => void;
  onCompleted: (updated: CmOrder) => void;
}

export function CompleteCmOrderModal({ runId, order, onClose, onCompleted }: Props) {
  const [milledKg, setMilledKg] = useState("");
  const [milledBags, setMilledBags] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!order) return;
    setMilledKg(order.milled_rice_kg > 0 ? String(order.milled_rice_kg) : "");
    setMilledBags(
      order.milled_rice_bags != null && order.milled_rice_bags > 0
        ? String(order.milled_rice_bags)
        : ""
    );
  }, [order]);

  const yieldPreview = useMemo(() => {
    if (!order || order.paddy_weight_kg == null || order.paddy_weight_kg <= 0) {
      return null;
    }
    const kg = Number(milledKg);
    if (!Number.isFinite(kg) || kg <= 0) return null;
    return Math.round((kg / order.paddy_weight_kg) * 10000) / 100;
  }, [order, milledKg]);

  if (!order || runId == null) return null;

  const handleSubmit = async () => {
    if (saving) return;
    const kg = Number(milledKg);
    if (!Number.isFinite(kg) || kg <= 0) {
      swal.toastError("กรุณากรอกน้ำหนักข้าวสารที่ได้มากกว่า 0 กก.");
      return;
    }

    const bagsVal = milledBags.trim() ? Math.floor(Number(milledBags)) : null;
    if (bagsVal !== null && (!Number.isFinite(bagsVal) || bagsVal < 0)) {
      swal.toastError("จำนวนถุงข้าวสารต้องเป็นตัวเลขที่ไม่ติดลบ");
      return;
    }

    setSaving(true);
    try {
      const updated = await api.completeCmRunOrder(runId, order.order_id, kg, bagsVal);
      swal.toastSuccess(
        `บันทึกสีเสร็จแล้ว (${order.order_no}): ข้าวสาร ${formatWeight(kg)} กก. พร้อมส่งมอบ`
      );
      onCompleted(updated);
    } catch (err) {
      swal.alertError(
        "ไม่สามารถบันทึกการสีเสร็จได้",
        err instanceof Error ? err.message : String(err)
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={Boolean(order)}
      title={`บันทึกสีเสร็จ: ${order.order_no}`}
      subtitle={`${order.customer_name} | ${order.rice_variety}`}
      onClose={() => {
        if (!saving) onClose();
      }}
      onSubmit={() => {
        if (!saving) void handleSubmit();
      }}
      maxWidth="md"
      footer={
        <div className="flex w-full items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            disabled={saving}
            className="min-h-[44px] rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-50 cursor-pointer"
          >
            ยกเลิก
          </button>
          <button
            type="submit"
            disabled={saving}
            className="inline-flex min-h-[44px] items-center gap-2 rounded-xl bg-emerald-700 px-5 py-2 text-sm font-semibold text-white hover:bg-emerald-800 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
          >
            {saving ? (
              <Spinner className="h-4 w-4" />
            ) : (
              <CheckCircle2 className="h-4 w-4" aria-hidden="true" />
            )}
            {saving ? "กำลังบันทึก..." : "ยืนยันสีเสร็จ (พร้อมรับข้าว)"}
          </button>
        </div>
      }
    >
      <div className="space-y-4">
        {/* Order Paddy Summary */}
        <div className="grid grid-cols-2 gap-3 rounded-xl border border-stone-200 bg-stone-50 p-3.5">
          <div>
            <div className="text-xs text-stone-500">จำนวนถุงที่สแกนเข้าสี</div>
            <div className="mt-0.5 font-mono-num text-base font-bold text-stone-900">
              {order.scanned_bags} / {order.paddy_bags} ถุง
            </div>
          </div>
          <div>
            <div className="text-xs text-stone-500">น้ำหนักข้าวเปลือกรับฝาก</div>
            <div className="mt-0.5 font-mono-num text-base font-bold text-stone-900">
              {order.paddy_weight_kg != null && order.paddy_weight_kg > 0
                ? `${formatWeight(order.paddy_weight_kg)} กก.`
                : "ไม่ได้ชั่ง"}
            </div>
          </div>
        </div>

        {/* Fast Milled Rice Inputs */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <label
              htmlFor="cm-complete-kg"
              className="mb-1 block text-xs font-semibold text-stone-700"
            >
              น้ำหนักข้าวสารที่ได้ (กก.) *
            </label>
            <input
              id="cm-complete-kg"
              type="number"
              step="0.01"
              min="0.01"
              autoFocus
              value={milledKg}
              onChange={(e) => setMilledKg(e.target.value)}
              placeholder="เช่น 125.50"
              required
              className="h-12 w-full rounded-xl border-2 border-amber-400 bg-white px-3.5 font-mono-num text-lg font-bold text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
            />
          </div>

          <div>
            <label
              htmlFor="cm-complete-bags"
              className="mb-1 block text-xs font-semibold text-stone-700"
            >
              จำนวนถุงข้าวสาร (ไม่บังคับ)
            </label>
            <input
              id="cm-complete-bags"
              type="number"
              min="0"
              step="1"
              value={milledBags}
              onChange={(e) => setMilledBags(e.target.value)}
              placeholder="เช่น 3"
              className="h-12 w-full rounded-xl border border-stone-300 bg-white px-3.5 font-mono-num text-lg font-semibold text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
            />
          </div>
        </div>

        {yieldPreview !== null && (
          <div className="flex items-center justify-between rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-2.5 text-sm">
            <span className="font-medium text-emerald-900">อัตราข้าวสาร (% Yield) โดยประมาณ</span>
            <span className="font-mono-num text-base font-bold text-emerald-900">
              {yieldPreview.toFixed(2)}%
            </span>
          </div>
        )}

        <p className="text-xs text-stone-500">
          กด <kbd className="rounded border border-stone-300 bg-stone-100 px-1.5 py-0.5 font-mono-num text-[11px]">Enter</kbd> เพื่อบันทึกทันที ระบบจะนำข้าวสารเข้ายอดรอรับคืนและอัปเดตสถานะลูกค้าเป็น &ldquo;พร้อมรับข้าว&rdquo;
        </p>
      </div>
    </Modal>
  );
}
