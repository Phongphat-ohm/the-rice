import { useEffect, useMemo, useState } from "react";
import { AlertCircle, Plus, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { formatWeight } from "../lib/format";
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
  open: boolean;
  onClose: () => void;
  warehouses: Warehouse[];
  products: Product[];
  stockRows: WarehouseStockRow[];
  runId?: number | null;
  runNo?: string | null;
  onSaved: (batch: MillingBatch) => void;
}

function makeEmptyInputRow(defaultWhId: number | ""): InputRowDraft {
  return {
    key: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    warehouseId: defaultWhId,
    productName: "",
    productId: null,
    productCategory: "paddy",
    quantityKg: "",
  };
}

export function MillingStartModal({
  open,
  onClose,
  warehouses,
  products,
  stockRows,
  runId = null,
  runNo = null,
  onSaved,
}: Props) {
  const activeWarehouses = useMemo(() => warehouses.filter((w) => w.is_active), [warehouses]);
  const positiveStocks = useMemo(() => stockRows.filter((s) => s.total_kg > 0.001), [stockRows]);

  const [inputs, setInputs] = useState<InputRowDraft[]>([]);
  const [completeNow, setCompleteNow] = useState(false);
  const [outputs, setOutputs] = useState<OutputRowDraft[]>([]);
  const [remarks, setRemarks] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    const defaultWh =
      positiveStocks.find((s) => s.product_category === "paddy")?.warehouse_id ??
      positiveStocks[0]?.warehouse_id ??
      activeWarehouses[0]?.id ??
      "";
    setInputs([makeEmptyInputRow(defaultWh)]);
    setCompleteNow(false);
    setOutputs([]);
    setRemarks("");
  }, [open, activeWarehouses, positiveStocks]);

  const stockLookup = useMemo(() => {
    const map = new Map<string, WarehouseStockRow>();
    for (const s of stockRows) {
      map.set(`${s.warehouse_id}::${s.product_name}`, s);
    }
    return map;
  }, [stockRows]);

  const demandByKey = useMemo(() => {
    const map = new Map<string, number>();
    for (const row of inputs) {
      if (row.warehouseId === "" || !row.productName) continue;
      const k = `${row.warehouseId}::${row.productName}`;
      const qty = parseFloat(row.quantityKg) || 0;
      map.set(k, (map.get(k) ?? 0) + qty);
    }
    return map;
  }, [inputs]);

  const totalInputKg = useMemo(
    () => inputs.reduce((acc, r) => acc + (parseFloat(r.quantityKg) || 0), 0),
    [inputs]
  );

  const stockViolations = useMemo(() => {
    const errs: string[] = [];
    for (const [k, needed] of demandByKey.entries()) {
      const stock = stockLookup.get(k);
      const available = stock?.total_kg ?? 0;
      if (needed > available + 1e-6) {
        const [, prodName] = k.split("::");
        const whName = stock?.warehouse_name ?? "คลังที่เลือก";
        errs.push(
          `${prodName} (${whName}) คงเหลือ ${formatWeight(available)} กก. แต่กรอกเบิก ${formatWeight(needed)} กก.`
        );
      }
    }
    return errs;
  }, [demandByKey, stockLookup]);

  const outputPreview = useMemo(() => {
    if (!completeNow) return null;
    const activeProducts = products.filter((p) => p.is_active);
    return previewMillingCalculation(
      totalInputKg,
      outputs.map((r) => {
        const prod = activeProducts.find((p) => p.id === r.productId);
        return {
          product_category: prod?.category ?? "other",
          quantity_kg: parseFloat(r.quantityKg) || 0,
        };
      })
    );
  }, [completeNow, outputs, products, totalInputKg]);

  const updateInputRow = (idx: number, patch: Partial<InputRowDraft>) => {
    setInputs((prev) => prev.map((r, i) => (i === idx ? { ...r, ...patch } : r)));
  };

  const handleSubmit = async () => {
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
          "ข้อมูลเบิกข้าวเปลือกไม่ครบ",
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
    if (completeNow) {
      if (outputs.length === 0) {
        void swal.alertError(
          "ยังไม่มีรายการผลผลิต",
          "กรุณาเพิ่มรายการผลผลิตที่ได้หลังสีอย่างน้อย 1 รายการ หรือปิดโหมดบันทึกจบในครั้งเดียว"
        );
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
      const batch = await api.startMillingBatch({
        run_id: runId ?? null,
        inputs: inputPayloads,
        outputs: outputPayloads,
        remarks,
      });
      void swal.toastSuccess(
        completeNow
          ? `บันทึกรอบสี ${batch.batch_no} และรับผลผลิตเข้าคลังเรียบร้อย`
          : `เปิดรอบสี ${batch.batch_no} และตัดสต็อกข้าวเปลือกเรียบร้อย`
      );
      onSaved(batch);
      onClose();
    } catch (err) {
      void swal.alertError("บันทึกรอบสีไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const canSubmit =
    !saving &&
    stockViolations.length === 0 &&
    totalInputKg > 0 &&
    (!completeNow || (outputs.length > 0 && !outputPreview?.exceedsInput));

  return (
    <Modal
      open={open}
      onClose={onClose}
      onSubmit={() => void handleSubmit()}
      maxWidth="4xl"
      title={runNo ? `เบิกสต๊อกโรงสีเข้าสี (ผูกกับรอบ ${runNo})` : "เปิดรอบการสีข้าวใหม่ (เบิกสต๊อกโรงสี)"}
      subtitle="เบิกข้าวเปลือกจากคลังเข้าสู่โรงสี (ระบบตรวจสต็อกคงเหลือจริงแบบ Strict Block)"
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
            {completeNow ? "บันทึกเบิกและปิดรอบสีทันที" : "ยืนยันเบิกเข้าสี (กำลังสี)"}
          </button>
        </>
      }
    >
      <div className="space-y-5">
        {/* Section 1: Paddy inputs */}
        <div className="space-y-2.5">
          <div className="flex items-center justify-between">
            <div>
              <h4 className="text-sm font-bold text-stone-900">1. รายการข้าวเปลือกที่เบิกเข้าสี</h4>
              <p className="text-xs text-stone-500">
                สามารถเพิ่มหลายแถวเพื่อผสมข้าวเปลือกจากหลายคลังหรือหลายชนิดในรอบเดียวได้
              </p>
            </div>
            <button
              type="button"
              onClick={() =>
                setInputs((prev) => [
                  ...prev,
                  makeEmptyInputRow(prev[prev.length - 1]?.warehouseId ?? activeWarehouses[0]?.id ?? ""),
                ])
              }
              className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer transition"
            >
              <Plus className="h-3.5 w-3.5" />
              เพิ่มชนิดข้าว / คลัง
            </button>
          </div>

          <div className="overflow-x-auto rounded-xl border border-stone-200 bg-white">
            <table className="w-full text-left text-xs">
              <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                <tr>
                  <th className="px-3 py-2.5 font-semibold w-8 text-center">#</th>
                  <th className="px-3 py-2.5 font-semibold min-w-[170px]">คลังต้นทาง</th>
                  <th className="px-3 py-2.5 font-semibold min-w-[220px]">ชนิดข้าวที่มีสต็อกในคลัง</th>
                  <th className="px-3 py-2.5 font-semibold w-32 text-right">คงเหลือ (กก.)</th>
                  <th className="px-3 py-2.5 font-semibold w-36 text-right">เบิกเข้าสี (กก.)</th>
                  <th className="px-2 py-2.5 w-10" />
                </tr>
              </thead>
              <tbody className="divide-y divide-stone-100">
                {inputs.map((row, idx) => {
                  const whStocks = positiveStocks.filter((s) => s.warehouse_id === row.warehouseId);
                  const currentStock =
                    row.warehouseId !== "" && row.productName
                      ? stockLookup.get(`${row.warehouseId}::${row.productName}`)
                      : undefined;
                  const available = currentStock?.total_kg ?? 0;
                  const totalDemand =
                    row.warehouseId !== "" && row.productName
                      ? demandByKey.get(`${row.warehouseId}::${row.productName}`) ?? 0
                      : 0;
                  const isOver = totalDemand > available + 1e-6;

                  return (
                    <tr key={row.key} className="hover:bg-stone-50/70">
                      <td className="px-3 py-2 text-center font-mono-num text-stone-500">{idx + 1}</td>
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
                              productCategory: "paddy",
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
                          placeholder={
                            whStocks.length === 0
                              ? "ไม่มีสต็อกคงเหลือในคลังนี้"
                              : "พิมพ์ค้นหาชนิดข้าว..."
                          }
                          emptyText="ไม่พบข้าวที่มีสต็อกในคลังนี้"
                          options={whStocks.map((s) => ({
                            value: s.product_name,
                            label: s.product_name,
                            sublabel: `คงเหลือ ${formatWeight(s.total_kg)} กก.`,
                          }))}
                          onChange={(val) => {
                            const selected = whStocks.find((s) => s.product_name === val);
                            updateInputRow(idx, {
                              productName: selected?.product_name ?? "",
                              productId: selected?.product_id ?? null,
                              productCategory: selected?.product_category ?? "paddy",
                            });
                          }}
                        />
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num font-semibold text-stone-600">
                        {row.productName ? formatWeight(available) : "-"}
                      </td>
                      <td className="px-3 py-2">
                        <input
                          type="number"
                          min="0"
                          step="0.01"
                          placeholder="0.00"
                          aria-label={`น้ำหนักเบิกแถวที่ ${idx + 1}`}
                          value={row.quantityKg}
                          onChange={(e) => updateInputRow(idx, { quantityKg: e.target.value })}
                          className={`w-full rounded-lg border px-2.5 py-1.5 text-right font-mono-num text-xs focus:outline-none ${
                            isOver
                              ? "border-rose-500 bg-rose-50 text-rose-900"
                              : "border-stone-300 bg-white text-stone-900 focus:border-amber-600"
                          }`}
                        />
                      </td>
                      <td className="px-2 py-2 text-center">
                        <button
                          type="button"
                          disabled={inputs.length <= 1}
                          onClick={() => setInputs((prev) => prev.filter((_, i) => i !== idx))}
                          aria-label={`ลบแถวข้าวเปลือกที่ ${idx + 1}`}
                          className="rounded-lg p-1.5 text-stone-400 hover:bg-rose-50 hover:text-rose-600 disabled:opacity-30 disabled:cursor-not-allowed cursor-pointer transition"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
              <tfoot className="border-t border-stone-200 bg-stone-50/80">
                <tr>
                  <td colSpan={4} className="px-3 py-2 text-right text-xs font-bold text-stone-700">
                    รวมน้ำหนักข้าวเปลือกเข้าสีทั้งหมด
                  </td>
                  <td className="px-3 py-2 text-right font-mono-num text-sm font-bold text-amber-800">
                    {formatWeight(totalInputKg)} กก.
                  </td>
                  <td />
                </tr>
              </tfoot>
            </table>
          </div>

          {stockViolations.length > 0 && (
            <div className="flex items-start gap-2 rounded-xl border border-rose-300 bg-rose-50 px-3.5 py-2.5 text-xs text-rose-800">
              <AlertCircle className="h-4 w-4 shrink-0 text-rose-600 mt-0.5" />
              <div className="space-y-0.5">
                <div className="font-bold">ไม่สามารถเบิกเกินสต็อกที่มีในคลังได้:</div>
                {stockViolations.map((msg) => (
                  <div key={msg}>{msg}</div>
                ))}
              </div>
            </div>
          )}
        </div>

        {/* Section 2: Remarks & 1-step toggle */}
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="milling-start-remarks" className="mb-1 block text-xs font-semibold text-stone-700">
              หมายเหตุรอบสี (ไม่บังคับ)
            </label>
            <input
              id="milling-start-remarks"
              type="text"
              value={remarks}
              onChange={(e) => setRemarks(e.target.value)}
              placeholder="เช่น สีรอบเช้า, เครื่องสี 1, ความชื้น 14%"
              className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs text-stone-900 focus:border-amber-600 focus:outline-none"
            />
          </div>
          <div className="flex items-end">
            <label className="flex w-full items-center gap-2.5 rounded-xl border border-amber-200 bg-amber-50/60 px-3.5 py-2.5 text-xs font-semibold text-amber-950 cursor-pointer">
              <input
                type="checkbox"
                checked={completeNow}
                onChange={(e) => setCompleteNow(e.target.checked)}
                className="h-4 w-4 rounded border-stone-300 accent-amber-700 cursor-pointer"
              />
              <span>บันทึกผลหลังสีเสร็จเลย (จบในครั้งเดียว 1 ขั้นตอน)</span>
            </label>
          </div>
        </div>

        {/* Section 3: Optional outputs for 1-step mode */}
        {completeNow && (
          <div className="border-t border-stone-200 pt-4">
            <MillingOutputRowsEditor
              totalInputKg={totalInputKg}
              rows={outputs}
              onChange={setOutputs}
              products={products}
              warehouses={warehouses}
            />
          </div>
        )}
      </div>
    </Modal>
  );
}
