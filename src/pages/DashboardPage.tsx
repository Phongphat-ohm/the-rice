import { useEffect, useState } from "react";
import {
  ArrowDownLeft,
  ArrowUpRight,
  Clock,
  FileText,
  RefreshCw,
  Warehouse,
} from "lucide-react";
import { api, getCapabilities } from "../lib/api";
import { canAccessTab, hasAnyPermission, hasPermission } from "../lib/permissions";
import type { DashboardSummary, SessionUser, WarehouseStockRow, WeighTicket } from "../types/models";
import { formatMoney, formatThaiDateTime, formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import { DataTable, type ColumnDef } from "../components/DataTable";
import {
  MasterDataReadinessBanner,
  type MasterDataReadinessCounts,
} from "../components/MasterDataReadinessBanner";

interface Props {
  user: SessionUser;
  onNavigate: (tab: string) => void;
  onOpenPdf: (ticket: WeighTicket) => void;
}

export function DashboardPage({ user, onNavigate, onOpenPdf }: Props) {
  const caps = getCapabilities();
  const canViewBuy = canAccessTab(user, "buy", caps);
  const canViewSell = canAccessTab(user, "sell", caps);
  const canViewWarehouse = canAccessTab(user, "warehouse", caps);
  const canViewProducts = canAccessTab(user, "products", caps);
  const canViewCompanies = canAccessTab(user, "companies", caps);
  const canReadStock = hasAnyPermission(user, ["warehouse.view", "milling.view", "milling.create"]);

  const shouldCheckReadiness =
    user.is_super_admin ||
    hasAnyPermission(user, ["warehouse.manage", "products.manage", "companies.manage"]);
  const canCheckWarehouse =
    shouldCheckReadiness &&
    (hasPermission(user, "warehouse.view") || (caps.isDesktop && hasPermission(user, "warehouse.manage")));
  const canCheckProducts =
    shouldCheckReadiness &&
    (hasPermission(user, "products.view") || (caps.isDesktop && hasPermission(user, "products.manage")));
  const canCheckCompanies =
    shouldCheckReadiness &&
    (hasPermission(user, "companies.view") || (caps.isDesktop && hasPermission(user, "companies.manage")));

  const [summary, setSummary] = useState<DashboardSummary | null>(null);
  const [recent, setRecent] = useState<WeighTicket[]>([]);
  const [stocks, setStocks] = useState<WarehouseStockRow[]>([]);
  const [readinessCounts, setReadinessCounts] = useState<MasterDataReadinessCounts | null>(null);
  const [loading, setLoading] = useState(true);

  const loadData = async () => {
    setLoading(true);
    try {
      const [s, list, st, whs, prods, comps] = await Promise.all([
        api.getDashboardSummary(),
        api.listTickets({ limit: 50 }),
        canReadStock ? api.getWarehouseStockSummary(null) : Promise.resolve([]),
        canCheckWarehouse ? api.listWarehouses(true) : Promise.resolve(null),
        canCheckProducts ? api.listProducts(true) : Promise.resolve(null),
        canCheckCompanies ? api.listCompanies(true) : Promise.resolve(null),
      ]);
      setSummary(s);
      setRecent(list);
      setStocks(st);
      if (shouldCheckReadiness) {
        setReadinessCounts({
          warehouses: whs ? whs.length : null,
          products: prods ? prods.length : null,
          companies: comps ? comps.length : null,
        });
      } else {
        setReadinessCounts(null);
      }
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadData();
  }, [canReadStock, canCheckWarehouse, canCheckProducts, canCheckCompanies]);

  const totalStockTons = stocks.reduce((acc, s) => acc + s.total_tons, 0);

  const columns: ColumnDef<WeighTicket>[] = [
    {
      key: "ticket_no",
      header: "เลขที่",
      sortable: true,
      render: (t) => (
        <div>
          <div className="font-mono-num font-bold text-stone-900">{t.ticket_no}</div>
          <div className="text-[11px] text-stone-400">{formatThaiDateTime(t.created_at)}</div>
        </div>
      ),
    },
    {
      key: "transaction_type",
      header: "ประเภท",
      sortable: true,
      render: (t) => (
        <span
          className={`inline-flex rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            t.transaction_type === "buy"
              ? "bg-emerald-100 text-emerald-800"
              : "bg-blue-100 text-blue-800"
          }`}
        >
          {t.transaction_type === "buy" ? "รับซื้อ" : "ขายออก"}
        </span>
      ),
    },
    {
      key: "license_plate",
      header: "ทะเบียนรถ",
      sortable: true,
      render: (t) => <span className="font-semibold">{t.license_plate}</span>,
    },
    {
      key: "company_name_snapshot",
      header: "บริษัท / สินค้า",
      sortable: true,
      searchValue: (t) => `${t.company_name_snapshot} ${t.product_name_snapshot}`,
      render: (t) => (
        <div>
          <div className="font-medium text-stone-900">{t.company_name_snapshot}</div>
          <div className="text-xs text-stone-500">{t.product_name_snapshot}</div>
        </div>
      ),
    },
    {
      key: "remaining_weight",
      header: "นน.คงเหลือ (กก.)",
      align: "right",
      sortable: true,
      render: (t) => (
        <span className="font-mono-num">
          {t.status === "pending_out" ? "-" : formatWeight(t.remaining_weight)}
        </span>
      ),
    },
    {
      key: "net_amount",
      header: "คงเหลือ (บาท)",
      align: "right",
      sortable: true,
      render: (t) => (
        <span className="font-mono-num font-bold text-stone-900">
          {t.status === "pending_out" ? "-" : formatMoney(t.net_amount)}
        </span>
      ),
    },
    {
      key: "status",
      header: "สถานะ",
      sortable: true,
      render: (t) =>
        t.status === "completed" ? (
          <span className="rounded-full bg-emerald-100 px-2.5 py-0.5 text-xs font-semibold text-emerald-800">
            สำเร็จ
          </span>
        ) : t.status === "pending_out" ? (
          <span className="rounded-full bg-amber-100 px-2.5 py-0.5 text-xs font-semibold text-amber-800">
            รอชั่งออก
          </span>
        ) : (
          <span className="rounded-full bg-red-100 px-2.5 py-0.5 text-xs font-semibold text-red-700">
            ยกเลิก
          </span>
        ),
    },
    {
      key: "actions",
      header: "ใบเสร็จ",
      align: "right",
      render: (t) =>
        t.status !== "pending_out" ? (
          <button
            onClick={() => onOpenPdf(t)}
            className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-2.5 py-1 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
          >
            <FileText className="h-3.5 w-3.5 text-amber-700" />
            PDF
          </button>
        ) : null,
    },
  ];

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold text-stone-900">ภาพรวมโรงสีวันนี้</h1>
          <p className="text-sm text-stone-500">
            สรุปยอดรับซื้อ ขายออก คิวรถค้างชั่ง และสต็อกสินค้าในคลังแบบเรียลไทม์
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={() => void loadData()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-medium text-stone-700 hover:bg-stone-50 cursor-pointer"
          >
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            รีเฟรช
          </button>
          {canViewBuy && (
            <button
              onClick={() => onNavigate("buy")}
              className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-700 px-4 py-2 text-sm font-semibold text-white hover:bg-emerald-800 cursor-pointer"
            >
              <ArrowDownLeft className="h-4 w-4" />
              รับซื้อเข้า
            </button>
          )}
          {canViewSell && (
            <button
              onClick={() => onNavigate("sell")}
              className="inline-flex items-center gap-1.5 rounded-xl bg-blue-700 px-4 py-2 text-sm font-semibold text-white hover:bg-blue-800 cursor-pointer"
            >
              <ArrowUpRight className="h-4 w-4" />
              ขายออก
            </button>
          )}
        </div>
      </div>

      {!loading && shouldCheckReadiness && readinessCounts && (
        <MasterDataReadinessBanner
          counts={readinessCounts}
          canOpenWarehouse={canViewWarehouse}
          canOpenProducts={canViewProducts}
          canOpenCompanies={canViewCompanies}
          onNavigate={onNavigate}
        />
      )}

      <div className={`grid grid-cols-1 sm:grid-cols-2 ${canReadStock ? "lg:grid-cols-4" : "lg:grid-cols-3"} gap-4`}>
        <div className="rounded-2xl border border-emerald-200/80 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-emerald-800">รับซื้อวันนี้</span>
            <div className="rounded-xl bg-emerald-50 p-2 text-emerald-700">
              <ArrowDownLeft className="h-4 w-4" />
            </div>
          </div>
          <div className="mt-3 text-xl font-bold font-mono-num text-stone-900">
            {formatMoney(summary?.today_buy_amount ?? 0)} <span className="text-xs font-normal">บาท</span>
          </div>
          <div className="mt-1 text-xs text-stone-500">
            {formatWeight(summary?.today_buy_weight ?? 0)} กก. ({summary?.today_buy_count ?? 0} บิล)
          </div>
        </div>

        <div className="rounded-2xl border border-blue-200/80 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-blue-800">ขายออกวันนี้</span>
            <div className="rounded-xl bg-blue-50 p-2 text-blue-700">
              <ArrowUpRight className="h-4 w-4" />
            </div>
          </div>
          <div className="mt-3 text-xl font-bold font-mono-num text-stone-900">
            {formatMoney(summary?.today_sell_amount ?? 0)} <span className="text-xs font-normal">บาท</span>
          </div>
          <div className="mt-1 text-xs text-stone-500">
            {formatWeight(summary?.today_sell_weight ?? 0)} กก. ({summary?.today_sell_count ?? 0} บิล)
          </div>
        </div>

        <div
          onClick={canViewBuy ? () => onNavigate("buy") : canViewSell ? () => onNavigate("sell") : undefined}
          className={`rounded-2xl border border-amber-200/90 bg-amber-50/60 p-5 shadow-xs transition ${
            canViewBuy || canViewSell ? "cursor-pointer hover:border-amber-400" : ""
          }`}
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-amber-900">รถค้างชั่ง (รอชั่งออก)</span>
            <div className="rounded-xl bg-amber-100 p-2 text-amber-800">
              <Clock className="h-4 w-4" />
            </div>
          </div>
          <div className="mt-3 text-2xl font-bold font-mono-num text-amber-900">
            {summary?.pending_trucks_count ?? 0} <span className="text-xs font-normal">คัน</span>
          </div>
          <div className="mt-1 text-xs text-amber-800">
            {canViewBuy || canViewSell ? "คลิกเพื่อจัดการคิวรถค้างชั่ง" : "จำนวนรถที่กำลังรอชั่งออก"}
          </div>
        </div>

        {canReadStock && (
          <div
            onClick={canViewWarehouse ? () => onNavigate("warehouse") : undefined}
            className={`rounded-2xl border border-stone-200 bg-white p-5 shadow-xs transition ${
              canViewWarehouse ? "cursor-pointer hover:border-amber-400" : ""
            }`}
          >
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-stone-700">สต็อกคงเหลือทุกโกดัง</span>
              <div className="rounded-xl bg-stone-100 p-2 text-amber-700">
                <Warehouse className="h-4 w-4" />
              </div>
            </div>
            <div className="mt-3 text-2xl font-bold font-mono-num text-stone-900">
              {formatWeight(totalStockTons)} <span className="text-xs font-normal">ตัน</span>
            </div>
            <div className="mt-1 text-xs text-stone-500">
              {stocks.length} รายการสินค้าในคลัง{canViewWarehouse ? " (คลิกดูรายละเอียด)" : ""}
            </div>
          </div>
        )}
      </div>

      <div className="space-y-2">
        <h2 className="text-base font-bold text-stone-900">รายการชั่งน้ำหนักล่าสุด</h2>
        <DataTable
          data={recent}
          columns={columns}
          rowKey={(t) => t.id}
          loading={loading}
          defaultPageSize={10}
          searchPlaceholder="ค้นหาเลขที่, ทะเบียนรถ, บริษัท, สินค้า..."
          emptyText="ยังไม่มีรายการชั่งน้ำหนักในระบบ"
        />
      </div>
    </div>
  );
}
