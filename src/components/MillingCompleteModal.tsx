import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { formatThaiDateTime, formatWeight } from "../lib/format";
import { previewMillingCalculation } from "../lib/milling";
import { swal } from "../lib/swal";
import type { MillingBatch, MillingLinePayload, Product, Warehouse } from "../types/models";
import { Modal } from "./Modal";
import { Spinner } from "./Loading";
import { MillingOutputRowsEditor, type OutputRowDraft } from "./MillingOutputRowsEditor";

interface Props {
  batch: MillingBatch | null;
  onClose: () => void;
  products: Product[];
  warehouses: Warehouse[];
  onCompleted: (batch: MillingBatch) => void;
}

export function MillingCompleteModal({
  batch,
  onClose,
  products,
  warehouses,
  onCompleted,
}: Props) {
  const [rows, setRows] = useState<OutputRowDraft[]>([]);
  const [remarks, setRemarks] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!batch) return;
    setRemarks(batch.remarks);

    // Pre-populate 1 blank rice row if active milled_rice product exists so operator can start typing quickly.
    const activeProducts = products.filter((p) => p.is_active);
    const activeWarehouses = warehouses.filter((w) => w.is_active);
    const defaultRice = activeProducts.find((p) => p.category === "milled_rice");
    setRows([
      {
        key: `init-${batch.id}`,
        productId: defaultRice?.id ?? "",
        warehouseId: defaultRice?.default_warehouse_id ?? activeWarehouses[0]?.id ?? "",
        quantityKg: "",
      },
    ]);
  }, [batch, products, warehouses]);

  const preview = useMemo(() => {
    if (!batch) return null;
    const activeProducts = products.filter((p) => p.is_active);
    return previewMillingCalculation(
      batch.total_input_kg,
      rows.map((r) => {
        const prod = activeProducts.find((p) => p.id === r.productId);
        return {
          product_category: prod?.category ?? "other",
          quantity_kg: parseFloat(r.quantityKg) || 0,
        };
      })
    );
  }, [batch, rows, products]);

  const handleSubmit = async () => {
    if (!batch) return;
    if (rows.length === 0) {
      void swal.alertError("ยังไม่มีรายการผลผลิต", "กรุณาเพิ่มรายการผลผลิตอย่างน้อย 1 รายการ");
      return;
    }
    if (preview?.exceedsInput) {
      void swal.alertError(
        "น้ำหนักผลผลิตเกินข้าวเปลือก",
        "น้ำหนักผลผลิตรวมต้องไม่มากกว่าน้ำหนักข้าวเปลือกที่เบิกเข้าสี"
      );
      return;
    }

    const outputs: MillingLinePayload[] = [];
    for (let i = 0; i < rows.length; i++) {
      const r = rows[i];
      const qty = parseFloat(r.quantityKg) || 0;
      const prod = products.find((p) => p.id === r.productId);
      if (!prod || r.warehouseId === "" || qty <= 0) {
        void swal.alertError(
          "ข้อมูลผลผลิตไม่ครบ",
          `กรุณาเลือกสินค้า คลังรับเข้า และกรอกน้ำหนักมากกว่า 0 กก. ในแถวที่ ${i + 1}`
        );
        return;
      }
      outputs.push({
        warehouse_id: Number(r.warehouseId),
        product_id: prod.id,
        product_name: prod.name,
        product_category: prod.category,
        quantity_kg: qty,
      });
    }

    setSaving(true);
    try {
      const updated = await api.completeMillingBatch({
        batch_id: batch.id,
        outputs,
        remarks,
      });
      void swal.toastSuccess(`บันทึกผลสีรอบ ${updated.batch_no} และรับเข้าคลังเรียบร้อย`);
      onCompleted(updated);
      onClose();
    } catch (err) {
      void swal.alertError("บันทึกผลสีไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={batch !== null}
      onClose={onClose}
      onSubmit={() => void handleSubmit()}
      maxWidth="4xl"
      title={batch ? `บันทึกผลหลังสีเสร็จ: ${batch.batch_no}` : "บันทึกผลหลังสีเสร็จ"}
      subtitle={
        batch
          ? `เริ่มสีเมื่อ ${formatThaiDateTime(batch.started_at)} | ข้าวเปลือกเข้าสีรวม ${formatWeight(batch.total_input_kg)} กก.`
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
            disabled={saving || !preview || preview.exceedsInput || preview.totalOutputKg <= 0}
            className="inline-flex items-center gap-2 rounded-xl bg-emerald-700 px-4 py-2 text-xs font-semibold text-white hover:bg-emerald-800 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer transition"
          >
            {saving && <Spinner className="h-3.5 w-3.5" />}
            บันทึกผลผลิตและรับเข้าคลัง
          </button>
        </>
      }
    >
      {batch && (
        <div className="space-y-5">
          {/* Summary of paddy withdrawn */}
          <div className="rounded-xl border border-stone-200 bg-stone-50/80 p-3.5">
            <div className="mb-2 text-xs font-bold text-stone-700">
              ข้าวเปลือกที่เบิกเข้าสี ({batch.inputs.length} รายการ)
            </div>
            <div className="flex flex-wrap gap-2">
              {batch.inputs.map((inp) => (
                <div
                  key={inp.id}
                  className="rounded-lg border border-stone-200 bg-white px-3 py-1.5 text-xs text-stone-800"
                >
                  <span className="font-semibold">{inp.product_name_snapshot}</span>
                  <span className="text-stone-500"> ({inp.warehouse_name_snapshot})</span>
                  <span className="ml-2 font-mono-num font-bold text-amber-800">
                    {formatWeight(inp.quantity_kg)} กก.
                  </span>
                </div>
              ))}
            </div>
          </div>

          <MillingOutputRowsEditor
            totalInputKg={batch.total_input_kg}
            rows={rows}
            onChange={setRows}
            products={products}
            warehouses={warehouses}
          />

          <div>
            <label htmlFor="milling-complete-remarks" className="mb-1 block text-xs font-semibold text-stone-700">
              หมายเหตุเพิ่มเติม
            </label>
            <input
              id="milling-complete-remarks"
              type="text"
              value={remarks}
              onChange={(e) => setRemarks(e.target.value)}
              placeholder="บันทึกเพิ่มเติมหลังสีเสร็จ (ถ้ามี)"
              className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs text-stone-900 focus:border-amber-600 focus:outline-none"
            />
          </div>
        </div>
      )}
    </Modal>
  );
}
