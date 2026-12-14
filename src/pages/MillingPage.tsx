import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  Ban,
  CheckCircle2,
  Download,
  Edit3,
  Eye,
  Factory,
  History,
  PackageCheck,
  Plus,
  RefreshCw,
  ScanLine,
  XCircle,
} from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { formatThaiDateTime, formatWeight, todayIsoDate } from "../lib/format";
import { CUSTOM_MILLING_PERMISSIONS, hasAnyPermission, hasPermission } from "../lib/permissions";
import { swal } from "../lib/swal";
import {
  playScanFeedbackSound,
  useBarcodeScanner,
  type ScanFeedbackKind,
} from "../hooks/useBarcodeScanner";
import type {
  AppSettings,
  CmOrderStatus,
  CmRun,
  CmRunOrder,
  MillingBatch,
  Product,
  SessionUser,
  Warehouse,
  WarehouseStockRow,
} from "../types/models";
import { CloseMillingRunModal } from "../components/CloseMillingRunModal";
import { CmRunDetailModal } from "../components/CmRunDetailModal";
import { CompleteCmOrderModal } from "../components/CompleteCmOrderModal";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Spinner } from "../components/Loading";
import { MillingCompleteModal } from "../components/MillingCompleteModal";
import { MillingDetailModal } from "../components/MillingDetailModal";
import { MillingEditModal } from "../components/MillingEditModal";
import { MillingStartModal } from "../components/MillingStartModal";
import { Modal } from "../components/Modal";
import { ThaiDateInput } from "../components/ThaiDateInput";

interface Props {
  user: SessionUser;
  settings: AppSettings;
  syncRefreshTick?: number;
}

type UnifiedKind = "mill" | "custom" | "mixed";
type UnifiedStatus = "active" | "completed" | "voided";

interface UnifiedHistoryRow {
  rowKey: string;
  source: "run" | "batch";
  kind: UnifiedKind;
  docNo: string;
  status: UnifiedStatus;
  startedAt: string;
  completedAt: string | null;
  paddyKg: number;
  paddyBags: number;
  milledRiceKg: number;
  byproductsKg: number;
  yieldPercent: number | null;
  summaryText: string;
  createdBy: string;
  remarks: string;
  run?: CmRun;
  batch?: MillingBatch;
}

const KIND_BADGE: Record<UnifiedKind, { label: string; className: string }> = {
  mill: { label: "โรงสี", className: "border-stone-300 bg-stone-100 text-stone-800" },
  custom: { label: "ฝากสี", className: "border-sky-300 bg-sky-50 text-sky-900" },
  mixed: { label: "รอบรวม", className: "border-amber-300 bg-amber-50 text-amber-900" },
};

const STATUS_BADGE: Record<UnifiedStatus, { label: string; className: string }> = {
  active: { label: "กำลังสี", className: "border-amber-300 bg-amber-50 text-amber-900" },
  completed: { label: "เสร็จสิ้น", className: "border-emerald-300 bg-emerald-50 text-emerald-900" },
  voided: { label: "ยกเลิก", className: "border-red-200 bg-red-50 text-red-800" },
};

const ORDER_STATUS_META: Record<CmOrderStatus, { label: string; className: string }> = {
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

interface ScanFeedback {
  kind: ScanFeedbackKind;
  message: string;
}

export function MillingPage({ user, settings, syncRefreshTick = 0 }: Props) {
  const caps = useCapabilities();
  const canViewMill = hasPermission(user, "milling.view");
  const canCreateMill = caps.canWriteMilling && hasPermission(user, "milling.create");
  const canEditMill = caps.canWriteMilling && hasPermission(user, "milling.edit");

  const canViewCustom = hasAnyPermission(user, [
    CUSTOM_MILLING_PERMISSIONS.MILL,
    CUSTOM_MILLING_PERMISSIONS.VIEW,
  ]);
  const canMillCustom =
    caps.canWriteCustomMilling && hasPermission(user, CUSTOM_MILLING_PERMISSIONS.MILL);
  const canVoidCustom =
    caps.canWriteCustomMilling && hasPermission(user, CUSTOM_MILLING_PERMISSIONS.VOID);
  const canExport =
    caps.canExportFiles &&
    hasAnyPermission(user, ["reports.export", CUSTOM_MILLING_PERMISSIONS.REPORT]);

  // Unified data state
  const [loading, setLoading] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [batches, setBatches] = useState<MillingBatch[]>([]);
  const [runs, setRuns] = useState<CmRun[]>([]);
  const [selectedRunId, setSelectedRunId] = useState<number | null>(null);
  const [activeRunDetail, setActiveRunDetail] = useState<CmRun | null>(null);
  const [loadingActiveRun, setLoadingActiveRun] = useState(false);

  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [stockRows, setStockRows] = useState<WarehouseStockRow[]>([]);

  // Status tabs & filters (NO mode switcher tabs!)
  const [subTab, setSubTab] = useState<"active" | "history">("active");
  const [kindFilter, setKindFilter] = useState<"all" | UnifiedKind>("all");
  const [statusFilter, setStatusFilter] = useState<"all" | UnifiedStatus>("all");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [exporting, setExporting] = useState(false);

  // USB Bag Tag scanning state
  const [scanInput, setScanInput] = useState("");
  const [scanning, setScanning] = useState(false);
  const [scanFeedback, setScanFeedback] = useState<ScanFeedback | null>(null);
  const scanInputRef = useRef<HTMLInputElement>(null);

  // Modals
  const [createRunOpen, setCreateRunOpen] = useState(false);
  const [newRunRemarks, setNewRunRemarks] = useState("");
  const [creatingRun, setCreatingRun] = useState(false);

  const [startMillTarget, setStartMillTarget] = useState<{
    runId: number | null;
    runNo: string | null;
  } | null>(null);
  const [completeBatchTarget, setCompleteBatchTarget] = useState<MillingBatch | null>(null);
  const [detailBatchTarget, setDetailBatchTarget] = useState<MillingBatch | null>(null);
  const [editBatchTarget, setEditBatchTarget] = useState<MillingBatch | null>(null);

  const [completeOrderTarget, setCompleteOrderTarget] = useState<CmRunOrder | null>(null);
  const [closeRunTarget, setCloseRunTarget] = useState<CmRun | null>(null);
  const [detailRunTarget, setDetailRunTarget] = useState<CmRun | null>(null);
  const [busyRowKey, setBusyRowKey] = useState<string | null>(null);

  const millWarehouses = useMemo(
    () => warehouses.filter((w) => w.is_active && (w.warehouse_kind ?? "mill") === "mill"),
    [warehouses]
  );

  const loadAll = useCallback(async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const [batchList, runList, whs, prods, stocks] = await Promise.all([
        canViewMill
          ? api.listMillingBatches({ limit: 300 }).catch(() => [] as MillingBatch[])
          : Promise.resolve([] as MillingBatch[]),
        canViewCustom
          ? api.listCmRuns(null, 200, 0).catch(() => [] as CmRun[])
          : Promise.resolve([] as CmRun[]),
        api.listWarehouses(false),
        api.listProducts(false),
        canViewMill
          ? api.getWarehouseStockSummary(null, "mill").catch(() => [] as WarehouseStockRow[])
          : Promise.resolve([] as WarehouseStockRow[]),
      ]);
      setBatches(batchList);
      setRuns(runList);
      setWarehouses(whs);
      setProducts(prods);
      setStockRows(stocks);

      const openRunList = runList.filter((r) => r.status === "open");
      setSelectedRunId((prev) => {
        if (prev && openRunList.some((r) => r.id === prev)) return prev;
        return openRunList[0]?.id ?? null;
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : "โหลดข้อมูลระบบสีข้าวไม่สำเร็จ";
      setErrorMsg(msg);
      swal.toastError(msg);
    } finally {
      setLoading(false);
    }
  }, [canViewMill, canViewCustom]);

  const refreshActiveRun = useCallback(async (runId: number | null) => {
    if (!runId) {
      setActiveRunDetail(null);
      return;
    }
    setLoadingActiveRun(true);
    try {
      const full = await api.getCmRun(runId);
      setActiveRunDetail(full);
    } catch (err) {
      swal.toastError(err instanceof Error ? err.message : "โหลดรายละเอียดรอบสีไม่สำเร็จ");
    } finally {
      setLoadingActiveRun(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll, syncRefreshTick]);

  useEffect(() => {
    void refreshActiveRun(selectedRunId);
  }, [selectedRunId, refreshActiveRun]);

  // Group linked mill batches by run_id
  const batchesByRunId = useMemo(() => {
    const map = new Map<number, MillingBatch[]>();
    for (const b of batches) {
      if (b.run_id != null) {
        const arr = map.get(b.run_id) ?? [];
        arr.push(b);
        map.set(b.run_id, arr);
      }
    }
    return map;
  }, [batches]);

  const openRuns = useMemo(() => runs.filter((r) => r.status === "open"), [runs]);
  const standaloneActiveBatches = useMemo(
    () => batches.filter((b) => b.run_id == null && b.status === "in_progress"),
    [batches]
  );

  const anyModalOpen =
    createRunOpen ||
    Boolean(startMillTarget) ||
    Boolean(completeBatchTarget) ||
    Boolean(detailBatchTarget) ||
    Boolean(editBatchTarget) ||
    Boolean(completeOrderTarget) ||
    Boolean(closeRunTarget) ||
    Boolean(detailRunTarget);

  const handlePrimaryCreateClick = useCallback(() => {
    if (canMillCustom) {
      setCreateRunOpen(true);
    } else if (canCreateMill) {
      setStartMillTarget({ runId: null, runNo: null });
    }
  }, [canMillCustom, canCreateMill]);

  // Global keyboard shortcuts: F2 / Ctrl+N = New Run, F3 / Ctrl+K = Focus USB Bag Tag Input
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (anyModalOpen) return;
      if (e.key === "F2" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n")) {
        if (!canMillCustom && !canCreateMill) return;
        e.preventDefault();
        handlePrimaryCreateClick();
      } else if (e.key === "F3" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k")) {
        if (!canMillCustom || subTab !== "active" || !activeRunDetail) return;
        e.preventDefault();
        scanInputRef.current?.focus();
        scanInputRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [anyModalOpen, canMillCustom, canCreateMill, handlePrimaryCreateClick, subTab, activeRunDetail]);

  // Scan customer bag tag into selected active run
  const handleScanBag = useCallback(
    async (rawCode: string) => {
      const code = rawCode.trim();
      if (!code || !activeRunDetail || !canMillCustom || scanning) return;
      setScanning(true);
      try {
        const res = await api.scanCmBag(activeRunDetail.id, code);
        playScanFeedbackSound("success");
        setScanInput("");
        const doneBags = res.scanned_bags >= res.total_bags;
        setScanFeedback({
          kind: "success",
          message: doneBags
            ? `สแกนถุงครบแล้ว (${res.scanned_bags}/${res.total_bags} ถุง) ของใบฝาก ${res.order_no} พร้อมกดสีเสร็จ`
            : `สแกนถุง ${res.scanned_bags}/${res.total_bags} ของใบฝาก ${res.order_no} สำเร็จ`,
        });
        await refreshActiveRun(activeRunDetail.id);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        const isDuplicate =
          msg.includes("สแกน") ||
          msg.toLowerCase().includes("already") ||
          msg.toLowerCase().includes("scanned");
        playScanFeedbackSound(isDuplicate ? "duplicate" : "error");
        setScanFeedback({
          kind: isDuplicate ? "duplicate" : "error",
          message: msg,
        });
      } finally {
        setScanning(false);
      }
    },
    [activeRunDetail, canMillCustom, scanning, refreshActiveRun]
  );

  useBarcodeScanner({
    enabled: canMillCustom && subTab === "active" && Boolean(activeRunDetail) && !anyModalOpen,
    onScan: (code) => {
      void handleScanBag(code);
    },
  });

  const handleCreateUnifiedRun = async () => {
    if (creatingRun || !canMillCustom) return;
    setCreatingRun(true);
    try {
      const created = await api.createCmRun(newRunRemarks.trim());
      swal.toastSuccess(`เปิดรอบสีใหม่ ${created.run_no} เรียบร้อยแล้ว`);
      setCreateRunOpen(false);
      setNewRunRemarks("");
      setSubTab("active");
      setScanFeedback(null);
      await loadAll();
      setSelectedRunId(created.id);
    } catch (err) {
      swal.alertError("เปิดรอบสีไม่สำเร็จ", err instanceof Error ? err.message : String(err));
    } finally {
      setCreatingRun(false);
    }
  };

  const handleRequestCompleteOrder = async (order: CmRunOrder) => {
    if (!canMillCustom) return;
    if (order.scanned_bags < order.paddy_bags) {
      const ok = await swal.confirm({
        title: `ยังสแกนถุงไม่ครบ (${order.scanned_bags}/${order.paddy_bags} ถุง)`,
        text: `ใบฝาก ${order.order_no} (${order.customer_name}) สแกนเข้าสีแล้ว ${order.scanned_bags} จาก ${order.paddy_bags} ถุง ต้องการบันทึกสีเสร็จเลยหรือไม่?`,
        confirmText: "ดำเนินการบันทึกสีเสร็จ",
      });
      if (!ok) return;
    }
    setCompleteOrderTarget(order);
  };

  const handleRequestCloseRun = (run: CmRun) => {
    if (!canMillCustom) return;
    const unfinishedOrders = run.orders.filter(
      (o) => o.order_status === "queued" || o.order_status === "milling"
    );
    if (unfinishedOrders.length > 0) {
      swal.toastError(
        `ยังมีใบฝากที่ยังไม่ได้บันทึกสีเสร็จอีก ${unfinishedOrders.length} ใบ กรุณากรอกข้าวสารให้ครบก่อนปิดรอบ`
      );
      return;
    }
    const linked = batchesByRunId.get(run.id) ?? [];
    const openLinkedBatches = linked.filter((b) => b.status === "in_progress");
    if (openLinkedBatches.length > 0) {
      swal.toastError(
        `ยังมีรายการเบิกสต๊อกโรงสีที่กำลังสีอยู่อีก ${openLinkedBatches.length} รายการ กรุณาบันทึกผลสีก่อนปิดรอบ`
      );
      return;
    }
    setCloseRunTarget(run);
  };

  const handleVoidRun = useCallback(
    async (run: CmRun) => {
      if (!canVoidCustom) return;
      const reason = await swal.promptReason(
        `ยกเลิกรอบสี ${run.run_no}`,
        "ระบุเหตุผลการยกเลิก (ระบบจะตีกลับสต๊อกโรงสีและคืนสถานะใบฝากทั้งหมดใน Transaction เดียว)"
      );
      if (!reason) return;
      setBusyRowKey(`run-${run.id}`);
      try {
        await api.voidCmRun(run.id, reason);
        swal.toastSuccess(`ยกเลิกรอบสี ${run.run_no} และคืนสต๊อกทั้งหมดเรียบร้อยแล้ว`);
        await loadAll();
      } catch (err) {
        swal.alertError("ยกเลิกรอบสีไม่สำเร็จ", err instanceof Error ? err.message : String(err));
      } finally {
        setBusyRowKey(null);
      }
    },
    [canVoidCustom, loadAll]
  );

  // Build Unified History Rows (CmRuns + Standalone MillingBatches)
  const unifiedRows: UnifiedHistoryRow[] = useMemo(() => {
    const list: UnifiedHistoryRow[] = [];

    for (const r of runs) {
      const linked = (batchesByRunId.get(r.id) ?? []).filter((b) => b.status !== "voided");
      const hasOrders = r.total_orders > 0;
      const hasLinkedMill = linked.length > 0;
      const kind: UnifiedKind =
        hasOrders && hasLinkedMill ? "mixed" : hasLinkedMill ? "mill" : "custom";

      const millInputKg = linked.reduce((s, b) => s + b.total_input_kg, 0);
      const millMilledKg = linked.reduce((s, b) => s + b.milled_rice_kg, 0);
      const millBpKg = linked.reduce(
        (s, b) => s + Math.max(0, b.total_output_kg - b.milled_rice_kg),
        0
      );

      const paddyKg = Math.round((r.weighed_paddy_kg + millInputKg) * 100) / 100;
      const milledRiceKg = Math.round((r.total_milled_rice_kg + millMilledKg) * 100) / 100;
      const byproductsKg = Math.round((r.total_byproducts_kg + millBpKg) * 100) / 100;
      const yieldPercent =
        paddyKg > 0
          ? Math.round((milledRiceKg / paddyKg) * 10000) / 100
          : r.milled_rice_yield_percent;

      const summaryParts: string[] = [];
      if (hasOrders) summaryParts.push(`ฝากสี ${r.total_orders} ใบ (${r.total_paddy_bags} ถุง)`);
      if (hasLinkedMill) summaryParts.push(`เบิกโรงสี ${linked.length} ชุด`);
      if (summaryParts.length === 0) summaryParts.push("รอบเปิดใหม่");

      list.push({
        rowKey: `run-${r.id}`,
        source: "run",
        kind,
        docNo: r.run_no,
        status: r.status === "open" ? "active" : r.status === "completed" ? "completed" : "voided",
        startedAt: r.started_at,
        completedAt: r.completed_at,
        paddyKg,
        paddyBags: r.total_paddy_bags,
        milledRiceKg,
        byproductsKg,
        yieldPercent,
        summaryText: summaryParts.join(" + "),
        createdBy: r.created_by,
        remarks: r.remarks,
        run: r,
      });
    }

    for (const b of batches) {
      if (b.run_id != null) continue; // Already folded into its parent unified run
      const bpKg = Math.max(0, Math.round((b.total_output_kg - b.milled_rice_kg) * 100) / 100);
      list.push({
        rowKey: `batch-${b.id}`,
        source: "batch",
        kind: "mill",
        docNo: b.batch_no,
        status:
          b.status === "in_progress"
            ? "active"
            : b.status === "completed"
            ? "completed"
            : "voided",
        startedAt: b.started_at,
        completedAt: b.completed_at,
        paddyKg: b.total_input_kg,
        paddyBags: 0,
        milledRiceKg: b.milled_rice_kg,
        byproductsKg: bpKg,
        yieldPercent: b.status === "completed" ? b.milled_rice_percent : null,
        summaryText:
          b.inputs.map((i) => `${i.product_name_snapshot} (${formatWeight(i.quantity_kg)} กก.)`).join(", ") ||
          "สีข้าวโรงสี",
        createdBy: b.created_by,
        remarks: b.remarks,
        batch: b,
      });
    }

    list.sort((a, b) => b.startedAt.localeCompare(a.startedAt));
    return list;
  }, [runs, batches, batchesByRunId]);

  const filteredHistoryRows = useMemo(() => {
    return unifiedRows.filter((row) => {
      if (kindFilter !== "all" && row.kind !== kindFilter) return false;
      if (statusFilter !== "all" && row.status !== statusFilter) return false;
      const day = row.startedAt.slice(0, 10);
      if (dateFrom && day < dateFrom) return false;
      if (dateTo && day > dateTo) return false;
      return true;
    });
  }, [unifiedRows, kindFilter, statusFilter, dateFrom, dateTo]);

  // Unified KPI Summary with Source Breakdown (respects kindFilter!)
  const kpis = useMemo(() => {
    const scope = unifiedRows.filter((r) => kindFilter === "all" || r.kind === kindFilter);
    let activeTotal = 0;
    let activeMill = 0;
    let activeCustom = 0;
    let totalPaddyKg = 0;
    let totalPaddyBags = 0;
    let totalMilledKg = 0;
    let millMilledKg = 0;
    let customMilledKg = 0;
    let totalByproductsKg = 0;
    let yieldWeighedPaddy = 0;
    let yieldMilledKg = 0;

    for (const r of scope) {
      if (r.status === "voided") continue;
      if (r.status === "active") {
        activeTotal++;
        if (r.source === "batch") activeMill++;
        else activeCustom++;
      }
      totalPaddyKg += r.paddyKg;
      totalPaddyBags += r.paddyBags;
      totalMilledKg += r.milledRiceKg;
      totalByproductsKg += r.byproductsKg;

      if (r.source === "batch") {
        millMilledKg += r.milledRiceKg;
      } else if (r.run) {
        customMilledKg += r.run.total_milled_rice_kg;
        const linked = (batchesByRunId.get(r.run.id) ?? []).filter((b) => b.status !== "voided");
        millMilledKg += linked.reduce((s, b) => s + b.milled_rice_kg, 0);
      }

      if (r.status === "completed" && r.paddyKg > 0 && r.milledRiceKg > 0) {
        yieldWeighedPaddy += r.paddyKg;
        yieldMilledKg += r.milledRiceKg;
      }
    }

    const avgYieldPct =
      yieldWeighedPaddy > 0 ? Math.round((yieldMilledKg / yieldWeighedPaddy) * 10000) / 100 : null;

    return {
      activeTotal,
      activeMill,
      activeCustom,
      totalPaddyKg,
      totalPaddyBags,
      totalMilledKg,
      millMilledKg,
      customMilledKg,
      totalByproductsKg,
      avgYieldPct,
    };
  }, [unifiedRows, kindFilter, batchesByRunId]);

  // Unified Excel / CSV Export
  const handleExport = async (format: "xlsx" | "csv") => {
    if (!canExport || exporting) return;
    if (filteredHistoryRows.length === 0) {
      swal.toastInfo("ไม่มีรายการสีข้าวสำหรับส่งออก");
      return;
    }
    setExporting(true);
    try {
      const XLSX = await import("xlsx");
      const rows = filteredHistoryRows.map((r) => ({
        เลขที่รอบสี: r.docNo,
        ประเภท: KIND_BADGE[r.kind].label,
        สถานะ: STATUS_BADGE[r.status].label,
        เวลาเปิดรอบ: formatThaiDateTime(r.startedAt),
        เวลาปิดรอบ: r.completedAt ? formatThaiDateTime(r.completedAt) : "-",
        รายละเอียด: r.summaryText,
        "ข้าวเปลือกชั่งรวม (กก.)": r.paddyKg,
        จำนวนถุงฝากสี: r.paddyBags,
        "ข้าวสารรวม (กก.)": r.milledRiceKg,
        "ผลพลอยได้รวม (กก.)": r.byproductsKg,
        "Yield ข้าวสาร (%)": r.yieldPercent ?? "-",
        หมายเหตุ: r.remarks,
        ผู้บันทึก: r.createdBy,
      }));

      const wb = XLSX.utils.book_new();
      const ws = XLSX.utils.json_to_sheet(rows);
      XLSX.utils.book_append_sheet(wb, ws, "UnifiedMilling");

      const stamp = todayIsoDate().replace(/-/g, "");
      const filename = `milling_unified_${stamp}.${format}`;
      const bytes: Uint8Array =
        format === "xlsx"
          ? new Uint8Array(XLSX.write(wb, { type: "array", bookType: "xlsx" }))
          : new TextEncoder().encode("\uFEFF" + XLSX.utils.sheet_to_csv(ws));

      if (caps.isDesktop) {
        const savedPath = await api.saveExportFile(filename, Array.from(bytes));
        await api.openFileInOs(savedPath);
        swal.toastSuccess(`ส่งออกและเปิดไฟล์ ${filename} เรียบร้อย`);
      } else {
        const blob = new Blob([new Uint8Array(bytes)], {
          type:
            format === "xlsx"
              ? "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
              : "text/csv;charset=utf-8",
        });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        URL.revokeObjectURL(url);
        swal.toastSuccess(`ดาวน์โหลดไฟล์ ${filename} เรียบร้อย`);
      }
    } catch (err) {
      swal.alertError("ส่งออกรายงานไม่สำเร็จ", err instanceof Error ? err.message : String(err));
    } finally {
      setExporting(false);
    }
  };

  const activeRunVarieties = useMemo(() => {
    if (!activeRunDetail) return [];
    const set = new Set<string>();
    for (const o of activeRunDetail.orders) {
      if (o.rice_variety.trim()) set.add(o.rice_variety.trim());
    }
    return Array.from(set);
  }, [activeRunDetail]);

  const activeRunLinkedBatches = useMemo(
    () => (activeRunDetail ? batchesByRunId.get(activeRunDetail.id) ?? [] : []),
    [activeRunDetail, batchesByRunId]
  );

  const historyColumns: ColumnDef<UnifiedHistoryRow>[] = useMemo(
    () => [
      {
        key: "docNo",
        header: "เลขรอบสี / ประเภท",
        sortable: true,
        sortValue: (r) => r.startedAt,
        searchValue: (r) => `${r.docNo} ${r.summaryText} ${r.createdBy} ${r.remarks}`,
        render: (r) => {
          const kb = KIND_BADGE[r.kind];
          return (
            <div>
              <div className="flex items-center gap-1.5">
                <span className="font-mono-num text-sm font-bold text-amber-800">{r.docNo}</span>
                <span
                  className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[10px] font-bold ${kb.className}`}
                >
                  {kb.label}
                </span>
              </div>
              <div className="text-[11px] text-stone-500 mt-0.5 truncate max-w-[260px]">
                {r.summaryText}
              </div>
            </div>
          );
        },
      },
      {
        key: "startedAt",
        header: "เวลาเปิด / ปิดรอบ",
        sortable: true,
        sortValue: (r) => r.startedAt,
        render: (r) => (
          <div className="text-xs text-stone-700">
            <div>เปิด: {formatThaiDateTime(r.startedAt)}</div>
            {r.completedAt && (
              <div className="text-stone-500">ปิด: {formatThaiDateTime(r.completedAt)}</div>
            )}
          </div>
        ),
      },
      {
        key: "paddyKg",
        header: "ข้าวเปลือก / ถุง",
        align: "right",
        sortable: true,
        sortValue: (r) => r.paddyKg,
        className: "font-mono-num",
        render: (r) => (
          <div>
            <div className="font-semibold text-stone-900">
              {r.paddyKg > 0 ? `${formatWeight(r.paddyKg)} กก.` : "-"}
            </div>
            {r.paddyBags > 0 && (
              <div className="text-xs text-stone-500">{r.paddyBags} ถุงฝากสี</div>
            )}
          </div>
        ),
      },
      {
        key: "milledRiceKg",
        header: "ข้าวสารรวม (กก.)",
        align: "right",
        sortable: true,
        sortValue: (r) => r.milledRiceKg,
        className: "font-mono-num",
        render: (r) => (
          <div>
            <div className="font-semibold text-emerald-800">{formatWeight(r.milledRiceKg)}</div>
            {r.yieldPercent != null && (
              <div className="text-[11px] text-stone-500">Yield {r.yieldPercent.toFixed(1)}%</div>
            )}
          </div>
        ),
      },
      {
        key: "byproductsKg",
        header: "ผลพลอยได้ (กก.)",
        align: "right",
        sortable: true,
        sortValue: (r) => r.byproductsKg,
        className: "font-mono-num",
        render: (r) => (
          <span className="font-semibold text-amber-800">{formatWeight(r.byproductsKg)}</span>
        ),
      },
      {
        key: "status",
        header: "สถานะ",
        sortable: true,
        sortValue: (r) => r.status,
        render: (r) => {
          const sb = STATUS_BADGE[r.status];
          return (
            <span
              className={`inline-flex items-center rounded-md border px-2 py-0.5 text-xs font-semibold ${sb.className}`}
            >
              {sb.label}
            </span>
          );
        },
      },
      {
        key: "actions",
        header: "จัดการ",
        align: "right",
        render: (r) => {
          const isBusy = busyRowKey === r.rowKey;
          return (
            <div className="flex items-center justify-end gap-1.5">
              {r.source === "batch" && r.batch && (
                <>
                  {r.batch.status === "in_progress" && canCreateMill && (
                    <button
                      type="button"
                      onClick={() => setCompleteBatchTarget(r.batch!)}
                      className="inline-flex h-8 items-center gap-1 rounded-lg bg-emerald-700 px-2.5 text-[11px] font-semibold text-white hover:bg-emerald-800 cursor-pointer"
                    >
                      <CheckCircle2 className="h-3.5 w-3.5" />
                      บันทึกผลสี
                    </button>
                  )}
                  {r.batch.status !== "voided" && canEditMill && (
                    <button
                      type="button"
                      onClick={() => setEditBatchTarget(r.batch!)}
                      className="inline-flex h-8 items-center gap-1 rounded-lg border border-amber-300 bg-amber-50 px-2.5 text-[11px] font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer"
                    >
                      <Edit3 className="h-3.5 w-3.5" />
                      แก้ไข
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setDetailBatchTarget(r.batch!)}
                    className="inline-flex h-8 items-center gap-1 rounded-lg border border-stone-200 bg-white px-2.5 text-[11px] font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
                  >
                    <Eye className="h-3.5 w-3.5" />
                    ดู / PDF
                  </button>
                </>
              )}

              {r.source === "run" && r.run && (
                <>
                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={async () => {
                      setBusyRowKey(r.rowKey);
                      try {
                        const full = await api.getCmRun(r.run!.id);
                        setDetailRunTarget(full);
                      } catch (err) {
                        swal.toastError(
                          err instanceof Error ? err.message : "โหลดรายละเอียดรอบสีไม่สำเร็จ"
                        );
                      } finally {
                        setBusyRowKey(null);
                      }
                    }}
                    className="inline-flex h-8 items-center gap-1 rounded-lg border border-stone-200 bg-white px-2.5 text-[11px] font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer"
                  >
                    {isBusy ? <Spinner className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                    รายละเอียด
                  </button>
                  {canVoidCustom && r.run.status !== "voided" && (
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => void handleVoidRun(r.run!)}
                      title="ยกเลิกรอบสี"
                      aria-label={`ยกเลิกรอบสี ${r.docNo}`}
                      className="inline-flex h-8 w-8 items-center justify-center rounded-lg border border-red-200 bg-red-50 text-red-700 hover:bg-red-100 disabled:opacity-50 cursor-pointer"
                    >
                      <Ban className="h-3.5 w-3.5" />
                    </button>
                  )}
                </>
              )}
            </div>
          );
        },
      },
    ],
    [busyRowKey, canCreateMill, canEditMill, canVoidCustom, handleVoidRun]
  );

  const showKpiSkeleton = loading && runs.length === 0 && batches.length === 0;

  return (
    <div className="space-y-5">
      {/* Page Header — Single Unified Control Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-amber-100 text-amber-800">
            <Factory className="h-6 w-6" aria-hidden="true" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-stone-900">ระบบโรงสีและรอบสีข้าว (รวม)</h1>
            <p className="text-xs text-stone-500 mt-0.5">
              เปิดรอบสีเดียวรองรับทั้งเบิกสต๊อกข้าวเปลือกโรงสีและสแกน Tag ถุงฝากสีลูกค้า พร้อมสรุป KPI และปิดรอบลงผลพลอยได้รวม
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {canExport && (
            <>
              <button
                type="button"
                onClick={() => void handleExport("xlsx")}
                disabled={exporting || filteredHistoryRows.length === 0}
                className="inline-flex min-h-[40px] items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer transition"
              >
                {exporting ? <Spinner className="h-3.5 w-3.5" /> : <Download className="h-3.5 w-3.5" />}
                Excel
              </button>
              <button
                type="button"
                onClick={() => void handleExport("csv")}
                disabled={exporting || filteredHistoryRows.length === 0}
                className="inline-flex min-h-[40px] items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer transition"
              >
                <Download className="h-3.5 w-3.5" />
                CSV
              </button>
            </>
          )}
          <button
            type="button"
            onClick={() => void loadAll()}
            disabled={loading}
            className="inline-flex min-h-[40px] items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-60 cursor-pointer transition"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
            รีเฟรช
          </button>
          {(canMillCustom || canCreateMill) && (
            <button
              type="button"
              onClick={handlePrimaryCreateClick}
              title="เปิดรอบสีใหม่ (F2 หรือ Ctrl+N)"
              className="inline-flex min-h-[40px] items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-bold text-white shadow-xs hover:bg-amber-800 cursor-pointer transition"
            >
              <Plus className="h-4 w-4" aria-hidden="true" />
              เปิดรอบสีใหม่
              <kbd className="rounded bg-black/20 px-1.5 py-0.5 text-[10px] font-mono-num">
                F2
              </kbd>
            </button>
          )}
        </div>
      </div>

      {/* Unified KPI Strip with Source Breakdown */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
          <div className="text-xs font-semibold text-stone-500">กำลังสีอยู่ตอนนี้</div>
          {showKpiSkeleton ? (
            <div className="mt-2 h-7 w-20 animate-pulse rounded bg-stone-200" />
          ) : (
            <>
              <div className="mt-1 font-mono-num text-xl font-bold text-amber-800">
                {kpis.activeTotal} รอบ
              </div>
              <div className="mt-0.5 text-xs text-stone-500">
                รอบสีรวม/ฝากสี {kpis.activeCustom} · โรงสีเดี่ยว {kpis.activeMill}
              </div>
            </>
          )}
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-2xs">
          <div className="text-xs font-semibold text-stone-500">ข้าวเปลือกเข้าสีรวม</div>
          {showKpiSkeleton ? (
            <div className="mt-2 h-7 w-28 animate-pulse rounded bg-stone-200" />
          ) : (
            <>
              <div className="mt-1 font-mono-num text-xl font-bold text-stone-900">
                {formatWeight(kpis.totalPaddyKg)} กก.
              </div>
              <div className="mt-0.5 font-mono-num text-xs text-stone-500">
                ถุงฝากสีรวม {kpis.totalPaddyBags.toLocaleString("th-TH")} ถุง
              </div>
            </>
          )}
        </div>

        <div className="rounded-2xl border border-emerald-200 bg-emerald-50/70 p-4 shadow-2xs">
          <div className="text-xs font-semibold text-emerald-800">ข้าวสารรวมทั้งหมด</div>
          {showKpiSkeleton ? (
            <div className="mt-2 h-7 w-28 animate-pulse rounded bg-emerald-200/80" />
          ) : (
            <>
              <div className="mt-1 font-mono-num text-xl font-bold text-emerald-900">
                {formatWeight(kpis.totalMilledKg)} กก.
              </div>
              <div className="mt-0.5 font-mono-num text-xs text-emerald-800">
                โรงสี {formatWeight(kpis.millMilledKg)} · ฝากสี {formatWeight(kpis.customMilledKg)}
              </div>
            </>
          )}
        </div>

        <div className="rounded-2xl border border-amber-200 bg-amber-50/70 p-4 shadow-2xs">
          <div className="text-xs font-semibold text-amber-800">ผลพลอยได้ / Yield เฉลี่ย</div>
          {showKpiSkeleton ? (
            <div className="mt-2 h-7 w-24 animate-pulse rounded bg-amber-200/80" />
          ) : (
            <>
              <div className="mt-1 font-mono-num text-xl font-bold text-amber-900">
                {formatWeight(kpis.totalByproductsKg)} กก.
              </div>
              <div className="mt-0.5 font-mono-num text-xs text-amber-800">
                Yield ข้าวสารเฉลี่ย: {kpis.avgYieldPct != null ? `${kpis.avgYieldPct.toFixed(2)}%` : "-"}
              </div>
            </>
          )}
        </div>
      </div>

      {/* Error Banner */}
      {errorMsg && (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-800"
        >
          <span className="inline-flex items-center gap-2">
            <AlertCircle className="h-4 w-4 shrink-0" />
            {errorMsg}
          </span>
          <button
            type="button"
            onClick={() => void loadAll()}
            className="rounded-lg border border-red-300 bg-white px-3 py-1 text-xs font-semibold text-red-800 hover:bg-red-100 cursor-pointer"
          >
            ลองใหม่
          </button>
        </div>
      )}

      {/* Status Sub-tabs + Global Kind Filter */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex rounded-xl border border-stone-200 bg-stone-100 p-1">
          <button
            type="button"
            onClick={() => setSubTab("active")}
            className={`inline-flex min-h-[38px] items-center gap-2 rounded-lg px-4 text-xs font-bold transition cursor-pointer ${
              subTab === "active"
                ? "bg-white text-amber-800 shadow-2xs"
                : "text-stone-600 hover:text-stone-900"
            }`}
          >
            <ScanLine className="h-3.5 w-3.5" aria-hidden="true" />
            กำลังสีอยู่ (รวม)
            <span className="rounded-full bg-amber-100 px-2 py-0.5 font-mono-num text-[11px] text-amber-900">
              {openRuns.length + standaloneActiveBatches.length}
            </span>
          </button>
          <button
            type="button"
            onClick={() => setSubTab("history")}
            className={`inline-flex min-h-[38px] items-center gap-2 rounded-lg px-4 text-xs font-bold transition cursor-pointer ${
              subTab === "history"
                ? "bg-white text-stone-900 shadow-2xs"
                : "text-stone-600 hover:text-stone-900"
            }`}
          >
            <History className="h-3.5 w-3.5" aria-hidden="true" />
            ประวัติการสี (รวม)
          </button>
        </div>

        {/* Kind Filter (filters both KPIs and History Table) */}
        <div className="flex items-center gap-2">
          <label htmlFor="milling-kind-filter" className="text-xs font-semibold text-stone-600">
            ประเภท:
          </label>
          <select
            id="milling-kind-filter"
            value={kindFilter}
            onChange={(e) => setKindFilter(e.target.value as "all" | UnifiedKind)}
            className="h-9 rounded-lg border border-stone-300 bg-white px-3 text-xs font-semibold text-stone-800 cursor-pointer"
          >
            <option value="all">ทั้งหมด (โรงสี + ฝากสี)</option>
            <option value="mixed">เฉพาะรอบสีรวม</option>
            <option value="mill">เฉพาะสีข้าวโรงสี</option>
            <option value="custom">เฉพาะฝากสีลูกค้า</option>
          </select>
        </div>
      </div>

      {/* TAB 1: Unified Active Milling Floor */}
      {subTab === "active" && (
        <div className="space-y-4">
          {/* USB Bag Tag Scan Bar (always ready when an open run exists) */}
          {canMillCustom && activeRunDetail && (
            <div className="rounded-2xl border-2 border-amber-300 bg-white p-4 shadow-2xs space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-sm font-bold text-amber-900">
                  <ScanLine className="h-5 w-5 text-amber-700" aria-hidden="true" />
                  สแกน Tag ถุงฝากสีเข้าเครื่อง ({activeRunDetail.run_no}) — รองรับเครื่องยิง USB ต่อเนื่อง
                </div>
                {openRuns.length > 1 && (
                  <div className="flex flex-wrap items-center gap-1.5">
                    {openRuns.map((r) => (
                      <button
                        key={r.id}
                        type="button"
                        onClick={() => {
                          setSelectedRunId(r.id);
                          setScanFeedback(null);
                        }}
                        className={`rounded-lg border px-2.5 py-1 font-mono-num text-xs font-bold cursor-pointer ${
                          selectedRunId === r.id
                            ? "border-amber-700 bg-amber-50 text-amber-900"
                            : "border-stone-200 bg-white text-stone-600 hover:bg-stone-50"
                        }`}
                      >
                        {r.run_no}
                      </button>
                    ))}
                  </div>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <input
                  ref={scanInputRef}
                  type="text"
                  value={scanInput}
                  onChange={(e) => setScanInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      void handleScanBag(scanInput);
                    }
                  }}
                  placeholder="ยิง USB Scanner หรือพิมพ์รหัส Tag ถุง เช่น CMBAG:CM...-01 แล้วกด Enter (F3)"
                  className="h-11 flex-1 min-w-[240px] rounded-xl border border-stone-300 bg-stone-50/70 px-3.5 font-mono-num text-sm focus:border-amber-700 focus:bg-white focus:outline-none focus:ring-2 focus:ring-amber-700/20"
                />
                <button
                  type="button"
                  disabled={scanning || !scanInput.trim()}
                  onClick={() => void handleScanBag(scanInput)}
                  className="inline-flex h-11 shrink-0 items-center gap-2 rounded-xl bg-amber-700 px-5 text-sm font-bold text-white hover:bg-amber-800 disabled:opacity-40 cursor-pointer"
                >
                  {scanning ? (
                    <Spinner className="h-4 w-4" />
                  ) : (
                    <ScanLine className="h-4 w-4" aria-hidden="true" />
                  )}
                  {scanning ? "กำลังบันทึก..." : "สแกนถุงเข้าสี"}
                </button>
              </div>

              {scanFeedback && (
                <div
                  role="status"
                  className={`flex items-center gap-2 rounded-xl border px-3.5 py-2.5 text-sm font-semibold ${
                    scanFeedback.kind === "success"
                      ? "border-emerald-200 bg-emerald-50 text-emerald-900"
                      : scanFeedback.kind === "duplicate"
                      ? "border-amber-300 bg-amber-50 text-amber-900"
                      : "border-red-200 bg-red-50 text-red-800"
                  }`}
                >
                  {scanFeedback.kind === "success" ? (
                    <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-700" />
                  ) : scanFeedback.kind === "duplicate" ? (
                    <AlertTriangle className="h-4 w-4 shrink-0 text-amber-700" />
                  ) : (
                    <XCircle className="h-4 w-4 shrink-0 text-red-600" />
                  )}
                  <span>{scanFeedback.message}</span>
                </div>
              )}
            </div>
          )}

          {activeRunVarieties.length > 1 && (
            <div
              role="status"
              className="flex items-center gap-2.5 rounded-xl border border-amber-300 bg-amber-50 px-4 py-3 text-xs font-semibold text-amber-900"
            >
              <AlertTriangle className="h-4 w-4 shrink-0 text-amber-700" />
              <span>
                คำเตือน: รอบสีนี้มีข้าวฝากสีมากกว่า 1 พันธุ์ ({activeRunVarieties.join(" / ")})
                กรุณาตรวจสอบการแยกคิวหน้าเครื่องสี
              </span>
            </div>
          )}

          {/* Active Unified Run Card */}
          {activeRunDetail && (
            <div className="rounded-2xl border border-stone-200 bg-white p-5 shadow-2xs space-y-5">
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-stone-100 pb-4">
                <div>
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono-num text-lg font-bold text-amber-800">
                      {activeRunDetail.run_no}
                    </span>
                    <span className="rounded-md border border-amber-300 bg-amber-50 px-2 py-0.5 text-xs font-semibold text-amber-900">
                      กำลังเปิดรอบสี
                    </span>
                    {loadingActiveRun && <Spinner className="h-4 w-4 text-amber-700" />}
                  </div>
                  <p className="text-xs text-stone-500 mt-0.5">
                    เปิดรอบเมื่อ {formatThaiDateTime(activeRunDetail.started_at)} โดย{" "}
                    {activeRunDetail.created_by}
                    {activeRunDetail.remarks ? ` | ${activeRunDetail.remarks}` : ""}
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {canCreateMill && (
                    <button
                      type="button"
                      onClick={() =>
                        setStartMillTarget({
                          runId: activeRunDetail.id,
                          runNo: activeRunDetail.run_no,
                        })
                      }
                      className="inline-flex min-h-[40px] items-center gap-1.5 rounded-xl border border-amber-300 bg-amber-50 px-3.5 py-2 text-xs font-bold text-amber-900 hover:bg-amber-100 cursor-pointer"
                    >
                      <Plus className="h-3.5 w-3.5" />
                      เบิกสต๊อกโรงสีเข้าสีในรอบนี้
                    </button>
                  )}
                  {canVoidCustom && (
                    <button
                      type="button"
                      disabled={busyRowKey === `run-${activeRunDetail.id}`}
                      onClick={() => void handleVoidRun(activeRunDetail)}
                      className="inline-flex min-h-[40px] items-center gap-1.5 rounded-xl border border-red-200 bg-red-50 px-3.5 py-2 text-xs font-semibold text-red-700 hover:bg-red-100 disabled:opacity-50 cursor-pointer"
                    >
                      {busyRowKey === `run-${activeRunDetail.id}` ? (
                        <Spinner className="h-3.5 w-3.5" />
                      ) : (
                        <Ban className="h-3.5 w-3.5" />
                      )}
                      ยกเลิกรอบสี
                    </button>
                  )}
                  {canMillCustom && (
                    <button
                      type="button"
                      onClick={() => handleRequestCloseRun(activeRunDetail)}
                      className="inline-flex min-h-[40px] items-center gap-2 rounded-xl bg-emerald-700 px-4 py-2 text-sm font-bold text-white shadow-xs hover:bg-emerald-800 cursor-pointer"
                    >
                      <PackageCheck className="h-4 w-4" />
                      ปิดรอบสี (บันทึกผลพลอยได้)
                    </button>
                  )}
                </div>
              </div>

              {/* Section A: Linked Mill Stock Batches inside this Run */}
              {canViewMill && (
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-xs font-bold text-stone-700">
                      กองข้าวเบิกจากคลังโรงสีในรอบนี้ ({activeRunLinkedBatches.length} ชุด)
                    </h3>
                  </div>
                  {activeRunLinkedBatches.length === 0 ? (
                    <p className="rounded-xl border border-dashed border-stone-200 bg-stone-50/70 px-4 py-3 text-xs text-stone-500">
                      ยังไม่มีการเบิกสต๊อกโรงสีในรอบนี้ (กดปุ่ม &ldquo;+ เบิกสต๊อกโรงสีเข้าสีในรอบนี้&rdquo; ด้านบนได้ทันที)
                    </p>
                  ) : (
                    <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                      {activeRunLinkedBatches.map((b) => (
                        <div
                          key={b.id}
                          className={`rounded-xl border p-3.5 ${
                            b.status === "completed"
                              ? "border-emerald-200 bg-emerald-50/30"
                              : "border-stone-200 bg-stone-50/50"
                          }`}
                        >
                          <div className="flex items-start justify-between gap-2">
                            <div>
                              <div className="flex items-center gap-2">
                                <span className="font-mono-num text-sm font-bold text-stone-900">
                                  {b.batch_no}
                                </span>
                                <span className="rounded border border-stone-300 bg-stone-100 px-1.5 py-0.5 text-[10px] font-bold text-stone-800">
                                  โรงสี
                                </span>
                                <span
                                  className={`rounded border px-1.5 py-0.5 text-[10px] font-semibold ${
                                    b.status === "completed"
                                      ? "border-emerald-300 bg-emerald-50 text-emerald-900"
                                      : b.status === "voided"
                                      ? "border-red-200 bg-red-50 text-red-800"
                                      : "border-amber-300 bg-amber-50 text-amber-900"
                                  }`}
                                >
                                  {b.status === "completed"
                                    ? "บันทึกผลสีแล้ว"
                                    : b.status === "voided"
                                    ? "ยกเลิก"
                                    : "กำลังสี"}
                                </span>
                              </div>
                              <div className="mt-1 text-xs text-stone-600">
                                เบิกข้าวเปลือก:{" "}
                                <strong className="font-mono-num">
                                  {formatWeight(b.total_input_kg)} กก.
                                </strong>
                                {b.status === "completed" && (
                                  <span className="ml-2 text-emerald-800">
                                    → ข้าวสาร{" "}
                                    <strong className="font-mono-num">
                                      {formatWeight(b.milled_rice_kg)} กก.
                                    </strong>{" "}
                                    ({b.milled_rice_percent.toFixed(1)}%)
                                  </span>
                                )}
                              </div>
                            </div>

                            <div className="flex items-center gap-1.5 shrink-0">
                              {b.status === "in_progress" && canCreateMill && (
                                <button
                                  type="button"
                                  onClick={() => setCompleteBatchTarget(b)}
                                  className="inline-flex h-9 items-center gap-1 rounded-lg bg-emerald-700 px-3 text-xs font-bold text-white hover:bg-emerald-800 cursor-pointer"
                                >
                                  <CheckCircle2 className="h-3.5 w-3.5" />
                                  บันทึกผลสี
                                </button>
                              )}
                              <button
                                type="button"
                                onClick={() => setDetailBatchTarget(b)}
                                className="inline-flex h-9 items-center gap-1 rounded-lg border border-stone-300 bg-white px-2.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
                              >
                                <Eye className="h-3.5 w-3.5" />
                                ดู
                              </button>
                            </div>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {/* Section B: Customer Custody Orders inside this Run */}
              {canViewCustom && (
                <div className="space-y-2.5">
                  <h3 className="text-xs font-bold text-stone-700">
                    ใบฝากสีลูกค้าในรอบนี้ ({activeRunDetail.orders.length} ใบ)
                  </h3>
                  {activeRunDetail.orders.length === 0 ? (
                    <p className="rounded-xl border border-dashed border-stone-200 bg-stone-50/70 px-4 py-3 text-xs text-stone-500">
                      ยังไม่มีถุงฝากสีในรอบนี้ ยิง Tag ถุงข้าวด้วยเครื่องสแกน USB ด้านบนได้เลย
                    </p>
                  ) : (
                    <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                      {activeRunDetail.orders.map((ord) => {
                        const pct =
                          ord.paddy_bags > 0
                            ? Math.min(100, Math.round((ord.scanned_bags / ord.paddy_bags) * 100))
                            : 0;
                        const isDone =
                          ord.order_status !== "queued" && ord.order_status !== "milling";
                        const sm =
                          ORDER_STATUS_META[ord.order_status] ?? ORDER_STATUS_META.milling;

                        return (
                          <div
                            key={ord.id}
                            className={`rounded-xl border p-4 ${
                              isDone
                                ? "border-emerald-200 bg-emerald-50/25"
                                : "border-stone-200 bg-white"
                            }`}
                          >
                            <div className="flex items-start justify-between gap-2">
                              <div className="min-w-0">
                                <div className="flex flex-wrap items-center gap-1.5">
                                  <span className="font-mono-num text-sm font-bold text-amber-800">
                                    {ord.order_no}
                                  </span>
                                  <span className="rounded border border-sky-300 bg-sky-50 px-1.5 py-0.5 text-[10px] font-bold text-sky-900">
                                    ฝากสี
                                  </span>
                                  <span
                                    className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[10px] font-semibold ${sm.className}`}
                                  >
                                    {sm.label}
                                  </span>
                                </div>
                                <div className="mt-1 text-sm font-bold text-stone-900 truncate">
                                  {ord.customer_name}
                                </div>
                                <div className="text-xs text-stone-600">
                                  พันธุ์ข้าว: <strong>{ord.rice_variety}</strong>
                                </div>
                              </div>

                              {canMillCustom && !isDone && (
                                <button
                                  type="button"
                                  onClick={() => void handleRequestCompleteOrder(ord)}
                                  className="inline-flex min-h-[40px] shrink-0 items-center gap-1.5 rounded-xl bg-emerald-700 px-3.5 py-2 text-xs font-bold text-white hover:bg-emerald-800 cursor-pointer"
                                >
                                  <CheckCircle2 className="h-4 w-4" />
                                  สีเสร็จ
                                </button>
                              )}
                            </div>

                            <div className="mt-3 space-y-1">
                              <div className="flex items-center justify-between text-xs">
                                <span className="text-stone-500">ความคืบหน้าการสแกนถุง</span>
                                <span
                                  className={`font-mono-num font-bold ${
                                    ord.scanned_bags >= ord.paddy_bags
                                      ? "text-emerald-700"
                                      : "text-amber-800"
                                  }`}
                                >
                                  {ord.scanned_bags} / {ord.paddy_bags} ถุง ({pct}%)
                                </span>
                              </div>
                              <div className="h-2 w-full overflow-hidden rounded-full bg-stone-200">
                                <div
                                  className={`h-full rounded-full ${
                                    ord.scanned_bags >= ord.paddy_bags
                                      ? "bg-emerald-600"
                                      : "bg-amber-600"
                                  }`}
                                  style={{ width: `${pct}%` }}
                                />
                              </div>
                            </div>

                            {isDone && (
                              <div className="mt-2.5 rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-1.5 text-xs font-semibold text-emerald-900">
                                ข้าวสารที่ได้:{" "}
                                <strong className="font-mono-num">
                                  {formatWeight(ord.milled_rice_kg)} กก.
                                </strong>
                                {ord.milled_rice_bags != null && ord.milled_rice_bags > 0 && (
                                  <span className="ml-1.5 font-mono-num">
                                    ({ord.milled_rice_bags} ถุง)
                                  </span>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </div>
          )}

          {/* Standalone Legacy In-Progress Mill Batches (run_id == null) */}
          {standaloneActiveBatches.length > 0 && (
            <div className="rounded-2xl border border-stone-200 bg-white p-5 shadow-2xs space-y-3">
              <h3 className="text-sm font-bold text-stone-800">
                รอบเบิกสต๊อกโรงสีเดี่ยวที่กำลังสีอยู่ ({standaloneActiveBatches.length} รอบ)
              </h3>
              <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                {standaloneActiveBatches.map((b) => (
                  <div
                    key={b.id}
                    className="flex items-center justify-between gap-3 rounded-xl border border-stone-200 bg-stone-50/70 p-3.5"
                  >
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="font-mono-num text-sm font-bold text-amber-800">
                          {b.batch_no}
                        </span>
                        <span className="rounded border border-stone-300 bg-stone-100 px-1.5 py-0.5 text-[10px] font-bold text-stone-800">
                          โรงสี
                        </span>
                      </div>
                      <div className="mt-1 text-xs text-stone-600">
                        ข้าวเปลือก <strong className="font-mono-num">{formatWeight(b.total_input_kg)} กก.</strong> · เปิดเมื่อ{" "}
                        {formatThaiDateTime(b.started_at)}
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5 shrink-0">
                      {canCreateMill && (
                        <button
                          type="button"
                          onClick={() => setCompleteBatchTarget(b)}
                          className="inline-flex h-9 items-center gap-1 rounded-lg bg-emerald-700 px-3 text-xs font-bold text-white hover:bg-emerald-800 cursor-pointer"
                        >
                          <CheckCircle2 className="h-3.5 w-3.5" />
                          บันทึกผลสี
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => setDetailBatchTarget(b)}
                        className="inline-flex h-9 items-center gap-1 rounded-lg border border-stone-300 bg-white px-2.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
                      >
                        <Eye className="h-3.5 w-3.5" />
                        ดู
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Empty State when nothing is active */}
          {!loading && !activeRunDetail && standaloneActiveBatches.length === 0 && (
            <div className="rounded-2xl border border-stone-200 bg-white p-10 text-center shadow-2xs">
              <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-2xl bg-amber-50 text-amber-700">
                <Factory className="h-6 w-6" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-base font-bold text-stone-900">
                ยังไม่มีรอบสีที่กำลังเดินเครื่องขณะนี้
              </h2>
              <p className="mt-1 text-xs text-stone-500">
                กดปุ่ม &ldquo;เปิดรอบสีใหม่ (F2)&rdquo; เพื่อเริ่มรอบสี — สามารถเบิกสต๊อกโรงสีและสแกน Tag ถุงฝากสีลูกค้าในรอบเดียวกันได้
              </p>
              {(canMillCustom || canCreateMill) && (
                <button
                  type="button"
                  onClick={handlePrimaryCreateClick}
                  className="mt-4 inline-flex min-h-[42px] items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-bold text-white hover:bg-amber-800 cursor-pointer"
                >
                  <Plus className="h-4 w-4" />
                  เปิดรอบสีใหม่ (F2)
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {/* TAB 2: Unified History DataTable */}
      {subTab === "history" && (
        <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-2xs">
          <DataTable
            data={filteredHistoryRows}
            columns={historyColumns}
            rowKey={(r) => r.rowKey}
            loading={loading}
            searchable
            searchPlaceholder="ค้นหาเลขรอบสี, พันธุ์ข้าว, ผู้บันทึก, หมายเหตุ..."
            emptyText="ไม่พบประวัติการสีข้าวตามตัวกรองที่เลือก"
            filterSlot={
              <div className="flex flex-wrap items-center gap-2">
                <select
                  aria-label="กรองตามสถานะรอบสี"
                  value={statusFilter}
                  onChange={(e) => setStatusFilter(e.target.value as "all" | UnifiedStatus)}
                  className="min-h-[38px] rounded-lg border border-stone-300 bg-white px-2.5 text-xs font-semibold text-stone-800 cursor-pointer"
                >
                  <option value="all">ทุกสถานะ</option>
                  <option value="active">กำลังสี</option>
                  <option value="completed">เสร็จสิ้น</option>
                  <option value="voided">ยกเลิก</option>
                </select>
                <div className="w-36">
                  <ThaiDateInput mode="date" value={dateFrom} onChange={setDateFrom} />
                </div>
                <span className="text-xs text-stone-400">ถึง</span>
                <div className="w-36">
                  <ThaiDateInput mode="date" value={dateTo} onChange={setDateTo} />
                </div>
              </div>
            }
          />
        </section>
      )}

      {/* Modal: Create New Unified Run */}
      <Modal
        open={createRunOpen}
        title="เปิดรอบสีข้าวใหม่"
        subtitle="เมื่อเปิดรอบแล้ว สามารถสแกน Tag ถุงฝากสีลูกค้าและเบิกสต๊อกข้าวเปลือกโรงสีเข้าสีในรอบเดียวกันได้"
        onClose={() => {
          if (!creatingRun) setCreateRunOpen(false);
        }}
        onSubmit={() => {
          if (!creatingRun) void handleCreateUnifiedRun();
        }}
        maxWidth="md"
        footer={
          <div className="flex w-full items-center justify-end gap-2">
            <button
              type="button"
              onClick={() => setCreateRunOpen(false)}
              disabled={creatingRun}
              className="min-h-[42px] rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 disabled:opacity-50 cursor-pointer"
            >
              ยกเลิก
            </button>
            <button
              type="submit"
              disabled={creatingRun}
              className="inline-flex min-h-[42px] items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
            >
              {creatingRun ? <Spinner className="h-4 w-4" /> : <Plus className="h-4 w-4" />}
              {creatingRun ? "กำลังเปิดรอบสี..." : "ยืนยันเปิดรอบสี"}
            </button>
          </div>
        }
      >
        <div className="space-y-3">
          <div>
            <label
              htmlFor="unified-new-run-remarks"
              className="mb-1 block text-xs font-semibold text-stone-700"
            >
              หมายเหตุรอบสี (ไม่บังคับ)
            </label>
            <input
              id="unified-new-run-remarks"
              type="text"
              autoFocus
              value={newRunRemarks}
              onChange={(e) => setNewRunRemarks(e.target.value)}
              placeholder="เช่น รอบเช้า เครื่องสี 1, หอมมะลิ"
              className="h-10 w-full rounded-lg border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-700/20"
            />
          </div>
        </div>
      </Modal>

      {/* Mill Stock Modals (linked to activeRun OR standalone) */}
      <MillingStartModal
        open={canCreateMill && Boolean(startMillTarget)}
        onClose={() => setStartMillTarget(null)}
        warehouses={millWarehouses}
        products={products}
        stockRows={stockRows}
        runId={startMillTarget?.runId ?? null}
        runNo={startMillTarget?.runNo ?? null}
        onSaved={() => {
          setStartMillTarget(null);
          void loadAll();
        }}
      />

      <MillingCompleteModal
        batch={canCreateMill ? completeBatchTarget : null}
        onClose={() => setCompleteBatchTarget(null)}
        products={products}
        warehouses={millWarehouses}
        onCompleted={() => {
          setCompleteBatchTarget(null);
          void loadAll();
        }}
      />

      <MillingDetailModal
        batch={detailBatchTarget}
        settings={settings}
        user={user}
        onClose={() => setDetailBatchTarget(null)}
        onEdit={(b) => {
          if (canEditMill) setEditBatchTarget(b);
        }}
        onVoided={() => void loadAll()}
      />

      {canEditMill && editBatchTarget && (
        <MillingEditModal
          key={editBatchTarget.id}
          batch={editBatchTarget}
          onClose={() => setEditBatchTarget(null)}
          warehouses={millWarehouses}
          products={products}
          stockRows={stockRows}
          onSaved={() => void loadAll()}
        />
      )}

      {/* Custom Milling Run Modals */}
      <CompleteCmOrderModal
        runId={activeRunDetail?.id ?? null}
        order={completeOrderTarget}
        onClose={() => setCompleteOrderTarget(null)}
        onCompleted={() => {
          setCompleteOrderTarget(null);
          if (activeRunDetail) void refreshActiveRun(activeRunDetail.id);
          void loadAll();
        }}
      />

      <CloseMillingRunModal
        run={closeRunTarget}
        linkedBatches={closeRunTarget ? batchesByRunId.get(closeRunTarget.id) ?? [] : []}
        products={products}
        millWarehouses={millWarehouses}
        onClose={() => setCloseRunTarget(null)}
        onClosed={() => {
          setCloseRunTarget(null);
          setScanFeedback(null);
          void loadAll();
        }}
      />

      <CmRunDetailModal run={detailRunTarget} onClose={() => setDetailRunTarget(null)} />
    </div>
  );
}
