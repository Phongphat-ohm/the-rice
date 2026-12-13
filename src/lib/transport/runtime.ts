import { useSyncExternalStore } from "react";
import type { RuntimeCapabilities, WebConfigPayload } from "./types";

const DESKTOP_TABS = [
  "dashboard",
  "buy",
  "sell",
  "payments",
  "milling",
  "warehouse",
  "products",
  "companies",
  "reports",
  "access",
  "settings",
] as const;

const WEB_TABS = [
  "dashboard",
  "buy",
  "sell",
  "payments",
  "warehouse",
  "products",
  "companies",
  "reports",
  "settings",
] as const;

export function isTauriRuntime(): boolean {
  if (import.meta.env.VITE_APP_TARGET === "web") {
    return false;
  }
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const DESKTOP_CAPABILITIES: RuntimeCapabilities = {
  isDesktop: true,
  isWeb: false,
  readOnlyMode: false,
  canWeigh: true,
  canWritePayments: true,
  canWriteMaster: true,
  canWriteWarehouses: true,
  canWriteStock: true,
  canWriteMilling: true,
  canWriteSettings: true,
  canManageUsers: true,
  canExportFiles: true,
  supportedTabs: DESKTOP_TABS,
};

const DEFAULT_WEB_CAPABILITIES: RuntimeCapabilities = {
  isDesktop: false,
  isWeb: true,
  readOnlyMode: true,
  canWeigh: false,
  canWritePayments: false,
  canWriteMaster: false,
  canWriteWarehouses: false,
  canWriteStock: false,
  canWriteMilling: false,
  canWriteSettings: false,
  canManageUsers: false,
  canExportFiles: true,
  supportedTabs: WEB_TABS,
};

let currentCapabilities: RuntimeCapabilities = isTauriRuntime()
  ? DESKTOP_CAPABILITIES
  : DEFAULT_WEB_CAPABILITIES;

const listeners = new Set<() => void>();

function notify() {
  listeners.forEach((fn) => fn());
}

export function getCapabilities(): RuntimeCapabilities {
  return currentCapabilities;
}

export function updateCapabilitiesFromWebConfig(cfg: WebConfigPayload): void {
  if (isTauriRuntime()) return;
  currentCapabilities = {
    isDesktop: false,
    isWeb: true,
    readOnlyMode: cfg.read_only_mode,
    canWeigh: Boolean(cfg.capabilities?.weigh),
    canWritePayments: Boolean(cfg.capabilities?.payments),
    canWriteMaster: Boolean(cfg.capabilities?.master),
    canWriteWarehouses: Boolean(cfg.capabilities?.warehouses),
    canWriteStock: Boolean(cfg.capabilities?.stock_adjust),
    canWriteMilling: Boolean(cfg.capabilities?.milling),
    canWriteSettings: Boolean(cfg.capabilities?.settings),
    canManageUsers: Boolean(cfg.capabilities?.users),
    canExportFiles: cfg.capabilities?.exports !== false,
    supportedTabs: WEB_TABS,
  };
  notify();
}

export function subscribeCapabilities(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useCapabilities(): RuntimeCapabilities {
  return useSyncExternalStore(subscribeCapabilities, getCapabilities, getCapabilities);
}

const WEB_API_URL_STORAGE_KEY = "therice_web_api_url";

export function getWebApiBaseUrl(): string {
  if (typeof window !== "undefined") {
    const saved = window.localStorage.getItem(WEB_API_URL_STORAGE_KEY);
    if (saved && saved.trim()) {
      return saved.trim().replace(/\/+$/, "");
    }
  }
  const envUrl = import.meta.env.VITE_API_BASE_URL;
  if (typeof envUrl === "string" && envUrl.trim()) {
    return envUrl.trim().replace(/\/+$/, "");
  }
  return "";
}

export function setWebApiBaseUrl(url: string): void {
  if (typeof window === "undefined") return;
  const trimmed = url.trim().replace(/\/+$/, "");
  if (!trimmed) {
    window.localStorage.removeItem(WEB_API_URL_STORAGE_KEY);
  } else {
    window.localStorage.setItem(WEB_API_URL_STORAGE_KEY, trimmed);
  }
}
