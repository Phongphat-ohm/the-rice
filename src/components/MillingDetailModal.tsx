import { useState } from "react";
import { FileDown, Ban, Edit3, History } from "lucide-react";
import { api, getCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { categoryLabel, formatThaiDateTime, formatWeight } from "../lib/format";
import { millingStatusLabel } from "../lib/milling";
import { generateMillingReportPdfBytes } from "../lib/pdfMillingReport";
import { swal } from "../lib/swal";
import type { AppSettings, MillingBatch, SessionUser } from "../types/models";
import { Modal } from "./Modal";
import { Spinner } from "./Loading";

interface Props {
  batch: MillingBatch | null;
  settings: AppSettings;
  user: SessionUser;
  onClose: () => void;
  onEdit: (batch: MillingBatch) => void;
  onVoided: (batch: MillingBatch) => void;
}

export function MillingDetailModal({ batch, settings, user, onClose, onEdit, onVoided }: Props) {
  const caps = getCapabilities();
  const canVoid = caps.canWriteMilling && hasPermission(user, "milling.void");
  const canEdit = caps.canWriteMilling && hasPermission(user, "milling.edit");
  const [printing, setPrinting] = useState(false);

  const handlePrintPdf = async () => {
    if (!batch) return;
    setPrinting(true);
    try {
      const bytes = await generateMillingReportPdfBytes(batch, settings);
      const filename = `${batch.batch_no}.pdf`;
      const savedPath = await api.saveExportFile(filename, Array.from(bytes));
      await api.openFileInOs(savedPath);
      void swal.toastSuccess(`สร้างใบสรุปรอบสี ${filename} เรียบร้อย`);
    } catch (err) {
      void swal.alertError("สร้างไฟล์ PDF ไม่สำเร็จ", String(err));
    } finally {
      setPrinting(false);
    }
  };

  const handleVoid = async () => {
    if (!batch || !canVoid) return;
    const reason = await swal.promptReason(
      `ยกเลิกรอบสี ${batch.batch_no}`,
      "ระบบจะคืนสต็อกข้าวเปลือกและหักคืนผลผลิตที่รับเข้าคลังโดยอัตโนมัติ กรุณาระบุเหตุผล:"
    );
    if (!reason) return;
    try {
      const updated = await api.voidMillingBatch(batch.id, reason);
      void swal.toastSuccess(`ยกเลิกรอบสี ${updated.batch_no} และคืนสต็อกเรียบร้อย`);
      onVoided(updated);
      onClose();
    } catch (err) {
      void swal.alertError("ยกเลิกรอบสีไม่สำเร็จ", String(err));
    }
  };

  return (
    <Modal
      open={batch !== null}
      onClose={onClose}
      maxWidth="4xl"
      title={batch ? `รายละเอียดรอบสีข้าว: ${batch.batch_no}` : "รายละเอียดรอบสีข้าว"}
      subtitle={
        batch
          ? `สถานะ: ${millingStatusLabel(batch.status)} | บันทึกโดย ${batch.created_by}`
          : undefined
      }
      footer={
        <div className="flex w-full items-center justify-between gap-2">
          <div>
            {batch && canVoid && batch.status !== "voided" && (
              <button
                type="button"
                onClick={() => void handleVoid()}
                className="inline-flex items-center gap-1.5 rounded-xl border border-rose-300 bg-rose-50 px-3.5 py-2 text-xs font-semibold text-rose-700 hover:bg-rose-100 cursor-pointer transition"
              >
                <Ban className="h-3.5 w-3.5" />
                ยกเลิกรอบสี (คืนสต็อก)
              </button>
            )}
          </div>
          <div className="flex items-center gap-2">
            {batch && canEdit && batch.status !== "voided" && (
              <button
                type="button"
                onClick={() => {
                  if (!canEdit) return;
                  onClose();
                  onEdit(batch);
                }}
                className="inline-flex items-center gap-1.5 rounded-xl border border-amber-300 bg-amber-50 px-3.5 py-2 text-xs font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer transition"
              >
                <Edit3 className="h-3.5 w-3.5" />
                แก้ไขข้อมูลรอบสี
              </button>
            )}
            <button
              type="button"
              onClick={() => void handlePrintPdf()}
              disabled={printing}
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-4 py-2 text-xs font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer transition"
            >
              {printing ? <Spinner className="h-3.5 w-3.5" /> : <FileDown className="h-3.5 w-3.5" />}
              พิมพ์ / บันทึก PDF
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl border border-stone-300 bg-white px-4 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
            >
              ปิด
            </button>
          </div>
        </div>
      }
    >
      {batch && (
        <div className="space-y-5">
          {/* Meta & KPIs */}
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
            <div className="rounded-xl border border-stone-200 bg-stone-50 p-3">
              <div className="text-[11px] text-stone-500">ข้าวเปลือกเข้าสี</div>
              <div className="font-mono-num text-base font-bold text-stone-900">
                {formatWeight(batch.total_input_kg)} กก.
              </div>
              <div className="text-[11px] text-stone-500 mt-0.5">
                เริ่ม {formatThaiDateTime(batch.started_at)}
              </div>
            </div>
            <div className="rounded-xl border border-emerald-200 bg-emerald-50/70 p-3">
              <div className="text-[11px] text-emerald-800">ผลผลิตรวม</div>
              <div className="font-mono-num text-base font-bold text-emerald-900">
                {formatWeight(batch.total_output_kg)} กก.
              </div>
              <div className="font-mono-num text-[11px] text-emerald-700 mt-0.5">
                Yield {batch.yield_percent.toFixed(2)}%
              </div>
            </div>
            <div className="rounded-xl border border-amber-200 bg-amber-50/70 p-3">
              <div className="text-[11px] text-amber-800">ข้าวสารที่ได้</div>
              <div className="font-mono-num text-base font-bold text-amber-900">
                {formatWeight(batch.milled_rice_kg)} กก.
              </div>
              <div className="font-mono-num text-[11px] text-amber-700 mt-0.5">
                อัตราข้าวสาร {batch.milled_rice_percent.toFixed(2)}%
              </div>
            </div>
            <div className="rounded-xl border border-rose-200 bg-rose-50/70 p-3">
              <div className="text-[11px] text-rose-800">น้ำหนักหาย (Loss)</div>
              <div className="font-mono-num text-base font-bold text-rose-900">
                {formatWeight(batch.loss_kg)} กก.
              </div>
              <div className="font-mono-num text-[11px] text-rose-700 mt-0.5">
                หาย {batch.loss_percent.toFixed(2)}%
              </div>
            </div>
          </div>

          {batch.status === "voided" && (
            <div className="rounded-xl border border-rose-300 bg-rose-50 px-4 py-3 text-xs text-rose-800">
              <span className="font-bold">รายการนี้ถูกยกเลิกแล้ว</span> โดย {batch.voided_by ?? "-"} เมื่อ{" "}
              {formatThaiDateTime(batch.voided_at)} | เหตุผล: {batch.void_reason ?? "-"}
            </div>
          )}

          {/* Inputs table */}
          <div>
            <h4 className="mb-2 text-xs font-bold text-stone-800">รายการข้าวเปลือกที่เบิกเข้าสี</h4>
            <div className="overflow-x-auto rounded-xl border border-stone-200">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                  <tr>
                    <th className="px-3 py-2 font-semibold">#</th>
                    <th className="px-3 py-2 font-semibold">ชนิดข้าวเปลือก</th>
                    <th className="px-3 py-2 font-semibold">คลังต้นทาง</th>
                    <th className="px-3 py-2 font-semibold text-right">น้ำหนัก (กก.)</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-stone-100">
                  {batch.inputs.map((inp, idx) => (
                    <tr key={inp.id}>
                      <td className="px-3 py-2 font-mono-num text-stone-500">{idx + 1}</td>
                      <td className="px-3 py-2 font-semibold text-stone-900">{inp.product_name_snapshot}</td>
                      <td className="px-3 py-2 text-stone-600">{inp.warehouse_name_snapshot}</td>
                      <td className="px-3 py-2 text-right font-mono-num font-semibold text-stone-900">
                        {formatWeight(inp.quantity_kg)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>

          {/* Outputs table */}
          <div>
            <h4 className="mb-2 text-xs font-bold text-stone-800">รายการผลผลิตที่ได้หลังสี (รับเข้าคลัง)</h4>
            <div className="overflow-x-auto rounded-xl border border-stone-200">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-stone-200 bg-stone-50 text-stone-600">
                  <tr>
                    <th className="px-3 py-2 font-semibold">#</th>
                    <th className="px-3 py-2 font-semibold">สินค้า</th>
                    <th className="px-3 py-2 font-semibold">หมวดหมู่</th>
                    <th className="px-3 py-2 font-semibold">คลังรับเข้า</th>
                    <th className="px-3 py-2 font-semibold text-right">น้ำหนัก (กก.)</th>
                    <th className="px-3 py-2 font-semibold text-right">สัดส่วน %</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-stone-100">
                  {batch.outputs.length === 0 ? (
                    <tr>
                      <td colSpan={6} className="px-3 py-4 text-center text-stone-500">
                        อยู่ระหว่างดำเนินการสีข้าว ยังไม่ได้บันทึกผลผลิต
                      </td>
                    </tr>
                  ) : (
                    batch.outputs.map((out, idx) => (
                      <tr key={out.id}>
                        <td className="px-3 py-2 font-mono-num text-stone-500">{idx + 1}</td>
                        <td className="px-3 py-2 font-semibold text-stone-900">{out.product_name_snapshot}</td>
                        <td className="px-3 py-2 text-stone-600">
                          {categoryLabel(out.product_category_snapshot)}
                        </td>
                        <td className="px-3 py-2 text-stone-600">{out.warehouse_name_snapshot}</td>
                        <td className="px-3 py-2 text-right font-mono-num font-semibold text-emerald-800">
                          {formatWeight(out.quantity_kg)}
                        </td>
                        <td className="px-3 py-2 text-right font-mono-num text-stone-700">
                          {out.yield_percent.toFixed(2)}%
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>

          {batch.remarks && (
            <div className="rounded-xl border border-stone-200 bg-stone-50 px-3.5 py-2.5 text-xs text-stone-700">
              <span className="font-semibold text-stone-900">หมายเหตุ:</span> {batch.remarks}
            </div>
          )}

          {/* Revision history section */}
          {(batch.revisions ?? []).length > 0 && (
            <div className="space-y-2 border-t border-stone-200 pt-4">
              <h4 className="flex items-center gap-1.5 text-xs font-bold text-amber-900">
                <History className="h-3.5 w-3.5 text-amber-700" />
                ประวัติการแก้ไข ({batch.revisions.length} ครั้ง)
              </h4>
              <div className="space-y-2">
                {batch.revisions.map((rev) => (
                  <div
                    key={rev.id}
                    className="rounded-xl border border-amber-200/80 bg-amber-50/50 px-3.5 py-2.5 text-xs"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-bold text-amber-950">
                        แก้ไขครั้งที่ {rev.revision_no} : {rev.reason}
                      </span>
                      <span className="text-[11px] text-stone-500">
                        โดย {rev.edited_by} | {formatThaiDateTime(rev.edited_at)}
                      </span>
                    </div>
                    <div className="mt-1 text-[11px] text-stone-700">{rev.summary_note}</div>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}
