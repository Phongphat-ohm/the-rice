import { useEffect, useState } from "react";
import { Banknote, CheckCircle2, Download, ExternalLink, FileText, RotateCcw, Stamp, X } from "lucide-react";
import { api, useCapabilities } from "../lib/api";
import { hasPermission } from "../lib/permissions";
import { formatMoney, formatThaiDateTime } from "../lib/format";
import { generateReceiptPdfBytes, type ReceiptPrintMode } from "../lib/pdfReceipt";
import { swal } from "../lib/swal";
import type { AppSettings, PaperSize, SessionUser, WeighTicket } from "../types/models";
import { PageLoader, Spinner } from "./Loading";

interface Props {
  ticket: WeighTicket;
  settings: AppSettings;
  user?: SessionUser | null;
  justPaid?: boolean;
  onTicketUpdated?: (updated: WeighTicket) => void;
  onClose: () => void;
}

export function PdfReceiptModal({
  ticket: initialTicket,
  settings,
  user,
  justPaid = false,
  onTicketUpdated,
  onClose,
}: Props) {
  const caps = useCapabilities();
  const [ticket, setTicket] = useState<WeighTicket>(initialTicket);
  const [paperSize, setPaperSize] = useState<PaperSize>(
    settings.default_paper_size || "a5_landscape"
  );
  const computeDefaultWeigher = (t: WeighTicket) =>
    (settings.sig_weigher_name || t.created_by || "").trim();
  const computeDefaultPayer = (t: WeighTicket) =>
    t.payment_status === "paid"
      ? (t.paid_by || settings.sig_payer_name || "").trim()
      : "";

  const [weigherName, setWeigherName] = useState(() => computeDefaultWeigher(initialTicket));
  const [payerName, setPayerName] = useState(() => computeDefaultPayer(initialTicket));
  const [receiverName, setReceiverName] = useState(settings.sig_receiver_name || "");

  const [pdfBytes, setPdfBytes] = useState<Uint8Array | null>(null);
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [generating, setGenerating] = useState(true);
  const [saving, setSaving] = useState(false);

  const [showQuickPay, setShowQuickPay] = useState(false);
  const [payMethod, setPayMethod] = useState<"cash" | "transfer" | "cheque">("cash");
  const [payRef, setPayRef] = useState("");
  const [paying, setPaying] = useState(false);

  // Wait until the PDF iframe finishes loading before playing the stamp animation.
  const [pendingStampAnim, setPendingStampAnim] = useState(justPaid);
  const [showStampAnim, setShowStampAnim] = useState(false);

  const [printMode, setPrintMode] = useState<ReceiptPrintMode>("full");
  const [showAlignmentGuides, setShowAlignmentGuides] = useState(false);
  const [offsetXMm, setOffsetXMm] = useState<number>(0);
  const [offsetYMm, setOffsetYMm] = useState<number>(0);

  const canStampOnly = ticket.payment_status === "paid" && ticket.status !== "voided";

  useEffect(() => {
    try {
      const raw = localStorage.getItem(`therice_stamp_offset_${paperSize}`);
      if (raw) {
        const parsed = JSON.parse(raw) as { x?: number; y?: number };
        setOffsetXMm(typeof parsed.x === "number" && Number.isFinite(parsed.x) ? parsed.x : 0);
        setOffsetYMm(typeof parsed.y === "number" && Number.isFinite(parsed.y) ? parsed.y : 0);
        return;
      }
    } catch {
      // ignore storage errors
    }
    setOffsetXMm(0);
    setOffsetYMm(0);
  }, [paperSize]);

  const updateOffsets = (nextX: number, nextY: number) => {
    const clamp = (v: number) => (Number.isFinite(v) ? Math.max(-30, Math.min(30, v)) : 0);
    const x = clamp(nextX);
    const y = clamp(nextY);
    setOffsetXMm(x);
    setOffsetYMm(y);
    try {
      localStorage.setItem(`therice_stamp_offset_${paperSize}`, JSON.stringify({ x, y }));
    } catch {
      // ignore storage errors
    }
  };

  useEffect(() => {
    if (!canStampOnly && printMode === "stamp_only") {
      setPrintMode("full");
    }
  }, [canStampOnly, printMode]);

  useEffect(() => {
    setTicket(initialTicket);
    setWeigherName(computeDefaultWeigher(initialTicket));
    setPayerName(computeDefaultPayer(initialTicket));
    if (justPaid) {
      setPendingStampAnim(true);
    }
  }, [initialTicket, justPaid]);

  useEffect(() => {
    if (!showStampAnim) return;
    const timer = setTimeout(() => setShowStampAnim(false), 1850);
    return () => clearTimeout(timer);
  }, [showStampAnim]);

  const handleIframeLoaded = () => {
    if (pendingStampAnim) {
      setPendingStampAnim(false);
      setTimeout(() => setShowStampAnim(true), 150);
    }
  };

  useEffect(() => {
    let active = true;
    let objectUrl: string | null = null;

    const build = async () => {
      setGenerating(true);
      try {
        const effectiveSigOverrides =
          settings.allow_manual_signer_edit || printMode === "stamp_only"
            ? { weigherName, payerName, receiverName }
            : undefined;
        const bytes = await generateReceiptPdfBytes(ticket, settings, paperSize, {
          sigOverrides: effectiveSigOverrides,
          printMode,
          offsetXMm,
          offsetYMm,
          showAlignmentGuides,
        });
        if (!active) return;
        setPdfBytes(bytes);
        const blob = new Blob([bytes.buffer as ArrayBuffer], { type: "application/pdf" });
        objectUrl = URL.createObjectURL(blob);
        setPdfUrl(objectUrl);
      } catch (err) {
        if (active) {
          void swal.alertError("ไม่สามารถสร้างไฟล์ PDF ได้", String(err));
        }
      } finally {
        if (active) setGenerating(false);
      }
    };

    const timer = setTimeout(() => {
      void build();
    }, 200);
    return () => {
      active = false;
      clearTimeout(timer);
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [
    ticket,
    settings,
    paperSize,
    weigherName,
    payerName,
    receiverName,
    printMode,
    offsetXMm,
    offsetYMm,
    showAlignmentGuides,
  ]);

  const handleQuickPay = async () => {
    if (
      !caps.canWritePayments ||
      ticket.status !== "completed" ||
      ticket.payment_status !== "unpaid" ||
      !hasPermission(user, "payments.pay")
    ) {
      return;
    }
    setPaying(true);
    try {
      const updated = await api.markTicketPaid({
        ticket_id: ticket.id,
        payment_method: payMethod,
        payment_reference: payRef,
      });
      setTicket(updated);
      setPayerName(computeDefaultPayer(updated));
      setShowQuickPay(false);
      setPendingStampAnim(true);
      onTicketUpdated?.(updated);
      void swal.toastSuccess(
        updated.transaction_type === "buy"
          ? `บันทึกจ่ายเงินบิล ${updated.ticket_no} เรียบร้อย`
          : `บันทึกรับเงินบิล ${updated.ticket_no} เรียบร้อย`
      );
    } catch (err) {
      void swal.alertError("ไม่สามารถบันทึกการชำระเงินได้", String(err));
    } finally {
      setPaying(false);
    }
  };

  const handleSavePdf = async (openAfterSave: boolean) => {
    if (!pdfBytes) return;
    setSaving(true);
    try {
      const filename = `${ticket.ticket_no}_${paperSize}${
        printMode === "stamp_only" ? "_stamp" : ""
      }.pdf`;
      if (!caps.isDesktop && openAfterSave) {
        if (pdfUrl) {
          window.open(pdfUrl, "_blank", "noopener,noreferrer");
          void swal.toastSuccess(`เปิดไฟล์ PDF ในแท็บใหม่แล้ว (${filename})`);
        }
        return;
      }
      const savedPath = await api.saveExportFile(filename, Array.from(pdfBytes));
      if (openAfterSave) {
        await api.openFileInOs(savedPath);
        void swal.toastSuccess(`เปิดไฟล์ PDF เรียบร้อย (${filename})`);
      } else if (caps.isDesktop) {
        void swal.alertSuccess("บันทึกไฟล์ PDF สำเร็จ", `ตำแหน่งไฟล์: ${savedPath}`);
      } else {
        void swal.toastSuccess(`ดาวน์โหลดไฟล์ ${filename} เรียบร้อยแล้ว`);
      }
    } catch (err) {
      void swal.alertError("บันทึกไฟล์ PDF ไม่สำเร็จ", String(err));
    } finally {
      setSaving(false);
    }
  };

  // Keyboard shortcuts: Esc = close, Ctrl+P = Print/Open PDF, Ctrl+S = Save PDF
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "p") {
        e.preventDefault();
        if (!generating && !saving && pdfBytes) {
          void handleSavePdf(true);
        }
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (!generating && !saving && pdfBytes) {
          void handleSavePdf(false);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, generating, saving, pdfBytes, paperSize, ticket.ticket_no]);

  const isBuy = ticket.transaction_type === "buy";
  const canQuickPay =
    caps.canWritePayments &&
    ticket.status === "completed" &&
    ticket.payment_status === "unpaid" &&
    hasPermission(user, "payments.pay");

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-stone-950/55 p-2 sm:p-4 backdrop-blur-xs">
      <div className="flex h-[95dvh] sm:h-[92vh] w-full max-w-5xl flex-col overflow-hidden rounded-2xl border border-stone-200 bg-white shadow-2xl">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-stone-200 bg-stone-50/90 px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <div className="rounded-xl bg-amber-100 p-2 text-amber-800">
              <FileText className="h-5 w-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h3 className="font-bold text-stone-900">
                  ใบเสร็จ PDF — {ticket.ticket_no}
                </h3>
                {ticket.payment_status === "paid" ? (
                  <span
                    className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-bold ${
                      isBuy
                        ? "bg-red-100 text-red-800 border border-red-200"
                        : "bg-emerald-100 text-emerald-800 border border-emerald-200"
                    }`}
                  >
                    <CheckCircle2 className="h-3 w-3" />
                    {isBuy ? "จ่ายเงินแล้ว" : "รับเงินแล้ว"}
                  </span>
                ) : ticket.status === "completed" ? (
                  <span className="rounded-full bg-amber-100 px-2.5 py-0.5 text-[11px] font-bold text-amber-900">
                    {isBuy ? "รอจ่ายเงิน" : "รอรับเงิน"}
                  </span>
                ) : null}
              </div>
              <p className="text-xs text-stone-500">
                สร้างโดย PDF Library (ฝังฟอนต์ไทยแท้ ขนาดกระดาษตรงมาตรฐาน)
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {canQuickPay && (
              <button
                type="button"
                onClick={() => setShowQuickPay((v) => !v)}
                className={`inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-sm font-bold text-white shadow-xs cursor-pointer ${
                  isBuy
                    ? "bg-red-700 hover:bg-red-800"
                    : "bg-emerald-700 hover:bg-emerald-800"
                }`}
              >
                <Banknote className="h-4 w-4" />
                {isBuy ? "จ่ายเงินทันที" : "รับเงินทันที"}
              </button>
            )}

            <div
              className="inline-flex rounded-xl border border-stone-300 bg-stone-100 p-0.5 text-xs font-semibold"
              role="group"
              aria-label="รูปแบบการพิมพ์"
            >
              <button
                type="button"
                aria-pressed={printMode === "full"}
                onClick={() => setPrintMode("full")}
                className={`rounded-lg px-2.5 py-1.5 transition cursor-pointer ${
                  printMode === "full"
                    ? "bg-white text-stone-900 shadow-xs"
                    : "text-stone-600 hover:text-stone-900"
                }`}
              >
                ใบเสร็จเต็มฉบับ
              </button>
              <button
                type="button"
                aria-pressed={printMode === "stamp_only"}
                disabled={!canStampOnly}
                title={
                  canStampOnly
                    ? "พิมพ์เฉพาะชื่อผู้จ่ายและตราปั๊มลงบนกระดาษใบเสร็จเดิม"
                    : "ต้องจ่ายหรือรับเงินบิลนี้ก่อน จึงจะพิมพ์เฉพาะตราปั๊มได้"
                }
                onClick={() => setPrintMode("stamp_only")}
                className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 transition ${
                  !canStampOnly
                    ? "text-stone-400 cursor-not-allowed"
                    : printMode === "stamp_only"
                    ? "bg-amber-700 text-white shadow-xs cursor-pointer"
                    : "text-stone-700 hover:text-stone-900 cursor-pointer"
                }`}
              >
                <Stamp className="h-3.5 w-3.5" aria-hidden="true" />
                เฉพาะตราปั๊ม + ชื่อผู้จ่าย
              </button>
            </div>

            <select
              value={paperSize}
              onChange={(e) => setPaperSize(e.target.value as PaperSize)}
              disabled={generating}
              aria-label="ขนาดกระดาษ"
              className="rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-sm font-medium text-stone-800"
            >
              <option value="a5_landscape">A5 แนวนอน (210 × 148 มม.)</option>
              <option value="a4_half_duplicate">A4 แนวตั้ง (ต้นฉบับ + สำเนา)</option>
              <option value="a4_full">A4 เต็มแผ่น (210 × 297 มม.)</option>
            </select>

            <button
              type="button"
              disabled={generating || saving || !pdfBytes}
              onClick={() => void handleSavePdf(false)}
              title="บันทึก PDF (Ctrl+S)"
              className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-sm font-semibold text-stone-700 hover:bg-stone-100 disabled:opacity-50 cursor-pointer"
            >
              {saving ? <Spinner /> : <Download className="h-4 w-4" />}
              บันทึก PDF
            </button>

            <button
              type="button"
              disabled={generating || saving || !pdfBytes}
              onClick={() => void handleSavePdf(true)}
              title="เปิดไฟล์ PDF / สั่งพิมพ์ (Ctrl+P)"
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-700 px-4 py-2 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50 cursor-pointer"
            >
              {saving ? <Spinner /> : <ExternalLink className="h-4 w-4" />}
              เปิดไฟล์ PDF / สั่งพิมพ์
              <kbd className="rounded bg-amber-900/50 px-1.5 py-0.5 text-[10px] font-mono-num">
                Ctrl+P
              </kbd>
            </button>

            <button
              type="button"
              onClick={onClose}
              title="ปิด (Esc)"
              className="rounded-lg p-2 text-stone-500 hover:bg-stone-200/70 hover:text-stone-800 cursor-pointer"
              aria-label="ปิด"
            >
              <X className="h-5 w-5" />
            </button>
          </div>
        </div>

        {showQuickPay && canQuickPay && (
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-amber-200 bg-amber-50/90 px-5 py-3 text-sm">
            <div className="font-bold text-amber-950">
              ยอด{isBuy ? "จ่ายสุทธิ" : "รับสุทธิ"}:{" "}
              <span className="font-mono-num text-base text-amber-800">
                {formatMoney(ticket.net_amount)} บาท
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <select
                value={payMethod}
                onChange={(e) =>
                  setPayMethod(e.target.value as "cash" | "transfer" | "cheque")
                }
                className="rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold"
              >
                <option value="cash">เงินสด</option>
                <option value="transfer">โอนเงินธนาคาร</option>
                <option value="cheque">เช็ค</option>
              </select>
              <input
                type="text"
                value={payRef}
                onChange={(e) => setPayRef(e.target.value)}
                placeholder="เลขอ้างอิงการโอน / หมายเหตุ (ถ้ามี)"
                className="w-56 rounded-xl border border-stone-300 bg-white px-3 py-1.5 text-xs focus:border-amber-600 focus:outline-none"
              />
              <button
                type="button"
                disabled={paying}
                onClick={() => void handleQuickPay()}
                className={`inline-flex items-center gap-1.5 rounded-xl px-4 py-1.5 text-xs font-bold text-white cursor-pointer ${
                  isBuy
                    ? "bg-red-700 hover:bg-red-800"
                    : "bg-emerald-700 hover:bg-emerald-800"
                }`}
              >
                {paying ? <Spinner className="h-3.5 w-3.5" /> : <CheckCircle2 className="h-3.5 w-3.5" />}
                ยืนยัน & ประทับตราลง PDF
              </button>
            </div>
          </div>
        )}

        {printMode === "stamp_only" && canStampOnly && (
          <div className="border-b border-amber-200 bg-amber-50/80 px-5 py-2.5 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex flex-wrap items-center gap-3">
                <label className="flex items-center gap-1.5 font-semibold text-stone-700">
                  <span>{isBuy ? "ชื่อผู้จ่ายเงิน:" : "ชื่อผู้รับเงิน:"}</span>
                  <input
                    type="text"
                    value={payerName}
                    onChange={(e) => setPayerName(e.target.value)}
                    placeholder="ระบุชื่อผู้จ่าย/ผู้รับเงิน"
                    className="w-44 rounded-lg border border-amber-300 bg-white px-2.5 py-1 text-xs font-medium text-stone-900 focus:border-amber-700 focus:outline-none"
                  />
                </label>

                <label className="flex items-center gap-1.5 font-semibold text-stone-700">
                  <span>ชดเชย X (มม.):</span>
                  <input
                    type="number"
                    step={0.5}
                    min={-30}
                    max={30}
                    value={offsetXMm}
                    onChange={(e) => updateOffsets(parseFloat(e.target.value || "0"), offsetYMm)}
                    className="w-18 rounded-lg border border-amber-300 bg-white px-2 py-1 text-xs font-mono-num text-stone-900 focus:border-amber-700 focus:outline-none"
                  />
                </label>

                <label className="flex items-center gap-1.5 font-semibold text-stone-700">
                  <span>ชดเชย Y (มม.):</span>
                  <input
                    type="number"
                    step={0.5}
                    min={-30}
                    max={30}
                    value={offsetYMm}
                    onChange={(e) => updateOffsets(offsetXMm, parseFloat(e.target.value || "0"))}
                    className="w-18 rounded-lg border border-amber-300 bg-white px-2 py-1 text-xs font-mono-num text-stone-900 focus:border-amber-700 focus:outline-none"
                  />
                </label>

                {(offsetXMm !== 0 || offsetYMm !== 0) && (
                  <button
                    type="button"
                    onClick={() => updateOffsets(0, 0)}
                    className="inline-flex items-center gap-1 rounded-lg border border-amber-300 bg-white px-2 py-1 text-xs font-semibold text-amber-900 hover:bg-amber-100 cursor-pointer"
                  >
                    <RotateCcw className="h-3 w-3" aria-hidden="true" />
                    รีเซ็ต 0
                  </button>
                )}
              </div>

              <label className="inline-flex items-center gap-1.5 font-medium text-stone-700 cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={showAlignmentGuides}
                  onChange={(e) => setShowAlignmentGuides(e.target.checked)}
                  className="h-3.5 w-3.5 accent-amber-700 cursor-pointer"
                />
                <span>แสดงเส้นประเทียบตำแหน่ง (ทดสอบกระดาษเปล่า)</span>
              </label>
            </div>
            <p className="mt-1.5 text-[11px] text-amber-900/90">
              วางกระดาษใบเสร็จเดิมเข้าเครื่องพิมพ์ตามขนาดกระดาษที่เลือก ({paperSize === "a5_landscape" ? "A5 แนวนอน" : paperSize === "a4_half_duplicate" ? "A4 แนวตั้ง ต้นฉบับ+สำเนา" : "A4 เต็มแผ่น"}) ระบบจะพิมพ์เฉพาะชื่อผู้จ่ายและตราประทับลงตำแหน่งเดิมอัตโนมัติ
            </p>
          </div>
        )}

        {settings.allow_manual_signer_edit && printMode === "full" && (
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5 border-b border-stone-200 bg-white px-5 py-2.5 text-xs">
            <div className="flex items-center gap-2">
              <span className="shrink-0 font-semibold text-stone-500">ผู้ชั่ง:</span>
              <input
                type="text"
                value={weigherName}
                onChange={(e) => setWeigherName(e.target.value)}
                placeholder="อัตโนมัติตามคนชั่ง"
                className="w-full rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs focus:border-amber-600 focus:bg-white focus:outline-none"
              />
            </div>
            <div className="flex items-center gap-2">
              <span className="shrink-0 font-semibold text-stone-500">
                {isBuy ? "ผู้จ่ายเงิน:" : "ผู้รับเงิน:"}
              </span>
              <input
                type="text"
                value={payerName}
                onChange={(e) => setPayerName(e.target.value)}
                disabled={ticket.payment_status !== "paid"}
                placeholder={
                  ticket.payment_status === "paid"
                    ? "อัตโนมัติหลังจ่าย/รับเงิน"
                    : "เว้นว่างจนกว่าจะจ่าย/รับเงิน"
                }
                className="w-full rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs focus:border-amber-600 focus:bg-white focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
              />
            </div>
            <div className="flex items-center gap-2">
              <span className="shrink-0 font-semibold text-stone-500">
                {isBuy ? "ผู้รับเงิน/คนขับ:" : "ผู้รับสินค้า/คนขับ:"}
              </span>
              <input
                type="text"
                value={receiverName}
                onChange={(e) => setReceiverName(e.target.value)}
                placeholder="เว้นว่าง = ไม่ฝังชื่อ"
                className="w-full rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs focus:border-amber-600 focus:bg-white focus:outline-none"
              />
            </div>
          </div>
        )}

        <div className="flex-1 bg-stone-200/70 relative overflow-hidden">
          {generating || !pdfUrl ? (
            <PageLoader label="กำลังสร้างเอกสาร PDF ขนาดมาตรฐาน..." />
          ) : (
            <iframe
              key={pdfUrl}
              src={pdfUrl}
              onLoad={handleIframeLoaded}
              title={`PDF ${ticket.ticket_no}`}
              className="h-full w-full border-0"
            />
          )}

          {showStampAnim && (
            <div className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center bg-stone-950/20 backdrop-blur-[1px]">
              <div className="relative flex items-center justify-center">
                <div
                  className={`animate-stamp-ring absolute h-44 w-80 rounded-3xl border-4 ${
                    isBuy ? "border-red-600/60" : "border-emerald-600/60"
                  }`}
                />
                <div
                  className={`animate-rubber-stamp rounded-2xl border-[5px] bg-white/90 px-8 py-4 text-center shadow-2xl ${
                    isBuy
                      ? "border-red-700 text-red-700"
                      : "border-emerald-700 text-emerald-700"
                  }`}
                >
                  <div
                    className={`rounded-xl border-2 px-6 py-2.5 ${
                      isBuy ? "border-red-700/70" : "border-emerald-700/70"
                    }`}
                  >
                    <div className="text-3xl font-extrabold tracking-wide">
                      {isBuy ? "จ่ายเงินแล้ว" : "รับเงินแล้ว"}
                    </div>
                    <div className="mt-0.5 text-sm font-bold tracking-widest uppercase">
                      {isBuy ? "PAID" : "RECEIVED"} •{" "}
                      {ticket.payment_method === "transfer"
                        ? "โอนเงิน"
                        : ticket.payment_method === "cheque"
                        ? "เช็ค"
                        : "เงินสด"}
                    </div>
                    <div className="mt-1 text-xs font-semibold font-mono-num opacity-85">
                      {formatThaiDateTime(ticket.paid_at)}
                    </div>
                  </div>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
