import type { Content, TDocumentDefinitions } from "pdfmake/interfaces";
import type { AppSettings, CmOrder } from "../types/models";
import { formatMoney, formatThaiDateTime, formatWeight } from "./format";
import { buildExactQrContent } from "./pdfQr";

export type CmSlipPaperMode = "58mm" | "80mm" | "a5";

let pdfMakeReady: Promise<any> | null = null;

async function getPdfMake() {
  if (!pdfMakeReady) {
    pdfMakeReady = (async () => {
      const [pdfMakeMod, { THAI_PDF_VFS }] = await Promise.all([
        import("pdfmake/build/pdfmake"),
        import("./thaiPdfFonts"),
      ]);
      const pdfMake: any = (pdfMakeMod as any).default ?? pdfMakeMod;
      if (typeof pdfMake.addVirtualFileSystem === "function") {
        pdfMake.addVirtualFileSystem(THAI_PDF_VFS);
      } else {
        pdfMake.vfs = THAI_PDF_VFS;
      }
      pdfMake.fonts = {
        ThaiFont: {
          normal: "ThaiRegular.ttf",
          bold: "ThaiBold.ttf",
          italics: "ThaiRegular.ttf",
          bolditalics: "ThaiBold.ttf",
        },
      };
      return pdfMake;
    })();
  }
  return pdfMakeReady;
}

async function pdfDocToBytes(pdfDoc: any): Promise<Uint8Array> {
  if (typeof pdfDoc.getBuffer === "function") {
    const maybePromise = pdfDoc.getBuffer();
    if (maybePromise && typeof maybePromise.then === "function") {
      return new Uint8Array(await maybePromise);
    }
    return await new Promise<Uint8Array>((resolve) => {
      pdfDoc.getBuffer((buf: Uint8Array) => resolve(new Uint8Array(buf)));
    });
  }
  const blob: Blob = await pdfDoc.getBlob();
  return new Uint8Array(await blob.arrayBuffer());
}

export function buildDualModeOrderQrUrl(publicToken: string, baseUrl?: string): string {
  const cleanBase = (baseUrl ?? (typeof window !== "undefined" ? window.location.origin : ""))
    .trim()
    .replace(/\/+$/, "");
  return cleanBase ? `${cleanBase}/q/${publicToken}` : `/q/${publicToken}`;
}

function formatFeeSummary(order: CmOrder): string {
  if (order.fee_mode === "byproduct_exchange") {
    return "สีฟรี (โรงสีเก็บผลพลอยได้)";
  }
  const unitLabel =
    order.fee_unit === "per_kg"
      ? "บาท/กก."
      : order.fee_unit === "per_bag"
      ? "บาท/ถุง"
      : "เหมาจ่าย";
  return `${formatMoney(order.service_fee)} บาท (${formatMoney(order.fee_rate)} ${unitLabel})`;
}

/**
 * Generates the Custom Rice Milling Deposit Slip PDF (ใบฝากสีข้าว)
 * with Thai IBM Plex Sans font and a Dual-Mode QR Code:
 * - Customers scan to view live status (PDPA masked phone)
 * - Staff scan at counter to record pickup & fee payment
 */
export async function generateCustomMillingSlipPdfBytes(
  order: CmOrder,
  settings: AppSettings,
  mode: CmSlipPaperMode = "80mm",
  baseUrl?: string
): Promise<Uint8Array> {
  const pdfMake = await getPdfMake();

  const isA5 = mode === "a5";
  const is58 = mode === "58mm";
  // A5 portrait: 148mm x 210mm = 419.53pt x 595.28pt
  const pageWidth = isA5 ? 419.53 : is58 ? 164.41 : 226.77;
  const pageHeight = isA5 ? 595.28 : is58 ? 430 : 480;
  const margin = isA5 ? 24 : is58 ? 8 : 12;
  const fs = isA5 ? 10.5 : is58 ? 8.5 : 10;
  const qrSize = isA5 ? 116 : is58 ? 92 : 118;

  const qrUrl = buildDualModeOrderQrUrl(order.public_token, baseUrl);
  const qrNode = await buildExactQrContent({
    value: qrUrl,
    size: qrSize,
    eccLevel: "M",
    alignment: "center",
    margin: [0, 4, 0, 6],
  });

  const infoRows: Array<[Content, Content]> = [
    [
      { text: "เลขที่ใบฝาก:", bold: true },
      { text: order.order_no, alignment: "right" },
    ],
    [
      { text: "ลูกค้า:", bold: true },
      { text: order.customer_name, alignment: "right", bold: true },
    ],
    [
      { text: "เบอร์โทร:", bold: true },
      { text: order.customer_phone || "-", alignment: "right" },
    ],
    [
      { text: "พันธุ์ข้าว:", bold: true },
      { text: order.rice_variety, alignment: "right" },
    ],
    [
      { text: "จำนวนถุง:", bold: true },
      { text: `${order.paddy_bags} ถุง`, alignment: "right", bold: true },
    ],
    [
      { text: "น้ำหนักข้าวเปลือก:", bold: true },
      {
        text:
          order.paddy_weight_kg != null && order.paddy_weight_kg > 0
            ? `${formatWeight(order.paddy_weight_kg)} กก.`
            : "ไม่ระบุ (ชั่งตามถุง)",
        alignment: "right",
      },
    ],
    [
      { text: "ค่าบริการ:", bold: true },
      { text: formatFeeSummary(order), alignment: "right" },
    ],
    [
      { text: "เวลารับฝาก:", bold: true },
      { text: formatThaiDateTime(order.created_at), alignment: "right" },
    ],
  ];

  if (order.remarks) {
    infoRows.push([
      { text: "หมายเหตุ:", bold: true },
      { text: order.remarks, alignment: "right" },
    ]);
  }

  const dividerWidth = pageWidth - margin * 2;
  const docDefinition: TDocumentDefinitions = {
    pageSize: isA5 ? "A5" : { width: pageWidth, height: pageHeight },
    pageMargins: [margin, margin, margin, margin],
    defaultStyle: {
      font: "ThaiFont",
      fontSize: fs,
      color: "#111111",
    },
    content: [
      {
        text: settings.mill_name || "โรงสีข้าว",
        alignment: "center",
        bold: true,
        fontSize: isA5 ? 14 : is58 ? 10.5 : 12.5,
      },
      ...(isA5 && settings.mill_phone
        ? [
            {
              text: `โทร. ${settings.mill_phone}`,
              alignment: "center" as const,
              fontSize: 9.5,
              color: "#44403c",
              margin: [0, 2, 0, 0] as [number, number, number, number],
            },
          ]
        : []),
      {
        text: "ใบรับฝากสีข้าว (Custom Milling Slip)",
        alignment: "center",
        fontSize: isA5 ? 11 : fs,
        margin: [0, 2, 0, 6],
      },
      {
        canvas: [
          {
            type: "line",
            x1: 0,
            y1: 0,
            x2: dividerWidth,
            y2: 0,
            lineWidth: 1,
            dash: { length: 3 },
          },
        ],
        margin: [0, 0, 0, 6],
      },
      {
        text: `คิว ${order.queue_code || order.order_no}`,
        alignment: "center",
        bold: true,
        fontSize: isA5 ? 24 : is58 ? 22 : 28,
        margin: [0, 2, 0, 4],
      },
      qrNode,
      {
        text: "สแกน QR เพื่อดูสถานะการสีข้าว / ยื่นรับข้าวคืน",
        alignment: "center",
        fontSize: isA5 ? 9 : fs - 1,
        color: "#44403c",
        margin: [0, 0, 0, 6],
      },
      {
        table: {
          widths: ["auto", "*"],
          body: infoRows,
        },
        layout: {
          hLineWidth: () => 0,
          vLineWidth: () => 0,
          paddingLeft: () => 0,
          paddingRight: () => 0,
          paddingTop: () => (isA5 ? 3.5 : is58 ? 1.8 : 2.5),
          paddingBottom: () => (isA5 ? 3.5 : is58 ? 1.8 : 2.5),
        },
      },
      {
        canvas: [
          {
            type: "line",
            x1: 0,
            y1: 0,
            x2: dividerWidth,
            y2: 0,
            lineWidth: 1,
            dash: { length: 3 },
          },
        ],
        margin: [0, 8, 0, 6],
      },
      {
        text: "กรุณาเก็บใบฝากนี้ไว้แสดงเมื่อมารับข้าวสารคืน",
        alignment: "center",
        fontSize: isA5 ? 9.5 : fs - 0.5,
        color: "#333333",
      },
    ],
  };

  const pdfDoc = pdfMake.createPdf(docDefinition);
  return pdfDocToBytes(pdfDoc);
}
