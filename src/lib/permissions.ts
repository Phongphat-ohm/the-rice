import type { SessionUser } from "../types/models";
import { getCapabilities, type RuntimeCapabilities } from "./api";

export const CUSTOM_MILLING_PERMISSIONS = {
  VIEW: "custom_milling.view",
  INTAKE: "custom_milling.intake",
  MILL: "custom_milling.mill",
  PICKUP: "custom_milling.pickup",
  VOID: "custom_milling.void",
  REPORT: "custom_milling.report",
} as const;

export const TAB_PERMISSION_MAP: Record<string, string | string[] | null> = {
  dashboard: "dashboard.view",
  buy: "buy.view",
  sell: "sell.view",
  payments: "payments.view",
  milling: ["milling.view", CUSTOM_MILLING_PERMISSIONS.MILL, CUSTOM_MILLING_PERMISSIONS.VIEW],
  custom_milling: CUSTOM_MILLING_PERMISSIONS.VIEW,
  warehouse: "warehouse.view",
  products: "products.view",
  companies: "companies.view",
  reports: ["reports.view", CUSTOM_MILLING_PERMISSIONS.REPORT],
  access: ["settings.users", "settings.roles"],
  settings: null, // Everyone can access Settings (at minimum "Change Password")
};

const TAB_FALLBACK_ORDER = [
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
];

export function hasPermission(user: SessionUser | null | undefined, permission: string): boolean {
  if (!user) return false;
  if (user.is_super_admin) return true;
  return Array.isArray(user.permissions) && user.permissions.includes(permission);
}

export function hasAnyPermission(
  user: SessionUser | null | undefined,
  permissions: string[]
): boolean {
  if (!user) return false;
  if (user.is_super_admin) return true;
  if (!Array.isArray(user.permissions)) return false;
  return permissions.some((p) => user.permissions.includes(p));
}

export function canAccessTab(
  user: SessionUser | null | undefined,
  tabId: string,
  capabilities: RuntimeCapabilities = getCapabilities()
): boolean {
  if (!user) return false;
  if (!capabilities.supportedTabs.includes(tabId)) return false;
  const required = TAB_PERMISSION_MAP[tabId];
  if (!required) return true;
  if (Array.isArray(required)) return hasAnyPermission(user, required);
  return hasPermission(user, required);
}

export function getFirstAllowedTab(
  user: SessionUser | null | undefined,
  capabilities: RuntimeCapabilities = getCapabilities()
): string {
  for (const tab of TAB_FALLBACK_ORDER) {
    if (canAccessTab(user, tab, capabilities)) return tab;
  }
  return "settings";
}
