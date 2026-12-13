import { useEffect, useState } from "react";
import { isTauriRuntime } from "../lib/api";
import {
  AlertTriangle,
  CheckCircle2,
  CloudUpload,
  Database,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { api } from "../lib/api";
import { formatMoney, formatWeight } from "../lib/format";
import { swal } from "../lib/swal";
import type {
  MigrationProgressPayload,
  MigrationUploadResult,
  ParityComparisonResult,
  PreflightReport,
  SyncStatus,
} from "../types/models";
import { Spinner } from "./Loading";

interface Props {
  onMigrationCompleted: (status: SyncStatus) => void;
}

const TABLE_NAMES: Record<string, string> = {
  app_settings: "ตั้งค่าโรงสี",
  warehouses: "โกดัง / คลังสินค้า",
  companies: "บริษัทคู่ค้า",
  products: "รายการสินค้า",
  weigh_tickets: "ใบชั่งน้ำหนักและบิลซื้อขาย",
  stock_movements: "บัญชีความเคลื่อนไหวสต็อก",
  milling_batches: "รอบสีข้าว",
  milling_revisions: "ประวัติแก้ไขรอบสีข้าว",
  audit_logs: "บันทึก Audit Log",
  completed: "อัปโหลดครบทุกตารางแล้ว",
};

export function MigrationWizardPanel({ onMigrationCompleted }: Props) {
  const [step, setStep] = useState<1 | 2 | 3 | 4>(1);
  const [loading, setLoading] = useState(false);
  const [preflight, setPreflight] = useState<PreflightReport | null>(null);
  const [uploadResult, setUploadResult] = useState<MigrationUploadResult | null>(null);
  const [parity, setParity] = useState<ParityComparisonResult | null>(null);
  const [progress, setProgress] = useState<MigrationProgressPayload | null>(null);
  const [uploadError, setUploadError] = useState<string | null>(null);

  const [serverUrl, setServerUrl] = useState("http://127.0.0.1:8080");
  const [stationCode, setStationCode] = useState("S1");
  const [deviceName, setDeviceName] = useState("เครื่องชั่งหลัก 1");
  const [username, setUsername] = useState("admin");
  const [password, setPassword] = useState("");
  const [bootstrapIfEmpty, setBootstrapIfEmpty] = useState(true);

  const runPreflight = async () => {
    setLoading(true);
    try {
      const report = await api.migrationPreflight();
      setPreflight(report);
    } catch (err) {
      void swal.alertError("ไม่สามารถตรวจสอบฐานข้อมูลเดิมได้", String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void runPreflight();
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    let unlisten: (() => void) | null = null;
    void import("@tauri-apps/api/event").then(({ listen }) => {
      if (!active) return;
      void listen<MigrationProgressPayload>("migration:progress", (ev) => {
        if (active) setProgress(ev.payload);
      }).then((u) => {
        if (active) unlisten = u;
        else u();
      });
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const handleUpload = async () => {
    if (loading) return;
    if (!serverUrl.trim() || !stationCode.trim() || !username.trim() || !password) {
      void swal.toastError("กรุณากรอก Server URL, รหัสสถานี และบัญชีผู้ดูแลระบบ Cloud ให้ครบถ้วน");
      return;
    }
    setLoading(true);
    setUploadError(null);
    setProgress({
      table: "app_settings",
      step_index: 1,
      total_steps: 9,
      uploaded_rows: 0,
      total_rows: 0,
      percent: 0,
    });
    try {
      const res = await api.migrationUpload({
        server_url: serverUrl.trim(),
        station_code: stationCode.trim().toUpperCase(),
        device_name: deviceName.trim() || `Station ${stationCode.trim().toUpperCase()}`,
        username: username.trim(),
        password,
        bootstrap_if_empty: bootstrapIfEmpty,
      });
      setUploadResult(res);
      const parityRes = await api.migrationVerifyParity();
      setParity(parityRes);
      setStep(3);
      void swal.toastSuccess("อัปโหลดข้อมูลขึ้น Cloud เสร็จสิ้น กำลังแสดงผลเทียบยอด 2 ฝั่ง");
    } catch (err) {
      const msg = String(err);
      setUploadError(msg);
      void swal.alertError("การอัปโหลดสะดุด (สามารถกดลองส่งต่อได้โดยไม่เกิดข้อมูลซ้ำ)", msg);
    } finally {
      setLoading(false);
    }
  };

  const handleReverifyParity = async () => {
    setLoading(true);
    try {
      const res = await api.migrationVerifyParity();
      setParity(res);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  const handleFinalize = async () => {
    if (!parity || loading) return;
    if (!parity.matched) {
      const ok = await swal.confirm({
        title: "พบความแตกต่างบางรายการ ยืนยันเปิดโหมด Online หรือไม่?",
        text: "แนะนำให้กดย้อนกลับไปลองส่งต่อ (Retry) เพื่อให้ยอด 2 ฝั่งตรงกัน 100% ก่อน",
        confirmText: "ยืนยันเปิดใช้งานต่อ",
        danger: true,
      });
      if (!ok) return;
    }
    setLoading(true);
    try {
      await api.migrationFinalizeOnline(parity.cloud.latest_seq);
      const st = await api.getSyncStatus();
      onMigrationCompleted(st);
      setStep(4);
      await swal.alertSuccess(
        "อัปเกรดขึ้นระบบ Online Sync สำเร็จ!",
        `เปิดใช้งานสถานี ${stationCode.toUpperCase()} เรียบร้อยแล้ว ข้อมูลใหม่จะซิงค์ขึ้น Cloud อัตโนมัติ`
      );
    } catch (err) {
      void swal.alertError("ไม่สามารถเปิดใช้งาน Online Sync ได้", String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* Step Header */}
      <div className="rounded-2xl border border-stone-200 bg-white p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-base font-bold text-stone-900">
              อัปเกรดฐานข้อมูลเดิมขึ้นระบบ Online (therice.db → Cloud)
            </h2>
            <p className="mt-0.5 text-xs text-stone-500">
              ตรวจสอบความสมบูรณ์, สำรองฐานข้อมูลอัตโนมัติ, อัปโหลดแบบแบ่งชุด (Resume ได้) และตรวจเทียบยอด 2 ฝั่ง 100%
            </p>
          </div>
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            {[
              { id: 1, label: "1. ตรวจสอบ" },
              { id: 2, label: "2. อัปโหลด" },
              { id: 3, label: "3. เทียบยอด" },
              { id: 4, label: "4. เสร็จสิ้น" },
            ].map((s) => (
              <span
                key={s.id}
                className={`rounded-lg px-2.5 py-1 ${
                  step === s.id
                    ? "bg-amber-700 text-white"
                    : step > s.id
                      ? "bg-emerald-100 text-emerald-800"
                      : "bg-stone-100 text-stone-500"
                }`}
              >
                {s.label}
              </span>
            ))}
          </div>
        </div>
      </div>

      {/* Step 1: Pre-Flight Validator */}
      {step === 1 && (
        <div className="rounded-2xl border border-stone-200 bg-white p-5 space-y-4">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-bold text-stone-900 flex items-center gap-2">
              <Database className="h-4 w-4 text-amber-700" />
              ขั้นที่ 1: ตรวจสอบความพร้อมของฐานข้อมูลเดิม (Pre-Flight Check)
            </h3>
            <button
              type="button"
              disabled={loading}
              onClick={() => void runPreflight()}
              className="flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
              <span>ตรวจสอบใหม่</span>
            </button>
          </div>

          {loading && !preflight && (
            <div className="flex items-center justify-center py-10 text-sm text-stone-500 gap-2">
              <Spinner />
              <span>กำลังตรวจสอบความสมบูรณ์ของ therice.db...</span>
            </div>
          )}

          {preflight && (
            <>
              {preflight.errors.length > 0 && (
                <div className="rounded-xl border border-red-200 bg-red-50 p-4 text-xs text-red-900 space-y-1">
                  <div className="font-bold flex items-center gap-1.5">
                    <AlertTriangle className="h-4 w-4 text-red-700" />
                    พบข้อผิดพลาดที่ต้องแก้ไขก่อนย้ายข้อมูล:
                  </div>
                  {preflight.errors.map((e, i) => (
                    <div key={i}>• {e}</div>
                  ))}
                </div>
              )}

              {preflight.warnings.length > 0 && (
                <div className="rounded-xl border border-amber-200 bg-amber-50 p-3.5 text-xs text-amber-900 space-y-1">
                  <div className="font-bold">คำเตือน:</div>
                  {preflight.warnings.map((w, i) => (
                    <div key={i}>• {w}</div>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
                <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
                  <div className="text-stone-500">ใบชั่งน้ำหนักทั้งหมด</div>
                  <div className="mt-1 font-mono-num text-lg font-bold text-stone-900">
                    {preflight.snapshot.counts.weigh_tickets.toLocaleString("th-TH")}
                  </div>
                </div>
                <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
                  <div className="text-stone-500">ความเคลื่อนไหวสต็อก</div>
                  <div className="mt-1 font-mono-num text-lg font-bold text-stone-900">
                    {preflight.snapshot.counts.stock_movements.toLocaleString("th-TH")}
                  </div>
                </div>
                <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
                  <div className="text-stone-500">ยอดรับซื้อรวม ({preflight.snapshot.buy_count} บิล)</div>
                  <div className="mt-1 font-mono-num text-base font-bold text-amber-800">
                    {formatMoney(preflight.snapshot.buy_net_amount)} บ.
                  </div>
                </div>
                <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
                  <div className="text-stone-500">ยอดขายออกรวม ({preflight.snapshot.sell_count} บิล)</div>
                  <div className="mt-1 font-mono-num text-base font-bold text-emerald-800">
                    {formatMoney(preflight.snapshot.sell_net_amount)} บ.
                  </div>
                </div>
              </div>

              <div className="grid grid-cols-2 sm:grid-cols-5 gap-2 text-xs text-stone-600">
                <div className="rounded-lg bg-stone-50 px-3 py-2 border border-stone-200/80">
                  โกดัง: <strong className="font-mono-num text-stone-900">{preflight.snapshot.counts.warehouses}</strong>
                </div>
                <div className="rounded-lg bg-stone-50 px-3 py-2 border border-stone-200/80">
                  คู่ค้า: <strong className="font-mono-num text-stone-900">{preflight.snapshot.counts.companies}</strong>
                </div>
                <div className="rounded-lg bg-stone-50 px-3 py-2 border border-stone-200/80">
                  สินค้า: <strong className="font-mono-num text-stone-900">{preflight.snapshot.counts.products}</strong>
                </div>
                <div className="rounded-lg bg-stone-50 px-3 py-2 border border-stone-200/80">
                  รอบสีข้าว: <strong className="font-mono-num text-stone-900">{preflight.snapshot.counts.milling_batches}</strong>
                </div>
                <div className="rounded-lg bg-stone-50 px-3 py-2 border border-stone-200/80">
                  Audit Logs: <strong className="font-mono-num text-stone-900">{preflight.snapshot.counts.audit_logs}</strong>
                </div>
              </div>

              <div className="flex justify-end pt-2">
                <button
                  type="button"
                  disabled={!preflight.ready}
                  onClick={() => setStep(2)}
                  className="rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer transition"
                >
                  ถัดไป: เชื่อมต่อและอัปโหลดขึ้น Cloud
                </button>
              </div>
            </>
          )}
        </div>
      )}

      {/* Step 2: Cloud Connection & Chunked Upload */}
      {step === 2 && (
        <div className="rounded-2xl border border-stone-200 bg-white p-5 space-y-4">
          <h3 className="text-sm font-bold text-stone-900 flex items-center gap-2">
            <CloudUpload className="h-4 w-4 text-amber-700" />
            ขั้นที่ 2: เชื่อมต่อ Cloud Server และอัปโหลดข้อมูลแบบแบ่งชุด
          </h3>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="md:col-span-2">
              <label htmlFor="mig-server-url" className="block text-xs font-semibold text-stone-700 mb-1">
                Cloud Server URL
              </label>
              <input
                id="mig-server-url"
                type="url"
                value={serverUrl}
                onChange={(e) => setServerUrl(e.target.value)}
                className="w-full h-10 rounded-xl border border-stone-300 px-3 text-sm font-mono-num"
              />
            </div>
            <div>
              <label htmlFor="mig-station" className="block text-xs font-semibold text-stone-700 mb-1">
                รหัสสถานี (Station Code)
              </label>
              <input
                id="mig-station"
                type="text"
                maxLength={8}
                value={stationCode}
                onChange={(e) => setStationCode(e.target.value.toUpperCase())}
                className="w-full h-10 rounded-xl border border-stone-300 px-3 text-sm font-mono-num uppercase"
              />
            </div>
            <div>
              <label htmlFor="mig-device" className="block text-xs font-semibold text-stone-700 mb-1">
                ชื่อเครื่องชั่ง
              </label>
              <input
                id="mig-device"
                type="text"
                value={deviceName}
                onChange={(e) => setDeviceName(e.target.value)}
                className="w-full h-10 rounded-xl border border-stone-300 px-3 text-sm"
              />
            </div>
            <div>
              <label htmlFor="mig-user" className="block text-xs font-semibold text-stone-700 mb-1">
                ชื่อผู้ใช้ Cloud Admin
              </label>
              <input
                id="mig-user"
                type="text"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                className="w-full h-10 rounded-xl border border-stone-300 px-3 text-sm"
              />
            </div>
            <div>
              <label htmlFor="mig-pass" className="block text-xs font-semibold text-stone-700 mb-1">
                รหัสผ่าน Cloud Admin
              </label>
              <input
                id="mig-pass"
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="อย่างน้อย 4 ตัวอักษร"
                className="w-full h-10 rounded-xl border border-stone-300 px-3 text-sm"
              />
            </div>
          </div>

          <label className="flex items-start gap-2.5 rounded-xl border border-amber-200 bg-amber-50/70 p-3 text-xs cursor-pointer">
            <input
              type="checkbox"
              checked={bootstrapIfEmpty}
              onChange={(e) => setBootstrapIfEmpty(e.target.checked)}
              className="mt-0.5"
            />
            <span>
              <strong className="text-amber-900">สร้างโรงสีและ Admin บน Cloud อัตโนมัติ (Bootstrap)</strong>
              <div className="text-stone-600">
                ใช้เมื่อฐานข้อมูล PostgreSQL บน Cloud ยังว่างอยู่ ระบบจะตั้งค่าโรงสีใหม่ให้โดยอัตโนมัติก่อนอัปโหลด
              </div>
            </span>
          </label>

          {progress && (
            <div className="rounded-xl border border-stone-200 bg-stone-50 p-4 space-y-2">
              <div className="flex items-center justify-between text-xs font-semibold text-stone-800">
                <span>
                  กำลังอัปโหลด: {TABLE_NAMES[progress.table] || progress.table} ({progress.step_index}/{progress.total_steps})
                </span>
                <span className="font-mono-num">{progress.percent}%</span>
              </div>
              <div className="h-2.5 w-full rounded-full bg-stone-200 overflow-hidden">
                <div
                  className="h-full bg-amber-700 transition-all duration-200"
                  style={{ width: `${progress.percent}%` }}
                />
              </div>
            </div>
          )}

          {uploadError && (
            <div className="rounded-xl border border-red-200 bg-red-50 p-3.5 text-xs text-red-800">
              {uploadError}
            </div>
          )}

          <div className="flex justify-between pt-2">
            <button
              type="button"
              disabled={loading}
              onClick={() => setStep(1)}
              className="rounded-xl border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
            >
              ย้อนกลับ
            </button>
            <button
              type="button"
              disabled={loading}
              onClick={() => void handleUpload()}
              className="flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer transition"
            >
              {loading ? <Spinner /> : <CloudUpload className="h-4 w-4" />}
              <span>{uploadError ? "ลองส่งต่อ (Resume / Retry)" : "สำรองข้อมูลและเริ่มอัปโหลด"}</span>
            </button>
          </div>
        </div>
      )}

      {/* Step 3: Parity Verification */}
      {step === 3 && parity && (
        <div className="rounded-2xl border border-stone-200 bg-white p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h3 className="text-sm font-bold text-stone-900 flex items-center gap-2">
              <ShieldCheck className="h-4 w-4 text-emerald-700" />
              ขั้นที่ 3: รายงานตรวจสอบความตรงกัน 2 ฝั่ง (Parity Verification)
            </h3>
            <span
              className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-bold ${
                parity.matched
                  ? "bg-emerald-100 text-emerald-800"
                  : "bg-red-100 text-red-800"
              }`}
            >
              {parity.matched ? (
                <>
                  <CheckCircle2 className="h-3.5 w-3.5" />
                  ตัวเลข 2 ฝั่งตรงกัน 100%
                </>
              ) : (
                <>
                  <AlertTriangle className="h-3.5 w-3.5" />
                  พบความแตกต่าง {parity.diffs.length} รายการ
                </>
              )}
            </span>
          </div>

          {uploadResult && (
            <div className="rounded-xl border border-stone-200 bg-stone-50 px-4 py-2.5 text-xs text-stone-700">
              สำรองไฟล์ก่อนย้ายไว้ที่ <code className="font-mono font-semibold">{uploadResult.backup_filename}</code> | อัปโหลดใหม่ {uploadResult.total_uploaded} แถว | ข้ามซ้ำ {uploadResult.total_skipped} แถว
            </div>
          )}

          <div className="overflow-x-auto rounded-xl border border-stone-200">
            <table className="w-full text-xs">
              <thead className="bg-stone-50 text-stone-600 border-b border-stone-200">
                <tr>
                  <th className="px-4 py-2.5 text-left font-semibold">รายการตรวจสอบ</th>
                  <th className="px-4 py-2.5 text-right font-semibold">Local SQLite</th>
                  <th className="px-4 py-2.5 text-right font-semibold">Cloud PostgreSQL</th>
                  <th className="px-4 py-2.5 text-center font-semibold">ผลลัพธ์</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-stone-100">
                {[
                  { label: "จำนวนโกดัง", l: parity.local.counts.warehouses, c: parity.cloud.counts.warehouses, money: false },
                  { label: "จำนวนคู่ค้า", l: parity.local.counts.companies, c: parity.cloud.counts.companies, money: false },
                  { label: "จำนวนสินค้า", l: parity.local.counts.products, c: parity.cloud.counts.products, money: false },
                  { label: "จำนวนใบชั่งทั้งหมด", l: parity.local.counts.weigh_tickets, c: parity.cloud.counts.weigh_tickets, money: false },
                  { label: "ความเคลื่อนไหวสต็อก", l: parity.local.counts.stock_movements, c: parity.cloud.counts.stock_movements, money: false },
                  { label: "ยอดรับซื้อรวม (บาท)", l: parity.local.buy_net_amount, c: parity.cloud.buy_net_amount, money: true },
                  { label: "ยอดขายออกรวม (บาท)", l: parity.local.sell_net_amount, c: parity.cloud.sell_net_amount, money: true },
                ].map((row) => {
                  const ok = Math.abs(row.l - row.c) <= 0.01;
                  return (
                    <tr key={row.label} className={ok ? "" : "bg-red-50/60"}>
                      <td className="px-4 py-2 font-medium text-stone-800">{row.label}</td>
                      <td className="px-4 py-2 text-right font-mono-num text-stone-900">
                        {row.money ? formatMoney(row.l) : row.l.toLocaleString("th-TH")}
                      </td>
                      <td className="px-4 py-2 text-right font-mono-num text-stone-900">
                        {row.money ? formatMoney(row.c) : row.c.toLocaleString("th-TH")}
                      </td>
                      <td className="px-4 py-2 text-center font-semibold">
                        {ok ? (
                          <span className="text-emerald-700">ตรงกัน</span>
                        ) : (
                          <span className="text-red-700">ไม่ตรง</span>
                        )}
                      </td>
                    </tr>
                  );
                })}
                {parity.local.warehouses_stock.map((lw) => {
                  const cw = parity.cloud.warehouses_stock.find(
                    (x) => x.warehouse_uuid === lw.warehouse_uuid
                  );
                  const cKg = cw?.total_kg ?? 0;
                  const ok = Math.abs(lw.total_kg - cKg) <= 0.01;
                  return (
                    <tr key={lw.warehouse_uuid || lw.warehouse_name} className={ok ? "" : "bg-red-50/60"}>
                      <td className="px-4 py-2 font-medium text-stone-800">
                        ยอดสต็อกโกดัง: {lw.warehouse_name} (กก.)
                      </td>
                      <td className="px-4 py-2 text-right font-mono-num text-stone-900">
                        {formatWeight(lw.total_kg)}
                      </td>
                      <td className="px-4 py-2 text-right font-mono-num text-stone-900">
                        {formatWeight(cKg)}
                      </td>
                      <td className="px-4 py-2 text-center font-semibold">
                        {ok ? (
                          <span className="text-emerald-700">ตรงกัน</span>
                        ) : (
                          <span className="text-red-700">ไม่ตรง</span>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>

          <div className="flex flex-wrap justify-between gap-2 pt-2">
            <div className="flex gap-2">
              <button
                type="button"
                disabled={loading}
                onClick={() => setStep(2)}
                className="rounded-xl border border-stone-300 bg-white px-4 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
              >
                กลับไปอัปโหลดซ้ำ
              </button>
              <button
                type="button"
                disabled={loading}
                onClick={() => void handleReverifyParity()}
                className="flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
                <span>ตรวจเทียบใหม่</span>
              </button>
            </div>

            <button
              type="button"
              disabled={loading}
              onClick={() => void handleFinalize()}
              className="flex items-center gap-2 rounded-xl bg-emerald-700 px-5 py-2.5 text-sm font-semibold text-white hover:bg-emerald-800 disabled:opacity-50 cursor-pointer transition"
            >
              {loading ? <Spinner /> : <CheckCircle2 className="h-4 w-4" />}
              <span>ยืนยันเปิดใช้งาน Online Sync</span>
            </button>
          </div>
        </div>
      )}

      {/* Step 4: Completed */}
      {step === 4 && (
        <div className="rounded-2xl border border-emerald-200 bg-emerald-50/70 p-6 text-center space-y-3">
          <CheckCircle2 className="mx-auto h-10 w-10 text-emerald-700" />
          <h3 className="text-base font-bold text-emerald-950">
            ย้ายข้อมูลและเปิดใช้งาน Online Sync เสร็จสมบูรณ์
          </h3>
          <p className="text-xs text-emerald-900">
            ฐานข้อมูลเดิมถูกย้ายขึ้น Cloud และตรวจสอบยอดตรงกันเรียบร้อยแล้ว แอปจะซิงค์ข้อมูลอัตโนมัติในเบื้องหลัง
          </p>
        </div>
      )}
    </div>
  );
}
