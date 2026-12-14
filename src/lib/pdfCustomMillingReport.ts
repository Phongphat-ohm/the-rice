import type { Content, TDocumentDefinitions } from "pdfmake/interfaces";
import type { AppSettings, CmByproductKind, CmReportSummary } from "../types/models";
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

async function pdfDocToBytes(pdfDoc: any): Promise<Uint8Array> {
  if (typeof pdfDoc.getBuffer === "function") {
    const maybePromise = pdfDoc.getBuffer();
    if (maybePromise && typeof maybePromise.then === "function") {
      const buf = await maybePromise;
      return new Uint8Array(buf);
    }
    return new Promise((resolve) => {
      pdfDoc.getBuffer((buf: Uint8Array) => resolve(new Uint8Array(buf)));
    });
  }
  const blob: Blob = await pdfDoc.getBlob();
  return new Uint8Array(await blob.arrayBuffer());
}

const BYPRODUCT_TH: Record<CmByproductKind, string> = {
  fine_bran: "รำละเอียด",
  coarse_bran: "รำหยาบ",
  broken_rice: "ปลายข้าว",
  husk: "แกลบ",
  other: "ผลพลอยได้อื่นๆ",
};

export async function generateCustomMillingReportPdfBytes(
  summary: CmReportSummary,
  settings: AppSettings,
  dateFrom: string,
  dateTo: string
): Promise<Uint8Array> {
  const pdfMake = await getPdfMake();

  const dailyRows: any[][] = [
    [
      { text: "วันที่", bold: true, fillColor: "#f5f5f4" },
      { text: "จำนวนใบฝาก", bold: true, alignment: "right", fillColor: "#f5f5f4" },
      { text: "จำนวนถุง", bold: true, alignment: "right", fillColor: "#f5f5f4" },
      { text: "ข้าวสารที่ได้ (กก.)", bold: true, alignment: "right", fillColor: "#f5f5f4" },
      { text: "ค่าบริการ (บาท)", bold: true, alignment: "right", fillColor: "#f5f5f4" },
    ],
    ...summary.by_day.map((r) => [
      { text: r.date },
      { text: r.order_count.toLocaleString("th-TH"), alignment: "right" },
      { text: r.total_paddy_bags.toLocaleString("th-TH"), alignment: "right" },
      { text: formatWeight(r.total_milled_rice_kg), alignment: "right" },
      { text: formatMoney(r.total_service_fee), alignment: "right" },
    ]),
  ];

  const byproductRows: any[][] = [
    [
      { text: "ประเภทผลพลอยได้", bold: true, fillColor: "#f5f5f4" },
      { text: "ปริมาณรวม (กก.)", bold: true, alignment: "right", fillColor: "#f5f5f4" },
      { text: "เข้าสต๊อกโรงสี (กก.)", bold: true, alignment: "right", fillColor: "#f5f5f4" },
    ],
    ...summary.by_byproduct_kind.map((b) => [
      { text: BYPRODUCT_TH[b.kind] ?? b.kind },
      { text: formatWeight(b.total_kg), alignment: "right" },
      { text: formatWeight(b.mill_kg), alignment: "right" },
    ]),
  ];

  const content: Content[] = [
    {
      text: settings.mill_name || "โรงสีข้าว",
      fontSize: 16,
      bold: true,
      color: "#1c1917",
    },
    {
      text: "รายงานสรุประบบฝากสีข้าว (Custom Rice Milling Report)",
      fontSize: 12,
      bold: true,
      color: "#92400e",
      margin: [0, 2, 0, 2],
    },
    {
      text: `ช่วงวันที่: ${dateFrom} ถึง ${dateTo}   |   พิมพ์เมื่อ: ${formatThaiDateTime(
        new Date().toISOString()
      )}`,
      fontSize: 9,
      color: "#57534e",
      margin: [0, 0, 0, 10],
    },
    {
      table: {
        widths: ["*", "*", "*", "*"],
        body: [
          [
            {
              stack: [
                { text: "ใบฝากทั้งหมด", fontSize: 8.5, color: "#57534e" },
                {
                  text: `${summary.total_orders.toLocaleString("th-TH")} ใบ (เสร็จ ${summary.completed_orders})`,
                  fontSize: 11,
                  bold: true,
                },
              ],
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                { text: "ข้าวเปลือก / ถุง", fontSize: 8.5, color: "#57534e" },
                {
                  text: `${summary.total_paddy_bags.toLocaleString("th-TH")} ถุง (${formatWeight(
                    summary.weighed_paddy_kg
                  )} กก.)`,
                  fontSize: 11,
                  bold: true,
                },
              ],
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                { text: "ข้าวสารที่ได้ / % Yield", fontSize: 8.5, color: "#57534e" },
                {
                  text: `${formatWeight(summary.total_milled_rice_kg)} กก.${
                    summary.avg_yield_percent != null
                      ? ` (${summary.avg_yield_percent.toFixed(2)}%)`
                      : ""
                  }`,
                  fontSize: 11,
                  bold: true,
                  color: "#15803d",
                },
              ],
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                { text: "รายได้ค่าบริการรวม", fontSize: 8.5, color: "#57534e" },
                {
                  text: `${formatMoney(summary.total_service_fee)} บาท`,
                  fontSize: 11,
                  bold: true,
                  color: "#92400e",
                },
                {
                  text: `รับแล้ว ${formatMoney(summary.paid_service_fee)} | ค้าง ${formatMoney(
                    summary.unpaid_service_fee
                  )}`,
                  fontSize: 8,
                  color: "#57534e",
                },
              ],
              margin: [4, 4, 4, 4],
            },
          ],
        ],
      },
      layout: "lightHorizontalLines",
      margin: [0, 0, 0, 10],
    },
    {
      text: `สถานะคงค้างปัจจุบัน: รอสี ${summary.queued_count} ใบ  |  กำลังสี ${summary.milling_count} ใบ  |  พร้อมรับคืน ${summary.ready_for_pickup_count} ใบ  |  รับบางส่วน ${summary.partial_pickup_count} ใบ  |  ข้าวสารรอรับคืนรวม ${formatWeight(
        summary.pending_pickup_rice_kg
      )} กก.`,
      fontSize: 9,
      color: "#44403c",
      margin: [0, 0, 0, 12],
    },
    {
      text: "สรุปผลผลิตและค่าบริการรายวัน",
      fontSize: 11,
      bold: true,
      margin: [0, 0, 0, 5],
    },
    summary.by_day.length > 0
      ? {
          table: {
            headerRows: 1,
            widths: ["*", "auto", "auto", "auto", "auto"],
            body: dailyRows,
          },
          layout: "lightHorizontalLines",
          fontSize: 9,
          margin: [0, 0, 0, 12],
        }
      : {
          text: "ไม่มีรายการฝากสีในช่วงวันที่ที่เลือก",
          fontSize: 9,
          color: "#78716c",
          margin: [0, 0, 0, 12],
        },
    {
      text: `สรุปผลผลิตเพิ่มเติม (รวม ${formatWeight(summary.total_byproducts_kg)} กก. / เข้าสต๊อกโรงสี ${formatWeight(
        summary.mill_byproducts_kg
      )} กก.)`,
      fontSize: 11,
      bold: true,
      margin: [0, 0, 0, 5],
    },
    summary.by_byproduct_kind.length > 0
      ? {
          table: {
            headerRows: 1,
            widths: ["*", "auto", "auto"],
            body: byproductRows,
          },
          layout: "lightHorizontalLines",
          fontSize: 9,
        }
      : {
          text: "ไม่มีข้อมูลผลพลอยได้ในช่วงวันที่ที่เลือก",
          fontSize: 9,
          color: "#78716c",
        },
  ];

  const docDef: TDocumentDefinitions = {
    pageSize: "A4",
    pageMargins: [32, 32, 32, 32],
    defaultStyle: {
      font: "ThaiFont",
      fontSize: 10,
      color: "#1c1917",
    },
    content,
  };

  const pdfDoc = pdfMake.createPdf(docDef);
  return pdfDocToBytes(pdfDoc);
}
