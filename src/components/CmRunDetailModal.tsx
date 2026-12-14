import { formatThaiDateTime, formatWeight } from "../lib/format";
import type { CmByproductKind, CmRun, CmRunStatus } from "../types/models";
import { Modal } from "./Modal";

interface Props {
  run: CmRun | null;
  onClose: () => void;
}

const RUN_STATUS_META: Record<CmRunStatus, { label: string; className: string }> = {
  open: { label: "กำลังเปิดรอบสี", className: "border-amber-300 bg-amber-50 text-amber-900" },
  completed: { label: "ปิดรอบแล้ว", className: "border-emerald-300 bg-emerald-50 text-emerald-900" },
  voided: { label: "ยกเลิกแล้ว", className: "border-red-200 bg-red-50 text-red-800" },
};

const BYPRODUCT_LABEL: Record<CmByproductKind, string> = {
  fine_bran: "รำละเอียด",
  coarse_bran: "รำหยาบ",
  broken_rice: "ปลายข้าว",
  husk: "แกลบ",
  other: "อื่นๆ",
};

export function CmRunDetailModal({ run, onClose }: Props) {
  if (!run) return null;
  const meta = RUN_STATUS_META[run.status] ?? RUN_STATUS_META.open;

  return (
    <Modal
      open={Boolean(run)}
      title={`รายละเอียดรอบสี: ${run.run_no}`}
      subtitle={`เปิดรอบเมื่อ ${formatThaiDateTime(run.started_at)} โดย ${run.created_by}`}
      onClose={onClose}
      maxWidth="2xl"
      footer={
        <div className="flex w-full items-center justify-end">
          <button
            type="button"
            onClick={onClose}
            className="min-h-[42px] rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
          >
            ปิดหน้าต่าง
          </button>
        </div>
      }
    >
      <div className="space-y-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span
            className={`inline-flex items-center rounded-md border px-2.5 py-1 text-xs font-semibold ${meta.className}`}
          >
            {meta.label}
          </span>
          {run.completed_at && (
            <span className="text-xs text-stone-500">
              ปิดรอบเมื่อ: {formatThaiDateTime(run.completed_at)}
            </span>
          )}
        </div>

        {run.status === "voided" && run.void_reason && (
          <div className="rounded-xl border border-red-200 bg-red-50 p-3 text-xs text-red-800">
            <strong>เหตุผลการยกเลิก:</strong> {run.void_reason}
            {run.voided_by && <span className="ml-2">(โดย {run.voided_by})</span>}
          </div>
        )}

        {/* KPI Grid */}
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">ใบฝาก / ถุง</div>
            <div className="mt-0.5 font-mono-num text-base font-bold text-stone-900">
              {run.total_orders} ใบ / {run.total_paddy_bags} ถุง
            </div>
          </div>
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">ข้าวสารรวม</div>
            <div className="mt-0.5 font-mono-num text-base font-bold text-emerald-800">
              {formatWeight(run.total_milled_rice_kg)} กก.
            </div>
          </div>
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">ผลพลอยได้รวม</div>
            <div className="mt-0.5 font-mono-num text-base font-bold text-amber-800">
              {formatWeight(run.total_byproducts_kg)} กก.
            </div>
          </div>
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">% Yield ข้าวสาร</div>
            <div className="mt-0.5 font-mono-num text-base font-bold text-stone-900">
              {run.milled_rice_yield_percent != null
                ? `${run.milled_rice_yield_percent.toFixed(2)}%`
                : "-"}
            </div>
          </div>
        </div>

        {/* Orders in Run */}
        <div>
          <h4 className="mb-2 text-xs font-bold text-stone-700">
            รายการใบฝากสีในรอบ ({run.orders.length} รายการ)
          </h4>
          {run.orders.length === 0 ? (
            <p className="rounded-xl border border-stone-200 bg-stone-50 p-4 text-center text-xs text-stone-500">
              ไม่มีใบฝากสีในรอบนี้
            </p>
          ) : (
            <div className="overflow-x-auto rounded-xl border border-stone-200">
              <table className="w-full border-collapse text-left text-xs">
                <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                  <tr>
                    <th className="px-3 py-2 font-semibold">เลขใบฝาก</th>
                    <th className="px-3 py-2 font-semibold">ลูกค้า / พันธุ์ข้าว</th>
                    <th className="px-3 py-2 text-right font-semibold">ถุง (สแกน/รวม)</th>
                    <th className="px-3 py-2 text-right font-semibold">ข้าวสาร (กก.)</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-stone-100 bg-white">
                  {run.orders.map((o) => (
                    <tr key={o.id}>
                      <td className="px-3 py-2 font-mono-num font-semibold text-amber-800">
                        {o.order_no}
                      </td>
                      <td className="px-3 py-2">
                        <div className="font-medium text-stone-900">{o.customer_name}</div>
                        <div className="text-[11px] text-stone-500">{o.rice_variety}</div>
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num">
                        {o.scanned_bags} / {o.paddy_bags}
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num font-semibold text-stone-900">
                        {formatWeight(o.milled_rice_kg)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>

        {/* Byproducts */}
        <div>
          <h4 className="mb-2 text-xs font-bold text-stone-700">
            ผลผลิตเพิ่มเติมที่บันทึก ({run.byproducts.length} รายการ)
          </h4>
          {run.byproducts.length === 0 ? (
            <p className="rounded-xl border border-stone-200 bg-stone-50 p-4 text-center text-xs text-stone-500">
              ไม่มีการบันทึกผลผลิตเพิ่มเติมในรอบนี้
            </p>
          ) : (
            <div className="overflow-x-auto rounded-xl border border-stone-200">
              <table className="w-full border-collapse text-left text-xs">
                <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                  <tr>
                    <th className="px-3 py-2 font-semibold">ประเภท / สินค้า</th>
                    <th className="px-3 py-2 font-semibold">คลังปลายทาง</th>
                    <th className="px-3 py-2 text-right font-semibold">น้ำหนัก (กก.)</th>
                    <th className="px-3 py-2 font-semibold">สิทธิ์</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-stone-100 bg-white">
                  {run.byproducts.map((b) => (
                    <tr key={b.id}>
                      <td className="px-3 py-2">
                        <div className="font-medium text-stone-900">{b.product_name}</div>
                        <div className="text-[11px] text-stone-500">
                          {BYPRODUCT_LABEL[b.kind] ?? b.kind}
                        </div>
                      </td>
                      <td className="px-3 py-2 text-stone-700">{b.warehouse_name || "-"}</td>
                      <td className="px-3 py-2 text-right font-mono-num font-semibold text-stone-900">
                        {formatWeight(b.quantity_kg)}
                      </td>
                      <td className="px-3 py-2 text-stone-600">
                        {b.belongs_to_mill ? "เข้าสต๊อกโรงสี" : "ลูกค้าเอากลับ"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>

        {run.remarks && (
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3 text-xs text-stone-700">
            <strong>หมายเหตุ:</strong> {run.remarks}
          </div>
        )}
      </div>
    </Modal>
  );
}
