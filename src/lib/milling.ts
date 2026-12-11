export interface MillingPreviewOutputRow {
  product_category: string;
  quantity_kg: number;
}

export interface MillingPreviewResult {
  totalInputKg: number;
  totalOutputKg: number;
  milledRiceKg: number;
  lossKg: number;
  lossPercent: number;
  yieldPercent: number;
  milledRicePercent: number;
  exceedsInput: boolean;
  rowYieldPercents: number[];
}

function round2(v: number): number {
  return Math.round(v * 100) / 100;
}

export function previewMillingCalculation(
  totalInputKg: number,
  outputs: MillingPreviewOutputRow[]
): MillingPreviewResult {
  const safeInput = Number.isFinite(totalInputKg) && totalInputKg > 0 ? round2(totalInputKg) : 0;

  let rawOutput = 0;
  let rawMilled = 0;
  const rowYieldPercents = outputs.map((row) => {
    const qty = Number.isFinite(row.quantity_kg) && row.quantity_kg > 0 ? row.quantity_kg : 0;
    rawOutput += qty;
    if (row.product_category === "milled_rice") {
      rawMilled += qty;
    }
    return safeInput > 0 ? round2((qty / safeInput) * 100) : 0;
  });

  const totalOutputKg = round2(rawOutput);
  const milledRiceKg = round2(rawMilled);
  const exceedsInput = safeInput > 0 && totalOutputKg > safeInput + 1e-6;
  const lossKg = safeInput > 0 ? round2(Math.max(0, safeInput - totalOutputKg)) : 0;
  const lossPercent = safeInput > 0 ? round2((lossKg / safeInput) * 100) : 0;
  const yieldPercent = safeInput > 0 ? round2((totalOutputKg / safeInput) * 100) : 0;
  const milledRicePercent = safeInput > 0 ? round2((milledRiceKg / safeInput) * 100) : 0;

  return {
    totalInputKg: safeInput,
    totalOutputKg,
    milledRiceKg,
    lossKg,
    lossPercent,
    yieldPercent,
    milledRicePercent,
    exceedsInput,
    rowYieldPercents,
  };
}

export function millingStatusLabel(status: string): string {
  if (status === "in_progress") return "กำลังสี";
  if (status === "completed") return "สีเสร็จแล้ว";
  if (status === "voided") return "ยกเลิก";
  return status;
}
