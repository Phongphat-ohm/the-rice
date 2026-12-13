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
            { text: settings.mill_name || "โรงสีข้าว", fontSize: 18, bold: true, color: "#1c1917" },
            ...(settings.mill_address ? [{ text: settings.mill_address, fontSize: 10.2, color: "#57534e", margin: [0, 1, 0, 0] as [number, number, number, number] }] : []),
            ...(settings.mill_phone ? [{ text: `โทร: ${settings.mill_phone}`, fontSize: 10.2, color: "#57534e", margin: [0, 1, 0, 0] as [number, number, number, number] }] : []),
          ],
        },
        {
          width: "auto",
          alignment: "right",
          stack: [
            { text: "ใบสรุปรอบการสีข้าว", fontSize: 17, bold: true, color: "#b45309" },
            { text: `เลขที่รอบสี: ${batch.batch_no}`, fontSize: 11.5, bold: true, margin: [0, 2, 0, 0] },
            { text: `สถานะ: ${millingStatusLabel(batch.status)}`, fontSize: 10.2, color: "#57534e" },
          ],
        },
      ],
      margin: [0, 0, 0, 12],
    },
    {
      canvas: [{ type: "line", x1: 0, y1: 0, x2: 531, y2: 0, lineWidth: 1.5, lineColor: "#b45309" }],
      margin: [0, 0, 0, 12],
    },
    {
      table: {
        widths: ["15%", "35%", "14%", "36%"],
        body: [
          [
            { text: "เวลาเริ่มสี:", fontSize: 10.5, color: "#57534e" },
            { text: formatThaiDateTime(batch.started_at), fontSize: 10.5, bold: true },
            { text: "ผู้บันทึก:", fontSize: 10.5, color: "#57534e" },
            { text: batch.created_by, fontSize: 10.5, bold: true },
          ],
          [
            { text: "เวลาสีเสร็จ:", fontSize: 10.5, color: "#57534e" },
            { text: batch.completed_at ? formatThaiDateTime(batch.completed_at) : "-", fontSize: 10.5, bold: true },
            { text: "หมายเหตุ:", fontSize: 10.5, color: "#57534e" },
            { text: batch.remarks || "-", fontSize: 10.5 },
          ],
        ],
      },
      layout: {
        hLineWidth: () => 0,
        vLineWidth: () => 0,
        paddingLeft: () => 6,
        paddingRight: () => 6,
        paddingTop: () => 4,
        paddingBottom: () => 4,
        fillColor: () => "#fafaf9",
      },
      margin: [0, 0, 0, 14],
    },
    { text: "รายการข้าวเปลือกที่เบิกเข้าสี", fontSize: 12.5, bold: true, color: "#1c1917", margin: [0, 0, 0, 6] },
    {
      table: {
        headerRows: 1,
        widths: [28, "*", 135, 105],
        body: inputBody,
      },
      layout: {
        hLineColor: () => "#d6d3d1",
        vLineColor: () => "#e7e5e4",
        paddingLeft: () => 7,
        paddingRight: () => 7,
        paddingTop: () => 5.5,
        paddingBottom: () => 5.5,
      },
      margin: [0, 0, 0, 14],
    },
    { text: "รายการผลผลิตที่ได้หลังสี (รับเข้าคลัง)", fontSize: 12.5, bold: true, color: "#1c1917", margin: [0, 0, 0, 6] },
    {
      table: {
        headerRows: 1,
        widths: [26, "*", 72, 110, 82, 60],
        body: outputBody,
      },
      layout: {
        hLineColor: () => "#d6d3d1",
        vLineColor: () => "#e7e5e4",
        paddingLeft: () => 6,
        paddingRight: () => 6,
        paddingTop: () => 5.5,
        paddingBottom: () => 5.5,
      },
      margin: [0, 0, 0, 16],
    },
    {
      table: {
        widths: ["25%", "25%", "25%", "25%"],
        body: [
          [
            {
              stack: [
                { text: "ข้าวเปลือกเข้าสี", fontSize: 9.5, color: "#57534e" },
                { text: `${formatWeight(batch.total_input_kg)} กก.`, fontSize: 13.5, bold: true, margin: [0, 2, 0, 0] },
              ],
              fillColor: "#fafaf9",
              margin: [6, 6, 6, 6],
            },
            {
              stack: [
                { text: "ผลผลิตรวม", fontSize: 9.5, color: "#57534e" },
                { text: `${formatWeight(batch.total_output_kg)} กก.`, fontSize: 13.5, bold: true, color: "#047857", margin: [0, 2, 0, 0] },
                { text: `Yield ${batch.yield_percent.toFixed(2)}%`, fontSize: 9.5, color: "#047857" },
              ],
              fillColor: "#ecfdf5",
              margin: [6, 6, 6, 6],
            },
            {
              stack: [
                { text: "อัตราข้าวสาร", fontSize: 9.5, color: "#57534e" },
                { text: `${formatWeight(batch.milled_rice_kg)} กก.`, fontSize: 13.5, bold: true, color: "#b45309", margin: [0, 2, 0, 0] },
                { text: `${batch.milled_rice_percent.toFixed(2)}%`, fontSize: 9.5, color: "#b45309" },
              ],
              fillColor: "#fffbeb",
              margin: [6, 6, 6, 6],
            },
            {
              stack: [
                { text: "น้ำหนักหาย (Loss)", fontSize: 9.5, color: "#57534e" },
                { text: `${formatWeight(batch.loss_kg)} กก.`, fontSize: 13.5, bold: true, color: "#be123c", margin: [0, 2, 0, 0] },
                { text: `${batch.loss_percent.toFixed(2)}%`, fontSize: 9.5, color: "#be123c" },
              ],
              fillColor: "#fff1f2",
              margin: [6, 6, 6, 6],
            },
          ],
        ],
      },
      layout: {
        hLineColor: () => "#d6d3d1",
        vLineColor: () => "#d6d3d1",
      },
      margin: [0, 0, 0, 28],
    },
    ...((batch.revisions ?? []).length > 0
      ? [
          {
            stack: [
              {
                text: `หมายเหตุ: เอกสารนี้มีการแก้ไขแล้ว ${(batch.revisions ?? []).length} ครั้ง`,
                bold: true,
                fontSize: 10.5,
                color: "#92400e",
                margin: [0, 0, 0, 4] as [number, number, number, number],
              },
              ...(batch.revisions ?? []).slice(0, 3).map((rev) => ({
                text: `• ครั้งที่ ${rev.revision_no} (${formatThaiDateTime(rev.edited_at)} โดย ${rev.edited_by}): ${rev.reason} [${rev.summary_note}]`,
                fontSize: 9.5,
                color: "#57534e",
                margin: [6, 0, 0, 2] as [number, number, number, number],
              })),
            ],
            margin: [0, 0, 0, 16] as [number, number, number, number],
          },
        ]
      : []),
    ...(batch.status === "voided"
      ? [
          {
            text: `ยกเลิกรายการโดย ${batch.voided_by ?? "-"} เมื่อ ${formatThaiDateTime(batch.voided_at)} เหตุผล: ${batch.void_reason ?? "-"}`,
            color: "#b91c1c",
            bold: true,
            fontSize: 10.5,
            margin: [0, 0, 0, 18] as [number, number, number, number],
          },
        ]
      : []),
    {
      columns: [
        {
          width: "50%",
          alignment: "center",
          stack: [
            { text: "ลงชื่อ ________________________________________", margin: [0, 16, 0, 5], color: "#57534e" },
            { text: "( ผู้ควบคุมการสีข้าว )", fontSize: 10.2, color: "#44403c" },
          ],
        },
        {
          width: "50%",
          alignment: "center",
          stack: [
            { text: "ลงชื่อ ________________________________________", margin: [0, 16, 0, 5], color: "#57534e" },
            { text: "( ผู้ตรวจรับเข้าคลังสินค้า )", fontSize: 10.2, color: "#44403c" },
          ],
        },
      ],
    },
  ];

  const docDefinition: TDocumentDefinitions = {
    pageSize: "A4",
    pageOrientation: "portrait",
    pageMargins: [32, 30, 32, 30],
    defaultStyle: {
      font: "ThaiFont",
      fontSize: 10.8,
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
