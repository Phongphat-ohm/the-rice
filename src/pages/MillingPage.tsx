import { useCallback, useEffect, useMemo, useState } from "react";
import * as XLSX from "xlsx";
import {
  CheckCircle2,
  Download,
  Edit3,
  Eye,
  Factory,
  History,
  Plus,
  RefreshCw,
  Search,
  AlertCircle,
} from "lucide-react";
import { api, getCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { formatThaiDateTime, formatWeight, todayIsoDate } from "../lib/format";
import { millingStatusLabel } from "../lib/milling";
import { swal } from "../lib/swal";
import type {
  AppSettings,
  MillingBatch,
  Product,
  SessionUser,
  Warehouse,
  WarehouseStockRow,
} from "../types/models";
import { MillingStartModal } from "../components/MillingStartModal";
import { MillingCompleteModal } from "../components/MillingCompleteModal";
import { MillingDetailModal } from "../components/MillingDetailModal";
import { MillingEditModal } from "../components/MillingEditModal";
import { Spinner } from "../components/Loading";

interface Props {
  user: SessionUser;
  settings: AppSettings;
}

export function MillingPage({ user, settings }: Props) {
  const caps = getCapabilities();
  const canCreate = caps.canWriteMilling && hasPermission(user, "milling.create");
  const canEdit = caps.canWriteMilling && hasPermission(user, "milling.edit");
  const canExport = caps.canExportFiles && hasPermission(user, "reports.export");

  const [loading, setLoading] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [batches, setBatches] = useState<MillingBatch[]>([]);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [stockRows, setStockRows] = useState<WarehouseStockRow[]>([]);

  const [subTab, setSubTab] = useState<"active" | "history">("active");
  const [statusFilter, setStatusFilter] = useState<string>("");
  const [dateFrom, setDateFrom] = useState<string>("");
  const [dateTo, setDateTo] = useState<string>("");
  const [search, setSearch] = useState<string>("");

  const [showStartModal, setShowStartModal] = useState(false);
  const [completeTarget, setCompleteTarget] = useState<MillingBatch | null>(null);
  const [detailTarget, setDetailTarget] = useState<MillingBatch | null>(null);
  const [editTarget, setEditTarget] = useState<MillingBatch | null>(null);
  const [exporting, setExporting] = useState(false);

  const loadData = useCallback(async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const [batchList, whs, prods, stocks] = await Promise.all([
        api.listMillingBatches({
          status: subTab === "active" ? "in_progress" : statusFilter || null,
          date_from: subTab === "history" && dateFrom ? dateFrom : null,
          date_to: subTab === "history" && dateTo ? dateTo : null,
          search: search.trim() || null,
          limit: 300,
        }),
        api.listWarehouses(false),
        api.listProducts(false),
        api.getWarehouseStockSummary(null),
      ]);
      setBatches(batchList);
      setWarehouses(whs);
      setProducts(prods);
      setStockRows(stocks);
    } catch (err) {
      const msg = String(err);
      setErrorMsg(msg);
      void swal.toastError(msg);
    } finally {
      setLoading(false);
    }
  }, [subTab, statusFilter, dateFrom, dateTo, search]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  // Also keep full KPIs accurate across the loaded list.
  const kpis = useMemo(() => {
    const active = batches.filter((b) => b.status === "in_progress");
    const completed = batches.filter((b) => b.status === "completed");
    const activeInputKg = active.reduce((s, b) => s + b.total_input_kg, 0);
    const completedInputKg = completed.reduce((s, b) => s + b.total_input_kg, 0);
    const completedMilledKg = completed.reduce((s, b) => s + b.milled_rice_kg, 0);
    const completedLossKg = completed.reduce((s, b) => s + b.loss_kg, 0);
    const avgHeadRicePct =
      completedInputKg > 0 ? (completedMilledKg / completedInputKg) * 100 : 0;
    const avgLossPct =
      completedInputKg > 0 ? (completedLossKg / completedInputKg) * 100 : 0;

    return {
      activeCount: active.length,
      activeInputKg,
      completedCount: completed.length,
      completedInputKg,
      completedMilledKg,
      completedLossKg,
      avgHeadRicePct,
      avgLossPct,
    };
  }, [batches]);

  const handleExport = async (format: "xlsx" | "csv") => {
    if (!canExport) return;
    if (batches.length === 0) {
      void swal.toastInfo("ไม่มีรายการสีข้าวสำหรับส่งออก");
      return;
    }
    setExporting(true);
    try {
      const rows = batches.map((b) => ({
        เลขที่รอบสี: b.batch_no,
        สถานะ: millingStatusLabel(b.status),
        เวลาเริ่มสี: formatThaiDateTime(b.started_at),
        เวลาสีเสร็จ: b.completed_at ? formatThaiDateTime(b.completed_at) : "-",
        รายการข้าวเปลือกที่เบิก: b.inputs
          .map((i) => `${i.product_name_snapshot} (${i.warehouse_name_snapshot}): ${i.quantity_kg} กก.`)
          .join(" | "),
        ข้าวเปลือกรวม_กก: b.total_input_kg,
        รายการผลผลิตที่ได้: b.outputs
          .map(
            (o) =>
              `${o.product_name_snapshot} (${o.warehouse_name_snapshot}): ${o.quantity_kg} กก. (${o.yield_percent.toFixed(2)}%)`
          )
          .join(" | "),
        ผลผลิตรวม_กก: b.total_output_kg,
        ข้าวสาร_กก: b.milled_rice_kg,
        อัตราข้าวสาร_เปอร์เซ็นต์: b.milled_rice_percent,
        น้ำหนักหาย_กก: b.loss_kg,
        น้ำหนักหาย_เปอร์เซ็นต์: b.loss_percent,
        Yieldรวม_เปอร์เซ็นต์: b.yield_percent,
        หมายเหตุ: b.remarks,
        ผู้บันทึก: b.created_by,
      }));

      const wb = XLSX.utils.book_new();
      const ws = XLSX.utils.json_to_sheet(rows);
      XLSX.utils.book_append_sheet(wb, ws, "Milling");

      const stamp = todayIsoDate().replace(/-/g, "");
      const filename = `milling_report_${stamp}.${format}`;
      const bytes: Uint8Array =
        format === "xlsx"
          ? new Uint8Array(XLSX.write(wb, { type: "array", bookType: "xlsx" }))
          : new TextEncoder().encode("\uFEFF" + XLSX.utils.sheet_to_csv(ws));

      const savedPath = await api.saveExportFile(filename, Array.from(bytes));
      await api.openFileInOs(savedPath);
      void swal.toastSuccess(`ส่งออกไฟล์ ${filename} เรียบร้อย`);
    } catch (err) {
      void swal.alertError("ส่งออกรายงานไม่สำเร็จ", String(err));
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* Page Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-xl font-bold text-stone-900">
            <Factory className="h-5 w-5 text-amber-700" />
            ระบบโรงสี / บันทึกการสีข้าว
          </h1>
          <p className="text-xs text-stone-500 mt-0.5">
            เบิกข้าวเปลือกเข้าสี บันทึกผลผลิต (ข้าวสาร รำหยาบ รำละเอียด แกลบ) คำนวณน้ำหนักหาย และรับเข้าคลังอัตโนมัติ
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {canExport && (
            <>
              <button
                type="button"
                onClick={() => void handleExport("xlsx")}
                disabled={exporting || batches.length === 0}
                className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer transition"
              >
                <Download className="h-3.5 w-3.5" />
                Excel
              </button>
              <button
                type="button"
                onClick={() => void handleExport("csv")}
                disabled={exporting || batches.length === 0}
                className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer transition"
              >
                <Download className="h-3.5 w-3.5" />
                CSV
              </button>
            </>
          )}
          <button
            type="button"
            onClick={() => void loadData()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer transition"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
            รีเฟรช
          </button>
          {canCreate && (
            <button
              type="button"
              onClick={() => setShowStartModal(true)}
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-4 py-2 text-xs font-semibold text-white shadow-xs hover:bg-amber-800 cursor-pointer transition"
            >
              <Plus className="h-4 w-4" />
              เปิดรอบสีใหม่
            </button>
          )}
        </div>
      </div>

      {/* KPI Strip */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
          <div className="text-xs font-semibold text-stone-500">กำลังสีอยู่ในโรงสี</div>
          <div className="mt-1 font-mono-num text-xl font-bold text-amber-800">
            {kpis.activeCount} รอบ
          </div>
          <div className="mt-0.5 font-mono-num text-xs text-stone-500">
            ข้าวเปลือกรวม {formatWeight(kpis.activeInputKg)} กก.
          </div>
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
          <div className="text-xs font-semibold text-stone-500">สีเสร็จแล้ว (ตามตัวกรอง)</div>
          <div className="mt-1 font-mono-num text-xl font-bold text-stone-900">
            {formatWeight(kpis.completedInputKg)} กก.
          </div>
          <div className="mt-0.5 font-mono-num text-xs text-stone-500">
            {kpis.completedCount} รอบ ({(kpis.completedInputKg / 1000).toFixed(2)} ตัน)
          </div>
        </div>

        <div className="rounded-2xl border border-emerald-200 bg-emerald-50/50 p-4 shadow-2xs">
          <div className="text-xs font-semibold text-emerald-800">อัตราข้าวสารเฉลี่ย</div>
          <div className="mt-1 font-mono-num text-xl font-bold text-emerald-900">
            {kpis.avgHeadRicePct.toFixed(2)}%
          </div>
          <div className="mt-0.5 font-mono-num text-xs text-emerald-700">
            ข้าวสารรวม {formatWeight(kpis.completedMilledKg)} กก.
          </div>
        </div>

        <div className="rounded-2xl border border-rose-200 bg-rose-50/50 p-4 shadow-2xs">
          <div className="text-xs font-semibold text-rose-800">น้ำหนักหายรวม (Loss)</div>
          <div className="mt-1 font-mono-num text-xl font-bold text-rose-900">
            {formatWeight(kpis.completedLossKg)} กก.
          </div>
          <div className="mt-0.5 font-mono-num text-xs text-rose-700">
            เฉลี่ย {kpis.avgLossPct.toFixed(2)}%
          </div>
        </div>
      </div>

      {/* Tabs & Filters */}
      <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-stone-200 pb-3">
          <div className="inline-flex rounded-xl bg-stone-100 p-1">
            <button
              type="button"
              onClick={() => setSubTab("active")}
              className={`rounded-lg px-3.5 py-1.5 text-xs font-semibold transition cursor-pointer ${
                subTab === "active"
                  ? "bg-white text-amber-800 shadow-2xs"
                  : "text-stone-600 hover:text-stone-900"
              }`}
            >
              กำลังสีอยู่
            </button>
            <button
              type="button"
              onClick={() => setSubTab("history")}
              className={`rounded-lg px-3.5 py-1.5 text-xs font-semibold transition cursor-pointer ${
                subTab === "history"
                  ? "bg-white text-amber-800 shadow-2xs"
                  : "text-stone-600 hover:text-stone-900"
              }`}
            >
              ประวัติการสีทั้งหมด
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="relative">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-stone-400" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="ค้นหาเลขที่รอบสี, ชนิดข้าว, โกดัง..."
                aria-label="ค้นหารอบสี"
                className="w-56 rounded-xl border border-stone-300 bg-white pl-8 pr-3 py-1.5 text-xs text-stone-900 focus:border-amber-600 focus:outline-none"
              />
            </div>

            {subTab === "history" && (
              <>
                <select
                  aria-label="กรองตามสถานะ"
                  value={statusFilter}
                  onChange={(e) => setStatusFilter(e.target.value)}
                  className="rounded-xl border border-stone-300 bg-white px-2.5 py-1.5 text-xs text-stone-800 focus:border-amber-600 focus:outline-none"
                >
                  <option value="">ทุกสถานะ</option>
                  <option value="in_progress">กำลังสี</option>
                  <option value="completed">สีเสร็จแล้ว</option>
                  <option value="voided">ยกเลิก</option>
                </select>
                <input
                  type="date"
                  aria-label="ตั้งแต่วันที่"
                  value={dateFrom}
                  onChange={(e) => setDateFrom(e.target.value)}
                  className="rounded-xl border border-stone-300 bg-white px-2.5 py-1.5 text-xs text-stone-800 focus:border-amber-600 focus:outline-none"
                />
                <span className="text-xs text-stone-400">ถึง</span>
                <input
                  type="date"
                  aria-label="ถึงวันที่"
                  value={dateTo}
                  onChange={(e) => setDateTo(e.target.value)}
                  className="rounded-xl border border-stone-300 bg-white px-2.5 py-1.5 text-xs text-stone-800 focus:border-amber-600 focus:outline-none"
                />
              </>
            )}
          </div>
        </div>

        {/* Table Content with Loading / Error / Empty states */}
        {loading ? (
          <div className="flex items-center justify-center gap-2 py-12 text-xs text-stone-500">
            <Spinner className="h-4 w-4" />
            <span>กำลังโหลดข้อมูลรอบการสีข้าว...</span>
          </div>
        ) : errorMsg ? (
          <div className="flex flex-col items-center justify-center gap-2 rounded-xl border border-rose-200 bg-rose-50/70 py-10 text-center">
            <AlertCircle className="h-6 w-6 text-rose-600" />
            <div className="text-sm font-bold text-rose-900">โหลดข้อมูลไม่สำเร็จ</div>
            <div className="text-xs text-rose-700">{errorMsg}</div>
            <button
              type="button"
              onClick={() => void loadData()}
              className="mt-1 rounded-xl bg-rose-700 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-rose-800 cursor-pointer"
            >
              ลองใหม่อีกครั้ง
            </button>
          </div>
        ) : batches.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-12 text-center">
            <Factory className="h-8 w-8 text-stone-300" />
            <div className="text-sm font-bold text-stone-700">
              {subTab === "active"
                ? "ไม่มีรอบการสีที่กำลังดำเนินการอยู่"
                : "ไม่พบประวัติการสีข้าวตามเงื่อนไขที่เลือก"}
            </div>
            {canCreate ? (
              <>
                <p className="text-xs text-stone-500">
                  กดปุ่ม "เปิดรอบสีใหม่" เพื่อเบิกข้าวเปลือกจากคลังเข้าสู่โรงสี
                </p>
                <button
                  type="button"
                  onClick={() => setShowStartModal(true)}
                  className="mt-1 inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-4 py-2 text-xs font-semibold text-white hover:bg-amber-800 cursor-pointer"
                >
                  <Plus className="h-4 w-4" />
                  เปิดรอบสีใหม่
                </button>
              </>
            ) : (
              <p className="text-xs text-stone-500">
                ยังไม่มีข้อมูลรอบการสีข้าวในขณะนี้
              </p>
            )}
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-xs">
              <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                <tr>
                  <th className="px-3 py-2.5 font-semibold">เลขที่รอบสี / เวลา</th>
                  <th className="px-3 py-2.5 font-semibold">ข้าวเปลือกที่เบิกเข้าสี</th>
                  <th className="px-3 py-2.5 font-semibold">ผลผลิตที่ได้หลังสี (รับเข้าคลัง)</th>
                  <th className="px-3 py-2.5 font-semibold text-right">น้ำหนักหาย</th>
                  <th className="px-3 py-2.5 font-semibold text-center">สถานะ</th>
                  <th className="px-3 py-2.5 font-semibold text-right">จัดการ</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-stone-100">
                {batches.map((b) => (
                  <tr key={b.id} className="hover:bg-stone-50/80 align-top">
                    <td className="px-3 py-3 whitespace-nowrap">
                      <div className="font-mono-num font-bold text-stone-900">{b.batch_no}</div>
                      <div className="text-[11px] text-stone-500 mt-0.5">
                        เริ่ม: {formatThaiDateTime(b.started_at)}
                      </div>
                      {b.completed_at && (
                        <div className="text-[11px] text-emerald-700">
                          เสร็จ: {formatThaiDateTime(b.completed_at)}
                        </div>
                      )}
                      {(b.revisions ?? []).length > 0 && (
                        <div
                          title={b.revisions[0].summary_note}
                          className="mt-1 inline-flex items-center gap-1 rounded-md border border-amber-200 bg-amber-50 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900"
                        >
                          <History className="h-3 w-3 shrink-0 text-amber-700" />
                          <span>
                            แก้ไขแล้ว {b.revisions.length} ครั้ง: {b.revisions[0].reason}
                          </span>
                        </div>
                      )}
                    </td>

                    <td className="px-3 py-3">
                      <div className="space-y-1">
                        {b.inputs.map((inp) => (
                          <div key={inp.id} className="flex items-center justify-between gap-3">
                            <span className="text-stone-800">
                              <span className="font-semibold">{inp.product_name_snapshot}</span>
                              <span className="text-stone-500"> ({inp.warehouse_name_snapshot})</span>
                            </span>
                            <span className="font-mono-num font-semibold text-stone-900 shrink-0">
                              {formatWeight(inp.quantity_kg)} กก.
                            </span>
                          </div>
                        ))}
                        <div className="border-t border-stone-200/80 pt-1 text-right font-mono-num text-[11px] font-bold text-amber-800">
                          รวมเข้าสี {formatWeight(b.total_input_kg)} กก.
                        </div>
                      </div>
                    </td>

                    <td className="px-3 py-3">
                      {b.outputs.length === 0 ? (
                        <span className="text-stone-400">รอบันทึกผลหลังสีเสร็จ</span>
                      ) : (
                        <div className="space-y-1">
                          {b.outputs.map((out) => (
                            <div key={out.id} className="flex items-center justify-between gap-3">
                              <span className="text-stone-800">
                                <span className="font-semibold">{out.product_name_snapshot}</span>
                                <span className="text-stone-500"> ({out.warehouse_name_snapshot})</span>
                              </span>
                              <span className="font-mono-num text-emerald-800 shrink-0">
                                {formatWeight(out.quantity_kg)} กก.{" "}
                                <span className="text-stone-500">({out.yield_percent.toFixed(1)}%)</span>
                              </span>
                            </div>
                          ))}
                          <div className="border-t border-stone-200/80 pt-1 text-right font-mono-num text-[11px] font-bold text-emerald-800">
                            รวมได้ {formatWeight(b.total_output_kg)} กก. (ข้าวสาร {b.milled_rice_percent.toFixed(1)}%)
                          </div>
                        </div>
                      )}
                    </td>

                    <td className="px-3 py-3 text-right whitespace-nowrap">
                      {b.status === "completed" ? (
                        <div>
                          <div className="font-mono-num font-bold text-rose-700">
                            {formatWeight(b.loss_kg)} กก.
                          </div>
                          <div className="font-mono-num text-[11px] text-rose-600">
                            {b.loss_percent.toFixed(2)}%
                          </div>
                        </div>
                      ) : (
                        <span className="text-stone-400">-</span>
                      )}
                    </td>

                    <td className="px-3 py-3 text-center whitespace-nowrap">
                      <span
                        className={`inline-flex items-center rounded-lg px-2 py-0.5 text-[11px] font-bold ${
                          b.status === "in_progress"
                            ? "bg-amber-100 text-amber-900"
                            : b.status === "completed"
                            ? "bg-emerald-100 text-emerald-900"
                            : "bg-rose-100 text-rose-800"
                        }`}
                      >
                        {millingStatusLabel(b.status)}
                      </span>
                    </td>

                    <td className="px-3 py-3 text-right whitespace-nowrap">
                      <div className="inline-flex items-center gap-1.5">
                        {b.status === "in_progress" && canCreate && (
                          <button
                            type="button"
                            onClick={() => setCompleteTarget(b)}
                            className="inline-flex items-center gap-1 rounded-lg bg-emerald-700 px-2.5 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-800 cursor-pointer transition"
                          >
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            บันทึกผลสี
                          </button>
                        )}
                        {b.status !== "voided" && canEdit && (
                          <button
                            type="button"
                            onClick={() => setEditTarget(b)}
                            className="inline-flex items-center gap-1 rounded-lg border border-amber-300 bg-amber-50 px-2.5 py-1.5 text-[11px] font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer transition"
                          >
                            <Edit3 className="h-3.5 w-3.5" />
                            แก้ไข
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => setDetailTarget(b)}
                          className="inline-flex items-center gap-1 rounded-lg border border-stone-300 bg-white px-2.5 py-1.5 text-[11px] font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer transition"
                        >
                          <Eye className="h-3.5 w-3.5" />
                          ดู / PDF
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* Modals */}
      <MillingStartModal
        open={canCreate && showStartModal}
        onClose={() => setShowStartModal(false)}
        warehouses={warehouses}
        products={products}
        stockRows={stockRows}
        onSaved={(batch) => {
          if (batch.status === "completed") {
            setSubTab("history");
          }
          void loadData();
        }}
      />

      <MillingCompleteModal
        batch={canCreate ? completeTarget : null}
        onClose={() => setCompleteTarget(null)}
        products={products}
        warehouses={warehouses}
        onCompleted={() => {
          setSubTab("history");
          void loadData();
        }}
      />

      <MillingDetailModal
        batch={detailTarget}
        settings={settings}
        user={user}
        onClose={() => setDetailTarget(null)}
        onEdit={(b) => {
          if (canEdit) setEditTarget(b);
        }}
        onVoided={() => void loadData()}
      />

      {canEdit && editTarget && (
        <MillingEditModal
          key={editTarget.id}
          batch={editTarget}
          onClose={() => setEditTarget(null)}
          warehouses={warehouses}
          products={products}
          stockRows={stockRows}
          onSaved={() => void loadData()}
        />
      )}
    </div>
  );
}
