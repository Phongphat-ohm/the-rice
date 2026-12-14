import { useEffect, useMemo, useState } from "react";
import {
  CheckSquare,
  Lock,
  Plus,
  Save,
  Search,
  Shield,
  ShieldCheck,
  Square,
  Trash2,
  Users,
} from "lucide-react";
import { api } from "../../lib/api";
import { hasPermission } from "../../lib/permissions";
import { swal } from "../../lib/swal";
import type { PermissionDef, RoleInfo, SessionUser } from "../../types/models";
import { Spinner } from "../Loading";

interface Props {
  user: SessionUser;
  onSessionRefresh: () => Promise<void>;
}

interface PermissionGroup {
  group: string;
  groupLabel: string;
  items: PermissionDef[];
}

export function RolesManagementPanel({ user, onSessionRefresh }: Props) {
  const [roles, setRoles] = useState<RoleInfo[]>([]);
  const [permissions, setPermissions] = useState<PermissionDef[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  const [selectedRoleId, setSelectedRoleId] = useState<number | "new" | null>(null);
  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [selectedPerms, setSelectedPerms] = useState<Set<string>>(new Set());
  const [permSearch, setPermSearch] = useState("");

  const loadData = async (keepSelection?: number | "new" | null) => {
    setLoading(true);
    try {
      const [roleList, permList] = await Promise.all([
        api.listRoles(),
        api.listPermissions(),
      ]);
      setRoles(roleList);
      setPermissions(permList);

      const targetId = keepSelection !== undefined ? keepSelection : selectedRoleId;
      if (targetId === "new") {
        setSelectedRoleId("new");
      } else {
        const matched = roleList.find((r) => r.id === targetId) ?? roleList[0] ?? null;
        if (matched) {
          selectRole(matched);
        }
      }
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadData(null);
  }, []);

  const selectRole = (role: RoleInfo) => {
    setSelectedRoleId(role.id);
    setCode(role.code);
    setName(role.name);
    setDescription(role.description);
    setSelectedPerms(new Set(role.permissions));
  };

  const startNewRole = () => {
    setSelectedRoleId("new");
    setCode("");
    setName("");
    setDescription("");
    setSelectedPerms(
      user.is_super_admin || hasPermission(user, "dashboard.view")
        ? new Set(["dashboard.view"])
        : new Set()
    );
  };

  const selectedRole = useMemo(
    () => (typeof selectedRoleId === "number" ? roles.find((r) => r.id === selectedRoleId) ?? null : null),
    [roles, selectedRoleId]
  );

  const isSuperAdminRole = selectedRole?.is_super_admin ?? false;
  const isActorAllowedToEditRole = useMemo(() => {
    if (isSuperAdminRole) return false;
    if (user.is_super_admin) return true;
    if (!selectedRole) return true;
    return selectedRole.permissions.every((p) => hasPermission(user, p));
  }, [isSuperAdminRole, selectedRole, user]);

  const groupedPermissions: PermissionGroup[] = useMemo(() => {
    const q = permSearch.trim().toLowerCase();
    const map = new Map<string, PermissionGroup>();
    for (const p of permissions) {
      if (
        q &&
        !p.label.toLowerCase().includes(q) &&
        !p.description.toLowerCase().includes(q) &&
        !p.key.toLowerCase().includes(q) &&
        !p.group_label.toLowerCase().includes(q)
      ) {
        continue;
      }
      const existing = map.get(p.group);
      if (existing) {
        existing.items.push(p);
      } else {
        map.set(p.group, { group: p.group, groupLabel: p.group_label, items: [p] });
      }
    }
    return Array.from(map.values());
  }, [permissions, permSearch]);

  const canActorGrant = (permKey: string) => user.is_super_admin || hasPermission(user, permKey);

  const togglePerm = (permKey: string) => {
    if (!isActorAllowedToEditRole || !canActorGrant(permKey)) return;
    setSelectedPerms((prev) => {
      const next = new Set(prev);
      if (next.has(permKey)) next.delete(permKey);
      else next.add(permKey);
      return next;
    });
  };

  const setGroupPerms = (items: PermissionDef[], checked: boolean) => {
    if (!isActorAllowedToEditRole) return;
    setSelectedPerms((prev) => {
      const next = new Set(prev);
      for (const item of items) {
        if (!canActorGrant(item.key)) continue;
        if (checked) next.add(item.key);
        else next.delete(item.key);
      }
      return next;
    });
  };

  const handleSave = async () => {
    if (!isActorAllowedToEditRole) return;
    if (!name.trim()) {
      void swal.toastError("กรุณากรอกชื่อบทบาท");
      return;
    }
    setSaving(true);
    try {
      const permArray = Array.from(selectedPerms);
      if (selectedRoleId === "new") {
        if (!code.trim()) {
          void swal.toastError("กรุณากรอกรหัสบทบาท (ภาษาอังกฤษ)");
          setSaving(false);
          return;
        }
        const created = await api.createRole({
          code: code.trim(),
          name: name.trim(),
          description: description.trim(),
          permissions: permArray,
        });
        void swal.toastSuccess(`สร้างบทบาท "${created.name}" เรียบร้อยแล้ว`);
        await loadData(created.id);
      } else if (selectedRole) {
        const updated = await api.updateRole({
          id: selectedRole.id,
          name: name.trim(),
          description: description.trim(),
          permissions: permArray,
        });
        void swal.toastSuccess(`บันทึกสิทธิ์ของบทบาท "${updated.name}" เรียบร้อยแล้ว`);
        await loadData(updated.id);
        await onSessionRefresh();
      }
    } catch (err) {
      void swal.alertError("ไม่สามารถบันทึกบทบาทได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!isActorAllowedToEditRole || !selectedRole || selectedRole.is_system || selectedRole.is_super_admin) return;
    if (selectedRole.user_count > 0) {
      void swal.alertError(
        "ไม่สามารถลบบทบาทนี้ได้",
        `ยังมีผู้ใช้งานถือบทบาท "${selectedRole.name}" อยู่ ${selectedRole.user_count} คน กรุณาย้ายผู้ใช้งานไปบทบาทอื่นในแท็บ "ผู้ใช้งานระบบ" ก่อนลบ`
      );
      return;
    }
    const ok = await swal.confirm({
      title: `ลบบทบาท "${selectedRole.name}"?`,
      text: "การลบบทบาทนี้ไม่สามารถกู้คืนได้",
      confirmText: "ลบบทบาท",
      danger: true,
    });
    if (!ok) return;
    setSaving(true);
    try {
      await api.deleteRole(selectedRole.id);
      void swal.toastSuccess(`ลบบทบาท "${selectedRole.name}" เรียบร้อยแล้ว`);
      await loadData(null);
    } catch (err) {
      void swal.alertError("ไม่สามารถลบบทบาทได้", String(err));
    } finally {
      setSaving(false);
    }
  };

  if (loading && roles.length === 0) {
    return (
      <div className="flex items-center justify-center gap-2 rounded-2xl border border-stone-200 bg-white py-16 text-sm text-stone-500">
        <Spinner />
        กำลังโหลดรายการบทบาทและสิทธิ์...
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-bold text-stone-900">บทบาทและสิทธิ์การเข้าถึง (Roles & Permissions)</h2>
          <p className="text-xs text-stone-500">
            สร้างและกำหนดชุดสิทธิ์รายฟังก์ชันสำหรับพนักงานแต่ละตำแหน่ง มีผลทันทีทั้งหน้าจอและคำสั่งฝั่งฐานข้อมูล
          </p>
        </div>
        <button
          type="button"
          onClick={startNewRole}
          className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer shadow-2xs transition"
        >
          <Plus className="h-4 w-4" />
          สร้างบทบาทใหม่
        </button>
      </div>

      <div className="grid grid-cols-1 xl:grid-cols-12 gap-4 items-start">
        {/* Left: Roles list */}
        <div className="xl:col-span-4 rounded-2xl border border-stone-200 bg-white p-3 shadow-xs space-y-1.5">
          <div className="px-2 pb-1 text-[11px] font-bold uppercase tracking-wider text-stone-400">
            บทบาททั้งหมด ({roles.length})
          </div>
          {roles.map((r) => {
            const active = selectedRoleId === r.id;
            return (
              <button
                key={r.id}
                type="button"
                onClick={() => selectRole(r)}
                className={`w-full rounded-xl border p-3 text-left transition cursor-pointer ${
                  active
                    ? "border-amber-600 bg-amber-50/70 shadow-2xs"
                    : "border-stone-200/80 bg-white hover:border-stone-300 hover:bg-stone-50"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 font-bold text-sm text-stone-900 truncate">
                    {r.is_super_admin ? (
                      <ShieldCheck className="h-4 w-4 shrink-0 text-amber-700" />
                    ) : (
                      <Shield className="h-4 w-4 shrink-0 text-stone-500" />
                    )}
                    <span className="truncate">{r.name}</span>
                  </span>
                  {r.is_super_admin ? (
                    <span className="shrink-0 rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-bold text-amber-900">
                      สูงสุด
                    </span>
                  ) : r.is_system ? (
                    <span className="shrink-0 rounded-full bg-stone-100 px-2 py-0.5 text-[10px] font-semibold text-stone-600">
                      เริ่มต้น
                    </span>
                  ) : null}
                </div>
                <div className="mt-1.5 flex items-center justify-between text-[11px] text-stone-500">
                  <span className="font-mono-num">{r.code}</span>
                  <span className="inline-flex items-center gap-2 font-mono-num">
                    <span className="inline-flex items-center gap-0.5">
                      <Users className="h-3 w-3" />
                      {r.user_count} คน
                    </span>
                    <span>•</span>
                    <span className="font-semibold text-stone-700">
                      {r.is_super_admin ? `ครบ ${permissions.length}` : `${r.permissions.length}/${permissions.length}`} สิทธิ์
                    </span>
                  </span>
                </div>
              </button>
            );
          })}

          {selectedRoleId === "new" && (
            <div className="rounded-xl border border-dashed border-amber-500 bg-amber-50/50 p-3 text-xs font-semibold text-amber-900">
              + กำลังสร้างบทบาทใหม่...
            </div>
          )}
        </div>

        {/* Right: Role editor & permission matrix */}
        <div className="xl:col-span-8 rounded-2xl border border-stone-200 bg-white p-5 shadow-xs space-y-5">
          {selectedRoleId === null ? (
            <div className="py-12 text-center text-sm text-stone-500">
              เลือกบทบาททางด้านซ้ายเพื่อดูหรือแก้ไขสิทธิ์
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-start justify-between gap-3 border-b border-stone-100 pb-4">
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3 flex-1 min-w-[260px]">
                  <div>
                    <label className="block text-xs font-semibold text-stone-700 mb-1">
                      ชื่อบทบาท *
                    </label>
                    <input
                      value={name}
                      disabled={isSuperAdminRole || !isActorAllowedToEditRole}
                      onChange={(e) => setName(e.target.value)}
                      placeholder="เช่น พนักงานชั่งรับซื้อ, แคชเชียร์, หัวหน้าโกดัง"
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm disabled:bg-stone-100 disabled:text-stone-500 focus:border-amber-600 focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-semibold text-stone-700 mb-1">
                      รหัสบทบาท (Code) *
                    </label>
                    <input
                      value={code}
                      disabled={selectedRoleId !== "new"}
                      onChange={(e) => setCode(e.target.value)}
                      placeholder="เช่น weighbridge_buy, cashier"
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num disabled:bg-stone-100 disabled:text-stone-500 focus:border-amber-600 focus:outline-none"
                    />
                  </div>
                  <div className="md:col-span-2">
                    <label className="block text-xs font-semibold text-stone-700 mb-1">
                      คำอธิบายบทบาท
                    </label>
                    <input
                      value={description}
                      disabled={isSuperAdminRole || !isActorAllowedToEditRole}
                      onChange={(e) => setDescription(e.target.value)}
                      placeholder="ระบุหน้าที่ความรับผิดชอบของบทบาทนี้โดยย่อ"
                      className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm disabled:bg-stone-100 disabled:text-stone-500 focus:border-amber-600 focus:outline-none"
                    />
                  </div>
                </div>
              </div>

              {isSuperAdminRole && (
                <div className="flex items-center gap-2.5 rounded-xl border border-amber-200 bg-amber-50 px-3.5 py-2.5 text-xs text-amber-900">
                  <Lock className="h-4 w-4 shrink-0 text-amber-700" />
                  <span>
                    <strong>ผู้ดูแลระบบสูงสุด</strong> ได้รับสิทธิ์ครบทุกฟังก์ชันในระบบโดยอัตโนมัติ ไม่สามารถตัดสิทธิ์หรือลบบทบาทนี้ได้เพื่อป้องกันการล็อกระบบ
                  </span>
                </div>
              )}

              {!isSuperAdminRole && !isActorAllowedToEditRole && (
                <div className="flex items-center gap-2.5 rounded-xl border border-stone-200 bg-stone-50 px-3.5 py-2.5 text-xs text-stone-700">
                  <Lock className="h-4 w-4 shrink-0 text-stone-500" />
                  <span>
                    บทบาทนี้มีสิทธิ์บางรายการสูงกว่าสิทธิ์ที่คุณถืออยู่ จึงแสดงแบบอ่านอย่างเดียวตามมาตรการป้องกันการยกระดับสิทธิ์
                  </span>
                </div>
              )}

              {/* Permission matrix controls */}
              <div className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="relative flex-1 min-w-[200px] max-w-sm">
                    <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-stone-400" />
                    <input
                      value={permSearch}
                      onChange={(e) => setPermSearch(e.target.value)}
                      placeholder="ค้นหาสิทธิ์ เช่น ยกเลิก, ส่งออก, สต็อก..."
                      className="w-full rounded-xl border border-stone-300 bg-stone-50/70 pl-8 pr-3 py-1.5 text-xs focus:border-amber-600 focus:bg-white focus:outline-none"
                    />
                  </div>
                  <div className="flex items-center gap-2 text-xs">
                    <span className="font-mono-num font-semibold text-stone-600">
                      เลือกแล้ว {isSuperAdminRole ? permissions.length : selectedPerms.size} / {permissions.length} สิทธิ์
                    </span>
                    {!isSuperAdminRole && isActorAllowedToEditRole && (
                      <>
                        <button
                          type="button"
                          onClick={() => setGroupPerms(permissions, true)}
                          className="rounded-lg border border-stone-300 bg-white px-2.5 py-1 font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
                        >
                          เลือกทั้งหมด
                        </button>
                        <button
                          type="button"
                          onClick={() => setGroupPerms(permissions, false)}
                          className="rounded-lg border border-stone-300 bg-white px-2.5 py-1 font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
                        >
                          ล้างทั้งหมด
                        </button>
                      </>
                    )}
                  </div>
                </div>

                <div className="max-h-[430px] overflow-y-auto space-y-3 pr-1">
                  {groupedPermissions.map((grp) => {
                    const checkedCount = grp.items.filter(
                      (i) => isSuperAdminRole || selectedPerms.has(i.key)
                    ).length;
                    const allChecked = checkedCount === grp.items.length;

                    return (
                      <div
                        key={grp.group}
                        className="rounded-xl border border-stone-200/90 bg-stone-50/40 overflow-hidden"
                      >
                        <div className="flex items-center justify-between border-b border-stone-200/80 bg-stone-100/70 px-3.5 py-2">
                          <div className="flex items-center gap-2">
                            <span className="text-xs font-bold text-stone-900">{grp.groupLabel}</span>
                            <span className="rounded-full bg-white border border-stone-200 px-2 py-0.5 font-mono-num text-[10px] font-semibold text-stone-600">
                              {checkedCount}/{grp.items.length}
                            </span>
                          </div>
                          {!isSuperAdminRole && isActorAllowedToEditRole && (
                            <button
                              type="button"
                              onClick={() => setGroupPerms(grp.items, !allChecked)}
                              className="text-[11px] font-semibold text-amber-800 hover:text-amber-950 cursor-pointer"
                            >
                              {allChecked ? "ล้างทั้งหมวด" : "เลือกทั้งหมวด"}
                            </button>
                          )}
                        </div>
                        <div className="divide-y divide-stone-200/60 bg-white">
                          {grp.items.map((p) => {
                            const checked = isSuperAdminRole || selectedPerms.has(p.key);
                            const grantable = canActorGrant(p.key);
                            const disabled = isSuperAdminRole || !isActorAllowedToEditRole || !grantable;
                            return (
                              <label
                                key={p.key}
                                className={`flex items-start gap-3 px-3.5 py-2.5 text-xs transition ${
                                  disabled
                                    ? "opacity-70 cursor-not-allowed"
                                    : "hover:bg-amber-50/40 cursor-pointer"
                                }`}
                              >
                                <button
                                  type="button"
                                  role="checkbox"
                                  aria-checked={checked}
                                  disabled={disabled}
                                  onClick={() => togglePerm(p.key)}
                                  className={`mt-0.5 shrink-0 ${
                                    checked ? "text-amber-700" : "text-stone-400"
                                  }`}
                                >
                                  {checked ? (
                                    <CheckSquare className="h-4 w-4" />
                                  ) : (
                                    <Square className="h-4 w-4" />
                                  )}
                                </button>
                                <div className="flex-1 min-w-0" onClick={() => !disabled && togglePerm(p.key)}>
                                  <div className="flex flex-wrap items-center gap-2">
                                    <span className="font-semibold text-stone-900">{p.label}</span>
                                    <code className="rounded bg-stone-100 px-1.5 py-0.5 font-mono-num text-[10px] text-stone-500">
                                      {p.key}
                                    </code>
                                    {!grantable && !isSuperAdminRole && (
                                      <span className="inline-flex items-center gap-0.5 text-[10px] text-stone-400">
                                        <Lock className="h-2.5 w-2.5" />
                                        คุณไม่มีสิทธิ์นี้
                                      </span>
                                    )}
                                  </div>
                                  <div className="text-[11px] text-stone-500 mt-0.5">{p.description}</div>
                                </div>
                              </label>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* Footer actions */}
              {!isSuperAdminRole && isActorAllowedToEditRole && (
                <div className="flex flex-wrap items-center justify-between gap-3 border-t border-stone-100 pt-4">
                  <div>
                    {selectedRole && !selectedRole.is_system && (
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          disabled={saving}
                          onClick={() => void handleDelete()}
                          className="inline-flex items-center gap-1.5 rounded-xl border border-rose-200 bg-rose-50 px-3.5 py-2 text-xs font-semibold text-rose-700 hover:bg-rose-100 cursor-pointer"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                          ลบบทบาทนี้
                        </button>
                        {selectedRole.user_count > 0 && (
                          <span className="text-[11px] text-amber-800">
                            มีผู้ใช้ผูกอยู่ {selectedRole.user_count} คน (ต้องย้ายออกก่อนลบ)
                          </span>
                        )}
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => void handleSave()}
                    className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer shadow-2xs"
                  >
                    {saving ? <Spinner /> : <Save className="h-4 w-4" />}
                    {selectedRoleId === "new" ? "สร้างบทบาท" : "บันทึกการเปลี่ยนแปลง"}
                  </button>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
