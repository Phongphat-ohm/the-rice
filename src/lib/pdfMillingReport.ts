import type { Content, TDocumentDefinitions } from "pdfmake/interfaces";
import type { AppSettings, MillingBatch } from "../types/models";
import { categoryLabel, formatThaiDateTime, formatWeight } from "./format";
import { millingStatusLabel } from "./milling";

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

export async function generateMillingReportPdfBytes(
  batch: MillingBatch,
  settings: AppSettings
): Promise<Uint8Array> {
  const pdfMake = await getPdfMake();

  const inputBody: any[][] = [
    [
      { text: "#", bold: true, alignment: "center", fillColor: "#f5f5f4" },
      { text: "ชนิดข้าวเปลือก", bold: true, fillColor: "#f5f5f4" },
      { text: "คลังต้นทาง", bold: true, fillColor: "#f5f5f4" },
      { text: "น้ำหนักเบิก (กก.)", bold: true, alignment: "right", fillColor: "#f5f5f4" },
    ],
    ...batch.inputs.map((inp, idx) => [
      { text: String(idx + 1), alignment: "center" },
      { text: inp.product_name_snapshot },
      { text: inp.warehouse_name_snapshot },
      { text: formatWeight(inp.quantity_kg), alignment: "right" },
    ]),
    [
      { text: "รวมข้าวเปลือกเข้าสี", colSpan: 3, bold: true, alignment: "right", fillColor: "#fafaf9" },
      {},
      {},
      { text: `${formatWeight(batch.total_input_kg)} กก.`, bold: true, alignment: "right", fillColor: "#fafaf9" },
    ],
  ];

  const outputBody: any[][] = [
    [
      { text: "#", bold: true, alignment: "center", fillColor: "#f5f5f4" },
      { text: "ผลผลิตที่ได้", bold: true, fillColor: "#f5f5f4" },
      { text: "หมวดหมู่", bold: true, fillColor: "#f5f5f4" },
      { text: "คลังรับเข้า", bold: true, fillColor: "#f5f5f4" },
      { text: "น้ำหนัก (กก.)", bold: true, alignment: "right", fillColor: "#f5f5f4" },
      { text: "สัดส่วน (%)", bold: true, alignment: "right", fillColor: "#f5f5f4" },
    ],
    ...(batch.outputs.length > 0
      ? batch.outputs.map((out, idx) => [
          { text: String(idx + 1), alignment: "center" },
          { text: out.product_name_snapshot },
          { text: categoryLabel(out.product_category_snapshot) },
          { text: out.warehouse_name_snapshot },
          { text: formatWeight(out.quantity_kg), alignment: "right" },
          { text: `${out.yield_percent.toFixed(2)}%`, alignment: "right" },
        ])
      : [
          [
            {
              text: "ยังไม่ได้บันทึกผลผลิตหลังสีเสร็จ",
              colSpan: 6,
              alignment: "center",
              color: "#78716c",
            },
            {},
            {},
            {},
            {},
            {},
          ],
        ]),
    [
      { text: "รวมผลผลิตทั้งหมด", colSpan: 4, bold: true, alignment: "right", fillColor: "#fafaf9" },
      {},
      {},
      {},
      { text: `${formatWeight(batch.total_output_kg)} กก.`, bold: true, alignment: "right", fillColor: "#fafaf9" },
      { text: `${batch.yield_percent.toFixed(2)}%`, bold: true, alignment: "right", fillColor: "#fafaf9" },
    ],
  ];

  const content: Content[] = [
    {
      columns: [
        {
          width: "*",
          stack: [
            { text: settings.mill_name || "โรงสีข้าว", fontSize: 16, bold: true, color: "#1c1917" },
            ...(settings.mill_address ? [{ text: settings.mill_address, fontSize: 9, color: "#57534e" }] : []),
            ...(settings.mill_phone ? [{ text: `โทร: ${settings.mill_phone}`, fontSize: 9, color: "#57534e" }] : []),
          ],
        },
        {
          width: "auto",
          alignment: "right",
          stack: [
            { text: "ใบสรุปรอบการสีข้าว", fontSize: 15, bold: true, color: "#b45309" },
            { text: `เลขที่รอบสี: ${batch.batch_no}`, fontSize: 10, bold: true },
            { text: `สถานะ: ${millingStatusLabel(batch.status)}`, fontSize: 9, color: "#57534e" },
          ],
        },
      ],
      margin: [0, 0, 0, 12],
    },
    {
      canvas: [{ type: "line", x1: 0, y1: 0, x2: 515, y2: 0, lineWidth: 1, lineColor: "#d6d3d1" }],
      margin: [0, 0, 0, 10],
    },
    {
      columns: [
        {
          width: "50%",
          stack: [
            { text: `เวลาเริ่มสี: ${formatThaiDateTime(batch.started_at)}`, fontSize: 9.5 },
            {
              text: `เวลาสีเสร็จ: ${batch.completed_at ? formatThaiDateTime(batch.completed_at) : "-"}`,
              fontSize: 9.5,
              margin: [0, 2, 0, 0],
            },
          ],
        },
        {
          width: "50%",
          stack: [
            { text: `ผู้บันทึก: ${batch.created_by}`, fontSize: 9.5 },
            {
              text: `หมายเหตุ: ${batch.remarks || "-"}`,
              fontSize: 9.5,
              margin: [0, 2, 0, 0],
            },
          ],
        },
      ],
      margin: [0, 0, 0, 12],
    },
    { text: "1. รายการข้าวเปลือกที่เบิกเข้าสี", fontSize: 11, bold: true, margin: [0, 0, 0, 4] },
    {
      table: {
        headerRows: 1,
        widths: [26, "*", 130, 95],
        body: inputBody,
      },
      layout: {
        hLineColor: () => "#d6d3d1",
        vLineColor: () => "#e7e5e4",
        paddingLeft: () => 6,
        paddingRight: () => 6,
        paddingTop: () => 4,
        paddingBottom: () => 4,
      },
      margin: [0, 0, 0, 12],
    },
    { text: "2. รายการผลผลิตที่ได้หลังสี (รับเข้าคลัง)", fontSize: 11, bold: true, margin: [0, 0, 0, 4] },
    {
      table: {
        headerRows: 1,
        widths: [24, "*", 68, 105, 76, 56],
        body: outputBody,
      },
      layout: {
        hLineColor: () => "#d6d3d1",
        vLineColor: () => "#e7e5e4",
        paddingLeft: () => 5,
        paddingRight: () => 5,
        paddingTop: () => 4,
        paddingBottom: () => 4,
      },
      margin: [0, 0, 0, 14],
    },
    {
      table: {
        widths: ["25%", "25%", "25%", "25%"],
        body: [
          [
            {
              stack: [
                { text: "ข้าวเปลือกเข้าสี", fontSize: 8.5, color: "#57534e" },
                { text: `${formatWeight(batch.total_input_kg)} กก.`, fontSize: 12, bold: true },
              ],
              fillColor: "#fafaf9",
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                { text: "ผลผลิตรวม", fontSize: 8.5, color: "#57534e" },
                { text: `${formatWeight(batch.total_output_kg)} กก.`, fontSize: 12, bold: true, color: "#047857" },
                { text: `Yield ${batch.yield_percent.toFixed(2)}%`, fontSize: 8.5, color: "#047857" },
              ],
              fillColor: "#ecfdf5",
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                { text: "อัตราข้าวสาร", fontSize: 8.5, color: "#57534e" },
                { text: `${formatWeight(batch.milled_rice_kg)} กก.`, fontSize: 12, bold: true, color: "#b45309" },
                { text: `${batch.milled_rice_percent.toFixed(2)}%`, fontSize: 8.5, color: "#b45309" },
              ],
              fillColor: "#fffbeb",
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                { text: "น้ำหนักหาย (Loss)", fontSize: 8.5, color: "#57534e" },
                { text: `${formatWeight(batch.loss_kg)} กก.`, fontSize: 12, bold: true, color: "#be123c" },
                { text: `${batch.loss_percent.toFixed(2)}%`, fontSize: 8.5, color: "#be123c" },
              ],
              fillColor: "#fff1f2",
              margin: [4, 4, 4, 4],
            },
          ],
        ],
      },
      layout: {
        hLineColor: () => "#d6d3d1",
        vLineColor: () => "#d6d3d1",
      },
      margin: [0, 0, 0, 24],
    },
    ...((batch.revisions ?? []).length > 0
      ? [
          {
            stack: [
              {
                text: `หมายเหตุ: เอกสารนี้มีการแก้ไขแล้ว ${(batch.revisions ?? []).length} ครั้ง`,
                bold: true,
                fontSize: 9.5,
                color: "#92400e",
                margin: [0, 0, 0, 3] as [number, number, number, number],
              },
              ...(batch.revisions ?? []).slice(0, 3).map((rev) => ({
                text: `• ครั้งที่ ${rev.revision_no} (${formatThaiDateTime(rev.edited_at)} โดย ${rev.edited_by}): ${rev.reason} [${rev.summary_note}]`,
                fontSize: 8.5,
                color: "#57534e",
                margin: [6, 0, 0, 2] as [number, number, number, number],
              })),
            ],
            margin: [0, 0, 0, 14] as [number, number, number, number],
          },
        ]
      : []),
    ...(batch.status === "voided"
      ? [
          {
            text: `ยกเลิกรายการโดย ${batch.voided_by ?? "-"} เมื่อ ${formatThaiDateTime(batch.voided_at)} เหตุผล: ${batch.void_reason ?? "-"}`,
            color: "#b91c1c",
            bold: true,
            fontSize: 9.5,
            margin: [0, 0, 0, 16] as [number, number, number, number],
          },
        ]
      : []),
    {
      columns: [
        {
          width: "50%",
          alignment: "center",
          stack: [
            { text: "....................................................", margin: [0, 12, 0, 4] },
            { text: "( ผู้ควบคุมการสีข้าว )", fontSize: 9, color: "#57534e" },
          ],
        },
        {
          width: "50%",
          alignment: "center",
          stack: [
            { text: "....................................................", margin: [0, 12, 0, 4] },
            { text: "( ผู้ตรวจรับเข้าคลังสินค้า )", fontSize: 9, color: "#57534e" },
          ],
        },
      ],
    },
  ];

  const docDefinition: TDocumentDefinitions = {
    pageSize: "A4",
    pageOrientation: "portrait",
    pageMargins: [40, 36, 40, 36],
    defaultStyle: {
      font: "ThaiFont",
      fontSize: 10,
      color: "#1c1917",
    },
    watermark:
      batch.status === "voided"
        ? { text: "ยกเลิก / VOID", color: "#dc2626", opacity: 0.16, bold: true }
        : undefined,
    content,
  };

  const pdfDoc = pdfMake.createPdf(docDefinition);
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
