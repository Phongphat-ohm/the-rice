import { useSyncExternalStore } from "react";
import type { RuntimeCapabilities, WebConfigPayload } from "./types";

const DESKTOP_TABS = [
  "dashboard",
  "buy",
  "sell",
  "payments",
  "milling",
  "custom_milling",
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
  "milling",
  "custom_milling",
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
  canWriteCustomMilling: true,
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
  canWriteCustomMilling: false,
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
    canWriteCustomMilling: Boolean(cfg.capabilities?.custom_milling ?? !cfg.read_only_mode),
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

const LEGACY_WEB_API_URL_STORAGE_KEY = "therice_web_api_url";

// Purge any previously stored custom server URL so Web View only connects to the single locked endpoint
if (typeof window !== "undefined") {
  try {
    window.localStorage.removeItem(LEGACY_WEB_API_URL_STORAGE_KEY);
  } catch {
    // Ignore storage access errors
  }
}

const LOCKED_WEB_API_BASE_URL: string =
  typeof import.meta.env.VITE_API_BASE_URL === "string"
    ? import.meta.env.VITE_API_BASE_URL.trim().replace(/\/+$/, "")
    : "";

export function getWebApiBaseUrl(): string {
  return LOCKED_WEB_API_BASE_URL;
}
