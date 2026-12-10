import { useEffect, useState } from "react";
import { Building2, Edit3, Package, Plus } from "lucide-react";
import { api } from "../lib/api";
import { categoryLabel, companyTypeLabel, formatMoney } from "../lib/format";
import { swal } from "../lib/swal";
import type { Company, PriceUnit, Product, Warehouse } from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Loading";

export function MasterDataPage() {
  const [tab, setTab] = useState<"products" | "companies">("products");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [products, setProducts] = useState<Product[]>([]);
  const [companies, setCompanies] = useState<Company[]>([]);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);

  const [showProdModal, setShowProdModal] = useState(false);
  const [pId, setPId] = useState<number | null>(null);
  const [pCode, setPCode] = useState("");
  const [pName, setPName] = useState("");
  const [pCat, setPCat] = useState<Product["category"]>("paddy");
  const [pPrice, setPPrice] = useState("0");
  const [pUnit, setPUnit] = useState<PriceUnit>("ton");
  const [pWhId, setPWhId] = useState<number | "">("");
  const [pActive, setPActive] = useState(true);

  const [showCompModal, setShowCompModal] = useState(false);
  const [cId, setCId] = useState<number | null>(null);
  const [cCode, setCCode] = useState("");
  const [cName, setCName] = useState("");
  const [cPhone, setCPhone] = useState("");
  const [cAddr, setCAddr] = useState("");
  const [cTax, setCTax] = useState("");
  const [cType, setCType] = useState<Company["company_type"]>("both");
  const [cActive, setCActive] = useState(true);

  const loadAll = async () => {
    setLoading(true);
    try {
      const [p, c, w] = await Promise.all([
        api.listProducts(false),
        api.listCompanies(false),
        api.listWarehouses(true),
      ]);
      setProducts(p);
      setCompanies(c);
      setWarehouses(w);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadAll();
  }, []);

  const openNewProduct = () => {
    setPId(null);
    setPCode("");
    setPName("");
    setPCat("paddy");
    setPPrice("0");
    setPUnit("ton");
    setPWhId("");
    setPActive(true);
    setShowProdModal(true);
  };

  const openNewCompany = () => {
    setCId(null);
    setCCode("");
    setCName("");
    setCPhone("");
    setCAddr("");
    setCTax("");
    setCType("both");
    setCActive(true);
    setShowCompModal(true);
  };

  const handleSaveProduct = async () => {
    setSaving(true);
    try {
      await api.upsertProduct({
        id: pId,
        code: pCode,
        name: pName,
        category: pCat,
        default_price: parseFloat(pPrice) || 0,
        default_price_unit: pUnit,
        default_warehouse_id: pWhId === "" ? null : Number(pWhId),
        is_active: pActive,
      });
      void swal.toastSuccess(pId ? "อัปเดตข้อมูลสินค้าแล้ว" : "เพิ่มสินค้าใหม่เรียบร้อย");
      setShowProdModal(false);
      await loadAll();
    } catch (err) {
      void swal.alertError("บันทึกสินค้าไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleSaveCompany = async () => {
    setSaving(true);
    try {
      await api.upsertCompany({
        id: cId,
        code: cCode,
        name: cName,
        phone: cPhone,
        address: cAddr,
        tax_id: cTax,
        company_type: cType,
        is_active: cActive,
      });
      void swal.toastSuccess(cId ? "อัปเดตข้อมูลบริษัทแล้ว" : "เพิ่มบริษัทใหม่เรียบร้อย");
      setShowCompModal(false);
      await loadAll();
    } catch (err) {
      void swal.alertError("บันทึกบริษัทไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const productCols: ColumnDef<Product>[] = [
    { key: "code", header: "รหัส", sortable: true, render: (p) => <span className="font-mono-num font-bold">{p.code}</span> },
    { key: "name", header: "ชื่อสินค้า", sortable: true, render: (p) => <span className="font-semibold text-stone-900">{p.name}</span> },
    { key: "category", header: "หมวดหมู่", sortable: true, render: (p) => <span className="text-stone-600">{categoryLabel(p.category)}</span> },
    {
      key: "default_price",
      header: "ราคากลางเริ่มต้น",
      align: "right",
      sortable: true,
      render: (p) => (
        <span className="font-mono-num font-semibold">
          {formatMoney(p.default_price)} บ./{p.default_price_unit === "ton" ? "ตัน" : "กก."}
        </span>
      ),
    },
    {
      key: "default_warehouse_name",
      header: "คลังอัตโนมัติ",
      sortable: true,
      render: (p) =>
        p.default_warehouse_name ? (
          <span className="rounded-full bg-amber-50 border border-amber-200 px-2.5 py-0.5 text-xs font-medium text-amber-900">
            {p.default_warehouse_name}
          </span>
        ) : (
          <span className="text-xs text-stone-400">ไม่ได้กำหนด</span>
        ),
    },
    {
      key: "is_active",
      header: "สถานะ",
      sortable: true,
      render: (p) => (
        <span className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${p.is_active ? "bg-emerald-100 text-emerald-800" : "bg-stone-200 text-stone-500"}`}>
          {p.is_active ? "ใช้งาน" : "ปิดใช้งาน"}
        </span>
      ),
    },
    {
      key: "actions",
      header: "จัดการ",
      align: "right",
      render: (p) => (
        <button
          onClick={() => {
            setPId(p.id);
            setPCode(p.code);
            setPName(p.name);
            setPCat(p.category);
            setPPrice(String(p.default_price));
            setPUnit(p.default_price_unit);
            setPWhId(p.default_warehouse_id ?? "");
            setPActive(p.is_active);
            setShowProdModal(true);
          }}
          className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-3 py-1 text-xs font-semibold hover:bg-stone-100 cursor-pointer"
        >
          <Edit3 className="h-3.5 w-3.5" />
          แก้ไข
        </button>
      ),
    },
  ];

  const companyCols: ColumnDef<Company>[] = [
    { key: "code", header: "รหัส", sortable: true, render: (c) => <span className="font-mono-num font-bold">{c.code}</span> },
    {
      key: "name",
      header: "ชื่อบริษัท / เกษตรกร",
      sortable: true,
      render: (c) => (
        <div>
          <div className="font-semibold text-stone-900">{c.name}</div>
          <div className="text-xs text-stone-500">{c.address || "-"}</div>
        </div>
      ),
    },
    { key: "company_type", header: "ประเภทคู่ค้า", sortable: true, render: (c) => <span className="text-xs font-medium">{companyTypeLabel(c.company_type)}</span> },
    { key: "phone", header: "เบอร์โทร", render: (c) => <span className="text-xs">{c.phone || "-"}</span> },
    {
      key: "is_active",
      header: "สถานะ",
      sortable: true,
      render: (c) => (
        <span className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${c.is_active ? "bg-emerald-100 text-emerald-800" : "bg-stone-200 text-stone-500"}`}>
          {c.is_active ? "ใช้งาน" : "ปิดใช้งาน"}
        </span>
      ),
    },
    {
      key: "actions",
      header: "จัดการ",
      align: "right",
      render: (c) => (
        <button
          onClick={() => {
            setCId(c.id);
            setCCode(c.code);
            setCName(c.name);
            setCPhone(c.phone);
            setCAddr(c.address);
            setCTax(c.tax_id);
            setCType(c.company_type);
            setCActive(c.is_active);
            setShowCompModal(true);
          }}
          className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-3 py-1 text-xs font-semibold hover:bg-stone-100 cursor-pointer"
        >
          <Edit3 className="h-3.5 w-3.5" />
          แก้ไข
        </button>
      ),
    },
  ];

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold text-stone-900">จัดการข้อมูลหลัก (สินค้าและบริษัท)</h1>
          <p className="text-sm text-stone-500">
            แสดงข้อมูลในตาราง Dynamic Table พร้อมเพิ่ม/แก้ไขผ่าน Modal
          </p>
        </div>

        <button
          onClick={tab === "products" ? openNewProduct : openNewCompany}
          className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer"
        >
          <Plus className="h-4 w-4" />
          {tab === "products" ? "เพิ่มสินค้าใหม่" : "เพิ่มบริษัท / คู่ค้าใหม่"}
        </button>
      </div>

      <div className="inline-flex rounded-xl bg-stone-200/80 p-1">
        <button
          onClick={() => setTab("products")}
          className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-sm font-semibold cursor-pointer ${
            tab === "products" ? "bg-white text-stone-900 shadow-2xs" : "text-stone-600"
          }`}
        >
          <Package className="h-4 w-4" />
          สินค้า ({products.length})
        </button>
        <button
          onClick={() => setTab("companies")}
          className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-sm font-semibold cursor-pointer ${
            tab === "companies" ? "bg-white text-stone-900 shadow-2xs" : "text-stone-600"
          }`}
        >
          <Building2 className="h-4 w-4" />
          บริษัท / คู่ค้า ({companies.length})
        </button>
      </div>

      {tab === "products" ? (
        <DataTable
          data={products}
          columns={productCols}
          rowKey={(p) => p.id}
          loading={loading}
          searchPlaceholder="ค้นหารหัสหรือชื่อสินค้า..."
        />
      ) : (
        <DataTable
          data={companies}
          columns={companyCols}
          rowKey={(c) => c.id}
          loading={loading}
          searchPlaceholder="ค้นหารหัส ชื่อบริษัท หรือเบอร์โทร..."
        />
      )}

      <Modal
        open={showProdModal}
        onClose={() => setShowProdModal(false)}
        onSubmit={() => {
          if (!saving) void handleSaveProduct();
        }}
        title={pId ? "แก้ไขข้อมูลสินค้า" : "เพิ่มสินค้าใหม่"}
        footer={
          <>
            <button onClick={() => setShowProdModal(false)} className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer">ยกเลิก</button>
            <button disabled={saving} onClick={() => void handleSaveProduct()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white cursor-pointer">
              {saving && <Spinner />}
              บันทึกสินค้า
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">รหัสสินค้า *</label>
              <input value={pCode} onChange={(e) => setPCode(e.target.value)} placeholder="เช่น P004" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">หมวดหมู่</label>
              <select value={pCat} onChange={(e) => setPCat(e.target.value as Product["category"])} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm">
                <option value="paddy">ข้าวเปลือก</option>
                <option value="milled_rice">ข้าวสาร</option>
                <option value="broken_rice">ปลายข้าว</option>
                <option value="bran">รำข้าว</option>
                <option value="husk">แกลบ</option>
                <option value="other">อื่น ๆ</option>
              </select>
            </div>
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">ชื่อสินค้า *</label>
            <input value={pName} onChange={(e) => setPName(e.target.value)} placeholder="เช่น ข้าวเปลือกหอมปทุม" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">ราคากลาง</label>
              <input type="number" step="0.01" value={pPrice} onChange={(e) => setPPrice(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num" />
            </div>
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">หน่วยราคา</label>
              <select value={pUnit} onChange={(e) => setPUnit(e.target.value as PriceUnit)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm">
                <option value="ton">บาท / ตัน</option>
                <option value="kg">บาท / กก.</option>
              </select>
            </div>
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">
              โกดังเริ่มต้นอัตโนมัติ (เมื่อเลือกสินค้านี้จะเลือกโกดังนี้ให้อัตโนมัติ)
            </label>
            <select
              value={pWhId}
              onChange={(e) => setPWhId(e.target.value ? Number(e.target.value) : "")}
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
            >
              <option value="">-- ไม่ระบุ (เลือกเองหน้างาน) --</option>
              {warehouses.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.code} - {w.name}
                </option>
              ))}
            </select>
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={pActive} onChange={(e) => setPActive(e.target.checked)} />
            เปิดใช้งานสินค้านี้
          </label>
        </div>
      </Modal>

      <Modal
        open={showCompModal}
        onClose={() => setShowCompModal(false)}
        onSubmit={() => {
          if (!saving) void handleSaveCompany();
        }}
        title={cId ? "แก้ไขข้อมูลบริษัท / คู่ค้า" : "เพิ่มบริษัท / คู่ค้าใหม่"}
        footer={
          <>
            <button onClick={() => setShowCompModal(false)} className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer">ยกเลิก</button>
            <button disabled={saving} onClick={() => void handleSaveCompany()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white cursor-pointer">
              {saving && <Spinner />}
              บันทึกบริษัท
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">รหัสบริษัท *</label>
              <input value={cCode} onChange={(e) => setCCode(e.target.value)} placeholder="เช่น C004" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">ประเภทคู่ค้า</label>
              <select value={cType} onChange={(e) => setCType(e.target.value as Company["company_type"])} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm">
                <option value="supplier">ผู้ขาย / เกษตรกร</option>
                <option value="buyer">ผู้ซื้อ / ลูกค้า</option>
                <option value="both">ทั้งรับซื้อและขายออก</option>
              </select>
            </div>
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">ชื่อบริษัท / เกษตรกร *</label>
            <input value={cName} onChange={(e) => setCName(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">เบอร์โทรศัพท์</label>
              <input value={cPhone} onChange={(e) => setCPhone(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">เลขผู้เสียภาษี</label>
              <input value={cTax} onChange={(e) => setCTax(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
            </div>
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">ที่อยู่</label>
            <input value={cAddr} onChange={(e) => setCAddr(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={cActive} onChange={(e) => setCActive(e.target.checked)} />
            เปิดใช้งานบริษัทนี้
          </label>
        </div>
      </Modal>
    </div>
  );
}
