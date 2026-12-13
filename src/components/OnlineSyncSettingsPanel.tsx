import { useEffect, useState } from "react";
import { Cloud, CloudOff, Link2, RefreshCw, Unplug } from "lucide-react";
import { api } from "../lib/api";
import { swal } from "../lib/swal";
import { formatThaiDateTime } from "../lib/format";
import type { DeviceConfig, SyncStatus } from "../types/models";
import { Spinner } from "./Loading";

interface Props {
  syncStatus: SyncStatus;
  onSyncStatusChange: (next: SyncStatus) => void;
}

export function OnlineSyncSettingsPanel({ syncStatus, onSyncStatusChange }: Props) {
  const [config, setConfig] = useState<DeviceConfig | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [syncing, setSyncing] = useState(false);

  const [serverUrl, setServerUrl] = useState("http://127.0.0.1:8080");
  const [stationCode, setStationCode] = useState("S1");
  const [deviceName, setDeviceName] = useState("เครื่องชั่ง 1");
  const [cloudUsername, setCloudUsername] = useState("admin");
  const [cloudPassword, setCloudPassword] = useState("");

  const loadConfig = async () => {
    setLoading(true);
    try {
      const [cfg, st] = await Promise.all([api.getSyncConfig(), api.getSyncStatus()]);
      setConfig(cfg);
      onSyncStatusChange(st);
      if (cfg.server_url) setServerUrl(cfg.server_url);
      if (cfg.station_code) setStationCode(cfg.station_code);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadConfig();
  }, []);

  const handleConnect = async (e: React.FormEvent) => {
    e.preventDefault();
    if (saving) return;
    if (!serverUrl.trim() || !stationCode.trim() || !cloudUsername.trim() || !cloudPassword) {
      void swal.toastError("กรุณากรอก Server URL, รหัสสถานี และบัญชีผู้ดูแลระบบ Cloud ให้ครบถ้วน");
      return;
    }
    setSaving(true);
    try {
      const updated = await api.configureOnlineSync({
        server_url: serverUrl.trim(),
        station_code: stationCode.trim().toUpperCase(),
        device_name: deviceName.trim() || `Station ${stationCode.trim().toUpperCase()}`,
        username: cloudUsername.trim(),
        password: cloudPassword,
      });
      setConfig(updated);
      setCloudPassword("");
      const st = await api.getSyncStatus();
      onSyncStatusChange(st);
      void swal.toastSuccess(`เชื่อมต่อ Online Sync สำเร็จ (สถานี ${updated.station_code})`);
    } catch (err) {
      void swal.alertError("ไม่สามารถเชื่อมต่อ Online Sync ได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleSwitchOffline = async () => {
    const ok = await swal.confirm({
      title: "สลับกลับเป็นโหมดออฟไลน์ล้วน?",
      text:
        syncStatus.pending_count > 0
          ? `ยังมีรายการค้างส่งขึ้น Cloud ${syncStatus.pending_count} รายการ หากสลับตอนนี้ระบบจะหยุดส่งข้อมูลอัตโนมัติจนกว่าจะเชื่อมต่อใหม่`
          : "ระบบจะหยุดซิงค์กับ Cloud และกลับไปใช้เลขที่เอกสารแบบออฟไลน์ปกติ",
      confirmText: "สลับเป็นออฟไลน์",
      danger: syncStatus.pending_count > 0,
    });
    if (!ok) return;
    setSaving(true);
    try {
      const updated = await api.switchToOfflineMode();
      setConfig(updated);
      const st = await api.getSyncStatus();
      onSyncStatusChange(st);
      void swal.toastSuccess("สลับเป็นโหมดออฟไลน์ล้วนแล้ว");
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleSyncNow = async () => {
    if (syncing) return;
    setSyncing(true);
    try {
      const st = await api.triggerSyncNow();
      onSyncStatusChange(st);
      await loadConfig();
      void swal.toastSuccess("ซิงค์ข้อมูลกับ Cloud เสร็จสมบูรณ์");
    } catch (err) {
      void swal.alertError("ซิงค์ข้อมูลไม่สำเร็จ", String(err));
    } finally {
      setSyncing(false);
    }
  };

  if (loading) {
    return (
      <div className="flex items-center justify-center py-12 text-sm text-stone-500 gap-2">
        <Spinner />
        <span>กำลังโหลดการตั้งค่า Online Sync...</span>
      </div>
    );
  }

  const isOnline = config?.mode === "online";

  return (
    <div className="space-y-6">
      {/* Current Status Summary */}
      <div
        className={`rounded-2xl border p-5 ${
          isOnline
            ? "border-emerald-200 bg-emerald-50/60"
            : "border-stone-200 bg-stone-50"
        }`}
      >
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-start gap-3">
            <div
              className={`flex h-10 w-10 items-center justify-center rounded-xl ${
                isOnline ? "bg-emerald-700 text-white" : "bg-stone-700 text-white"
              }`}
            >
              {isOnline ? <Cloud className="h-5 w-5" /> : <CloudOff className="h-5 w-5" />}
            </div>
            <div>
              <h3 className="text-base font-bold text-stone-900">
                {isOnline ? "กำลังทำงานในโหมด Online Sync" : "กำลังทำงานในโหมดออฟไลน์ล้วน"}
              </h3>
              <p className="mt-0.5 text-xs text-stone-600">
                {isOnline
                  ? `สถานี ${config?.station_code} | เซิร์ฟเวอร์: ${config?.server_url} | Cursor ล่าสุด: ${config?.last_pulled_cursor ?? 0}`
                  : "ข้อมูลทั้งหมดเก็บเฉพาะในเครื่องนี้ สามารถเชื่อมต่อ Cloud Server เพื่อใช้งานหลายเครื่องชั่งร่วมกันได้"}
              </p>
            </div>
          </div>

          {isOnline && (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void handleSyncNow()}
                disabled={syncing || saving}
                className="flex items-center gap-1.5 rounded-xl bg-amber-700 px-3.5 py-2 text-xs font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer transition"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`} />
                <span>ซิงค์เดี๋ยวนี้</span>
              </button>
              <button
                type="button"
                onClick={() => void handleSwitchOffline()}
                disabled={saving}
                className="flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer transition"
              >
                <Unplug className="h-3.5 w-3.5" />
                <span>สลับเป็นออฟไลน์</span>
              </button>
            </div>
          )}
        </div>

        {isOnline && (
          <div className="mt-4 grid grid-cols-1 sm:grid-cols-3 gap-3 border-t border-emerald-200/80 pt-4 text-xs">
            <div className="rounded-xl bg-white/80 border border-stone-200/80 px-3 py-2">
              <div className="text-stone-500">รายการค้างส่ง (Outbox)</div>
              <div className="mt-0.5 font-mono-num text-base font-bold text-stone-900">
                {syncStatus.pending_count} รายการ
              </div>
            </div>
            <div className="rounded-xl bg-white/80 border border-stone-200/80 px-3 py-2">
              <div className="text-stone-500">ข้อขัดแย้งรอตรวจสอบ</div>
              <div
                className={`mt-0.5 font-mono-num text-base font-bold ${
                  syncStatus.conflict_count > 0 ? "text-red-700" : "text-stone-900"
                }`}
              >
                {syncStatus.conflict_count} รายการ
              </div>
            </div>
            <div className="rounded-xl bg-white/80 border border-stone-200/80 px-3 py-2">
              <div className="text-stone-500">ซิงค์ล่าสุดเมื่อ</div>
              <div className="mt-0.5 font-mono-num text-sm font-semibold text-stone-900">
                {syncStatus.last_synced_at
                  ? formatThaiDateTime(syncStatus.last_synced_at)
                  : "ยังไม่เคยซิงค์"}
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Pairing / Connection Form */}
      <form
        onSubmit={(e) => void handleConnect(e)}
        className="rounded-2xl border border-stone-200 bg-white p-5 space-y-4"
      >
        <div>
          <h4 className="text-sm font-bold text-stone-900">
            {isOnline ? "อัปเดตการเชื่อมต่อหรือลงทะเบียนสถานีใหม่" : "เชื่อมต่อกับ Cloud Server"}
          </h4>
          <p className="mt-0.5 text-xs text-stone-500">
            กำหนด Station Code ไม่ซ้ำกันในแต่ละเครื่องชั่ง (เช่น S1, S2) เพื่อให้เลขที่เอกสารไม่ชนกันขณะใช้งานออฟไลน์
          </p>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div className="md:col-span-2">
            <label htmlFor="sync-server-url" className="block text-xs font-semibold text-stone-700 mb-1">
              Cloud Server URL
            </label>
            <input
              id="sync-server-url"
              type="url"
              value={serverUrl}
              onChange={(e) => setServerUrl(e.target.value)}
              placeholder="https://api.your-mill.com หรือ http://127.0.0.1:8080"
              className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm font-mono-num text-stone-900 focus:border-amber-600 focus:outline-none"
              required
            />
          </div>

          <div>
            <label htmlFor="sync-station-code" className="block text-xs font-semibold text-stone-700 mb-1">
              รหัสสถานี (Station Code)
            </label>
            <input
              id="sync-station-code"
              type="text"
              maxLength={8}
              value={stationCode}
              onChange={(e) => setStationCode(e.target.value.toUpperCase())}
              placeholder="S1"
              className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm font-mono-num uppercase text-stone-900 focus:border-amber-600 focus:outline-none"
              required
            />
          </div>

          <div>
            <label htmlFor="sync-device-name" className="block text-xs font-semibold text-stone-700 mb-1">
              ชื่อเครื่องชั่ง / จุดใช้งาน
            </label>
            <input
              id="sync-device-name"
              type="text"
              value={deviceName}
              onChange={(e) => setDeviceName(e.target.value)}
              placeholder="เช่น เครื่องชั่งหน้าโรงสี 1"
              className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-600 focus:outline-none"
            />
          </div>

          <div>
            <label htmlFor="sync-cloud-user" className="block text-xs font-semibold text-stone-700 mb-1">
              ชื่อผู้ใช้ Cloud (Admin)
            </label>
            <input
              id="sync-cloud-user"
              type="text"
              value={cloudUsername}
              onChange={(e) => setCloudUsername(e.target.value)}
              placeholder="admin"
              className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-600 focus:outline-none"
              required
            />
          </div>

          <div>
            <label htmlFor="sync-cloud-pass" className="block text-xs font-semibold text-stone-700 mb-1">
              รหัสผ่าน Cloud
            </label>
            <input
              id="sync-cloud-pass"
              type="password"
              value={cloudPassword}
              onChange={(e) => setCloudPassword(e.target.value)}
              placeholder="กรอกรหัสผ่านเพื่อยืนยันการลงทะเบียนเครื่อง"
              className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-600 focus:outline-none"
              required
            />
          </div>
        </div>

        <div className="flex justify-end pt-2">
          <button
            type="submit"
            disabled={saving}
            className="flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2.5 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer transition"
          >
            {saving ? <Spinner /> : <Link2 className="h-4 w-4" />}
            <span>{isOnline ? "อัปเดตการเชื่อมต่อ" : "เชื่อมต่อและลงทะเบียนเครื่อง"}</span>
          </button>
        </div>
      </form>
    </div>
  );
}
