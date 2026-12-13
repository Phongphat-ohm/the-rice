import { useState, type FormEvent } from "react";
import {
  AlertCircle,
  ArrowLeft,
  Building2,
  CheckCircle2,
  CloudDownload,
  HardDrive,
  Printer,
  ShieldCheck,
} from "lucide-react";
import { api } from "../lib/api";
import { swal } from "../lib/swal";
import type { PaperSize, QueueSlipWidth, RoundingMode, SessionUser } from "../types/models";
import { TitleBar } from "../components/TitleBar";
import { AppLogo } from "../components/AppLogo";
import { Spinner } from "../components/Loading";

interface Props {
  onSetupCompleted: (user: SessionUser) => void;
}

type SetupMode = "offline" | "online" | null;

const INPUT_CLASS =
  "w-full rounded-xl border border-stone-300 bg-white px-3.5 py-2.5 text-sm text-stone-900 placeholder:text-stone-500 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25 disabled:bg-stone-100 disabled:text-stone-500 disabled:cursor-not-allowed";

export function SetupWizardPage({ onSetupCompleted }: Props) {
  const [setupMode, setSetupMode] = useState<SetupMode>(null);
  const [step, setStep] = useState<1 | 2 | 3>(1);
  const [saving, setSaving] = useState(false);

  // Offline setup fields
  const [millName, setMillName] = useState("");
  const [millAddress, setMillAddress] = useState("");
  const [millPhone, setMillPhone] = useState("");
  const [millTaxId, setMillTaxId] = useState("");

  const [adminUsername, setAdminUsername] = useState("");
  const [adminFullName, setAdminFullName] = useState("");
  const [adminPassword, setAdminPassword] = useState("");
  const [adminConfirmPw, setAdminConfirmPw] = useState("");

  const [buyPrefix, setBuyPrefix] = useState("BUY");
  const [sellPrefix, setSellPrefix] = useState("SELL");
  const [roundingMode, setRoundingMode] = useState<RoundingMode>("two_decimals");
  const [paperSize, setPaperSize] = useState<PaperSize>("a5_landscape");
  const [queueWidth, setQueueWidth] = useState<QueueSlipWidth>("80mm");
  const [whCode, setWhCode] = useState("WH01");
  const [whName, setWhName] = useState("โกดัง 1 (คลังหลัก)");
  const [whLocation, setWhLocation] = useState("");
  const [whCap, setWhCap] = useState("500");
  const [includeStarterProducts, setIncludeStarterProducts] = useState(false);

  // Online setup fields
  const [serverUrl, setServerUrl] = useState("");
  const [stationCode, setStationCode] = useState("");
  const [deviceName, setDeviceName] = useState("");
  const [cloudUsername, setCloudUsername] = useState("");
  const [cloudPassword, setCloudPassword] = useState("");
  const [onlineError, setOnlineError] = useState<string | null>(null);

  const validateStep1 = () => {
    if (!millName.trim()) {
      void swal.toastError("กรุณากรอกชื่อโรงสี");
      return false;
    }
    return true;
  };

  const validateStep2 = () => {
    if (adminUsername.trim().length < 3) {
      void swal.toastError("ชื่อผู้ใช้ Admin ต้องมีอย่างน้อย 3 ตัวอักษร");
      return false;
    }
    if (!adminFullName.trim()) {
      void swal.toastError("กรุณากรอกชื่อ-นามสกุลผู้ดูแลระบบ");
      return false;
    }
    if (adminPassword.length < 4) {
      void swal.toastError("รหัสผ่านต้องมีอย่างน้อย 4 ตัวอักษร");
      return false;
    }
    if (adminPassword !== adminConfirmPw) {
      void swal.toastError("รหัสผ่านและการยืนยันรหัสผ่านไม่ตรงกัน");
      return false;
    }
    return true;
  };

  const handleFinishOffline = async () => {
    if (saving) return;
    if (!whCode.trim() || !whName.trim()) {
      void swal.toastError("กรุณากรอกรหัสและชื่อโกดังหลักแห่งแรก");
      return;
    }
    setSaving(true);
    try {
      const user = await api.completeInitialSetup({
        mill_name: millName,
        mill_address: millAddress,
        mill_phone: millPhone,
        mill_tax_id: millTaxId,
        admin_username: adminUsername,
        admin_full_name: adminFullName,
        admin_password: adminPassword,
        buy_prefix: buyPrefix,
        sell_prefix: sellPrefix,
        rounding_mode: roundingMode,
        default_paper_size: paperSize,
        queue_slip_width: queueWidth,
        warehouse_code: whCode,
        warehouse_name: whName,
        warehouse_location: whLocation,
        warehouse_capacity_tons: parseFloat(whCap) || 0,
        include_starter_products: includeStarterProducts,
      });

      await swal.alertSuccess(
        "ตั้งค่าระบบเริ่มต้นสำเร็จ",
        `ยินดีต้อนรับสู่ ${millName.trim()} ระบบพร้อมใช้งานแล้ว`
      );
      onSetupCompleted(user);
    } catch (err) {
      void swal.alertError("ไม่สามารถบันทึกการตั้งค่าเริ่มต้นได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleFinishOnline = async (e: FormEvent) => {
    e.preventDefault();
    if (saving) return;
    setOnlineError(null);

    const trimmedUrl = serverUrl.trim();
    const trimmedStation = stationCode.trim().toUpperCase();
    const trimmedUser = cloudUsername.trim();

    if (!trimmedUrl.startsWith("http://") && !trimmedUrl.startsWith("https://")) {
      setOnlineError("ที่อยู่เซิร์ฟเวอร์ต้องขึ้นต้นด้วย http:// หรือ https://");
      return;
    }
    if (!/^[A-Z0-9]{1,8}$/.test(trimmedStation)) {
      setOnlineError("รหัสสถานีต้องเป็นตัวอักษรภาษาอังกฤษหรือตัวเลข 1-8 ตัวอักษร เช่น S1, S2");
      return;
    }
    if (!trimmedUser || !cloudPassword) {
      setOnlineError("กรุณากรอกชื่อผู้ใช้และรหัสผ่านของเซิร์ฟเวอร์");
      return;
    }

    setSaving(true);
    try {
      const result = await api.completeOnlineInitialSetup({
        server_url: trimmedUrl,
        station_code: trimmedStation,
        device_name: deviceName.trim() || `Station ${trimmedStation}`,
        username: trimmedUser,
        password: cloudPassword,
      });

      const detail = result.sync_warning
        ? `ดึงการตั้งค่าของ ${result.mill_name} (สถานี ${result.station_code}) สำเร็จแล้ว แต่การดึงรายการย้อนหลังยังมีข้อขัดข้องชั่วคราว ระบบจะซิงค์ให้อัตโนมัติ`
        : `ดึงการตั้งค่าของ ${result.mill_name} (สถานี ${result.station_code}) และข้อมูล ${result.pulled_events.toLocaleString("th-TH")} รายการเรียบร้อยแล้ว`;

      await swal.alertSuccess("เชื่อมต่อและดึงข้อมูลสำเร็จ", detail);
      onSetupCompleted(result.user);
    } catch (err) {
      const message = String(err);
      setOnlineError(message);
      void swal.toastError(message);
    } finally {
      setSaving(false);
    }
  };

  const headerSubtitle =
    setupMode === null
      ? "เลือกรูปแบบการทำงานของเครื่องนี้ก่อนเริ่มตั้งค่าระบบ"
      : setupMode === "online"
      ? "เชื่อมต่อกับเซิร์ฟเวอร์กลางเพื่อดึงการตั้งค่าโรงสีและข้อมูลทั้งหมดมาใช้งานทันที"
      : "กำหนดข้อมูลโรงสี บัญชีผู้ดูแลระบบ การพิมพ์ และโกดังแรกสำหรับเครื่องนี้";

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-[#f7f6f3] text-stone-900">
      <TitleBar />

      <main className="flex flex-1 items-center justify-center overflow-y-auto bg-[#f2efe8] p-4 sm:p-6">
        <div className="w-full max-w-2xl rounded-2xl border border-stone-200 bg-white shadow-lg overflow-hidden">
          <header className="border-b border-stone-200 bg-stone-50 px-6 py-5 sm:px-8 sm:py-6">
            <div className="flex items-center gap-3.5">
              <AppLogo size={44} className="shrink-0" />
              <div className="min-w-0">
                <h1 className="text-xl font-bold text-stone-900">
                  ตั้งค่าเริ่มต้นใช้งานครั้งแรก
                </h1>
                <p className="mt-0.5 text-xs text-stone-600">{headerSubtitle}</p>
              </div>
            </div>

            {setupMode === "offline" && (
              <div className="mt-5 grid grid-cols-1 gap-2 sm:grid-cols-3" aria-label="ขั้นตอนการตั้งค่า">
                {[
                  { num: 1, label: "ข้อมูลโรงสี", icon: Building2 },
                  { num: 2, label: "บัญชีผู้ดูแลระบบ", icon: ShieldCheck },
                  { num: 3, label: "การพิมพ์และคลังแรก", icon: Printer },
                ].map((s) => {
                  const Icon = s.icon;
                  const active = step === s.num;
                  const done = step > s.num;
                  return (
                    <div
                      key={s.num}
                      aria-current={active ? "step" : undefined}
                      className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-semibold ${
                        active
                          ? "border-amber-600 bg-amber-50 text-amber-950"
                          : done
                          ? "border-emerald-300 bg-emerald-50 text-emerald-900"
                          : "border-stone-200 bg-white text-stone-600"
                      }`}
                    >
                      <Icon aria-hidden="true" className="h-4 w-4 shrink-0" />
                      <span>
                        {s.num}. {s.label}
                      </span>
                    </div>
                  );
                })}
              </div>
            )}
          </header>

          {/* Step 0: Mode Selection */}
          {setupMode === null && (
            <div className="p-6 sm:p-8 space-y-5">
              <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                <button
                  type="button"
                  onClick={() => {
                    setSetupMode("offline");
                    setStep(1);
                  }}
                  className="group flex flex-col justify-between rounded-2xl border-2 border-stone-200 bg-white p-5 text-left transition hover:border-amber-700 hover:bg-amber-50/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700 focus-visible:ring-offset-2 cursor-pointer"
                >
                  <div>
                    <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-stone-200 bg-stone-100 text-stone-800 group-hover:border-amber-300 group-hover:bg-amber-100 group-hover:text-amber-900">
                      <HardDrive aria-hidden="true" className="h-5 w-5" />
                    </div>
                    <h2 className="mt-4 text-base font-bold text-stone-900">
                      ใช้งานแบบออฟไลน์ (Offline)
                    </h2>
                    <p className="mt-1.5 text-xs leading-relaxed text-stone-600">
                      เก็บฐานข้อมูลไว้ในเครื่องนี้เครื่องเดียว ไม่ต้องต่ออินเทอร์เน็ต เหมาะสำหรับโรงสีที่ใช้งานเครื่องชั่งเดียว หรือต้องการตั้งค่าโรงสีใหม่ตั้งแต่ต้น
                    </p>
                  </div>
                  <div className="mt-5 border-t border-stone-100 pt-3 text-xs font-bold text-amber-800">
                    ตั้งค่าข้อมูลโรงสีใหม่บนเครื่องนี้
                  </div>
                </button>

                <button
                  type="button"
                  onClick={() => {
                    setOnlineError(null);
                    setSetupMode("online");
                  }}
                  className="group flex flex-col justify-between rounded-2xl border-2 border-stone-200 bg-white p-5 text-left transition hover:border-emerald-700 hover:bg-emerald-50/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-emerald-700 focus-visible:ring-offset-2 cursor-pointer"
                >
                  <div>
                    <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-stone-200 bg-stone-100 text-stone-800 group-hover:border-emerald-300 group-hover:bg-emerald-100 group-hover:text-emerald-900">
                      <CloudDownload aria-hidden="true" className="h-5 w-5" />
                    </div>
                    <h2 className="mt-4 text-base font-bold text-stone-900">
                      เชื่อมต่อแบบออนไลน์ (Online Sync)
                    </h2>
                    <p className="mt-1.5 text-xs leading-relaxed text-stone-600">
                      เชื่อมต่อกับเซิร์ฟเวอร์กลาง (Cloud Server) ที่มีอยู่แล้ว ระบบจะดึงการตั้งค่าโรงสี คลังสินค้า สินค้า คู่ค้า และรายการทั้งหมดมาให้พร้อมใช้งานทันที
                    </p>
                  </div>
                  <div className="mt-5 border-t border-stone-100 pt-3 text-xs font-bold text-emerald-800">
                    เชื่อมต่อและดึงข้อมูลจากเซิร์ฟเวอร์
                  </div>
                </button>
              </div>

              <p className="text-xs text-stone-600">
                หมายเหตุ: หากเลือกใช้งานแบบออฟไลน์ในตอนนี้ สามารถอัปโหลดข้อมูลขึ้นเซิร์ฟเวอร์เพื่อเปลี่ยนเป็นโหมดออนไลน์ภายหลังได้ในหน้าตั้งค่าระบบ
              </p>
            </div>
          )}

          {/* Online Setup Flow */}
          {setupMode === "online" && (
            <form onSubmit={(e) => void handleFinishOnline(e)}>
              <div className="p-6 sm:p-8 space-y-4">
                {onlineError && (
                  <div
                    role="alert"
                    className="flex items-start gap-2.5 rounded-xl border border-red-300 bg-red-50 px-4 py-3 text-xs text-red-900"
                  >
                    <AlertCircle aria-hidden="true" className="mt-0.5 h-4 w-4 shrink-0 text-red-700" />
                    <div>
                      <div className="font-bold">ไม่สามารถเชื่อมต่อเซิร์ฟเวอร์ได้</div>
                      <div className="mt-0.5">{onlineError}</div>
                    </div>
                  </div>
                )}

                <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                  <div className="md:col-span-2">
                    <label
                      htmlFor="online-server-url"
                      className="mb-1 block text-xs font-semibold text-stone-700"
                    >
                      ที่อยู่เซิร์ฟเวอร์ (Server URL) *
                    </label>
                    <input
                      id="online-server-url"
                      type="url"
                      value={serverUrl}
                      onChange={(e) => setServerUrl(e.target.value)}
                      placeholder="https://api.example.com หรือ http://127.0.0.1:8080"
                      disabled={saving}
                      required
                      autoFocus
                      className={`${INPUT_CLASS} font-mono-num`}
                    />
                  </div>

                  <div>
                    <label
                      htmlFor="online-station-code"
                      className="mb-1 block text-xs font-semibold text-stone-700"
                    >
                      รหัสสถานี (Station Code) *
                    </label>
                    <input
                      id="online-station-code"
                      type="text"
                      maxLength={8}
                      value={stationCode}
                      onChange={(e) => setStationCode(e.target.value.toUpperCase())}
                      placeholder="เช่น S1, S2"
                      disabled={saving}
                      required
                      className={`${INPUT_CLASS} font-mono-num uppercase`}
                    />
                    <p className="mt-1 text-[11px] text-stone-600">
                      ตัวอักษรภาษาอังกฤษหรือตัวเลข 1-8 ตัว ใช้แยกเลขใบชั่งของแต่ละเครื่อง
                    </p>
                  </div>

                  <div>
                    <label
                      htmlFor="online-device-name"
                      className="mb-1 block text-xs font-semibold text-stone-700"
                    >
                      ชื่อเครื่อง / จุดชั่ง (ไม่บังคับ)
                    </label>
                    <input
                      id="online-device-name"
                      type="text"
                      value={deviceName}
                      onChange={(e) => setDeviceName(e.target.value)}
                      placeholder="เช่น เครื่องชั่งขาเข้า 1"
                      disabled={saving}
                      className={INPUT_CLASS}
                    />
                  </div>

                  <div>
                    <label
                      htmlFor="online-username"
                      className="mb-1 block text-xs font-semibold text-stone-700"
                    >
                      ชื่อผู้ใช้ผู้ดูแลระบบ (Cloud Admin) *
                    </label>
                    <input
                      id="online-username"
                      type="text"
                      value={cloudUsername}
                      onChange={(e) => setCloudUsername(e.target.value)}
                      placeholder="admin"
                      disabled={saving}
                      required
                      className={`${INPUT_CLASS} font-mono-num`}
                    />
                  </div>

                  <div>
                    <label
                      htmlFor="online-password"
                      className="mb-1 block text-xs font-semibold text-stone-700"
                    >
                      รหัสผ่าน *
                    </label>
                    <input
                      id="online-password"
                      type="password"
                      value={cloudPassword}
                      onChange={(e) => setCloudPassword(e.target.value)}
                      placeholder="รหัสผ่านบัญชีบนเซิร์ฟเวอร์"
                      disabled={saving}
                      required
                      className={INPUT_CLASS}
                    />
                  </div>
                </div>

                {saving && (
                  <div
                    role="status"
                    aria-live="polite"
                    className="flex items-center gap-2.5 rounded-xl border border-amber-300 bg-amber-50 px-4 py-3 text-xs font-semibold text-amber-950"
                  >
                    <Spinner />
                    <span>กำลังตรวจสอบสิทธิ์ ลงทะเบียนเครื่อง และดึงการตั้งค่าจากเซิร์ฟเวอร์...</span>
                  </div>
                )}
              </div>

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-stone-200 bg-stone-50 px-6 py-4 sm:px-8">
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => {
                    setOnlineError(null);
                    setSetupMode(null);
                  }}
                  className="inline-flex min-h-[44px] items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                >
                  <ArrowLeft aria-hidden="true" className="h-4 w-4" />
                  ย้อนกลับไปเลือกโหมด
                </button>

                <button
                  type="submit"
                  disabled={saving}
                  className="inline-flex min-h-[44px] items-center gap-2 rounded-xl bg-emerald-700 px-5 py-2.5 text-sm font-bold text-white hover:bg-emerald-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-emerald-700 focus-visible:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                >
                  {saving ? <Spinner /> : <CloudDownload aria-hidden="true" className="h-4 w-4" />}
                  {saving ? "กำลังดึงข้อมูล..." : "เชื่อมต่อและดึงข้อมูลจากเซิร์ฟเวอร์"}
                </button>
              </div>
            </form>
          )}

          {/* Offline Setup Flow (3 Steps) */}
          {setupMode === "offline" && (
            <>
              <div className="p-6 sm:p-8 space-y-4">
                {step === 1 && (
                  <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                    <div className="md:col-span-2">
                      <label
                        htmlFor="setup-mill-name"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        ชื่อโรงสีข้าว (จะแสดงบนหัวใบเสร็จและบัตรคิว) *
                      </label>
                      <input
                        id="setup-mill-name"
                        value={millName}
                        onChange={(e) => setMillName(e.target.value)}
                        placeholder="เช่น โรงสีข้าวทรัพย์เจริญ จำกัด"
                        autoFocus
                        className={INPUT_CLASS}
                      />
                    </div>
                    <div className="md:col-span-2">
                      <label
                        htmlFor="setup-mill-address"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        ที่อยู่โรงสี
                      </label>
                      <input
                        id="setup-mill-address"
                        value={millAddress}
                        onChange={(e) => setMillAddress(e.target.value)}
                        placeholder="บ้านเลขที่ หมู่ ตำบล อำเภอ จังหวัด รหัสไปรษณีย์"
                        className={INPUT_CLASS}
                      />
                    </div>
                    <div>
                      <label
                        htmlFor="setup-mill-phone"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        เบอร์โทรศัพท์
                      </label>
                      <input
                        id="setup-mill-phone"
                        value={millPhone}
                        onChange={(e) => setMillPhone(e.target.value)}
                        placeholder="เช่น 044-123-456"
                        className={INPUT_CLASS}
                      />
                    </div>
                    <div>
                      <label
                        htmlFor="setup-mill-tax-id"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        เลขประจำตัวผู้เสียภาษี (ถ้ามี)
                      </label>
                      <input
                        id="setup-mill-tax-id"
                        value={millTaxId}
                        onChange={(e) => setMillTaxId(e.target.value)}
                        placeholder="13 หลัก"
                        className={`${INPUT_CLASS} font-mono-num`}
                      />
                    </div>
                  </div>
                )}

                {step === 2 && (
                  <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                    <div>
                      <label
                        htmlFor="setup-admin-username"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        ชื่อผู้ใช้งาน (Admin Username) *
                      </label>
                      <input
                        id="setup-admin-username"
                        value={adminUsername}
                        onChange={(e) => setAdminUsername(e.target.value)}
                        placeholder="admin"
                        autoFocus
                        className={`${INPUT_CLASS} font-mono-num`}
                      />
                    </div>
                    <div>
                      <label
                        htmlFor="setup-admin-fullname"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        ชื่อ-นามสกุลผู้ดูแลระบบ *
                      </label>
                      <input
                        id="setup-admin-fullname"
                        value={adminFullName}
                        onChange={(e) => setAdminFullName(e.target.value)}
                        placeholder="กรอกชื่อ-นามสกุลผู้ดูแลระบบ"
                        className={INPUT_CLASS}
                      />
                    </div>
                    <div>
                      <label
                        htmlFor="setup-admin-password"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        รหัสผ่าน * (อย่างน้อย 4 ตัวอักษร)
                      </label>
                      <input
                        id="setup-admin-password"
                        type="password"
                        value={adminPassword}
                        onChange={(e) => setAdminPassword(e.target.value)}
                        placeholder="ตั้งรหัสผ่านสำหรับ Admin"
                        className={INPUT_CLASS}
                      />
                    </div>
                    <div>
                      <label
                        htmlFor="setup-admin-confirm"
                        className="mb-1 block text-xs font-semibold text-stone-700"
                      >
                        ยืนยันรหัสผ่าน *
                      </label>
                      <input
                        id="setup-admin-confirm"
                        type="password"
                        value={adminConfirmPw}
                        onChange={(e) => setAdminConfirmPw(e.target.value)}
                        placeholder="กรอกรหัสผ่านอีกครั้ง"
                        className={INPUT_CLASS}
                      />
                    </div>
                  </div>
                )}

                {step === 3 && (
                  <div className="space-y-4">
                    <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
                      <div>
                        <label
                          htmlFor="setup-buy-prefix"
                          className="mb-1 block text-xs font-semibold text-stone-700"
                        >
                          Prefix รับซื้อ
                        </label>
                        <input
                          id="setup-buy-prefix"
                          value={buyPrefix}
                          onChange={(e) => setBuyPrefix(e.target.value)}
                          className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm font-mono-num text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25"
                        />
                      </div>
                      <div>
                        <label
                          htmlFor="setup-sell-prefix"
                          className="mb-1 block text-xs font-semibold text-stone-700"
                        >
                          Prefix ขายออก
                        </label>
                        <input
                          id="setup-sell-prefix"
                          value={sellPrefix}
                          onChange={(e) => setSellPrefix(e.target.value)}
                          className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm font-mono-num text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25"
                        />
                      </div>
                      <div>
                        <label
                          htmlFor="setup-paper-size"
                          className="mb-1 block text-xs font-semibold text-stone-700"
                        >
                          ขนาดใบเสร็จ PDF
                        </label>
                        <select
                          id="setup-paper-size"
                          value={paperSize}
                          onChange={(e) => setPaperSize(e.target.value as PaperSize)}
                          className="w-full rounded-xl border border-stone-300 bg-white px-2.5 py-2 text-xs text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25 cursor-pointer"
                        >
                          <option value="a5_landscape">A5 แนวนอน</option>
                          <option value="a4_half_duplicate">A4 ต้นฉบับ+สำเนา</option>
                          <option value="a4_full">A4 เต็มแผ่น</option>
                        </select>
                      </div>
                      <div>
                        <label
                          htmlFor="setup-queue-width"
                          className="mb-1 block text-xs font-semibold text-stone-700"
                        >
                          ขนาดบัตรคิว
                        </label>
                        <select
                          id="setup-queue-width"
                          value={queueWidth}
                          onChange={(e) => setQueueWidth(e.target.value as QueueSlipWidth)}
                          className="w-full rounded-xl border border-stone-300 bg-white px-2.5 py-2 text-xs text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25 cursor-pointer"
                        >
                          <option value="80mm">80 mm (มาตรฐาน)</option>
                          <option value="58mm">58 mm (สลิปเล็ก)</option>
                        </select>
                      </div>
                    </div>

                    <div className="rounded-2xl border border-stone-200 bg-stone-50 p-4 space-y-3">
                      <div className="text-xs font-bold text-stone-800">สร้างโกดังหลักแห่งแรก *</div>
                      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                        <div>
                          <label htmlFor="setup-wh-code" className="mb-1 block text-[11px] font-semibold text-stone-700">
                            รหัสโกดัง *
                          </label>
                          <input
                            id="setup-wh-code"
                            value={whCode}
                            onChange={(e) => setWhCode(e.target.value)}
                            placeholder="WH01"
                            className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm font-mono-num text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25"
                          />
                        </div>
                        <div className="md:col-span-2">
                          <label htmlFor="setup-wh-name" className="mb-1 block text-[11px] font-semibold text-stone-700">
                            ชื่อโกดัง *
                          </label>
                          <input
                            id="setup-wh-name"
                            value={whName}
                            onChange={(e) => setWhName(e.target.value)}
                            placeholder="โกดัง 1 (คลังหลัก)"
                            className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25"
                          />
                        </div>
                        <div className="md:col-span-2">
                          <label htmlFor="setup-wh-location" className="mb-1 block text-[11px] font-semibold text-stone-700">
                            ตำแหน่ง (ถ้ามี)
                          </label>
                          <input
                            id="setup-wh-location"
                            value={whLocation}
                            onChange={(e) => setWhLocation(e.target.value)}
                            placeholder="เช่น โซนด้านหลังลานตาก"
                            className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25"
                          />
                        </div>
                        <div>
                          <label htmlFor="setup-wh-cap" className="mb-1 block text-[11px] font-semibold text-stone-700">
                            ความจุ (ตัน)
                          </label>
                          <input
                            id="setup-wh-cap"
                            type="number"
                            value={whCap}
                            onChange={(e) => setWhCap(e.target.value)}
                            placeholder="500"
                            className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm font-mono-num text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25"
                          />
                        </div>
                      </div>
                    </div>

                    <div className="grid grid-cols-1 items-center gap-3 md:grid-cols-2">
                      <div>
                        <label
                          htmlFor="setup-rounding-mode"
                          className="mb-1 block text-xs font-semibold text-stone-700"
                        >
                          การปัดเศษยอดเงินคงเหลือ
                        </label>
                        <select
                          id="setup-rounding-mode"
                          value={roundingMode}
                          onChange={(e) => setRoundingMode(e.target.value as RoundingMode)}
                          className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm text-stone-900 focus-visible:border-amber-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700/25 cursor-pointer"
                        >
                          <option value="two_decimals">ทศนิยม 2 ตำแหน่ง</option>
                          <option value="whole_baht">ปัดเป็นจำนวนเต็มบาท</option>
                        </select>
                      </div>

                      <label className="flex items-start gap-2.5 rounded-xl border border-amber-300 bg-amber-50 p-3 text-xs cursor-pointer">
                        <input
                          type="checkbox"
                          checked={includeStarterProducts}
                          onChange={(e) => setIncludeStarterProducts(e.target.checked)}
                          className="mt-0.5 cursor-pointer"
                        />
                        <span>
                          <strong className="text-amber-950">สร้างรายการสินค้าพื้นฐานโรงสีข้าวให้ด้วย</strong>
                          <div className="text-stone-700">
                            (ข้าวเปลือกหอมมะลิ, ข้าวสาร, ปลายข้าว, รำ, แกลบ ผูกกับโกดังแรกอัตโนมัติ)
                          </div>
                        </span>
                      </label>
                    </div>
                  </div>
                )}
              </div>

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-stone-200 bg-stone-50 px-6 py-4 sm:px-8">
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => {
                    if (step === 1) {
                      setSetupMode(null);
                    } else {
                      setStep((s) => (s === 3 ? 2 : 1));
                    }
                  }}
                  className="inline-flex min-h-[44px] items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                >
                  <ArrowLeft aria-hidden="true" className="h-4 w-4" />
                  {step === 1 ? "ย้อนกลับไปเลือกโหมด" : "ย้อนกลับ"}
                </button>

                <div>
                  {step === 1 && (
                    <button
                      type="button"
                      onClick={() => validateStep1() && setStep(2)}
                      className="inline-flex min-h-[44px] items-center gap-1.5 rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700 focus-visible:ring-offset-2 cursor-pointer"
                    >
                      ถัดไป: สร้างบัญชี Admin
                    </button>
                  )}
                  {step === 2 && (
                    <button
                      type="button"
                      onClick={() => validateStep2() && setStep(3)}
                      className="inline-flex min-h-[44px] items-center gap-1.5 rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-700 focus-visible:ring-offset-2 cursor-pointer"
                    >
                      ถัดไป: การพิมพ์และโกดังแรก
                    </button>
                  )}
                  {step === 3 && (
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => void handleFinishOffline()}
                      className="inline-flex min-h-[44px] items-center gap-2 rounded-xl bg-emerald-700 px-6 py-2.5 text-sm font-bold text-white hover:bg-emerald-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-emerald-700 focus-visible:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                    >
                      {saving ? <Spinner /> : <CheckCircle2 aria-hidden="true" className="h-4 w-4" />}
                      เริ่มใช้งานโปรแกรม The Rice
                    </button>
                  )}
                </div>
              </div>
            </>
          )}
        </div>
      </main>
    </div>
  );
}
