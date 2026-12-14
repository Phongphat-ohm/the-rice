import { useEffect, useMemo, useState } from "react";
import { CheckCircle2, Plus, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { calculateCustomMillingRunPreview } from "../lib/customMillingCalc";
import { formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type {
  CloseCmRunByproductItem,
  CmByproductKind,
  CmRun,
  MillingBatch,
  Product,
  Warehouse,
} from "../types/models";
import { Autocomplete, type AutocompleteOption } from "./Autocomplete";
import { Spinner } from "./Loading";
import { Modal } from "./Modal";

interface Props {
  run: CmRun | null;
  linkedBatches?: MillingBatch[];
  products: Product[];
  millWarehouses: Warehouse[];
  onClose: () => void;
  onClosed: (closedRun: CmRun) => void;
}

interface ByproductRowDraft {
  rowId: string;
  kind: CmByproductKind;
  product_id: string;
  product_name: string;
  warehouse_id: string;
  quantity_kg: string;
  belongs_to_mill: boolean;
  note: string;
}

const BYPRODUCT_KIND_OPTIONS: { value: CmByproductKind; label: string }[] = [
  { value: "fine_bran", label: "รำละเอียด" },
  { value: "coarse_bran", label: "รำหยาบ" },
  { value: "broken_rice", label: "ปลายข้าว" },
  { value: "husk", label: "แกลบ" },
  { value: "other", label: "ผลพลอยได้อื่นๆ" },
];

const BYPRODUCT_DEFAULT_LABEL: Record<CmByproductKind, string> = {
  fine_bran: "รำละเอียด",
  coarse_bran: "รำหยาบ",
  broken_rice: "ปลายข้าว",
  husk: "แกลบ",
  other: "ผลพลอยได้อื่นๆ",
};

function makeDraftRow(
  kind: CmByproductKind,
  defaultWarehouseId: string,
  matchedProduct?: Product
): ByproductRowDraft {
  return {
    rowId: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    kind,
    product_id: matchedProduct ? String(matchedProduct.id) : "",
    product_name: matchedProduct ? matchedProduct.name : BYPRODUCT_DEFAULT_LABEL[kind],
    warehouse_id: matchedProduct?.default_warehouse_id
      ? String(matchedProduct.default_warehouse_id)
      : defaultWarehouseId,
    quantity_kg: "",
    belongs_to_mill: true,
    note: "",
  };
}

export function CloseMillingRunModal({
  run,
  linkedBatches = [],
  products,
  millWarehouses,
  onClose,
  onClosed,
}: Props) {
  const [rows, setRows] = useState<ByproductRowDraft[]>([]);
  const [remarks, setRemarks] = useState("");
  const [saving, setSaving] = useState(false);

  const defaultWarehouseId = millWarehouses[0] ? String(millWarehouses[0].id) : "";

  useEffect(() => {
    if (!run) return;
    setRemarks(run.remarks || "");

    const findByKeyword = (kw: string) =>
      products.find((p) => p.name.includes(kw) || p.code.toLowerCase().includes(kw));

    setRows([
      makeDraftRow("fine_bran", defaultWarehouseId, findByKeyword("รำละเอียด")),
      makeDraftRow("coarse_bran", defaultWarehouseId, findByKeyword("รำหยาบ")),
      makeDraftRow("broken_rice", defaultWarehouseId, findByKeyword("ปลายข้าว")),
      makeDraftRow("husk", defaultWarehouseId, findByKeyword("แกลบ")),
    ]);
  }, [run, products, defaultWarehouseId]);

  const productOptions: AutocompleteOption[] = useMemo(
    () =>
      products.map((p) => ({
        value: String(p.id),
        label: p.name,
        sublabel: p.code,
        keywords: `${p.code} ${p.name} ${p.category}`,
      })),
    [products]
  );

  const warehouseOptions: AutocompleteOption[] = useMemo(
    () =>
      millWarehouses.map((w) => ({
        value: String(w.id),
        label: w.name,
        sublabel: w.code,
        keywords: `${w.code} ${w.name}`,
      })),
    [millWarehouses]
  );

  const preview = useMemo(() => {
    if (!run) return null;
    const base = calculateCustomMillingRunPreview(
      run.orders.map((o) => ({
        paddyBags: o.paddy_bags,
        paddyWeightKg: o.paddy_weight_kg,
        milledRiceKg: o.milled_rice_kg,
        milledRiceBags: o.milled_rice_bags ?? 0,
      })),
      rows
        .filter((r) => Number(r.quantity_kg) > 0)
        .map((r) => ({
          kind: r.kind,
          quantityKg: Number(r.quantity_kg) || 0,
          belongsToMill: r.belongs_to_mill,
        }))
    );
    const activeLinked = linkedBatches.filter((b) => b.status !== "voided");
    const millInputKg = activeLinked.reduce((s, b) => s + b.total_input_kg, 0);
    const millMilledKg = activeLinked.reduce((s, b) => s + b.milled_rice_kg, 0);
    const combinedPaddyKg = Math.round((base.weighedPaddyKg + millInputKg) * 100) / 100;
    const combinedMilledKg = Math.round((base.totalMilledRiceKg + millMilledKg) * 100) / 100;
    const combinedYield =
      combinedPaddyKg > 0
        ? Math.round((combinedMilledKg / combinedPaddyKg) * 10000) / 100
        : base.milledRiceYieldPercent;
    return {
      ...base,
      linkedBatchCount: activeLinked.length,
      combinedPaddyKg,
      combinedMilledKg,
      combinedYield,
    };
  }, [run, linkedBatches, rows]);

  if (!run || !preview) return null;

  const updateRow = (rowId: string, patch: Partial<ByproductRowDraft>) => {
    setRows((prev) => prev.map((r) => (r.rowId === rowId ? { ...r, ...patch } : r)));
  };

  const addRow = (kind: CmByproductKind = "other") => {
    setRows((prev) => [...prev, makeDraftRow(kind, defaultWarehouseId)]);
  };

  const removeRow = (rowId: string) => {
    setRows((prev) => prev.filter((r) => r.rowId !== rowId));
  };

  const handleSubmit = async () => {
    if (saving) return;

    const byproducts: CloseCmRunByproductItem[] = [];
    for (const r of rows) {
      const qty = Number(r.quantity_kg);
      if (!r.quantity_kg.trim() || qty === 0) continue;
      if (!Number.isFinite(qty) || qty < 0) {
        swal.toastError("ปริมาณผลพลอยได้ต้องเป็นตัวเลขที่ไม่ติดลบ");
        return;
      }
      if (r.belongs_to_mill && !r.warehouse_id) {
        swal.toastError(`กรุณาเลือกคลังโรงสีปลายทางสำหรับ "${r.product_name || r.kind}"`);
        return;
      }
      byproducts.push({
        kind: r.kind,
        product_id: r.product_id ? Number(r.product_id) : null,
        product_name: r.product_name.trim() || BYPRODUCT_DEFAULT_LABEL[r.kind],
        warehouse_id: r.warehouse_id ? Number(r.warehouse_id) : null,
        quantity_kg: qty,
        belongs_to_mill: r.belongs_to_mill,
        note: r.note.trim(),
      });
    }

    setSaving(true);
    try {
      const closed = await api.closeCmRun(run.id, {
        byproducts,
        remarks: remarks.trim() || null,
      });
      swal.toastSuccess(
        `ปิดรอบสี ${closed.run_no} เรียบร้อย (ผลพลอยได้รวม ${formatWeight(closed.total_byproducts_kg)} กก.)`
      );
      onClosed(closed);
    } catch (err) {
      swal.alertError(
        "ไม่สามารถปิดรอบสีได้",
        err instanceof Error ? err.message : String(err)
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={Boolean(run)}
      title={`สรุปและปิดรอบสี: ${run.run_no}`}
      subtitle="บันทึกผลผลิตเพิ่มเติม (รำ, ปลายข้าว, แกลบ) เข้าสต๊อกคลังโรงสีอัตโนมัติ"
      onClose={() => {
        if (!saving) onClose();
      }}
      onSubmit={() => {
        if (!saving) void handleSubmit();
      }}
      maxWidth="4xl"
      footer={
        <div className="flex w-full flex-wrap items-center justify-between gap-3">
          <div className="text-xs text-stone-600">
            ผลพลอยได้เข้าคลังโรงสี:{" "}
            <strong className="font-mono-num text-sm text-amber-800">
              {formatWeight(preview.millByproductsKg)} กก.
            </strong>
            {preview.customerByproductsKg > 0 && (
              <span className="ml-2 text-stone-500">
                (ลูกค้าเอากลับ {formatWeight(preview.customerByproductsKg)} กก.)
              </span>
            )}
          </div>
          <div className="flex items-center gap-2">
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
              className="inline-flex min-h-[44px] items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
            >
              {saving ? (
                <Spinner className="h-4 w-4" />
              ) : (
                <CheckCircle2 className="h-4 w-4" aria-hidden="true" />
              )}
              {saving ? "กำลังปิดรอบสี..." : "ยืนยันปิดรอบสีและนำเข้าสต๊อก"}
            </button>
          </div>
        </div>
      }
    >
      <div className="space-y-5">
        {/* Run Summary Strip */}
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">รายการในรอบ</div>
            <div className="mt-1 font-mono-num text-base font-bold text-stone-900">
              {preview.orderCount} ฝากสี · {preview.linkedBatchCount} โรงสี
            </div>
            <div className="text-[11px] text-stone-500">{preview.totalPaddyBags} ถุงฝากสี</div>
          </div>
          <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
            <div className="text-xs text-stone-500">ข้าวเปลือกชั่งรวม</div>
            <div className="mt-1 font-mono-num text-lg font-bold text-stone-900">
              {preview.combinedPaddyKg > 0 ? `${formatWeight(preview.combinedPaddyKg)} กก.` : "-"}
            </div>
          </div>
          <div className="rounded-xl border border-emerald-200 bg-emerald-50 p-3">
            <div className="text-xs font-semibold text-emerald-800">ข้าวสารรวมทั้งรอบ</div>
            <div className="mt-1 font-mono-num text-lg font-bold text-emerald-900">
              {formatWeight(preview.combinedMilledKg)} กก.
            </div>
          </div>
          <div className="rounded-xl border border-amber-200 bg-amber-50 p-3">
            <div className="text-xs font-semibold text-amber-800">อัตราข้าวสาร (% Yield)</div>
            <div className="mt-1 font-mono-num text-lg font-bold text-amber-900">
              {preview.combinedYield != null ? `${preview.combinedYield.toFixed(2)}%` : "-"}
            </div>
          </div>
        </div>

        {/* Byproduct Rows Editor */}
        <div className="space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h4 className="text-sm font-bold text-stone-900">
                บันทึกผลผลิตเพิ่มเติม (By-products)
              </h4>
              <p className="text-xs text-stone-500">
                เว้นว่างหรือใส่ 0 หากไม่มีผลผลิตชนิดนั้น ระบบจะนำเฉพาะรายการที่ติ๊ก &ldquo;เข้าคลังโรงสี&rdquo; เข้าสต๊อก
              </p>
            </div>
            <button
              type="button"
              onClick={() => addRow("other")}
              className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 text-xs font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
            >
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              เพิ่มรายการ
            </button>
          </div>

          <div className="overflow-x-auto rounded-xl border border-stone-200">
            <table className="w-full min-w-[700px] border-collapse text-left text-xs">
              <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                <tr>
                  <th className="px-3 py-2.5 font-semibold">ประเภท</th>
                  <th className="px-3 py-2.5 font-semibold">สินค้า (Master)</th>
                  <th className="px-3 py-2.5 font-semibold">คลังโรงสีปลายทาง</th>
                  <th className="px-3 py-2.5 text-right font-semibold">น้ำหนัก (กก.)</th>
                  <th className="px-3 py-2.5 text-center font-semibold">เข้าคลังโรงสี</th>
                  <th className="w-10 px-2 py-2.5" />
                </tr>
              </thead>
              <tbody className="divide-y divide-stone-100 bg-white">
                {rows.map((r) => (
                  <tr key={r.rowId} className="align-middle">
                    <td className="px-3 py-2">
                      <select
                        aria-label="ประเภทผลพลอยได้"
                        value={r.kind}
                        onChange={(e) => {
                          const nextKind = e.target.value as CmByproductKind;
                          updateRow(r.rowId, {
                            kind: nextKind,
                            product_name: r.product_id
                              ? r.product_name
                              : BYPRODUCT_DEFAULT_LABEL[nextKind],
                          });
                        }}
                        className="h-9 w-full rounded-lg border border-stone-300 bg-white px-2 text-xs text-stone-900 cursor-pointer"
                      >
                        {BYPRODUCT_KIND_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td className="px-3 py-2 min-w-[180px]">
                      <Autocomplete
                        size="sm"
                        ariaLabel="เลือกสินค้าผลพลอยได้"
                        options={productOptions}
                        value={r.product_id}
                        onChange={(val) => {
                          const found = products.find((p) => String(p.id) === val);
                          updateRow(r.rowId, {
                            product_id: val,
                            product_name: found ? found.name : BYPRODUCT_DEFAULT_LABEL[r.kind],
                            warehouse_id:
                              found?.default_warehouse_id &&
                              millWarehouses.some((w) => w.id === found.default_warehouse_id)
                                ? String(found.default_warehouse_id)
                                : r.warehouse_id,
                          });
                        }}
                        placeholder={r.product_name || "เลือกสินค้า..."}
                        clearable
                      />
                    </td>
                    <td className="px-3 py-2 min-w-[170px]">
                      <Autocomplete
                        size="sm"
                        ariaLabel="เลือกคลังโรงสีปลายทาง"
                        options={warehouseOptions}
                        value={r.warehouse_id}
                        onChange={(val) => updateRow(r.rowId, { warehouse_id: val })}
                        placeholder="เลือกคลังโรงสี..."
                        disabled={!r.belongs_to_mill}
                      />
                    </td>
                    <td className="px-3 py-2 w-28">
                      <input
                        type="number"
                        step="0.01"
                        min="0"
                        aria-label={`น้ำหนัก ${r.product_name} (กก.)`}
                        value={r.quantity_kg}
                        onChange={(e) => updateRow(r.rowId, { quantity_kg: e.target.value })}
                        placeholder="0.00"
                        className="h-9 w-full rounded-lg border border-stone-300 bg-white px-2.5 text-right font-mono-num text-xs font-semibold text-stone-900 focus:border-amber-700 focus:outline-none"
                      />
                    </td>
                    <td className="px-3 py-2 text-center">
                      <input
                        type="checkbox"
                        aria-label={`นำ ${r.product_name} เข้าสต๊อกคลังโรงสี`}
                        checked={r.belongs_to_mill}
                        onChange={(e) =>
                          updateRow(r.rowId, { belongs_to_mill: e.target.checked })
                        }
                        className="h-4 w-4 accent-amber-700 cursor-pointer"
                      />
                    </td>
                    <td className="px-2 py-2 text-center">
                      <button
                        type="button"
                        onClick={() => removeRow(r.rowId)}
                        aria-label="ลบรายการผลพลอยได้"
                        className="inline-flex h-8 w-8 items-center justify-center rounded-lg text-stone-400 hover:bg-red-50 hover:text-red-600 cursor-pointer"
                      >
                        <Trash2 className="h-4 w-4" aria-hidden="true" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>

        {/* Closing Remarks */}
        <div>
          <label htmlFor="cm-close-remarks" className="mb-1 block text-xs font-semibold text-stone-700">
            หมายเหตุปิดรอบสี (ไม่บังคับ)
          </label>
          <input
            id="cm-close-remarks"
            type="text"
            value={remarks}
            onChange={(e) => setRemarks(e.target.value)}
            placeholder="เช่น เครื่องสีทำงานปกติ, แยกแกลบเข้าโกดัง 2"
            className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
          />
        </div>
      </div>
    </Modal>
  );
}
