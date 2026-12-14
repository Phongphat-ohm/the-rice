import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Bug,
  Building2,
  Cloud,
  CloudUpload,
  Database,
  History,
  KeyRound,
  Printer,
  RefreshCw,
  RotateCcw,
  Save,
  Trash2,
} from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { formatBytes, formatThaiDateTime } from "../lib/format";
import { swal } from "../lib/swal";
import type {
  AppSettings,
  AuditLogEntry,
  BackupFileInfo,
  ErrorLogEntry,
  PaperSize,
  QueueSlipWidth,
  RoundingMode,
  SessionUser,
  SyncStatus,
} from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Loading";
import { OnlineSyncSettingsPanel } from "../components/OnlineSyncSettingsPanel";
import { SyncConflictsPanel } from "../components/SyncConflictsPanel";
import { MigrationWizardPanel } from "../components/MigrationWizardPanel";

interface Props {
  user: SessionUser;
  settings: AppSettings;
  initialTab?: string;
  syncStatus?: SyncStatus;
  onSyncStatusChange?: (s: SyncStatus) => void;
  onSettingsUpdated: (s: AppSettings) => void;
  onUserUpdated: (u: SessionUser) => void;
  onSessionRefresh?: () => Promise<void>;
  onFactoryReset: () => void;
}

type SettingsSection =
  | "mill"
  | "printing"
  | "sync"
  | "migration"
  | "conflicts"
  | "password"
  | "audit"
  | "errors"
  | "backup"
  | "reset";

export function SettingsPage({
  user,
  settings,
  initialTab,
  syncStatus,
  onSyncStatusChange,
  onSettingsUpdated,
  onUserUpdated,
  onSessionRefresh,
  onFactoryReset,
}: Props) {
  const caps = useCapabilities();
  const canGeneral = hasPermission(user, "settings.general");
  const canWriteGeneral = caps.canWriteSettings && canGeneral;
  const canAudit = caps.isDesktop && hasPermission(user, "settings.audit");
  const canErrors = caps.isDesktop && hasPermission(user, "settings.errors");
  const canBackup = caps.isDesktop && hasPermission(user, "settings.backup");
  const canReset = caps.isDesktop && hasPermission(user, "settings.reset");
  const canConflicts = hasPermission(user, "settings.general") || hasPermission(user, "settings.audit");
  const isOnlineMode = syncStatus?.mode === "online";

  const [section, setSection] = useState<SettingsSection>(
    initialTab === "sync" && caps.isDesktop && canGeneral
      ? "sync"
      : initialTab === "conflicts" && canConflicts
        ? "conflicts"
        : canGeneral
          ? "mill"
          : "password"
  );
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);

  const [millName, setMillName] = useState(settings.mill_name);
  const [millAddress, setMillAddress] = useState(settings.mill_address);
  const [millPhone, setMillPhone] = useState(settings.mill_phone);
  const [millTaxId, setMillTaxId] = useState(settings.mill_tax_id);
  const [buyPrefix, setBuyPrefix] = useState(settings.buy_prefix);
  const [sellPrefix, setSellPrefix] = useState(settings.sell_prefix);
  const [roundingMode, setRoundingMode] = useState<RoundingMode>(settings.rounding_mode);
  const [paperSize, setPaperSize] = useState<PaperSize>(settings.default_paper_size);
  const [queueWidth, setQueueWidth] = useState<QueueSlipWidth>(
    settings.queue_slip_width || "80mm"
  );
  const [autoOpenQueue, setAutoOpenQueue] = useState<boolean>(
    settings.auto_open_queue_slip ?? true
  );
  const [sigWeigherName, setSigWeigherName] = useState(settings.sig_weigher_name || "");
  const [sigPayerName, setSigPayerName] = useState(settings.sig_payer_name || "");
  const [sigReceiverName, setSigReceiverName] = useState(settings.sig_receiver_name || "");
  const [allowManualSignerEdit, setAllowManualSignerEdit] = useState<boolean>(
    settings.allow_manual_signer_edit ?? false
  );

  const [curPw, setCurPw] = useState("");
  const [newPw, setNewPw] = useState("");
  const [confirmPw, setConfirmPw] = useState("");

  const [auditLogs, setAuditLogs] = useState<AuditLogEntry[]>([]);
  const [errorLogs, setErrorLogs] = useState<ErrorLogEntry[]>([]);
  const [backups, setBackups] = useState<BackupFileInfo[]>([]);

  const [resetMode, setResetMode] = useState<"transactions_only" | "factory_reset" | null>(null);
  const [resetPassword, setResetPassword] = useState("");
  const [resetConfirmText, setResetConfirmText] = useState("");

  const loadSectionData = async (sec: SettingsSection) => {
    if (sec === "audit" && !canAudit) return;
    if (sec === "errors" && !canErrors) return;
    if (sec === "backup" && !canBackup) return;
    if (sec !== "audit" && sec !== "errors" && sec !== "backup") return;
    setLoading(true);
    try {
      if (sec === "audit") setAuditLogs(await api.listAuditLogs(300));
      else if (sec === "errors") setErrorLogs(await api.listErrorLogs(300));
      else if (sec === "backup") setBackups(await api.listBackups());
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (initialTab === "sync" && caps.isDesktop && canGeneral) setSection("sync");
    else if (initialTab === "conflicts" && canConflicts) setSection("conflicts");
  }, [initialTab, caps.isDesktop, canGeneral, canConflicts]);

  useEffect(() => {
    const allowed =
      section === "password" ||
      ((section === "mill" || section === "printing") && canGeneral) ||
      (section === "sync" && caps.isDesktop && canGeneral) ||
      (section === "migration" && canGeneral && canBackup) ||
      (section === "conflicts" && canConflicts) ||
      (section === "audit" && canAudit) ||
      (section === "errors" && canErrors) ||
      (section === "backup" && canBackup) ||
      (section === "reset" && canReset);
    if (!allowed) {
      setSection("password");
    }
  }, [section, caps.isDesktop, canGeneral, canBackup, canConflicts, canAudit, canErrors, canReset]);

  useEffect(() => {
    void loadSectionData(section);
  }, [section]);

  const handleResyncFromCloud = async () => {
    if (!canBackup) return;
    const ok = await swal.confirm({
      title: "Re-sync สร้างฐานข้อมูลใหม่จาก Cloud?",
      text: "ระบบจะสำรองฐานข้อมูลเครื่องนี้ไว้ก่อน จากนั้นล้างข้อมูลในเครื่องและดึงข้อมูลล่าสุดทั้งหมดจาก Cloud กลับมาใหม่",
      confirmText: "เริ่ม Re-sync จาก Cloud",
      danger: true,
    });
    if (!ok) return;
    setSaving(true);
    try {
      const res = await api.resyncFromCloud();
      await loadSectionData("backup");
      if (onSyncStatusChange) {
        onSyncStatusChange(await api.getSyncStatus());
      }
      try {
        onSettingsUpdated(await api.getSettings());
      } catch {
        // Ignore if settings refresh fails
      }
      if (onSessionRefresh) {
        await onSessionRefresh();
      }
      await swal.alertSuccess(
        "Re-sync จาก Cloud สำเร็จ",
        `ดึงข้อมูลกลับมา ${res.pulled_events} รายการ (สำรองข้อมูลเดิมไว้ที่ ${res.backup_filename})`
      );
    } catch (err) {
      void swal.alertError("ไม่สามารถ Re-sync จาก Cloud ได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleSaveSettings = async () => {
    if (!canWriteGeneral) return;
    setSaving(true);
    try {
      const updated = await api.updateSettings({
        mill_name: millName,
        mill_address: millAddress,
        mill_phone: millPhone,
        mill_tax_id: millTaxId,
        buy_prefix: buyPrefix,
        sell_prefix: sellPrefix,
        rounding_mode: roundingMode,
        default_paper_size: paperSize,
        queue_slip_width: queueWidth,
        auto_open_queue_slip: autoOpenQueue,
        sig_weigher_name: sigWeigherName,
        sig_payer_name: sigPayerName,
        sig_receiver_name: sigReceiverName,
        allow_manual_signer_edit: allowManualSignerEdit,
      });
      onSettingsUpdated(updated);
      void swal.toastSuccess("บันทึกการตั้งค่าเรียบร้อยแล้ว");
    } catch (err) {
      void swal.alertError("บันทึกการตั้งค่าไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleChangePassword = async () => {
    if (newPw !== confirmPw) {
      void swal.toastError("รหัสผ่านใหม่และการยืนยันไม่ตรงกัน");
      return;
    }
    setSaving(true);
    try {
      const updatedUser = await api.changePassword(curPw, newPw);
      onUserUpdated(updatedUser);
      setCurPw("");
      setNewPw("");
      setConfirmPw("");
      void swal.alertSuccess("เปลี่ยนรหัสผ่านสำเร็จ");
    } catch (err) {
      void swal.alertError("เปลี่ยนรหัสผ่านไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleCreateBackup = async () => {
    if (!canBackup) return;
    setSaving(true);
    try {
      const info = await api.createBackup();
      setBackups(await api.listBackups());
      void swal.alertSuccess("สำรองฐานข้อมูลสำเร็จ", `ไฟล์: ${info.filename}`);
    } catch (err) {
      void swal.alertError("สำรองฐานข้อมูลไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleRestoreBackup = async (fullPath: string) => {
    if (!canBackup) return;
    const ok = await swal.confirm({
      title: "ยืนยันการกู้คืนฐานข้อมูล?",
      text: "ระบบจะสำรองฐานข้อมูลปัจจุบันไว้ให้อัตโนมัติก่อนกู้คืนจากไฟล์ที่เลือก",
      confirmText: "ยืนยันกู้คืน",
      danger: true,
    });
    if (!ok) return;
    setSaving(true);
    try {
      const safetyName = await api.restoreBackup(fullPath);
      setBackups(await api.listBackups());
      try {
        onSettingsUpdated(await api.getSettings());
      } catch {
        // Ignore if settings refresh fails
      }
      if (onSessionRefresh) {
        await onSessionRefresh();
      }
      void swal.alertSuccess("กู้คืนฐานข้อมูลสำเร็จ", `สำรองชุดเดิมไว้ที่ ${safetyName}`);
    } catch (err) {
      void swal.alertError("กู้คืนฐานข้อมูลไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleBrowseRestore = async () => {
    if (!caps.isDesktop || !canBackup) return;
    const { open } = await import("@tauri-apps/plugin-dialog");
    const selected = await open({
      multiple: false,
      filters: [{ name: "SQLite Database", extensions: ["db"] }],
    });
    if (typeof selected === "string" && selected) {
      await handleRestoreBackup(selected);
    }
  };

  const handleExecuteReset = async () => {
    if (!canReset || !resetMode) return;
    if (resetConfirmText.trim().toUpperCase() !== "RESET") {
      void swal.toastError('กรุณาพิมพ์คำว่า "RESET" เพื่อยืนยัน');
      return;
    }
    if (!resetPassword) {
      void swal.toastError("กรุณากรอกรหัสผ่านผู้ดูแลระบบ");
      return;
    }
    setSaving(true);
    try {
      const safetyBackup = await api.resetSystem(resetMode, resetPassword);
      const modeDone = resetMode;
      setResetMode(null);
      setResetPassword("");
      setResetConfirmText("");
      if (modeDone === "factory_reset") {
        await swal.alertSuccess(
          "คืนค่าโรงงานทั้งหมดเรียบร้อยแล้ว",
          `ระบบได้สำรองข้อมูลเดิมไว้ที่ ${safetyBackup} และกำลังพากลับไปหน้าตั้งค่าเริ่มต้น`
        );
        onFactoryReset();
      } else {
        await swal.alertSuccess(
          "ล้างรายการชั่งและสต็อกเรียบร้อยแล้ว",
          `ระบบได้สำรองข้อมูลเดิมไว้ที่ ${safetyBackup} (ตั้งค่าโรงสี สินค้า บริษัท และผู้ใช้ยังคงอยู่ครบ)`
        );
      }
    } catch (err) {
      void swal.alertError("ไม่สามารถคืนค่าระบบได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  const auditCols: ColumnDef<AuditLogEntry>[] = [
    { key: "created_at", header: "วัน-เวลา", sortable: true, render: (l) => <span className="font-mono-num text-xs">{formatThaiDateTime(l.created_at)}</span> },
    { key: "username", header: "ผู้ใช้", sortable: true, render: (l) => <span className="font-semibold text-xs">{l.username}</span> },
    { key: "action", header: "การกระทำ", sortable: true, render: (l) => <span className="font-mono-num text-xs font-bold text-amber-800">{l.action}</span> },
    { key: "entity_type", header: "ประเภท", sortable: true, render: (l) => <span className="text-xs">{l.entity_type}</span> },
    { key: "entity_id", header: "รหัสอ้างอิง", render: (l) => <span className="font-mono-num text-xs">{l.entity_id}</span> },
  ];

  const errorCols: ColumnDef<ErrorLogEntry>[] = [
    { key: "created_at", header: "วัน-เวลา", sortable: true, render: (e) => <span className="font-mono-num text-xs">{formatThaiDateTime(e.created_at)}</span> },
    { key: "operation", header: "คำสั่ง / Transaction", sortable: true, render: (e) => <span className="font-mono-num text-xs font-bold text-red-700">{e.operation}</span> },
    { key: "username", header: "ผู้ใช้", sortable: true, render: (e) => <span className="text-xs font-semibold">{e.username}</span> },
    { key: "error_message", header: "รายละเอียดข้อผิดพลาด", render: (e) => <span className="text-xs text-stone-800">{e.error_message}</span> },
    { key: "context", header: "สถานะ", render: (e) => <span className="rounded-full bg-red-50 border border-red-200 px-2 py-0.5 font-mono-num text-[11px] text-red-700">{e.context || "error"}</span> },
  ];

  const backupCols: ColumnDef<BackupFileInfo>[] = [
    { key: "filename", header: "ชื่อไฟล์สำรอง", sortable: true, render: (b) => <span className="font-mono-num text-xs font-semibold">{b.filename}</span> },
    { key: "modified_at", header: "วันที่สร้าง", sortable: true, render: (b) => <span className="text-xs">{formatThaiDateTime(b.modified_at)}</span> },
    { key: "size_bytes", header: "ขนาดไฟล์", align: "right", sortable: true, render: (b) => <span className="font-mono-num text-xs">{formatBytes(b.size_bytes)}</span> },
    {
      key: "actions",
      header: "กู้คืน",
      align: "right",
      render: (b) =>
        isOnlineMode ? (
          <span className="text-[11px] text-stone-500">ล็อกในโหมด Online</span>
        ) : (
          <button
            disabled={saving}
            onClick={() => void handleRestoreBackup(b.full_path)}
            className="rounded-xl border border-amber-300 bg-amber-50 px-3 py-1 text-xs font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer"
          >
            กู้คืนชุดนี้
          </button>
        ),
    },
  ];

  const menuGroups: {
    group: string;
    items: { id: SettingsSection; label: string; icon: typeof Building2; allowed: boolean; danger?: boolean }[];
  }[] = [
    {
      group: "ทั่วไปและเอกสาร",
      items: [
        { id: "mill", label: "ข้อมูลโรงสีข้าว", icon: Building2, allowed: canGeneral },
        { id: "printing", label: "เอกสารและการพิมพ์", icon: Printer, allowed: canGeneral },
        { id: "sync", label: "ระบบ Online Sync", icon: Cloud, allowed: caps.isDesktop && canGeneral },
        { id: "migration", label: "อัปเกรดขึ้นระบบ Online", icon: CloudUpload, allowed: caps.isDesktop && canGeneral && canBackup },
        { id: "conflicts", label: "คิวข้อขัดแย้ง (Conflicts)", icon: AlertTriangle, allowed: canConflicts },
      ],
    },
    {
      group: "บัญชีและความปลอดภัย",
      items: [
        { id: "password", label: "เปลี่ยนรหัสผ่าน", icon: KeyRound, allowed: true },
        { id: "audit", label: "บันทึก Audit Log", icon: History, allowed: canAudit },
        { id: "errors", label: "บันทึกข้อผิดพลาด (Error Log)", icon: Bug, allowed: canErrors },
      ],
    },
    {
      group: "ฐานข้อมูลและระบบ",
      items: [
        { id: "backup", label: "สำรองและกู้คืนข้อมูล", icon: Database, allowed: canBackup },
        { id: "reset", label: "คืนค่าเริ่มต้นระบบ", icon: Trash2, allowed: canReset, danger: true },
      ],
    },
  ];

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-2xl font-bold text-stone-900">การตั้งค่าระบบ</h1>
        <p className="text-sm text-stone-500">
          จัดการข้อมูลโรงสี การพิมพ์ใบเสร็จ/บัตรคิว ผู้ใช้งานและสิทธิ์ การสำรองข้อมูล และการคืนค่าระบบ
        </p>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
        <div className="lg:col-span-3 rounded-2xl border border-stone-200/90 bg-white p-3 shadow-xs space-y-4">
          {menuGroups.map((g) => {
            const visibleItems = g.items.filter((i) => i.allowed);
            if (visibleItems.length === 0) return null;
            return (
              <div key={g.group}>
                <div className="px-3 pb-1.5 text-[11px] font-bold uppercase tracking-wider text-stone-400">
                  {g.group}
                </div>
                <div className="space-y-0.5">
                  {visibleItems.map((item) => {
                    const Icon = item.icon;
                    const active = section === item.id;
                    return (
                      <button
                        key={item.id}
                        onClick={() => setSection(item.id)}
                        className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-sm font-semibold transition cursor-pointer ${
                          active
                            ? item.danger
                              ? "bg-red-600 text-white"
                              : "bg-amber-700 text-white"
                            : item.danger
                            ? "text-red-700 hover:bg-red-50"
                            : "text-stone-700 hover:bg-stone-100"
                        }`}
                      >
                        <Icon className="h-4 w-4 shrink-0" />
                        {item.label}
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>

        <div className="lg:col-span-9 space-y-4">
          {section === "mill" && canGeneral && (
            <div className="rounded-2xl border border-stone-200 bg-white p-6 shadow-xs space-y-5">
              <div className="border-b border-stone-100 pb-3">
                <h2 className="text-base font-bold text-stone-900">ข้อมูลโรงสีข้าว</h2>
                <p className="text-xs text-stone-500">
                  ข้อมูลนี้จะถูกพิมพ์บนหัวใบเสร็จรับเงิน/ใบจ่ายเงินค่าข้าว และบัตรคิวรถโดยอัตโนมัติ
                </p>
              </div>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div className="md:col-span-2">
                  <label className="block text-xs font-semibold text-stone-600 mb-1">ชื่อโรงสี</label>
                  <input value={millName} onChange={(e) => setMillName(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm" />
                </div>
                <div className="md:col-span-2">
                  <label className="block text-xs font-semibold text-stone-600 mb-1">ที่อยู่</label>
                  <input value={millAddress} onChange={(e) => setMillAddress(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm" />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-600 mb-1">เบอร์โทรศัพท์</label>
                  <input value={millPhone} onChange={(e) => setMillPhone(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm" />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-600 mb-1">เลขประจำตัวผู้เสียภาษี</label>
                  <input value={millTaxId} onChange={(e) => setMillTaxId(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm font-mono-num" />
                </div>
              </div>
              <div className="flex justify-end pt-2 border-t border-stone-100">
                {canWriteGeneral ? (
                  <button disabled={saving} onClick={() => void handleSaveSettings()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer">
                    {saving ? <Spinner /> : <Save className="h-4 w-4" />}
                    บันทึกข้อมูลโรงสี
                  </button>
                ) : (
                  <span className="text-xs font-medium text-stone-500">
                    โหมดดูข้อมูลบนเว็บ (Read-Only) ไม่สามารถแก้ไขการตั้งค่าได้
                  </span>
                )}
              </div>
            </div>
          )}

          {section === "printing" && canGeneral && (
            <div className="rounded-2xl border border-stone-200 bg-white p-6 shadow-xs space-y-5">
              <div className="border-b border-stone-100 pb-3">
                <h2 className="text-base font-bold text-stone-900">เอกสาร การคำนวณ และการพิมพ์</h2>
                <p className="text-xs text-stone-500">
                  ตั้งค่ารูปแบบเลขที่เอกสาร โหมดปัดเศษ ขนาดกระดาษใบเสร็จ PDF และขนาดบัตรคิวรถ (58mm / 80mm)
                </p>
              </div>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div>
                  <label className="block text-xs font-semibold text-stone-600 mb-1">Prefix เลขที่รับซื้อ</label>
                  <input value={buyPrefix} onChange={(e) => setBuyPrefix(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm font-mono-num" />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-600 mb-1">Prefix เลขที่ขายออก</label>
                  <input value={sellPrefix} onChange={(e) => setSellPrefix(e.target.value)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm font-mono-num" />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-600 mb-1">การปัดเศษยอดคงเหลือ (ข้อ 17)</label>
                  <select value={roundingMode} onChange={(e) => setRoundingMode(e.target.value as RoundingMode)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm">
                    <option value="two_decimals">คำนวณละเอียด ทศนิยม 2 ตำแหน่ง</option>
                    <option value="whole_baht">ปัดเศษสตางค์เป็นจำนวนเต็มบาท</option>
                  </select>
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-600 mb-1">ขนาดกระดาษใบเสร็จ PDF เริ่มต้น</label>
                  <select value={paperSize} onChange={(e) => setPaperSize(e.target.value as PaperSize)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm">
                    <option value="a5_landscape">A5 แนวนอน (210 × 148 มม.)</option>
                    <option value="a4_half_duplicate">A4 แนวตั้ง (ต้นฉบับ + สำเนา)</option>
                    <option value="a4_full">A4 เต็มแผ่น (210 × 297 มม.)</option>
                  </select>
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-600 mb-1">ขนาดกระดาษบัตรคิวรถ (Thermal Printer)</label>
                  <select value={queueWidth} onChange={(e) => setQueueWidth(e.target.value as QueueSlipWidth)} className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm">
                    <option value="80mm">80 mm (เครื่องพิมพ์สลิปมาตรฐาน)</option>
                    <option value="58mm">58 mm (เครื่องพิมพ์สลิปขนาดเล็ก)</option>
                  </select>
                </div>
                <div className="flex items-center pt-5">
                  <label className="flex items-center gap-2.5 text-sm font-medium text-stone-800 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={autoOpenQueue}
                      onChange={(e) => setAutoOpenQueue(e.target.checked)}
                    />
                    เปิดหน้าต่างบัตรคิว PDF อัตโนมัติหลังชั่งเข้า (Step 1)
                  </label>
                </div>
              </div>

              <div className="border-t border-stone-200/80 pt-4 space-y-3">
                <div>
                  <h3 className="text-sm font-bold text-stone-900">
                    ชื่อผู้เซ็นบนใบเสร็จ (ระบบกรอกอัตโนมัติตามผู้ชั่งและผู้จ่ายเงิน)
                  </h3>
                  <p className="text-xs text-stone-500">
                    ค่าเริ่มต้น: ช่องผู้ชั่งจะใส่ชื่อพนักงานที่ชั่งเข้า-ออกอัตโนมัติ และช่องผู้จ่ายเงิน/ผู้รับเงินจะใส่ชื่อผู้ทำรายการหลังชำระเงินแล้ว (หากกรอกด้านล่างจะเป็นชื่อบังคับแทน)
                  </p>
                </div>
                <label className="flex items-center gap-2.5 rounded-xl border border-amber-200 bg-amber-50/60 px-3.5 py-2.5 text-xs font-semibold text-amber-950 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={allowManualSignerEdit}
                    onChange={(e) => setAllowManualSignerEdit(e.target.checked)}
                  />
                  อนุญาตให้พิมพ์แก้ไขชื่อผู้เซ็นเองได้ในหน้าพรีวิวใบเสร็จ PDF
                </label>
                <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      ชื่อผู้ชั่ง / พนักงาน (เว้นว่าง = อัตโนมัติ)
                    </label>
                    <input
                      value={sigWeigherName}
                      onChange={(e) => setSigWeigherName(e.target.value)}
                      placeholder="อัตโนมัติตามคนชั่ง"
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      ชื่อผู้จ่ายเงิน / ผู้รับเงิน (เว้นว่าง = อัตโนมัติหลังชำระ)
                    </label>
                    <input
                      value={sigPayerName}
                      onChange={(e) => setSigPayerName(e.target.value)}
                      placeholder="อัตโนมัติตามคนจ่าย/รับเงิน"
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      ชื่อผู้รับเงิน / คนขับรถ (ไม่บังคับ)
                    </label>
                    <input
                      value={sigReceiverName}
                      onChange={(e) => setSigReceiverName(e.target.value)}
                      placeholder="เว้นว่าง = เขียนด้วยมือ"
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
                    />
                  </div>
                </div>
              </div>
              <div className="flex justify-end pt-2 border-t border-stone-100">
                {canWriteGeneral ? (
                  <button disabled={saving} onClick={() => void handleSaveSettings()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer">
                    {saving ? <Spinner /> : <Save className="h-4 w-4" />}
                    บันทึกการตั้งค่าเอกสารและการพิมพ์
                  </button>
                ) : (
                  <span className="text-xs font-medium text-stone-500">
                    โหมดดูข้อมูลบนเว็บ (Read-Only) ไม่สามารถแก้ไขการตั้งค่าได้
                  </span>
                )}
              </div>
            </div>
          )}

          {section === "password" && (
            <div className="rounded-2xl border border-stone-200 bg-white p-6 shadow-xs max-w-md space-y-4">
              <div className="border-b border-stone-100 pb-3">
                <h2 className="text-base font-bold text-stone-900">เปลี่ยนรหัสผ่าน ({user.username})</h2>
                <p className="text-xs text-stone-500">รหัสผ่านถูกเข้ารหัสด้วย Argon2id</p>
              </div>
              <input type="password" value={curPw} onChange={(e) => setCurPw(e.target.value)} placeholder="รหัสผ่านเดิม" className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm" />
              <input type="password" value={newPw} onChange={(e) => setNewPw(e.target.value)} placeholder="รหัสผ่านใหม่ (อย่างน้อย 4 ตัวอักษร)" className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm" />
              <input type="password" value={confirmPw} onChange={(e) => setConfirmPw(e.target.value)} placeholder="ยืนยันรหัสผ่านใหม่" className="w-full rounded-xl border border-stone-300 px-3.5 py-2 text-sm" />
              <button disabled={saving} onClick={() => void handleChangePassword()} className="w-full inline-flex items-center justify-center gap-2 rounded-xl bg-amber-700 py-2.5 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer">
                {saving && <Spinner />}
                บันทึกรหัสผ่านใหม่
              </button>
            </div>
          )}

          {section === "audit" && canAudit && (
            <div className="space-y-3">
              <div>
                <h2 className="text-base font-bold text-stone-900">บันทึกประวัติการทำงาน (Audit Log)</h2>
                <p className="text-xs text-stone-500">ตรวจสอบการเข้าสู่ระบบ การออกบิล การยกเลิกบิล และการปรับสต็อกย้อนหลัง</p>
              </div>
              <DataTable data={auditLogs} columns={auditCols} rowKey={(l) => l.id} loading={loading} defaultPageSize={25} searchPlaceholder="ค้นหาผู้ใช้ การกระทำ หรือเลขที่เอกสาร..." />
            </div>
          )}

          {section === "errors" && canErrors && (
            <div className="space-y-3">
              <div>
                <h2 className="text-base font-bold text-stone-900">บันทึกข้อผิดพลาดของฐานข้อมูล (Error Log)</h2>
                <p className="text-xs text-stone-500">
                  เมื่อ Transaction ล้มเหลว ระบบจะ Rollback ข้อมูลกลับอัตโนมัติและบันทึกข้อผิดพลาดไว้ที่นี่รวมถึงไฟล์{" "}
                  <code className="font-mono">logs/error.log</code>
                </p>
              </div>
              <DataTable
                data={errorLogs}
                columns={errorCols}
                rowKey={(e) => e.id}
                loading={loading}
                defaultPageSize={25}
                searchPlaceholder="ค้นหาคำสั่ง ผู้ใช้ หรือข้อความข้อผิดพลาด..."
                emptyText="ยังไม่พบข้อผิดพลาดในระบบ (ฐานข้อมูลทำงานปกติ)"
              />
            </div>
          )}

          {section === "sync" && caps.isDesktop && canGeneral && syncStatus && onSyncStatusChange && (
            <OnlineSyncSettingsPanel
              syncStatus={syncStatus}
              onSyncStatusChange={onSyncStatusChange}
            />
          )}

          {section === "migration" && canGeneral && canBackup && onSyncStatusChange && (
            <MigrationWizardPanel
              onMigrationCompleted={(st) => {
                onSyncStatusChange(st);
                setSection("sync");
              }}
            />
          )}

          {section === "conflicts" && canConflicts && (
            <SyncConflictsPanel
              canResolve={canWriteGeneral}
              onResolved={() => {
                if (onSyncStatusChange) {
                  void api.getSyncStatus().then(onSyncStatusChange).catch(() => {});
                }
              }}
            />
          )}

          {section === "backup" && canBackup && (
            <div className="space-y-4">
              {isOnlineMode && (
                <div className="rounded-2xl border border-amber-300 bg-amber-50/80 p-4 text-xs text-amber-900 flex items-start gap-2.5">
                  <AlertTriangle className="h-4 w-4 text-amber-700 shrink-0 mt-0.5" />
                  <div>
                    <strong>โหมด Online Sync เปิดใช้งานอยู่:</strong> ระบบปิดการกู้คืนไฟล์ <code className="font-mono">.db</code> เก่าบนเครื่องเพื่อป้องกันข้อมูลเก่าทับข้อมูลล่าสุดบน Cloud หากต้องการสร้างฐานข้อมูลใหม่ให้ใช้ปุ่ม <strong>Re-sync จาก Cloud</strong> แทน
                  </div>
                </div>
              )}
              <div className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-base font-bold text-stone-900">สำรองและกู้คืนฐานข้อมูล SQLite</h2>
                  <p className="text-xs text-stone-500 mt-0.5">
                    โฟลเดอร์สำรอง: <code className="font-mono">{settings.backups_dir}</code>
                  </p>
                </div>
                <div className="flex gap-2">
                  <button disabled={saving} onClick={() => void handleCreateBackup()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer">
                    {saving ? <Spinner /> : <Database className="h-4 w-4" />}
                    สำรองข้อมูลทันที
                  </button>
                  {isOnlineMode ? (
                    <button disabled={saving} onClick={() => void handleResyncFromCloud()} className="inline-flex items-center gap-2 rounded-xl border border-amber-400 bg-amber-50 px-4 py-2 text-sm font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer">
                      <RefreshCw className="h-4 w-4" />
                      Re-sync จาก Cloud
                    </button>
                  ) : (
                    <button disabled={saving} onClick={() => void handleBrowseRestore()} className="inline-flex items-center gap-2 rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer">
                      <RotateCcw className="h-4 w-4" />
                      เลือกไฟล์ .db กู้คืน
                    </button>
                  )}
                </div>
              </div>
              <DataTable data={backups} columns={backupCols} rowKey={(b) => b.filename} loading={loading} searchPlaceholder="ค้นหาชื่อไฟล์สำรอง..." />
            </div>
          )}

          {section === "reset" && canReset && (
            <div className="space-y-4">
              {isOnlineMode && (
                <div className="rounded-2xl border border-red-200 bg-red-50 p-4 text-xs text-red-900 flex items-start gap-2.5">
                  <AlertTriangle className="h-4 w-4 text-red-700 shrink-0 mt-0.5" />
                  <div>
                    <strong>ไม่อนุญาตให้ล้างข้อมูลบนเครื่องขณะอยู่ในโหมด Online Sync:</strong> กรุณาสลับเป็นโหมดออฟไลน์ในหน้า <strong>ระบบ Online Sync</strong> ก่อน หรือดำเนินการผ่านผู้ดูแลระบบฝั่ง Cloud
                  </div>
                </div>
              )}
              <div className="rounded-2xl border border-amber-300 bg-amber-50/70 p-4 text-xs text-amber-900 flex items-start gap-2.5">
                <AlertTriangle className="h-4 w-4 text-amber-700 shrink-0 mt-0.5" />
                <div>
                  <strong>มาตรการความปลอดภัยก่อนคืนค่า:</strong> ทุกครั้งที่สั่งคืนค่า ระบบจะบังคับยืนยันรหัสผ่าน Admin และสร้างไฟล์สำรองข้อมูลชุดปัจจุบันเก็บไว้ในโฟลเดอร์{" "}
                  <code className="font-mono">backups/</code> อัตโนมัติก่อนเสมอ
                </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs flex flex-col justify-between space-y-4">
                  <div>
                    <h3 className="font-bold text-stone-900">1. ล้างเฉพาะรายการชั่งและสต็อก</h3>
                    <p className="text-xs text-stone-500 mt-1 leading-relaxed">
                      ลบประวัติใบเสร็จรับซื้อ/ขายออก, รถค้างชั่ง, รหัสคิว และยอดเคลื่อนไหวสต็อกทั้งหมด
                      แต่ <strong>เก็บข้อมูลโรงสี, สินค้า, บริษัท, โกดัง และผู้ใช้งานไว้ครบ</strong> (เหมาะสำหรับล้างข้อมูลหลังทดสอบใช้งาน)
                    </p>
                  </div>
                  <button
                    disabled={isOnlineMode}
                    onClick={() => {
                      setResetMode("transactions_only");
                      setResetPassword("");
                      setResetConfirmText("");
                    }}
                    className="w-full rounded-xl border border-amber-400 bg-amber-50 py-2 text-sm font-bold text-amber-900 hover:bg-amber-100 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                  >
                    ล้างเฉพาะรายการชั่งและสต็อก
                  </button>
                </div>

                <div className="rounded-2xl border border-red-200 bg-red-50/40 p-5 shadow-xs flex flex-col justify-between space-y-4">
                  <div>
                    <h3 className="font-bold text-red-800">2. คืนค่าโรงงานทั้งหมด (Factory Reset)</h3>
                    <p className="text-xs text-red-700/80 mt-1 leading-relaxed">
                      ล้างข้อมูล <strong>ทุกตาราง 100%</strong> รวมถึงการตั้งค่าโรงสี ผู้ใช้งาน สินค้า บริษัท โกดัง และประวัติทั้งหมด
                      จากนั้นโปรแกรมจะพากลับไปเริ่มหน้า <strong>ตั้งค่าเริ่มต้นครั้งแรก (Setup Wizard)</strong> ใหม่ทันที
                    </p>
                  </div>
                  <button
                    disabled={isOnlineMode}
                    onClick={() => {
                      setResetMode("factory_reset");
                      setResetPassword("");
                      setResetConfirmText("");
                    }}
                    className="w-full rounded-xl bg-red-600 py-2 text-sm font-bold text-white hover:bg-red-700 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                  >
                    คืนค่าโรงงานทั้งหมด (100%)
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>

      <Modal
        open={resetMode !== null}
        onClose={() => setResetMode(null)}
        onSubmit={() => {
          if (!saving) void handleExecuteReset();
        }}
        title={
          resetMode === "factory_reset"
            ? "ยืนยันการคืนค่าโรงงานทั้งหมด (Factory Reset)"
            : "ยืนยันการล้างรายการชั่งและสต็อก"
        }
        subtitle="ระบบจะสำรองฐานข้อมูลปัจจุบันไว้ให้อัตโนมัติก่อนดำเนินการ"
        footer={
          <>
            <button onClick={() => setResetMode(null)} className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer">ยกเลิก</button>
            <button
              disabled={saving}
              onClick={() => void handleExecuteReset()}
              className="inline-flex items-center gap-2 rounded-xl bg-red-600 px-5 py-2 text-sm font-bold text-white hover:bg-red-700 cursor-pointer"
            >
              {saving && <Spinner />}
              ยืนยันการล้างข้อมูล
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div>
            <label className="block text-xs font-semibold text-stone-700 mb-1">
              รหัสผ่านผู้ดูแลระบบ ({user.username}) *
            </label>
            <input
              type="password"
              value={resetPassword}
              onChange={(e) => setResetPassword(e.target.value)}
              placeholder="กรอกรหัสผ่าน Admin เพื่อยืนยันตัวตน"
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
            />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-700 mb-1">
              พิมพ์คำว่า <code className="font-mono font-bold text-red-700">RESET</code> เพื่อยืนยัน *
            </label>
            <input
              type="text"
              value={resetConfirmText}
              onChange={(e) => setResetConfirmText(e.target.value)}
              placeholder="RESET"
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num"
            />
          </div>
        </div>
      </Modal>
    </div>
  );
}
