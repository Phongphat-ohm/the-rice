import { useState, type FormEvent } from "react";
import {
  ArrowDownLeft,
  ArrowUpRight,
  Banknote,
  BarChart3,
  Database,
  Eye,
  EyeOff,
  FileText,
  LayoutDashboard,
  Lock,
  Printer,
  Scale,
  ShieldCheck,
  User,
  Warehouse,
} from "lucide-react";
import {
  api,
  getWebApiBaseUrl,
  setWebApiBaseUrl,
  useCapabilities,
} from "../lib/api";
import { swal } from "../lib/swal";
import type { SessionUser } from "../types/models";
import { TitleBar } from "../components/TitleBar";
import { AppLogo } from "../components/AppLogo";
import { Spinner } from "../components/Loading";

interface Props {
  onLoginSuccess: (user: SessionUser) => void;
}

const SYSTEM_CAPABILITIES = [
  {
    icon: Scale,
    title: "ตาชั่งและซื้อขาย",
    desc: "คำนวณน้ำหนักสุทธิ หักความชื้นและสิ่งเจือปนอัตโนมัติ",
  },
  {
    icon: Printer,
    title: "ใบเสร็จและบัตรคิว",
    desc: "ออกใบชั่ง PDF (A4/A5) และสลิปความร้อน 58/80mm",
  },
  {
    icon: Database,
    title: "ทำงานแบบ Offline",
    desc: "จัดเก็บข้อมูลในเครื่องด้วย SQLite รวดเร็วและสำรองได้",
  },
] as const;

const MOCKUP_NAV_ITEMS = [
  { icon: LayoutDashboard, label: "ภาพรวมวันนี้", active: false },
  { icon: ArrowDownLeft, label: "รับซื้อเข้า", active: true },
  { icon: ArrowUpRight, label: "ขายออก", active: false },
  { icon: Banknote, label: "การเงิน", active: false },
  { icon: Warehouse, label: "คลังสินค้า", active: false },
  { icon: BarChart3, label: "รายงาน", active: false },
] as const;

export function LoginPage({ onLoginSuccess }: Props) {
  const caps = useCapabilities();
  const [username, setUsername] = useState("admin");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [loading, setLoading] = useState(false);
  const [apiUrl, setApiUrl] = useState(() => getWebApiBaseUrl());

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setLoading(true);
    try {
      if (caps.isWeb) {
        setWebApiBaseUrl(apiUrl);
      }
      const user = await api.login(username, password);
      void swal.toastSuccess(`ยินดีต้อนรับคุณ ${user.full_name}`);
      onLoginSuccess(user);
    } catch (err) {
      void swal.alertError("เข้าสู่ระบบไม่สำเร็จ", String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-[#f7f6f3]">
      <TitleBar />

      <main className="grid flex-1 min-h-0 grid-cols-1 lg:grid-cols-12 overflow-y-auto lg:overflow-hidden">
        {/* Left Section: Brand Showcase & Interactive-Style System Mockup */}
        <section
          aria-label="ภาพรวมระบบ The Rice"
          className="relative hidden lg:flex lg:col-span-7 flex-col justify-between overflow-hidden bg-gradient-to-br from-[#1c1917] via-[#261e17] to-[#362413] px-10 py-8 xl:px-12 xl:py-10 text-stone-100"
        >
          {/* Top Brand Lockup */}
          <div className="flex items-center justify-between gap-4">
            <div className="flex items-center gap-3">
              <AppLogo size={42} className="drop-shadow-md" />
              <div>
                <div className="text-lg font-bold tracking-tight text-amber-50 leading-tight">
                  The Rice
                </div>
                <div className="text-xs text-stone-300">
                  ระบบบริหารจัดการโรงสีข้าว ตาชั่ง และคลังสินค้า
                </div>
              </div>
            </div>

            <div className="inline-flex items-center gap-1.5 rounded-lg border border-amber-500/30 bg-amber-950/50 px-2.5 py-1 text-[11px] font-medium text-amber-200">
              <span
                aria-hidden="true"
                className="h-1.5 w-1.5 rounded-full bg-emerald-400"
              />
              {caps.isWeb ? "Web View" : "Desktop Edition"}
            </div>
          </div>

          {/* Centerpiece: Headline + App Preview Mockup */}
          <div className="my-auto py-5 space-y-5">
            <div className="max-w-xl space-y-2">
              <h2 className="text-2xl xl:text-[28px] font-bold leading-snug tracking-tight text-amber-50">
                คุมงานชั่ง ซื้อขาย และคลังข้าว
                <span className="block text-amber-400">
                  ครบจบในหน้าจอเดียว
                </span>
              </h2>
              <p className="text-sm leading-relaxed text-stone-300">
                ออกแบบมาเพื่องานหน้าลานชั่งและบัญชีโรงสีโดยเฉพาะ บันทึกคิวรถ
                คำนวณราคา ออกใบเสร็จ และตรวจสอบสต็อกได้ทันทีโดยไม่ต้องพึ่งอินเทอร์เน็ต
              </p>
            </div>

            {/* Layered Product Mockup */}
            <div className="relative pb-6 pr-3">
              {/* Main Desktop Window Mockup */}
              <div
                aria-hidden="true"
                className="overflow-hidden rounded-2xl border border-stone-700/80 bg-[#f7f6f3] text-stone-900 shadow-2xl"
              >
                {/* Mockup TitleBar */}
                <div className="flex items-center justify-between border-b border-stone-200 bg-[#efede8] px-3.5 py-2">
                  <div className="flex items-center gap-2">
                    <AppLogo size={16} />
                    <span className="text-[11px] font-bold text-stone-900">
                      The Rice
                    </span>
                    <span className="text-[11px] text-stone-500">
                      • ตัวอย่างหน้าจอระบบ
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <span className="h-2.5 w-2.5 rounded-full bg-[#febc2e]" />
                    <span className="h-2.5 w-2.5 rounded-full bg-[#28c840]" />
                    <span className="h-2.5 w-2.5 rounded-full bg-[#ff5f57]" />
                  </div>
                </div>

                {/* Mockup Body: Mini Sidebar + Ticket Preview */}
                <div className="grid grid-cols-12">
                  {/* Mini Sidebar */}
                  <div className="col-span-4 border-r border-stone-200/90 bg-[#efede8]/70 p-2.5 space-y-1">
                    {MOCKUP_NAV_ITEMS.map((item) => {
                      const Icon = item.icon;
                      return (
                        <div
                          key={item.label}
                          className={`flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-[11px] font-semibold ${
                            item.active
                              ? "bg-amber-700 text-white"
                              : "text-stone-600"
                          }`}
                        >
                          <Icon className="h-3.5 w-3.5 shrink-0" />
                          <span className="truncate">{item.label}</span>
                        </div>
                      );
                    })}
                  </div>

                  {/* Main Preview Canvas */}
                  <div className="col-span-8 p-3.5 space-y-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <div>
                        <div className="text-[10px] font-semibold uppercase tracking-wider text-amber-800">
                          ตัวอย่างใบชั่งรับซื้อ
                        </div>
                        <div className="text-xs font-bold text-stone-900">
                          ข้าวเปลือกหอมมะลิ 105
                        </div>
                      </div>
                      <span className="rounded-md bg-emerald-100 px-2 py-0.5 text-[10px] font-bold text-emerald-800">
                        ชั่งครบแล้ว
                      </span>
                    </div>

                    {/* Weight Breakdown Grid */}
                    <div className="grid grid-cols-3 gap-2">
                      <div className="rounded-xl border border-stone-200 bg-white p-2">
                        <div className="text-[10px] text-stone-500">
                          น้ำหนักเข้า
                        </div>
                        <div className="font-mono-num text-xs font-bold text-stone-900">
                          18,420 กก.
                        </div>
                      </div>
                      <div className="rounded-xl border border-stone-200 bg-white p-2">
                        <div className="text-[10px] text-stone-500">
                          น้ำหนักออก
                        </div>
                        <div className="font-mono-num text-xs font-bold text-stone-900">
                          7,180 กก.
                        </div>
                      </div>
                      <div className="rounded-xl border border-amber-200 bg-amber-50 p-2">
                        <div className="text-[10px] font-semibold text-amber-800">
                          สุทธิ
                        </div>
                        <div className="font-mono-num text-xs font-bold text-amber-900">
                          11,240 กก.
                        </div>
                      </div>
                    </div>

                    {/* Deductions & Document Readiness */}
                    <div className="flex items-center justify-between rounded-xl border border-stone-200 bg-white px-2.5 py-2 text-[10px] text-stone-600">
                      <span>ความชื้น 14.5% • สิ่งเจือปน 1.0%</span>
                      <span className="font-semibold text-amber-800">
                        พร้อมออกใบเสร็จ
                      </span>
                    </div>
                  </div>
                </div>
              </div>

              {/* Secondary Overlapping Mockup Card: Documents & Stock */}
              <div
                aria-hidden="true"
                className="absolute bottom-0 right-0 w-64 rounded-xl border border-stone-200 bg-white p-3 text-stone-900 shadow-lg"
              >
                <div className="flex items-center gap-2.5">
                  <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-amber-100 text-amber-800">
                    <FileText className="h-4 w-4" />
                  </div>
                  <div className="min-w-0">
                    <div className="text-xs font-bold text-stone-900 truncate">
                      เอกสารและคลังสินค้าอัตโนมัติ
                    </div>
                    <div className="text-[11px] text-stone-600 truncate">
                      ใบชั่ง A4/A5 • บัตรคิว • รายงาน Excel
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>

          {/* Bottom Capability Strip (Flat List, Distinct Rhythm) */}
          <div className="grid grid-cols-3 gap-4 border-t border-stone-700/70 pt-5">
            {SYSTEM_CAPABILITIES.map((cap) => {
              const Icon = cap.icon;
              return (
                <div key={cap.title} className="space-y-1">
                  <div className="flex items-center gap-1.5 text-xs font-semibold text-amber-200">
                    <Icon className="h-3.5 w-3.5 shrink-0 text-amber-400" />
                    <span>{cap.title}</span>
                  </div>
                  <p className="text-[11px] leading-relaxed text-stone-300">
                    {cap.desc}
                  </p>
                </div>
              );
            })}
          </div>
        </section>

        {/* Right Section: Clean Login Form */}
        <section
          aria-label="แบบฟอร์มเข้าสู่ระบบ"
          className="lg:col-span-5 flex flex-col items-center justify-center bg-[#f7f6f3] px-6 py-8 sm:px-10"
        >
          <div className="w-full max-w-sm">
            {/* Compact Brand Header for Narrow Viewports */}
            <div className="flex flex-col items-center text-center mb-6 lg:hidden">
              <AppLogo size={56} className="mb-2.5 drop-shadow-md" />
              <div className="text-xl font-bold text-stone-900">The Rice</div>
              <p className="text-xs text-stone-600 mt-0.5">
                ระบบบริหารจัดการโรงสีข้าว ตาชั่ง และคลังสินค้า
              </p>
            </div>

            <div className="rounded-2xl border border-stone-200/90 bg-white p-7 sm:p-8 shadow-sm">
              <div className="mb-6">
                <div className="hidden lg:flex items-center gap-2.5 mb-4">
                  <AppLogo size={32} />
                  <span className="text-sm font-bold text-stone-800">
                    The Rice
                  </span>
                </div>
                <h1 className="text-2xl font-bold tracking-tight text-stone-900">
                  เข้าสู่ระบบ
                </h1>
                <p className="mt-1 text-sm text-stone-600">
                  กรอกชื่อผู้ใช้งานและรหัสผ่านเพื่อเข้าสู่ระบบจัดการโรงสี
                </p>
              </div>

              <form onSubmit={handleSubmit} className="space-y-4">
                <div>
                  <label
                    htmlFor="login-username"
                    className="block text-xs font-semibold text-stone-700 mb-1.5"
                  >
                    ชื่อผู้ใช้งาน
                  </label>
                  <div className="relative">
                    <User
                      aria-hidden="true"
                      className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 h-4 w-4 text-stone-400"
                    />
                    <input
                      id="login-username"
                      type="text"
                      value={username}
                      onChange={(e) => setUsername(e.target.value)}
                      className="w-full rounded-xl border border-stone-300 bg-stone-50/70 py-2.5 pl-10 pr-3.5 text-sm text-stone-900 placeholder:text-stone-400 focus:border-amber-700 focus:bg-white focus:outline-none focus:ring-2 focus:ring-amber-600/20 transition"
                      placeholder="กรอกชื่อผู้ใช้งาน"
                      autoComplete="username"
                      autoFocus
                      required
                    />
                  </div>
                </div>

                <div>
                  <label
                    htmlFor="login-password"
                    className="block text-xs font-semibold text-stone-700 mb-1.5"
                  >
                    รหัสผ่าน
                  </label>
                  <div className="relative">
                    <Lock
                      aria-hidden="true"
                      className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 h-4 w-4 text-stone-400"
                    />
                    <input
                      id="login-password"
                      type={showPassword ? "text" : "password"}
                      value={password}
                      onChange={(e) => setPassword(e.target.value)}
                      className="w-full rounded-xl border border-stone-300 bg-stone-50/70 py-2.5 pl-10 pr-11 text-sm text-stone-900 placeholder:text-stone-400 focus:border-amber-700 focus:bg-white focus:outline-none focus:ring-2 focus:ring-amber-600/20 transition"
                      placeholder="กรอกรหัสผ่าน"
                      autoComplete="current-password"
                      required
                    />
                    <button
                      type="button"
                      onClick={() => setShowPassword((prev) => !prev)}
                      aria-label={showPassword ? "ซ่อนรหัสผ่าน" : "แสดงรหัสผ่าน"}
                      className="absolute right-2 top-1/2 -translate-y-1/2 flex h-8 w-8 items-center justify-center rounded-lg text-stone-500 hover:bg-stone-200/70 hover:text-stone-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-600 cursor-pointer transition"
                    >
                      {showPassword ? (
                        <EyeOff aria-hidden="true" className="h-4 w-4" />
                      ) : (
                        <Eye aria-hidden="true" className="h-4 w-4" />
                      )}
                    </button>
                  </div>
                </div>

                {caps.isWeb && (
                  <details className="rounded-xl border border-stone-200 bg-stone-50/70 px-3.5 py-2.5 text-xs">
                    <summary className="cursor-pointer font-semibold text-stone-700 select-none">
                      ตั้งค่า URL เซิร์ฟเวอร์ (ไม่บังคับ)
                    </summary>
                    <div className="mt-2.5 space-y-1.5">
                      <label
                        htmlFor="login-api-url"
                        className="block text-[11px] font-medium text-stone-600"
                      >
                        Cloud API Base URL (เว้นว่างเพื่อใช้โดเมนปัจจุบัน)
                      </label>
                      <input
                        id="login-api-url"
                        type="url"
                        value={apiUrl}
                        onChange={(e) => setApiUrl(e.target.value)}
                        placeholder="https://api.example.com"
                        className="w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-amber-700 focus:outline-none focus:ring-2 focus:ring-amber-600/20"
                      />
                    </div>
                  </details>
                )}

                <button
                  type="submit"
                  disabled={loading}
                  className="mt-2 w-full min-h-[44px] inline-flex items-center justify-center gap-2 rounded-xl bg-amber-700 py-2.5 text-sm font-bold text-white shadow-xs hover:bg-amber-800 active:bg-amber-900 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-600 focus-visible:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer transition"
                >
                  {loading && <Spinner />}
                  {loading ? "กำลังตรวจสอบ..." : "เข้าสู่ระบบ"}
                </button>
              </form>
            </div>

            <div className="mt-5 flex items-center justify-center gap-2 text-xs text-stone-500">
              <ShieldCheck
                aria-hidden="true"
                className="h-3.5 w-3.5 shrink-0 text-amber-700"
              />
              <span>
                {caps.isWeb
                  ? "เชื่อมต่อข้อมูลโรงสีผ่าน Cloud API อย่างปลอดภัย"
                  : "ข้อมูลจัดเก็บในเครื่องแบบ Offline"}
              </span>
            </div>
          </div>
        </section>
      </main>
    </div>
  );
}
