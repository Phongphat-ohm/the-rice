import { lazy, Suspense, useEffect, useState, type FormEvent } from "react";
import {
  AlertTriangle,
  ArrowDownLeft,
  ArrowUpRight,
  Banknote,
  BarChart3,
  Building2,
  CalendarDays,
  ChevronDown,
  Database,
  Eye,
  Factory,
  Layers,
  LayoutDashboard,
  Lock,
  LogOut,
  Menu,
  Package,
  QrCode,
  Scale,
  Settings,
  Shield,
  SlidersHorizontal,
  Warehouse,
  X,
} from "lucide-react";
import {
  api,
  getWebAccessToken,
  getWebApiBaseUrl,
  isTauriRuntime,
  useCapabilities,
} from "./lib/api";
import {
  canAccessTab,
  getFirstAllowedTab,
  hasAnyPermission,
  hasPermission,
} from "./lib/permissions";
import { swal } from "./lib/swal";
import type { AppSettings, SessionUser, SyncStatus, WeighTicket } from "./types/models";
import { TitleBar } from "./components/TitleBar";
import { SyncStatusBar } from "./components/SyncStatusBar";
import { AppLogo } from "./components/AppLogo";
import { PageLoader } from "./components/Loading";
import { LoginPage } from "./pages/LoginPage";
import { SetupWizardPage } from "./pages/SetupWizardPage";
import { DashboardPage } from "./pages/DashboardPage";
import { TradePage } from "./pages/TradePage";
import { PaymentsPage } from "./pages/PaymentsPage";
import { ProductsPage } from "./pages/ProductsPage";
import { CompaniesPage } from "./pages/CompaniesPage";
import { AccessControlPage } from "./pages/AccessControlPage";
import { SettingsPage } from "./pages/SettingsPage";
import { PdfReceiptModal } from "./components/PdfReceiptModal";

const WarehousePage = lazy(() =>
  import("./pages/WarehousePage").then((m) => ({ default: m.WarehousePage }))
);
const MillingPage = lazy(() =>
  import("./pages/MillingPage").then((m) => ({ default: m.MillingPage }))
);
const CustomMillingIntakePage = lazy(() =>
  import("./pages/CustomMillingIntakePage").then((m) => ({
    default: m.CustomMillingIntakePage,
  }))
);
const PublicStatusPage = lazy(() =>
  import("./pages/PublicStatusPage").then((m) => ({
    default: m.PublicStatusPage,
  }))
);
const ReportsPage = lazy(() =>
  import("./pages/ReportsPage").then((m) => ({ default: m.ReportsPage }))
);

function extractPublicStatusToken(): string | null {
  if (typeof window === "undefined") return null;
  const match = window.location.pathname.match(/^\/(?:q|status)\/([^/?#]+)/);
  return match ? decodeURIComponent(match[1]) : null;
}

export function App() {
  const publicToken = extractPublicStatusToken();
  if (publicToken) {
    return (
      <Suspense fallback={<PageLoader label="กำลังโหลดสถานะการฝากสีข้าว..." />}>
        <PublicStatusPage token={publicToken} />
      </Suspense>
    );
  }
  return <AuthenticatedApp />;
}

function AuthenticatedApp() {
  const caps = useCapabilities();
  const [user, setUser] = useState<SessionUser | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [publicMillName, setPublicMillName] = useState<string>("");
  const [isInitialized, setIsInitialized] = useState(true);
  const [booting, setBooting] = useState(true);
  const [activeTab, setActiveTab] = useState("dashboard");
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [forceCurrentPassword, setForceCurrentPassword] = useState("");
  const [forceNewPassword, setForceNewPassword] = useState("");
  const [forceConfirmPassword, setForceConfirmPassword] = useState("");
  const [changingPassword, setChangingPassword] = useState(false);
  const [pdfModal, setPdfModal] = useState<{
    ticket: WeighTicket;
    justPaid: boolean;
  } | null>(null);
  const [paymentRefresh, setPaymentRefresh] = useState(0);
  const [syncRefreshTick, setSyncRefreshTick] = useState(0);
  const [syncingNow, setSyncingNow] = useState(false);
  const [settingsInitialTab, setSettingsInitialTab] = useState<string | undefined>(undefined);
  const [syncStatus, setSyncStatus] = useState<SyncStatus>({
    mode: "offline",
    state: "offline",
    station_code: "",
    server_url: "",
    pending_count: 0,
    conflict_count: 0,
    last_synced_at: null,
    last_error: null,
  });
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({
    trade: true,
    production: true,
    master: true,
    system: true,
  });

  const toggleGroup = (key: string) => {
    setOpenGroups((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  // Global Alt+1..8 quick page navigation shortcuts
  useEffect(() => {
    if (!user || !isInitialized) return;
    const tabMap: Record<string, string> = {
      "1": "dashboard",
      "2": "buy",
      "3": "sell",
      "4": "payments",
      "5": "milling",
      "6": "warehouse",
      "7": "products",
      "8": "companies",
      "9": "reports",
      "0": "settings",
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.altKey && !e.ctrlKey && !e.metaKey && tabMap[e.key]) {
        const target = tabMap[e.key];
        if (!canAccessTab(user, target)) return;
        e.preventDefault();
        setActiveTab(target);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [user, isInitialized]);

  // Close mobile drawer on Escape
  useEffect(() => {
    if (!mobileMenuOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setMobileMenuOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [mobileMenuOpen]);

  useEffect(() => {
    if (isTauriRuntime()) {
      void import("@tauri-apps/api/window")
        .then(({ getCurrentWindow }) => getCurrentWindow().show())
        .catch(() => {});
    }

    const boot = async () => {
      try {
        const status = await api.getSetupStatus();
        setIsInitialized(status.is_initialized);
        if (status.is_initialized) {
          const [u, branding] = await Promise.all([
            api.getCurrentUser(),
            api.getPublicBranding(),
          ]);
          setPublicMillName(branding.mill_name);
          setUser(u);
          if (u && !u.must_change_password) {
            const s = await api.getSettings();
            setSettings(s);
            setActiveTab((prev) => (canAccessTab(u, prev) ? prev : getFirstAllowedTab(u)));
          }
        }
      } catch (err) {
        void swal.toastError(String(err));
      } finally {
        setBooting(false);
      }
    };
    void boot();
  }, []);

  // Handle Web session expiry cleanly
  useEffect(() => {
    if (caps.isDesktop) return;
    const onAuthExpired = () => {
      setUser(null);
      setSettings(null);
      setPdfModal(null);
      void swal.toastError("เซสชันหมดอายุ กรุณาเข้าสู่ระบบใหม่อีกครั้ง");
    };
    window.addEventListener("therice:auth-expired", onAuthExpired);
    return () => window.removeEventListener("therice:auth-expired", onAuthExpired);
  }, [caps.isDesktop]);

  // Subscribe to background sync worker events (Desktop Tauri) or SSE stream (Web)
  const refreshCurrentUser = async () => {
    try {
      const fresh = await api.getCurrentUser();
      if (!fresh) {
        setUser(null);
        setPdfModal(null);
        void swal.toastError("เซสชันหมดอายุหรือบัญชีถูกระงับการใช้งาน กรุณาเข้าสู่ระบบใหม่");
        return;
      }
      setUser(fresh);
      setActiveTab((prev) => (canAccessTab(fresh, prev, caps) ? prev : getFirstAllowedTab(fresh, caps)));
    } catch {
      // Ignore transient network errors during background refresh
    }
  };

  // On Desktop (Tauri), load minimal public connection status & subscribe to sync:status
  // even before login so LoginPage can display the exact same SyncStatusBar.
  useEffect(() => {
    if (!isTauriRuntime() || !isInitialized || user) return;
    let active = true;
    void api
      .getPublicSyncStatus()
      .then((st) => {
        if (active) setSyncStatus(st);
      })
      .catch(() => {});

    let unlisten: (() => void) | null = null;
    void import("@tauri-apps/api/event").then(({ listen }) => {
      if (!active) return;
      void listen<SyncStatus>("sync:status", (ev) => {
        if (active) setSyncStatus(ev.payload);
      })
        .then((u) => {
          unlisten = u;
        })
        .catch(() => {});
    });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [isInitialized, user]);

  useEffect(() => {
    if (!user || !isInitialized) return;
    let active = true;

    if (!isTauriRuntime()) {
      const token = getWebAccessToken();
      if (!token) return;
      const base = getWebApiBaseUrl();
      const url = `${base}/api/v1/sync/stream?access_token=${encodeURIComponent(token)}`;
      const es = new EventSource(url);
      es.addEventListener("sync_update", () => {
        if (!active) return;
        setPaymentRefresh((n) => n + 1);
        setSyncRefreshTick((n) => n + 1);
        window.dispatchEvent(new CustomEvent("therice:sync-updated"));
        void refreshCurrentUser();
      });
      return () => {
        active = false;
        es.close();
      };
    }

    void api
      .getSyncStatus()
      .then((st) => {
        if (active) setSyncStatus(st);
      })
      .catch(() => {});

    const unlisteners: Array<() => void> = [];
    void import("@tauri-apps/api/event").then(({ listen }) => {
      if (!active) return;
      void listen<SyncStatus>("sync:status", (ev) => {
        if (active) setSyncStatus(ev.payload);
      })
        .then((u) => unlisteners.push(u))
        .catch(() => {});

      void listen<{ tables: string[]; applied_count: number }>("sync:data_updated", (ev) => {
        if (!active) return;
        setPaymentRefresh((n) => n + 1);
        setSyncRefreshTick((n) => n + 1);
        window.dispatchEvent(new CustomEvent("therice:sync-updated", { detail: ev.payload }));
        const tables = ev.payload?.tables ?? [];
        if (tables.length === 0 || tables.includes("users") || tables.includes("roles")) {
          void refreshCurrentUser();
        }
      })
        .then((u) => unlisteners.push(u))
        .catch(() => {});

      void listen<number>("sync:conflict", (ev) => {
        if (!active) return;
        void swal.toastError(
          `พบความขัดแย้งของข้อมูล ${ev.payload} รายการ กรุณาตรวจสอบในหน้าตั้งค่า`
        );
      })
        .then((u) => unlisteners.push(u))
        .catch(() => {});
    });

    return () => {
      active = false;
      unlisteners.forEach((u) => u());
    };
  }, [user, isInitialized]);

  const handleSyncNow = async () => {
    if (syncingNow) return;
    setSyncingNow(true);
    try {
      const next = await api.triggerSyncNow();
      setSyncStatus(next);
      void swal.toastSuccess("ซิงค์ข้อมูลกับ Cloud เรียบร้อยแล้ว");
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setSyncingNow(false);
    }
  };

  const handleOpenSyncSettings = (section: "sync" | "conflicts") => {
    setSettingsInitialTab(section);
    setActiveTab("settings");
  };

  const handleSetupCompleted = async (u: SessionUser) => {
    const s = await api.getSettings();
    setIsInitialized(true);
    setPublicMillName(s.mill_name);
    setUser(u);
    setSettings(s);
    setActiveTab("dashboard");
  };

  const handleFactoryReset = () => {
    setUser(null);
    setSettings(null);
    setPublicMillName("");
    setPdfModal(null);
    setIsInitialized(false);
  };

  const handleLogin = async (u: SessionUser) => {
    setUser(u);
    if (u.must_change_password) {
      setSettings(null);
      return;
    }
    const s = await api.getSettings();
    setPublicMillName(s.mill_name);
    setSettings(s);
    setActiveTab(getFirstAllowedTab(u));
  };

  const handleForcePasswordSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (changingPassword) return;
    if (forceNewPassword.length < 4) {
      void swal.alertError("รหัสผ่านสั้นเกินไป", "รหัสผ่านใหม่ต้องมีอย่างน้อย 4 ตัวอักษร");
      return;
    }
    if (forceNewPassword !== forceConfirmPassword) {
      void swal.alertError("รหัสผ่านไม่ตรงกัน", "กรุณายืนยันรหัสผ่านใหม่ให้ตรงกัน");
      return;
    }
    setChangingPassword(true);
    try {
      const updatedUser = await api.changePassword(forceCurrentPassword, forceNewPassword);
      const s = await api.getSettings();
      setForceCurrentPassword("");
      setForceNewPassword("");
      setForceConfirmPassword("");
      setUser(updatedUser);
      setPublicMillName(s.mill_name);
      setSettings(s);
      setActiveTab(getFirstAllowedTab(updatedUser));
      void swal.toastSuccess("เปลี่ยนรหัสผ่านเรียบร้อยแล้ว");
    } catch (err) {
      void swal.alertError("เปลี่ยนรหัสผ่านไม่สำเร็จ", String(err));
    } finally {
      setChangingPassword(false);
    }
  };

  const handleUserUpdated = (u: SessionUser) => {
    setUser(u);
    setActiveTab((prev) => (canAccessTab(u, prev, caps) ? prev : getFirstAllowedTab(u, caps)));
  };

  const handleLogout = async () => {
    const ok = await swal.confirm({
      title: "ออกจากระบบ?",
      text: "คุณต้องการออกจากระบบใช่หรือไม่",
      confirmText: "ออกจากระบบ",
    });
    if (!ok) return;
    await api.logout();
    setUser(null);
    setPdfModal(null);
    void swal.toastInfo("ออกจากระบบเรียบร้อยแล้ว");
  };

  if (booting) {
    return (
      <div className="flex h-screen flex-col overflow-hidden bg-gradient-to-br from-[#f7f6f3] to-[#efeae0]">
        <TitleBar />
        <div className="flex flex-1 flex-col items-center justify-center gap-2.5">
          <AppLogo size={64} className="drop-shadow-md" />
          <div className="text-xl font-bold tracking-tight text-stone-900">
            The Rice
          </div>
          <div className="inline-flex items-center gap-2 text-[13px] text-stone-600">
            <span
              aria-hidden="true"
              className="h-3.5 w-3.5 shrink-0 rounded-full border-2 border-stone-300 border-t-amber-700 animate-spin motion-reduce:animate-none"
            />
            <span>กำลังเชื่อมต่อฐานข้อมูลโรงสีข้าว...</span>
          </div>
        </div>
      </div>
    );
  }

  if (!isInitialized) {
    return <SetupWizardPage onSetupCompleted={(u) => void handleSetupCompleted(u)} />;
  }

  if (!user) {
    return (
      <LoginPage
        syncStatus={caps.isDesktop ? syncStatus : undefined}
        onLoginSuccess={(u) => void handleLogin(u)}
      />
    );
  }

  if (user.must_change_password) {
    return (
      <div className="flex h-screen flex-col overflow-hidden bg-[#f7f6f3] text-stone-900">
        <TitleBar millName={publicMillName || undefined} user={user} />
        <main className="flex flex-1 items-center justify-center p-6">
          <div className="w-full max-w-md rounded-2xl border border-stone-200/90 bg-white p-7 shadow-sm">
            <div className="mb-5 flex items-center gap-3">
              <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-amber-100 text-amber-800">
                <Lock className="h-5 w-5" />
              </div>
              <div>
                <h1 className="text-lg font-bold text-stone-900">
                  จำเป็นต้องเปลี่ยนรหัสผ่านใหม่
                </h1>
                <p className="text-xs text-stone-600">
                  บัญชี {user.full_name} ({user.username}) ต้องตั้งรหัสผ่านใหม่ก่อนเข้าใช้งานระบบ
                </p>
              </div>
            </div>

            <form onSubmit={(e) => void handleForcePasswordSubmit(e)} className="space-y-4">
              <div>
                <label
                  htmlFor="force-current-pw"
                  className="mb-1.5 block text-xs font-semibold text-stone-700"
                >
                  รหัสผ่านปัจจุบัน (รหัสชั่วคราว)
                </label>
                <input
                  id="force-current-pw"
                  type="password"
                  value={forceCurrentPassword}
                  onChange={(e) => setForceCurrentPassword(e.target.value)}
                  className="w-full rounded-xl border border-stone-300 bg-stone-50/70 px-3.5 py-2.5 text-sm text-stone-900 focus:border-amber-700 focus:bg-white focus:outline-none focus:ring-2 focus:ring-amber-600/20"
                  required
                  autoFocus
                />
              </div>

              <div>
                <label
                  htmlFor="force-new-pw"
                  className="mb-1.5 block text-xs font-semibold text-stone-700"
                >
                  รหัสผ่านใหม่ (อย่างน้อย 4 ตัวอักษร)
                </label>
                <input
                  id="force-new-pw"
                  type="password"
                  value={forceNewPassword}
                  onChange={(e) => setForceNewPassword(e.target.value)}
                  className="w-full rounded-xl border border-stone-300 bg-stone-50/70 px-3.5 py-2.5 text-sm text-stone-900 focus:border-amber-700 focus:bg-white focus:outline-none focus:ring-2 focus:ring-amber-600/20"
                  minLength={4}
                  required
                />
              </div>

              <div>
                <label
                  htmlFor="force-confirm-pw"
                  className="mb-1.5 block text-xs font-semibold text-stone-700"
                >
                  ยืนยันรหัสผ่านใหม่
                </label>
                <input
                  id="force-confirm-pw"
                  type="password"
                  value={forceConfirmPassword}
                  onChange={(e) => setForceConfirmPassword(e.target.value)}
                  className="w-full rounded-xl border border-stone-300 bg-stone-50/70 px-3.5 py-2.5 text-sm text-stone-900 focus:border-amber-700 focus:bg-white focus:outline-none focus:ring-2 focus:ring-amber-600/20"
                  minLength={4}
                  required
                />
              </div>

              <div className="flex items-center gap-2.5 pt-2">
                <button
                  type="button"
                  onClick={() => void handleLogout()}
                  className="flex-1 rounded-xl border border-stone-300 bg-white py-2.5 text-sm font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer transition"
                >
                  ออกจากระบบ
                </button>
                <button
                  type="submit"
                  disabled={changingPassword}
                  className="flex-1 rounded-xl bg-amber-700 py-2.5 text-sm font-bold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer transition"
                >
                  {changingPassword ? "กำลังบันทึก..." : "บันทึกรหัสผ่านใหม่"}
                </button>
              </div>
            </form>
          </div>
        </main>
      </div>
    );
  }

  if (!settings) {
    return (
      <LoginPage
        syncStatus={caps.isDesktop ? syncStatus : undefined}
        onLoginSuccess={(u) => void handleLogin(u)}
      />
    );
  }

  const navGroups = [
    {
      key: "trade",
      label: "งานชั่งและซื้อขาย",
      icon: Scale,
      items: [
        { id: "buy", label: "รับซื้อเข้า (BUY)", icon: ArrowDownLeft, dot: "bg-emerald-500" },
        { id: "sell", label: "ขายออก (SELL)", icon: ArrowUpRight, dot: "bg-blue-500" },
        { id: "payments", label: "การเงิน (จ่าย/รับเงิน)", icon: Banknote, dot: "bg-amber-500" },
      ],
    },
    {
      key: "production",
      label: "โรงสีและคลังสินค้า",
      icon: Layers,
      items: [
        { id: "milling", label: "สีข้าว / โรงสี", icon: Factory },
        { id: "custom_milling", label: "รับฝากสีข้าว (คิว/QR)", icon: QrCode },
        { id: "warehouse", label: "คลังสินค้า / โกดัง", icon: Warehouse },
      ],
    },
    {
      key: "master",
      label: "ข้อมูลหลัก (Master Data)",
      icon: Database,
      items: [
        { id: "products", label: "จัดการสินค้า", icon: Package },
        { id: "companies", label: "จัดการคู่ค้า / บริษัท", icon: Building2 },
      ],
    },
    {
      key: "system",
      label: "รายงานและตั้งค่าระบบ",
      icon: SlidersHorizontal,
      items: [
        { id: "reports", label: "รายงานกราฟ & Excel", icon: BarChart3 },
        { id: "access", label: "ผู้ใช้งานและสิทธิ์", icon: Shield },
        { id: "settings", label: "ตั้งค่า & ความปลอดภัย", icon: Settings },
      ],
    },
  ];

  const visibleNavGroups = navGroups
    .map((g) => ({
      ...g,
      items: g.items.filter((item) => canAccessTab(user, item.id, caps)),
    }))
    .filter((g) => g.items.length > 0);
  const canViewDashboard = canAccessTab(user, "dashboard", caps);

  const selectTab = (tabId: string) => {
    setActiveTab(tabId);
    setMobileMenuOpen(false);
  };

  const todayThaiLabel = new Intl.DateTimeFormat("th-TH", {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(new Date());

  const sidebarContent = (
    <>
      <div className="border-b border-stone-200/80 p-3.5">
        <div className="rounded-2xl border border-stone-200/90 bg-white/95 p-3 shadow-2xs">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2.5 min-w-0">
              <AppLogo size={36} className="drop-shadow-xs shrink-0" />
              <div className="min-w-0">
                <div className="text-sm font-bold text-stone-900 truncate">
                  The Rice
                </div>
                <div className="text-[11px] text-stone-500 truncate">
                  {settings.mill_name}
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setMobileMenuOpen(false)}
              aria-label="ปิดเมนูนำทาง"
              className="lg:hidden flex h-9 w-9 shrink-0 items-center justify-center rounded-lg text-stone-500 hover:bg-stone-100 hover:text-stone-900 cursor-pointer"
            >
              <X aria-hidden="true" className="h-5 w-5" />
            </button>
          </div>
          <div className="mt-2.5 flex items-center justify-between border-t border-stone-100 pt-2 text-[11px] text-stone-600">
            <span className="inline-flex items-center gap-1">
              <CalendarDays aria-hidden="true" className="h-3 w-3 text-amber-700" />
              {todayThaiLabel}
            </span>
            {caps.isWeb && caps.readOnlyMode ? (
              <span className="inline-flex items-center gap-1 font-semibold text-amber-800">
                <Eye aria-hidden="true" className="h-3 w-3" />
                ดูข้อมูลเท่านั้น
              </span>
            ) : (
              <span className="inline-flex items-center gap-1 font-semibold text-emerald-700">
                <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
                พร้อมใช้งาน
              </span>
            )}
          </div>
        </div>
      </div>

      <nav aria-label="เมนูหลัก" className="flex-1 space-y-2 p-3 overflow-y-auto">
        {canViewDashboard && (
          <>
            <button
              type="button"
              onClick={() => selectTab("dashboard")}
              className={`flex w-full min-h-[42px] items-center gap-2.5 rounded-xl px-3.5 py-2.5 text-sm font-semibold transition cursor-pointer ${
                activeTab === "dashboard"
                  ? "bg-amber-700 text-white shadow-xs"
                  : "text-stone-700 hover:bg-stone-200/70 hover:text-stone-900"
              }`}
            >
              <LayoutDashboard aria-hidden="true" className="h-4 w-4 shrink-0" />
              ภาพรวมวันนี้
            </button>

            <div className="my-1 border-t border-stone-200/80" />
          </>
        )}

        {visibleNavGroups.map((group) => {
          const GroupIcon = group.icon;
          const isOpen = openGroups[group.key] ?? true;
          const hasActiveChild = group.items.some((i) => i.id === activeTab);

          return (
            <div key={group.key} className="space-y-1">
              <button
                type="button"
                onClick={() => toggleGroup(group.key)}
                aria-expanded={isOpen}
                className={`flex w-full items-center justify-between rounded-xl px-3 py-2 text-xs font-bold transition cursor-pointer ${
                  hasActiveChild && !isOpen
                    ? "bg-amber-100/80 text-amber-900"
                    : "text-stone-600 hover:bg-stone-200/60 hover:text-stone-900"
                }`}
              >
                <span className="flex items-center gap-2">
                  <GroupIcon aria-hidden="true" className="h-3.5 w-3.5 text-amber-700" />
                  {group.label}
                  {hasActiveChild && !isOpen && (
                    <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-amber-600" />
                  )}
                </span>
                <ChevronDown
                  aria-hidden="true"
                  className={`h-3.5 w-3.5 text-stone-400 transition-transform duration-200 ${
                    isOpen ? "rotate-0" : "-rotate-90"
                  }`}
                />
              </button>

              <div
                className={`grid transition-all duration-200 ease-out ${
                  isOpen ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"
                }`}
              >
                <div className="overflow-hidden">
                  <div className="ml-4 space-y-0.5 border-l-2 border-stone-300/70 pl-2.5 py-0.5">
                    {group.items.map((item) => {
                      const Icon = item.icon;
                      const active = activeTab === item.id;
                      return (
                        <button
                          type="button"
                          key={item.id}
                          onClick={() => selectTab(item.id)}
                          className={`flex w-full min-h-[40px] items-center justify-between rounded-xl px-3 py-2 text-[13px] font-semibold transition cursor-pointer ${
                            active
                              ? "bg-amber-700 text-white shadow-xs"
                              : "text-stone-700 hover:bg-stone-200/70 hover:text-stone-900"
                          }`}
                        >
                          <span className="flex items-center gap-2.5 truncate">
                            <Icon aria-hidden="true" className="h-4 w-4 shrink-0" />
                            <span className="truncate">{item.label}</span>
                          </span>
                          {"dot" in item && typeof item.dot === "string" && item.dot && !active && (
                            <span
                              aria-hidden="true"
                              className={`h-1.5 w-1.5 rounded-full shrink-0 ${item.dot}`}
                            />
                          )}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>
            </div>
          );
        })}
      </nav>

      <div className="border-t border-stone-200/90 p-3">
        <div className="mb-2.5 rounded-xl bg-white/80 border border-stone-200/80 px-3 py-2">
          <div className="text-xs font-bold text-stone-900 truncate">{user.full_name}</div>
          <div className="text-[11px] font-medium text-amber-700 truncate">
            {user.role_name}
          </div>
        </div>
        <button
          type="button"
          onClick={() => void handleLogout()}
          className="flex w-full min-h-[40px] items-center justify-center gap-2 rounded-xl border border-stone-300/90 bg-white py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer transition"
        >
          <LogOut aria-hidden="true" className="h-3.5 w-3.5" />
          ออกจากระบบ
        </button>
        {caps.isDesktop && (
          <div className="mt-2 text-center text-[10px] text-stone-500 font-mono-num">
            Alt+1-0 เปลี่ยนหน้า • F2 ชั่งเข้า • F11 เต็มจอ
          </div>
        )}
      </div>
    </>
  );

  return (
    <div className="flex h-dvh flex-col overflow-hidden bg-[#f7f6f3] text-stone-900">
      <TitleBar millName={settings.mill_name} user={user} />

      {/* Mobile / Tablet Top Bar */}
      <header className="lg:hidden flex h-14 shrink-0 items-center justify-between gap-3 border-b border-stone-200/90 bg-[#efede8] px-3">
        <div className="flex items-center gap-2.5 min-w-0">
          <button
            type="button"
            onClick={() => setMobileMenuOpen(true)}
            aria-label="เปิดเมนูนำทาง"
            aria-expanded={mobileMenuOpen}
            className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl border border-stone-300/80 bg-white text-stone-800 hover:bg-stone-100 cursor-pointer"
          >
            <Menu aria-hidden="true" className="h-5 w-5" />
          </button>
          <div className="flex items-center gap-2 min-w-0">
            <AppLogo size={28} className="shrink-0" />
            <div className="min-w-0">
              <div className="text-sm font-bold text-stone-900 truncate leading-tight">
                {settings.mill_name || "The Rice"}
              </div>
              <div className="text-[11px] text-stone-600 truncate">
                {user.full_name}
              </div>
            </div>
          </div>
        </div>
        {caps.isWeb && caps.readOnlyMode && (
          <span className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-amber-300 bg-amber-50 px-2.5 py-1 text-[11px] font-bold text-amber-900">
            <Eye aria-hidden="true" className="h-3 w-3" />
            ดูข้อมูล
          </span>
        )}
      </header>

      <div className="flex flex-1 min-h-0 overflow-hidden">
        {/* Desktop Sidebar */}
        <aside className="hidden lg:flex w-64 shrink-0 flex-col border-r border-stone-200/90 bg-[#efede8]/75">
          {sidebarContent}
        </aside>

        {/* Mobile Slide-Over Drawer */}
        {mobileMenuOpen && (
          <div
            className="fixed inset-0 z-50 flex lg:hidden"
            role="dialog"
            aria-modal="true"
            aria-label="เมนูนำทาง"
          >
            <div
              className="fixed inset-0 bg-stone-950/45 backdrop-blur-[1px]"
              onClick={() => setMobileMenuOpen(false)}
            />
            <aside className="relative z-10 flex w-72 max-w-[85vw] flex-col border-r border-stone-200 bg-[#efede8] shadow-2xl">
              {sidebarContent}
            </aside>
          </div>
        )}

        <main className="flex-1 min-w-0 overflow-y-auto p-4 sm:p-6">
          {user.must_change_password && activeTab !== "settings" && (
            <div className="mb-5 flex items-center justify-between rounded-2xl border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-900">
              <div className="flex items-center gap-2">
                <AlertTriangle className="h-4 w-4 text-amber-700 shrink-0" />
                <span>
                  คุณกำลังใช้งานรหัสผ่านเริ่มต้น เพื่อความปลอดภัยกรุณาเปลี่ยนรหัสผ่านใหม่
                </span>
              </div>
              <button
                onClick={() => setActiveTab("settings")}
                className="rounded-xl bg-amber-700 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-amber-800 cursor-pointer"
              >
                เปลี่ยนรหัสผ่านตอนนี้
              </button>
            </div>
          )}

          {activeTab === "dashboard" && canAccessTab(user, "dashboard", caps) && (
            <DashboardPage
              key={`dash-${syncRefreshTick}`}
              user={user}
              onNavigate={(tab) => {
                if (canAccessTab(user, tab, caps)) setActiveTab(tab);
              }}
              onOpenPdf={(t) => setPdfModal({ ticket: t, justPaid: false })}
            />
          )}
          {activeTab === "buy" && canAccessTab(user, "buy", caps) && (
            <TradePage
              transactionType="buy"
              user={user}
              settings={settings}
              onOpenPdf={(t) => setPdfModal({ ticket: t, justPaid: false })}
            />
          )}
          {activeTab === "sell" && canAccessTab(user, "sell", caps) && (
            <TradePage
              transactionType="sell"
              user={user}
              settings={settings}
              onOpenPdf={(t) => setPdfModal({ ticket: t, justPaid: false })}
            />
          )}
          {activeTab === "payments" && canAccessTab(user, "payments", caps) && (
            <PaymentsPage
              user={user}
              refreshSignal={paymentRefresh}
              onOpenPdf={(t, justPaid = false) => setPdfModal({ ticket: t, justPaid })}
            />
          )}
          {activeTab === "milling" && canAccessTab(user, "milling", caps) && (
            <Suspense fallback={<PageLoader label="กำลังโหลดระบบโรงสี..." />}>
              <MillingPage user={user} settings={settings} syncRefreshTick={syncRefreshTick} />
            </Suspense>
          )}
          {activeTab === "custom_milling" && canAccessTab(user, "custom_milling", caps) && (
            <Suspense fallback={<PageLoader label="กำลังโหลดระบบรับฝากสีข้าว..." />}>
              <CustomMillingIntakePage
                user={user}
                settings={settings}
                syncRefreshTick={syncRefreshTick}
              />
            </Suspense>
          )}
          {activeTab === "warehouse" && canAccessTab(user, "warehouse", caps) && (
            <Suspense fallback={<PageLoader label="กำลังโหลดข้อมูลคลังสินค้าและกราฟ..." />}>
              <WarehousePage user={user} />
            </Suspense>
          )}
          {activeTab === "reports" && canAccessTab(user, "reports", caps) && (
            <Suspense fallback={<PageLoader label="กำลังโหลดรายงานและกราฟ..." />}>
              <ReportsPage user={user} settings={settings} />
            </Suspense>
          )}
          {activeTab === "products" && canAccessTab(user, "products", caps) && <ProductsPage user={user} />}
          {activeTab === "companies" && canAccessTab(user, "companies", caps) && <CompaniesPage user={user} />}
          {activeTab === "access" && canAccessTab(user, "access", caps) && (
            <AccessControlPage user={user} onUserUpdated={handleUserUpdated} />
          )}
          {activeTab === "settings" && (
            <SettingsPage
              user={user}
              settings={settings}
              initialTab={settingsInitialTab}
              syncStatus={syncStatus}
              onSyncStatusChange={setSyncStatus}
              onSettingsUpdated={setSettings}
              onUserUpdated={handleUserUpdated}
              onSessionRefresh={refreshCurrentUser}
              onFactoryReset={handleFactoryReset}
            />
          )}
        </main>
      </div>

      {caps.isDesktop && (
        <SyncStatusBar
          status={syncStatus}
          syncingNow={syncingNow}
          canManageSync={hasPermission(user, "settings.general")}
          canViewConflicts={hasAnyPermission(user, ["settings.general", "settings.audit"])}
          onSyncNow={() => void handleSyncNow()}
          onOpenSyncSettings={handleOpenSyncSettings}
        />
      )}

      {pdfModal && (
        <PdfReceiptModal
          ticket={pdfModal.ticket}
          settings={settings}
          user={user}
          justPaid={pdfModal.justPaid}
          onTicketUpdated={(updated) => {
            setPdfModal({ ticket: updated, justPaid: true });
            setPaymentRefresh((n) => n + 1);
          }}
          onClose={() => setPdfModal(null)}
        />
      )}
    </div>
  );
}

export default App;
