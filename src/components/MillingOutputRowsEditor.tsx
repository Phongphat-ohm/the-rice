import { Plus, Trash2, AlertCircle } from "lucide-react";
import type { Product, Warehouse } from "../types/models";
import { categoryLabel, formatWeight } from "../lib/format";
import { previewMillingCalculation } from "../lib/milling";
import { Autocomplete } from "./Autocomplete";

export interface OutputRowDraft {
  key: string;
  productId: number | "";
  warehouseId: number | "";
  quantityKg: string;
}

interface Props {
  totalInputKg: number;
  rows: OutputRowDraft[];
  onChange: (rows: OutputRowDraft[]) => void;
  products: Product[];
  warehouses: Warehouse[];
}

const QUICK_PRESETS: {
  label: string;
  matchName?: string;
  category: Product["category"];
}[] = [
  { label: "+ ข้าวสาร", category: "milled_rice" },
  { label: "+ ปลายข้าว", category: "broken_rice" },
  { label: "+ รำหยาบ", matchName: "หยาบ", category: "bran" },
  { label: "+ รำละเอียด", matchName: "ละเอียด", category: "bran" },
  { label: "+ แกลบ", category: "husk" },
];

export function MillingOutputRowsEditor({
  totalInputKg,
  rows,
  onChange,
  products,
  warehouses,
}: Props) {
  const usedProdIds = new Set(rows.map((r) => r.productId).filter((v): v is number => typeof v === "number"));
  const usedWhIds = new Set(rows.map((r) => r.warehouseId).filter((v): v is number => typeof v === "number"));
  const activeProducts = products.filter((p) => p.is_active || usedProdIds.has(p.id));
  const activeWarehouses = warehouses.filter((w) => w.is_active || usedWhIds.has(w.id));
  const fallbackWhId = activeWarehouses[0]?.id ?? "";

  const preview = previewMillingCalculation(
    totalInputKg,
    rows.map((r) => {
      const prod = activeProducts.find((p) => p.id === r.productId);
      return {
        product_category: prod?.category ?? "other",
        quantity_kg: parseFloat(r.quantityKg) || 0,
      };
    })
  );

  const addRowWithProduct = (prod?: Product) => {
    const whId = prod?.default_warehouse_id ?? fallbackWhId;
    onChange([
      ...rows,
      {
        key: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
        productId: prod?.id ?? "",
        warehouseId: whId,
        quantityKg: "",
      },
    ]);
  };

  const handleQuickAdd = (preset: (typeof QUICK_PRESETS)[number]) => {
    let matched: Product | undefined;
    if (preset.matchName) {
      matched = activeProducts.find(
        (p) => p.category === preset.category && p.name.includes(preset.matchName!)
      );
    }
    if (!matched) {
      matched = activeProducts.find((p) => p.category === preset.category);
    }
    addRowWithProduct(matched);
  };

  const updateRow = (index: number, patch: Partial<OutputRowDraft>) => {
    const next = rows.map((row, idx) => (idx === index ? { ...row, ...patch } : row));
    onChange(next);
  };

  const removeRow = (index: number) => {
    onChange(rows.filter((_, idx) => idx !== index));
  };

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h4 className="text-sm font-bold text-stone-900">รายการผลผลิตที่ได้หลังสี (รับเข้าคลัง)</h4>
          <p className="text-xs text-stone-500">
            เลือกสินค้าและคลังปลายทางที่จะรับเข้า ระบบจะคำนวณสัดส่วนและน้ำหนักหายให้อัตโนมัติ
          </p>
        </div>
        <button
          type="button"
          onClick={() => addRowWithProduct()}
          className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer transition"
        >
          <Plus className="h-3.5 w-3.5" />
          เพิ่มแถวว่าง
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        <span className="text-[11px] font-semibold text-stone-500 mr-1">เพิ่มด่วน:</span>
        {QUICK_PRESETS.map((preset) => (
          <button
            key={preset.label}
            type="button"
            onClick={() => handleQuickAdd(preset)}
            className="rounded-lg border border-amber-200 bg-amber-50/80 px-2.5 py-1 text-xs font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer transition"
          >
            {preset.label}
          </button>
        ))}
      </div>

      <div className="overflow-x-auto rounded-xl border border-stone-200 bg-white">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
            <tr>
              <th className="px-3 py-2.5 font-semibold w-8 text-center">#</th>
              <th className="px-3 py-2.5 font-semibold min-w-[200px]">สินค้าที่ได้</th>
              <th className="px-3 py-2.5 font-semibold min-w-[160px]">คลังรับเข้า</th>
              <th className="px-3 py-2.5 font-semibold w-36 text-right">น้ำหนัก (กก.)</th>
              <th className="px-3 py-2.5 font-semibold w-24 text-right">สัดส่วน %</th>
              <th className="px-2 py-2.5 w-10" />
            </tr>
          </thead>
          <tbody className="divide-y divide-stone-100">
            {rows.length === 0 ? (
              <tr>
                <td colSpan={6} className="px-4 py-6 text-center text-stone-500">
                  ยังไม่มีรายการผลผลิต กดปุ่มเพิ่มด่วนด้านบนหรือ "เพิ่มแถวว่าง" เพื่อเริ่มกรอก
                </td>
              </tr>
            ) : (
              rows.map((row, idx) => {
                const rowPct = preview.rowYieldPercents[idx] ?? 0;
                return (
                  <tr key={row.key} className="hover:bg-stone-50/70">
                    <td className="px-3 py-2 text-center font-mono-num text-stone-500">{idx + 1}</td>
                    <td className="px-3 py-2">
                      <Autocomplete
                        size="sm"
                        ariaLabel={`สินค้าผลผลิตแถวที่ ${idx + 1}`}
                        value={row.productId}
                        placeholder="ค้นหาสินค้า..."
                        options={activeProducts.map((p) => ({
                          value: p.id,
                          label: `${p.code} : ${p.name}`,
                          sublabel: categoryLabel(p.category),
                        }))}
                        onChange={(val) => {
                          const pid = val ? Number(val) : "";
                          const prod = activeProducts.find((p) => p.id === pid);
                          updateRow(idx, {
                            productId: pid,
                            warehouseId: prod?.default_warehouse_id ?? row.warehouseId ?? fallbackWhId,
                          });
                        }}
                      />
                    </td>
                    <td className="px-3 py-2">
                      <Autocomplete
                        size="sm"
                        ariaLabel={`คลังรับเข้าแถวที่ ${idx + 1}`}
                        value={row.warehouseId}
                        placeholder="ค้นหาโกดัง..."
                        options={activeWarehouses.map((w) => ({
                          value: w.id,
                          label: `${w.code} : ${w.name}`,
                          sublabel: w.location || undefined,
                        }))}
                        onChange={(val) =>
                          updateRow(idx, {
                            warehouseId: val ? Number(val) : "",
                          })
                        }
                      />
                    </td>
                    <td className="px-3 py-2">
                      <input
                        type="number"
                        min="0"
                        step="0.01"
                        placeholder="0.00"
                        aria-label={`น้ำหนักผลผลิตแถวที่ ${idx + 1}`}
                        value={row.quantityKg}
                        onChange={(e) => updateRow(idx, { quantityKg: e.target.value })}
                        className="w-full rounded-lg border border-stone-300 bg-white px-2.5 py-1.5 text-right font-mono-num text-xs text-stone-900 focus:border-amber-600 focus:outline-none"
                      />
                    </td>
                    <td className="px-3 py-2 text-right font-mono-num font-semibold text-stone-700">
                      {rowPct.toFixed(2)}%
                    </td>
                    <td className="px-2 py-2 text-center">
                      <button
                        type="button"
                        onClick={() => removeRow(idx)}
                        aria-label={`ลบแถวผลผลิตที่ ${idx + 1}`}
                        className="rounded-lg p-1.5 text-stone-400 hover:bg-rose-50 hover:text-rose-600 cursor-pointer transition"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>

      {/* Live balance & loss strip */}
      <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
        <div className="rounded-xl border border-stone-200 bg-stone-50 px-3 py-2">
          <div className="text-[11px] text-stone-500">ข้าวเปลือกเข้าสี</div>
          <div className="font-mono-num text-sm font-bold text-stone-900">
            {formatWeight(preview.totalInputKg)} กก.
          </div>
        </div>
        <div className="rounded-xl border border-emerald-200 bg-emerald-50/70 px-3 py-2">
          <div className="text-[11px] text-emerald-800">ผลผลิตรวม</div>
          <div className="font-mono-num text-sm font-bold text-emerald-900">
            {formatWeight(preview.totalOutputKg)} กก.
          </div>
          <div className="font-mono-num text-[11px] text-emerald-700">
            Yield {preview.yieldPercent.toFixed(2)}%
          </div>
        </div>
        <div className="rounded-xl border border-amber-200 bg-amber-50/70 px-3 py-2">
          <div className="text-[11px] text-amber-800">อัตราข้าวสาร</div>
          <div className="font-mono-num text-sm font-bold text-amber-900">
            {formatWeight(preview.milledRiceKg)} กก.
          </div>
          <div className="font-mono-num text-[11px] text-amber-700">
            {preview.milledRicePercent.toFixed(2)}%
          </div>
        </div>
        <div
          className={`rounded-xl border px-3 py-2 ${
            preview.exceedsInput
              ? "border-rose-300 bg-rose-100/80"
              : "border-rose-200 bg-rose-50/70"
          }`}
        >
          <div className="text-[11px] text-rose-800">น้ำหนักหาย (Loss)</div>
          <div className="font-mono-num text-sm font-bold text-rose-900">
            {preview.exceedsInput ? "เกินน้ำหนักเข้า!" : `${formatWeight(preview.lossKg)} กก.`}
          </div>
          <div className="font-mono-num text-[11px] text-rose-700">
            {preview.exceedsInput ? "ตรวจสอบตัวเลข" : `${preview.lossPercent.toFixed(2)}%`}
          </div>
        </div>
      </div>

      {preview.exceedsInput && (
        <div className="flex items-center gap-2 rounded-xl border border-rose-300 bg-rose-50 px-3.5 py-2.5 text-xs font-medium text-rose-800">
          <AlertCircle className="h-4 w-4 shrink-0 text-rose-600" />
          <span>
            น้ำหนักผลผลิตรวม ({formatWeight(preview.totalOutputKg)} กก.) มากกว่าน้ำหนักข้าวเปลือกที่เบิกเข้าสี (
            {formatWeight(preview.totalInputKg)} กก.) กรุณาตรวจสอบตัวเลขก่อนบันทึก
          </span>
        </div>
      )}
    </div>
  );
}
