import { useEffect, useState } from "react";
import { Shield, Users } from "lucide-react";
import { api, getCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import type { SessionUser } from "../types/models";
import { UsersManagementPanel } from "../components/settings/UsersManagementPanel";
import { RolesManagementPanel } from "../components/settings/RolesManagementPanel";

interface Props {
  user: SessionUser;
  onUserUpdated: (u: SessionUser) => void;
}

export function AccessControlPage({ user, onUserUpdated }: Props) {
  const caps = getCapabilities();
  const canUsers = caps.canManageUsers && hasPermission(user, "settings.users");
  const canRoles = caps.canManageUsers && hasPermission(user, "settings.roles");
  const [subTab, setSubTab] = useState<"users" | "roles">(canUsers ? "users" : "roles");

  useEffect(() => {
    if (subTab === "users" && !canUsers && canRoles) setSubTab("roles");
    if (subTab === "roles" && !canRoles && canUsers) setSubTab("users");
  }, [subTab, canUsers, canRoles]);

  const handleSessionRefresh = async () => {
    try {
      const fresh = await api.getCurrentUser();
      if (fresh) onUserUpdated(fresh);
    } catch {
      // Ignore refresh error
    }
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-bold text-stone-900">
            <Shield className="h-6 w-6 text-amber-700" />
            ผู้ใช้งาน บทบาท และสิทธิ์
          </h1>
          <p className="text-sm text-stone-500">
            จัดการบัญชีผู้ใช้งาน สร้างและกำหนดชุดสิทธิ์ของแต่ละบทบาท พร้อมปรับสิทธิ์เฉพาะรายบุคคล
          </p>
        </div>

        <div className="inline-flex rounded-xl bg-stone-200/80 p-1">
          {canUsers && (
            <button
              type="button"
              onClick={() => setSubTab("users")}
              className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition cursor-pointer ${
                subTab === "users"
                  ? "bg-white text-stone-900 shadow-2xs"
                  : "text-stone-600 hover:text-stone-900"
              }`}
            >
              <Users className="h-4 w-4 text-amber-700" />
              ผู้ใช้งานระบบ
            </button>
          )}
          {canRoles && (
            <button
              type="button"
              onClick={() => setSubTab("roles")}
              className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition cursor-pointer ${
                subTab === "roles"
                  ? "bg-white text-stone-900 shadow-2xs"
                  : "text-stone-600 hover:text-stone-900"
              }`}
            >
              <Shield className="h-4 w-4 text-amber-700" />
              บทบาทและสิทธิ์ (Roles)
            </button>
          )}
        </div>
      </div>

      {subTab === "users" && canUsers && (
        <UsersManagementPanel user={user} onSessionRefresh={handleSessionRefresh} />
      )}
      {subTab === "roles" && canRoles && (
        <RolesManagementPanel user={user} onSessionRefresh={handleSessionRefresh} />
      )}
    </div>
  );
}
