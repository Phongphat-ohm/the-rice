import { useState } from "react";
import { Truck } from "lucide-react";
import { api } from "../lib/api";
import { swal } from "../lib/swal";
import type {
  Company,
  PriceUnit,
  Product,
  TransactionType,
  Warehouse,
  WeighTicket,
} from "../types/models";
import { Modal } from "./Modal";
import { Spinner } from "./Loading";
import { ThaiDateInput } from "./ThaiDateInput";

interface Props {
  open: boolean;
  transactionType: TransactionType;
  companies: Company[];
  products: Product[];
  warehouses: Warehouse[];
  onClose: () => void;
  onSaved: (ticket: WeighTicket) => void;
}

function nowLocalInput(): string {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(
    d.getHours()
  )}:${pad(d.getMinutes())}`;
}

export function WeighInModal({
  open,
  transactionType,
  companies,
  products,
  warehouses,
  onClose,
  onSaved,
}: Props) {
  const isBuy = transactionType === "buy";

  const [licensePlate, setLicensePlate] = useState("");
  const [companyId, setCompanyId] = useState<number | "">("");
  const [companyName, setCompanyName] = useState("");
  const [productId, setProductId] = useState<number | "">("");
  const [productName, setProductName] = useState("");
  const [productCategory, setProductCategory] = useState("paddy");
  const [defaultPrice, setDefaultPrice] = useState(0);
  const [defaultPriceUnit, setDefaultPriceUnit] = useState<PriceUnit>("ton");
  const [warehouseId, setWarehouseId] = useState<number | "">(warehouses[0]?.id ?? "");
  const [autoMatchedWarehouse, setAutoMatchedWarehouse] = useState(false);
  const [timeIn, setTimeIn] = useState(nowLocalInput());
  const [weightIn, setWeightIn] = useState("");
  const [remarks, setRemarks] = useState("");
  const [saving, setSaving] = useState(false);

  const handleSelectCompany = (idStr: string) => {
    if (!idStr) {
      setCompanyId("");
      setCompanyName("");
      return;
    }
    const id = Number(idStr);
    const found = companies.find((c) => c.id === id);
    setCompanyId(id);
    if (found) setCompanyName(found.name);
  };

  const handleSelectProduct = (idStr: string) => {
    if (!idStr) {
      setProductId("");
      setProductName("");
      return;
    }
    const id = Number(idStr);
    const found = products.find((p) => p.id === id);
    setProductId(id);
    if (found) {
      setProductName(found.name);
      setProductCategory(found.category);
      setDefaultPrice(found.default_price);
      setDefaultPriceUnit(found.default_price_unit);
      if (found.default_warehouse_id && warehouses.some((w) => w.id === found.default_warehouse_id)) {
        setWarehouseId(found.default_warehouse_id);
        setAutoMatchedWarehouse(true);
      } else {
        setAutoMatchedWarehouse(false);
      }
    }
  };

  const handleSubmit = async () => {
    const wh = warehouses.find((w) => w.id === Number(warehouseId));
    setSaving(true);
    try {
      const saved = await api.savePendingTicket({
        transaction_type: transactionType,
        license_plate: licensePlate,
        company_id: companyId === "" ? null : companyId,
        company_name: companyName,
        product_id: productId === "" ? null : productId,
        product_name: productName,
        product_category: productCategory,
        warehouse_id: wh ? wh.id : null,
        warehouse_name: wh ? wh.name : "",
        time_in: timeIn ? new Date(timeIn).toISOString() : null,
        weight_in: parseFloat(weightIn) || 0,
        unit_price: defaultPrice,
        price_unit: defaultPriceUnit,
        weight_deduct_value: 0,
        weight_deduct_mode: "percent",
        money_deduct_value: 0,
        money_deduct_mode: "flat",
        remarks,
      });
      void swal.toastSuccess(
        `บันทึกรถเข้าเรียบร้อย บัตรคิว ${saved.queue_code || saved.ticket_no}`
      );
      onSaved(saved);
      onClose();
    } catch (err) {
      void swal.alertError("ไม่สามารถบันทึกรถเข้าได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      onSubmit={() => {
        if (!saving) void handleSubmit();
      }}
      maxWidth="2xl"
      title={
        isBuy
          ? "ขั้นตอนที่ 1: บันทึกรถเข้าชั่ง (รับซื้อ)"
          : "ขั้นตอนที่ 1: บันทึกรถเข้าชั่ง (ขายออก)"
      }
      subtitle="กรอกข้อมูลเบื้องต้นและน้ำหนักรถขาเข้า จากนั้นรถจะเข้าสู่คิวรอชั่งออกในขั้นตอนที่ 2"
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
            onClick={() => void handleSubmit()}
            className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
          >
            {saving ? <Spinner /> : <Truck className="h-4 w-4" />}
            บันทึกรถเข้าคิวชั่งออก
          </button>
        </>
      }
    >
      <div className="mb-5 flex items-center gap-3 rounded-xl bg-amber-50/80 border border-amber-200/80 px-4 py-2.5 text-xs">
        <span className="flex h-6 w-6 items-center justify-center rounded-full bg-amber-700 text-white font-bold">
          1
        </span>
        <span className="font-bold text-amber-900">ลงทะเบียนรถเข้า & ชั่งน้ำหนักเข้า</span>
        <span className="text-stone-400">→</span>
        <span className="flex h-6 w-6 items-center justify-center rounded-full bg-stone-200 text-stone-500 font-bold">
          2
        </span>
        <span className="text-stone-500">ชั่งออก คำนวณราคา & ออกใบเสร็จ PDF</span>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-x-5 gap-y-4">
        <div>
          <label className="block text-xs font-semibold text-stone-700 mb-1.5">
            ทะเบียนรถ *
          </label>
          <input
            type="text"
            value={licensePlate}
            onChange={(e) => setLicensePlate(e.target.value)}
            placeholder="เช่น 81-4520 นครราชสีมา"
            autoFocus
            className="w-full h-10 rounded-xl border border-stone-300 px-3.5 text-sm font-semibold focus:border-amber-600 focus:outline-none"
          />
        </div>

        <div>
          <label className="block text-xs font-semibold text-stone-700 mb-1.5">
            เวลารถเข้า *
          </label>
          <ThaiDateInput
            mode="datetime"
            value={timeIn}
            onChange={setTimeIn}
          />
        </div>

        <div>
          <label className="block text-xs font-semibold text-stone-700 mb-1.5">
            บริษัท / คู่ค้า *
          </label>
          <select
            value={companyId}
            onChange={(e) => handleSelectCompany(e.target.value)}
            className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm focus:border-amber-600 focus:outline-none"
          >
            <option value="">-- เลือกบริษัท / เกษตรกร --</option>
            {companies.map((c) => (
              <option key={c.id} value={c.id}>
                {c.code} - {c.name}
              </option>
            ))}
          </select>
          <input
            type="text"
            value={companyName}
            onChange={(e) => setCompanyName(e.target.value)}
            placeholder="หรือพิมพ์ชื่อบริษัท/เกษตรกรโดยตรง"
            className="mt-2 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-1.5 text-xs focus:border-amber-600 focus:bg-white focus:outline-none"
          />
        </div>

        <div>
          <label className="block text-xs font-semibold text-stone-700 mb-1.5">
            สินค้า *
          </label>
          <select
            value={productId}
            onChange={(e) => handleSelectProduct(e.target.value)}
            className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm focus:border-amber-600 focus:outline-none"
          >
            <option value="">-- เลือกสินค้า --</option>
            {products.map((p) => (
              <option key={p.id} value={p.id}>
                {p.code} - {p.name}
              </option>
            ))}
          </select>
        </div>

        <div>
          <label className="block text-xs font-semibold text-stone-700 mb-1.5">
            โกดัง / คลังสินค้า ({isBuy ? "นำเข้าคลัง" : "เบิกออกจากคลัง"}) *
          </label>
          <select
            value={warehouseId}
            onChange={(e) => {
              setWarehouseId(e.target.value ? Number(e.target.value) : "");
              setAutoMatchedWarehouse(false);
            }}
            className="w-full h-11 rounded-xl border border-stone-300 bg-white px-3 text-sm focus:border-amber-600 focus:outline-none"
          >
            <option value="">-- เลือกโกดัง --</option>
            {warehouses.map((w) => (
              <option key={w.id} value={w.id}>
                {w.code} - {w.name}
              </option>
            ))}
          </select>
          {autoMatchedWarehouse && (
            <div className="mt-1.5 inline-flex items-center gap-1 rounded-lg bg-emerald-50 border border-emerald-200 px-2.5 py-1 text-[11px] font-semibold text-emerald-800">
              <span>✓</span>
              <span>เลือกอัตโนมัติตามสินค้า (กดเปลี่ยนคลังได้)</span>
            </div>
          )}
        </div>

        <div>
          <label className="block text-xs font-semibold text-stone-700 mb-1.5">
            น้ำหนักเข้า (กก.) * ({isBuy ? "น้ำหนักรถ + ข้าว" : "น้ำหนักรถเปล่า"})
          </label>
          <input
            type="number"
            step="0.01"
            min="0"
            value={weightIn}
            onChange={(e) => setWeightIn(e.target.value)}
            placeholder="0"
            className="w-full h-11 rounded-xl border-2 border-amber-400 bg-amber-50/30 px-3.5 text-lg font-bold font-mono-num text-stone-900 focus:border-amber-600 focus:bg-white focus:outline-none"
          />
        </div>

        <div className="md:col-span-2">
          <label className="block text-xs font-semibold text-stone-700 mb-1.5">
            หมายเหตุเบื้องต้น (ถ้ามี)
          </label>
          <input
            type="text"
            value={remarks}
            onChange={(e) => setRemarks(e.target.value)}
            placeholder="เช่น รถ 10 ล้อพ่วง, ความชื้นเบื้องต้น"
            className="w-full h-10 rounded-xl border border-stone-300 px-3.5 text-sm focus:border-amber-600 focus:outline-none"
          />
        </div>
      </div>
    </Modal>
  );
}
