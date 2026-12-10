import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Bug,
  Building2,
  Database,
  History,
  KeyRound,
  Printer,
  RotateCcw,
  Save,
  Shield,
  Trash2,
  UserPlus,
  Users,
} from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/api";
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
  UserInfo,
} from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Loading";

interface Props {
  user: SessionUser;
  settings: AppSettings;
  onSettingsUpdated: (s: AppSettings) => void;
  onUserUpdated: (u: SessionUser) => void;
  onFactoryReset: () => void;
}

type SettingsSection =
  | "mill"
  | "printing"
  | "password"
  | "users"
  | "audit"
  | "errors"
  | "backup"
  | "reset";

export function SettingsPage({
  user,
  settings,
  onSettingsUpdated,
  onUserUpdated,
  onFactoryReset,
}: Props) {
  const isAdmin = user.role === "admin";
  const [section, setSection] = useState<SettingsSection>(isAdmin ? "mill" : "password");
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

  const [users, setUsers] = useState<UserInfo[]>([]);
  const [showUserModal, setShowUserModal] = useState(false);
  const [newUsername, setNewUsername] = useState("");
  const [newFullName, setNewFullName] = useState("");
  const [newUserPw, setNewUserPw] = useState("");
  const [newUserRole, setNewUserRole] = useState<"operator" | "admin">("operator");

  const [auditLogs, setAuditLogs] = useState<AuditLogEntry[]>([]);
  const [errorLogs, setErrorLogs] = useState<ErrorLogEntry[]>([]);
  const [backups, setBackups] = useState<BackupFileInfo[]>([]);

  const [resetMode, setResetMode] = useState<"transactions_only" | "factory_reset" | null>(null);
  const [resetPassword, setResetPassword] = useState("");
  const [resetConfirmText, setResetConfirmText] = useState("");

  const loadAdminSection = async (sec: SettingsSection) => {
    if (!isAdmin) return;
    if (sec !== "users" && sec !== "audit" && sec !== "errors" && sec !== "backup") return;
    setLoading(true);
    try {
      if (sec === "users") setUsers(await api.listUsers());
      else if (sec === "audit") setAuditLogs(await api.listAuditLogs(300));
      else if (sec === "errors") setErrorLogs(await api.listErrorLogs(300));
      else if (sec === "backup") setBackups(await api.listBackups());
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadAdminSection(section);
  }, [section]);

  const handleSaveSettings = async () => {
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

  const handleCreateUser = async () => {
    setSaving(true);
    try {
      await api.createUser({
        username: newUsername,
        password: newUserPw,
        full_name: newFullName,
        role: newUserRole,
      });
      setNewUsername("");
      setNewFullName("");
      setNewUserPw("");
      setShowUserModal(false);
      void swal.toastSuccess("สร้างบัญชีผู้ใช้งานเรียบร้อย");
      setUsers(await api.listUsers());
    } catch (err) {
      void swal.alertError("สร้างผู้ใช้ไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleToggleUser = async (u: UserInfo) => {
    const ok = await swal.confirm({
      title: u.is_active ? `ระงับบัญชี ${u.username}?` : `เปิดใช้งานบัญชี ${u.username}?`,
      text: u.is_active
        ? "ผู้ใช้นี้จะไม่สามารถเข้าสู่ระบบได้จนกว่าจะเปิดใช้งานอีกครั้ง"
        : "ผู้ใช้นี้จะสามารถกลับมาเข้าสู่ระบบได้ตามปกติ",
      danger: u.is_active,
    });
    if (!ok) return;
    try {
      await api.updateUserStatus(u.id, !u.is_active);
      void swal.toastSuccess("อัปเดตสถานะผู้ใช้แล้ว");
      setUsers(await api.listUsers());
    } catch (err) {
      void swal.alertError("ไม่สามารถอัปเดตสถานะได้", String(err));
    }
  };

  const handleCreateBackup = async () => {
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
      void swal.alertSuccess("กู้คืนฐานข้อมูลสำเร็จ", `สำรองชุดเดิมไว้ที่ ${safetyName}`);
    } catch (err) {
      void swal.alertError("กู้คืนฐานข้อมูลไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleBrowseRestore = async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "SQLite Database", extensions: ["db"] }],
    });
    if (typeof selected === "string" && selected) {
      await handleRestoreBackup(selected);
    }
  };

  const handleExecuteReset = async () => {
    if (!resetMode) return;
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

  const userCols: ColumnDef<UserInfo>[] = [
    { key: "username", header: "ชื่อผู้ใช้", sortable: true, render: (u) => <span className="font-mono-num font-bold">{u.username}</span> },
    { key: "full_name", header: "ชื่อ-นามสกุล", sortable: true, render: (u) => <span className="font-medium">{u.full_name}</span> },
    {
      key: "role",
      header: "สิทธิ์",
      sortable: true,
      render: (u) => (
        <span className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-semibold ${u.role === "admin" ? "bg-amber-100 text-amber-900" : "bg-stone-100 text-stone-700"}`}>
          <Shield className="h-3 w-3" />
          {u.role === "admin" ? "Admin" : "Operator"}
        </span>
      ),
    },
    {
      key: "is_active",
      header: "สถานะ",
      sortable: true,
      render: (u) => (
        <span className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${u.is_active ? "bg-emerald-100 text-emerald-800" : "bg-red-100 text-red-700"}`}>
          {u.is_active ? "ใช้งานปกติ" : "ระงับแล้ว"}
        </span>
      ),
    },
    {
      key: "actions",
      header: "จัดการ",
      align: "right",
      render: (u) =>
        u.id !== user.id ? (
          <button
            onClick={() => void handleToggleUser(u)}
            className="rounded-xl border border-stone-200 px-3 py-1 text-xs font-semibold hover:bg-stone-100 cursor-pointer"
          >
            {u.is_active ? "ระงับสิทธิ์" : "เปิดใช้งาน"}
          </button>
        ) : null,
    },
  ];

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
      render: (b) => (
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
    items: { id: SettingsSection; label: string; icon: typeof Building2; adminOnly?: boolean; danger?: boolean }[];
  }[] = [
    {
      group: "ทั่วไปและเอกสาร",
      items: [
        { id: "mill", label: "ข้อมูลโรงสีข้าว", icon: Building2, adminOnly: true },
        { id: "printing", label: "เอกสารและการพิมพ์", icon: Printer, adminOnly: true },
      ],
    },
    {
      group: "บัญชีและความปลอดภัย",
      items: [
        { id: "password", label: "เปลี่ยนรหัสผ่าน", icon: KeyRound },
        { id: "users", label: "ผู้ใช้งานและสิทธิ์", icon: Users, adminOnly: true },
        { id: "audit", label: "บันทึก Audit Log", icon: History, adminOnly: true },
        { id: "errors", label: "บันทึกข้อผิดพลาด (Error Log)", icon: Bug, adminOnly: true },
      ],
    },
    {
      group: "ฐานข้อมูลและระบบ",
      items: [
        { id: "backup", label: "สำรองและกู้คืนข้อมูล", icon: Database, adminOnly: true },
        { id: "reset", label: "คืนค่าเริ่มต้นระบบ", icon: Trash2, adminOnly: true, danger: true },
      ],
    },
  ];

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-2xl font-bold text-stone-900">การตั้งค่าระบบ</h1>
        <p className="text-sm text-stone-500">
          จัดการข้อมูลโรงสี การพิมพ์ใบเสร็จ/บัตรคิว ความปลอดภัย การสำรองข้อมูล และการคืนค่าระบบ
        </p>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
        <div className="lg:col-span-3 rounded-2xl border border-stone-200/90 bg-white p-3 shadow-xs space-y-4">
          {menuGroups.map((g) => {
            const visibleItems = g.items.filter((i) => !i.adminOnly || isAdmin);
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
          {section === "mill" && isAdmin && (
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
                <button disabled={saving} onClick={() => void handleSaveSettings()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer">
                  {saving ? <Spinner /> : <Save className="h-4 w-4" />}
                  บันทึกข้อมูลโรงสี
                </button>
              </div>
            </div>
          )}

          {section === "printing" && isAdmin && (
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
                <button disabled={saving} onClick={() => void handleSaveSettings()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer">
                  {saving ? <Spinner /> : <Save className="h-4 w-4" />}
                  บันทึกการตั้งค่าเอกสารและการพิมพ์
                </button>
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

          {section === "users" && isAdmin && (
            <div className="space-y-3">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="text-base font-bold text-stone-900">ผู้ใช้งานและสิทธิ์การเข้าถึง</h2>
                  <p className="text-xs text-stone-500">แยกสิทธิ์ Admin และ Operator (พนักงานชั่ง)</p>
                </div>
                <button onClick={() => setShowUserModal(true)} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer">
                  <UserPlus className="h-4 w-4" />
                  เพิ่มผู้ใช้งาน
                </button>
              </div>
              <DataTable data={users} columns={userCols} rowKey={(u) => u.id} loading={loading} searchPlaceholder="ค้นหาชื่อผู้ใช้หรือชื่อ-นามสกุล..." />
            </div>
          )}

          {section === "audit" && isAdmin && (
            <div className="space-y-3">
              <div>
                <h2 className="text-base font-bold text-stone-900">บันทึกประวัติการทำงาน (Audit Log)</h2>
                <p className="text-xs text-stone-500">ตรวจสอบการเข้าสู่ระบบ การออกบิล การยกเลิกบิล และการปรับสต็อกย้อนหลัง</p>
              </div>
              <DataTable data={auditLogs} columns={auditCols} rowKey={(l) => l.id} loading={loading} defaultPageSize={25} searchPlaceholder="ค้นหาผู้ใช้ การกระทำ หรือเลขที่เอกสาร..." />
            </div>
          )}

          {section === "errors" && isAdmin && (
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

          {section === "backup" && isAdmin && (
            <div className="space-y-4">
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
                  <button disabled={saving} onClick={() => void handleBrowseRestore()} className="inline-flex items-center gap-2 rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer">
                    <RotateCcw className="h-4 w-4" />
                    เลือกไฟล์ .db กู้คืน
                  </button>
                </div>
              </div>
              <DataTable data={backups} columns={backupCols} rowKey={(b) => b.filename} loading={loading} searchPlaceholder="ค้นหาชื่อไฟล์สำรอง..." />
            </div>
          )}

          {section === "reset" && isAdmin && (
            <div className="space-y-4">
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
                    onClick={() => {
                      setResetMode("transactions_only");
                      setResetPassword("");
                      setResetConfirmText("");
                    }}
                    className="w-full rounded-xl border border-amber-400 bg-amber-50 py-2 text-sm font-bold text-amber-900 hover:bg-amber-100 cursor-pointer"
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
                    onClick={() => {
                      setResetMode("factory_reset");
                      setResetPassword("");
                      setResetConfirmText("");
                    }}
                    className="w-full rounded-xl bg-red-600 py-2 text-sm font-bold text-white hover:bg-red-700 cursor-pointer"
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
        open={showUserModal}
        onClose={() => setShowUserModal(false)}
        onSubmit={() => {
          if (!saving) void handleCreateUser();
        }}
        title="เพิ่มบัญชีผู้ใช้งานใหม่"
        footer={
          <>
            <button onClick={() => setShowUserModal(false)} className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer">ยกเลิก</button>
            <button disabled={saving} onClick={() => void handleCreateUser()} className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white cursor-pointer">
              {saving && <Spinner />}
              สร้างผู้ใช้งาน
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <input value={newUsername} onChange={(e) => setNewUsername(e.target.value)} placeholder="ชื่อผู้ใช้ (ภาษาอังกฤษ)" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          <input value={newFullName} onChange={(e) => setNewFullName(e.target.value)} placeholder="ชื่อ-นามสกุล (แสดงบนใบเสร็จ)" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          <input type="password" value={newUserPw} onChange={(e) => setNewUserPw(e.target.value)} placeholder="รหัสผ่านเริ่มต้น (อย่างน้อย 4 ตัวอักษร)" className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm" />
          <select value={newUserRole} onChange={(e) => setNewUserRole(e.target.value as "operator" | "admin")} className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm">
            <option value="operator">พนักงานชั่งน้ำหนัก (Operator)</option>
            <option value="admin">ผู้ดูแลระบบ (Admin)</option>
          </select>
        </div>
      </Modal>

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
