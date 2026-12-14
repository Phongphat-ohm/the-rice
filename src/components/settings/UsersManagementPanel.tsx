import { useEffect, useMemo, useState } from "react";
import {
  Edit3,
  KeyRound,
  Lock,
  Search,
  Shield,
  ShieldCheck,
  SlidersHorizontal,
  UserPlus,
} from "lucide-react";
import { api } from "../../lib/api";
import { hasPermission } from "../../lib/permissions";
import { swal } from "../../lib/swal";
import type {
  OverrideEffect,
  PermissionDef,
  RoleInfo,
  SessionUser,
  UserInfo,
  UserPermissionOverride,
} from "../../types/models";
import { DataTable, type ColumnDef } from "../DataTable";
import { Modal } from "../Modal";
import { Spinner } from "../Loading";

interface Props {
  user: SessionUser;
  onSessionRefresh: () => Promise<void>;
}

type TriState = "inherit" | OverrideEffect;

export function UsersManagementPanel({ user, onSessionRefresh }: Props) {
  const [users, setUsers] = useState<UserInfo[]>([]);
  const [roles, setRoles] = useState<RoleInfo[]>([]);
  const [permissions, setPermissions] = useState<PermissionDef[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  // Create/Edit modal state
  const [modalMode, setModalMode] = useState<"create" | "edit" | null>(null);
  const [editUserId, setEditUserId] = useState<number | null>(null);
  const [username, setUsername] = useState("");
  const [fullName, setFullName] = useState("");
  const [password, setPassword] = useState("");
  const [roleId, setRoleId] = useState<number>(0);
  const [isActive, setIsActive] = useState(true);
  const [overrideMap, setOverrideMap] = useState<Partial<Record<string, OverrideEffect>>>({});
  const [showOverrides, setShowOverrides] = useState(false);
  const [ovSearch, setOvSearch] = useState("");
  const [ovOnlyChanged, setOvOnlyChanged] = useState(false);

  // Reset password modal state
  const [resetTarget, setResetTarget] = useState<UserInfo | null>(null);
  const [resetPw, setResetPw] = useState("");
  const [resetPwConfirm, setResetPwConfirm] = useState("");

  const loadData = async () => {
    setLoading(true);
    try {
      const [uList, rList, pList] = await Promise.all([
        api.listUsers(),
        api.listRoles(),
        api.listPermissions(),
      ]);
      setUsers(uList);
      setRoles(rList);
      setPermissions(pList);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadData();
  }, []);

  const assignableRoles = useMemo(() => {
    if (user.is_super_admin) return roles;
    return roles.filter(
      (r) => !r.is_super_admin && r.permissions.every((p) => hasPermission(user, p))
    );
  }, [roles, user]);

  const selectedRole = useMemo(
    () => roles.find((r) => r.id === roleId) ?? null,
    [roles, roleId]
  );

  const selectedRolePermSet = useMemo(
    () => new Set(selectedRole?.permissions ?? []),
    [selectedRole]
  );

  const openCreateModal = () => {
    const defaultRole =
      assignableRoles.find((r) => r.code === "operator") ?? assignableRoles[0] ?? roles[0];
    setModalMode("create");
    setEditUserId(null);
    setUsername("");
    setFullName("");
    setPassword("");
    setRoleId(defaultRole?.id ?? 0);
    setIsActive(true);
    setOverrideMap({});
    setShowOverrides(false);
    setOvSearch("");
    setOvOnlyChanged(false);
  };

  const openEditModal = (target: UserInfo, openOverrideSection = false) => {
    setModalMode("edit");
    setEditUserId(target.id);
    setUsername(target.username);
    setFullName(target.full_name);
    setPassword("");
    setRoleId(target.role_id);
    setIsActive(target.is_active);
    const map: Record<string, OverrideEffect> = {};
    for (const ov of target.overrides) {
      map[ov.permission_key] = ov.effect;
    }
    setOverrideMap(map);
    setShowOverrides(openOverrideSection || target.overrides.length > 0);
    setOvSearch("");
    setOvOnlyChanged(false);
  };

  const setTriState = (permKey: string, state: TriState) => {
    if (state === "grant" && !user.is_super_admin && !hasPermission(user, permKey)) return;
    setOverrideMap((prev) => {
      const next = { ...prev };
      if (state === "inherit") delete next[permKey];
      else next[permKey] = state;
      return next;
    });
  };

  const handleSubmitUser = async () => {
    if (!fullName.trim()) {
      void swal.toastError("กรุณากรอกชื่อ-นามสกุล");
      return;
    }
    if (!roleId) {
      void swal.toastError("กรุณาเลือกบทบาทผู้ใช้งาน");
      return;
    }

    const overrides: UserPermissionOverride[] = Object.entries(overrideMap)
      .filter((entry): entry is [string, OverrideEffect] => entry[1] !== undefined)
      .map(([permission_key, effect]) => ({ permission_key, effect }));

    setSaving(true);
    try {
      if (modalMode === "create") {
        await api.createUser({
          username: username.trim(),
          password,
          full_name: fullName.trim(),
          role_id: roleId,
          overrides,
        });
        void swal.toastSuccess("สร้างบัญชีผู้ใช้งานเรียบร้อยแล้ว");
      } else if (modalMode === "edit" && editUserId !== null) {
        await api.updateUser({
          id: editUserId,
          full_name: fullName.trim(),
          role_id: roleId,
          is_active: isActive,
          overrides,
        });
        void swal.toastSuccess("อัปเดตข้อมูลและสิทธิ์ผู้ใช้งานเรียบร้อยแล้ว");
      }
      setModalMode(null);
      await loadData();
      await onSessionRefresh();
    } catch (err) {
      void swal.alertError(
        modalMode === "create" ? "สร้างผู้ใช้งานไม่สำเร็จ" : "แก้ไขผู้ใช้งานไม่สำเร็จ",
        String(err)
      );
    } finally {
      setSaving(false);
    }
  };

  const handleToggleUser = async (target: UserInfo) => {
    const ok = await swal.confirm({
      title: target.is_active ? `ระงับบัญชี ${target.username}?` : `เปิดใช้งานบัญชี ${target.username}?`,
      text: target.is_active
        ? "ผู้ใช้นี้จะไม่สามารถเข้าสู่ระบบหรือเรียกใช้งานคำสั่งใดๆ ได้จนกว่าจะเปิดใช้งานอีกครั้ง"
        : "ผู้ใช้นี้จะสามารถกลับมาเข้าสู่ระบบได้ตามปกติ",
      danger: target.is_active,
    });
    if (!ok) return;
    try {
      await api.updateUserStatus(target.id, !target.is_active);
      void swal.toastSuccess("อัปเดตสถานะผู้ใช้แล้ว");
      await loadData();
      await onSessionRefresh();
    } catch (err) {
      void swal.alertError("ไม่สามารถอัปเดตสถานะได้", String(err));
    }
  };

  const handleResetPassword = async () => {
    if (!resetTarget) return;
    if (resetPw.length < 4) {
      void swal.toastError("รหัสผ่านใหม่ต้องมีอย่างน้อย 4 ตัวอักษร");
      return;
    }
    if (resetPw !== resetPwConfirm) {
      void swal.toastError("รหัสผ่านใหม่และการยืนยันไม่ตรงกัน");
      return;
    }
    setSaving(true);
    try {
      await api.resetUserPassword(resetTarget.id, resetPw);
      void swal.toastSuccess(`รีเซ็ตรหัสผ่านของ ${resetTarget.username} เรียบร้อยแล้ว`);
      setResetTarget(null);
      setResetPw("");
      setResetPwConfirm("");
      await loadData();
      await onSessionRefresh();
    } catch (err) {
      void swal.alertError("รีเซ็ตรหัสผ่านไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const groupedPermissions = useMemo(() => {
    const q = ovSearch.trim().toLowerCase();
    const map = new Map<string, { group: string; label: string; items: PermissionDef[] }>();
    for (const p of permissions) {
      if (ovOnlyChanged && !overrideMap[p.key]) continue;
      if (
        q &&
        !p.label.toLowerCase().includes(q) &&
        !p.key.toLowerCase().includes(q) &&
        !p.group_label.toLowerCase().includes(q)
      ) {
        continue;
      }
      const existing = map.get(p.group);
      if (existing) existing.items.push(p);
      else map.set(p.group, { group: p.group, label: p.group_label, items: [p] });
    }
    return Array.from(map.values());
  }, [permissions, ovSearch, ovOnlyChanged, overrideMap]);

  const overrideCounts = useMemo(() => {
    let grants = 0;
    let denies = 0;
    for (const v of Object.values(overrideMap)) {
      if (v === "grant") grants += 1;
      else if (v === "deny") denies += 1;
    }
    return { grants, denies, total: grants + denies };
  }, [overrideMap]);

  const canManageTarget = (target: UserInfo) => {
    if (user.is_super_admin) return true;
    if (target.is_super_admin) return false;
    const role = roles.find((r) => r.id === target.role_id);
    const effective = new Set(role?.permissions ?? []);
    for (const ov of target.overrides) {
      if (ov.effect === "grant") effective.add(ov.permission_key);
      else if (ov.effect === "deny") effective.delete(ov.permission_key);
    }
    for (const perm of effective) {
      if (!hasPermission(user, perm)) return false;
    }
    return true;
  };

  const userCols: ColumnDef<UserInfo>[] = [
    {
      key: "username",
      header: "ชื่อผู้ใช้",
      sortable: true,
      render: (u) => (
        <div>
          <span className="font-mono-num font-bold text-stone-900">{u.username}</span>
          {u.id === user.id && (
            <span className="ml-1.5 rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-bold text-amber-900">
              คุณ
            </span>
          )}
        </div>
      ),
    },
    {
      key: "full_name",
      header: "ชื่อ-นามสกุล",
      sortable: true,
      render: (u) => <span className="font-medium text-stone-800">{u.full_name}</span>,
    },
    {
      key: "role_name",
      header: "บทบาท",
      sortable: true,
      render: (u) => (
        <span
          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            u.is_super_admin
              ? "bg-amber-100 text-amber-900"
              : "bg-stone-100 text-stone-700"
          }`}
        >
          {u.is_super_admin ? <ShieldCheck className="h-3 w-3" /> : <Shield className="h-3 w-3" />}
          {u.role_name}
        </span>
      ),
    },
    {
      key: "overrides",
      header: "สิทธิ์เฉพาะบุคคล",
      render: (u) => {
        if (u.is_super_admin) {
          return <span className="text-[11px] text-stone-400">สิทธิ์เต็มระบบ</span>;
        }
        const grants = u.overrides.filter((o) => o.effect === "grant").length;
        const denies = u.overrides.filter((o) => o.effect === "deny").length;
        if (grants === 0 && denies === 0) {
          return <span className="text-[11px] text-stone-500">ตามบทบาท</span>;
        }
        return (
          <div className="inline-flex items-center gap-1 font-mono-num text-[11px] font-bold">
            {grants > 0 && (
              <span className="rounded-md bg-emerald-100 px-1.5 py-0.5 text-emerald-800">
                +{grants}
              </span>
            )}
            {denies > 0 && (
              <span className="rounded-md bg-rose-100 px-1.5 py-0.5 text-rose-700">
                -{denies}
              </span>
            )}
          </div>
        );
      },
    },
    {
      key: "is_active",
      header: "สถานะ",
      sortable: true,
      render: (u) => (
        <span
          className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            u.is_active ? "bg-emerald-100 text-emerald-800" : "bg-red-100 text-red-700"
          }`}
        >
          {u.is_active ? "ใช้งานปกติ" : "ระงับแล้ว"}
        </span>
      ),
    },
    {
      key: "actions",
      header: "จัดการ",
      align: "right",
      render: (u) => {
        const editable = canManageTarget(u);
        if (!editable) {
          return (
            <span className="inline-flex items-center gap-1 text-[11px] text-stone-400">
              <Lock className="h-3 w-3" />
              ผู้ดูแลสูงสุด
            </span>
          );
        }
        return (
          <div className="flex justify-end gap-1.5">
            <button
              type="button"
              onClick={() => openEditModal(u, false)}
              className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-2.5 py-1 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
            >
              <Edit3 className="h-3.5 w-3.5" />
              แก้ไข
            </button>
            {!u.is_super_admin && (
              <button
                type="button"
                onClick={() => openEditModal(u, true)}
                title="ปรับเพิ่มหรือตัดสิทธิ์เฉพาะรายบุคคล"
                className="inline-flex items-center gap-1 rounded-xl border border-amber-200 bg-amber-50 px-2.5 py-1 text-xs font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer"
              >
                <SlidersHorizontal className="h-3.5 w-3.5" />
                สิทธิ์เฉพาะคน
              </button>
            )}
            {u.id !== user.id && (
              <button
                type="button"
                onClick={() => {
                  setResetTarget(u);
                  setResetPw("");
                  setResetPwConfirm("");
                }}
                title="รีเซ็ตรหัสผ่าน"
                className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-2.5 py-1 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
              >
                <KeyRound className="h-3.5 w-3.5 text-amber-700" />
                รีเซ็ตรหัส
              </button>
            )}
            {u.id !== user.id && (
              <button
                type="button"
                onClick={() => void handleToggleUser(u)}
                className={`rounded-xl border px-2.5 py-1 text-xs font-semibold cursor-pointer ${
                  u.is_active
                    ? "border-rose-200 bg-rose-50 text-rose-700 hover:bg-rose-100"
                    : "border-emerald-200 bg-emerald-50 text-emerald-800 hover:bg-emerald-100"
                }`}
              >
                {u.is_active ? "ระงับ" : "เปิดใช้"}
              </button>
            )}
          </div>
        );
      },
    },
  ];

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-bold text-stone-900">จัดการผู้ใช้งานระบบ</h2>
          <p className="text-xs text-stone-500">
            สร้างบัญชี แก้ไขบทบาท รีเซ็ตรหัสผ่าน ระงับบัญชี และกำหนดสิทธิ์เฉพาะบุคคล (Override 3 สถานะ)
          </p>
        </div>
        <button
          type="button"
          onClick={openCreateModal}
          className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer shadow-2xs transition"
        >
          <UserPlus className="h-4 w-4" />
          เพิ่มผู้ใช้งาน
        </button>
      </div>

      <DataTable
        data={users}
        columns={userCols}
        rowKey={(u) => u.id}
        loading={loading}
        searchPlaceholder="ค้นหาชื่อผู้ใช้ ชื่อ-นามสกุล หรือบทบาท..."
      />

      {/* Create / Edit User Modal */}
      <Modal
        open={modalMode !== null}
        onClose={() => setModalMode(null)}
        maxWidth="4xl"
        title={
          modalMode === "create"
            ? "เพิ่มบัญชีผู้ใช้งานใหม่"
            : `แก้ไขผู้ใช้งาน: ${username}`
        }
        subtitle={
          modalMode === "create"
            ? "เลือกบทบาทหลักและสามารถปรับเพิ่ม/ตัดสิทธิ์เฉพาะบุคคลเพิ่มเติมได้"
            : "ปรับข้อมูลส่วนตัว บทบาท สถานะ และสิทธิ์เฉพาะบุคคล (Override ชนะค่าจากบทบาท)"
        }
        footer={
          <>
            <button
              type="button"
              onClick={() => setModalMode(null)}
              className="rounded-xl border border-stone-300 px-4 py-2 text-sm font-medium text-stone-700 hover:bg-stone-50 cursor-pointer"
            >
              ยกเลิก
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => void handleSubmitUser()}
              className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
            >
              {saving && <Spinner />}
              {modalMode === "create" ? "สร้างผู้ใช้งาน" : "บันทึกการเปลี่ยนแปลง"}
            </button>
          </>
        }
      >
        <div className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3.5">
            <div>
              <label className="block text-xs font-semibold text-stone-700 mb-1">
                ชื่อผู้ใช้ (Username) *
              </label>
              <input
                value={username}
                disabled={modalMode === "edit"}
                onChange={(e) => setUsername(e.target.value)}
                placeholder="ภาษาอังกฤษอย่างน้อย 3 ตัวอักษร"
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm font-mono-num disabled:bg-stone-100 disabled:text-stone-500 focus:border-amber-600 focus:outline-none"
              />
            </div>

            <div>
              <label className="block text-xs font-semibold text-stone-700 mb-1">
                ชื่อ-นามสกุล (แสดงบนเอกสาร) *
              </label>
              <input
                value={fullName}
                onChange={(e) => setFullName(e.target.value)}
                placeholder="เช่น สมชาย ใจดี"
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm focus:border-amber-600 focus:outline-none"
              />
            </div>

            {modalMode === "create" && (
              <div>
                <label className="block text-xs font-semibold text-stone-700 mb-1">
                  รหัสผ่านเริ่มต้น *
                </label>
                <input
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="อย่างน้อย 4 ตัวอักษร"
                  className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm focus:border-amber-600 focus:outline-none"
                />
              </div>
            )}

            <div>
              <label className="block text-xs font-semibold text-stone-700 mb-1">
                บทบาทหลัก (Role) *
              </label>
              <select
                value={roleId}
                onChange={(e) => setRoleId(Number(e.target.value))}
                className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-sm focus:border-amber-600 focus:outline-none"
              >
                {assignableRoles.map((r) => (
                  <option key={r.id} value={r.id}>
                    {r.name} ({r.code})
                  </option>
                ))}
              </select>
            </div>

            {modalMode === "edit" && (
              <div className="flex items-end pb-1">
                <label className="inline-flex items-center gap-2 text-sm font-medium text-stone-800 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={isActive}
                    disabled={editUserId === user.id}
                    onChange={(e) => setIsActive(e.target.checked)}
                    className="h-4 w-4 accent-amber-700"
                  />
                  เปิดใช้งานบัญชีนี้
                  {editUserId === user.id && (
                    <span className="text-xs text-stone-400">(ไม่สามารถระงับตัวเองได้)</span>
                  )}
                </label>
              </div>
            )}
          </div>

          {/* 3-State Override Section */}
          {selectedRole?.is_super_admin ? (
            <div className="flex items-center gap-2 rounded-xl border border-amber-200 bg-amber-50 px-3.5 py-2.5 text-xs text-amber-900">
              <ShieldCheck className="h-4 w-4 shrink-0 text-amber-700" />
              <span>
                บัญชีที่ถือบทบาท <strong>ผู้ดูแลระบบสูงสุด</strong> จะมีสิทธิ์ครบทุกฟังก์ชันเสมอ ไม่ต้องกำหนด Override รายบุคคล
              </span>
            </div>
          ) : (
            <div className="rounded-2xl border border-stone-200 bg-stone-50/50 overflow-hidden">
              <button
                type="button"
                onClick={() => setShowOverrides((v) => !v)}
                className="flex w-full items-center justify-between px-4 py-3 text-left hover:bg-stone-100/70 transition cursor-pointer"
              >
                <div className="flex items-center gap-2">
                  <SlidersHorizontal className="h-4 w-4 text-amber-700" />
                  <span className="text-xs font-bold text-stone-900">
                    ปรับสิทธิ์เฉพาะบุคคล (3-State Override)
                  </span>
                  {overrideCounts.total > 0 ? (
                    <span className="inline-flex items-center gap-1 font-mono-num text-[11px] font-bold">
                      {overrideCounts.grants > 0 && (
                        <span className="rounded bg-emerald-100 px-1.5 py-0.5 text-emerald-800">
                          +{overrideCounts.grants} เพิ่ม
                        </span>
                      )}
                      {overrideCounts.denies > 0 && (
                        <span className="rounded bg-rose-100 px-1.5 py-0.5 text-rose-700">
                          -{overrideCounts.denies} ห้าม
                        </span>
                      )}
                    </span>
                  ) : (
                    <span className="text-[11px] text-stone-500">ใช้ค่าเริ่มต้นตามบทบาททั้งหมด</span>
                  )}
                </div>
                <span className="text-xs font-semibold text-amber-800">
                  {showOverrides ? "ซ่อนรายการ" : "ตั้งค่าสิทธิ์เฉพาะคน"}
                </span>
              </button>

              {showOverrides && (
                <div className="border-t border-stone-200 bg-white p-3.5 space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="relative flex-1 min-w-[200px] max-w-xs">
                      <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-stone-400" />
                      <input
                        value={ovSearch}
                        onChange={(e) => setOvSearch(e.target.value)}
                        placeholder="ค้นหาสิทธิ์..."
                        className="w-full rounded-xl border border-stone-300 bg-stone-50/70 pl-8 pr-3 py-1.5 text-xs focus:border-amber-600 focus:bg-white focus:outline-none"
                      />
                    </div>
                    <div className="flex items-center gap-2 text-xs">
                      <label className="inline-flex items-center gap-1.5 text-stone-700 cursor-pointer">
                        <input
                          type="checkbox"
                          checked={ovOnlyChanged}
                          onChange={(e) => setOvOnlyChanged(e.target.checked)}
                          className="accent-amber-700"
                        />
                        แสดงเฉพาะที่ปรับแก้
                      </label>
                      {overrideCounts.total > 0 && (
                        <button
                          type="button"
                          onClick={() => setOverrideMap({})}
                          className="rounded-lg border border-stone-300 px-2.5 py-1 text-[11px] font-semibold text-stone-600 hover:bg-stone-100 cursor-pointer"
                        >
                          ล้าง Override ทั้งหมด
                        </button>
                      )}
                    </div>
                  </div>

                  <div className="max-h-[320px] overflow-y-auto space-y-2.5 pr-1">
                    {groupedPermissions.map((grp) => (
                      <div key={grp.group} className="rounded-xl border border-stone-200 overflow-hidden">
                        <div className="bg-stone-100/80 px-3 py-1.5 text-[11px] font-bold text-stone-700 border-b border-stone-200">
                          {grp.label}
                        </div>
                        <div className="divide-y divide-stone-100">
                          {grp.items.map((p) => {
                            const roleHas = selectedRolePermSet.has(p.key);
                            const ov: OverrideEffect | undefined = overrideMap[p.key];
                            const current: TriState = ov ?? "inherit";
                            const effective =
                              current === "grant"
                                ? true
                                : current === "deny"
                                ? false
                                : roleHas;
                            const canGrant = user.is_super_admin || hasPermission(user, p.key);

                            return (
                              <div
                                key={p.key}
                                className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-xs"
                              >
                                <div className="min-w-0 flex-1">
                                  <div className="flex items-center gap-2">
                                    <span
                                      className={`h-2 w-2 rounded-full shrink-0 ${
                                        effective ? "bg-emerald-500" : "bg-stone-300"
                                      }`}
                                      title={effective ? "ผลลัพธ์สุทธิ: อนุญาต" : "ผลลัพธ์สุทธิ: ไม่อนุญาต"}
                                    />
                                    <span className="font-semibold text-stone-900">{p.label}</span>
                                    <span className="text-[10px] text-stone-400">
                                      (บทบาท: {roleHas ? "อนุญาต" : "ไม่อนุญาต"})
                                    </span>
                                  </div>
                                </div>

                                <div className="inline-flex rounded-lg border border-stone-200 bg-stone-100/80 p-0.5 text-[11px] font-semibold">
                                  <button
                                    type="button"
                                    onClick={() => setTriState(p.key, "inherit")}
                                    className={`rounded-md px-2 py-1 transition cursor-pointer ${
                                      current === "inherit"
                                        ? "bg-white text-stone-900 shadow-2xs"
                                        : "text-stone-500 hover:text-stone-800"
                                    }`}
                                  >
                                    ตามบทบาท
                                  </button>
                                  <button
                                    type="button"
                                    disabled={!canGrant}
                                    title={canGrant ? "อนุญาตสิทธิ์นี้เพิ่มเฉพาะคน" : "คุณไม่มีสิทธิ์นี้"}
                                    onClick={() => setTriState(p.key, "grant")}
                                    className={`rounded-md px-2 py-1 transition ${
                                      !canGrant
                                        ? "opacity-40 cursor-not-allowed text-stone-400"
                                        : current === "grant"
                                        ? "bg-emerald-700 text-white shadow-2xs cursor-pointer"
                                        : "text-stone-600 hover:text-emerald-800 cursor-pointer"
                                    }`}
                                  >
                                    อนุญาตเพิ่ม
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => setTriState(p.key, "deny")}
                                    className={`rounded-md px-2 py-1 transition cursor-pointer ${
                                      current === "deny"
                                        ? "bg-rose-700 text-white shadow-2xs"
                                        : "text-stone-600 hover:text-rose-800"
                                    }`}
                                  >
                                    ห้ามใช้
                                  </button>
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      </Modal>

      {/* Reset Password Modal */}
      <Modal
        open={resetTarget !== null}
        onClose={() => setResetTarget(null)}
        onSubmit={() => {
          if (!saving) void handleResetPassword();
        }}
        title={`รีเซ็ตรหัสผ่าน: ${resetTarget?.username ?? ""}`}
        subtitle={`กำหนดรหัสผ่านใหม่ให้ ${resetTarget?.full_name ?? ""} (ระบบจะแจ้งเตือนให้ผู้ใช้เปลี่ยนรหัสผ่านเมื่อเข้าสู่ระบบครั้งถัดไป)`}
        footer={
          <>
            <button
              type="button"
              onClick={() => setResetTarget(null)}
              className="rounded-xl border border-stone-300 px-4 py-2 text-sm font-medium text-stone-700 hover:bg-stone-50 cursor-pointer"
            >
              ยกเลิก
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => void handleResetPassword()}
              className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
            >
              {saving && <Spinner />}
              บันทึกรหัสผ่านใหม่
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div>
            <label className="block text-xs font-semibold text-stone-700 mb-1">
              รหัสผ่านใหม่ *
            </label>
            <input
              type="password"
              value={resetPw}
              onChange={(e) => setResetPw(e.target.value)}
              placeholder="อย่างน้อย 4 ตัวอักษร"
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm focus:border-amber-600 focus:outline-none"
            />
          </div>
          <div>
            <label className="block text-xs font-semibold text-stone-700 mb-1">
              ยืนยันรหัสผ่านใหม่ *
            </label>
            <input
              type="password"
              value={resetPwConfirm}
              onChange={(e) => setResetPwConfirm(e.target.value)}
              placeholder="กรอกรหัสผ่านใหม่อีกครั้ง"
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm focus:border-amber-600 focus:outline-none"
            />
          </div>
        </div>
      </Modal>
    </div>
  );
}
