import { useEffect, useMemo, useState } from "react";
import {
  ArrowLeftRight,
  Building,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  Warehouse as WarehouseIcon,
} from "lucide-react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { api, useCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { categoryLabel, formatThaiDateTime, formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type {
  Product,
  SessionUser,
  StockMovement,
  Warehouse,
  WarehouseStockRow,
} from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Loading";
import { Autocomplete } from "../components/Autocomplete";

export function WarehousePage({ user }: { user: SessionUser }) {
  const caps = useCapabilities();
  const canManage = caps.canWriteWarehouses && hasPermission(user, "warehouse.manage");
  const canAdjust = caps.canWriteStock && hasPermission(user, "warehouse.adjust");
  const canTransfer = caps.canWriteStock && hasPermission(user, "warehouse.transfer");
  const [loading, setLoading] = useState(true);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [stockRows, setStockRows] = useState<WarehouseStockRow[]>([]);
  const [movements, setMovements] = useState<StockMovement[]>([]);
  const [selectedWhId, setSelectedWhId] = useState<number | "">("");
  const [subTab, setSubTab] = useState<"stock" | "movements" | "warehouses">("stock");

  const [showWhModal, setShowWhModal] = useState(false);
  const [whEditId, setWhEditId] = useState<number | null>(null);
  const [whCode, setWhCode] = useState("");
  const [whName, setWhName] = useState("");
  const [whLoc, setWhLoc] = useState("");
  const [whCap, setWhCap] = useState("500");
  const [whActive, setWhActive] = useState(true);

  const [showAdjustModal, setShowAdjustModal] = useState(false);
  const [adjWhId, setAdjWhId] = useState<number | "">("");
  const [adjProdId, setAdjProdId] = useState<number | "">("");
  const [adjQty, setAdjQty] = useState("");
  const [adjNote, setAdjNote] = useState("");

  const [showTransferModal, setShowTransferModal] = useState(false);
  const [trfFromId, setTrfFromId] = useState<number | "">("");
  const [trfToId, setTrfToId] = useState<number | "">("");
  const [trfProdId, setTrfProdId] = useState<number | "">("");
  const [trfQty, setTrfQty] = useState("");
  const [trfNote, setTrfNote] = useState("");

  const [saving, setSaving] = useState(false);

  const loadData = async (whFilter: number | "" = selectedWhId) => {
    setLoading(true);
    try {
      const whParam = whFilter === "" ? null : whFilter;
      const [whs, prods, stocks, mvs] = await Promise.all([
        api.listWarehouses(false),
        api.listProducts(true),
        api.getWarehouseStockSummary(whParam),
        api.listStockMovements(whParam, 300),
      ]);
      setWarehouses(whs);
      setProducts(prods);
      setStockRows(stocks);
      setMovements(mvs);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadData(selectedWhId);
  }, [selectedWhId]);

  const totalTons = useMemo(
    () => stockRows.reduce((acc, r) => acc + r.total_tons, 0),
    [stockRows]
  );

  const chartData = useMemo(() => {
    const map = new Map<string, { name: string; tons: number }>();
    for (const r of stockRows) {
      const key = r.product_id != null ? `id:${r.product_id}` : `name:${r.product_name}`;
      const prev = map.get(key);
      if (prev) {
        prev.tons += r.total_tons;
      } else {
        map.set(key, { name: r.product_name, tons: r.total_tons });
      }
    }
    return Array.from(map.values()).map(({ name, tons }) => ({
      name,
      tons: Math.round(tons * 100) / 100,
    }));
  }, [stockRows]);

  const handleSaveWarehouse = async () => {
    if (!canManage) return;
    setSaving(true);
    try {
      await api.upsertWarehouse({
        id: whEditId,
        code: whCode,
        name: whName,
        location: whLoc,
        capacity_tons: parseFloat(whCap) || 0,
        is_active: whActive,
      });
      void swal.toastSuccess("บันทึกข้อมูลโกดังเรียบร้อย");
      setShowWhModal(false);
      await loadData();
    } catch (err) {
      void swal.alertError("บันทึกโกดังไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleAdjustStock = async () => {
    if (!canAdjust) return;
    const prod = products.find((p) => p.id === Number(adjProdId));
    if (!adjWhId || !prod) {
      void swal.toastError("กรุณาเลือกโกดังและสินค้า");
      return;
    }
    setSaving(true);
    try {
      await api.adjustStock({
        warehouse_id: Number(adjWhId),
        product_id: prod.id,
        product_name: prod.name,
        product_category: prod.category,
        quantity_kg: parseFloat(adjQty) || 0,
        note: adjNote,
      });
      void swal.toastSuccess("ปรับยอดสต็อกเรียบร้อย");
      setShowAdjustModal(false);
      setAdjQty("");
      setAdjNote("");
      await loadData();
    } catch (err) {
      void swal.alertError("ปรับยอดสต็อกไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleTransferStock = async () => {
    if (!canTransfer) return;
    const prod = products.find((p) => p.id === Number(trfProdId));
    if (!trfFromId || !trfToId || !prod) {
      void swal.toastError("กรุณาเลือกโกดังต้นทาง ปลายทาง และสินค้า");
      return;
    }
    setSaving(true);
    try {
      await api.transferStock({
        from_warehouse_id: Number(trfFromId),
        to_warehouse_id: Number(trfToId),
        product_id: prod.id,
        product_name: prod.name,
        product_category: prod.category,
        quantity_kg: parseFloat(trfQty) || 0,
        note: trfNote,
      });
      void swal.toastSuccess("โอนย้ายสต็อกระหว่างโกดังเรียบร้อย");
      setShowTransferModal(false);
      setTrfQty("");
      setTrfNote("");
      await loadData();
    } catch (err) {
      void swal.alertError("โอนย้ายสต็อกไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const stockColumns: ColumnDef<WarehouseStockRow>[] = [
    {
      key: "warehouse_name",
      header: "โกดัง / คลังสินค้า",
      sortable: true,
      render: (r) => <span className="font-semibold text-stone-900">{r.warehouse_name}</span>,
    },
    {
      key: "product_name",
      header: "สินค้า",
      sortable: true,
      render: (r) => (
        <div>
          <div className="font-semibold text-stone-900">{r.product_name}</div>
          <div className="text-xs text-stone-500">{categoryLabel(r.product_category)}</div>
        </div>
      ),
    },
    {
      key: "total_tons",
      header: "คงเหลือ (ตัน)",
      align: "right",
      sortable: true,
      render: (r) => (
        <span className="font-mono-num text-base font-bold text-amber-800">
          {formatWeight(r.total_tons)} ตัน
        </span>
      ),
    },
    {
      key: "total_kg",
      header: "คงเหลือ (กก.)",
      align: "right",
      sortable: true,
      render: (r) => (
        <span className="font-mono-num text-stone-700">{formatWeight(r.total_kg)} กก.</span>
      ),
    },
  ];

  const movementColumns: ColumnDef<StockMovement>[] = [
    {
      key: "created_at",
      header: "วัน-เวลา",
      sortable: true,
      render: (m) => (
        <span className="text-xs font-mono-num text-stone-600">
          {formatThaiDateTime(m.created_at)}
        </span>
      ),
    },
    {
      key: "warehouse_name_snapshot",
      header: "โกดัง",
      sortable: true,
      render: (m) => <span className="font-medium">{m.warehouse_name_snapshot}</span>,
    },
    {
      key: "product_name_snapshot",
      header: "สินค้า",
      sortable: true,
      render: (m) => <span className="font-semibold text-stone-900">{m.product_name_snapshot}</span>,
    },
    {
      key: "movement_type",
      header: "ประเภท",
      sortable: true,
      render: (m) => {
        const badge: Record<string, { label: string; cls: string }> = {
          in: { label: "รับซื้อเข้า", cls: "bg-emerald-100 text-emerald-800" },
          out: { label: "ขายออก", cls: "bg-blue-100 text-blue-800" },
          adjust: { label: "ปรับยอด", cls: "bg-amber-100 text-amber-900" },
          transfer_in: { label: "รับโอนเข้า", cls: "bg-teal-100 text-teal-800" },
          transfer_out: { label: "โอนออก", cls: "bg-orange-100 text-orange-800" },
          void_reversal: { label: "คืนยอดจากยกเลิกบิล", cls: "bg-red-100 text-red-700" },
        };
        const info = badge[m.movement_type] ?? { label: m.movement_type, cls: "bg-stone-100" };
        return (
          <span className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${info.cls}`}>
            {info.label}
          </span>
        );
      },
    },
    {
      key: "quantity_kg",
      header: "จำนวน (กก.)",
      align: "right",
      sortable: true,
      render: (m) => (
        <span
          className={`font-mono-num font-bold ${
            m.quantity_kg >= 0 ? "text-emerald-700" : "text-rose-700"
          }`}
        >
          {m.quantity_kg >= 0 ? "+" : ""}
          {formatWeight(m.quantity_kg)}
        </span>
      ),
    },
    {
      key: "reference_no",
      header: "เลขที่อ้างอิง / หมายเหตุ",
      render: (m) => (
        <div className="text-xs">
          <div className="font-mono-num font-semibold text-stone-800">{m.reference_no || "-"}</div>
          <div className="text-stone-500">{m.note}</div>
        </div>
      ),
    },
  ];

  const warehouseColumns: ColumnDef<Warehouse>[] = [
    { key: "code", header: "รหัส", sortable: true, render: (w) => <span className="font-mono-num font-bold">{w.code}</span> },
    { key: "name", header: "ชื่อโกดัง / คลังสินค้า", sortable: true, render: (w) => <span className="font-semibold">{w.name}</span> },
    { key: "location", header: "ตำแหน่ง", render: (w) => <span className="text-stone-600">{w.location || "-"}</span> },
    { key: "capacity_tons", header: "ความจุ (ตัน)", align: "right", sortable: true, render: (w) => <span className="font-mono-num">{formatWeight(w.capacity_tons)} ตัน</span> },
    {
      key: "is_active",
      header: "สถานะ",
      render: (w) => (
        <span className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${w.is_active ? "bg-emerald-100 text-emerald-800" : "bg-stone-200 text-stone-500"}`}>
          {w.is_active ? "ใช้งาน" : "ปิดใช้งาน"}
        </span>
      ),
    },
    {
      key: "actions",
      header: "แก้ไข",
      align: "right",
      render: (w) =>
        canManage ? (
          <button
            onClick={() => {
              setWhEditId(w.id);
              setWhCode(w.code);
              setWhName(w.name);
              setWhLoc(w.location);
              setWhCap(String(w.capacity_tons));
              setWhActive(w.is_active);
              setShowWhModal(true);
            }}
            className="rounded-lg border border-stone-200 px-3 py-1 text-xs font-medium hover:bg-stone-100 cursor-pointer"
          >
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
        <div className="flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-amber-100 text-amber-800">
            <WarehouseIcon className="h-6 w-6" />
          </div>
          <div>
            <h1 className="text-2xl font-bold text-stone-900">คลังสินค้าและสต็อกแยกโกดัง</h1>
            <p className="text-sm text-stone-500">
              ติดตามปริมาณข้าวคงเหลือแยกตามโกดัง (ตัน/กก.) อัปเดตอัตโนมัติจากการรับซื้อ-ขายออก
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={() => void loadData()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm font-medium text-stone-700 hover:bg-stone-50 cursor-pointer"
          >
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          </button>
          {canAdjust && (
            <button
              onClick={() => {
                setAdjWhId(warehouses[0]?.id ?? "");
                setAdjProdId(products[0]?.id ?? "");
                setShowAdjustModal(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
            >
              <SlidersHorizontal className="h-4 w-4 text-amber-700" />
              ปรับยอดสต็อก
            </button>
          )}
          {canTransfer && (
            <button
              onClick={() => {
                setTrfFromId(warehouses[0]?.id ?? "");
                setTrfToId(warehouses[1]?.id ?? "");
                setTrfProdId(products[0]?.id ?? "");
                setShowTransferModal(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
            >
              <ArrowLeftRight className="h-4 w-4 text-blue-700" />
              โอนย้ายระหว่างโกดัง
            </button>
          )}
          {canManage && (
            <button
              onClick={() => {
                setWhEditId(null);
                setWhCode("");
                setWhName("");
                setWhLoc("");
                setWhCap("500");
                setWhActive(true);
                setShowWhModal(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer"
            >
              <Plus className="h-4 w-4" />
              เพิ่มโกดัง
            </button>
          )}
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
        <div className="lg:col-span-4 rounded-2xl border border-amber-200 bg-white p-5 shadow-xs flex flex-col justify-between">
          <div>
            <label className="block text-xs font-semibold text-stone-500 mb-1.5">
              กรองตามโกดัง / คลังสินค้า
            </label>
            <Autocomplete
              ariaLabel="กรองตามโกดังหรือคลังสินค้า"
              value={selectedWhId}
              onChange={(val) => setSelectedWhId(val ? Number(val) : "")}
              placeholder={`ทุกโกดังรวมกัน (${warehouses.length} แห่ง) พิมพ์เพื่อค้นหา...`}
              emptyText="ไม่พบโกดังที่ค้นหา"
              options={warehouses.map((w) => ({
                value: w.id,
                label: `${w.code} : ${w.name}`,
                sublabel: w.location || undefined,
              }))}
            />
          </div>

          <div className="mt-5 rounded-xl bg-amber-50 border border-amber-200/80 p-4">
            <div className="text-xs font-semibold text-amber-800">ปริมาณสินค้าคงเหลือรวม</div>
            <div className="text-3xl font-extrabold font-mono-num text-amber-900 mt-1">
              {formatWeight(totalTons)} <span className="text-sm font-normal">ตัน</span>
            </div>
            <div className="text-xs text-amber-700 mt-0.5">
              ({formatWeight(totalTons * 1000)} กก.)
            </div>
          </div>
        </div>

        <div className="lg:col-span-8 rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
          <h3 className="text-sm font-bold text-stone-900 mb-3">
            กราฟปริมาณสินค้าคงเหลือในคลัง (หน่วย: ตัน)
          </h3>
          {chartData.length === 0 ? (
            <div className="flex h-48 items-center justify-center text-sm text-stone-400">
              ยังไม่มีสต็อกคงเหลือในคลังที่เลือก
            </div>
          ) : (
            <div className="h-52 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={chartData} margin={{ top: 5, right: 15, left: 0, bottom: 5 }}>
                  <CartesianGrid strokeDasharray="3 3" stroke="#e7e5e4" />
                  <XAxis dataKey="name" tick={{ fontSize: 11, fill: "#57534e" }} />
                  <YAxis tick={{ fontSize: 11, fill: "#57534e" }} unit=" ตัน" />
                  <Tooltip
                    formatter={(val) => [`${formatWeight(Number(val))} ตัน`, "คงเหลือ"]}
                    contentStyle={{ borderRadius: 12, borderColor: "#e7e5e4", fontSize: 12 }}
                  />
                  <Bar dataKey="tons" fill="#b45309" radius={[8, 8, 0, 0]} maxBarSize={52} />
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>
      </div>

      <div className="inline-flex rounded-xl bg-stone-200/80 p-1">
        {[
          { id: "stock", label: `ยอดคงเหลือแยกคลัง (${stockRows.length})` },
          { id: "movements", label: `ประวัติเข้า-ออกคลัง (${movements.length})` },
          { id: "warehouses", label: `รายชื่อโกดัง (${warehouses.length})` },
        ].map((t) => (
          <button
            key={t.id}
            onClick={() => setSubTab(t.id as "stock" | "movements" | "warehouses")}
            className={`rounded-lg px-4 py-2 text-sm font-semibold cursor-pointer ${
              subTab === t.id ? "bg-white text-stone-900 shadow-2xs" : "text-stone-600"
            }`}
          >
            {t.label}
          </button>
        ))}
      </div>

      {subTab === "stock" && (
        <DataTable
          data={stockRows}
          columns={stockColumns}
          rowKey={(r) => `${r.warehouse_id}-${r.product_id ?? r.product_name}`}
          loading={loading}
          searchPlaceholder="ค้นหาชื่อโกดังหรือชื่อสินค้า..."
          emptyText="ยังไม่มีสินค้าคงเหลือในโกดัง"
        />
      )}

      {subTab === "movements" && (
        <DataTable
          data={movements}
          columns={movementColumns}
          rowKey={(m) => m.id}
          loading={loading}
          searchPlaceholder="ค้นหาสินค้า, โกดัง, เลขที่ใบเสร็จ..."
          emptyText="ยังไม่มีประวัติการเคลื่อนไหวสต็อก"
        />
      )}

      {subTab === "warehouses" && (
        <DataTable
          data={warehouses}
          columns={warehouseColumns}
          rowKey={(w) => w.id}
          loading={loading}
          searchPlaceholder="ค้นหารหัสหรือชื่อโกดัง..."
        />
      )}

      <Modal
        open={showWhModal}
        onClose={() => setShowWhModal(false)}
        onSubmit={() => {
          if (!saving) void handleSaveWarehouse();
        }}
        title={whEditId ? "แก้ไขข้อมูลโกดัง" : "เพิ่มโกดัง / คลังสินค้าใหม่"}
        footer={
          <>
            <button onClick={() => setShowWhModal(false)} className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer">
              ยกเลิก
            </button>
            <button
              disabled={saving}
              onClick={() => void handleSaveWarehouse()}
              className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer"
            >
              {saving ? <Spinner /> : <Building className="h-4 w-4" />}
              บันทึก
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">รหัสโกดัง *</label>
              <input value={whCode} onChange={(e) => setWhCode(e.target.value)} placeholder="เช่น WH04" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">ความจุ (ตัน)</label>
              <input type="number" value={whCap} onChange={(e) => setWhCap(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num" />
            </div>
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">ชื่อโกดัง *</label>
            <input value={whName} onChange={(e) => setWhName(e.target.value)} placeholder="เช่น โกดัง 3 — ข้าวเปลือกหอมมะลิ" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">ตำแหน่งที่ตั้ง</label>
            <input value={whLoc} onChange={(e) => setWhLoc(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={whActive} onChange={(e) => setWhActive(e.target.checked)} />
            เปิดใช้งานโกดังนี้
          </label>
        </div>
      </Modal>

      <Modal
        open={showAdjustModal}
        onClose={() => setShowAdjustModal(false)}
        onSubmit={() => {
          if (!saving) void handleAdjustStock();
        }}
        title="ปรับยอดสต็อกสินค้าในโกดัง"
        subtitle="ใส่ค่าบวก (+) เพื่อเพิ่มยอดยกมา/รับเข้า หรือใส่ค่าลบ (-) เพื่อปรับลดยอด"
        footer={
          <>
            <button onClick={() => setShowAdjustModal(false)} className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer">ยกเลิก</button>
            <button disabled={saving} onClick={() => void handleAdjustStock()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white cursor-pointer">
              {saving && <Spinner />}
              บันทึกการปรับยอด
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">โกดัง *</label>
            <Autocomplete
              ariaLabel="เลือกโกดังสำหรับปรับยอด"
              value={adjWhId}
              clearable={false}
              onChange={(val) => setAdjWhId(val ? Number(val) : "")}
              placeholder="พิมพ์ค้นหาโกดัง..."
              options={warehouses
                .filter((w) => w.is_active)
                .map((w) => ({
                  value: w.id,
                  label: `${w.code} : ${w.name}`,
                  sublabel: w.location || undefined,
                }))}
            />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">สินค้า *</label>
            <Autocomplete
              ariaLabel="เลือกสินค้าสำหรับปรับยอด"
              value={adjProdId}
              clearable={false}
              onChange={(val) => setAdjProdId(val ? Number(val) : "")}
              placeholder="พิมพ์ค้นหารหัสหรือชื่อสินค้า..."
              options={products.map((p) => ({
                value: p.id,
                label: `${p.code} : ${p.name}`,
                sublabel: categoryLabel(p.category),
              }))}
            />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">จำนวนที่ปรับ (กก.) * (เช่น 10000 หรือ -500)</label>
            <input type="number" step="0.01" value={adjQty} onChange={(e) => setAdjQty(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num font-bold" />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">หมายเหตุ / เหตุผล</label>
            <input value={adjNote} onChange={(e) => setAdjNote(e.target.value)} placeholder="เช่น ยอดยกมาต้นเดือน / ตรวจนับสต็อก" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          </div>
        </div>
      </Modal>

      <Modal
        open={showTransferModal}
        onClose={() => setShowTransferModal(false)}
        onSubmit={() => {
          if (!saving) void handleTransferStock();
        }}
        title="โอนย้ายสต็อกสินค้าระหว่างโกดัง"
        footer={
          <>
            <button onClick={() => setShowTransferModal(false)} className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer">ยกเลิก</button>
            <button disabled={saving} onClick={() => void handleTransferStock()} className="inline-flex items-center gap-2 rounded-xl bg-blue-700 px-5 py-2 text-sm font-semibold text-white cursor-pointer">
              {saving && <Spinner />}
              ยืนยันการโอนย้าย
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">จากโกดังต้นทาง *</label>
              <Autocomplete
                ariaLabel="เลือกโกดังต้นทาง"
                value={trfFromId}
                clearable={false}
                onChange={(val) => setTrfFromId(val ? Number(val) : "")}
                placeholder="พิมพ์ค้นหาโกดังต้นทาง..."
                options={warehouses
                  .filter((w) => w.is_active)
                  .map((w) => ({
                    value: w.id,
                    label: `${w.code} : ${w.name}`,
                    sublabel: w.location || undefined,
                  }))}
              />
            </div>
            <div>
              <label className="block text-xs font-semibold text-stone-600 mb-1">ไปยังโกดังปลายทาง *</label>
              <Autocomplete
                ariaLabel="เลือกโกดังปลายทาง"
                value={trfToId}
                clearable={false}
                onChange={(val) => setTrfToId(val ? Number(val) : "")}
                placeholder="พิมพ์ค้นหาโกดังปลายทาง..."
                options={warehouses
                  .filter((w) => w.is_active)
                  .map((w) => ({
                    value: w.id,
                    label: `${w.code} : ${w.name}`,
                    sublabel: w.location || undefined,
                  }))}
              />
            </div>
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">สินค้า *</label>
            <Autocomplete
              ariaLabel="เลือกสินค้าสำหรับโอนย้าย"
              value={trfProdId}
              clearable={false}
              onChange={(val) => setTrfProdId(val ? Number(val) : "")}
              placeholder="พิมพ์ค้นหารหัสหรือชื่อสินค้า..."
              options={products.map((p) => ({
                value: p.id,
                label: `${p.code} : ${p.name}`,
                sublabel: categoryLabel(p.category),
              }))}
            />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">น้ำหนักที่โอนย้าย (กก.) *</label>
            <input type="number" step="0.01" min="0" value={trfQty} onChange={(e) => setTrfQty(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num font-bold" />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-600 mb-1">หมายเหตุ</label>
            <input value={trfNote} onChange={(e) => setTrfNote(e.target.value)} placeholder="เช่น ย้ายเข้าสีแปรรูป" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          </div>
        </div>
      </Modal>
    </div>
  );
}
