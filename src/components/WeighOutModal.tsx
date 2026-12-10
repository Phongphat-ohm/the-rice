import { useMemo, useState } from "react";
import { CheckCircle2 } from "lucide-react";
import { api } from "../lib/api";
import { calculateTicketPreview } from "../lib/calculator";
import { formatMoney, formatThaiDateTime, formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type {
  AppSettings,
  MoneyDeductMode,
  PriceUnit,
  WeightDeductMode,
  WeighTicket,
} from "../types/models";
import { Modal } from "./Modal";
import { Spinner } from "./Loading";
import { ThaiDateInput } from "./ThaiDateInput";

interface Props {
  ticket: WeighTicket;
  settings: AppSettings;
  onClose: () => void;
  onCompleted: (ticket: WeighTicket) => void;
}

function nowLocalInput(): string {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(
    d.getHours()
  )}:${pad(d.getMinutes())}`;
}

export function WeighOutModal({ ticket, settings, onClose, onCompleted }: Props) {
  const isBuy = ticket.transaction_type === "buy";

  const [timeOut, setTimeOut] = useState(nowLocalInput());
  const [weightOut, setWeightOut] = useState("");
  const [weightDeductValue, setWeightDeductValue] = useState(
    String(ticket.weight_deduct_value || 0)
  );
  const [weightDeductMode, setWeightDeductMode] = useState<WeightDeductMode>(
    ticket.weight_deduct_mode || "percent"
  );
  const [unitPrice, setUnitPrice] = useState(String(ticket.unit_price || 0));
  const [priceUnit, setPriceUnit] = useState<PriceUnit>(ticket.price_unit || "ton");
  const [moneyDeductValue, setMoneyDeductValue] = useState(
    String(ticket.money_deduct_value || 0)
  );
  const [moneyDeductMode, setMoneyDeductMode] = useState<MoneyDeductMode>(
    ticket.money_deduct_mode || "flat"
  );
  const [remarks, setRemarks] = useState(ticket.remarks || "");
  const [saving, setSaving] = useState(false);

  const calc = useMemo(
    () =>
      calculateTicketPreview({
        weightIn: ticket.weight_in,
        weightOut: parseFloat(weightOut) || 0,
        weightDeductValue: parseFloat(weightDeductValue) || 0,
        weightDeductMode,
        unitPrice: parseFloat(unitPrice) || 0,
        priceUnit,
        moneyDeductValue: parseFloat(moneyDeductValue) || 0,
        moneyDeductMode,
        roundingMode: settings.rounding_mode,
      }),
    [
      ticket.weight_in,
      weightOut,
      weightDeductValue,
      weightDeductMode,
      unitPrice,
      priceUnit,
      moneyDeductValue,
      moneyDeductMode,
      settings.rounding_mode,
    ]
  );

  const handleComplete = async () => {
    setSaving(true);
    try {
      const completed = await api.completeTicket({
        ticket_id: ticket.id,
        transaction_type: ticket.transaction_type,
        license_plate: ticket.license_plate,
        company_id: ticket.company_id,
        company_name: ticket.company_name_snapshot,
        product_id: ticket.product_id,
        product_name: ticket.product_name_snapshot,
        product_category: ticket.product_category_snapshot,
        warehouse_id: ticket.warehouse_id,
        warehouse_name: ticket.warehouse_name_snapshot,
        time_in: ticket.time_in,
        time_out: timeOut ? new Date(timeOut).toISOString() : null,
        weight_in: ticket.weight_in,
        weight_out: parseFloat(weightOut) || 0,
        weight_deduct_value: parseFloat(weightDeductValue) || 0,
        weight_deduct_mode: weightDeductMode,
        unit_price: parseFloat(unitPrice) || 0,
        price_unit: priceUnit,
        money_deduct_value: parseFloat(moneyDeductValue) || 0,
        money_deduct_mode: moneyDeductMode,
        remarks,
      });
      void swal.toastSuccess(`ออกใบเสร็จ ${completed.ticket_no} และอัปเดตสต็อกเรียบร้อย`);
      onCompleted(completed);
    } catch (err) {
      void swal.alertError("ไม่สามารถบันทึกชั่งออกได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open
      onClose={onClose}
      onSubmit={() => {
        if (!saving) void handleComplete();
      }}
      maxWidth="4xl"
      title={`ขั้นตอนที่ 2: ชั่งออก & คำนวณเงิน — ${ticket.ticket_no}`}
      subtitle="กรอกน้ำหนักขาออก รายการหัก และราคา เพื่อสรุปยอด 17 ช่องและสร้างใบเสร็จ PDF"
      footer={
        <>
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
          >
            ยกเลิก
          </button>
          <button
            type="button"
            disabled={saving}
            onClick={() => void handleComplete()}
            className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
          >
            {saving ? <Spinner /> : <CheckCircle2 className="h-4 w-4" />}
            ยืนยันชั่งออก & สร้างใบเสร็จ PDF
          </button>
        </>
      }
    >
      <div className="mb-4 flex items-center gap-3 rounded-xl bg-emerald-50/70 border border-emerald-200/80 px-4 py-2.5 text-xs">
        <span className="flex h-6 w-6 items-center justify-center rounded-full bg-emerald-600 text-white font-bold">
          ✓
        </span>
        <span className="text-emerald-800 font-medium">
          Step 1: ชั่งเข้าแล้ว ({formatWeight(ticket.weight_in)} กก.)
        </span>
        <span className="text-stone-400">→</span>
        <span className="flex h-6 w-6 items-center justify-center rounded-full bg-amber-700 text-white font-bold">
          2
        </span>
        <span className="font-bold text-amber-900">ชั่งออก คำนวณเงิน & ออกใบเสร็จ PDF</span>
      </div>

      <div className="mb-5 grid grid-cols-2 md:grid-cols-4 gap-3 rounded-xl border border-stone-200 bg-stone-50 p-3.5 text-xs">
        <div>
          <div className="text-stone-500">ทะเบียนรถ</div>
          <div className="font-bold text-stone-900 text-sm">{ticket.license_plate}</div>
        </div>
        <div>
          <div className="text-stone-500">บริษัท / คู่ค้า</div>
          <div className="font-semibold text-stone-900">{ticket.company_name_snapshot}</div>
        </div>
        <div>
          <div className="text-stone-500">สินค้า / โกดัง</div>
          <div className="font-semibold text-stone-900">{ticket.product_name_snapshot}</div>
          <div className="text-stone-500">{ticket.warehouse_name_snapshot || "-"}</div>
        </div>
        <div>
          <div className="text-stone-500">เวลาเข้า / น้ำหนักเข้า</div>
          <div className="font-bold font-mono-num text-amber-800 text-sm">
            {formatWeight(ticket.weight_in)} กก.
          </div>
          <div className="text-stone-500">{formatThaiDateTime(ticket.time_in)}</div>
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-5">
        <div className="lg:col-span-7 space-y-4">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">
                6. เวลารถออก *
              </label>
              <ThaiDateInput
                mode="datetime"
                value={timeOut}
                onChange={setTimeOut}
              />
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">
                11. น้ำหนักออก (กก.) * {isBuy ? "(รถเปล่า)" : "(รถ + ข้าว)"}
              </label>
              <input
                type="number"
                step="0.01"
                min="0"
                value={weightOut}
                onChange={(e) => setWeightOut(e.target.value)}
                placeholder="0"
                autoFocus
                className="w-full rounded-xl border-2 border-amber-400 bg-amber-50/30 px-3 py-2 text-lg font-bold font-mono-num focus:border-amber-600 focus:bg-white focus:outline-none"
              />
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">
                7. หักน้ำหนัก (ความชื้น / สิ่งเจือปน)
              </label>
              <div className="flex gap-1.5">
                <input
                  type="number"
                  step="0.01"
                  min="0"
                  value={weightDeductValue}
                  onChange={(e) => setWeightDeductValue(e.target.value)}
                  className="w-full rounded-xl border border-stone-300 px-3 py-2 font-mono-num text-sm focus:border-amber-600 focus:outline-none"
                />
                <select
                  value={weightDeductMode}
                  onChange={(e) => setWeightDeductMode(e.target.value as WeightDeductMode)}
                  className="rounded-xl border border-stone-300 bg-stone-50 px-2.5 py-2 text-xs font-semibold"
                >
                  <option value="percent">%</option>
                  <option value="kg">กก.</option>
                </select>
              </div>
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">
                8. ราคา *
              </label>
              <div className="flex gap-1.5">
                <input
                  type="number"
                  step="0.01"
                  min="0"
                  value={unitPrice}
                  onChange={(e) => setUnitPrice(e.target.value)}
                  className="w-full rounded-xl border border-stone-300 px-3 py-2 font-mono-num text-sm font-semibold focus:border-amber-600 focus:outline-none"
                />
                <select
                  value={priceUnit}
                  onChange={(e) => setPriceUnit(e.target.value as PriceUnit)}
                  className="rounded-xl border border-stone-300 bg-stone-50 px-2.5 py-2 text-xs font-semibold"
                >
                  <option value="ton">บ./ตัน</option>
                  <option value="kg">บ./กก.</option>
                </select>
              </div>
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">
                9. หักเงิน (ค่าชั่ง / ค่าลงข้าว)
              </label>
              <div className="flex gap-1.5">
                <input
                  type="number"
                  step="0.01"
                  min="0"
                  value={moneyDeductValue}
                  onChange={(e) => setMoneyDeductValue(e.target.value)}
                  className="w-full rounded-xl border border-stone-300 px-3 py-2 font-mono-num text-sm focus:border-amber-600 focus:outline-none"
                />
                <select
                  value={moneyDeductMode}
                  onChange={(e) => setMoneyDeductMode(e.target.value as MoneyDeductMode)}
                  className="rounded-xl border border-stone-300 bg-stone-50 px-2.5 py-2 text-xs font-semibold"
                >
                  <option value="flat">บาท</option>
                  <option value="per_ton">บ./ตัน</option>
                </select>
              </div>
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">หมายเหตุ</label>
              <input
                type="text"
                value={remarks}
                onChange={(e) => setRemarks(e.target.value)}
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm focus:border-amber-600 focus:outline-none"
              />
            </div>
          </div>
        </div>

        <div className="lg:col-span-5 rounded-2xl bg-stone-900 p-4 text-stone-100 space-y-2 text-xs">
          <div className="font-bold text-amber-400 border-b border-stone-700 pb-2">
            สรุปคำนวณอัตโนมัติ (ข้อ 12–17)
          </div>
          <div className="flex justify-between">
            <span className="text-stone-400">12. น้ำหนักสุทธิ</span>
            <span className="font-mono-num font-bold">{formatWeight(calc.netWeight)} กก.</span>
          </div>
          <div className="flex justify-between">
            <span className="text-stone-400">13. ยอดหักน้ำหนัก</span>
            <span className="font-mono-num text-rose-400">
              -{formatWeight(calc.weightDeductAmount)} กก.
            </span>
          </div>
          <div className="flex justify-between border-t border-stone-700 pt-1.5 text-sm">
            <span className="font-semibold text-stone-200">14. น้ำหนักคงเหลือ</span>
            <span className="font-mono-num font-bold text-amber-300">
              {formatWeight(calc.remainingWeight)} กก.
            </span>
          </div>
          <div className="flex justify-between border-t border-stone-800 pt-1.5">
            <span className="text-stone-400">15. เป็นเงิน</span>
            <span className="font-mono-num font-semibold">{formatMoney(calc.grossAmount)} บาท</span>
          </div>
          <div className="flex justify-between">
            <span className="text-stone-400">16. ยอดหักเงิน</span>
            <span className="font-mono-num text-rose-400">
              -{formatMoney(calc.moneyDeductAmount)} บาท
            </span>
          </div>
          <div className="mt-2 rounded-xl bg-amber-500/15 border border-amber-500/40 p-3">
            <div className="text-[11px] text-amber-300 font-semibold">17. คงเหลือสุทธิ</div>
            <div className="text-2xl font-mono-num font-extrabold text-amber-300">
              {formatMoney(calc.netAmount)} <span className="text-xs font-normal">บาท</span>
            </div>
          </div>
        </div>
      </div>
    </Modal>
  );
}
