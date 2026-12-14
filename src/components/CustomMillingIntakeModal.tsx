import { useEffect, useMemo, useState } from "react";
import { Plus, UserCheck } from "lucide-react";
import { api } from "../lib/api";
import { calculateCustomMillingFeePreview } from "../lib/customMillingCalc";
import { formatMoney } from "../lib/format";
import { swal } from "../lib/swal";
import type {
  AppSettings,
  CmCustomer,
  CmFeeMode,
  CmFeeUnit,
  CmOrder,
  Product,
} from "../types/models";
import { Autocomplete, type AutocompleteOption } from "./Autocomplete";
import { Spinner } from "./Loading";
import { Modal } from "./Modal";

interface Props {
  open: boolean;
  settings: AppSettings;
  paddyProducts: Product[];
  onClose: () => void;
  onCreated: (order: CmOrder) => void;
}

export function CustomMillingIntakeModal({
  open,
  settings,
  paddyProducts,
  onClose,
  onCreated,
}: Props) {
  const [selectedCustomerId, setSelectedCustomerId] = useState<number | null>(null);
  const [customerPhone, setCustomerPhone] = useState("");
  const [customerName, setCustomerName] = useState("");
  const [customerSuggestions, setCustomerSuggestions] = useState<CmCustomer[]>([]);
  const [searchingCustomers, setSearchingCustomers] = useState(false);
  const [showSuggestions, setShowSuggestions] = useState(false);

  const [selectedProductId, setSelectedProductId] = useState<string>("");
  const [riceVariety, setRiceVariety] = useState("");
  const [paddyBags, setPaddyBags] = useState("1");
  const [paddyWeightKg, setPaddyWeightKg] = useState("");
  const [feeMode, setFeeMode] = useState<CmFeeMode>("byproduct_exchange");
  const [feeUnit, setFeeUnit] = useState<CmFeeUnit>("per_bag");
  const [feeRate, setFeeRate] = useState("40");
  const [remarks, setRemarks] = useState("");
  const [saving, setSaving] = useState(false);

  // Reset transient state each time modal opens
  useEffect(() => {
    if (!open) return;
    setSelectedCustomerId(null);
    setCustomerPhone("");
    setCustomerName("");
    setCustomerSuggestions([]);
    setShowSuggestions(false);
    setPaddyBags("1");
    setPaddyWeightKg("");
    setRemarks("");
  }, [open]);

  // Live customer auto-fill search by phone or name
  useEffect(() => {
    if (!open) return;
    const q = customerPhone.trim() || customerName.trim();
    if (q.length < 2 || selectedCustomerId !== null) {
      setCustomerSuggestions([]);
      setSearchingCustomers(false);
      return;
    }
    let cancelled = false;
    setSearchingCustomers(true);
    const timer = window.setTimeout(() => {
      void api
        .searchCmCustomers(q, 6)
        .then((rows) => {
          if (cancelled) return;
          setCustomerSuggestions(rows);
          setShowSuggestions(rows.length > 0);
        })
        .catch(() => {
          if (!cancelled) setCustomerSuggestions([]);
        })
        .finally(() => {
          if (!cancelled) setSearchingCustomers(false);
        });
    }, 220);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [open, customerPhone, customerName, selectedCustomerId]);

  const productOptions: AutocompleteOption[] = useMemo(
    () =>
      paddyProducts.map((p) => ({
        value: String(p.id),
        label: p.name,
        sublabel: p.code,
        keywords: `${p.code} ${p.name}`,
      })),
    [paddyProducts]
  );

  const feePreview = useMemo(
    () =>
      calculateCustomMillingFeePreview({
        feeMode,
        feeUnit,
        feeRate: Number(feeRate) || 0,
        basisWeightKg: Number(paddyWeightKg) || 0,
        bagCount: Math.max(0, Math.floor(Number(paddyBags) || 0)),
        roundingMode: settings.rounding_mode,
      }),
    [feeMode, feeUnit, feeRate, paddyWeightKg, paddyBags, settings.rounding_mode]
  );

  const handleSelectCustomer = (c: CmCustomer) => {
    setSelectedCustomerId(c.id);
    setCustomerName(c.full_name);
    setCustomerPhone(c.phone);
    setShowSuggestions(false);
    setCustomerSuggestions([]);
  };

  const handleSubmit = async () => {
    if (saving) return;

    const bagsNum = Math.floor(Number(paddyBags) || 0);
    const trimmedName = customerName.trim();
    const trimmedVariety = riceVariety.trim();

    if (!trimmedName) {
      swal.toastError("กรุณากรอกชื่อลูกค้า");
      return;
    }
    if (!trimmedVariety) {
      swal.toastError("กรุณาเลือกหรือกรอกพันธุ์ข้าว");
      return;
    }
    if (bagsNum <= 0) {
      swal.toastError("จำนวนถุงต้องมากกว่า 0 ถุง");
      return;
    }

    const weightNum = paddyWeightKg.trim() ? Number(paddyWeightKg) : null;
    if (weightNum !== null && (!Number.isFinite(weightNum) || weightNum < 0)) {
      swal.toastError("น้ำหนักข้าวเปลือกต้องเป็นตัวเลขที่ไม่ติดลบ");
      return;
    }

    setSaving(true);
    try {
      const created = await api.createCmOrder({
        customer_id: selectedCustomerId,
        customer_name: trimmedName,
        customer_phone: customerPhone.trim(),
        product_id: selectedProductId ? Number(selectedProductId) : null,
        rice_variety: trimmedVariety,
        paddy_bags: bagsNum,
        paddy_weight_kg: weightNum,
        fee_mode: feeMode,
        fee_unit: feeUnit,
        fee_rate: feeMode === "paid" ? Number(feeRate) || 0 : 0,
        remarks: remarks.trim(),
      });

      swal.toastSuccess(`รับฝากสีสำเร็จ: คิว ${created.queue_code} (${created.paddy_bags} ถุง)`);
      onCreated(created);
    } catch (err) {
      swal.alertError(
        "ไม่สามารถบันทึกใบรับฝากสีข้าวได้",
        err instanceof Error ? err.message : String(err)
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      title="รับฝากสีข้าวใหม่ (เคาน์เตอร์)"
      subtitle="กรอกข้อมูลลูกค้า พันธุ์ข้าว และจำนวนถุง ระบบจะออกเลขคิว QR และ Tag รายถุงให้อัตโนมัติ"
      onClose={() => {
        if (!saving) onClose();
      }}
      onSubmit={() => {
        if (!saving) void handleSubmit();
      }}
      maxWidth="2xl"
      footer={
        <div className="flex w-full flex-wrap items-center justify-between gap-3">
          <div className="text-xs text-stone-600">
            ค่าบริการโดยประมาณ:{" "}
            <strong className="font-mono-num text-sm text-amber-800">
              {feePreview.millRetainsByproducts
                ? "0.00 บาท (สีฟรี โรงสีเก็บผลพลอยได้)"
                : `${formatMoney(feePreview.serviceFee)} บาท`}
            </strong>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              disabled={saving}
              className="min-h-[42px] rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-50 cursor-pointer"
            >
              ยกเลิก
            </button>
            <button
              type="submit"
              disabled={saving}
              className="inline-flex min-h-[42px] items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
            >
              {saving ? (
                <Spinner className="h-4 w-4" />
              ) : (
                <Plus className="h-4 w-4" aria-hidden="true" />
              )}
              {saving ? "กำลังบันทึก..." : "บันทึกและพิมพ์ใบฝาก + Tag"}
            </button>
          </div>
        </div>
      }
    >
      <div className="space-y-4">
        {selectedCustomerId !== null && (
          <div className="flex items-center justify-between rounded-xl border border-emerald-200 bg-emerald-50 px-3.5 py-2 text-xs font-semibold text-emerald-900">
            <span className="inline-flex items-center gap-1.5">
              <UserCheck className="h-4 w-4 text-emerald-700" aria-hidden="true" />
              เลือกจากประวัติลูกค้าเดิมในระบบแล้ว
            </span>
            <button
              type="button"
              onClick={() => setSelectedCustomerId(null)}
              className="underline hover:text-emerald-950 cursor-pointer"
            >
              ล้างการผูกชื่อเดิม
            </button>
          </div>
        )}

        {/* Row 1: Customer Phone & Name */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div className="relative">
            <label htmlFor="cm-phone" className="mb-1 block text-xs font-semibold text-stone-700">
              เบอร์โทรลูกค้า (ค้นหา Auto-fill)
            </label>
            <div className="relative">
              <input
                id="cm-phone"
                type="tel"
                autoFocus
                value={customerPhone}
                onChange={(e) => {
                  setCustomerPhone(e.target.value);
                  setSelectedCustomerId(null);
                }}
                onFocus={() => {
                  if (customerSuggestions.length > 0) setShowSuggestions(true);
                }}
                placeholder="เช่น 081-234-5678"
                className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 pr-9 text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
              />
              {searchingCustomers && (
                <span className="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-stone-400">
                  <Spinner className="h-4 w-4" />
                </span>
              )}
            </div>
            {showSuggestions && customerSuggestions.length > 0 && (
              <div className="absolute left-0 right-0 top-full z-30 mt-1 max-h-52 overflow-y-auto rounded-xl border border-stone-200 bg-white py-1 shadow-lg">
                {customerSuggestions.map((c) => (
                  <button
                    key={c.id}
                    type="button"
                    onClick={() => handleSelectCustomer(c)}
                    className="flex w-full items-center justify-between px-3 py-2 text-left text-sm hover:bg-amber-50 cursor-pointer"
                  >
                    <span className="font-medium text-stone-900">{c.full_name}</span>
                    <span className="font-mono-num text-xs text-stone-500">{c.phone}</span>
                  </button>
                ))}
              </div>
            )}
          </div>

          <div>
            <label htmlFor="cm-name" className="mb-1 block text-xs font-semibold text-stone-700">
              ชื่อลูกค้า *
            </label>
            <input
              id="cm-name"
              type="text"
              value={customerName}
              onChange={(e) => {
                setCustomerName(e.target.value);
                setSelectedCustomerId(null);
              }}
              placeholder="ชื่อ-นามสกุล หรือชื่อเล่น"
              required
              className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
            />
          </div>
        </div>

        {/* Row 2: Paddy Variety Picker & Label */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <label
              htmlFor="cm-variety-pick"
              className="mb-1 block text-xs font-semibold text-stone-700"
            >
              เลือกพันธุ์ข้าวเปลือก (จากคลังสินค้า)
            </label>
            <Autocomplete
              id="cm-variety-pick"
              ariaLabel="เลือกพันธุ์ข้าวเปลือก"
              options={productOptions}
              value={selectedProductId}
              onChange={(val) => {
                setSelectedProductId(val);
                const found = paddyProducts.find((p) => String(p.id) === val);
                if (found) setRiceVariety(found.name);
              }}
              placeholder="เลือกพันธุ์ข้าวเปลือก..."
              clearable
            />
          </div>

          <div>
            <label
              htmlFor="cm-variety-text"
              className="mb-1 block text-xs font-semibold text-stone-700"
            >
              ชื่อพันธุ์ข้าวบนใบฝาก *
            </label>
            <input
              id="cm-variety-text"
              type="text"
              value={riceVariety}
              onChange={(e) => setRiceVariety(e.target.value)}
              placeholder="เช่น ข้าวเปลือกหอมมะลิ 105"
              required
              className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
            />
          </div>
        </div>

        {/* Row 3: Bags & Optional Weight */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <label htmlFor="cm-bags" className="mb-1 block text-xs font-semibold text-stone-700">
              จำนวนถุง *
            </label>
            <input
              id="cm-bags"
              type="number"
              min="1"
              max="500"
              value={paddyBags}
              onChange={(e) => setPaddyBags(e.target.value)}
              required
              className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 font-mono-num text-sm font-semibold text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
            />
          </div>

          <div>
            <label htmlFor="cm-weight" className="mb-1 block text-xs font-semibold text-stone-700">
              น้ำหนักข้าวเปลือก (กก. ไม่บังคับ)
            </label>
            <input
              id="cm-weight"
              type="number"
              step="0.01"
              min="0"
              value={paddyWeightKg}
              onChange={(e) => setPaddyWeightKg(e.target.value)}
              placeholder="เว้นว่างได้ถ้าไม่ชั่ง"
              className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 font-mono-num text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
            />
          </div>
        </div>

        {/* Row 4: Fee Mode & Rate */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          <div className={feeMode === "paid" ? "" : "sm:col-span-3"}>
            <label htmlFor="cm-fee-mode" className="mb-1 block text-xs font-semibold text-stone-700">
              รูปแบบค่าบริการ
            </label>
            <select
              id="cm-fee-mode"
              value={feeMode}
              onChange={(e) => setFeeMode(e.target.value as CmFeeMode)}
              className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 cursor-pointer"
            >
              <option value="byproduct_exchange">สีฟรี (โรงสีเก็บผลพลอยได้)</option>
              <option value="paid">คิดค่าสีเป็นเงิน</option>
            </select>
          </div>

          {feeMode === "paid" && (
            <>
              <div>
                <label
                  htmlFor="cm-fee-unit"
                  className="mb-1 block text-xs font-semibold text-stone-700"
                >
                  หน่วยคิดค่าสี
                </label>
                <select
                  id="cm-fee-unit"
                  value={feeUnit}
                  onChange={(e) => setFeeUnit(e.target.value as CmFeeUnit)}
                  className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 cursor-pointer"
                >
                  <option value="per_bag">บาท / ถุง</option>
                  <option value="per_kg">บาท / กก.</option>
                  <option value="flat">เหมาจ่าย (บาท)</option>
                </select>
              </div>
              <div>
                <label
                  htmlFor="cm-fee-rate"
                  className="mb-1 block text-xs font-semibold text-stone-700"
                >
                  อัตราค่าบริการ (บาท)
                </label>
                <input
                  id="cm-fee-rate"
                  type="number"
                  step="0.01"
                  min="0"
                  value={feeRate}
                  onChange={(e) => setFeeRate(e.target.value)}
                  className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 font-mono-num text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
                />
              </div>
            </>
          )}
        </div>

        {/* Row 5: Remarks (always visible) */}
        <div>
          <label htmlFor="cm-remarks" className="mb-1 block text-xs font-semibold text-stone-700">
            หมายเหตุ (ไม่บังคับ)
          </label>
          <input
            id="cm-remarks"
            type="text"
            value={remarks}
            onChange={(e) => setRemarks(e.target.value)}
            placeholder="เช่น ข้าวค่อนข้างชื้น, ขอแยกถุง"
            className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
          />
        </div>
      </div>
    </Modal>
  );
}
