import { useEffect, useRef, useState } from "react";
import { Download, Printer, QrCode, Tag } from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import {
  generateCustomMillingSlipPdfBytes,
  type CmSlipPaperMode,
} from "../lib/pdfCustomMillingSlip";
import { generateBagTagsPdfBytes, type BagTagLayoutMode } from "../lib/pdfBagTags";
import { swal } from "../lib/swal";
import type { AppSettings, CmOrder } from "../types/models";
import { Modal } from "./Modal";
import { PageLoader, Spinner } from "./Loading";

interface Props {
  order: CmOrder | null;
  settings: AppSettings;
  initialDoc?: "slip" | "tags";
  onClose: () => void;
}

export function CustomMillingPrintModal({
  order,
  settings,
  initialDoc = "slip",
  onClose,
}: Props) {
  const caps = useCapabilities();
  const [docType, setDocType] = useState<"slip" | "tags">(initialDoc);
  const [slipMode, setSlipMode] = useState<CmSlipPaperMode>(
    settings.queue_slip_width === "58mm" ? "58mm" : "80mm"
  );
  const [tagLayout, setTagLayout] = useState<BagTagLayoutMode>(
    settings.queue_slip_width === "58mm" ? "thermal_58mm" : "thermal_80mm"
  );
  const [loading, setLoading] = useState(false);
  const [savingPdf, setSavingPdf] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [pdfBytes, setPdfBytes] = useState<Uint8Array | null>(null);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);

  useEffect(() => {
    setDocType(initialDoc);
  }, [initialDoc, order?.id]);

  useEffect(() => {
    if (!order) return;
    let cancelled = false;
    let createdUrl: string | null = null;

    const buildPdf = async () => {
      setLoading(true);
      setError(null);
      try {
        const bytes =
          docType === "slip"
            ? await generateCustomMillingSlipPdfBytes(order, settings, slipMode)
            : await generateBagTagsPdfBytes(order, settings, tagLayout);
        if (cancelled) return;

        const blob = new Blob([new Uint8Array(bytes)], { type: "application/pdf" });
        createdUrl = URL.createObjectURL(blob);
        setPdfBytes(bytes);
        setPdfUrl((prev) => {
          if (prev) URL.revokeObjectURL(prev);
          return createdUrl;
        });
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "ไม่สามารถสร้างไฟล์ PDF ได้");
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    };

    void buildPdf();
    return () => {
      cancelled = true;
      if (createdUrl) {
        URL.revokeObjectURL(createdUrl);
      }
    };
  }, [order, settings, docType, slipMode, tagLayout]);

  const handlePrint = () => {
    try {
      iframeRef.current?.contentWindow?.focus();
      iframeRef.current?.contentWindow?.print();
    } catch {
      swal.toastError("ไม่สามารถสั่งพิมพ์โดยตรงได้ กรุณากดบันทึก PDF เพื่อพิมพ์");
    }
  };

  const handleSavePdf = async () => {
    if (!order || !pdfBytes || savingPdf) return;
    setSavingPdf(true);
    const suffix = docType === "slip" ? `slip-${slipMode}` : `tags-${tagLayout}`;
    const filename = `${order.order_no}-${suffix}.pdf`;
    try {
      if (caps.isDesktop) {
        const savedPath = await api.saveExportFile(filename, Array.from(pdfBytes));
        await api.openFileInOs(savedPath);
        swal.toastSuccess("บันทึกและเปิดไฟล์ PDF แล้ว");
      } else {
        const blob = new Blob([new Uint8Array(pdfBytes)], { type: "application/pdf" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        URL.revokeObjectURL(url);
        swal.toastSuccess("ดาวน์โหลดไฟล์ PDF แล้ว");
      }
    } catch (err) {
      swal.toastError(err instanceof Error ? err.message : "ไม่สามารถบันทึกไฟล์ PDF ได้");
    } finally {
      setSavingPdf(false);
    }
  };

  return (
    <Modal
      open={Boolean(order)}
      title={order ? `พิมพ์เอกสารฝากสี: ${order.queue_code || order.order_no}` : "พิมพ์เอกสารฝากสี"}
      subtitle={order ? `${order.order_no} | ${order.customer_name} (${order.paddy_bags} ถุง)` : undefined}
      onClose={onClose}
      maxWidth="2xl"
      footer={
        <div className="flex w-full flex-wrap items-center justify-between gap-2">
          <button
            type="button"
            onClick={onClose}
            className="min-h-[44px] rounded-lg border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-50 cursor-pointer"
          >
            ปิดหน้าต่าง
          </button>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => void handleSavePdf()}
              disabled={loading || savingPdf || !pdfBytes}
              className="inline-flex min-h-[44px] items-center gap-2 rounded-lg border border-stone-300 bg-white px-4 py-2 text-sm font-semibold text-stone-800 hover:bg-stone-50 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
            >
              {savingPdf ? (
                <Spinner className="h-4 w-4" />
              ) : (
                <Download className="h-4 w-4" aria-hidden="true" />
              )}
              {savingPdf ? "กำลังบันทึก..." : "บันทึก PDF"}
            </button>
            <button
              type="button"
              onClick={handlePrint}
              disabled={loading || !pdfUrl}
              className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-amber-700 px-5 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
            >
              <Printer className="h-4 w-4" aria-hidden="true" />
              สั่งพิมพ์
            </button>
          </div>
        </div>
      }
    >
      <div className="space-y-4">
        {/* Document type & paper size selectors */}
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-stone-200 bg-stone-50 p-3">
          <div className="inline-flex rounded-lg border border-stone-200 bg-white p-1" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={docType === "slip"}
              onClick={() => setDocType("slip")}
              className={`inline-flex min-h-[40px] items-center gap-2 rounded-md px-3.5 text-sm font-semibold transition-colors cursor-pointer ${
                docType === "slip"
                  ? "bg-amber-700 text-white"
                  : "text-stone-700 hover:bg-stone-100"
              }`}
            >
              <QrCode className="h-4 w-4" aria-hidden="true" />
              ใบรับฝากสี (QR)
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={docType === "tags"}
              onClick={() => setDocType("tags")}
              className={`inline-flex min-h-[40px] items-center gap-2 rounded-md px-3.5 text-sm font-semibold transition-colors cursor-pointer ${
                docType === "tags"
                  ? "bg-amber-700 text-white"
                  : "text-stone-700 hover:bg-stone-100"
              }`}
            >
              <Tag className="h-4 w-4" aria-hidden="true" />
              Tag รายถุง ({order?.paddy_bags ?? 0} ถุง)
            </button>
          </div>

          {docType === "slip" ? (
            <div className="flex items-center gap-2">
              <label htmlFor="cm-slip-paper" className="text-xs font-semibold text-stone-600">
                ขนาดกระดาษ:
              </label>
              <select
                id="cm-slip-paper"
                value={slipMode}
                onChange={(e) => setSlipMode(e.target.value as CmSlipPaperMode)}
                className="min-h-[40px] rounded-lg border border-stone-300 bg-white px-3 text-sm font-medium text-stone-800 cursor-pointer"
              >
                <option value="80mm">ความร้อน 80mm</option>
                <option value="58mm">ความร้อน 58mm</option>
                <option value="a5">กระดาษปกติ A5</option>
              </select>
            </div>
          ) : (
            <div className="flex items-center gap-2">
              <label htmlFor="cm-tag-paper" className="text-xs font-semibold text-stone-600">
                ขนาด Tag:
              </label>
              <select
                id="cm-tag-paper"
                value={tagLayout}
                onChange={(e) => setTagLayout(e.target.value as BagTagLayoutMode)}
                className="min-h-[40px] rounded-lg border border-stone-300 bg-white px-3 text-sm font-medium text-stone-800 cursor-pointer"
              >
                <option value="thermal_80mm">ม้วนความร้อน 80mm</option>
                <option value="thermal_58mm">ม้วนความร้อน 58mm</option>
                <option value="a5_grid">กระดาษปกติ A5 (2 คอลัมน์)</option>
              </select>
            </div>
          )}
        </div>

        {/* PDF Preview Frame */}
        <div className="overflow-hidden rounded-xl border border-stone-200 bg-stone-100">
          {loading ? (
            <div className="flex h-[420px] items-center justify-center">
              <PageLoader label="กำลังสร้างไฟล์ PDF ภาษาไทย..." />
            </div>
          ) : error ? (
            <div className="flex h-[320px] flex-col items-center justify-center gap-2 p-6 text-center text-red-700">
              <p className="text-sm font-semibold">สร้าง PDF ไม่สำเร็จ</p>
              <p className="text-xs text-red-600">{error}</p>
            </div>
          ) : pdfUrl ? (
            <iframe
              ref={iframeRef}
              src={pdfUrl}
              title="พรีวิวเอกสารฝากสีข้าว"
              className="h-[460px] w-full border-0 bg-white"
            />
          ) : null}
        </div>
      </div>
    </Modal>
  );
}
