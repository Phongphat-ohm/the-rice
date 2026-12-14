import type {
  AppSettings,
  CmBag,
  CmByproduct,
  CmCustomer,
  CmOrder,
  CmPickup,
  CmReportSummary,
  CmRun,
  CmRunOrder,
  Company,
  DashboardSummary,
  PaperSize,
  PriceUnit,
  Product,
  PublicBranding,
  PublicCmStatus,
  QueueSlipWidth,
  ReportSummary,
  RoundingMode,
  ScanCmBagResponse,
  SessionUser,
  StockMovement,
  SyncStatus,
  TicketStatus,
  TransactionType,
  UserRole,
  Warehouse,
  WarehouseKind,
  WeighTicket,
  WeightDeductMode,
  MoneyDeductMode,
} from "../../types/models";
import { getWebApiBaseUrl, updateCapabilitiesFromWebConfig } from "./runtime";
import type { ApiTransport, WebConfigPayload } from "./types";

const REFRESH_TOKEN_KEY = "therice_web_refresh_token";

// Bidirectional UUID <-> surrogate numeric ID registry so existing pages keep number IDs
class UuidRegistry {
  private uuidToId = new Map<string, number>();
  private idToUuid = new Map<number, string>();
  private nextId = 1;

  toId(uuid: string | null | undefined): number {
    if (!uuid) return 0;
    const existing = this.uuidToId.get(uuid);
    if (existing !== undefined) return existing;
    const id = this.nextId++;
    this.uuidToId.set(uuid, id);
    this.idToUuid.set(id, uuid);
    return id;
  }

  toNullableId(uuid: string | null | undefined): number | null {
    if (!uuid) return null;
    return this.toId(uuid);
  }

  toUuid(id: number | null | undefined): string | null {
    if (id == null || id <= 0) return null;
    return this.idToUuid.get(id) ?? null;
  }

  requireUuid(id: number, label: string): string {
    const u = this.toUuid(id);
    if (!u) {
      throw new Error(`ไม่พบรหัสอ้างอิงบน Cloud สำหรับ${label} (#${id})`);
    }
    return u;
  }
}

interface CloudUserProfile {
  id: string;
  mill_id: string;
  username: string;
  full_name: string;
  role: string;
  role_id: string | null;
  role_code: string;
  role_name: string;
  is_super_admin: boolean;
  must_change_password: boolean;
  permissions: string[];
}

interface TokenResponse {
  access_token: string;
  refresh_token: string;
  expires_in: number;
  user: CloudUserProfile;
}

interface CloudCompany {
  id: string;
  code: string;
  name: string;
  phone: string;
  address: string;
  tax_id: string;
  company_type: "supplier" | "buyer" | "both";
  is_active: boolean;
  created_at: string;
}

interface CloudProduct {
  id: string;
  code: string;
  name: string;
  category: Product["category"];
  default_price: number;
  default_price_unit: PriceUnit;
  default_warehouse_id: string | null;
  default_warehouse_name: string;
  is_active: boolean;
  created_at: string;
}

interface CloudWarehouse {
  id: string;
  code: string;
  name: string;
  location: string;
  capacity_tons: number;
  warehouse_kind?: WarehouseKind;
  is_active: boolean;
  created_at: string;
}

interface CloudWarehouseStockRow {
  warehouse_id: string | null;
  warehouse_kind?: WarehouseKind;
  warehouse_name: string;
  product_id: string | null;
  product_name: string;
  product_category: string;
  total_kg: number;
  total_tons: number;
}

interface CloudStockMovement {
  id: string;
  warehouse_id: string | null;
  warehouse_name_snapshot: string;
  product_id: string | null;
  product_name_snapshot: string;
  product_category_snapshot: string;
  movement_type: StockMovement["movement_type"];
  quantity_kg: number;
  reference_no: string;
  note: string;
  created_by: string;
  created_at: string;
}

interface CloudWeighTicket {
  id: string;
  ticket_no: string;
  queue_code: string;
  transaction_type: TransactionType;
  status: TicketStatus;
  license_plate: string;
  company_id: string | null;
  company_code: string;
  company_name_snapshot: string;
  product_id: string | null;
  product_code: string;
  product_name_snapshot: string;
  product_category_snapshot: string;
  warehouse_id: string | null;
  warehouse_name_snapshot: string;
  time_in: string;
  time_out: string | null;
  weight_deduct_value: number;
  weight_deduct_mode: WeightDeductMode;
  unit_price: number;
  price_unit: PriceUnit;
  money_deduct_value: number;
  money_deduct_mode: MoneyDeductMode;
  weight_in: number;
  weight_out: number;
  net_weight: number;
  weight_deduct_amount: number;
  remaining_weight: number;
  gross_amount: number;
  money_deduct_amount: number;
  net_amount: number;
  remarks: string;
  payment_status: "unpaid" | "paid" | "voided";
  payment_method: "" | "cash" | "transfer" | "cheque";
  payment_reference: string;
  paid_at: string | null;
  paid_by: string | null;
  void_reason: string | null;
  voided_by: string | null;
  voided_at: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
}

interface CloudAppSettings {
  mill_name: string;
  mill_address: string;
  mill_phone: string;
  mill_tax_id: string;
  buy_prefix: string;
  sell_prefix: string;
  rounding_mode: RoundingMode;
  default_paper_size: PaperSize;
  queue_slip_width: QueueSlipWidth;
  auto_open_queue_slip: boolean;
  sig_weigher_name: string;
  sig_payer_name: string;
  sig_receiver_name: string;
  allow_manual_signer_edit: boolean;
}

interface CloudSyncConflict {
  id: string;
  event_id: string;
  entity_table: string;
  entity_uuid: string;
  local_json: unknown;
  incoming_json: unknown;
  reason: string;
  status: string;
  resolution: unknown;
  resolved_by: string | null;
  resolved_at: string | null;
  created_at: string;
}

let memoryAccessToken: string | null = null;
let inFlightRefresh: Promise<string | null> | null = null;
const exportedBlobUrls = new Map<string, string>();

export function getWebAccessToken(): string | null {
  return memoryAccessToken;
}

function getStoredRefreshToken(): string | null {
  if (typeof window === "undefined") return null;
  return window.localStorage.getItem(REFRESH_TOKEN_KEY);
}

function setStoredRefreshToken(token: string | null): void {
  if (typeof window === "undefined") return;
  if (!token) {
    window.localStorage.removeItem(REFRESH_TOKEN_KEY);
  } else {
    window.localStorage.setItem(REFRESH_TOKEN_KEY, token);
  }
}

function clearAuthTokens(): void {
  memoryAccessToken = null;
  setStoredRefreshToken(null);
}

function buildUrl(path: string, query?: Record<string, string | number | boolean | null | undefined>): string {
  const base = getWebApiBaseUrl();
  const full = `${base}${path}`;
  if (!query) return full;
  const params = new URLSearchParams();
  for (const [k, v] of Object.entries(query)) {
    if (v !== undefined && v !== null && v !== "") {
      params.set(k, String(v));
    }
  }
  const qs = params.toString();
  return qs ? `${full}?${qs}` : full;
}

async function parseErrorMessage(res: Response): Promise<string> {
  try {
    const text = await res.text();
    if (!text) return `เกิดข้อผิดพลาดจากเซิร์ฟเวอร์ (HTTP ${res.status})`;
    try {
      const parsed = JSON.parse(text) as { error?: string; message?: string };
      return parsed.error || parsed.message || text;
    } catch {
      return text;
    }
  } catch {
    return `เกิดข้อผิดพลาดจากเซิร์ฟเวอร์ (HTTP ${res.status})`;
  }
}

function mimeTypeForFilename(filename: string): string {
  const lower = filename.toLowerCase();
  if (lower.endsWith(".pdf")) return "application/pdf";
  if (lower.endsWith(".xlsx")) {
    return "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
  }
  if (lower.endsWith(".csv")) return "text/csv;charset=utf-8";
  return "application/octet-stream";
}

function desktopOnly(feature: string): Promise<never> {
  return Promise.reject(
    new Error(`ฟังก์ชัน "${feature}" รองรับเฉพาะบนแอป Desktop (Tauri) เท่านั้น`)
  );
}

export function createHttpTransport(): ApiTransport {
  const reg = new UuidRegistry();
  let cachedWebConfig: WebConfigPayload | null = null;

  const mapUser = (u: CloudUserProfile): SessionUser => ({
    id: reg.toId(u.id),
    username: u.username,
    full_name: u.full_name,
    role: (u.role === "admin" ? "admin" : "operator") as UserRole,
    role_id: reg.toId(u.role_id),
    role_code: u.role_code,
    role_name: u.role_name,
    is_super_admin: u.is_super_admin,
    permissions: Array.isArray(u.permissions) ? u.permissions : [],
    must_change_password: u.must_change_password,
  });

  const mapCompany = (c: CloudCompany): Company => ({
    id: reg.toId(c.id),
    code: c.code,
    name: c.name,
    phone: c.phone,
    address: c.address,
    tax_id: c.tax_id,
    company_type: c.company_type,
    is_active: c.is_active,
    created_at: c.created_at,
  });

  const mapProduct = (p: CloudProduct): Product => ({
    id: reg.toId(p.id),
    code: p.code,
    name: p.name,
    category: p.category,
    default_price: p.default_price,
    default_price_unit: p.default_price_unit,
    default_warehouse_id: reg.toNullableId(p.default_warehouse_id),
    default_warehouse_name: p.default_warehouse_name,
    is_active: p.is_active,
    created_at: p.created_at,
  });

  const mapWarehouse = (w: CloudWarehouse): Warehouse => ({
    id: reg.toId(w.id),
    code: w.code,
    name: w.name,
    location: w.location,
    capacity_tons: w.capacity_tons,
    is_active: w.is_active,
    created_at: w.created_at,
  });

  const mapTicket = (t: CloudWeighTicket): WeighTicket => ({
    id: reg.toId(t.id),
    ticket_no: t.ticket_no,
    queue_code: t.queue_code,
    transaction_type: t.transaction_type,
    status: t.status,
    license_plate: t.license_plate,
    company_id: reg.toNullableId(t.company_id),
    company_code: t.company_code,
    company_name_snapshot: t.company_name_snapshot,
    product_id: reg.toNullableId(t.product_id),
    product_code: t.product_code,
    product_name_snapshot: t.product_name_snapshot,
    product_category_snapshot: t.product_category_snapshot,
    warehouse_id: reg.toNullableId(t.warehouse_id),
    warehouse_name_snapshot: t.warehouse_name_snapshot,
    time_in: t.time_in,
    time_out: t.time_out,
    weight_deduct_value: t.weight_deduct_value,
    weight_deduct_mode: t.weight_deduct_mode,
    unit_price: t.unit_price,
    price_unit: t.price_unit,
    money_deduct_value: t.money_deduct_value,
    money_deduct_mode: t.money_deduct_mode,
    weight_in: t.weight_in,
    weight_out: t.weight_out,
    net_weight: t.net_weight,
    weight_deduct_amount: t.weight_deduct_amount,
    remaining_weight: t.remaining_weight,
    gross_amount: t.gross_amount,
    money_deduct_amount: t.money_deduct_amount,
    net_amount: t.net_amount,
    remarks: t.remarks,
    payment_status: t.payment_status,
    payment_method: t.payment_method,
    payment_reference: t.payment_reference,
    paid_at: t.paid_at,
    paid_by: t.paid_by,
    void_reason: t.void_reason,
    voided_by: t.voided_by,
    voided_at: t.voided_at,
    created_by: t.created_by,
    created_at: t.created_at,
    updated_at: t.updated_at,
  });

  const mapSettings = (s: CloudAppSettings): AppSettings => ({
    mill_name: s.mill_name,
    mill_address: s.mill_address,
    mill_phone: s.mill_phone,
    mill_tax_id: s.mill_tax_id,
    buy_prefix: s.buy_prefix,
    sell_prefix: s.sell_prefix,
    rounding_mode: s.rounding_mode,
    default_paper_size: s.default_paper_size,
    queue_slip_width: s.queue_slip_width,
    auto_open_queue_slip: s.auto_open_queue_slip,
    sig_weigher_name: s.sig_weigher_name,
    sig_payer_name: s.sig_payer_name,
    sig_receiver_name: s.sig_receiver_name,
    allow_manual_signer_edit: s.allow_manual_signer_edit,
    data_dir: "",
    backups_dir: "",
  });

  async function refreshTokensOnce(): Promise<string | null> {
    if (inFlightRefresh) return inFlightRefresh;
    const refreshToken = getStoredRefreshToken();
    if (!refreshToken) {
      clearAuthTokens();
      return null;
    }

    inFlightRefresh = (async () => {
      try {
        const res = await fetch(buildUrl("/api/v1/auth/refresh"), {
          method: "POST",
          headers: { "Content-Type": "application/json", Accept: "application/json" },
          body: JSON.stringify({ refresh_token: refreshToken }),
        });
        if (!res.ok) {
          clearAuthTokens();
          if (typeof window !== "undefined") {
            window.dispatchEvent(new CustomEvent("therice:auth-expired"));
          }
          return null;
        }
        const data = (await res.json()) as TokenResponse;
        memoryAccessToken = data.access_token;
        setStoredRefreshToken(data.refresh_token);
        return data.access_token;
      } catch {
        return null;
      } finally {
        inFlightRefresh = null;
      }
    })();

    return inFlightRefresh;
  }

  async function request<T>(
    method: "GET" | "POST" | "PUT" | "DELETE",
    path: string,
    opts?: {
      body?: unknown;
      query?: Record<string, string | number | boolean | null | undefined>;
      auth?: boolean;
      retryOn401?: boolean;
    }
  ): Promise<T> {
    const useAuth = opts?.auth !== false;
    const retryOn401 = opts?.retryOn401 !== false;

    if (useAuth && !memoryAccessToken && getStoredRefreshToken()) {
      await refreshTokensOnce();
    }

    const headers: Record<string, string> = {
      Accept: "application/json",
    };
    if (opts?.body !== undefined) {
      headers["Content-Type"] = "application/json";
    }
    if (useAuth && memoryAccessToken) {
      headers["Authorization"] = `Bearer ${memoryAccessToken}`;
    }

    const url = buildUrl(path, opts?.query);
    let res: Response;
    try {
      res = await fetch(url, {
        method,
        headers,
        body: opts?.body !== undefined ? JSON.stringify(opts.body) : undefined,
      });
    } catch {
      throw new Error(
        "ไม่สามารถเชื่อมต่อเซิร์ฟเวอร์ Cloud ได้ กรุณาตรวจสอบการเชื่อมต่ออินเทอร์เน็ตหรือ URL เซิร์ฟเวอร์"
      );
    }

    if (res.status === 401 && useAuth && retryOn401) {
      const nextToken = await refreshTokensOnce();
      if (nextToken) {
        return request<T>(method, path, { ...opts, retryOn401: false });
      }
    }

    if (!res.ok) {
      throw new Error(await parseErrorMessage(res));
    }

    if (res.status === 204) {
      return undefined as T;
    }
    return (await res.json()) as T;
  }

  async function fetchWebConfig(force = false): Promise<WebConfigPayload> {
    if (cachedWebConfig && !force) return cachedWebConfig;
    const cfg = await request<WebConfigPayload>("GET", "/api/v1/web/config", { auth: false });
    cachedWebConfig = cfg;
    updateCapabilitiesFromWebConfig(cfg);
    return cfg;
  }

  return {
    getSetupStatus: async () => {
      try {
        const cfg = await fetchWebConfig(true);
        return { is_initialized: cfg.is_initialized };
      } catch {
        // Allow LoginPage to render so the user can adjust Server URL if unreachable
        return { is_initialized: true };
      }
    },

    completeInitialSetup: () => desktopOnly("ตั้งค่าเริ่มต้นครั้งแรก"),
    completeOnlineInitialSetup: () => desktopOnly("เชื่อมต่อและดึงข้อมูลจากเซิร์ฟเวอร์"),

    login: async (username, password) => {
      const data = await request<TokenResponse>("POST", "/api/v1/auth/login", {
        auth: false,
        body: { username, password },
      });
      memoryAccessToken = data.access_token;
      setStoredRefreshToken(data.refresh_token);
      // Refresh server capabilities after successful login
      void fetchWebConfig(true).catch(() => {});
      return mapUser(data.user);
    },

    logout: async () => {
      const refresh_token = getStoredRefreshToken();
      try {
        if (memoryAccessToken) {
          await request<void>("POST", "/api/v1/auth/logout", {
            body: { refresh_token },
            retryOn401: false,
          });
        }
      } catch {
        // Best-effort server revoke; always clear local session
      } finally {
        clearAuthTokens();
      }
    },

    getCurrentUser: async () => {
      if (!memoryAccessToken && !getStoredRefreshToken()) {
        return null;
      }
      try {
        const profile = await request<CloudUserProfile>("GET", "/api/v1/auth/me");
        return mapUser(profile);
      } catch {
        clearAuthTokens();
        return null;
      }
    },

    changePassword: async (current_password, new_password) => {
      await request<void>("POST", "/api/v1/auth/change-password", {
        body: { current_password, new_password },
      });
      // Password change revokes refresh tokens; re-fetch profile with current access token
      setStoredRefreshToken(null);
      const profile = await request<CloudUserProfile>("GET", "/api/v1/auth/me");
      return mapUser(profile);
    },

    listUsers: () => desktopOnly("จัดการผู้ใช้งาน"),
    createUser: () => desktopOnly("สร้างผู้ใช้งาน"),
    updateUser: () => desktopOnly("แก้ไขผู้ใช้งาน"),
    updateUserStatus: () => desktopOnly("เปลี่ยนสถานะผู้ใช้งาน"),
    resetUserPassword: () => desktopOnly("รีเซ็ตรหัสผ่านผู้ใช้"),

    listPermissions: () => desktopOnly("ดูรายการสิทธิ์"),
    listRoles: () => desktopOnly("จัดการบทบาท"),
    createRole: () => desktopOnly("สร้างบทบาท"),
    updateRole: () => desktopOnly("แก้ไขบทบาท"),
    deleteRole: () => desktopOnly("ลบบทบาท"),

    listCompanies: async (active_only = false) => {
      const rows = await request<CloudCompany[]>("GET", "/api/v1/master/companies", {
        query: { active_only },
      });
      return rows.map(mapCompany);
    },

    upsertCompany: async (req) => {
      const body = {
        code: req.code,
        name: req.name,
        phone: req.phone,
        address: req.address,
        tax_id: req.tax_id,
        company_type: req.company_type,
        is_active: req.is_active,
      };
      if (req.id) {
        const uuid = reg.requireUuid(req.id, "บริษัทคู่ค้า");
        const updated = await request<CloudCompany>("PUT", `/api/v1/master/companies/${uuid}`, {
          body,
        });
        return mapCompany(updated);
      }
      const created = await request<CloudCompany>("POST", "/api/v1/master/companies", { body });
      return mapCompany(created);
    },

    listProducts: async (active_only = false) => {
      const rows = await request<CloudProduct[]>("GET", "/api/v1/master/products", {
        query: { active_only },
      });
      return rows.map(mapProduct);
    },

    upsertProduct: async (req) => {
      const body = {
        code: req.code,
        name: req.name,
        category: req.category,
        default_price: req.default_price,
        default_price_unit: req.default_price_unit,
        default_warehouse_id: reg.toUuid(req.default_warehouse_id),
        is_active: req.is_active,
      };
      if (req.id) {
        const uuid = reg.requireUuid(req.id, "สินค้า");
        const updated = await request<CloudProduct>("PUT", `/api/v1/master/products/${uuid}`, {
          body,
        });
        return mapProduct(updated);
      }
      const created = await request<CloudProduct>("POST", "/api/v1/master/products", { body });
      return mapProduct(created);
    },

    listWarehouses: async (active_only = false, warehouse_kind = null) => {
      const rows = await request<CloudWarehouse[]>("GET", "/api/v1/warehouses", {
        query: { active_only, warehouse_kind: warehouse_kind || undefined },
      });
      return rows.map((w) => ({
        ...mapWarehouse(w),
        warehouse_kind: w.warehouse_kind ?? "mill",
      }));
    },

    upsertWarehouse: async (req) => {
      const body = {
        code: req.code,
        name: req.name,
        location: req.location,
        capacity_tons: req.capacity_tons,
        warehouse_kind: req.warehouse_kind ?? "mill",
        is_active: req.is_active,
      };
      if (req.id) {
        const uuid = reg.requireUuid(req.id, "โกดัง");
        const updated = await request<CloudWarehouse>("PUT", `/api/v1/warehouses/${uuid}`, {
          body,
        });
        return { ...mapWarehouse(updated), warehouse_kind: updated.warehouse_kind ?? "mill" };
      }
      const created = await request<CloudWarehouse>("POST", "/api/v1/warehouses", { body });
      return { ...mapWarehouse(created), warehouse_kind: created.warehouse_kind ?? "mill" };
    },

    getWarehouseStockSummary: async (warehouse_id = null, warehouse_kind = null) => {
      const rows = await request<CloudWarehouseStockRow[]>("GET", "/api/v1/warehouses/stock-summary", {
        query: {
          warehouse_id: reg.toUuid(warehouse_id),
          warehouse_kind: warehouse_kind || undefined,
        },
      });
      return rows.map((r) => ({
        warehouse_id: reg.toId(r.warehouse_id),
        warehouse_name: r.warehouse_name,
        warehouse_kind: r.warehouse_kind ?? "mill",
        product_id: reg.toNullableId(r.product_id),
        product_name: r.product_name,
        product_category: r.product_category,
        total_kg: r.total_kg,
        total_tons: r.total_tons,
      }));
    },

    listStockMovements: async (warehouse_id = null, limit = 300) => {
      const rows = await request<CloudStockMovement[]>("GET", "/api/v1/warehouses/movements", {
        query: {
          warehouse_id: reg.toUuid(warehouse_id),
          limit,
        },
      });
      return rows.map((r) => ({
        id: reg.toId(r.id),
        warehouse_id: reg.toId(r.warehouse_id),
        warehouse_name_snapshot: r.warehouse_name_snapshot,
        product_id: reg.toNullableId(r.product_id),
        product_name_snapshot: r.product_name_snapshot,
        product_category_snapshot: r.product_category_snapshot,
        movement_type: r.movement_type,
        quantity_kg: r.quantity_kg,
        reference_no: r.reference_no,
        note: r.note,
        created_by: r.created_by,
        created_at: r.created_at,
      }));
    },

    adjustStock: () => desktopOnly("ปรับยอดสต็อก"),
    transferStock: () => desktopOnly("โอนย้ายสต็อกระหว่างโกดัง"),

    startMillingBatch: () => desktopOnly("เริ่มรอบการสีข้าว"),
    completeMillingBatch: () => desktopOnly("ปิดรอบการสีข้าว"),
    editMillingBatch: () => desktopOnly("แก้ไขรอบการสีข้าว"),
    listMillingBatches: async () => [],
    getMillingBatch: () => desktopOnly("ดูรายละเอียดรอบการสีข้าว"),
    voidMillingBatch: () => desktopOnly("ยกเลิกรอบการสีข้าว"),

    savePendingTicket: () => desktopOnly("บันทึกชั่งเข้า"),
    completeTicket: () => desktopOnly("บันทึกชั่งออกและปิดบิล"),

    listPendingTickets: async (transaction_type = null) => {
      const rows = await request<CloudWeighTicket[]>("GET", "/api/v1/tickets", {
        query: {
          status: "pending_out",
          transaction_type: transaction_type || undefined,
          limit: 500,
        },
      });
      return rows.map(mapTicket);
    },

    listTickets: async (filter) => {
      const rows = await request<CloudWeighTicket[]>("GET", "/api/v1/tickets", {
        query: {
          date_from: filter.date_from || undefined,
          date_to: filter.date_to || undefined,
          transaction_type: filter.transaction_type || undefined,
          status: filter.status || undefined,
          search: filter.search || undefined,
          limit: filter.limit ?? undefined,
          offset: filter.offset ?? undefined,
        },
      });
      return rows.map(mapTicket);
    },

    getTicket: async (ticket_id) => {
      const uuid = reg.requireUuid(ticket_id, "ใบชั่งน้ำหนัก");
      const row = await request<CloudWeighTicket>("GET", `/api/v1/tickets/${uuid}`);
      return mapTicket(row);
    },

    findPendingByCode: async (code, transaction_type = null) => {
      const rows = await request<CloudWeighTicket[]>("GET", "/api/v1/tickets", {
        query: {
          status: "pending_out",
          transaction_type: transaction_type || undefined,
          search: code.trim(),
          limit: 5,
        },
      });
      if (rows.length === 0) {
        throw new Error(`ไม่พบรถรอชั่งออกที่ตรงกับ "${code}"`);
      }
      return mapTicket(rows[0]);
    },

    findCompletedByCode: async (code) => {
      const rows = await request<CloudWeighTicket[]>("GET", "/api/v1/tickets", {
        query: {
          status: "completed",
          search: code.trim(),
          limit: 5,
        },
      });
      if (rows.length === 0) {
        throw new Error(`ไม่พบบิลที่ตรงกับ "${code}"`);
      }
      return mapTicket(rows[0]);
    },

    markTicketPaid: async (req) => {
      const uuid = reg.requireUuid(req.ticket_id, "ใบชั่งน้ำหนัก");
      const updated = await request<CloudWeighTicket>("POST", `/api/v1/payments/${uuid}/pay`, {
        body: {
          payment_method: req.payment_method,
          payment_reference: req.payment_reference,
        },
      });
      return mapTicket(updated);
    },

    voidTicket: () => desktopOnly("ยกเลิกบิลชั่งน้ำหนัก"),

    getDashboardSummary: () => request<DashboardSummary>("GET", "/api/v1/dashboard"),

    getReportSummary: (filter) =>
      request<ReportSummary>("GET", "/api/v1/reports", {
        query: {
          date_from: filter.date_from,
          date_to: filter.date_to,
          transaction_type: filter.transaction_type || undefined,
        },
      }),

    getPublicBranding: async (): Promise<PublicBranding> => {
      try {
        const cfg = await fetchWebConfig();
        return { mill_name: cfg.mill_name };
      } catch {
        return { mill_name: "The Rice" };
      }
    },

    getSettings: async () => {
      const s = await request<CloudAppSettings>("GET", "/api/v1/settings");
      return mapSettings(s);
    },

    updateSettings: async (req) => {
      const updated = await request<CloudAppSettings>("PUT", "/api/v1/settings", {
        body: req,
      });
      return mapSettings(updated);
    },

    listAuditLogs: () => desktopOnly("ประวัติการใช้งานเครื่อง"),
    listErrorLogs: () => desktopOnly("บันทึกข้อผิดพลาดเครื่อง"),
    createBackup: () => desktopOnly("สำรองฐานข้อมูลในเครื่อง"),
    listBackups: async () => [],
    restoreBackup: () => desktopOnly("กู้คืนฐานข้อมูลในเครื่อง"),

    saveExportFile: async (filename, bytes) => {
      const u8 = new Uint8Array(bytes);
      const blob = new Blob([u8.buffer as ArrayBuffer], {
        type: mimeTypeForFilename(filename),
      });
      const blobUrl = URL.createObjectURL(blob);

      // Cache briefly so openFileInOs(savedPath) can open it if immediately invoked
      const prev = exportedBlobUrls.get(filename);
      if (prev) URL.revokeObjectURL(prev);
      exportedBlobUrls.set(filename, blobUrl);

      const anchor = document.createElement("a");
      anchor.href = blobUrl;
      anchor.download = filename;
      anchor.style.display = "none";
      document.body.appendChild(anchor);
      anchor.click();
      anchor.remove();

      return filename;
    },

    openFileInOs: async (pathOrFilename) => {
      const blobUrl = exportedBlobUrls.get(pathOrFilename);
      if (blobUrl) {
        window.open(blobUrl, "_blank", "noopener,noreferrer");
        return;
      }
      throw new Error("เบราว์เซอร์ไม่สามารถเปิดไฟล์จากระบบไฟล์โดยตรงได้ กรุณาดาวน์โหลดไฟล์แทน");
    },

    resetSystem: () => desktopOnly("รีเซ็ตระบบ"),

    getSyncConfig: () => desktopOnly("ตั้งค่า Sync ของเครื่องชั่ง"),
    getSyncStatus: async (): Promise<SyncStatus> => ({
      mode: "online",
      state: "idle",
      station_code: "WEB",
      server_url: getWebApiBaseUrl() || window.location.origin,
      pending_count: 0,
      conflict_count: 0,
      last_synced_at: new Date().toISOString(),
      last_error: null,
    }),
    getPublicSyncStatus: async (): Promise<SyncStatus> => ({
      mode: "online",
      state: "idle",
      station_code: "WEB",
      server_url: "",
      pending_count: 0,
      conflict_count: 0,
      last_synced_at: null,
      last_error: null,
    }),
    configureOnlineSync: () => desktopOnly("ตั้งค่าเชื่อมต่อ Cloud Sync"),
    switchToOfflineMode: () => desktopOnly("สลับเป็นโหมด Offline"),
    triggerSyncNow: async () => ({
      mode: "online",
      state: "idle",
      station_code: "WEB",
      server_url: getWebApiBaseUrl() || window.location.origin,
      pending_count: 0,
      conflict_count: 0,
      last_synced_at: new Date().toISOString(),
      last_error: null,
    }),

    listSyncConflicts: async (status) => {
      const rows = await request<CloudSyncConflict[]>("GET", "/api/v1/conflicts", {
        query: { status: status || undefined },
      });
      return rows.map((r) => ({
        id: reg.toId(r.id),
        cloud_id: r.id,
        event_id: r.event_id,
        entity_table: r.entity_table,
        entity_uuid: r.entity_uuid,
        local_json:
          r.local_json && typeof r.local_json === "object"
            ? (r.local_json as Record<string, unknown>)
            : {},
        incoming_json:
          r.incoming_json && typeof r.incoming_json === "object"
            ? (r.incoming_json as Record<string, unknown>)
            : {},
        reason: r.reason,
        status: r.status as "pending" | "resolved" | "dismissed",
        resolution:
          r.resolution && typeof r.resolution === "object"
            ? (r.resolution as Record<string, unknown>)
            : null,
        resolved_by: r.resolved_by,
        resolved_at: r.resolved_at,
        created_at: r.created_at,
      }));
    },

    resolveSyncConflict: async (req) => {
      const uuid = reg.requireUuid(req.conflict_id, "รายการขัดแย้ง");
      await request<unknown>("POST", `/api/v1/conflicts/${uuid}/resolve`, {
        body: {
          action: req.action,
          note: req.note ?? "",
        },
      });
    },

    resyncFromCloud: () => desktopOnly("Re-sync ฐานข้อมูลจาก Cloud"),
    migrationPreflight: () => desktopOnly("ย้ายข้อมูลฐานข้อมูลเดิม"),
    migrationUpload: () => desktopOnly("อัปโหลดข้อมูลย้ายระบบ"),
    migrationVerifyParity: () => desktopOnly("ตรวจสอบความตรงกันหลังย้ายข้อมูล"),
    migrationFinalizeOnline: () => desktopOnly("ยืนยันเปิดโหมด Online"),

    // Custom Rice Milling (v2.1 Phase 4)
    searchCmCustomers: async (q = "", limit = 20): Promise<CmCustomer[]> => {
      const rows = await request<Array<Omit<CmCustomer, "id"> & { id: string }>>(
        "GET",
        "/api/v1/custom-milling/customers",
        { query: { q: q || undefined, limit } }
      );
      return rows.map((c) => ({ ...c, id: reg.toId(c.id) }));
    },

    createCmOrder: async (req): Promise<CmOrder> => {
      const raw = await request<any>("POST", "/api/v1/custom-milling/orders", {
        body: {
          customer_id: reg.toUuid(req.customer_id),
          customer_name: req.customer_name,
          customer_phone: req.customer_phone ?? "",
          customer_address: req.customer_address ?? "",
          product_id: reg.toUuid(req.product_id),
          rice_variety: req.rice_variety,
          custody_warehouse_id: reg.toUuid(req.custody_warehouse_id),
          paddy_bags: req.paddy_bags,
          paddy_weight_kg: req.paddy_weight_kg ?? null,
          fee_mode: req.fee_mode,
          fee_unit: req.fee_unit ?? "per_bag",
          fee_rate: req.fee_rate ?? 0,
          remarks: req.remarks ?? "",
        },
      });
      return mapCloudCmOrder(raw);
    },

    listCmOrders: async (filter): Promise<CmOrder[]> => {
      const rows = await request<any[]>("GET", "/api/v1/custom-milling/orders", {
        query: {
          status: filter?.status || undefined,
          date_from: filter?.date_from || undefined,
          date_to: filter?.date_to || undefined,
          q: filter?.q || undefined,
          limit: filter?.limit ?? 100,
          offset: filter?.offset ?? 0,
        },
      });
      return rows.map(mapCloudCmOrder);
    },

    getCmOrder: async (order_id: number): Promise<CmOrder> => {
      const uuid = reg.requireUuid(order_id, "ใบฝากสีข้าว");
      const raw = await request<any>("GET", `/api/v1/custom-milling/orders/${uuid}`);
      return mapCloudCmOrder(raw);
    },

    getCmOrderByQr: async (code: string): Promise<CmOrder> => {
      const raw = await request<any>(
        "GET",
        `/api/v1/custom-milling/orders/by-qr/${encodeURIComponent(code)}`
      );
      return mapCloudCmOrder(raw);
    },

    listCmRuns: async (status = null, limit = 50, offset = 0): Promise<CmRun[]> => {
      const rows = await request<any[]>("GET", "/api/v1/custom-milling/runs", {
        query: { status: status || undefined, limit, offset },
      });
      return rows.map(mapCloudCmRun);
    },

    createCmRun: async (remarks = ""): Promise<CmRun> => {
      const raw = await request<any>("POST", "/api/v1/custom-milling/runs", {
        body: { remarks },
      });
      return mapCloudCmRun(raw);
    },

    getCmRun: async (run_id: number): Promise<CmRun> => {
      const uuid = reg.requireUuid(run_id, "รอบสีข้าว");
      const raw = await request<any>("GET", `/api/v1/custom-milling/runs/${uuid}`);
      return mapCloudCmRun(raw);
    },

    scanCmBag: async (run_id: number, code: string): Promise<ScanCmBagResponse> => {
      const runUuid = reg.requireUuid(run_id, "รอบสีข้าว");
      const raw = await request<any>("POST", `/api/v1/custom-milling/runs/${runUuid}/scan-bag`, {
        body: { code },
      });
      return {
        bag: mapCloudCmBag(raw.bag),
        order_id: reg.toId(raw.order_id),
        order_no: raw.order_no,
        order_status: raw.order_status,
        scanned_bags: raw.scanned_bags,
        total_bags: raw.total_bags,
      };
    },

    completeCmRunOrder: async (
      run_id: number,
      order_id: number,
      milled_rice_kg: number,
      milled_rice_bags = null
    ): Promise<CmOrder> => {
      const runUuid = reg.requireUuid(run_id, "รอบสีข้าว");
      const orderUuid = reg.requireUuid(order_id, "ใบฝากสีข้าว");
      const raw = await request<any>(
        "POST",
        `/api/v1/custom-milling/runs/${runUuid}/orders/${orderUuid}/complete`,
        { body: { milled_rice_kg, milled_rice_bags } }
      );
      return mapCloudCmOrder(raw);
    },

    closeCmRun: async (run_id: number, req): Promise<CmRun> => {
      const runUuid = reg.requireUuid(run_id, "รอบสีข้าว");
      const raw = await request<any>("POST", `/api/v1/custom-milling/runs/${runUuid}/close`, {
        body: {
          remarks: req.remarks ?? undefined,
          byproducts: req.byproducts.map((bp) => ({
            kind: bp.kind,
            product_id: reg.toUuid(bp.product_id),
            product_name: bp.product_name,
            warehouse_id: reg.toUuid(bp.warehouse_id),
            quantity_kg: bp.quantity_kg,
            belongs_to_mill: bp.belongs_to_mill ?? true,
            note: bp.note ?? "",
          })),
        },
      });
      return mapCloudCmRun(raw);
    },

    recordCmPickup: async (order_id: number, req): Promise<CmOrder> => {
      const orderUuid = reg.requireUuid(order_id, "ใบฝากสีข้าว");
      const raw = await request<any>(
        "POST",
        `/api/v1/custom-milling/orders/${orderUuid}/pickup`,
        { body: req }
      );
      return mapCloudCmOrder(raw);
    },

    voidCmOrder: async (order_id: number, reason: string): Promise<CmOrder> => {
      const orderUuid = reg.requireUuid(order_id, "ใบฝากสีข้าว");
      const raw = await request<any>("POST", `/api/v1/custom-milling/orders/${orderUuid}/void`, {
        body: { reason },
      });
      return mapCloudCmOrder(raw);
    },

    voidCmRun: async (run_id: number, reason: string): Promise<CmRun> => {
      const runUuid = reg.requireUuid(run_id, "รอบสีข้าว");
      const raw = await request<any>("POST", `/api/v1/custom-milling/runs/${runUuid}/void`, {
        body: { reason },
      });
      return mapCloudCmRun(raw);
    },

    getCmReports: async (date_from = null, date_to = null): Promise<CmReportSummary> => {
      return request<CmReportSummary>("GET", "/api/v1/custom-milling/reports", {
        query: {
          date_from: date_from || undefined,
          date_to: date_to || undefined,
        },
      });
    },

    getPublicCmStatus: async (public_token: string): Promise<PublicCmStatus> => {
      return request<PublicCmStatus>(
        "GET",
        `/api/v1/public/custom-milling/status/${encodeURIComponent(public_token)}`,
        { auth: false, retryOn401: false }
      );
    },
  };

  function mapCloudCmBag(b: any): CmBag {
    return {
      ...b,
      id: reg.toId(b.id),
      order_id: reg.toId(b.order_id),
      run_id: reg.toNullableId(b.run_id),
    };
  }

  function mapCloudCmPickup(p: any): CmPickup {
    return {
      ...p,
      id: reg.toId(p.id),
      order_id: reg.toId(p.order_id),
    };
  }

  function mapCloudCmOrder(o: any): CmOrder {
    return {
      ...o,
      id: reg.toId(o.id),
      customer_id: reg.toNullableId(o.customer_id),
      product_id: reg.toNullableId(o.product_id),
      custody_warehouse_id: reg.toNullableId(o.custody_warehouse_id),
      bags: Array.isArray(o.bags) ? o.bags.map(mapCloudCmBag) : [],
      pickups: Array.isArray(o.pickups) ? o.pickups.map(mapCloudCmPickup) : [],
    };
  }

  function mapCloudCmRunOrder(ro: any): CmRunOrder {
    return {
      ...ro,
      id: reg.toId(ro.id),
      run_id: reg.toId(ro.run_id),
      order_id: reg.toId(ro.order_id),
    };
  }

  function mapCloudCmByproduct(bp: any): CmByproduct {
    return {
      ...bp,
      id: reg.toId(bp.id),
      run_id: reg.toId(bp.run_id),
      product_id: reg.toNullableId(bp.product_id),
      warehouse_id: reg.toNullableId(bp.warehouse_id),
    };
  }

  function mapCloudCmRun(r: any): CmRun {
    return {
      ...r,
      id: reg.toId(r.id),
      orders: Array.isArray(r.orders) ? r.orders.map(mapCloudCmRunOrder) : [],
      byproducts: Array.isArray(r.byproducts) ? r.byproducts.map(mapCloudCmByproduct) : [],
    };
  }
}
