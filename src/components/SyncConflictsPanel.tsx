import { useEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, RefreshCw } from "lucide-react";
import { api } from "../lib/api";
import { formatThaiDateTime } from "../lib/format";
import { swal } from "../lib/swal";
import type { SyncConflict } from "../types/models";
import { DataTable, type ColumnDef } from "./DataTable";
import { Modal } from "./Modal";

interface Props {
  canResolve: boolean;
  onResolved: () => void;
}

const TABLE_LABELS: Record<string, string> = {
  weigh_tickets: "ใบชั่งน้ำหนัก",
  milling_batches: "รอบสีข้าว",
  companies: "คู่ค้า",
  products: "สินค้า",
  warehouses: "โกดัง",
};

export function SyncConflictsPanel({ canResolve, onResolved }: Props) {
  const [conflicts, setConflicts] = useState<SyncConflict[]>([]);
  const [statusFilter, setStatusFilter] = useState<string>("pending");
  const [loading, setLoading] = useState(true);
  const [selected, setSelected] = useState<SyncConflict | null>(null);
  const [note, setNote] = useState("");
  const [resolving, setResolving] = useState(false);

  const load = async (st = statusFilter) => {
    setLoading(true);
    try {
      const list = await api.listSyncConflicts(st === "all" ? undefined : st);
      setConflicts(list);
    } catch (err) {
      void swal.toastError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load(statusFilter);
  }, [statusFilter]);

  const handleResolve = async (action: "keep_server" | "apply_incoming" | "dismiss") => {
    if (!selected || resolving) return;
    setResolving(true);
    try {
      await api.resolveSyncConflict({
        conflict_id: selected.id,
        action,
        note: note.trim(),
      });
      void swal.toastSuccess("บันทึกการตัดสินข้อขัดแย้งเรียบร้อยแล้ว");
      setSelected(null);
      setNote("");
      await load(statusFilter);
      onResolved();
    } catch (err) {
      void swal.alertError("ไม่สามารถดำเนินการแก้ข้อขัดแย้งได้", String(err));
    } finally {
      setResolving(false);
    }
  };

  const columns: ColumnDef<SyncConflict>[] = [
    {
      key: "created_at",
      header: "เวลาที่พบ",
      sortValue: (r) => r.created_at,
      render: (r) => (
        <span className="font-mono-num text-xs text-stone-600">
          {formatThaiDateTime(r.created_at)}
        </span>
      ),
    },
    {
      key: "entity_table",
      header: "ประเภทข้อมูล",
      sortValue: (r) => r.entity_table,
      searchValue: (r) => `${r.entity_table} ${TABLE_LABELS[r.entity_table] || ""}`,
      render: (r) => (
        <span className="font-semibold text-stone-900">
          {TABLE_LABELS[r.entity_table] || r.entity_table}
        </span>
      ),
    },
    {
      key: "reason",
      header: "สาเหตุความขัดแย้ง",
      searchValue: (r) => r.reason,
      render: (r) => <span className="text-sm text-stone-800">{r.reason}</span>,
    },
    {
      key: "status",
      header: "สถานะ",
      sortValue: (r) => r.status,
      render: (r) =>
        r.status === "pending" ? (
          <span className="inline-flex items-center gap-1 rounded-full bg-red-100 px-2.5 py-0.5 text-xs font-semibold text-red-800">
            <AlertTriangle className="h-3 w-3" />
            รอตรวจสอบ
          </span>
        ) : (
          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-100 px-2.5 py-0.5 text-xs font-semibold text-emerald-800">
            <CheckCircle2 className="h-3 w-3" />
            {r.status === "dismissed" ? "ปิดรายการ" : "แก้ไขแล้ว"}
          </span>
        ),
    },
    {
      key: "actions",
      header: "จัดการ",
      align: "right",
      render: (r) => (
        <button
          type="button"
          onClick={() => {
            setSelected(r);
            setNote("");
          }}
          className="rounded-lg border border-stone-300 bg-white px-3 py-1 text-xs font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer transition"
        >
          {r.status === "pending" && canResolve ? "ตรวจสอบ / ตัดสิน" : "ดูรายละเอียด"}
        </button>
      ),
    },
  ];

  return (
    <div className="space-y-4">
      <DataTable
        data={conflicts}
        columns={columns}
        rowKey={(r) => r.id}
        loading={loading}
        emptyText="ไม่พบรายการความขัดแย้งของข้อมูล"
        filterSlot={
          <div className="flex items-center gap-2">
            <select
              aria-label="กรองตามสถานะความขัดแย้ง"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
              className="h-9 rounded-xl border border-stone-300 bg-white px-3 text-xs font-semibold text-stone-800 cursor-pointer"
            >
              <option value="pending">รอตรวจสอบ</option>
              <option value="resolved">แก้ไขแล้ว</option>
              <option value="all">ทั้งหมด</option>
            </select>
            <button
              type="button"
              onClick={() => void load(statusFilter)}
              className="flex h-9 items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3 text-xs font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer transition"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              <span>รีเฟรช</span>
            </button>
          </div>
        }
      />

      {selected && (
        <Modal
          open={true}
          title="รายละเอียดข้อขัดแย้งของข้อมูล"
          onClose={() => !resolving && setSelected(null)}
          maxWidth="2xl"
        >
          <div className="space-y-4">
            <div className="rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-xs text-red-900">
              <div className="font-bold">สาเหตุ: {selected.reason}</div>
              <div className="mt-1 font-mono-num text-red-700">
                ตาราง: {selected.entity_table} | UUID: {selected.entity_uuid}
              </div>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
                <div className="mb-2 text-xs font-bold text-stone-800">
                  ข้อมูลฝั่งเซิร์ฟเวอร์ (ปัจจุบัน)
                </div>
                <pre className="max-h-60 overflow-auto rounded-lg bg-white p-2.5 text-[11px] font-mono-num text-stone-800 border border-stone-200">
                  {JSON.stringify(selected.local_json, null, 2)}
                </pre>
              </div>
              <div className="rounded-xl border border-amber-200 bg-amber-50/50 p-3">
                <div className="mb-2 text-xs font-bold text-amber-900">
                  ข้อมูลที่ส่งเข้ามาจากเครื่องชั่ง
                </div>
                <pre className="max-h-60 overflow-auto rounded-lg bg-white p-2.5 text-[11px] font-mono-num text-stone-800 border border-amber-200">
                  {JSON.stringify(selected.incoming_json, null, 2)}
                </pre>
              </div>
            </div>

            {selected.status === "pending" && canResolve && (
              <div className="space-y-3 border-t border-stone-200 pt-4">
                <div>
                  <label htmlFor="conflict-note" className="block text-xs font-semibold text-stone-700 mb-1">
                    หมายเหตุการตัดสิน (ไม่บังคับ)
                  </label>
                  <input
                    id="conflict-note"
                    type="text"
                    value={note}
                    onChange={(e) => setNote(e.target.value)}
                    placeholder="เช่น ตรวจสอบกับฝ่ายบัญชีแล้ว ยืนยันบิลที่ชำระเงิน"
                    className="w-full h-10 rounded-xl border border-stone-300 bg-white px-3 text-sm text-stone-900 focus:border-amber-600 focus:outline-none"
                  />
                </div>
                <div className="flex flex-wrap justify-end gap-2">
                  <button
                    type="button"
                    disabled={resolving}
                    onClick={() => void handleResolve("dismiss")}
                    className="rounded-xl border border-stone-300 bg-white px-4 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer"
                  >
                    ปิดรายการ
                  </button>
                  <button
                    type="button"
                    disabled={resolving}
                    onClick={() => void handleResolve("apply_incoming")}
                    className="rounded-xl border border-amber-300 bg-amber-50 px-4 py-2 text-xs font-semibold text-amber-900 hover:bg-amber-100 disabled:opacity-50 cursor-pointer"
                  >
                    ใช้ข้อมูลที่ส่งเข้ามา
                  </button>
                  <button
                    type="button"
                    disabled={resolving}
                    onClick={() => void handleResolve("keep_server")}
                    className="rounded-xl bg-amber-700 px-4 py-2 text-xs font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
                  >
                    ยึดข้อมูลเซิร์ฟเวอร์ (แนะนำ)
                  </button>
                </div>
              </div>
            )}
          </div>
        </Modal>
      )}
    </div>
  );
}
