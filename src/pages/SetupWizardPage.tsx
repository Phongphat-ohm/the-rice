import { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Building2,
  CheckCircle2,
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

export function SetupWizardPage({ onSetupCompleted }: Props) {
  const [step, setStep] = useState<1 | 2 | 3>(1);
  const [saving, setSaving] = useState(false);

  const [millName, setMillName] = useState("");
  const [millAddress, setMillAddress] = useState("");
  const [millPhone, setMillPhone] = useState("");
  const [millTaxId, setMillTaxId] = useState("");

  const [adminUsername, setAdminUsername] = useState("admin");
  const [adminFullName, setAdminFullName] = useState("");
  const [adminPassword, setAdminPassword] = useState("");
  const [adminConfirmPw, setAdminConfirmPw] = useState("");

  const [buyPrefix, setBuyPrefix] = useState("BUY");
  const [sellPrefix, setSellPrefix] = useState("SELL");
  const [roundingMode, setRoundingMode] = useState<RoundingMode>("two_decimals");
  const [paperSize, setPaperSize] = useState<PaperSize>("a5_landscape");
  const [queueWidth, setQueueWidth] = useState<QueueSlipWidth>("80mm");
  const [whCode, setWhCode] = useState("WH01");
  const [whName, setWhName] = useState("โกดัง 1 — คลังหลัก");
  const [whLocation, setWhLocation] = useState("");
  const [whCap, setWhCap] = useState("500");
  const [includeStarterProducts, setIncludeStarterProducts] = useState(false);
  const [syncMode, setSyncMode] = useState<"offline" | "online">("offline");
  const [syncServerUrl, setSyncServerUrl] = useState("http://127.0.0.1:8080");
  const [syncStationCode, setSyncStationCode] = useState("S1");
  const [syncCloudUsername, setSyncCloudUsername] = useState("admin");
  const [syncCloudPassword, setSyncCloudPassword] = useState("");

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

  const handleFinish = async () => {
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

      if (syncMode === "online") {
        try {
          await api.configureOnlineSync({
            server_url: syncServerUrl.trim(),
            station_code: syncStationCode.trim().toUpperCase(),
            device_name: `Station ${syncStationCode.trim().toUpperCase()}`,
            username: syncCloudUsername.trim(),
            password: syncCloudPassword,
          });
        } catch (syncErr) {
          void swal.toastError(
            `ตั้งค่าโรงสีสำเร็จแล้ว แต่ยังเชื่อมต่อ Online Sync ไม่ได้: ${String(syncErr)} (ตั้งค่าภายหลังได้ที่หน้าตั้งค่า)`
          );
        }
      }

      await swal.alertSuccess(
        "ตั้งค่าระบบเริ่มต้นสำเร็จ!",
        `ยินดีต้อนรับสู่ ${millName} ระบบพร้อมใช้งานแล้ว`
      );
      onSetupCompleted(user);
    } catch (err) {
      void swal.alertError("ไม่สามารถบันทึกการตั้งค่าเริ่มต้นได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-[#f7f6f3]">
      <TitleBar />

      <div className="flex flex-1 items-center justify-center overflow-y-auto bg-gradient-to-br from-[#f7f6f3] via-[#f1ede4] to-[#e9e1d2] p-6">
        <div className="w-full max-w-2xl rounded-3xl border border-stone-200/90 bg-white shadow-2xl overflow-hidden">
          <div className="border-b border-stone-200/80 bg-stone-50/70 px-8 py-6">
            <div className="flex items-center gap-3">
              <AppLogo size={44} className="drop-shadow-sm" />
              <div>
                <h1 className="text-xl font-bold text-stone-900">
                  ตั้งค่าเริ่มต้นใช้งานครั้งแรก (The Rice Setup)
                </h1>
                <p className="text-xs text-stone-500">
                  กำหนดข้อมูลโรงสี บัญชีผู้ดูแลระบบ และเครื่องพิมพ์ก่อนเริ่มใช้งานจริง
                </p>
              </div>
            </div>

            <div className="mt-5 grid grid-cols-3 gap-2">
              {[
                { num: 1, label: "ข้อมูลโรงสี", icon: Building2 },
                { num: 2, label: "บัญชีผู้ดูแลระบบ", icon: ShieldCheck },
                { num: 3, label: "การพิมพ์ & คลังแรก", icon: Printer },
              ].map((s) => {
                const Icon = s.icon;
                const active = step === s.num;
                const done = step > s.num;
                return (
                  <div
                    key={s.num}
                    className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
                      active
                        ? "border-amber-500 bg-amber-50 text-amber-900"
                        : done
                        ? "border-emerald-200 bg-emerald-50 text-emerald-800"
                        : "border-stone-200 bg-white text-stone-400"
                    }`}
                  >
                    <Icon className="h-4 w-4 shrink-0" />
                    <span>
                      {s.num}. {s.label}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>

          <div className="p-8 space-y-4">
            {step === 1 && (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div className="md:col-span-2">
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    ชื่อโรงสีข้าว (จะแสดงบนหัวใบเสร็จและบัตรคิว) *
                  </label>
                  <input
                    value={millName}
                    onChange={(e) => setMillName(e.target.value)}
                    placeholder="เช่น โรงสีข้าวทรัพย์เจริญ จำกัด"
                    autoFocus
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm focus:border-amber-600 focus:outline-none"
                  />
                </div>
                <div className="md:col-span-2">
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    ที่อยู่โรงสี
                  </label>
                  <input
                    value={millAddress}
                    onChange={(e) => setMillAddress(e.target.value)}
                    placeholder="บ้านเลขที่ หมู่ ตำบล อำเภอ จังหวัด รหัสไปรษณีย์"
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm focus:border-amber-600 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    เบอร์โทรศัพท์
                  </label>
                  <input
                    value={millPhone}
                    onChange={(e) => setMillPhone(e.target.value)}
                    placeholder="เช่น 044-123-456"
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm focus:border-amber-600 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    เลขประจำตัวผู้เสียภาษี (ถ้ามี)
                  </label>
                  <input
                    value={millTaxId}
                    onChange={(e) => setMillTaxId(e.target.value)}
                    placeholder="13 หลัก"
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm font-mono-num focus:border-amber-600 focus:outline-none"
                  />
                </div>
              </div>
            )}

            {step === 2 && (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div>
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    ชื่อผู้ใช้งาน (Admin Username) *
                  </label>
                  <input
                    value={adminUsername}
                    onChange={(e) => setAdminUsername(e.target.value)}
                    placeholder="เช่น admin"
                    autoFocus
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm font-mono-num focus:border-amber-600 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    ชื่อ-นามสกุลผู้ดูแลระบบ *
                  </label>
                  <input
                    value={adminFullName}
                    onChange={(e) => setAdminFullName(e.target.value)}
                    placeholder="เช่น นายสมชาย เจ้าของโรงสี"
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm focus:border-amber-600 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    รหัสผ่าน * (อย่างน้อย 4 ตัวอักษร)
                  </label>
                  <input
                    type="password"
                    value={adminPassword}
                    onChange={(e) => setAdminPassword(e.target.value)}
                    placeholder="ตั้งรหัสผ่านสำหรับ Admin"
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm focus:border-amber-600 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-stone-700 mb-1">
                    ยืนยันรหัสผ่าน *
                  </label>
                  <input
                    type="password"
                    value={adminConfirmPw}
                    onChange={(e) => setAdminConfirmPw(e.target.value)}
                    placeholder="กรอกรหัสผ่านอีกครั้ง"
                    className="w-full rounded-xl border border-stone-300 px-3.5 py-2.5 text-sm focus:border-amber-600 focus:outline-none"
                  />
                </div>
              </div>
            )}

            {step === 3 && (
              <div className="space-y-4">
                <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      Prefix รับซื้อ
                    </label>
                    <input
                      value={buyPrefix}
                      onChange={(e) => setBuyPrefix(e.target.value)}
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      Prefix ขายออก
                    </label>
                    <input
                      value={sellPrefix}
                      onChange={(e) => setSellPrefix(e.target.value)}
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      ขนาดใบเสร็จ PDF
                    </label>
                    <select
                      value={paperSize}
                      onChange={(e) => setPaperSize(e.target.value as PaperSize)}
                      className="w-full rounded-xl border border-stone-300 px-2.5 py-2 text-xs"
                    >
                      <option value="a5_landscape">A5 แนวนอน</option>
                      <option value="a4_half_duplicate">A4 ต้นฉบับ+สำเนา</option>
                      <option value="a4_full">A4 เต็มแผ่น</option>
                    </select>
                  </div>
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      ขนาดบัตรคิว
                    </label>
                    <select
                      value={queueWidth}
                      onChange={(e) => setQueueWidth(e.target.value as QueueSlipWidth)}
                      className="w-full rounded-xl border border-stone-300 px-2.5 py-2 text-xs"
                    >
                      <option value="80mm">80 mm (มาตรฐาน)</option>
                      <option value="58mm">58 mm (สลิปเล็ก)</option>
                    </select>
                  </div>
                </div>

                <div className="rounded-2xl border border-stone-200 bg-stone-50/70 p-4 space-y-3">
                  <div className="text-xs font-bold text-stone-800">สร้างโกดังหลักแห่งแรก *</div>
                  <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                    <input
                      value={whCode}
                      onChange={(e) => setWhCode(e.target.value)}
                      placeholder="รหัส เช่น WH01"
                      className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm font-mono-num"
                    />
                    <input
                      value={whName}
                      onChange={(e) => setWhName(e.target.value)}
                      placeholder="ชื่อโกดัง"
                      className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm md:col-span-2"
                    />
                    <input
                      value={whLocation}
                      onChange={(e) => setWhLocation(e.target.value)}
                      placeholder="ตำแหน่ง (ถ้ามี)"
                      className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm md:col-span-2"
                    />
                    <input
                      type="number"
                      value={whCap}
                      onChange={(e) => setWhCap(e.target.value)}
                      placeholder="ความจุ (ตัน)"
                      className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm font-mono-num"
                    />
                  </div>
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-3 items-center">
                  <div>
                    <label className="block text-xs font-semibold text-stone-600 mb-1">
                      การปัดเศษยอดเงินคงเหลือ
                    </label>
                    <select
                      value={roundingMode}
                      onChange={(e) => setRoundingMode(e.target.value as RoundingMode)}
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
                    >
                      <option value="two_decimals">ทศนิยม 2 ตำแหน่ง</option>
                      <option value="whole_baht">ปัดเป็นจำนวนเต็มบาท</option>
                    </select>
                  </div>

                  <label className="flex items-start gap-2.5 rounded-xl border border-amber-200 bg-amber-50/70 p-3 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={includeStarterProducts}
                      onChange={(e) => setIncludeStarterProducts(e.target.checked)}
                      className="mt-0.5"
                    />
                    <span>
                      <strong className="text-amber-900">สร้างรายการสินค้าพื้นฐานโรงสีข้าวให้ด้วย</strong>
                      <div className="text-stone-600">
                        (ข้าวเปลือกหอมมะลิ, ข้าวสาร, ปลายข้าว, รำ, แกลบ ผูกกับโกดังแรกอัตโนมัติ)
                      </div>
                    </span>
                  </label>
                </div>

                {/* Phase 4.3: Offline vs Online Sync Mode Selector */}
                <div className="rounded-2xl border border-stone-200 bg-stone-50/80 p-4 space-y-3">
                  <div className="text-xs font-bold text-stone-800">
                    โหมดการทำงานของเครื่องชั่งนี้
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                    <button
                      type="button"
                      onClick={() => setSyncMode("offline")}
                      className={`rounded-xl border px-3.5 py-2.5 text-left text-xs transition cursor-pointer ${
                        syncMode === "offline"
                          ? "border-amber-600 bg-amber-50 text-amber-950 font-semibold"
                          : "border-stone-200 bg-white text-stone-700 hover:bg-stone-50"
                      }`}
                    >
                      <div>ออฟไลน์ล้วน (Offline)</div>
                      <div className="mt-0.5 font-normal text-stone-500">
                        ใช้งานเครื่องเดียว ไม่ต้องต่ออินเทอร์เน็ต
                      </div>
                    </button>
                    <button
                      type="button"
                      onClick={() => setSyncMode("online")}
                      className={`rounded-xl border px-3.5 py-2.5 text-left text-xs transition cursor-pointer ${
                        syncMode === "online"
                          ? "border-amber-600 bg-amber-50 text-amber-950 font-semibold"
                          : "border-stone-200 bg-white text-stone-700 hover:bg-stone-50"
                      }`}
                    >
                      <div>เชื่อมต่อ Online Sync</div>
                      <div className="mt-0.5 font-normal text-stone-500">
                        ซิงค์ข้อมูลหลายเครื่องชั่งผ่าน Cloud Server
                      </div>
                    </button>
                  </div>

                  {syncMode === "online" && (
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 pt-1">
                      <input
                        type="url"
                        value={syncServerUrl}
                        onChange={(e) => setSyncServerUrl(e.target.value)}
                        placeholder="Server URL เช่น http://127.0.0.1:8080"
                        className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-mono-num sm:col-span-2"
                      />
                      <input
                        type="text"
                        maxLength={8}
                        value={syncStationCode}
                        onChange={(e) => setSyncStationCode(e.target.value.toUpperCase())}
                        placeholder="Station Code (เช่น S1)"
                        className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs font-mono-num uppercase"
                      />
                      <input
                        type="text"
                        value={syncCloudUsername}
                        onChange={(e) => setSyncCloudUsername(e.target.value)}
                        placeholder="ชื่อผู้ใช้ Cloud Admin"
                        className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs"
                      />
                      <input
                        type="password"
                        value={syncCloudPassword}
                        onChange={(e) => setSyncCloudPassword(e.target.value)}
                        placeholder="รหัสผ่าน Cloud Admin"
                        className="rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs sm:col-span-2"
                      />
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>

          <div className="flex items-center justify-between border-t border-stone-200/80 bg-stone-50/70 px-8 py-4">
            <div>
              {step > 1 && (
                <button
                  type="button"
                  onClick={() => setStep((s) => (s === 3 ? 2 : 1))}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
                >
                  <ArrowLeft className="h-4 w-4" />
                  ย้อนกลับ
                </button>
              )}
            </div>

            <div>
              {step === 1 && (
                <button
                  type="button"
                  onClick={() => validateStep1() && setStep(2)}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-800 cursor-pointer"
                >
                  ถัดไป: สร้างบัญชี Admin
                  <ArrowRight className="h-4 w-4" />
                </button>
              )}
              {step === 2 && (
                <button
                  type="button"
                  onClick={() => validateStep2() && setStep(3)}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-800 cursor-pointer"
                >
                  ถัดไป: การพิมพ์และโกดังแรก
                  <ArrowRight className="h-4 w-4" />
                </button>
              )}
              {step === 3 && (
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => void handleFinish()}
                  className="inline-flex items-center gap-2 rounded-xl bg-emerald-700 px-6 py-2.5 text-sm font-bold text-white hover:bg-emerald-800 disabled:opacity-50 cursor-pointer"
                >
                  {saving ? <Spinner /> : <CheckCircle2 className="h-4 w-4" />}
                  เริ่มใช้งานโปรแกรม The Rice
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
