import { useCallback, useEffect, useMemo, useState } from "react";
import { AlertCircle, Download, FileSpreadsheet, FileText, RefreshCw } from "lucide-react";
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
import {
  firstDayOfMonthIso,
  formatMoney,
  formatThaiDateTime,
  formatWeight,
  todayIsoDate,
} from "../lib/format";
import { generateCustomMillingReportPdfBytes } from "../lib/pdfCustomMillingReport";
import { CUSTOM_MILLING_PERMISSIONS, hasAnyPermission } from "../lib/permissions";
import { swal } from "../lib/swal";
import type {
  AppSettings,
  CmByproductKind,
  CmOrder,
  CmOrderStatus,
  CmReportDailyRow,
  CmReportSummary,
  CmRun,
  SessionUser,
} from "../types/models";
import { DataTable, type ColumnDef } from "./DataTable";
import { Spinner } from "./Loading";
import { ThaiDateInput } from "./ThaiDateInput";

interface Props {
  user: SessionUser;
  settings: AppSettings;
}

const PIE_COLORS = ["#b45309", "#d97706", "#047857", "#1d4ed8", "#78716c"];

const BYPRODUCT_TH: Record<CmByproductKind, string> = {
  fine_bran: "รำละเอียด",
  coarse_bran: "รำหยาบ",
  broken_rice: "ปลายข้าว",
  husk: "แกลบ",
  other: "อื่นๆ",
};

const ORDER_STATUS_TH: Record<CmOrderStatus, { label: string; className: string }> = {
  queued: { label: "รอสีข้าว", className: "border-stone-300 bg-stone-100 text-stone-800" },
  milling: { label: "กำลังสี", className: "border-amber-300 bg-amber-50 text-amber-900" },
  ready: { label: "พร้อมรับข้าว", className: "border-emerald-300 bg-emerald-50 text-emerald-900" },
  partial_pickup: {
    label: "รับบางส่วนแล้ว",
    className: "border-sky-300 bg-sky-50 text-sky-900",
  },
  picked_up: {
    label: "รับข้าวครบแล้ว",
    className: "border-emerald-200 bg-emerald-100/70 text-emerald-900",
  },
  voided: { label: "ยกเลิกแล้ว", className: "border-red-200 bg-red-50 text-red-800" },
};

export function CustomMillingReportsSection({ user, settings }: Props) {
  const caps = useCapabilities();
  const canExport =
    caps.canExportFiles &&
    hasAnyPermission(user, ["reports.export", CUSTOM_MILLING_PERMISSIONS.REPORT]);

  const [dateFrom, setDateFrom] = useState(firstDayOfMonthIso());
  const [dateTo, setDateTo] = useState(todayIsoDate());
  const [tableTab, setTableTab] = useState<"daily" | "backlog" | "runs">("daily");

  const [summary, setSummary] = useState<CmReportSummary | null>(null);
  const [backlogOrders, setBacklogOrders] = useState<CmOrder[]>([]);
  const [runs, setRuns] = useState<CmRun[]>([]);
  const [loading, setLoading] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [exportingKind, setExportingKind] = useState<"pdf" | "xlsx" | "csv" | null>(null);

  const loadData = useCallback(async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const [rep, allOrders, allRuns] = await Promise.all([
        api.getCmReports(dateFrom || null, dateTo || null),
        api.listCmOrders({ limit: 300 }),
        api.listCmRuns(null, 200, 0),
      ]);
      setSummary(rep);
      setBacklogOrders(
        allOrders.filter(
          (o) =>
            o.status === "queued" ||
            o.status === "milling" ||
            o.status === "ready" ||
            o.status === "partial_pickup"
        )
      );
      setRuns(allRuns);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "โหลดรายงานฝากสีข้าวไม่สำเร็จ";
      setErrorMsg(msg);
      swal.toastError(msg);
    } finally {
      setLoading(false);
    }
  }, [dateFrom, dateTo]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const triggerDownloadOrSave = async (
    filename: string,
    bytes: Uint8Array,
    mimeType: string,
    openAfterSave = false
  ) => {
    if (caps.isDesktop) {
      const savedPath = await api.saveExportFile(filename, Array.from(bytes));
      if (openAfterSave) {
        await api.openFileInOs(savedPath);
        swal.toastSuccess(`บันทึกและเปิดไฟล์ ${filename} เรียบร้อยแล้ว`);
      } else {
        swal.alertSuccess("ส่งออกไฟล์สำเร็จ", `บันทึกไว้ที่: ${savedPath}`);
      }
    } else {
      const blob = new Blob([new Uint8Array(bytes)], { type: mimeType });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      swal.toastSuccess(`ดาวน์โหลดไฟล์ ${filename} เรียบร้อยแล้ว`);
    }
  };

  const handleExportPdf = async () => {
    if (!canExport || !summary || exportingKind) return;
    setExportingKind("pdf");
    try {
      const bytes = await generateCustomMillingReportPdfBytes(
        summary,
        settings,
        dateFrom,
        dateTo
      );
      const filename = `custom_milling_report_${dateFrom}_to_${dateTo}.pdf`;
      await triggerDownloadOrSave(filename, bytes, "application/pdf", true);
    } catch (err) {
      swal.alertError("ส่งออก PDF ไม่สำเร็จ", err instanceof Error ? err.message : String(err));
    } finally {
      setExportingKind(null);
    }
  };

  const handleExportExcel = async () => {
    if (!canExport || !summary || exportingKind) return;
    setExportingKind("xlsx");
    try {
      const XLSX = await import("xlsx");
      const wb = XLSX.utils.book_new();

      const wsOverview = XLSX.utils.json_to_sheet([
        {
          ช่วงวันที่: `${dateFrom} ถึง ${dateTo}`,
          ใบฝากทั้งหมด: summary.total_orders,
          เสร็จสิ้น: summary.completed_orders,
          ยกเลิก: summary.voided_orders,
          ถุงข้าวเปลือกรวม: summary.total_paddy_bags,
          "ข้าวเปลือกชั่งรวม (กก.)": summary.weighed_paddy_kg,
          "ข้าวสารรวม (กก.)": summary.total_milled_rice_kg,
          "Yield เฉลี่ย (%)": summary.avg_yield_percent ?? 0,
          "ผลพลอยได้รวม (กก.)": summary.total_byproducts_kg,
          "ผลพลอยได้เข้าโรงสี (กก.)": summary.mill_byproducts_kg,
          "ค่าบริการรวม (บาท)": summary.total_service_fee,
          "ชำระแล้ว (บาท)": summary.paid_service_fee,
          "ค้างชำระ (บาท)": summary.unpaid_service_fee,
          "ข้าวสารรอรับคืน (กก.)": summary.pending_pickup_rice_kg,
        },
      ]);
      XLSX.utils.book_append_sheet(wb, wsOverview, "สรุปภาพรวม");

      const wsDaily = XLSX.utils.json_to_sheet(
        summary.by_day.map((d) => ({
          วันที่: d.date,
          จำนวนใบฝาก: d.order_count,
          จำนวนถุง: d.total_paddy_bags,
          "ข้าวสารที่ได้ (กก.)": d.total_milled_rice_kg,
          "ค่าบริการ (บาท)": d.total_service_fee,
        }))
      );
      XLSX.utils.book_append_sheet(wb, wsDaily, "สรุปรายวัน");

      const wsBp = XLSX.utils.json_to_sheet(
        summary.by_byproduct_kind.map((b) => ({
          ประเภท: BYPRODUCT_TH[b.kind] ?? b.kind,
          "ปริมาณรวม (กก.)": b.total_kg,
          "เข้าสต๊อกโรงสี (กก.)": b.mill_kg,
        }))
      );
      XLSX.utils.book_append_sheet(wb, wsBp, "ผลพลอยได้");

      const wsBacklog = XLSX.utils.json_to_sheet(
        backlogOrders.map((o) => ({
          เลขคิว: o.queue_code,
          เลขใบฝาก: o.order_no,
          ลูกค้า: o.customer_name,
          พันธุ์ข้าว: o.rice_variety,
          สถานะ: ORDER_STATUS_TH[o.status]?.label ?? o.status,
          จำนวนถุง: o.paddy_bags,
          "ข้าวสารที่ได้ (กก.)": o.milled_rice_kg,
          "คงเหลือรอรับ (กก.)": o.remaining_pickup_kg,
          เวลารับฝาก: formatThaiDateTime(o.created_at),
        }))
      );
      XLSX.utils.book_append_sheet(wb, wsBacklog, "คิวคงค้าง");

      const wsRuns = XLSX.utils.json_to_sheet(
        runs.map((r) => ({
          เลขรอบสี: r.run_no,
          สถานะ: r.status,
          เวลาเปิดรอบ: formatThaiDateTime(r.started_at),
          เวลาปิดรอบ: r.completed_at ? formatThaiDateTime(r.completed_at) : "-",
          จำนวนใบฝาก: r.total_orders,
          จำนวนถุง: r.total_paddy_bags,
          "ข้าวสารรวม (กก.)": r.total_milled_rice_kg,
          "ผลพลอยได้รวม (กก.)": r.total_byproducts_kg,
          "Yield ข้าวสาร (%)": r.milled_rice_yield_percent ?? "-",
        }))
      );
      XLSX.utils.book_append_sheet(wb, wsRuns, "ประสิทธิภาพรอบสี");

      const buf = XLSX.write(wb, { bookType: "xlsx", type: "array" }) as ArrayBuffer;
      const filename = `custom_milling_report_${dateFrom}_to_${dateTo}.xlsx`;
      await triggerDownloadOrSave(
        filename,
        new Uint8Array(buf),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
      );
    } catch (err) {
      swal.alertError("ส่งออก Excel ไม่สำเร็จ", err instanceof Error ? err.message : String(err));
    } finally {
      setExportingKind(null);
    }
  };

  const handleExportCsv = async () => {
    if (!canExport || !summary || exportingKind) return;
    setExportingKind("csv");
    try {
      const XLSX = await import("xlsx");
      const ws = XLSX.utils.json_to_sheet(
        summary.by_day.map((d) => ({
          วันที่: d.date,
          จำนวนใบฝาก: d.order_count,
          จำนวนถุง: d.total_paddy_bags,
          "ข้าวสารที่ได้ (กก.)": d.total_milled_rice_kg,
          "ค่าบริการ (บาท)": d.total_service_fee,
        }))
      );
      const csv = "\uFEFF" + XLSX.utils.sheet_to_csv(ws);
      const bytes = new TextEncoder().encode(csv);
      const filename = `custom_milling_daily_${dateFrom}_to_${dateTo}.csv`;
      await triggerDownloadOrSave(filename, bytes, "text/csv;charset=utf-8");
    } catch (err) {
      swal.alertError("ส่งออก CSV ไม่สำเร็จ", err instanceof Error ? err.message : String(err));
    } finally {
      setExportingKind(null);
    }
  };

  const pieData = useMemo(
    () =>
      (summary?.by_byproduct_kind ?? [])
        .filter((b) => b.total_kg > 0)
        .map((b) => ({
          name: BYPRODUCT_TH[b.kind] ?? b.kind,
          value: b.total_kg,
        })),
    [summary]
  );

  const dailyColumns: ColumnDef<CmReportDailyRow>[] = useMemo(
    () => [
      {
        key: "date",
        header: "วันที่",
        sortable: true,
        sortValue: (r) => r.date,
        render: (r) => <span className="font-mono-num font-semibold text-stone-800">{r.date}</span>,
      },
      {
        key: "order_count",
        header: "จำนวนใบฝาก",
        align: "right",
        sortable: true,
        sortValue: (r) => r.order_count,
        className: "font-mono-num",
        render: (r) => `${r.order_count.toLocaleString("th-TH")} ใบ`,
      },
      {
        key: "total_paddy_bags",
        header: "จำนวนถุง",
        align: "right",
        sortable: true,
        sortValue: (r) => r.total_paddy_bags,
        className: "font-mono-num",
        render: (r) => `${r.total_paddy_bags.toLocaleString("th-TH")} ถุง`,
      },
      {
        key: "total_milled_rice_kg",
        header: "ข้าวสารที่ได้ (กก.)",
        align: "right",
        sortable: true,
        sortValue: (r) => r.total_milled_rice_kg,
        className: "font-mono-num",
        render: (r) => (
          <span className="font-semibold text-emerald-800">
            {formatWeight(r.total_milled_rice_kg)}
          </span>
        ),
      },
      {
        key: "total_service_fee",
        header: "ค่าบริการ (บาท)",
        align: "right",
        sortable: true,
        sortValue: (r) => r.total_service_fee,
        className: "font-mono-num",
        render: (r) => (
          <span className="font-semibold text-amber-800">{formatMoney(r.total_service_fee)}</span>
        ),
      },
    ],
    []
  );

  const backlogColumns: ColumnDef<CmOrder>[] = useMemo(
    () => [
      {
        key: "queue_code",
        header: "คิว / เลขใบฝาก",
        sortable: true,
        sortValue: (r) => r.created_at,
        searchValue: (r) => `${r.queue_code} ${r.order_no}`,
        render: (r) => (
          <div>
            <div className="font-mono-num font-bold text-amber-800">{r.queue_code || "-"}</div>
            <div className="font-mono-num text-[11px] text-stone-500">{r.order_no}</div>
          </div>
        ),
      },
      {
        key: "customer_name",
        header: "ลูกค้า / พันธุ์ข้าว",
        sortable: true,
        sortValue: (r) => r.customer_name,
        searchValue: (r) => `${r.customer_name} ${r.rice_variety}`,
        render: (r) => (
          <div>
            <div className="font-medium text-stone-900">{r.customer_name}</div>
            <div className="text-xs text-stone-500">{r.rice_variety}</div>
          </div>
        ),
      },
      {
        key: "paddy_bags",
        header: "ถุงรับฝาก",
        align: "right",
        sortable: true,
        sortValue: (r) => r.paddy_bags,
        className: "font-mono-num",
        render: (r) => `${r.paddy_bags} ถุง`,
      },
      {
        key: "remaining_pickup_kg",
        header: "ข้าวสารรอรับคืน (กก.)",
        align: "right",
        sortable: true,
        sortValue: (r) => r.remaining_pickup_kg,
        className: "font-mono-num",
        render: (r) =>
          r.remaining_pickup_kg > 0 ? (
            <span className="font-semibold text-amber-800">
              {formatWeight(r.remaining_pickup_kg)}
            </span>
          ) : (
            <span className="text-stone-400">-</span>
          ),
      },
      {
        key: "status",
        header: "สถานะ",
        sortable: true,
        sortValue: (r) => r.status,
        render: (r) => {
          const m = ORDER_STATUS_TH[r.status] ?? ORDER_STATUS_TH.queued;
          return (
            <span
              className={`inline-flex items-center rounded-md border px-2 py-0.5 text-xs font-semibold ${m.className}`}
            >
              {m.label}
            </span>
          );
        },
      },
      {
        key: "created_at",
        header: "เวลารับฝาก",
        sortable: true,
        sortValue: (r) => r.created_at,
        render: (r) => <span className="text-xs text-stone-600">{formatThaiDateTime(r.created_at)}</span>,
      },
    ],
    []
  );

  const runColumns: ColumnDef<CmRun>[] = useMemo(
    () => [
      {
        key: "run_no",
        header: "เลขรอบสี",
        sortable: true,
        sortValue: (r) => r.started_at,
        render: (r) => <span className="font-mono-num font-bold text-amber-800">{r.run_no}</span>,
      },
      {
        key: "started_at",
        header: "เวลาเปิดรอบ",
        sortable: true,
        sortValue: (r) => r.started_at,
        render: (r) => <span className="text-xs text-stone-600">{formatThaiDateTime(r.started_at)}</span>,
      },
      {
        key: "total_orders",
        header: "ใบฝาก / ถุง",
        align: "right",
        sortable: true,
        sortValue: (r) => r.total_orders,
        className: "font-mono-num",
        render: (r) => `${r.total_orders} ใบ / ${r.total_paddy_bags} ถุง`,
      },
      {
        key: "total_milled_rice_kg",
        header: "ข้าวสารรวม (กก.)",
        align: "right",
        sortable: true,
        sortValue: (r) => r.total_milled_rice_kg,
        className: "font-mono-num",
        render: (r) => (
          <span className="font-semibold text-emerald-800">
            {formatWeight(r.total_milled_rice_kg)}
          </span>
        ),
      },
      {
        key: "total_byproducts_kg",
        header: "ผลพลอยได้ (กก.)",
        align: "right",
        sortable: true,
        sortValue: (r) => r.total_byproducts_kg,
        className: "font-mono-num",
        render: (r) => formatWeight(r.total_byproducts_kg),
      },
      {
        key: "milled_rice_yield_percent",
        header: "% Yield",
        align: "right",
        sortable: true,
        sortValue: (r) => r.milled_rice_yield_percent ?? -1,
        className: "font-mono-num",
        render: (r) =>
          r.milled_rice_yield_percent != null
            ? `${r.milled_rice_yield_percent.toFixed(2)}%`
            : "-",
      },
    ],
    []
  );

  const showKpiSkeleton = loading && !summary;

  return (
    <div className="space-y-5">
      {/* Filter & Export Bar */}
      <div className="flex flex-wrap items-end justify-between gap-3 rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
        <div className="flex flex-wrap items-end gap-3">
          <div className="w-48">
            <label className="mb-1 block text-xs font-semibold text-stone-600">ตั้งแต่วันที่</label>
            <ThaiDateInput mode="date" value={dateFrom} onChange={setDateFrom} />
          </div>
          <div className="w-48">
            <label className="mb-1 block text-xs font-semibold text-stone-600">ถึงวันที่</label>
            <ThaiDateInput mode="date" value={dateTo} onChange={setDateTo} />
          </div>
          <button
            type="button"
            onClick={() => void loadData()}
            disabled={loading}
            className="inline-flex h-10 items-center gap-1.5 rounded-xl bg-stone-900 px-4 text-xs font-semibold text-white hover:bg-stone-800 disabled:opacity-50 cursor-pointer"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
            ดูรายงาน
          </button>
        </div>

        {canExport && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => void handleExportPdf()}
              disabled={loading || !summary || exportingKind !== null}
              className="inline-flex h-10 items-center gap-1.5 rounded-xl bg-amber-700 px-3.5 text-xs font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
            >
              {exportingKind === "pdf" ? (
                <Spinner className="h-3.5 w-3.5" />
              ) : (
                <FileText className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              ส่งออก PDF
            </button>
            <button
              type="button"
              onClick={() => void handleExportExcel()}
              disabled={loading || !summary || exportingKind !== null}
              className="inline-flex h-10 items-center gap-1.5 rounded-xl border border-emerald-300 bg-emerald-50 px-3.5 text-xs font-semibold text-emerald-900 hover:bg-emerald-100 disabled:opacity-50 cursor-pointer"
            >
              {exportingKind === "xlsx" ? (
                <Spinner className="h-3.5 w-3.5" />
              ) : (
                <FileSpreadsheet className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              Excel
            </button>
            <button
              type="button"
              onClick={() => void handleExportCsv()}
              disabled={loading || !summary || exportingKind !== null}
              className="inline-flex h-10 items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 text-xs font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-50 cursor-pointer"
            >
              {exportingKind === "csv" ? (
                <Spinner className="h-3.5 w-3.5" />
              ) : (
                <Download className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              CSV
            </button>
          </div>
        )}
      </div>

      {errorMsg && (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-800"
        >
          <span className="inline-flex items-center gap-2">
            <AlertCircle className="h-4 w-4 shrink-0" aria-hidden="true" />
            {errorMsg}
          </span>
          <button
            type="button"
            onClick={() => void loadData()}
            className="rounded-lg border border-red-300 bg-white px-3 py-1 text-xs font-semibold text-red-800 hover:bg-red-100 cursor-pointer"
          >
            ลองใหม่
          </button>
        </div>
      )}

      {/* KPI Strip */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-5">
        {showKpiSkeleton ? (
          Array.from({ length: 5 }).map((_, i) => (
            <div key={i} className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
              <div className="h-3 w-24 animate-pulse rounded bg-stone-200" />
              <div className="mt-3 h-7 w-20 animate-pulse rounded bg-stone-200" />
            </div>
          ))
        ) : (
          <>
            <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
              <div className="text-xs font-semibold text-stone-500">ใบรับฝากทั้งหมด</div>
              <div className="mt-1 font-mono-num text-xl font-bold text-stone-900">
                {(summary?.total_orders ?? 0).toLocaleString("th-TH")} ใบ
              </div>
              <div className="mt-0.5 text-xs text-stone-500">
                {(summary?.total_paddy_bags ?? 0).toLocaleString("th-TH")} ถุง (เสร็จ{" "}
                {summary?.completed_orders ?? 0})
              </div>
            </div>

            <div className="rounded-2xl border border-emerald-200 bg-emerald-50/70 p-4 shadow-2xs">
              <div className="text-xs font-semibold text-emerald-800">ข้าวสารที่ได้รวม</div>
              <div className="mt-1 font-mono-num text-xl font-bold text-emerald-900">
                {formatWeight(summary?.total_milled_rice_kg ?? 0)} กก.
              </div>
              <div className="mt-0.5 font-mono-num text-xs text-emerald-800">
                Yield เฉลี่ย:{" "}
                {summary?.avg_yield_percent != null
                  ? `${summary.avg_yield_percent.toFixed(2)}%`
                  : "-"}
              </div>
            </div>

            <div className="rounded-2xl border border-amber-200 bg-amber-50/70 p-4 shadow-2xs">
              <div className="text-xs font-semibold text-amber-800">ผลพลอยได้เข้าโรงสี</div>
              <div className="mt-1 font-mono-num text-xl font-bold text-amber-900">
                {formatWeight(summary?.mill_byproducts_kg ?? 0)} กก.
              </div>
              <div className="mt-0.5 font-mono-num text-xs text-amber-800">
                รวมทั้งหมด {formatWeight(summary?.total_byproducts_kg ?? 0)} กก.
              </div>
            </div>

            <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
              <div className="text-xs font-semibold text-stone-500">รายได้ค่าบริการสี</div>
              <div className="mt-1 font-mono-num text-xl font-bold text-stone-900">
                {formatMoney(summary?.total_service_fee ?? 0)} ฿
              </div>
              <div className="mt-0.5 font-mono-num text-xs text-stone-500">
                รับแล้ว {formatMoney(summary?.paid_service_fee ?? 0)} | ค้าง{" "}
                {formatMoney(summary?.unpaid_service_fee ?? 0)}
              </div>
            </div>

            <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
              <div className="text-xs font-semibold text-stone-500">คิวคงค้าง / รอรับข้าว</div>
              <div className="mt-1 font-mono-num text-xl font-bold text-amber-800">
                {formatWeight(summary?.pending_pickup_rice_kg ?? 0)} กก.
              </div>
              <div className="mt-0.5 text-xs text-stone-500">
                รอสี {summary?.queued_count ?? 0} | กำลังสี {summary?.milling_count ?? 0} | พร้อมรับ{" "}
                {(summary?.ready_for_pickup_count ?? 0) + (summary?.partial_pickup_count ?? 0)}
              </div>
            </div>
          </>
        )}
      </div>

      {/* Recharts Grid */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs lg:col-span-2">
          <h3 className="mb-3 text-sm font-bold text-stone-900">ปริมาณข้าวสารที่ได้รายวัน (กก.)</h3>
          {(summary?.by_day.length ?? 0) === 0 ? (
            <div className="flex h-64 items-center justify-center text-xs text-stone-400">
              ไม่มีข้อมูลรายวันในช่วงวันที่ที่เลือก
            </div>
          ) : (
            <div className="h-64 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={summary?.by_day ?? []}>
                  <CartesianGrid strokeDasharray="3 3" stroke="#e7e5e4" />
                  <XAxis dataKey="date" tick={{ fontSize: 11 }} />
                  <YAxis tick={{ fontSize: 11 }} />
                  <Tooltip />
                  <Legend />
                  <Bar
                    dataKey="total_milled_rice_kg"
                    name="ข้าวสาร (กก.)"
                    fill="#b45309"
                    radius={[4, 4, 0, 0]}
                  />
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
          <h3 className="mb-3 text-sm font-bold text-stone-900">สัดส่วนผลพลอยได้ (กก.)</h3>
          {pieData.length === 0 ? (
            <div className="flex h-64 items-center justify-center text-xs text-stone-400">
              ยังไม่มีข้อมูลผลพลอยได้ในช่วงวันที่นี้
            </div>
          ) : (
            <div className="h-64 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <PieChart>
                  <Pie
                    data={pieData}
                    dataKey="value"
                    nameKey="name"
                    cx="50%"
                    cy="50%"
                    outerRadius={80}
                    label
                  >
                    {pieData.map((_, idx) => (
                      <Cell key={idx} fill={PIE_COLORS[idx % PIE_COLORS.length]} />
                    ))}
                  </Pie>
                  <Tooltip />
                  <Legend />
                </PieChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>
      </div>

      {/* Detail Tables */}
      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-2xs space-y-4">
        <div className="inline-flex flex-wrap rounded-xl border border-stone-200 bg-stone-100 p-1">
          <button
            type="button"
            onClick={() => setTableTab("daily")}
            className={`rounded-lg px-3.5 py-1.5 text-xs font-bold cursor-pointer transition ${
              tableTab === "daily"
                ? "bg-white text-amber-800 shadow-2xs"
                : "text-stone-600 hover:text-stone-900"
            }`}
          >
            สรุปรายวัน ({summary?.by_day.length ?? 0})
          </button>
          <button
            type="button"
            onClick={() => setTableTab("backlog")}
            className={`rounded-lg px-3.5 py-1.5 text-xs font-bold cursor-pointer transition ${
              tableTab === "backlog"
                ? "bg-white text-amber-800 shadow-2xs"
                : "text-stone-600 hover:text-stone-900"
            }`}
          >
            คิวคงค้าง / รอรับข้าว ({backlogOrders.length})
          </button>
          <button
            type="button"
            onClick={() => setTableTab("runs")}
            className={`rounded-lg px-3.5 py-1.5 text-xs font-bold cursor-pointer transition ${
              tableTab === "runs"
                ? "bg-white text-amber-800 shadow-2xs"
                : "text-stone-600 hover:text-stone-900"
            }`}
          >
            ประสิทธิภาพรอบสี ({runs.length})
          </button>
        </div>

        {tableTab === "daily" && (
          <DataTable
            data={summary?.by_day ?? []}
            columns={dailyColumns}
            rowKey={(r) => r.date}
            loading={loading}
            searchable
            searchPlaceholder="ค้นหาวันที่..."
            emptyText="ไม่มีข้อมูลฝากสีในช่วงวันที่ที่เลือก"
          />
        )}

        {tableTab === "backlog" && (
          <DataTable
            data={backlogOrders}
            columns={backlogColumns}
            rowKey={(r) => r.id}
            loading={loading}
            searchable
            searchPlaceholder="ค้นหาเลขคิว, เลขใบฝาก, ชื่อลูกค้า..."
            emptyText="ไม่มีรายการคิวคงค้าง"
          />
        )}

        {tableTab === "runs" && (
          <DataTable
            data={runs}
            columns={runColumns}
            rowKey={(r) => r.id}
            loading={loading}
            searchable
            searchPlaceholder="ค้นหาเลขรอบสี..."
            emptyText="ยังไม่มีประวัติรอบสีข้าว"
          />
        )}
      </section>
    </div>
  );
}
