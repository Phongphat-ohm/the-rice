import type { Content, TDocumentDefinitions } from "pdfmake/interfaces";
import type { AppSettings, PaperSize, WeighTicket } from "../types/models";
import { formatMoney, formatThaiDateTime, formatWeight } from "./format";
import { buildExactQrContent } from "./pdfQr";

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

export interface SignatureOverrides {
  weigherName?: string;
  payerName?: string;
  receiverName?: string;
}

export type ReceiptPrintMode = "full" | "stamp_only";

export interface ReceiptPdfOptions {
  sigOverrides?: SignatureOverrides;
  printMode?: ReceiptPrintMode;
  offsetXMm?: number;
  offsetYMm?: number;
  showAlignmentGuides?: boolean;
}

interface MeasuredSlotPosition {
  pageNumber: number;
  left: number;
  top: number;
}

function paymentMethodLabel(method: string): string {
  if (method === "transfer") return "โอนเงิน";
  if (method === "cheque") return "เช็ค";
  return "เงินสด";
}

function createRubberStampPng(ticket: WeighTicket): string | null {
  if (ticket.payment_status !== "paid" || ticket.status === "voided") return null;
  if (typeof document === "undefined") return null;

  const isBuy = ticket.transaction_type === "buy";
  const color = isBuy ? "#b91c1c" : "#047857";
  const titleTh = isBuy ? "จ่ายเงินแล้ว" : "รับเงินแล้ว";
  const titleEn = isBuy ? "PAID" : "RECEIVED";
  const dateText = formatThaiDateTime(ticket.paid_at);
  const methodText = paymentMethodLabel(ticket.payment_method);

  const canvas = document.createElement("canvas");
  canvas.width = 520;
  canvas.height = 220;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;

  ctx.save();
  ctx.translate(canvas.width / 2, canvas.height / 2);
  ctx.rotate((-6 * Math.PI) / 180);
  ctx.globalAlpha = 0.92;

  const w = 468;
  const h = 156;
  const rx = -w / 2;
  const ry = -h / 2;

  const roundRect = (x: number, y: number, rw: number, rh: number, r: number) => {
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.lineTo(x + rw - r, y);
    ctx.quadraticCurveTo(x + rw, y, x + rw, y + r);
    ctx.lineTo(x + rw, y + rh - r);
    ctx.quadraticCurveTo(x + rw, y + rh, x + rw - r, y + rh);
    ctx.lineTo(x + r, y + rh);
    ctx.quadraticCurveTo(x, y + rh, x, y + rh - r);
    ctx.lineTo(x, y + r);
    ctx.quadraticCurveTo(x, y, x + r, y);
    ctx.closePath();
  };

  ctx.strokeStyle = color;
  ctx.lineWidth = 9;
  roundRect(rx, ry, w, h, 20);
  ctx.stroke();

  ctx.lineWidth = 3;
  roundRect(rx + 12, ry + 12, w - 24, h - 24, 12);
  ctx.stroke();

  ctx.fillStyle = color;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.font = '700 54px "IBM Plex Sans Thai", "Segoe UI", sans-serif';
  ctx.fillText(titleTh, 0, -24);

  ctx.font = '700 24px "IBM Plex Sans Thai", "Segoe UI", sans-serif';
  ctx.fillText(`${titleEn}  •  ${methodText}`, 0, 22);

  ctx.font = '600 19px "IBM Plex Sans Thai", "Segoe UI", sans-serif';
  ctx.fillText(dateText, 0, 52);

  ctx.restore();
  return canvas.toDataURL("image/png");
}

function buildReceiptBlock(
  ticket: WeighTicket,
  settings: AppSettings,
  badge: string,
  compact: boolean,
  contentWidth: number,
  printedAtLabel: string,
  qrNode: Content,
  blockIndex: number,
  sigOverrides?: SignatureOverrides,
  stampPng?: string | null
): Content {
  const isBuy = ticket.transaction_type === "buy";
  const docTitle = isBuy
    ? "ใบเสร็จจ่ายเงินค่าข้าว / ใบชั่งรับซื้อ"
    : "ใบเสร็จรับเงิน / ใบชั่งขายออก";

  const companyDisplay = ticket.company_code
    ? `${ticket.company_code} - ${ticket.company_name_snapshot}`
    : ticket.company_name_snapshot;

  const productDisplay = ticket.product_code
    ? `${ticket.product_code} - ${ticket.product_name_snapshot}`
    : ticket.product_name_snapshot;

  const defaultWeigher = (settings.sig_weigher_name || ticket.created_by || "").trim();
  const defaultPayer =
    ticket.payment_status === "paid"
      ? (ticket.paid_by || settings.sig_payer_name || "").trim()
      : "";
  const defaultReceiver = (settings.sig_receiver_name || "").trim();

  const weigherName = (
    sigOverrides?.weigherName !== undefined ? sigOverrides.weigherName : defaultWeigher
  ).trim();
  const payerName =
    ticket.payment_status === "paid"
      ? (sigOverrides?.payerName !== undefined ? sigOverrides.payerName : defaultPayer).trim()
      : "";
  const receiverName = (
    sigOverrides?.receiverName !== undefined ? sigOverrides.receiverName : defaultReceiver
  ).trim();

  const weightDeductLabel =
    ticket.weight_deduct_mode === "percent"
      ? `${formatWeight(ticket.weight_deduct_value)} %`
      : `${formatWeight(ticket.weight_deduct_value)} กก.`;

  const priceLabel = `${formatMoney(ticket.unit_price)} บาท/${
    ticket.price_unit === "ton" ? "ตัน" : "กก."
  }`;

  const moneyDeductLabel =
    ticket.money_deduct_mode === "per_ton"
      ? `${formatMoney(ticket.money_deduct_value)} บาท/ตัน`
      : `${formatMoney(ticket.money_deduct_value)} บาท`;

  const fs = compact ? 9.5 : 11.8;
  const titleFs = compact ? 13.5 : 18;
  const subFs = compact ? 8.4 : 10.2;
  const padY = compact ? 2.2 : 5.5;

  const kvRow = (
    label: string,
    value: string,
    bold = false,
    fillColor?: string,
    color?: string
  ) => [
    {
      text: label,
      fontSize: fs,
      bold,
      color: color ?? "#44403c",
      fillColor,
      margin: [5, padY, 5, padY] as [number, number, number, number],
    },
    {
      text: value,
      fontSize: fs,
      bold,
      alignment: "right" as const,
      color: color ?? "#1c1917",
      fillColor,
      margin: [5, padY, 5, padY] as [number, number, number, number],
    },
  ];

  const stampBoxWidth = compact ? 196 : 246;
  const stampBoxHeight = compact ? 66 : 94;
  // Match total outer height of stampBox (cell height + 2pt top/bottom padding)
  const qrSize = stampBoxHeight + 4;

  return {
    stack: [
      {
        columns: [
          {
            width: "*",
            stack: [
              { text: settings.mill_name, fontSize: titleFs, bold: true, color: "#1c1917" },
              { text: settings.mill_address, fontSize: subFs, color: "#57534e", margin: [0, 1, 0, 0] },
              {
                text: `โทร. ${settings.mill_phone}${
                  settings.mill_tax_id ? `  |  เลขผู้เสียภาษี ${settings.mill_tax_id}` : ""
                }`,
                fontSize: subFs,
                color: "#57534e",
                margin: [0, 1, 0, 0],
              },
            ],
          },
          {
            width: "auto",
            alignment: "right",
            stack: [
              {
                text: `  ${badge}  `,
                fontSize: subFs,
                bold: true,
                color: "#92400e",
                background: "#fef3c7",
                margin: [0, 0, 0, 3],
              },
              { text: docTitle, fontSize: fs + 2, bold: true, color: "#1c1917" },
              ...(ticket.status === "voided"
                ? [
                    {
                      text: "*** ยกเลิกเอกสารแล้ว (VOID) ***",
                      fontSize: fs,
                      bold: true,
                      color: "#dc2626",
                    },
                  ]
                : []),
            ],
          },
        ],
        margin: [0, 0, 0, compact ? 4 : 8],
      },
      {
        canvas: [
          {
            type: "line",
            x1: 0,
            y1: 0,
            x2: contentWidth,
            y2: 0,
            lineWidth: 1.5,
            lineColor: "#b45309",
          },
        ],
        margin: [0, 0, 0, compact ? 5 : 10],
      },

      {
        table: {
          widths: ["15%", "35%", "16%", "34%"],
          body: [
            [
              { text: "เลขที่:", fontSize: fs, color: "#57534e" },
              { text: ticket.ticket_no, fontSize: fs, bold: true },
              { text: "ทะเบียนรถ:", fontSize: fs, color: "#57534e" },
              { text: ticket.license_plate, fontSize: fs, bold: true },
            ],
            [
              { text: "บริษัท:", fontSize: fs, color: "#57534e" },
              { text: companyDisplay, fontSize: fs, bold: true },
              { text: "สินค้า:", fontSize: fs, color: "#57534e" },
              { text: productDisplay, fontSize: fs, bold: true },
            ],
            [
              { text: "เวลารถเข้า:", fontSize: fs, color: "#57534e" },
              { text: formatThaiDateTime(ticket.time_in), fontSize: fs },
              { text: "เวลารถออก:", fontSize: fs, color: "#57534e" },
              { text: formatThaiDateTime(ticket.time_out), fontSize: fs },
            ],
            ...(ticket.warehouse_name_snapshot
              ? [
                  [
                    { text: "โกดัง / คลัง:", fontSize: fs, color: "#57534e" },
                    { text: ticket.warehouse_name_snapshot, fontSize: fs, bold: true, colSpan: 3 },
                    {},
                    {},
                  ],
                ]
              : []),
          ],
        },
        layout: {
          hLineWidth: () => 0,
          vLineWidth: () => 0,
          paddingLeft: () => 4,
          paddingRight: () => 4,
          paddingTop: () => (compact ? 1.5 : 3),
          paddingBottom: () => (compact ? 1.5 : 3),
          fillColor: () => "#fafaf9",
        },
        margin: [0, 0, 0, compact ? 5 : 12],
      },

      {
        columns: [
          {
            width: "49%",
            table: {
              widths: ["*", "auto"],
              body: [
                kvRow("น้ำหนักเข้า", `${formatWeight(ticket.weight_in)} กก.`),
                kvRow("น้ำหนักออก", `${formatWeight(ticket.weight_out)} กก.`),
                kvRow("น้ำหนักสุทธิ", `${formatWeight(ticket.net_weight)} กก.`, true, "#f5f5f4"),
                kvRow("หักน้ำหนัก", weightDeductLabel),
                kvRow(
                  "ยอดหักน้ำหนัก",
                  `-${formatWeight(ticket.weight_deduct_amount)} กก.`,
                  false,
                  undefined,
                  "#b91c1c"
                ),
                kvRow(
                  "น้ำหนักคงเหลือ",
                  `${formatWeight(ticket.remaining_weight)} กก.`,
                  true,
                  "#fef3c7",
                  "#78350f"
                ),
              ],
            },
            layout: {
              hLineWidth: () => 0.5,
              vLineWidth: () => 0.5,
              hLineColor: () => "#d6d3d1",
              vLineColor: () => "#d6d3d1",
            },
          },
          { width: "2%", text: "" },
          {
            width: "49%",
            table: {
              widths: ["*", "auto"],
              body: [
                kvRow("ราคา", priceLabel),
                kvRow("เป็นเงิน", `${formatMoney(ticket.gross_amount)} บาท`, true),
                kvRow("หักเงิน", moneyDeductLabel),
                kvRow(
                  "ยอดหักเงิน",
                  `-${formatMoney(ticket.money_deduct_amount)} บาท`,
                  false,
                  undefined,
                  "#b91c1c"
                ),
                kvRow(
                  "คงเหลือสุทธิ",
                  `${formatMoney(ticket.net_amount)} บาท`,
                  true,
                  "#fde68a",
                  "#78350f"
                ),
                kvRow("หมายเหตุ", ticket.remarks || "-", false),
              ],
            },
            layout: {
              hLineWidth: () => 0.5,
              vLineWidth: () => 0.5,
              hLineColor: () => "#d6d3d1",
              vLineColor: () => "#d6d3d1",
            },
          },
        ],
        margin: [0, 0, 0, compact ? 4 : 16],
      },

      {
        columns: [
          {
            width: "33%",
            alignment: "center",
            stack: [
              {
                text: "ลงชื่อ ___________________________",
                fontSize: fs - 0.5,
                color: "#57534e",
                margin: [0, compact ? 10 : 38, 0, 0],
              },
              {
                text: weigherName
                  ? `( ${weigherName} )`
                  : "( ............................................ )",
                fontSize: fs - 0.4,
                bold: Boolean(weigherName),
                color: "#1c1917",
                margin: [0, 3, 0, 0],
              },
              {
                text: "ผู้ชั่ง / พนักงาน",
                fontSize: subFs,
                color: "#57534e",
                margin: [0, 1.5, 0, 0],
              },
            ],
          },
          {
            width: "33%",
            alignment: "center",
            stack: [
              {
                id: `sign-line-${blockIndex}`,
                text: "ลงชื่อ ___________________________",
                fontSize: fs - 0.5,
                color: "#57534e",
                margin: [0, compact ? 10 : 38, 0, 0],
              },
              {
                id: `payer-${blockIndex}`,
                text: payerName ? `( ${payerName} )` : "\u00A0",
                fontSize: fs - 0.4,
                bold: Boolean(payerName),
                color: "#1c1917",
                margin: [0, 3, 0, 0],
              },
              {
                text: isBuy ? "ผู้จ่ายเงิน" : "ผู้รับเงิน",
                fontSize: subFs,
                color: "#57534e",
                margin: [0, 1.5, 0, 0],
              },
            ],
          },
          {
            width: "34%",
            alignment: "center",
            stack: [
              {
                text: "ลงชื่อ ___________________________",
                fontSize: fs - 0.5,
                color: "#57534e",
                margin: [0, compact ? 10 : 38, 0, 0],
              },
              {
                text: receiverName
                  ? `( ${receiverName} )`
                  : "( ............................................ )",
                fontSize: fs - 0.4,
                bold: Boolean(receiverName),
                color: "#1c1917",
                margin: [0, 3, 0, 0],
              },
              {
                text: isBuy ? "ผู้รับเงิน / คนขับรถ" : "ผู้รับสินค้า / คนขับรถ",
                fontSize: subFs,
                color: "#57534e",
                margin: [0, 1.5, 0, 0],
              },
            ],
          },
        ],
        margin: [0, 0, 0, compact ? 6 : 18],
      },

      {
        columns: [
          {
            width: "*",
            columns: [
              {
                width: qrSize + 4,
                stack: [qrNode],
              },
              {
                width: "*",
                margin: [10, compact ? 18 : 30, 0, 0],
                stack: [
                  {
                    text: `รหัสใบเสร็จ: ${ticket.ticket_no}`,
                    fontSize: fs,
                    bold: true,
                    color: "#1c1917",
                  },
                  {
                    text: "สแกน QR Code ที่หน้าการเงินเพื่อตรวจสอบและจ่าย/รับเงิน",
                    fontSize: subFs,
                    color: "#57534e",
                    margin: [0, 2, 0, 0],
                  },
                ],
              },
            ],
          },
          {
            width: stampBoxWidth,
            table: {
              widths: ["*"],
              heights: [stampBoxHeight],
              body: [
                [
                  (stampPng
                    ? {
                        id: `stamp-${blockIndex}`,
                        image: stampPng,
                        fit: [stampBoxWidth - 8, stampBoxHeight - 4],
                        alignment: "center",
                        margin: [0, 0, 0, 0],
                      }
                    : {
                        id: `stamp-${blockIndex}`,
                        stack: [
                          {
                            text: "ช่องประทับตราการเงิน",
                            fontSize: fs,
                            bold: true,
                            color: "#a8a29e",
                            alignment: "center",
                            margin: [0, compact ? 16 : 26, 0, 2],
                          },
                          {
                            text: isBuy ? "( รอจ่ายเงิน )" : "( รอรับเงิน )",
                            fontSize: fs - 1,
                            color: "#a8a29e",
                            alignment: "center",
                          },
                        ],
                      }) as any,
                ],
              ],
            },
            layout: {
              paddingLeft: () => 2,
              paddingRight: () => 2,
              paddingTop: () => 2,
              paddingBottom: () => 2,
              hLineWidth: () => 1,
              vLineWidth: () => 1,
              hLineColor: () => "#a8a29e",
              vLineColor: () => "#a8a29e",
              hLineStyle: () => ({ dash: { length: 4, space: 2.5 } }),
              vLineStyle: () => ({ dash: { length: 4, space: 2.5 } }),
            },
          },
        ],
        margin: [0, 0, 0, compact ? 4 : 12],
      },

      {
        canvas: [
          {
            type: "line",
            x1: 0,
            y1: 0,
            x2: contentWidth,
            y2: 0,
            lineWidth: 0.5,
            lineColor: "#d6d3d1",
          },
        ],
        margin: [0, 0, 0, 3],
      },
      {
        columns: [
          {
            width: "*",
            text: "เอกสารนี้ออกโดยระบบออกเอกสารอัตโนมัติ (The Rice Mill System)",
            fontSize: compact ? 7.6 : 9.2,
            color: "#78716c",
          },
          {
            width: "auto",
            text: `พิมพ์เมื่อ: ${printedAtLabel}`,
            fontSize: compact ? 7.6 : 9.2,
            color: "#78716c",
            alignment: "right",
          },
        ],
      },
    ],
  };
}

function createPdfBuffer(pdfMake: any, docDefinition: TDocumentDefinitions): Promise<Uint8Array> {
  const pdfDoc = pdfMake.createPdf(docDefinition);

  // Support both pdfmake v0.3 Promise API and v0.2 callback API
  if (typeof pdfDoc.getBuffer === "function") {
    const maybePromise = pdfDoc.getBuffer();
    if (maybePromise && typeof maybePromise.then === "function") {
      return Promise.resolve(maybePromise).then((buf: Uint8Array) => new Uint8Array(buf));
    }
    return new Promise<Uint8Array>((resolve) => {
      pdfDoc.getBuffer((buf: Uint8Array) => resolve(new Uint8Array(buf)));
    });
  }

  return Promise.resolve(pdfDoc.getBlob()).then((blob: Blob) =>
    blob.arrayBuffer().then((arr: ArrayBuffer) => new Uint8Array(arr))
  );
}

function buildCornerGuides(
  pageWidth: number,
  pageHeight: number,
  margins: [number, number, number, number]
): Content[] {
  const [ml, mt, mr, mb] = margins;
  const x0 = ml;
  const y0 = mt;
  const x1 = pageWidth - mr;
  const y1 = pageHeight - mb;
  const arm = 12;

  return [
    {
      absolutePosition: { x: 0, y: 0 },
      canvas: [
        { type: "line", x1: x0, y1: y0, x2: x0 + arm, y2: y0, lineWidth: 0.75, lineColor: "#a8a29e" },
        { type: "line", x1: x0, y1: y0, x2: x0, y2: y0 + arm, lineWidth: 0.75, lineColor: "#a8a29e" },
        { type: "line", x1: x1 - arm, y1: y0, x2: x1, y2: y0, lineWidth: 0.75, lineColor: "#a8a29e" },
        { type: "line", x1: x1, y1: y0, x2: x1, y2: y0 + arm, lineWidth: 0.75, lineColor: "#a8a29e" },
        { type: "line", x1: x0, y1: y1, x2: x0 + arm, y2: y1, lineWidth: 0.75, lineColor: "#a8a29e" },
        { type: "line", x1: x0, y1: y1 - arm, x2: x0, y2: y1, lineWidth: 0.75, lineColor: "#a8a29e" },
        { type: "line", x1: x1 - arm, y1: y1, x2: x1, y2: y1, lineWidth: 0.75, lineColor: "#a8a29e" },
        { type: "line", x1: x1, y1: y1 - arm, x2: x1, y2: y1, lineWidth: 0.75, lineColor: "#a8a29e" },
      ],
    },
  ];
}

export async function generateReceiptPdfBytes(
  ticket: WeighTicket,
  settings: AppSettings,
  paperSize: PaperSize,
  optionsOrOverrides?: SignatureOverrides | ReceiptPdfOptions
): Promise<Uint8Array> {
  const options: ReceiptPdfOptions =
    optionsOrOverrides &&
    ("sigOverrides" in optionsOrOverrides ||
      "printMode" in optionsOrOverrides ||
      "offsetXMm" in optionsOrOverrides ||
      "offsetYMm" in optionsOrOverrides ||
      "showAlignmentGuides" in optionsOrOverrides)
      ? optionsOrOverrides
      : { sigOverrides: optionsOrOverrides as SignatureOverrides | undefined };

  const sigOverrides = options.sigOverrides;
  const printMode: ReceiptPrintMode = options.printMode ?? "full";
  const offsetXPt = (options.offsetXMm ?? 0) * 2.83465;
  const offsetYPt = (options.offsetYMm ?? 0) * 2.83465;
  const showAlignmentGuides = Boolean(options.showAlignmentGuides);

  const pdfMake = await getPdfMake();
  const stampPng = createRubberStampPng(ticket);
  const printedAtLabel = formatThaiDateTime(new Date().toISOString());

  const isA5 = paperSize === "a5_landscape";
  const isDuplicate = paperSize === "a4_half_duplicate";
  const isCompact = isA5 || isDuplicate;
  const stampBoxWidth = isCompact ? 196 : 246;
  const stampBoxHeight = isCompact ? 66 : 94;
  const fs = isCompact ? 9.5 : 11.8;
  const qrSize = stampBoxHeight + 4;
  const createQrNode = () =>
    buildExactQrContent({
      value: ticket.ticket_no,
      size: qrSize,
      eccLevel: "M",
    });

  // Printable width = 595.28 pt minus horizontal margins.
  const pageMargins: [number, number, number, number] = isA5
    ? [20, 13, 20, 11]
    : isDuplicate
    ? [24, 14, 24, 12]
    : [30, 26, 30, 24];
  const contentWidth = isA5 ? 555 : isDuplicate ? 547 : 535;
  const pageWidth = 595.28;
  const pageHeight = isA5 ? 419.53 : 841.89;

  const content: Content[] = isDuplicate
    ? [
        buildReceiptBlock(
          ticket,
          settings,
          "ต้นฉบับ / ORIGINAL",
          true,
          contentWidth,
          printedAtLabel,
          await createQrNode(),
          0,
          sigOverrides,
          stampPng
        ),
        {
          id: "cut-line-0",
          text: "- - - - - - - - - - - - - - - - - - - - - - - - ตัดตามรอยปะ - - - - - - - - - - - - - - - - - - - - - - - -",
          alignment: "center",
          fontSize: 7.5,
          color: "#a8a29e",
          margin: [0, 7, 0, 7],
        },
        buildReceiptBlock(
          ticket,
          settings,
          "สำเนา / COPY",
          true,
          contentWidth,
          printedAtLabel,
          await createQrNode(),
          1,
          sigOverrides,
          stampPng
        ),
      ]
    : [
        buildReceiptBlock(
          ticket,
          settings,
          "ต้นฉบับ / ORIGINAL",
          isA5,
          contentWidth,
          printedAtLabel,
          await createQrNode(),
          0,
          sigOverrides,
          stampPng
        ),
      ];

  const slotPositions: Record<string, MeasuredSlotPosition> = {};

  const docDefinition: TDocumentDefinitions = {
    pageSize: isA5 ? "A5" : "A4",
    pageOrientation: isA5 ? "landscape" : "portrait",
    pageMargins,
    defaultStyle: {
      font: "ThaiFont",
      fontSize: 10,
      color: "#1c1917",
    },
    watermark:
      ticket.status === "voided"
        ? { text: "ยกเลิก / VOID", color: "#dc2626", opacity: 0.16, bold: true }
        : undefined,
    content,
    ...(printMode === "stamp_only"
      ? {
          pageBreakBefore: (currentNode: any) => {
            if (currentNode?.id && currentNode?.startPosition) {
              slotPositions[currentNode.id] = {
                pageNumber: currentNode.startPosition.pageNumber ?? 1,
                left: currentNode.startPosition.left,
                top: currentNode.startPosition.top,
              };
            }
            return false;
          },
        }
      : {}),
  };

  if (printMode === "full") {
    return createPdfBuffer(pdfMake, docDefinition);
  }

  // Pass 1: Run exact full layout solely to capture exact coordinates of payer & stamp slots.
  await createPdfBuffer(pdfMake, docDefinition);

  const defaultPayer =
    ticket.payment_status === "paid"
      ? (ticket.paid_by || settings.sig_payer_name || "").trim()
      : "";
  const payerName =
    ticket.payment_status === "paid"
      ? (sigOverrides?.payerName !== undefined ? sigOverrides.payerName : defaultPayer).trim()
      : "";
  const payerColWidth = contentWidth * 0.33;
  const blockCount = isDuplicate ? 2 : 1;

  const zeroLayout = {
    paddingLeft: () => 0,
    paddingRight: () => 0,
    paddingTop: () => 0,
    paddingBottom: () => 0,
    hLineWidth: () => 0,
    vLineWidth: () => 0,
  };

  const stampCellLayout = showAlignmentGuides
    ? {
        paddingLeft: () => 2,
        paddingRight: () => 2,
        paddingTop: () => 2,
        paddingBottom: () => 2,
        hLineWidth: () => 0.75,
        vLineWidth: () => 0.75,
        hLineColor: () => "#a8a29e",
        vLineColor: () => "#a8a29e",
        hLineStyle: () => ({ dash: { length: 4, space: 2.5 } }),
        vLineStyle: () => ({ dash: { length: 4, space: 2.5 } }),
      }
    : {
        paddingLeft: () => 2,
        paddingRight: () => 2,
        paddingTop: () => 2,
        paddingBottom: () => 2,
        hLineWidth: () => 0,
        vLineWidth: () => 0,
      };

  const overlayContent: Content[] = [];

  if (showAlignmentGuides) {
    overlayContent.push(...buildCornerGuides(pageWidth, pageHeight, pageMargins));
    const cutPos = slotPositions["cut-line-0"];
    if (isDuplicate && cutPos) {
      overlayContent.push({
        absolutePosition: { x: cutPos.left + offsetXPt, y: cutPos.top + 4 + offsetYPt },
        canvas: [
          {
            type: "line",
            x1: 0,
            y1: 0,
            x2: contentWidth,
            y2: 0,
            lineWidth: 0.6,
            lineColor: "#a8a29e",
            dash: { length: 4, space: 4 },
          },
        ],
      });
    }
  }

  for (let i = 0; i < blockCount; i++) {
    const signLinePos = slotPositions[`sign-line-${i}`];
    const payerPos = slotPositions[`payer-${i}`];
    const stampPos = slotPositions[`stamp-${i}`];

    if (showAlignmentGuides && signLinePos) {
      overlayContent.push({
        absolutePosition: { x: signLinePos.left + offsetXPt, y: signLinePos.top + offsetYPt },
        table: {
          widths: [payerColWidth],
          body: [
            [
              {
                text: "ลงชื่อ ___________________________",
                fontSize: fs - 0.5,
                color: "#a8a29e",
                alignment: "center",
              },
            ],
          ],
        },
        layout: zeroLayout,
      });
    }

    if (payerPos && payerName) {
      overlayContent.push({
        absolutePosition: { x: payerPos.left + offsetXPt, y: payerPos.top + offsetYPt },
        table: {
          widths: [payerColWidth],
          body: [
            [
              {
                text: `( ${payerName} )`,
                fontSize: fs - 0.4,
                bold: true,
                color: "#1c1917",
                alignment: "center",
              },
            ],
          ],
        },
        layout: zeroLayout,
      });
    }

    if (stampPos && stampPng) {
      overlayContent.push({
        absolutePosition: {
          x: stampPos.left - 2 + offsetXPt,
          y: stampPos.top - 2 + offsetYPt,
        },
        table: {
          widths: [stampBoxWidth - 4],
          heights: [stampBoxHeight],
          body: [
            [
              {
                image: stampPng,
                fit: [stampBoxWidth - 8, stampBoxHeight - 4],
                alignment: "center",
                margin: [0, 0, 0, 0],
              },
            ],
          ],
        },
        layout: stampCellLayout,
      });
    }
  }

  const overlayDocDef: TDocumentDefinitions = {
    pageSize: isA5 ? "A5" : "A4",
    pageOrientation: isA5 ? "landscape" : "portrait",
    pageMargins: [0, 0, 0, 0],
    defaultStyle: {
      font: "ThaiFont",
      fontSize: 10,
      color: "#1c1917",
    },
    content: overlayContent,
  };

  return createPdfBuffer(pdfMake, overlayDocDef);
}
