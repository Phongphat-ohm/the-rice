import { useEffect, useState } from "react";
import { Download, ExternalLink, QrCode, X } from "lucide-react";
import { api } from "../lib/api";
import { generateQueueSlipPdfBytes } from "../lib/pdfQueueSlip";
import { swal } from "../lib/swal";
import type { AppSettings, QueueSlipWidth, WeighTicket } from "../types/models";
import { PageLoader, Spinner } from "./Loading";

interface Props {
  ticket: WeighTicket;
  settings: AppSettings;
  onClose: () => void;
}

export function QueueSlipModal({ ticket, settings, onClose }: Props) {
  const [widthMode, setWidthMode] = useState<QueueSlipWidth>(
    settings.queue_slip_width || "80mm"
  );
  const [pdfBytes, setPdfBytes] = useState<Uint8Array | null>(null);
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [generating, setGenerating] = useState(true);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    let objectUrl: string | null = null;

    const build = async () => {
      setGenerating(true);
      try {
        const bytes = await generateQueueSlipPdfBytes(ticket, settings, widthMode);
        if (!active) return;
        setPdfBytes(bytes);
        const blob = new Blob([bytes.buffer as ArrayBuffer], { type: "application/pdf" });
        objectUrl = URL.createObjectURL(blob);
        setPdfUrl(objectUrl);
      } catch (err) {
        if (active) void swal.alertError("สร้างบัตรคิว PDF ไม่สำเร็จ", String(err));
      } finally {
        if (active) setGenerating(false);
      }
    };

    void build();
    return () => {
      active = false;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [ticket, settings, widthMode]);

  const handleSaveOrOpen = async (openAfter: boolean) => {
    if (!pdfBytes) return;
    setSaving(true);
    try {
      const code = ticket.queue_code || ticket.ticket_no;
      const filename = `QUEUE_${code}_${widthMode}.pdf`;
      const savedPath = await api.saveExportFile(filename, Array.from(pdfBytes));
      if (openAfter) {
        await api.openFileInOs(savedPath);
        void swal.toastSuccess(`เปิดบัตรคิว ${code} (${widthMode}) เรียบร้อย`);
      } else {
        void swal.toastSuccess(`บันทึกบัตรคิว PDF แล้ว: ${filename}`);
      }
    } catch (err) {
      void swal.alertError("บันทึกบัตรคิวไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "p") {
        e.preventDefault();
        if (!generating && !saving && pdfBytes) {
          void handleSaveOrOpen(true);
        }
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (!generating && !saving && pdfBytes) {
          void handleSaveOrOpen(false);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, generating, saving, pdfBytes, widthMode, ticket.queue_code, ticket.ticket_no]);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-stone-950/55 p-4 backdrop-blur-xs">
      <div className="flex h-[86vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-stone-200 bg-white shadow-2xl">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-stone-200 bg-stone-50 px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <div className="rounded-xl bg-amber-100 p-2 text-amber-800">
              <QrCode className="h-5 w-5" />
            </div>
            <div>
              <h3 className="font-bold text-stone-900">
                บัตรคิวรถ — {ticket.queue_code || ticket.ticket_no}
              </h3>
              <p className="text-xs text-stone-500">
                ทะเบียน {ticket.license_plate} • สลิปเครื่องพิมพ์ความร้อน 58mm / 80mm พร้อม QR Code
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <select
              value={widthMode}
              onChange={(e) => setWidthMode(e.target.value as QueueSlipWidth)}
              disabled={generating}
              className="rounded-xl border border-stone-300 bg-white px-2.5 py-1.5 text-xs font-semibold"
            >
              <option value="58mm">ขนาด 58 mm</option>
              <option value="80mm">ขนาด 80 mm</option>
            </select>

            <button
              disabled={generating || saving || !pdfBytes}
              onClick={() => void handleSaveOrOpen(false)}
              className="inline-flex items-center gap-1 rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer"
            >
              <Download className="h-3.5 w-3.5" />
              บันทึก
            </button>

            <button
              disabled={generating || saving || !pdfBytes}
              onClick={() => void handleSaveOrOpen(true)}
              title="พิมพ์บัตรคิว (Ctrl+P)"
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-amber-800 cursor-pointer"
            >
              {saving ? <Spinner className="h-3.5 w-3.5" /> : <ExternalLink className="h-3.5 w-3.5" />}
              พิมพ์บัตรคิว
              <kbd className="rounded bg-amber-900/50 px-1 py-0.5 text-[10px] font-mono-num">
                Ctrl+P
              </kbd>
            </button>

            <button
              onClick={onClose}
              className="rounded-lg p-1.5 text-stone-500 hover:bg-stone-200/70 cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="flex-1 bg-stone-200/70">
          {generating || !pdfUrl ? (
            <PageLoader label={`กำลังสร้างบัตรคิวขนาด ${widthMode}...`} />
          ) : (
            <iframe
              src={pdfUrl}
              title={`Queue Slip ${ticket.queue_code}`}
              className="h-full w-full border-0"
            />
          )}
        </div>
      </div>
    </div>
  );
}
