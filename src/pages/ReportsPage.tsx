import { useEffect, useMemo, useState } from "react";
import { Download, FileSpreadsheet, RefreshCw } from "lucide-react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Legend,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { api, useCapabilities } from "../lib/api";
import { CUSTOM_MILLING_PERMISSIONS, hasPermission } from "../lib/permissions";
import {
  firstDayOfMonthIso,
  formatMoney,
  formatThaiDateTime,
  formatWeight,
  todayIsoDate,
} from "../lib/format";
import { swal } from "../lib/swal";
import type {
  AppSettings,
  GroupSummaryRow,
  ReportSummary,
  SessionUser,
} from "../types/models";
import { CustomMillingReportsSection } from "../components/CustomMillingReportsSection";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Spinner } from "../components/Loading";
import { ThaiDateInput } from "../components/ThaiDateInput";

const PIE_COLORS = ["#b45309", "#047857", "#1d4ed8", "#d97706", "#7c3aed", "#be123c"];

export function ReportsPage({
  user,
  settings,
}: {
  user: SessionUser;
  settings: AppSettings;
}) {
  const caps = useCapabilities();
  const canViewTrade = hasPermission(user, "reports.view");
  const canViewCustom = hasPermission(user, CUSTOM_MILLING_PERMISSIONS.REPORT);
  const [reportMode, setReportMode] = useState<"trade" | "custom_milling">(
    canViewTrade ? "trade" : "custom_milling"
  );
  const canExport = caps.canExportFiles && hasPermission(user, "reports.export");

  useEffect(() => {
    if (reportMode === "trade" && !canViewTrade && canViewCustom) {
      setReportMode("custom_milling");
    } else if (reportMode === "custom_milling" && !canViewCustom && canViewTrade) {
      setReportMode("trade");
    }
  }, [reportMode, canViewTrade, canViewCustom]);
  const [dateFrom, setDateFrom] = useState(firstDayOfMonthIso());
  const [dateTo, setDateTo] = useState(todayIsoDate());
  const [txType, setTxType] = useState("");
  const [groupTab, setGroupTab] = useState<"product" | "company" | "day">("product");
  const [summary, setSummary] = useState<ReportSummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [exporting, setExporting] = useState(false);

  const loadReport = async () => {
    setLoading(true);
    try {
      const res = await api.getReportSummary({
        date_from: dateFrom,
        date_to: dateTo,
        transaction_type: txType || null,
      });
      setSummary(res);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (reportMode !== "trade" || !canViewTrade) return;
    void loadReport();
  }, [reportMode, canViewTrade]);

  const buildRowsForExport = async () => {
    const pageSize = 2000;
    const maxRows = 100_000;
    const allTickets: Awaited<ReturnType<typeof api.listTickets>> = [];
    let offset = 0;
    let truncated = false;

    while (allTickets.length < maxRows) {
      const batch = await api.listTickets({
        date_from: dateFrom,
        date_to: dateTo,
        transaction_type: txType || null,
        status: "completed",
        limit: pageSize,
        offset,
      });
      allTickets.push(...batch);
      if (batch.length < pageSize) {
        break;
      }
      offset += batch.length;
      if (allTickets.length >= maxRows) {
        truncated = true;
      }
    }

    if (truncated) {
      void swal.toastError(
        `ข้อมูลในช่วงวันที่นี้มีมากกว่า ${maxRows.toLocaleString("th-TH")} รายการ ระบบส่งออกสูงสุด ${maxRows.toLocaleString("th-TH")} รายการแรก`
      );
    }

    return allTickets.map((t) => ({
      "1. เลขที่": t.ticket_no,
      "ประเภท": t.transaction_type === "buy" ? "รับซื้อ" : "ขายออก",
      "2. ทะเบียนรถ": t.license_plate,
      "3. บริษัท": t.company_name_snapshot,
      "4. สินค้า": t.product_name_snapshot,
      "โกดัง": t.warehouse_name_snapshot,
      "5. เวลารถเข้า": formatThaiDateTime(t.time_in),
      "6. เวลารถออก": formatThaiDateTime(t.time_out),
      "7. หักน้ำหนัก": `${t.weight_deduct_value} ${t.weight_deduct_mode === "percent" ? "%" : "กก."}`,
      "8. ราคา": `${t.unit_price} บ./${t.price_unit === "ton" ? "ตัน" : "กก."}`,
      "9. หักเงิน": `${t.money_deduct_value} ${t.money_deduct_mode === "per_ton" ? "บ./ตัน" : "บาท"}`,
      "10. น้ำหนักเข้า (กก.)": t.weight_in,
      "11. น้ำหนักออก (กก.)": t.weight_out,
      "12. น้ำหนักสุทธิ (กก.)": t.net_weight,
      "13. ยอดหักน้ำหนัก (กก.)": t.weight_deduct_amount,
      "14. น้ำหนักคงเหลือ (กก.)": t.remaining_weight,
      "15. เป็นเงิน (บาท)": t.gross_amount,
      "16. ยอดหักเงิน (บาท)": t.money_deduct_amount,
      "17. คงเหลือ (บาท)": t.net_amount,
      "ผู้บันทึก": t.created_by,
      "หมายเหตุ": t.remarks,
    }));
  };

  const handleExportExcel = async () => {
    if (!canExport) return;
    setExporting(true);
    try {
      const XLSX = await import("xlsx");
      const rows = await buildRowsForExport();
      const ws = XLSX.utils.json_to_sheet(rows);
      const wb = XLSX.utils.book_new();
      XLSX.utils.book_append_sheet(wb, ws, "รายงานโรงสีข้าว");

      if (summary) {
        const wsProd = XLSX.utils.json_to_sheet(
          summary.by_product.map((r) => ({
            สินค้า: r.label,
            ประเภท: r.transaction_type === "buy" ? "รับซื้อ" : "ขายออก",
            จำนวนบิล: r.ticket_count,
            "น้ำหนักสุทธิ (กก.)": r.total_net_weight,
            "น้ำหนักคงเหลือ (กก.)": r.total_remaining_weight,
            "เป็นเงิน (บาท)": r.total_gross_amount,
            "ยอดหักเงิน (บาท)": r.total_money_deduct,
            "คงเหลือสุทธิ (บาท)": r.total_net_amount,
          }))
        );
        XLSX.utils.book_append_sheet(wb, wsProd, "สรุปตามสินค้า");
      }

      const buf = XLSX.write(wb, { bookType: "xlsx", type: "array" }) as ArrayBuffer;
      const bytes = Array.from(new Uint8Array(buf));
      const filename = `therice_report_${dateFrom}_to_${dateTo}.xlsx`;
      const savedPath = await api.saveExportFile(filename, bytes);
      if (caps.isDesktop) {
        void swal.alertSuccess("ส่งออกไฟล์ Excel สำเร็จ", `บันทึกไว้ที่: ${savedPath}`);
      } else {
        void swal.toastSuccess(`ดาวน์โหลดไฟล์ ${filename} เรียบร้อยแล้ว`);
      }
    } catch (err) {
      void swal.alertError("ไม่สามารถส่งออก Excel ได้", String(err));
    } finally {
      setExporting(false);
    }
  };

  const handleExportCsv = async () => {
    if (!canExport) return;
    setExporting(true);
    try {
      const XLSX = await import("xlsx");
      const rows = await buildRowsForExport();
      const ws = XLSX.utils.json_to_sheet(rows);
      const csv = "\uFEFF" + XLSX.utils.sheet_to_csv(ws);
      const bytes = Array.from(new TextEncoder().encode(csv));
      const filename = `therice_report_${dateFrom}_to_${dateTo}.csv`;
      const savedPath = await api.saveExportFile(filename, bytes);
      if (caps.isDesktop) {
        void swal.alertSuccess("ส่งออกไฟล์ CSV สำเร็จ", `บันทึกไว้ที่: ${savedPath}`);
      } else {
        void swal.toastSuccess(`ดาวน์โหลดไฟล์ ${filename} เรียบร้อยแล้ว`);
      }
    } catch (err) {
      void swal.alertError("ไม่สามารถส่งออก CSV ได้", String(err));
    } finally {
      setExporting(false);
    }
  };

  const dailyChartData = useMemo(() => {
    const map = new Map<string, { date: string; buy: number; sell: number }>();
    for (const r of summary?.by_day ?? []) {
      const existing = map.get(r.label) ?? { date: r.label, buy: 0, sell: 0 };
      if (r.transaction_type === "buy") existing.buy += r.total_net_amount;
      else existing.sell += r.total_net_amount;
      map.set(r.label, existing);
    }
    return Array.from(map.values()).sort((a, b) => a.date.localeCompare(b.date));
  }, [summary]);

  const productPieData = useMemo(() => {
    const map = new Map<string, number>();
    for (const r of summary?.by_product ?? []) {
      map.set(r.label, (map.get(r.label) ?? 0) + r.total_remaining_weight / 1000);
    }
    return Array.from(map.entries()).map(([name, tons]) => ({
      name,
      tons: Math.round(tons * 100) / 100,
    }));
  }, [summary]);

  const activeRows: GroupSummaryRow[] =
    groupTab === "product"
      ? summary?.by_product ?? []
      : groupTab === "company"
      ? summary?.by_company ?? []
      : summary?.by_day ?? [];

  const columns: ColumnDef<GroupSummaryRow>[] = [
    {
      key: "label",
      header: "รายการ",
      sortable: true,
      render: (r) => <span className="font-semibold text-stone-900">{r.label}</span>,
    },
    {
      key: "transaction_type",
      header: "ประเภท",
      sortable: true,
      render: (r) => (
        <span
          className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            r.transaction_type === "buy"
              ? "bg-emerald-100 text-emerald-800"
              : "bg-blue-100 text-blue-800"
          }`}
        >
          {r.transaction_type === "buy" ? "รับซื้อ" : "ขายออก"}
        </span>
      ),
    },
    {
      key: "ticket_count",
      header: "จำนวนบิล",
      align: "right",
      sortable: true,
      render: (r) => <span className="font-mono-num">{r.ticket_count}</span>,
    },
    {
      key: "total_remaining_weight",
      header: "นน.คงเหลือ (ตัน)",
      align: "right",
      sortable: true,
      render: (r) => (
        <span className="font-mono-num font-semibold text-amber-800">
          {formatWeight(r.total_remaining_weight / 1000)} ตัน
        </span>
      ),
    },
    {
      key: "total_gross_amount",
      header: "เป็นเงิน (บาท)",
      align: "right",
      sortable: true,
      render: (r) => <span className="font-mono-num">{formatMoney(r.total_gross_amount)}</span>,
    },
    {
      key: "total_money_deduct",
      header: "หักเงิน (บาท)",
      align: "right",
      sortable: true,
      render: (r) => (
        <span className="font-mono-num text-rose-600">-{formatMoney(r.total_money_deduct)}</span>
      ),
    },
    {
      key: "total_net_amount",
      header: "คงเหลือสุทธิ (บาท)",
      align: "right",
      sortable: true,
      render: (r) => (
        <span className="font-mono-num font-bold text-stone-900">
          {formatMoney(r.total_net_amount)}
        </span>
      ),
    },
  ];

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold text-stone-900">รายงานกราฟสรุปและการส่งออก</h1>
          <p className="text-sm text-stone-500">
            {reportMode === "custom_milling"
              ? "วิเคราะห์คิวฝากสี ผลผลิตข้าวสาร % Yield ผลพลอยได้ และรายได้ค่าสี พร้อมส่งออก PDF / Excel / CSV"
              : "วิเคราะห์ยอดรับซื้อ-ขายออก สัดส่วนสินค้า พร้อมส่งออก Excel (.xlsx) และ CSV"}
          </p>
        </div>

        {reportMode === "trade" && canExport && (
          <div className="flex items-center gap-2">
            <button
              disabled={exporting}
              onClick={() => void handleExportExcel()}
              className="inline-flex items-center gap-2 rounded-xl bg-emerald-700 px-4 py-2 text-sm font-semibold text-white hover:bg-emerald-800 disabled:opacity-50 cursor-pointer"
            >
              {exporting ? <Spinner /> : <FileSpreadsheet className="h-4 w-4" />}
              Export Excel (.xlsx)
            </button>
            <button
              disabled={exporting}
              onClick={() => void handleExportCsv()}
              className="inline-flex items-center gap-2 rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-50 cursor-pointer"
            >
              <Download className="h-4 w-4" />
              Export CSV
            </button>
          </div>
        )}
      </div>

      {/* Top-Level Report Mode Switcher */}
      {canViewTrade && canViewCustom && (
        <div
          role="tablist"
          aria-label="เลือกประเภทรายงาน"
          className="inline-flex flex-wrap rounded-2xl border border-stone-200 bg-stone-100 p-1 gap-1"
        >
          <button
            type="button"
            role="tab"
            aria-selected={reportMode === "trade"}
            onClick={() => setReportMode("trade")}
            className={`min-h-[40px] rounded-xl px-4 py-1.5 text-sm font-bold transition cursor-pointer ${
              reportMode === "trade"
                ? "bg-white text-amber-800 shadow-xs"
                : "text-stone-600 hover:text-stone-900"
            }`}
          >
            รายงานซื้อ-ขาย (ชั่งน้ำหนัก)
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={reportMode === "custom_milling"}
            onClick={() => setReportMode("custom_milling")}
            className={`min-h-[40px] rounded-xl px-4 py-1.5 text-sm font-bold transition cursor-pointer ${
              reportMode === "custom_milling"
                ? "bg-white text-amber-800 shadow-xs"
                : "text-stone-600 hover:text-stone-900"
            }`}
          >
            รายงานระบบฝากสีข้าว
          </button>
        </div>
      )}

      {reportMode === "custom_milling" && canViewCustom ? (
        <CustomMillingReportsSection user={user} settings={settings} />
      ) : (
        <>
      <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs flex flex-wrap gap-3 items-end">
        <div className="w-48">
          <label className="block text-xs font-semibold text-stone-600 mb-1">ตั้งแต่วันที่</label>
          <ThaiDateInput mode="date" value={dateFrom} onChange={setDateFrom} />
        </div>
        <div className="w-48">
          <label className="block text-xs font-semibold text-stone-600 mb-1">ถึงวันที่</label>
          <ThaiDateInput mode="date" value={dateTo} onChange={setDateTo} />
        </div>
        <div>
          <label className="block text-xs font-semibold text-stone-600 mb-1">ประเภท</label>
          <select
            value={txType}
            onChange={(e) => setTxType(e.target.value)}
            className="rounded-xl border border-stone-300 px-3 py-1.5 text-sm"
          >
            <option value="">ทั้งหมด (รับซื้อ + ขายออก)</option>
            <option value="buy">เฉพาะรับซื้อ</option>
            <option value="sell">เฉพาะขายออก</option>
          </select>
        </div>
        <button
          onClick={() => void loadReport()}
          className="inline-flex items-center gap-2 rounded-xl bg-stone-900 px-4 py-2 text-sm font-semibold text-white hover:bg-stone-800 cursor-pointer"
        >
          <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          แสดงรายงาน
        </button>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <div className="rounded-2xl border border-emerald-200 bg-white p-5 shadow-xs">
          <div className="text-xs font-semibold text-emerald-700">ยอดรับซื้อรวมในช่วงวันที่</div>
          <div className="mt-1 text-2xl font-bold font-mono-num text-stone-900">
            {formatMoney(summary?.buy_net_amount ?? 0)} บาท
          </div>
          <div className="text-xs text-stone-500 mt-1">
            {formatWeight((summary?.buy_remaining_weight ?? 0) / 1000)} ตัน (
            {formatWeight(summary?.buy_remaining_weight ?? 0)} กก. • {summary?.buy_count ?? 0} บิล)
          </div>
        </div>
        <div className="rounded-2xl border border-blue-200 bg-white p-5 shadow-xs">
          <div className="text-xs font-semibold text-blue-700">ยอดขายออกรวมในช่วงวันที่</div>
          <div className="mt-1 text-2xl font-bold font-mono-num text-stone-900">
            {formatMoney(summary?.sell_net_amount ?? 0)} บาท
          </div>
          <div className="text-xs text-stone-500 mt-1">
            {formatWeight((summary?.sell_remaining_weight ?? 0) / 1000)} ตัน (
            {formatWeight(summary?.sell_remaining_weight ?? 0)} กก. • {summary?.sell_count ?? 0} บิล)
          </div>
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
        <div className="lg:col-span-7 rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
          <h3 className="text-sm font-bold text-stone-900 mb-3">
            กราฟเปรียบเทียบยอดรับซื้อ vs ขายออกรายวัน (บาท)
          </h3>
          {dailyChartData.length === 0 ? (
            <div className="flex h-56 items-center justify-center text-sm text-stone-400">
              ไม่มีข้อมูลสำหรับสร้างกราฟในช่วงวันที่นี้
            </div>
          ) : (
            <div className="h-60 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={dailyChartData}>
                  <CartesianGrid strokeDasharray="3 3" stroke="#e7e5e4" />
                  <XAxis dataKey="date" tick={{ fontSize: 11, fill: "#57534e" }} />
                  <YAxis tick={{ fontSize: 11, fill: "#57534e" }} />
                  <Tooltip
                    formatter={(val) => `${formatMoney(Number(val))} บาท`}
                    contentStyle={{ borderRadius: 12, borderColor: "#e7e5e4", fontSize: 12 }}
                  />
                  <Legend wrapperStyle={{ fontSize: 12 }} />
                  <Bar dataKey="buy" name="รับซื้อ" fill="#047857" radius={[6, 6, 0, 0]} />
                  <Bar dataKey="sell" name="ขายออก" fill="#1d4ed8" radius={[6, 6, 0, 0]} />
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>

        <div className="lg:col-span-5 rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
          <h3 className="text-sm font-bold text-stone-900 mb-3">
            สัดส่วนปริมาณสินค้า (ตัน)
          </h3>
          {productPieData.length === 0 ? (
            <div className="flex h-56 items-center justify-center text-sm text-stone-400">
              ไม่มีข้อมูลสัดส่วนสินค้า
            </div>
          ) : (
            <div className="h-60 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <PieChart>
                  <Pie
                    data={productPieData}
                    dataKey="tons"
                    nameKey="name"
                    cx="50%"
                    cy="50%"
                    innerRadius={48}
                    outerRadius={82}
                    paddingAngle={3}
                  >
                    {productPieData.map((_, i) => (
                      <Cell key={i} fill={PIE_COLORS[i % PIE_COLORS.length]} />
                    ))}
                  </Pie>
                  <Tooltip
                    formatter={(val) => `${formatWeight(Number(val))} ตัน`}
                    contentStyle={{ borderRadius: 12, borderColor: "#e7e5e4", fontSize: 12 }}
                  />
                  <Legend wrapperStyle={{ fontSize: 11 }} />
                </PieChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>
      </div>

      <div className="space-y-3">
        <div className="inline-flex rounded-xl bg-stone-200/80 p-1">
          {[
            { id: "product", label: "สรุปแยกตามสินค้า" },
            { id: "company", label: "สรุปแยกตามบริษัท / ลูกค้า" },
            { id: "day", label: "สรุปรายวัน" },
          ].map((tab) => (
            <button
              key={tab.id}
              onClick={() => setGroupTab(tab.id as "product" | "company" | "day")}
              className={`rounded-lg px-4 py-1.5 text-xs font-semibold cursor-pointer ${
                groupTab === tab.id ? "bg-white text-stone-900 shadow-2xs" : "text-stone-600"
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>

        <DataTable
          data={activeRows}
          columns={columns}
          rowKey={(r, i) => `${r.label}-${r.transaction_type}-${i}`}
          loading={loading}
          searchPlaceholder="ค้นหาในตารางสรุป..."
          emptyText="ไม่มีข้อมูลที่สำเร็จในช่วงวันที่ที่เลือก"
        />
      </div>
        </>
      )}
    </div>
  );
}
