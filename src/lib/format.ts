export function formatWeight(val: number): string {
  return new Intl.NumberFormat("th-TH", {
    minimumFractionDigits: 0,
    maximumFractionDigits: 2,
  }).format(val || 0);
}

export function formatMoney(val: number): string {
  return new Intl.NumberFormat("th-TH", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(val || 0);
}

export function formatThaiDateTime(iso: string | null | undefined): string {
  if (!iso) return "-";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat("th-TH", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(d);
}

export function todayIsoDate(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function firstDayOfMonthIso(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  return `${y}-${m}-01`;
}

export function categoryLabel(cat: string): string {
  const map: Record<string, string> = {
    paddy: "ข้าวเปลือก",
    milled_rice: "ข้าวสาร",
    broken_rice: "ปลายข้าว",
    bran: "รำข้าว",
    husk: "แกลบ",
    other: "อื่น ๆ",
  };
  return map[cat] ?? cat;
}

export function companyTypeLabel(t: string): string {
  const map: Record<string, string> = {
    supplier: "ผู้ขาย/เกษตรกร",
    buyer: "ผู้ซื้อ/ลูกค้า",
    both: "ทั้งรับซื้อและขายออก",
  };
  return map[t] ?? t;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}
