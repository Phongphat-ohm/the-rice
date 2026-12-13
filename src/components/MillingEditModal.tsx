import { useEffect, useMemo, useState } from "react";
import { AlertCircle, Plus, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { formatThaiDateTime, formatWeight } from "../lib/format";
import { previewMillingCalculation } from "../lib/milling";
import { swal } from "../lib/swal";
import type {
  MillingBatch,
  MillingLinePayload,
  Product,
  Warehouse,
  WarehouseStockRow,
} from "../types/models";
import { Modal } from "./Modal";
import { Spinner } from "./Loading";
import { Autocomplete } from "./Autocomplete";
import { MillingOutputRowsEditor, type OutputRowDraft } from "./MillingOutputRowsEditor";

interface InputRowDraft {
  key: string;
  warehouseId: number | "";
  productName: string;
  productId: number | null;
  productCategory: string;
  quantityKg: string;
}

interface Props {
  batch: MillingBatch | null;
  onClose: () => void;
  warehouses: Warehouse[];
  products: Product[];
  stockRows: WarehouseStockRow[];
  onSaved: (batch: MillingBatch) => void;
}

const REASON_PRESETS = [
  "กรอกน้ำหนักผลผลิตผิด",
  "ชั่งน้ำหนักใหม่",
  "เลือกคลังรับเข้าผิด",
  "ปรับยอดข้าวเปลือกเข้าสี",
];

export function MillingEditModal({
  batch,
  onClose,
  warehouses,
  products,
  stockRows,
  onSaved,
}: Props) {
  const activeWarehouses = useMemo(() => {
    const usedWhIds = new Set<number>([
      ...(batch?.inputs ?? []).map((i) => i.warehouse_id),
      ...(batch?.outputs ?? []).map((o) => o.warehouse_id),
    ]);
    return warehouses.filter((w) => w.is_active || usedWhIds.has(w.id));
  }, [warehouses, batch]);

  const buildInitialInputs = (b: MillingBatch | null): InputRowDraft[] =>
    (b?.inputs ?? []).map((inp, idx) => ({
      key: `in-${inp.id}-${idx}`,
      warehouseId: inp.warehouse_id,
      productName: inp.product_name_snapshot,
      productId: inp.product_id,
      productCategory: inp.product_category_snapshot,
      quantityKg: String(inp.quantity_kg),
    }));

  const buildInitialOutputs = (b: MillingBatch | null): OutputRowDraft[] =>
    (b?.outputs ?? []).map((out, idx) => {
      const resolvedProdId =
        out.product_id ??
        products.find((p) => p.name === out.product_name_snapshot)?.id ??
        "";
      return {
        key: `out-${out.id}-${idx}`,
        productId: resolvedProdId,
        warehouseId: out.warehouse_id,
        quantityKg: String(out.quantity_kg),
      };
    });

  const [inputs, setInputs] = useState<InputRowDraft[]>(() => buildInitialInputs(batch));
  const [outputs, setOutputs] = useState<OutputRowDraft[]>(() => buildInitialOutputs(batch));
  const [remarks, setRemarks] = useState(() => batch?.remarks ?? "");
  const [reason, setReason] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!batch) return;
    setInputs(buildInitialInputs(batch));
    setOutputs(buildInitialOutputs(batch));
    setRemarks(batch.remarks ?? "");
    setReason("");
  }, [batch]);

  const makeStockKey = (whId: number | "", prodId: number | null, prodName: string) =>
    `${whId}::${prodId != null ? `id:${prodId}` : `name:${prodName}`}`;

  // Original input totals per (warehouseId, productId/name) so effective available stock = currentStock + originalWithdrawn
  const originalInputMap = useMemo(() => {
    const map = new Map<string, number>();
    if (!batch) return map;
    for (const inp of batch.inputs ?? []) {
      const k = makeStockKey(inp.warehouse_id, inp.product_id, inp.product_name_snapshot);
      map.set(k, (map.get(k) ?? 0) + inp.quantity_kg);
    }
    return map;
  }, [batch]);

  const stockLookup = useMemo(() => {
    const map = new Map<string, WarehouseStockRow>();
    for (const s of stockRows) {
      map.set(makeStockKey(s.warehouse_id, s.product_id, s.product_name), s);
    }
    return map;
  }, [stockRows]);

  const demandByKey = useMemo(() => {
    const map = new Map<string, number>();
    for (const row of inputs) {
      if (row.warehouseId === "" || !row.productName) continue;
      const k = makeStockKey(row.warehouseId, row.productId, row.productName);
      map.set(k, (map.get(k) ?? 0) + (parseFloat(row.quantityKg) || 0));
    }
    return map;
  }, [inputs]);

  const stockViolations = useMemo(() => {
    const errs: string[] = [];
    for (const [k, newNeeded] of demandByKey.entries()) {
      const oldWithdrawn = originalInputMap.get(k) ?? 0;
      const currentAvail = stockLookup.get(k)?.total_kg ?? 0;
      const effectiveMax = currentAvail + oldWithdrawn;
      if (newNeeded > effectiveMax + 1e-6) {
        const [, prodName] = k.split("::");
        const whName = stockLookup.get(k)?.warehouse_name ?? "คลังที่เลือก";
        errs.push(
          `${prodName} (${whName}) เบิกได้สูงสุด ${formatWeight(effectiveMax)} กก. แต่กรอก ${formatWeight(newNeeded)} กก.`
        );
      }
    }
    return errs;
  }, [demandByKey, originalInputMap, stockLookup]);

  const totalInputKg = useMemo(
    () => inputs.reduce((acc, r) => acc + (parseFloat(r.quantityKg) || 0), 0),
    [inputs]
  );

  const isCompleted = batch?.status === "completed";

  const outputPreview = useMemo(() => {
    if (!isCompleted) return null;
    return previewMillingCalculation(
      totalInputKg,
      outputs.map((r) => {
        const prod = products.find((p) => p.id === r.productId);
        return {
          product_category: prod?.category ?? "other",
          quantity_kg: parseFloat(r.quantityKg) || 0,
        };
      })
    );
  }, [isCompleted, outputs, products, totalInputKg]);

  const updateInputRow = (idx: number, patch: Partial<InputRowDraft>) => {
    setInputs((prev) => prev.map((r, i) => (i === idx ? { ...r, ...patch } : r)));
  };

  const handleSubmit = async () => {
    if (!batch) return;
    if (!reason.trim()) {
      void swal.alertError("กรุณาระบุเหตุผลในการแก้ไข", "จำเป็นต้องระบุเหตุผลทุกครั้งเพื่อเก็บประวัติการแก้ไข");
      return;
    }
    if (stockViolations.length > 0) {
      void swal.alertError("สต็อกข้าวเปลือกไม่เพียงพอ", stockViolations[0]);
      return;
    }

    const inputPayloads: MillingLinePayload[] = [];
    for (let i = 0; i < inputs.length; i++) {
      const r = inputs[i];
      const qty = parseFloat(r.quantityKg) || 0;
      if (r.warehouseId === "" || !r.productName || qty <= 0) {
        void swal.alertError(
          "ข้อมูลข้าวเปลือกไม่ครบ",
          `กรุณาเลือกโกดัง ชนิดข้าว และระบุน้ำหนักมากกว่า 0 กก. ในแถวที่ ${i + 1}`
        );
        return;
      }
      inputPayloads.push({
        warehouse_id: Number(r.warehouseId),
        product_id: r.productId,
        product_name: r.productName,
        product_category: r.productCategory,
        quantity_kg: qty,
      });
    }

    let outputPayloads: MillingLinePayload[] | null = null;
    if (isCompleted) {
      if (outputs.length === 0) {
        void swal.alertError("ยังไม่มีรายการผลผลิต", "กรุณาระบุรายการผลผลิตอย่างน้อย 1 รายการ");
        return;
      }
      if (outputPreview?.exceedsInput) {
        void swal.alertError(
          "น้ำหนักผลผลิตเกินข้าวเปลือก",
          "น้ำหนักผลผลิตรวมต้องไม่มากกว่าน้ำหนักข้าวเปลือกที่เบิกเข้าสี"
        );
        return;
      }
      outputPayloads = [];
      for (let i = 0; i < outputs.length; i++) {
        const r = outputs[i];
        const qty = parseFloat(r.quantityKg) || 0;
        const prod = products.find((p) => p.id === r.productId);
        if (!prod || r.warehouseId === "" || qty <= 0) {
          void swal.alertError(
            "ข้อมูลผลผลิตไม่ครบ",
            `กรุณาเลือกสินค้า คลังรับเข้า และกรอกน้ำหนักมากกว่า 0 กก. ในแถวผลผลิตที่ ${i + 1}`
          );
          return;
        }
        outputPayloads.push({
          warehouse_id: Number(r.warehouseId),
          product_id: prod.id,
          product_name: prod.name,
          product_category: prod.category,
          quantity_kg: qty,
        });
      }
    }

    setSaving(true);
    try {
      const updated = await api.editMillingBatch({
        batch_id: batch.id,
        inputs: inputPayloads,
        outputs: outputPayloads,
        remarks,
        reason: reason.trim(),
      });
      void swal.toastSuccess(`บันทึกรายการแก้ไขรอบสี ${updated.batch_no} และปรับยอดสต็อกเรียบร้อย`);
      onSaved(updated);
      onClose();
    } catch (err) {
      void swal.alertError("แก้ไขรอบสีไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const canSubmit =
    !saving &&
    reason.trim().length > 0 &&
    stockViolations.length === 0 &&
    totalInputKg > 0 &&
    (!isCompleted || (outputs.length > 0 && !outputPreview?.exceedsInput));

  return (
    <Modal
      open={batch !== null}
      onClose={onClose}
      onSubmit={() => void handleSubmit()}
      maxWidth="4xl"
      title={batch ? `แก้ไขข้อมูลรอบสีข้าว: ${batch.batch_no}` : "แก้ไขข้อมูลรอบสีข้าว"}
      subtitle={
        batch
          ? `เริ่มสีเมื่อ ${formatThaiDateTime(batch.started_at)} | ระบบจะปรับยอดสต็อกส่วนต่างและบันทึกประวัติการแก้ไขอัตโนมัติ`
          : undefined
      }
      footer={
        <>
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-stone-300 bg-white px-4 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
          >
            ยกเลิก
          </button>
          <button
            type="submit"
            disabled={!canSubmit}
            className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-xs font-semibold text-white hover:bg-amber-800 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer transition"
          >
            {saving && <Spinner className="h-3.5 w-3.5" />}
            บันทึกการแก้ไขและปรับสต็อก
          </button>
        </>
      }
    >
      {batch && (
        <div className="space-y-5">
          {/* Mandatory edit reason */}
          <div className="rounded-xl border border-amber-200 bg-amber-50/70 p-3.5 space-y-2">
            <label
              htmlFor="milling-edit-reason"
              className="block text-xs font-bold text-amber-950"
            >
              เหตุผลในการแก้ไข * (จะถูกบันทึกในประวัติการแก้ไขและหมายเหตุการปรับสต็อก)
            </label>
            <input
              id="milling-edit-reason"
              type="text"
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              placeholder="เช่น ชั่งน้ำหนักรำละเอียดใหม่ ตัวเลขเดิมคลาดเคลื่อน"
              className="w-full rounded-xl border border-amber-300 bg-white px-3 py-2 text-xs text-stone-900 focus:border-amber-700 focus:outline-none"
            />
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[11px] font-medium text-amber-800">เลือกด่วน:</span>
              {REASON_PRESETS.map((preset) => (
                <button
                  key={preset}
                  type="button"
                  onClick={() => setReason(preset)}
                  className="rounded-lg border border-amber-200 bg-white px-2 py-0.5 text-[11px] font-medium text-amber-900 hover:bg-amber-100 cursor-pointer transition"
                >
                  {preset}
                </button>
              ))}
            </div>
          </div>

          {/* Inputs table */}
          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <h4 className="text-sm font-bold text-stone-900">1. รายการข้าวเปลือกที่เบิกเข้าสี</h4>
              <button
                type="button"
                onClick={() =>
                  setInputs((prev) => [
                    ...prev,
                    {
                      key: `new-in-${Date.now()}`,
                      warehouseId: activeWarehouses[0]?.id ?? "",
                      productName: "",
                      productId: null,
                      productCategory: "paddy",
                      quantityKg: "",
                    },
                  ])
                }
                className="inline-flex items-center gap-1 rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
              >
                <Plus className="h-3.5 w-3.5" />
                เพิ่มแถวข้าวเปลือก
              </button>
            </div>

            <div className="overflow-x-auto rounded-xl border border-stone-200 bg-white">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                  <tr>
                    <th className="px-3 py-2 font-semibold w-8 text-center">#</th>
                    <th className="px-3 py-2 font-semibold min-w-[170px]">คลังต้นทาง</th>
                    <th className="px-3 py-2 font-semibold min-w-[220px]">ชนิดข้าว</th>
                    <th className="px-3 py-2 font-semibold w-36 text-right">เบิกเข้าสี (กก.)</th>
                    <th className="px-2 py-2 w-10" />
                  </tr>
                </thead>
                <tbody className="divide-y divide-stone-100">
                  {inputs.map((row, idx) => {
                    // Available stock options in this warehouse + keep currently selected product even if remaining is 0
                    const whStocks = stockRows.filter(
                      (s) =>
                        s.warehouse_id === row.warehouseId &&
                        (s.total_kg > 0.001 || s.product_name === row.productName)
                    );
                    const hasCurrentInList = whStocks.some(
                      (s) => s.product_name === row.productName
                    );
                    const stockOptions = [
                      ...whStocks.map((s) => {
                        const orig =
                          originalInputMap.get(`${s.warehouse_id}::${s.product_name}`) ?? 0;
                        return {
                          value: s.product_name,
                          label: s.product_name,
                          sublabel: `เบิกได้สูงสุด ${formatWeight(s.total_kg + orig)} กก.`,
                        };
                      }),
                      ...(!hasCurrentInList && row.productName
                        ? [
                            {
                              value: row.productName,
                              label: row.productName,
                              sublabel: `ยอดเดิมในรอบนี้ ${formatWeight(
                                originalInputMap.get(`${row.warehouseId}::${row.productName}`) ?? 0
                              )} กก.`,
                            },
                          ]
                        : []),
                    ];

                    return (
                      <tr key={row.key}>
                        <td className="px-3 py-2 text-center font-mono-num text-stone-500">
                          {idx + 1}
                        </td>
                        <td className="px-3 py-2">
                          <Autocomplete
                            size="sm"
                            ariaLabel={`คลังต้นทางแถวที่ ${idx + 1}`}
                            value={row.warehouseId}
                            placeholder="ค้นหาโกดัง..."
                            options={activeWarehouses.map((w) => ({
                              value: w.id,
                              label: `${w.code} : ${w.name}`,
                              sublabel: w.location || undefined,
                            }))}
                            onChange={(val) =>
                              updateInputRow(idx, {
                                warehouseId: val ? Number(val) : "",
                                productName: "",
                                productId: null,
                              })
                            }
                          />
                        </td>
                        <td className="px-3 py-2">
                          <Autocomplete
                            size="sm"
                            ariaLabel={`ชนิดข้าวแถวที่ ${idx + 1}`}
                            value={row.productName}
                            disabled={row.warehouseId === ""}
                            placeholder="พิมพ์ค้นหาชนิดข้าว..."
                            options={stockOptions}
                            onChange={(val) => {
                              const found = stockRows.find(
                                (s) =>
                                  s.warehouse_id === row.warehouseId && s.product_name === val
                              );
                              updateInputRow(idx, {
                                productName: val,
                                productId: found?.product_id ?? row.productId,
                                productCategory: found?.product_category ?? row.productCategory,
                              });
                            }}
                          />
                        </td>
                        <td className="px-3 py-2">
                          <input
                            type="number"
                            min="0"
                            step="0.01"
                            aria-label={`น้ำหนักข้าวเปลือกแถวที่ ${idx + 1}`}
                            value={row.quantityKg}
                            onChange={(e) => updateInputRow(idx, { quantityKg: e.target.value })}
                            className="w-full rounded-lg border border-stone-300 bg-white px-2.5 py-1.5 text-right font-mono-num text-xs focus:border-amber-600 focus:outline-none"
                          />
                        </td>
                        <td className="px-2 py-2 text-center">
                          <button
                            type="button"
                            disabled={inputs.length <= 1}
                            onClick={() => setInputs((prev) => prev.filter((_, i) => i !== idx))}
                            aria-label={`ลบแถวข้าวเปลือกที่ ${idx + 1}`}
                            className="rounded-lg p-1.5 text-stone-400 hover:bg-rose-50 hover:text-rose-600 disabled:opacity-30 cursor-pointer"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>

            {stockViolations.length > 0 && (
              <div className="flex items-start gap-2 rounded-xl border border-rose-300 bg-rose-50 px-3.5 py-2.5 text-xs text-rose-800">
                <AlertCircle className="h-4 w-4 shrink-0 text-rose-600 mt-0.5" />
                <div>{stockViolations[0]}</div>
              </div>
            )}
          </div>

          {/* Outputs table (only when batch is completed) */}
          {isCompleted ? (
            <div className="border-t border-stone-200 pt-4">
              <MillingOutputRowsEditor
                totalInputKg={totalInputKg}
                rows={outputs}
                onChange={setOutputs}
                products={products}
                warehouses={warehouses}
              />
            </div>
          ) : (
            <div className="rounded-xl border border-stone-200 bg-stone-50 px-3.5 py-2.5 text-xs text-stone-600">
              รอบสีนี้ยังอยู่ในสถานะ <span className="font-bold text-amber-800">กำลังสี</span> สามารถแก้ไขรายการข้าวเปลือกที่เบิกและหมายเหตุได้ (หากต้องการบันทึกผลผลิตหลังสีเสร็จ ให้กดปุ่ม "บันทึกผลสี")
            </div>
          )}

          <div>
            <label
              htmlFor="milling-edit-remarks"
              className="mb-1 block text-xs font-semibold text-stone-700"
            >
              หมายเหตุรอบสี
            </label>
            <input
              id="milling-edit-remarks"
              type="text"
              value={remarks}
              onChange={(e) => setRemarks(e.target.value)}
              className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs text-stone-900 focus:border-amber-600 focus:outline-none"
            />
          </div>
        </div>
      )}
    </Modal>
  );
}
