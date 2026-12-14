import type { Content, TDocumentDefinitions } from "pdfmake/interfaces";
import type { AppSettings, CmBag, CmOrder } from "../types/models";
import { buildExactQrContent } from "./pdfQr";

export type BagTagLayoutMode = "thermal_58mm" | "thermal_80mm" | "a5_grid";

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

function buildFallbackBags(order: CmOrder): CmBag[] {
  if (order.bags && order.bags.length > 0) {
    return order.bags;
  }
  const total = Math.max(1, order.paddy_bags);
  const width = Math.max(2, String(total).length);
  return Array.from({ length: total }, (_, idx) => {
    const bagIndex = idx + 1;
    const tagCode = `${order.order_no}-${String(bagIndex).padStart(width, "0")}/${String(
      total
    ).padStart(width, "0")}`;
    return {
      id: bagIndex,
      order_id: order.id,
      bag_index: bagIndex,
      bag_total: total,
      bag_tag_code: tagCode,
      status: "waiting",
      run_id: null,
      scanned_at: null,
      scanned_by: null,
      milled_at: null,
    };
  });
}

/**
 * Generates per-bag sticker tags (01/N..N/N) with CMBAG:<bag_tag_code> QR codes
 * for either continuous thermal label rolls (58mm / 80mm) or A5 2-column sticker sheets.
 */
export async function generateBagTagsPdfBytes(
  order: CmOrder,
  settings: AppSettings,
  layout: BagTagLayoutMode = "thermal_80mm"
): Promise<Uint8Array> {
  const pdfMake = await getPdfMake();
  const bags = buildFallbackBags(order);

  if (layout === "a5_grid") {
    const cells: Content[] = [];
    for (const bag of bags) {
      const qrPayload = `CMBAG:${bag.bag_tag_code}`;
      const qrNode = await buildExactQrContent({
        value: qrPayload,
        size: 60,
        eccLevel: "M",
        alignment: "center",
      });

      cells.push({
        table: {
          widths: [64, "*"],
          body: [
            [
              { stack: [qrNode], alignment: "center", margin: [0, 3, 0, 3] },
              {
                stack: [
                  {
                    text: settings.mill_name || "โรงสีข้าว",
                    fontSize: 7.5,
                    color: "#57534e",
                  },
                  {
                    text: `คิว ${order.queue_code || order.order_no}`,
                    bold: true,
                    fontSize: 13,
                    margin: [0, 1, 0, 1],
                  },
                  {
                    text: `ถุงที่ ${bag.bag_index} / ${bag.bag_total}`,
                    bold: true,
                    fontSize: 11,
                    color: "#92400e",
                  },
                  {
                    text: order.customer_name,
                    bold: true,
                    fontSize: 9,
                    margin: [0, 1.5, 0, 0],
                  },
                  {
                    text: order.rice_variety,
                    fontSize: 8.5,
                    color: "#44403c",
                  },
                  {
                    text: bag.bag_tag_code,
                    fontSize: 7,
                    color: "#57534e",
                    margin: [0, 2, 0, 0],
                  },
                ],
                margin: [4, 3, 3, 3],
              },
            ],
          ],
        },
        layout: {
          hLineWidth: () => 0.75,
          vLineWidth: () => 0.75,
          hLineColor: () => "#a8a29e",
          vLineColor: () => "#a8a29e",
        },
        margin: [0, 0, 0, 6],
      });
    }

    // Group into 2-column rows on A5
    const rows: Content[][] = [];
    for (let i = 0; i < cells.length; i += 2) {
      rows.push([cells[i], cells[i + 1] ?? { text: "" }]);
    }

    const docDefinition: TDocumentDefinitions = {
      pageSize: "A5",
      pageMargins: [16, 16, 16, 16],
      defaultStyle: {
        font: "ThaiFont",
        fontSize: 9,
        color: "#111111",
      },
      content: [
        {
          table: {
            widths: ["*", "*"],
            body: rows,
          },
          layout: {
            hLineWidth: () => 0,
            vLineWidth: () => 0,
            paddingLeft: () => 3,
            paddingRight: () => 3,
            paddingTop: () => 2,
            paddingBottom: () => 2,
          },
        },
      ],
    };

    return pdfDocToBytes(pdfMake.createPdf(docDefinition));
  }

  // Continuous thermal roll: 1 page per bag tag
  const is58 = layout === "thermal_58mm";
  const pageWidth = is58 ? 164.41 : 226.77;
  const pageHeight = is58 ? 220 : 250;
  const margin = is58 ? 8 : 11;
  const qrSize = is58 ? 88 : 110;

  const content: Content[] = [];
  for (let i = 0; i < bags.length; i++) {
    const bag = bags[i];
    const qrPayload = `CMBAG:${bag.bag_tag_code}`;
    const qrNode = await buildExactQrContent({
      value: qrPayload,
      size: qrSize,
      eccLevel: "M",
      alignment: "center",
      margin: [0, 3, 0, 4],
    });

    content.push({
      stack: [
        {
          text: settings.mill_name || "โรงสีข้าว",
          alignment: "center",
          fontSize: is58 ? 8.5 : 10,
          color: "#44403c",
        },
        {
          text: `คิว ${order.queue_code || order.order_no}  |  ถุง ${bag.bag_index}/${bag.bag_total}`,
          alignment: "center",
          bold: true,
          fontSize: is58 ? 13 : 16,
          margin: [0, 2, 0, 2],
        },
        qrNode,
        {
          text: order.customer_name,
          alignment: "center",
          bold: true,
          fontSize: is58 ? 10 : 11.5,
        },
        {
          text: order.rice_variety,
          alignment: "center",
          fontSize: is58 ? 9 : 10,
          color: "#333333",
        },
        {
          text: bag.bag_tag_code,
          alignment: "center",
          fontSize: is58 ? 7.5 : 8.5,
          color: "#57534e",
          margin: [0, 3, 0, 0],
        },
      ],
      ...(i < bags.length - 1 ? { pageBreak: "after" as const } : {}),
    });
  }

  const docDefinition: TDocumentDefinitions = {
    pageSize: { width: pageWidth, height: pageHeight },
    pageMargins: [margin, margin, margin, margin],
    defaultStyle: {
      font: "ThaiFont",
      fontSize: is58 ? 9 : 10,
      color: "#111111",
    },
    content,
  };

  return pdfDocToBytes(pdfMake.createPdf(docDefinition));
}
