import { useEffect, useMemo, useState } from "react";
import { AlertCircle, Building2, Edit3, Plus, RefreshCw } from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { companyTypeLabel } from "../lib/format";
import { swal } from "../lib/swal";
import type { Company, SessionUser } from "../types/models";
import { DataTable, type ColumnDef } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Loading";

const TYPE_OPTIONS: { value: "all" | Company["company_type"]; label: string }[] = [
  { value: "all", label: "ทั้งหมด" },
  { value: "supplier", label: "ผู้ขาย / เกษตรกร" },
  { value: "buyer", label: "ผู้ซื้อ / ลูกค้า" },
  { value: "both", label: "ทั้งรับซื้อและขายออก" },
];

export function CompaniesPage({ user }: { user: SessionUser }) {
  const caps = useCapabilities();
  const canManage = caps.canWriteMaster && hasPermission(user, "companies.manage");
  const [loading, setLoading] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [companies, setCompanies] = useState<Company[]>([]);
  const [typeFilter, setTypeFilter] = useState<"all" | Company["company_type"]>("all");

  const [showModal, setShowModal] = useState(false);
  const [cId, setCId] = useState<number | null>(null);
  const [cCode, setCCode] = useState("");
  const [cName, setCName] = useState("");
  const [cPhone, setCPhone] = useState("");
  const [cAddr, setCAddr] = useState("");
  const [cTax, setCTax] = useState("");
  const [cType, setCType] = useState<Company["company_type"]>("both");
  const [cActive, setCActive] = useState(true);

  const loadData = async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const list = await api.listCompanies(false);
      setCompanies(list);
    } catch (err) {
      const msg = String(err);
      setErrorMsg(msg);
      void swal.toastError(msg);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadData();
  }, []);

  const typeCounts = useMemo(() => {
    const counts: Record<string, number> = { all: companies.length };
    for (const c of companies) {
      counts[c.company_type] = (counts[c.company_type] ?? 0) + 1;
    }
    return counts;
  }, [companies]);

  const filteredCompanies = useMemo(() => {
    if (typeFilter === "all") return companies;
    return companies.filter((c) => c.company_type === typeFilter);
  }, [companies, typeFilter]);

  const openNewCompany = () => {
    setCId(null);
    setCCode("");
    setCName("");
    setCPhone("");
    setCAddr("");
    setCTax("");
    setCType(typeFilter === "all" ? "both" : typeFilter);
    setCActive(true);
    setShowModal(true);
  };

  const handleSaveCompany = async () => {
    if (!canManage) return;
    setSaving(true);
    try {
      await api.upsertCompany({
        id: cId,
        code: cCode,
        name: cName,
        phone: cPhone,
        address: cAddr,
        tax_id: cTax,
        company_type: cType,
        is_active: cActive,
      });
      void swal.toastSuccess(cId ? "อัปเดตข้อมูลคู่ค้าแล้ว" : "เพิ่มคู่ค้าใหม่เรียบร้อย");
      setShowModal(false);
      await loadData();
    } catch (err) {
      void swal.alertError("บันทึกคู่ค้าไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  const columns: ColumnDef<Company>[] = [
    {
      key: "code",
      header: "รหัส",
      sortable: true,
      render: (c) => <span className="font-mono-num font-bold">{c.code}</span>,
    },
    {
      key: "name",
      header: "ชื่อบริษัท / เกษตรกร",
      sortable: true,
      render: (c) => (
        <div>
          <div className="font-semibold text-stone-900">{c.name}</div>
          <div className="text-xs text-stone-500">{c.address || "-"}</div>
        </div>
      ),
    },
    {
      key: "company_type",
      header: "ประเภทคู่ค้า",
      sortable: true,
      render: (c) => (
        <span
          className={`rounded-lg px-2 py-0.5 text-xs font-semibold ${
            c.company_type === "supplier"
              ? "bg-emerald-50 text-emerald-800"
              : c.company_type === "buyer"
              ? "bg-blue-50 text-blue-800"
              : "bg-amber-50 text-amber-800"
          }`}
        >
          {companyTypeLabel(c.company_type)}
        </span>
      ),
    },
    {
      key: "phone",
      header: "เบอร์โทร",
      render: (c) => <span className="font-mono-num text-xs">{c.phone || "-"}</span>,
    },
    {
      key: "tax_id",
      header: "เลขผู้เสียภาษี",
      render: (c) => <span className="font-mono-num text-xs text-stone-600">{c.tax_id || "-"}</span>,
    },
    {
      key: "is_active",
      header: "สถานะ",
      sortable: true,
      render: (c) => (
        <span
          className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            c.is_active ? "bg-emerald-100 text-emerald-800" : "bg-stone-200 text-stone-500"
          }`}
        >
          {c.is_active ? "ใช้งาน" : "ปิดใช้งาน"}
        </span>
      ),
    },
    {
      key: "actions",
      header: "จัดการ",
      align: "right",
      render: (c) =>
        canManage ? (
          <button
            type="button"
            onClick={() => {
              setCId(c.id);
              setCCode(c.code);
              setCName(c.name);
              setCPhone(c.phone);
              setCAddr(c.address);
              setCTax(c.tax_id);
              setCType(c.company_type);
              setCActive(c.is_active);
              setShowModal(true);
            }}
            className="inline-flex items-center gap-1 rounded-xl border border-stone-200 bg-white px-3 py-1 text-xs font-semibold hover:bg-stone-100 cursor-pointer"
          >
            <Edit3 className="h-3.5 w-3.5" />
            แก้ไข
          </button>
        ) : (
          <span className="text-xs text-stone-400">-</span>
        ),
    },
  ];

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-bold text-stone-900">
            <Building2 className="h-6 w-6 text-amber-700" />
            จัดการคู่ค้า / บริษัท
          </h1>
          <p className="text-sm text-stone-500">
            ทะเบียนเกษตรกร ผู้ขายข้าวเปลือก ลูกค้าผู้ซื้อข้าวสาร เบอร์ติดต่อ และเลขประจำตัวผู้เสียภาษี
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void loadData()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
          >
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            รีเฟรช
          </button>
          {canManage && (
            <button
              type="button"
              onClick={openNewCompany}
              className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 cursor-pointer"
            >
              <Plus className="h-4 w-4" />
              เพิ่มคู่ค้าใหม่
            </button>
          )}
        </div>
      </div>

      {/* Partner Type Filter Strip */}
      <div className="flex flex-wrap items-center gap-1.5 rounded-2xl border border-stone-200 bg-white p-2 shadow-2xs">
        {TYPE_OPTIONS.map((opt) => {
          const active = typeFilter === opt.value;
          const count = typeCounts[opt.value] ?? 0;
          return (
            <button
              key={opt.value}
              type="button"
              onClick={() => setTypeFilter(opt.value)}
              className={`inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-semibold transition cursor-pointer ${
                active
                  ? "bg-amber-700 text-white shadow-2xs"
                  : "text-stone-600 hover:bg-stone-100 hover:text-stone-900"
              }`}
            >
              <span>{opt.label}</span>
              <span
                className={`rounded-md px-1.5 py-0.2 font-mono-num text-[11px] ${
                  active ? "bg-amber-800/80 text-amber-50" : "bg-stone-200/80 text-stone-600"
                }`}
              >
                {count}
              </span>
            </button>
          );
        })}
      </div>

      {errorMsg ? (
        <div className="flex flex-col items-center justify-center gap-2 rounded-2xl border border-rose-200 bg-rose-50/70 py-10 text-center">
          <AlertCircle className="h-6 w-6 text-rose-600" />
          <div className="text-sm font-bold text-rose-900">โหลดข้อมูลคู่ค้าไม่สำเร็จ</div>
          <div className="text-xs text-rose-700">{errorMsg}</div>
          <button
            type="button"
            onClick={() => void loadData()}
            className="mt-1 rounded-xl bg-rose-700 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-rose-800 cursor-pointer"
          >
            ลองใหม่อีกครั้ง
          </button>
        </div>
      ) : (
        <DataTable
          data={filteredCompanies}
          columns={columns}
          rowKey={(c) => c.id}
          loading={loading}
          searchPlaceholder="ค้นหารหัส ชื่อบริษัท เกษตรกร หรือเบอร์โทร..."
          emptyText="ยังไม่มีข้อมูลคู่ค้าในประเภทนี้"
        />
      )}

      <Modal
        open={showModal}
        onClose={() => setShowModal(false)}
        onSubmit={() => {
          if (!saving) void handleSaveCompany();
        }}
        title={cId ? "แก้ไขข้อมูลคู่ค้า / บริษัท" : "เพิ่มคู่ค้า / บริษัทใหม่"}
        footer={
          <>
            <button
              type="button"
              onClick={() => setShowModal(false)}
              className="rounded-xl border border-stone-300 px-4 py-2 text-sm cursor-pointer"
            >
              ยกเลิก
            </button>
            <button
              type="submit"
              disabled={saving}
              className="inline-flex items-center gap-2 rounded-xl bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
            >
              {saving && <Spinner className="h-4 w-4" />}
              บันทึกคู่ค้า
            </button>
          </>
        }
      >
        <div className="space-y-3.5">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="comp-code" className="mb-1 block text-xs font-semibold text-stone-600">
                รหัสคู่ค้า *
              </label>
              <input
                id="comp-code"
                value={cCode}
                onChange={(e) => setCCode(e.target.value)}
                placeholder="เช่น C004"
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="comp-type" className="mb-1 block text-xs font-semibold text-stone-600">
                ประเภทคู่ค้า
              </label>
              <select
                id="comp-type"
                value={cType}
                onChange={(e) => setCType(e.target.value as Company["company_type"])}
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
              >
                <option value="supplier">ผู้ขาย / เกษตรกร</option>
                <option value="buyer">ผู้ซื้อ / ลูกค้า</option>
                <option value="both">ทั้งรับซื้อและขายออก</option>
              </select>
            </div>
          </div>
          <div>
            <label htmlFor="comp-name" className="mb-1 block text-xs font-semibold text-stone-600">
              ชื่อบริษัท / เกษตรกร *
            </label>
            <input
              id="comp-name"
              value={cName}
              onChange={(e) => setCName(e.target.value)}
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
            />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="comp-phone" className="mb-1 block text-xs font-semibold text-stone-600">
                เบอร์โทรศัพท์
              </label>
              <input
                id="comp-phone"
                value={cPhone}
                onChange={(e) => setCPhone(e.target.value)}
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="comp-tax" className="mb-1 block text-xs font-semibold text-stone-600">
                เลขผู้เสียภาษี
              </label>
              <input
                id="comp-tax"
                value={cTax}
                onChange={(e) => setCTax(e.target.value)}
                className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
              />
            </div>
          </div>
          <div>
            <label htmlFor="comp-addr" className="mb-1 block text-xs font-semibold text-stone-600">
              ที่อยู่
            </label>
            <input
              id="comp-addr"
              value={cAddr}
              onChange={(e) => setCAddr(e.target.value)}
              className="w-full rounded-xl border border-stone-300 px-3 py-2 text-sm"
            />
          </div>
          <label className="flex items-center gap-2 text-sm cursor-pointer">
            <input
              type="checkbox"
              checked={cActive}
              onChange={(e) => setCActive(e.target.checked)}
              className="accent-amber-700 cursor-pointer"
            />
            เปิดใช้งานคู่ค้านี้
          </label>
        </div>
      </Modal>
    </div>
  );
}
