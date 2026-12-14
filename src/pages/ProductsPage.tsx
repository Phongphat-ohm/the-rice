import { useEffect, useMemo, useState } from "react";
import { AlertCircle, Edit3, Package, Plus, RefreshCw } from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { categoryLabel, formatMoney } from "../lib/format";
import { swal } from "../lib/swal";
import type { PriceUnit, Product, SessionUser, Warehouse } from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Loading";
import { Autocomplete } from "../components/Autocomplete";

const CATEGORY_OPTIONS: { value: "all" | Product["category"]; label: string }[] = [
  { value: "all", label: "ทั้งหมด" },
  { value: "paddy", label: "ข้าวเปลือก" },
  { value: "milled_rice", label: "ข้าวสาร" },
  { value: "broken_rice", label: "ปลายข้าว" },
  { value: "bran", label: "รำข้าว" },
  { value: "husk", label: "แกลบ" },
  { value: "other", label: "อื่น ๆ" },
];

export function ProductsPage({ user }: { user: SessionUser }) {
  const caps = useCapabilities();
  const canManage = caps.canWriteMaster && hasPermission(user, "products.manage");
  const [loading, setLoading] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [products, setProducts] = useState<Product[]>([]);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [categoryFilter, setCategoryFilter] = useState<"all" | Product["category"]>("all");

  const [showModal, setShowModal] = useState(false);
  const [pId, setPId] = useState<number | null>(null);
  const [pCode, setPCode] = useState("");
  const [pName, setPName] = useState("");
  const [pCat, setPCat] = useState<Product["category"]>("paddy");
  const [pPrice, setPPrice] = useState("0");
  const [pUnit, setPUnit] = useState<PriceUnit>("ton");
  const [pWhId, setPWhId] = useState<number | "">("");
  const [pActive, setPActive] = useState(true);

  const loadData = async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const [p, w] = await Promise.all([api.listProducts(false), api.listWarehouses(true)]);
      setProducts(p);
      setWarehouses(w);
    } catch (err) {
      const msg = String(err);
      setErrorMsg(msg);
      void swal.toastError(msg);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadData();
  }, []);

  const categoryCounts = useMemo(() => {
    const counts: Record<string, number> = { all: products.length };
    for (const p of products) {
      counts[p.category] = (counts[p.category] ?? 0) + 1;
    }
    return counts;
  }, [products]);

  const filteredProducts = useMemo(() => {
    if (categoryFilter === "all") return products;
    return products.filter((p) => p.category === categoryFilter);
  }, [products, categoryFilter]);

  const openNewProduct = () => {
    setPId(null);
    setPCode("");
    setPName("");
    setPCat(categoryFilter === "all" ? "paddy" : categoryFilter);
    setPPrice("0");
    setPUnit(categoryFilter === "paddy" || categoryFilter === "all" ? "ton" : "kg");
    setPWhId("");
    setPActive(true);
    setShowModal(true);
  };

  const handleSaveProduct = async () => {
    if (!canManage) return;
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
      setShowModal(false);
      await loadData();
    } catch (err) {
      void swal.alertError("บันทึกสินค้าไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const columns: ColumnDef<Product>[] = [
    {
      key: "code",
      header: "รหัส",
      sortable: true,
      render: (p) => <span className="font-mono-num font-bold">{p.code}</span>,
    },
    {
      key: "name",
      header: "ชื่อสินค้า",
      sortable: true,
      render: (p) => <span className="font-semibold text-stone-900">{p.name}</span>,
    },
    {
      key: "category",
      header: "หมวดหมู่",
      sortable: true,
      render: (p) => (
        <span className="rounded-lg bg-stone-100 px-2 py-0.5 text-xs font-medium text-stone-700">
          {categoryLabel(p.category)}
        </span>
      ),
    },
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
          <span className="rounded-full border border-amber-200 bg-amber-50 px-2.5 py-0.5 text-xs font-medium text-amber-900">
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
        <span
          className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            p.is_active ? "bg-emerald-100 text-emerald-800" : "bg-stone-200 text-stone-500"
          }`}
        >
          {p.is_active ? "ใช้งาน" : "ปิดใช้งาน"}
        </span>
      ),
    },
    {
      key: "actions",
      header: "จัดการ",
      align: "right",
      render: (p) =>
        canManage ? (
          <button
            type="button"
            onClick={() => {
              setPId(p.id);
              setPCode(p.code);
              setPName(p.name);
              setPCat(p.category);
              setPPrice(String(p.default_price));
              setPUnit(p.default_price_unit);
              setPWhId(p.default_warehouse_id ?? "");
              setPActive(p.is_active);
              setShowModal(true);
            }}
            className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-3 py-1 text-xs font-semibold hover:bg-stone-100 cursor-pointer"
          >
            <Edit3 className="h-3.5 w-3.5" />
            แก้ไข
          </button>
        ) : (
          <span className="text-xs text-stone-400">-</span>
        ),
    },
  ];

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-bold text-stone-900">
            <Package className="h-6 w-6 text-amber-700" />
            จัดการสินค้า
          </h1>
          <p className="text-sm text-stone-500">
            กำหนดรายการข้าวเปลือก ข้าวสาร ปลายข้าว รำข้าว แกลบ ราคากลาง และคลังเริ่มต้นอัตโนมัติ
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void loadData()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
          >
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            รีเฟรช
          </button>
          {canManage && (
            <button
              type="button"
              onClick={openNewProduct}
              className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer"
            >
              <Plus className="h-4 w-4" />
              เพิ่มสินค้าใหม่
            </button>
          )}
        </div>
      </div>

      {/* Category Filter Strip */}
      <div className="flex flex-wrap items-center gap-1.5 rounded-2xl border border-stone-200 bg-white p-2 shadow-2xs">
        {CATEGORY_OPTIONS.map((opt) => {
          const active = categoryFilter === opt.value;
          const count = categoryCounts[opt.value] ?? 0;
          return (
            <button
              key={opt.value}
              type="button"
              onClick={() => setCategoryFilter(opt.value)}
              className={`inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-semibold transition cursor-pointer ${
                active
                  ? "bg-amber-700 text-white shadow-2xs"
                  : "text-stone-600 hover:bg-stone-100 hover:text-stone-900"
              }`}
            >
              <span>{opt.label}</span>
              <span
                className={`rounded-md px-1.5 py-0.2 font-mono-num text-[11px] ${
                  active ? "bg-amber-800/80 text-amber-50" : "bg-stone-200/80 text-stone-600"
                }`}
              >
                {count}
              </span>
            </button>
          );
        })}
      </div>

      {errorMsg ? (
        <div className="flex flex-col items-center justify-center gap-2 rounded-2xl border border-rose-200 bg-rose-50/70 py-10 text-center">
          <AlertCircle className="h-6 w-6 text-rose-600" />
          <div className="text-sm font-bold text-rose-900">โหลดข้อมูลสินค้าไม่สำเร็จ</div>
          <div className="text-xs text-rose-700">{errorMsg}</div>
          <button
            type="button"
            onClick={() => void loadData()}
            className="mt-1 rounded-xl bg-rose-700 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-rose-800 cursor-pointer"
          >
            ลองใหม่อีกครั้ง
          </button>
        </div>
      ) : (
        <DataTable
          data={filteredProducts}
          columns={columns}
          rowKey={(p) => p.id}
          loading={loading}
          searchPlaceholder="ค้นหารหัสหรือชื่อสินค้า..."
          emptyText="ยังไม่มีสินค้าในหมวดหมู่นี้"
        />
      )}

      <Modal
        open={showModal}
        onClose={() => setShowModal(false)}
        onSubmit={() => {
          if (!saving) void handleSaveProduct();
        }}
        title={pId ? "แก้ไขข้อมูลสินค้า" : "เพิ่มสินค้าใหม่"}
        footer={
          <>
            <button
              type="button"
              onClick={() => setShowModal(false)}
              className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer"
            >
              ยกเลิก
            </button>
            <button
              type="submit"
              disabled={saving}
              className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
            >
              {saving && <Spinner className="h-4 w-4" />}
              บันทึกสินค้า
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="prod-code" className="mb-1 block text-xs font-semibold text-stone-600">
                รหัสสินค้า *
              </label>
              <input
                id="prod-code"
                value={pCode}
                onChange={(e) => setPCode(e.target.value)}
                placeholder="เช่น P004"
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="prod-cat" className="mb-1 block text-xs font-semibold text-stone-600">
                หมวดหมู่
              </label>
              <select
                id="prod-cat"
                value={pCat}
                onChange={(e) => setPCat(e.target.value as Product["category"])}
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
              >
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
            <label htmlFor="prod-name" className="mb-1 block text-xs font-semibold text-stone-600">
              ชื่อสินค้า *
            </label>
            <input
              id="prod-name"
              value={pName}
              onChange={(e) => setPName(e.target.value)}
              placeholder="เช่น ข้าวเปลือกหอมปทุม"
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
            />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="prod-price" className="mb-1 block text-xs font-semibold text-stone-600">
                ราคากลาง
              </label>
              <input
                id="prod-price"
                type="number"
                step="0.01"
                value={pPrice}
                onChange={(e) => setPPrice(e.target.value)}
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num"
              />
            </div>
            <div>
              <label htmlFor="prod-unit" className="mb-1 block text-xs font-semibold text-stone-600">
                หน่วยราคา
              </label>
              <select
                id="prod-unit"
                value={pUnit}
                onChange={(e) => setPUnit(e.target.value as PriceUnit)}
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
              >
                <option value="ton">บาท / ตัน</option>
                <option value="kg">บาท / กก.</option>
              </select>
            </div>
          </div>
          <div>
            <label htmlFor="prod-wh" className="mb-1 block text-xs font-semibold text-stone-600">
              โกดังเริ่มต้นอัตโนมัติ (เมื่อเลือกสินค้านี้จะเลือกโกดังนี้ให้อัตโนมัติ)
            </label>
            <Autocomplete
              id="prod-wh"
              value={pWhId}
              onChange={(val) => setPWhId(val ? Number(val) : "")}
              placeholder="พิมพ์ค้นหาโกดังเริ่มต้น (ไม่บังคับ)..."
              emptyText="ไม่พบโกดังที่ค้นหา"
              options={warehouses.map((w) => ({
                value: w.id,
                label: `${w.code} : ${w.name}`,
                sublabel: w.location || undefined,
              }))}
            />
          </div>
          <label className="flex items-center gap-2 text-sm cursor-pointer">
            <input
              type="checkbox"
              checked={pActive}
              onChange={(e) => setPActive(e.target.checked)}
              className="accent-amber-700 cursor-pointer"
            />
            เปิดใช้งานสินค้านี้
          </label>
        </div>
      </Modal>
    </div>
  );
}
