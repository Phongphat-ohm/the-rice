import type { Content, TDocumentDefinitions } from "pdfmake/interfaces";
import type { AppSettings, PaperSize, WeighTicket } from "../types/models";
import { formatMoney, formatThaiDateTime, formatWeight } from "./format";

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
      : (settings.sig_payer_name || "").trim();
  const defaultReceiver = (settings.sig_receiver_name || "").trim();

  const weigherName = (
    sigOverrides?.weigherName !== undefined ? sigOverrides.weigherName : defaultWeigher
  ).trim();
  const payerName = (
    sigOverrides?.payerName !== undefined ? sigOverrides.payerName : defaultPayer
  ).trim();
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

  const fs = compact ? 8.8 : 10.5;
  const titleFs = compact ? 12 : 15.5;
  const padY = compact ? 1.8 : 3.5;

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
      margin: [4, padY, 4, padY] as [number, number, number, number],
    },
    {
      text: value,
      fontSize: fs,
      bold,
      alignment: "right" as const,
      color: color ?? "#1c1917",
      fillColor,
      margin: [4, padY, 4, padY] as [number, number, number, number],
    },
  ];

  const qrSize = compact ? 62 : 84;
  const stampBoxWidth = compact ? 190 : 238;
  const stampBoxHeight = compact ? 64 : 88;

  return {
    stack: [
      {
        columns: [
          {
            width: "*",
            stack: [
              { text: settings.mill_name, fontSize: titleFs, bold: true, color: "#1c1917" },
              { text: settings.mill_address, fontSize: fs - 0.8, color: "#57534e" },
              {
                text: `โทร. ${settings.mill_phone}${
                  settings.mill_tax_id ? `  |  เลขผู้เสียภาษี ${settings.mill_tax_id}` : ""
                }`,
                fontSize: fs - 0.8,
                color: "#57534e",
              },
            ],
          },
          {
            width: "auto",
            alignment: "right",
            stack: [
              {
                text: `  ${badge}  `,
                fontSize: fs - 0.8,
                bold: true,
                color: "#92400e",
                background: "#fef3c7",
                margin: [0, 0, 0, 2],
              },
              { text: docTitle, fontSize: fs + 1.5, bold: true, color: "#1c1917" },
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
        margin: [0, 0, 0, 4],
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
            lineColor: "#1c1917",
          },
        ],
        margin: [0, 0, 0, 5],
      },

      {
        table: {
          widths: ["18%", "32%", "18%", "32%"],
          body: [
            [
              { text: "1. เลขที่:", fontSize: fs, color: "#57534e" },
              { text: ticket.ticket_no, fontSize: fs, bold: true },
              { text: "2. ทะเบียนรถ:", fontSize: fs, color: "#57534e" },
              { text: ticket.license_plate, fontSize: fs, bold: true },
            ],
            [
              { text: "3. บริษัท:", fontSize: fs, color: "#57534e" },
              { text: companyDisplay, fontSize: fs, bold: true },
              { text: "4. สินค้า:", fontSize: fs, color: "#57534e" },
              { text: productDisplay, fontSize: fs, bold: true },
            ],
            [
              { text: "5. เวลารถเข้า:", fontSize: fs, color: "#57534e" },
              { text: formatThaiDateTime(ticket.time_in), fontSize: fs },
              { text: "6. เวลารถออก:", fontSize: fs, color: "#57534e" },
              { text: formatThaiDateTime(ticket.time_out), fontSize: fs },
            ],
            ...(ticket.warehouse_name_snapshot
              ? [
                  [
                    { text: "โกดัง / คลัง:", fontSize: fs, color: "#57534e" },
                    { text: ticket.warehouse_name_snapshot, fontSize: fs, colSpan: 3 },
                    {},
                    {},
                  ],
                ]
              : []),
          ],
        },
        layout: "noBorders",
        margin: [0, 0, 0, 5],
      },

      {
        columns: [
          {
            width: "49%",
            table: {
              widths: ["*", "auto"],
              body: [
                kvRow("10. น้ำหนักเข้า", `${formatWeight(ticket.weight_in)} กก.`),
                kvRow("11. น้ำหนักออก", `${formatWeight(ticket.weight_out)} กก.`),
                kvRow("12. น้ำหนักสุทธิ", `${formatWeight(ticket.net_weight)} กก.`, true, "#f5f5f4"),
                kvRow("7. หักน้ำหนัก", weightDeductLabel),
                kvRow(
                  "13. ยอดหักน้ำหนัก",
                  `-${formatWeight(ticket.weight_deduct_amount)} กก.`,
                  false,
                  undefined,
                  "#b91c1c"
                ),
                kvRow(
                  "14. น้ำหนักคงเหลือ",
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
                kvRow("8. ราคา", priceLabel),
                kvRow("15. เป็นเงิน", `${formatMoney(ticket.gross_amount)} บาท`, true),
                kvRow("9. หักเงิน", moneyDeductLabel),
                kvRow(
                  "16. ยอดหักเงิน",
                  `-${formatMoney(ticket.money_deduct_amount)} บาท`,
                  false,
                  undefined,
                  "#b91c1c"
                ),
                kvRow(
                  "17. คงเหลือสุทธิ",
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
        margin: [0, 0, 0, compact ? 6 : 16],
      },

      {
        columns: [
          {
            width: "33%",
            alignment: "center",
            stack: [
              {
                text: "ลงชื่อ ___________________________",
                fontSize: fs - 0.3,
                color: "#57534e",
                margin: [0, compact ? 14 : 34, 0, 0],
              },
              {
                text: weigherName
                  ? `( ${weigherName} )`
                  : "( ............................................ )",
                fontSize: fs - 0.3,
                bold: Boolean(weigherName),
                color: "#1c1917",
                margin: [0, 3, 0, 0],
              },
              {
                text: "ผู้ชั่ง / พนักงาน",
                fontSize: fs - 0.8,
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
                text: "ลงชื่อ ___________________________",
                fontSize: fs - 0.3,
                color: "#57534e",
                margin: [0, compact ? 14 : 34, 0, 0],
              },
              {
                text: payerName
                  ? `( ${payerName} )`
                  : "( ............................................ )",
                fontSize: fs - 0.3,
                bold: Boolean(payerName),
                color: "#1c1917",
                margin: [0, 3, 0, 0],
              },
              {
                text: isBuy ? "ผู้จ่ายเงิน" : "ผู้รับเงิน",
                fontSize: fs - 0.8,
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
                fontSize: fs - 0.3,
                color: "#57534e",
                margin: [0, compact ? 14 : 34, 0, 0],
              },
              {
                text: receiverName
                  ? `( ${receiverName} )`
                  : "( ............................................ )",
                fontSize: fs - 0.3,
                bold: Boolean(receiverName),
                color: "#1c1917",
                margin: [0, 3, 0, 0],
              },
              {
                text: isBuy ? "ผู้รับเงิน / คนขับรถ" : "ผู้รับสินค้า / คนขับรถ",
                fontSize: fs - 0.8,
                color: "#57534e",
                margin: [0, 1.5, 0, 0],
              },
            ],
          },
        ],
        margin: [0, 0, 0, compact ? 8 : 16],
      },

      {
        columns: [
          {
            width: "*",
            columns: [
              {
                width: qrSize + 4,
                qr: ticket.ticket_no,
                fit: qrSize,
                eccLevel: "M",
              },
              {
                width: "*",
                margin: [8, compact ? 10 : 18, 0, 0],
                stack: [
                  {
                    text: `รหัสใบเสร็จ: ${ticket.ticket_no}`,
                    fontSize: fs,
                    bold: true,
                    color: "#1c1917",
                  },
                  {
                    text: "สแกน QR Code ที่หน้าการเงินเพื่อตรวจสอบและจ่าย/รับเงิน",
                    fontSize: fs - 1.3,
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
                  stampPng
                    ? {
                        image: stampPng,
                        fit: [stampBoxWidth - 8, stampBoxHeight - 4],
                        alignment: "center",
                        margin: [0, 0, 0, 0],
                      }
                    : {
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
                      },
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
        margin: [0, 0, 0, compact ? 5 : 12],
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
            fontSize: compact ? 7.2 : 8.5,
            color: "#78716c",
          },
          {
            width: "auto",
            text: `พิมพ์เมื่อ: ${printedAtLabel}`,
            fontSize: compact ? 7.2 : 8.5,
            color: "#78716c",
            alignment: "right",
          },
        ],
      },
    ],
  };
}

export async function generateReceiptPdfBytes(
  ticket: WeighTicket,
  settings: AppSettings,
  paperSize: PaperSize,
  sigOverrides?: SignatureOverrides
): Promise<Uint8Array> {
  const pdfMake = await getPdfMake();
  const stampPng = createRubberStampPng(ticket);
  const printedAtLabel = formatThaiDateTime(new Date().toISOString());

  const isA5 = paperSize === "a5_landscape";
  const isDuplicate = paperSize === "a4_half_duplicate";

  // Printable width = 595.28 pt minus horizontal margins.
  const pageMargins: [number, number, number, number] = isA5
    ? [22, 16, 22, 14]
    : isDuplicate
    ? [26, 16, 26, 14]
    : [30, 26, 30, 24];
  const contentWidth = isA5 ? 551 : isDuplicate ? 543 : 535;

  const content: Content[] = isDuplicate
    ? [
        buildReceiptBlock(
          ticket,
          settings,
          "ต้นฉบับ / ORIGINAL",
          true,
          contentWidth,
          printedAtLabel,
          sigOverrides,
          stampPng
        ),
        {
          text: "- - - - - - - - - - - - - - - - - - - - - - - - ตัดตามรอยปะ - - - - - - - - - - - - - - - - - - - - - - - -",
          alignment: "center",
          fontSize: 7.5,
          color: "#a8a29e",
          margin: [0, 10, 0, 10],
        },
        buildReceiptBlock(
          ticket,
          settings,
          "สำเนา / COPY",
          true,
          contentWidth,
          printedAtLabel,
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
          sigOverrides,
          stampPng
        ),
      ];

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
  };

  const pdfDoc = pdfMake.createPdf(docDefinition);

  // Support both pdfmake v0.3 Promise API and v0.2 callback API
  if (typeof pdfDoc.getBuffer === "function") {
    const maybePromise = pdfDoc.getBuffer();
    if (maybePromise && typeof maybePromise.then === "function") {
      const buf = await maybePromise;
      return new Uint8Array(buf);
    }
    return await new Promise<Uint8Array>((resolve) => {
      pdfDoc.getBuffer((buf: Uint8Array) => resolve(new Uint8Array(buf)));
    });
  }

  const blob: Blob = await pdfDoc.getBlob();
  return new Uint8Array(await blob.arrayBuffer());
}
