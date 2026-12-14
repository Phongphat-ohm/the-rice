import { AlertTriangle, Building2, CheckCircle2, Package, Warehouse } from "lucide-react";

export interface MasterDataReadinessCounts {
  warehouses: number | null;
  products: number | null;
  companies: number | null;
}

interface Props {
  counts: MasterDataReadinessCounts;
  canOpenWarehouse: boolean;
  canOpenProducts: boolean;
  canOpenCompanies: boolean;
  onNavigate: (tab: string) => void;
}

interface ReadinessItem {
  key: "warehouse" | "products" | "companies";
  label: string;
  count: number;
  canOpen: boolean;
  actionLabel: string;
  icon: typeof Warehouse;
}

export function MasterDataReadinessBanner({
  counts,
  canOpenWarehouse,
  canOpenProducts,
  canOpenCompanies,
  onNavigate,
}: Props) {
  const items: ReadinessItem[] = [];

  if (counts.warehouses !== null) {
    items.push({
      key: "warehouse",
      label: "คลังสินค้า (โกดัง)",
      count: counts.warehouses,
      canOpen: canOpenWarehouse,
      actionLabel: "ไปสร้างคลังสินค้า",
      icon: Warehouse,
    });
  }
  if (counts.products !== null) {
    items.push({
      key: "products",
      label: "ข้อมูลสินค้า",
      count: counts.products,
      canOpen: canOpenProducts,
      actionLabel: "ไปสร้างสินค้า",
      icon: Package,
    });
  }
  if (counts.companies !== null) {
    items.push({
      key: "companies",
      label: "ข้อมูลคู่ค้า / ลูกค้า",
      count: counts.companies,
      canOpen: canOpenCompanies,
      actionLabel: "ไปสร้างคู่ค้า",
      icon: Building2,
    });
  }

  const missingCount = items.filter((item) => item.count === 0).length;
  if (items.length === 0 || missingCount === 0) {
    return null;
  }

  const gridCols =
    items.length === 1
      ? "grid-cols-1"
      : items.length === 2
        ? "grid-cols-1 md:grid-cols-2"
        : "grid-cols-1 md:grid-cols-3";

  return (
    <section
      role="status"
      aria-live="polite"
      className="rounded-2xl border border-amber-300 bg-amber-50/90 p-4 sm:p-5 shadow-xs space-y-4"
    >
      <div className="flex items-start gap-3">
        <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-amber-100 text-amber-800 border border-amber-200">
          <AlertTriangle className="h-5 w-5" aria-hidden="true" />
        </div>
        <div className="min-w-0">
          <h2 className="text-sm sm:text-base font-bold text-amber-950">
            กรุณาสร้างข้อมูลคลังสินค้า สินค้า และคู่ค้าก่อนเริ่มการทำงานอื่นๆ
          </h2>
          <p className="mt-0.5 text-xs sm:text-sm text-amber-900">
            ระบบตรวจพบว่าข้อมูลพื้นฐานที่เปิดใช้งานอยู่ยังไม่ครบ ({missingCount} จาก {items.length}{" "}
            รายการ) กรุณาเพิ่มข้อมูลอย่างน้อยอย่างละ 1 รายการเพื่อให้การชั่งน้ำหนักและสีข้าวทำงานได้สมบูรณ์
          </p>
        </div>
      </div>

      <div className={`grid ${gridCols} gap-3`}>
        {items.map((item) => {
          const Icon = item.icon;
          const isReady = item.count > 0;
          return (
            <div
              key={item.key}
              className={`flex flex-col justify-between gap-3 rounded-xl border p-3.5 ${
                isReady
                  ? "border-emerald-200 bg-white/95"
                  : "border-amber-300/90 bg-white"
              }`}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-2.5 min-w-0">
                  <div
                    className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ${
                      isReady
                        ? "bg-emerald-50 text-emerald-700"
                        : "bg-amber-100/80 text-amber-800"
                    }`}
                  >
                    <Icon className="h-4 w-4" aria-hidden="true" />
                  </div>
                  <div className="min-w-0">
                    <div className="text-sm font-bold text-stone-900 truncate">
                      {item.label}
                    </div>
                    <div
                      className={`text-xs font-medium ${
                        isReady ? "text-emerald-800" : "text-amber-800"
                      }`}
                    >
                      {isReady ? (
                        <span className="inline-flex items-center gap-1">
                          <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                          พร้อมใช้งาน (<span className="font-mono-num">{item.count}</span> รายการ)
                        </span>
                      ) : (
                        "ยังไม่มีข้อมูลที่เปิดใช้งาน"
                      )}
                    </div>
                  </div>
                </div>
              </div>

              {!isReady && item.canOpen && (
                <button
                  type="button"
                  onClick={() => onNavigate(item.key)}
                  className="inline-flex min-h-[38px] w-full items-center justify-center rounded-xl bg-amber-700 px-3.5 py-2 text-xs font-semibold text-white hover:bg-amber-800 cursor-pointer transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-amber-700"
                >
                  {item.actionLabel}
                </button>
              )}

              {isReady && item.canOpen && (
                <button
                  type="button"
                  onClick={() => onNavigate(item.key)}
                  className="inline-flex min-h-[38px] w-full items-center justify-center rounded-xl border border-stone-300 bg-stone-50 px-3.5 py-2 text-xs font-semibold text-stone-700 hover:bg-stone-100 cursor-pointer transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-amber-700"
                >
                  จัดการ{item.label}
                </button>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
}
