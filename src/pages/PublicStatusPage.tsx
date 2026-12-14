import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, Clock, PackageCheck, RefreshCw } from "lucide-react";
import { api } from "../lib/api";
import { formatMoney, formatThaiDateTime, formatWeight } from "../lib/format";
import type { CmOrderStatus, PublicCmStatus } from "../types/models";

interface Props {
  token: string;
}

const STEPS: Array<{ key: string; label: string }> = [
  { key: "queued", label: "รอสีข้าว" },
  { key: "milling", label: "กำลังสีข้าว" },
  { key: "ready", label: "พร้อมรับข้าว" },
  { key: "picked_up", label: "รับข้าวแล้ว" },
];

function stepIndexForStatus(status: CmOrderStatus): number {
  switch (status) {
    case "queued":
      return 0;
    case "milling":
      return 1;
    case "ready":
    case "partial_pickup":
      return 2;
    case "picked_up":
      return 3;
    default:
      return -1;
  }
}

export function PublicStatusPage({ token }: Props) {
  const [data, setData] = useState<PublicCmStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadStatus = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await api.getPublicCmStatus(token);
      setData(res);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (msg.includes("429") || msg.includes("ถี่เกินไป")) {
        setError("มีการตรวจสอบสถานะถี่เกินไป กรุณารอสักครู่แล้วกดรีเฟรชใหม่อีกครั้ง");
      } else {
        setError("ไม่พบข้อมูลใบรับฝากสีข้าว หรือลิงก์ไม่ถูกต้อง");
      }
      setData(null);
    } finally {
      setLoading(false);
    }
  }, [token]);

  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  const activeStep = data ? stepIndexForStatus(data.status) : -1;

  return (
    <div className="flex min-h-dvh flex-col bg-[#f7f6f3] text-stone-900">
      <main className="mx-auto w-full max-w-md flex-1 space-y-4 px-4 py-6">
        <header className="rounded-2xl border border-stone-200 bg-white p-5 text-center shadow-xs">
          <div className="text-xs font-semibold tracking-wide text-amber-800">
            ตรวจสอบสถานะการฝากสีข้าว
          </div>
          <h1 className="mt-1 text-xl font-bold text-stone-900">
            {data?.mill_name || "โรงสีข้าว"}
          </h1>
          {data && (
            <div className="mt-3 inline-flex flex-col items-center rounded-xl border border-amber-200 bg-amber-50 px-5 py-2.5">
              <span className="text-xs font-medium text-amber-800">รหัสคิวของคุณ</span>
              <span className="font-mono-num text-3xl font-bold text-amber-900">
                {data.queue_code || data.order_no}
              </span>
              <span className="font-mono-num text-xs text-stone-600">{data.order_no}</span>
            </div>
          )}
        </header>

        {loading && !data ? (
          <div className="rounded-2xl border border-stone-200 bg-white p-8 text-center text-sm text-stone-600">
            <RefreshCw className="mx-auto mb-2 h-6 w-6 animate-spin text-amber-700" aria-hidden="true" />
            กำลังโหลดสถานะใบฝากสีข้าว...
          </div>
        ) : error ? (
          <div className="rounded-2xl border border-red-200 bg-red-50 p-6 text-center">
            <AlertTriangle className="mx-auto mb-2 h-7 w-7 text-red-600" aria-hidden="true" />
            <p className="text-sm font-semibold text-red-900">{error}</p>
            <button
              type="button"
              onClick={() => void loadStatus()}
              className="mt-4 inline-flex min-h-[44px] items-center gap-2 rounded-xl bg-stone-800 px-4 py-2 text-sm font-semibold text-white hover:bg-stone-900 cursor-pointer"
            >
              <RefreshCw className="h-4 w-4" aria-hidden="true" />
              ลองใหม่อีกครั้ง
            </button>
          </div>
        ) : data ? (
          <>
            {/* Status Stepper */}
            <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
              {data.status === "voided" ? (
                <div className="flex items-center gap-3 rounded-xl border border-red-200 bg-red-50 p-3.5 text-red-900">
                  <AlertTriangle className="h-5 w-5 shrink-0 text-red-600" aria-hidden="true" />
                  <div>
                    <div className="text-sm font-bold">ใบรับฝากสีนี้ถูกยกเลิกแล้ว</div>
                    <div className="text-xs text-red-700">กรุณาติดต่อเจ้าหน้าที่โรงสีหากมีข้อสงสัย</div>
                  </div>
                </div>
              ) : (
                <ol className="space-y-3" aria-label="ขั้นตอนการสีข้าว">
                  {STEPS.map((step, idx) => {
                    const isDone = idx < activeStep || (idx === 3 && activeStep === 3);
                    const isCurrent = idx === activeStep && activeStep < 3;
                    return (
                      <li key={step.key} className="flex items-center gap-3">
                        <span
                          className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full border text-xs font-bold ${
                            isDone
                              ? "border-emerald-600 bg-emerald-600 text-white"
                              : isCurrent
                              ? "border-amber-700 bg-amber-100 text-amber-900"
                              : "border-stone-300 bg-stone-100 text-stone-500"
                          }`}
                        >
                          {isDone ? (
                            <CheckCircle2 className="h-4 w-4" aria-hidden="true" />
                          ) : (
                            idx + 1
                          )}
                        </span>
                        <div className="flex-1">
                          <div
                            className={`text-sm font-semibold ${
                              isDone || isCurrent ? "text-stone-900" : "text-stone-500"
                            }`}
                          >
                            {step.label}
                          </div>
                          {isCurrent && (
                            <div className="text-xs font-medium text-amber-800">
                              {data.status === "partial_pickup"
                                ? `รับไปแล้วบางส่วน คงเหลือ ${formatWeight(data.remaining_pickup_kg)} กก.`
                                : "สถานะปัจจุบัน"}
                            </div>
                          )}
                        </div>
                      </li>
                    );
                  })}
                </ol>
              )}
            </section>

            {/* Order Details (PDPA Masked Phone) */}
            <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
              <dl className="divide-y divide-stone-100 text-sm">
                <div className="flex justify-between gap-2 py-2">
                  <dt className="text-stone-500">ชื่อลูกค้า</dt>
                  <dd className="font-semibold text-stone-900">{data.customer_name}</dd>
                </div>
                {data.customer_phone_masked && (
                  <div className="flex justify-between gap-2 py-2">
                    <dt className="text-stone-500">เบอร์โทร</dt>
                    <dd className="font-mono-num text-stone-800">{data.customer_phone_masked}</dd>
                  </div>
                )}
                <div className="flex justify-between gap-2 py-2">
                  <dt className="text-stone-500">พันธุ์ข้าว</dt>
                  <dd className="font-medium text-stone-900">{data.rice_variety}</dd>
                </div>
                <div className="flex justify-between gap-2 py-2">
                  <dt className="text-stone-500">ข้าวเปลือกที่ฝาก</dt>
                  <dd className="font-mono-num font-medium text-stone-900">
                    {data.paddy_bags} ถุง
                    {data.paddy_weight_kg != null && data.paddy_weight_kg > 0
                      ? ` (${formatWeight(data.paddy_weight_kg)} กก.)`
                      : ""}
                  </dd>
                </div>
                {data.milled_rice_kg > 0 && (
                  <>
                    <div className="flex justify-between gap-2 py-2">
                      <dt className="text-stone-500">ข้าวสารที่ได้</dt>
                      <dd className="font-mono-num font-bold text-emerald-800">
                        {formatWeight(data.milled_rice_kg)} กก.
                        {data.milled_rice_bags != null ? ` (${data.milled_rice_bags} ถุง)` : ""}
                      </dd>
                    </div>
                    <div className="flex justify-between gap-2 py-2">
                      <dt className="text-stone-500">คงเหลือรอรับคืน</dt>
                      <dd className="font-mono-num font-bold text-amber-800">
                        {formatWeight(data.remaining_pickup_kg)} กก.
                      </dd>
                    </div>
                  </>
                )}
                <div className="flex justify-between gap-2 py-2">
                  <dt className="text-stone-500">ค่าบริการ</dt>
                  <dd className="font-mono-num font-semibold text-stone-900">
                    {data.fee_mode === "byproduct_exchange"
                      ? "ฟรี (โรงสีเก็บผลพลอยได้)"
                      : `${formatMoney(data.service_fee)} บาท (${
                          data.payment_status === "paid" ? "ชำระแล้ว" : "ยังไม่ชำระ"
                        })`}
                  </dd>
                </div>
              </dl>

              <div className="mt-4 flex items-center justify-between border-t border-stone-100 pt-3 text-xs text-stone-500">
                <span className="inline-flex items-center gap-1">
                  <Clock className="h-3.5 w-3.5" aria-hidden="true" />
                  อัปเดตล่าสุด {formatThaiDateTime(data.updated_at)}
                </span>
                {data.status === "ready" && (
                  <span className="inline-flex items-center gap-1 font-semibold text-emerald-700">
                    <PackageCheck className="h-3.5 w-3.5" aria-hidden="true" />
                    มารับข้าวได้แล้ว
                  </span>
                )}
              </div>
            </section>

            <button
              type="button"
              onClick={() => void loadStatus()}
              disabled={loading}
              className="flex min-h-[48px] w-full items-center justify-center gap-2 rounded-2xl bg-amber-700 px-4 py-3 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-60 cursor-pointer"
            >
              <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
              {loading ? "กำลังอัปเดต..." : "รีเฟรชสถานะล่าสุด"}
            </button>
          </>
        ) : null}
      </main>
    </div>
  );
}
