import type { RoundingMode } from "../types/models";

export type CustomMillingFeeMode = "paid" | "byproduct_exchange";
export type CustomMillingFeeUnit = "per_kg" | "per_bag" | "flat";
export type CustomMillingByproductKind =
  | "fine_bran"
  | "coarse_bran"
  | "broken_rice"
  | "husk"
  | "other";

export interface CustomMillingFeeInput {
  feeMode: CustomMillingFeeMode;
  feeUnit: CustomMillingFeeUnit;
  feeRate: number;
  basisWeightKg: number;
  bagCount: number;
  roundingMode: RoundingMode;
}

export interface CustomMillingFeeResult {
  rawFee: number;
  serviceFee: number;
  millRetainsByproducts: boolean;
}

export interface CustomMillingOrderSummaryInput {
  paddyWeightKg: number | null;
  paddyBags: number;
  milledRiceKg: number;
  milledRiceBags: number | null;
  pickedUpKg: number;
  pickedUpBags: number;
  feeInput: CustomMillingFeeInput;
}

export interface CustomMillingOrderSummaryResult {
  paddyWeightKg: number | null;
  milledRiceKg: number;
  milledRiceBags: number | null;
  pickedUpKg: number;
  pickedUpBags: number;
  remainingPickupKg: number;
  remainingPickupBags: number | null;
  isFullyPickedUp: boolean;
  yieldPercent: number | null;
  serviceFee: number;
  millRetainsByproducts: boolean;
}

export interface CustomMillingRunOrderInput {
  paddyBags: number;
  paddyWeightKg: number | null;
  milledRiceKg: number;
  milledRiceBags: number;
}

export interface CustomMillingRunByproductInput {
  kind: CustomMillingByproductKind;
  quantityKg: number;
  belongsToMill: boolean;
}

export interface CustomMillingRunSummaryResult {
  orderCount: number;
  totalPaddyBags: number;
  weighedPaddyKg: number;
  allOrdersWeighed: boolean;
  totalMilledRiceKg: number;
  totalMilledRiceBags: number;
  totalByproductsKg: number;
  millByproductsKg: number;
  customerByproductsKg: number;
  totalOutputKg: number;
  milledRiceYieldPercent: number | null;
  totalYieldPercent: number | null;
  lossKg: number | null;
  lossPercent: number | null;
}

const round2 = (v: number): number => Math.round(v * 100) / 100;

const nonNegFinite = (v: number): number =>
  Number.isFinite(v) && v > 0 ? v : 0;

export function calculateCustomMillingFeePreview(
  input: CustomMillingFeeInput
): CustomMillingFeeResult {
  if (input.feeMode === "byproduct_exchange") {
    return {
      rawFee: 0,
      serviceFee: 0,
      millRetainsByproducts: true,
    };
  }

  const rate = nonNegFinite(input.feeRate);
  const basisKg = nonNegFinite(input.basisWeightKg);
  const bags = Math.max(0, Math.floor(nonNegFinite(input.bagCount)));

  let rawFee = 0;
  if (input.feeUnit === "per_kg") {
    rawFee = round2(basisKg * rate);
  } else if (input.feeUnit === "per_bag") {
    rawFee = round2(bags * rate);
  } else {
    rawFee = round2(rate);
  }

  const serviceFee =
    input.roundingMode === "whole_baht" ? Math.round(rawFee) : round2(rawFee);

  return {
    rawFee,
    serviceFee,
    millRetainsByproducts: false,
  };
}

export function calculateCustomMillingOrderPreview(
  input: CustomMillingOrderSummaryInput
): CustomMillingOrderSummaryResult {
  const paddyKg =
    input.paddyWeightKg !== null &&
    Number.isFinite(input.paddyWeightKg) &&
    input.paddyWeightKg > 0
      ? round2(input.paddyWeightKg)
      : null;

  const milledRiceKg = round2(nonNegFinite(input.milledRiceKg));
  const pickedUpKg = round2(
    Math.min(nonNegFinite(input.pickedUpKg), milledRiceKg)
  );
  const milledRiceBags =
    input.milledRiceBags !== null && Number.isFinite(input.milledRiceBags)
      ? Math.max(0, Math.floor(input.milledRiceBags))
      : null;
  const pickedUpBags = Math.max(
    0,
    Math.floor(nonNegFinite(input.pickedUpBags))
  );

  const remainingPickupKg = round2(Math.max(0, milledRiceKg - pickedUpKg));
  const remainingPickupBags =
    milledRiceBags !== null ? Math.max(0, milledRiceBags - pickedUpBags) : null;

  const yieldPercent =
    paddyKg !== null && paddyKg > 0
      ? round2((milledRiceKg / paddyKg) * 100)
      : null;

  const isFullyPickedUp =
    milledRiceKg > 0
      ? remainingPickupKg <= 1e-6 &&
        (remainingPickupBags === null || remainingPickupBags === 0)
      : remainingPickupBags !== null &&
        (milledRiceBags ?? 0) > 0 &&
        remainingPickupBags === 0;

  const feeOut = calculateCustomMillingFeePreview(input.feeInput);

  return {
    paddyWeightKg: paddyKg,
    milledRiceKg,
    milledRiceBags,
    pickedUpKg,
    pickedUpBags,
    remainingPickupKg,
    remainingPickupBags,
    isFullyPickedUp,
    yieldPercent,
    serviceFee: feeOut.serviceFee,
    millRetainsByproducts: feeOut.millRetainsByproducts,
  };
}

export function calculateCustomMillingRunPreview(
  orders: CustomMillingRunOrderInput[],
  byproducts: CustomMillingRunByproductInput[]
): CustomMillingRunSummaryResult {
  let totalPaddyBags = 0;
  let weighedPaddyKg = 0;
  let allOrdersWeighed = orders.length > 0;
  let totalMilledRiceKg = 0;
  let totalMilledRiceBags = 0;

  for (const ord of orders) {
    totalPaddyBags += Math.max(0, Math.floor(nonNegFinite(ord.paddyBags)));
    totalMilledRiceKg += nonNegFinite(ord.milledRiceKg);
    totalMilledRiceBags += Math.max(
      0,
      Math.floor(nonNegFinite(ord.milledRiceBags))
    );
    if (
      ord.paddyWeightKg !== null &&
      Number.isFinite(ord.paddyWeightKg) &&
      ord.paddyWeightKg > 0
    ) {
      weighedPaddyKg += ord.paddyWeightKg;
    } else {
      allOrdersWeighed = false;
    }
  }

  let totalByproductsKg = 0;
  let millByproductsKg = 0;
  let customerByproductsKg = 0;

  for (const bp of byproducts) {
    const qty = nonNegFinite(bp.quantityKg);
    totalByproductsKg += qty;
    if (bp.belongsToMill) {
      millByproductsKg += qty;
    } else {
      customerByproductsKg += qty;
    }
  }

  const roundedWeighedPaddy = round2(weighedPaddyKg);
  const roundedMilled = round2(totalMilledRiceKg);
  const roundedByproducts = round2(totalByproductsKg);
  const roundedMillBp = round2(millByproductsKg);
  const roundedCustBp = round2(customerByproductsKg);
  const totalOutputKg = round2(roundedMilled + roundedByproducts);

  let milledRiceYieldPercent: number | null = null;
  let totalYieldPercent: number | null = null;
  let lossKg: number | null = null;
  let lossPercent: number | null = null;

  if (allOrdersWeighed && roundedWeighedPaddy > 0) {
    const loss = round2(Math.max(0, roundedWeighedPaddy - totalOutputKg));
    milledRiceYieldPercent = round2(
      (roundedMilled / roundedWeighedPaddy) * 100
    );
    totalYieldPercent = round2((totalOutputKg / roundedWeighedPaddy) * 100);
    lossKg = loss;
    lossPercent = round2((loss / roundedWeighedPaddy) * 100);
  }

  return {
    orderCount: orders.length,
    totalPaddyBags,
    weighedPaddyKg: roundedWeighedPaddy,
    allOrdersWeighed,
    totalMilledRiceKg: roundedMilled,
    totalMilledRiceBags,
    totalByproductsKg: roundedByproducts,
    millByproductsKg: roundedMillBp,
    customerByproductsKg: roundedCustBp,
    totalOutputKg,
    milledRiceYieldPercent,
    totalYieldPercent,
    lossKg,
    lossPercent,
  };
}

export function maskPhonePdpa(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";

  const hasPlus = trimmed.startsWith("+");
  const digits = trimmed.replace(/\D/g, "");
  const len = digits.length;

  if (len < 4) return "***";
  if (len <= 6) return `XXX-${digits.slice(len - 2)}`;
  if (len <= 8) return `${digits.slice(0, 2)}-XXX-${digits.slice(len - 3)}`;
  if (len === 9) return `${digits.slice(0, 2)}-XXX-${digits.slice(len - 4)}`;
  if (len === 10) return `${digits.slice(0, 3)}-XXX-${digits.slice(len - 4)}`;

  const prefix = hasPlus ? `+${digits.slice(0, 2)}` : digits.slice(0, 3);
  return `${prefix}-XXX-${digits.slice(len - 4)}`;
}
