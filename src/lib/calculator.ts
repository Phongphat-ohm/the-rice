import type {
  MoneyDeductMode,
  PriceUnit,
  RoundingMode,
  WeightDeductMode,
} from "../types/models";

export interface CalcInput {
  weightIn: number;
  weightOut: number;
  weightDeductValue: number;
  weightDeductMode: WeightDeductMode;
  unitPrice: number;
  priceUnit: PriceUnit;
  moneyDeductValue: number;
  moneyDeductMode: MoneyDeductMode;
  roundingMode: RoundingMode;
}

export interface CalcResult {
  netWeight: number;
  weightDeductAmount: number;
  remainingWeight: number;
  grossAmount: number;
  moneyDeductAmount: number;
  netAmount: number;
}

const round2 = (v: number) => Math.round(v * 100) / 100;

export function calculateTicketPreview(input: CalcInput): CalcResult {
  const wIn = Math.max(0, Number.isFinite(input.weightIn) ? input.weightIn : 0);
  const wOut = Math.max(0, Number.isFinite(input.weightOut) ? input.weightOut : 0);
  const wdVal = Math.max(
    0,
    Number.isFinite(input.weightDeductValue) ? input.weightDeductValue : 0
  );
  const price = Math.max(0, Number.isFinite(input.unitPrice) ? input.unitPrice : 0);
  const mdVal = Math.max(
    0,
    Number.isFinite(input.moneyDeductValue) ? input.moneyDeductValue : 0
  );

  const netWeight = round2(Math.abs(wIn - wOut));

  const rawWeightDeduct =
    input.weightDeductMode === "percent"
      ? netWeight * (Math.min(wdVal, 100) / 100)
      : wdVal;
  const weightDeductAmount = round2(Math.min(rawWeightDeduct, netWeight));

  const remainingWeight = round2(Math.max(0, netWeight - weightDeductAmount));

  const grossAmount = round2(
    input.priceUnit === "kg"
      ? remainingWeight * price
      : (remainingWeight / 1000) * price
  );

  const moneyDeductAmount = round2(
    input.moneyDeductMode === "flat"
      ? mdVal
      : (remainingWeight / 1000) * mdVal
  );

  const rawNet = Math.max(0, grossAmount - moneyDeductAmount);
  const netAmount =
    input.roundingMode === "whole_baht" ? Math.round(rawNet) : round2(rawNet);

  return {
    netWeight,
    weightDeductAmount,
    remainingWeight,
    grossAmount,
    moneyDeductAmount,
    netAmount,
  };
}
