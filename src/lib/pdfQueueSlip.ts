import type { TDocumentDefinitions } from "pdfmake/interfaces";
import type { AppSettings, QueueSlipWidth, WeighTicket } from "../types/models";
import { formatThaiDateTime, formatWeight } from "./format";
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

export async function generateQueueSlipPdfBytes(
  ticket: WeighTicket,
  settings: AppSettings,
  widthMode: QueueSlipWidth
): Promise<Uint8Array> {
  const pdfMake = await getPdfMake();

  // Exact thermal paper dimensions in PDF points (1 mm = 2.83465 pt)
  const is58 = widthMode === "58mm";
  const pageWidth = is58 ? 164.41 : 226.77;
  const pageHeight = is58 ? 360 : 405;
  const margin = is58 ? 8 : 12;
  const fs = is58 ? 9 : 10.5;
  const qrSize = is58 ? 96 : 124;

  const isBuy = ticket.transaction_type === "buy";
  const queueLabel = ticket.queue_code || ticket.ticket_no;
  const qrNode = await buildExactQrContent({
    value: queueLabel,
    size: qrSize,
    eccLevel: "M",
    alignment: "center",
    margin: [0, 3, 0, 7],
  });

  const docDefinition: TDocumentDefinitions = {
    pageSize: { width: pageWidth, height: pageHeight },
    pageMargins: [margin, margin, margin, margin],
    defaultStyle: {
      font: "ThaiFont",
      fontSize: fs,
      color: "#111111",
    },
    content: [
      {
        text: settings.mill_name,
        alignment: "center",
        bold: true,
        fontSize: is58 ? 10.5 : 12.5,
      },
      {
        text: isBuy ? "บัตรคิวรถชั่งเข้า (รับซื้อ)" : "บัตรคิวรถชั่งเข้า (ขายออก)",
        alignment: "center",
        fontSize: fs,
        margin: [0, 1.5, 0, 5],
      },
      {
        canvas: [
          {
            type: "line",
            x1: 0,
            y1: 0,
            x2: pageWidth - margin * 2,
            y2: 0,
            lineWidth: 1,
            dash: { length: 3 },
          },
        ],
        margin: [0, 0, 0, 6],
      },
      {
        text: queueLabel,
        alignment: "center",
        bold: true,
        fontSize: is58 ? 26 : 32,
        margin: [0, 2, 0, 4],
      },
      qrNode,
      {
        table: {
          widths: ["auto", "*"],
          body: [
            [
              { text: "เลขที่:", bold: true },
              { text: ticket.ticket_no, alignment: "right" },
            ],
            [
              { text: "ทะเบียน:", bold: true },
              { text: ticket.license_plate, alignment: "right", bold: true },
            ],
            [
              { text: "บริษัท:", bold: true },
              {
                text: ticket.company_code
                  ? `${ticket.company_code} - ${ticket.company_name_snapshot}`
                  : ticket.company_name_snapshot,
                alignment: "right",
              },
            ],
            [
              { text: "สินค้า:", bold: true },
              {
                text: ticket.product_code
                  ? `${ticket.product_code} - ${ticket.product_name_snapshot}`
                  : ticket.product_name_snapshot,
                alignment: "right",
              },
            ],
            [
              { text: "โกดัง:", bold: true },
              { text: ticket.warehouse_name_snapshot || "-", alignment: "right" },
            ],
            [
              { text: "เวลาเข้า:", bold: true },
              { text: formatThaiDateTime(ticket.time_in), alignment: "right" },
            ],
            [
              { text: "นน.เข้า:", bold: true },
              {
                text: `${formatWeight(ticket.weight_in)} กก.`,
                alignment: "right",
                bold: true,
                fontSize: fs + 1.5,
              },
            ],
          ],
        },
        layout: {
          hLineWidth: () => 0,
          vLineWidth: () => 0,
          paddingLeft: () => 0,
          paddingRight: () => 0,
          paddingTop: () => (is58 ? 2 : 2.5),
          paddingBottom: () => (is58 ? 2 : 2.5),
        },
      },
      {
        canvas: [
          {
            type: "line",
            x1: 0,
            y1: 0,
            x2: pageWidth - margin * 2,
            y2: 0,
            lineWidth: 1,
            dash: { length: 3 },
          },
        ],
        margin: [0, 7, 0, 5],
      },
      {
        text: "กรุณานำบัตรคิวนี้มายื่นเมื่อชั่งรถออก",
        alignment: "center",
        fontSize: fs - 0.5,
        color: "#333333",
      },
    ],
  };

  const pdfDoc = pdfMake.createPdf(docDefinition);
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
