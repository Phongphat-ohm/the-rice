# สถาปัตยกรรมระบบและ Tauri IPC API

เอกสารนี้อธิบายสถาปัตยกรรมเชิงเทคนิค โครงสร้างโค้ด สูตรการคำนวณ ระบบสิทธิ์แบบ Permission-Based RBAC ครบทั้ง 3 ชั้น (UI / Desktop / Cloud), รายการ Tauri IPC Commands ทั้งหมด **84 คำสั่ง** (69 หลัก + 15 ระบบฝากสีข้าว), และ Cloud Sync / Web View / Public QR API ของ **The Rice (v1.0)**

---

## 1. ภาพรวมสถาปัตยกรรม

```text
┌───────────────────────────────────────────────────────────────────┐
│  Frontend (WebView2 / Browser — React 19 + TypeScript + Tailwind) │
│  - src/App.tsx (State-driven navigation, Alt+1..8, lazy pages)    │
│  - src/lib/api.ts + src/lib/transport/ (TauriIpc / HttpApi)       │
│  - src/lib/calculator.ts (Live UI calculation preview)            │
│  - src/lib/pdfReceipt.ts & pdfQueueSlip.ts (pdfmake + Thai fonts) │
│  - Recharts (Charts) & SheetJS xlsx (Excel/CSV export)            │
└───────────────────────────────┬───────────────────────────────────┘
                                │ Tauri v2 IPC (Desktop) / HTTPS REST (Web)
                                ▼
┌───────────────────────────────────────────────────────────────────┐
│  Backend (Rust / Tauri v2 — src-tauri/src/ + the-rice-core)       │
│  - lib.rs: Startup init, daily backup, sync worker, 84 IPC cmds   │
│  - state.rs: AppState { db, session, paths, scale, sync_status }  │
│  - security/rbac.rs: Argon2id + Permission-Based RBAC             │
│  - domain/calculator.rs & milling: Delegated to the-rice-core     │
│  - db/mod.rs, migrations.rs, outbox.rs: SQLite WAL + Outbox       │
│  - sync/: Background worker (Push / Pull / SSE / Migration)       │
└───────────────────────────────┬───────────────────────────────────┘
                                │
                                ▼
┌───────────────────────────────────────────────────────────────────┐
│  Local Disk (%LOCALAPPDATA%\com.therice.app\)                     │
│  db/therice.db | backups/*.db | exports/* | logs/error.log        │
└───────────────────────────────────────────────────────────────────┘
```

### หลักการออกแบบสำคัญ
- **Backend เป็น Source of Truth**: ยอดเงิน น้ำหนักสุทธิ การตรวจสิทธิ์ RBAC เลขที่เอกสาร และการบันทึกสต็อกคำนวณและตรวจสอบในฝั่ง Rust เสมอ
- **Transaction & Dual Error Logging**: ทุกคำสั่งที่แก้ไขข้อมูลหลายขั้นตอนรันผ่าน `db::with_transaction` (`TransactionBehavior::Immediate`) หากล้มเหลวจะ Rollback อัตโนมัติพร้อมบันทึกข้อผิดพลาดลงทั้ง `logs/error.log` และตาราง `error_logs`
- **Code Splitting ฝั่ง Frontend**: `WarehousePage` และ `ReportsPage` ใช้ `React.lazy` เพื่อแยกโหลด `recharts` และ `xlsx`; ฝั่ง PDF โหลด `pdfmake` และ `thaiPdfFonts` แบบ Dynamic Import เมื่อใช้งานจริง

---

## 2. สูตรการคำนวณบิลชั่ง (`domain/calculator.rs`)

ฝั่ง Rust (`src-tauri/src/domain/calculator.rs::calculate_ticket`) เป็นสูตรหลักในการบันทึกจริง และมีคู่ขนานใน `src/lib/calculator.ts::calculateTicketPreview` สำหรับแสดงผลเรียลไทม์:

1. **น้ำหนักสุทธิ (`net_weight`)**:
   `round2(|weight_in - weight_out|)`
2. **ยอดหักน้ำหนัก (`weight_deduct_amount`)**:
   - โหมด `percent`: `round2(min(net_weight * (weight_deduct_value / 100), net_weight))` (ห้ามเกิน 100%)
   - โหมด `kg`: `round2(min(weight_deduct_value, net_weight))`
3. **น้ำหนักคงเหลือ (`remaining_weight`)**:
   `round2(max(0, net_weight - weight_deduct_amount))` — ใช้คำนวณเงินและบันทึกเข้า/ออก `stock_movements`
4. **ยอดเงินก่อนหัก (`gross_amount`)**:
   - หน่วย `kg`: `round2(remaining_weight * unit_price)`
   - หน่วย `ton`: `round2((remaining_weight / 1000) * unit_price)`
5. **ยอดหักเงิน (`money_deduct_amount`)**:
   - โหมด `flat`: `round2(money_deduct_value)`
   - โหมด `per_ton`: `round2((remaining_weight / 1000) * money_deduct_value)`
6. **ยอดเงินสุทธิ (`net_amount`)**:
   - `raw = max(0, gross_amount - money_deduct_amount)`
   - โหมด `two_decimals`: `round2(raw)`
   - โหมด `whole_baht`: `round(raw)`

---

## 3. การยืนยันตัวตนและสิทธิ์ (Auth & Permission-Based RBAC)

- **การเข้ารหัสรหัสผ่าน**: Argon2id (`the_rice_core::auth::hash_password`) พร้อม random salt (`OsRng`) ต่อผู้ใช้ ความยาวรหัสผ่านขั้นต่ำ 4 ตัวอักษร
- **Desktop Session**: เก็บ `Option<SessionUser>` ในหน่วยความจำ (`AppState.session`) ไม่มี Token บนดิสก์ (ปิดแอปแล้ว Session หาย) และบังคับเปลี่ยนรหัสผ่านเมื่อ `must_change_password = 1` ใน `require_auth`
- **Permission-Based RBAC (3 ชั้น)**:
  - **ชั้น Frontend UI (`src/`)**: ซ่อนปุ่ม แถบทำรายการ และคีย์ลัดที่ไม่มีสิทธิ์ทั้งหมด (เช่น ปุ่มสร้างใน Empty State, แถบสแกนคิวชั่งออก/คีย์ลัด `F3`, การ์ดสต็อก Dashboard ตามหลัก Least Privilege) พร้อม Guard ใน Modal/Handler และรีเฟรช `getCurrentUser()` อัตโนมัติเมื่อเกิด Sync/SSE, Restore Backup, Re-sync จาก Cloud หรือเปลี่ยนสถานะผู้ใช้
  - **ชั้น Desktop Backend (`src-tauri/src/security/rbac.rs`)**: ตรวจสอบสิทธิ์สดจาก SQLite ผ่าน `require_active_auth` / `require_permission` / `require_any_permission` โดยคำนวณสิทธิ์จริงจาก `roles` + `role_permissions` + `user_permission_overrides` ป้องกัน Privilege Escalation (รวมสิทธิ์เดิมของเป้าหมายใน `update_user`/`update_user_status`/`reset_user_password`), ป้องกันการระงับ `super_admin` คนสุดท้าย, ตรวจข้ามประเภทบิล `buy`/`sell` และแยกสิทธิ์ไฟล์ส่งออกตามนามสกุล
  - **ชั้น Cloud Server (`crates/the-rice-server`)**: ตรวจสิทธิ์สดจาก PostgreSQL ทุกคำขอ, บังคับ RBAC รายตารางและราย operation ใน `sync/push`, กรองข้อมูลและลบ `password_hash` ใน `sync/pull` สำหรับ non-device clients, ป้องกัน cross-tenant upsert ด้วย `WHERE <table>.mill_id = $2` และบังคับ `WEB_WRITE_ENABLED` ฝั่งเซิร์ฟเวอร์

---

## 4. รายการ Tauri IPC Commands (ทั้งหมด 84 คำสั่ง)

ลงทะเบียนใน `src-tauri/src/lib.rs:54-139` และเรียกผ่าน `src/lib/api.ts` (Transport Adapter)

### 4.1 Setup (`commands/setup_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `get_setup_status` | Public | ตรวจสอบว่ามีผู้ใช้ผู้ดูแลระบบแล้วหรือยัง |
| `complete_initial_setup` | Public (ใช้ได้ครั้งเดียวเมื่อยังไม่มี admin) | บันทึกค่าเริ่มต้นโรงสี, สร้าง `super_admin`, สร้างโกดังแรก, สร้างสินค้าตัวอย่าง (optional) และล็อกอินทันที |
| `complete_online_initial_setup` | Public (ใช้ได้ครั้งเดียว + บัญชี Cloud `super_admin`/`admin`) | เชื่อมต่อ Cloud Server, ลงทะเบียน Station Code, ดึงการตั้งค่าและซิงค์ข้อมูลทั้งหมดลงเครื่อง |

### 4.2 Authentication, Users & Roles (`commands/auth_cmd.rs`, `commands/role_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `login` | Public | ตรวจสอบชื่อผู้ใช้/รหัสผ่าน (Argon2id) และสถานะ `is_active`, บันทึก `LOGIN` audit log และตั้ง Session |
| `logout` | Public | ล้าง Session และบันทึก `LOGOUT` audit log |
| `get_current_user` | Public | คืนค่า `Option<SessionUser>` พร้อมรายการสิทธิ์จริง (`permissions`) |
| `change_password` | Auth | เปลี่ยนรหัสผ่านตนเอง (ตรวจรหัสผ่านเดิม) และเคลียร์ `must_change_password = 0` |
| `list_users` | `settings.users` | แสดงรายชื่อผู้ใช้ทั้งหมดพร้อมบทบาทและ overrides |
| `create_user` | `settings.users` | สร้างผู้ใช้ใหม่พร้อมกำหนด role และ permission overrides |
| `update_user` | `settings.users` | แก้ไขข้อมูล บทบาท และ permission overrides ของผู้ใช้ (ตรวจ escalation & last super_admin) |
| `update_user_status` | `settings.users` | เปิด/ปิดใช้งานบัญชีผู้ใช้ (ห้ามระงับตนเองหรือ `super_admin` คนสุดท้าย) |
| `reset_user_password` | `settings.users` | รีเซ็ตรหัสผ่านผู้ใช้และตั้งค่า `must_change_password = 1` |
| `list_permissions` | `settings.users` / `settings.roles` | ดึงรายการ Permission Keys ทั้งหมดจาก `the-rice-core` |
| `list_roles` | `settings.users` / `settings.roles` | แสดงรายการบทบาททั้งหมดและสิทธิ์ประจำบทบาท |
| `create_role` / `update_role` / `delete_role` | `settings.roles` | สร้าง แก้ไข และลบ Custom Roles (ห้ามลบ system roles หรือบทบาทที่มีผู้ใช้อยู่) |

### 4.3 Master Data (`commands/master_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `list_companies` | Auth | ดึงรายชื่อบริษัทคู่ค้า (กรอง `active_only` ได้) |
| `upsert_company` | `companies.manage` | เพิ่มหรือแก้ไขบริษัทคู่ค้า (รหัสแปลงเป็นตัวพิมพ์ใหญ่และห้ามซ้ำ) |
| `list_products` | Auth | ดึงรายชื่อสินค้าพร้อมชื่อโกดังเริ่มต้น |
| `upsert_product` | `products.manage` | เพิ่มหรือแก้ไขสินค้า |

### 4.4 Warehouse, Stock & Milling (`commands/warehouse_cmd.rs`, `commands/milling_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `list_warehouses` | Auth | ดึงรายชื่อโกดังทั้งหมด |
| `upsert_warehouse` | `warehouse.manage` | เพิ่มหรือแก้ไขข้อมูลโกดัง |
| `get_warehouse_stock_summary` | `warehouse.view` | สรุปยอดคงเหลือ (`SUM(quantity_kg)`) แยกตามโกดังและ `product_id` |
| `list_stock_movements` | `warehouse.view` | ดึงประวัติความเคลื่อนไหวสต็อก (จำกัด 1–2,000 รายการ) |
| `adjust_stock` | `warehouse.adjust` | ปรับยอดสต็อก (`movement_type = 'adjust'`) |
| `transfer_stock` | `warehouse.transfer` | โอนย้ายสินค้าระหว่าง 2 โกดัง (`transfer_out` + `transfer_in` ใน Transaction เดียว) |
| `start_milling_batch` / `complete_milling_batch` | `milling.create` | เปิดและปิดชุดสีข้าวพร้อมคำนวณผลผลิตและลงบัญชีสต็อกอัตโนมัติ |
| `edit_milling_batch` | `milling.edit` | แก้ไขข้อมูลชุดสีข้าวพร้อมบันทึก Revision Log และปรับยอดสต็อกส่วนต่าง |
| `list_milling_batches` / `get_milling_batch` | `milling.view` | ค้นหาและดูรายละเอียดชุดสีข้าว |
| `void_milling_batch` | `milling.void` | ยกเลิกชุดสีข้าวพร้อมเหตุผลและคืนยอดสต็อก (`void_reversal`) |

### 4.5 Weigh Tickets & Payments (`commands/ticket_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `save_pending_ticket` | `buy.create` / `sell.create` | บันทึกรถชั่งเข้า (`status = 'pending_out'`) พร้อมรัน `ticket_no` และ `queue_code` (รองรับ Station Code) |
| `complete_ticket` | `buy.create` / `sell.create` | ปิดบิลชั่งออก (บังคับ `warehouse_id`), คำนวณยอดผ่าน `the-rice-core` และบันทึก `stock_movements` |
| `list_pending_tickets` | `buy.view` / `sell.view` | ดึงรายการรถรอชั่งออก (กรอง `buy`/`sell` ได้) |
| `list_tickets` | `buy.view` / `sell.view` / `payments.view` / `reports.view` | ค้นหาและกรองบิลแบบ range index + offset pagination |
| `get_ticket` | `buy.view` / `sell.view` / `payments.view` / `reports.view` | ดึงข้อมูลบิลตาม `ticket_id` |
| `find_pending_by_code` | `buy.view` / `sell.view` | ค้นหารถค้างชั่งจากรหัสคิว (`"1"` → `"Q001"` หรือ `"S1-Q001"`), เลขที่เอกสาร หรือทะเบียนรถ |
| `find_completed_by_code` | `buy.view` / `sell.view` / `payments.view` | ค้นหาบิลที่ชั่งสำเร็จแล้วจากเลขที่เอกสาร, รหัสคิว หรือทะเบียนรถ |
| `mark_ticket_paid` | `payments.pay` | บันทึกการจ่าย/รับเงิน (`cash` / `transfer` / `cheque`) เฉพาะบิล `completed` ที่ยังไม่จ่าย |
| `void_ticket` | `buy.void` / `sell.void` | ยกเลิกบิลพร้อมเหตุผล (มี guard หากจ่ายเงินแล้ว) และบันทึก `void_reversal` คืนสต็อก |

### 4.6 Dashboard & Reports (`commands/report_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `get_dashboard_summary` | `dashboard.view` | สรุปยอดซื้อ/ขายวันนี้และจำนวนรถรอชั่งออก |
| `get_report_summary` | `reports.view` | สรุปยอดตามช่วงวันที่ แยกกลุ่ม `by_product`, `by_company`, `by_day` |

### 4.7 System, Backup & Files (`commands/system_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `get_public_branding` | Public | คืนเฉพาะชื่อโรงสีสำหรับหน้า Login (ไม่เปิดเผย `mill_tax_id` หรือ path บนเครื่อง) |
| `get_settings` | Active Auth (`data_dir`/`backups_dir` เฉพาะ `settings.general`/`settings.backup`) | อ่านค่าการตั้งค่าจาก `app_settings` พร้อมซ่อน path บนเครื่องสำหรับผู้ใช้ทั่วไป |
| `update_settings` | `settings.general` | อัปเดตข้อมูลโรงสี, Prefix เอกสาร, โหมดปัดเศษ, การพิมพ์ และชื่อผู้ลงนาม |
| `list_audit_logs` | `settings.audit` | ดึงประวัติ Audit Logs (1–1,000 รายการล่าสุด) |
| `list_error_logs` | `settings.errors` | ดึงประวัติ Error Logs (1–1,000 รายการล่าสุด) |
| `create_backup` / `list_backups` | `settings.backup` | สำรองฐานข้อมูลทันทีด้วย SQLite Online Backup API และแสดงรายการไฟล์ `.db` |
| `restore_backup` | `settings.backup` (Offline เท่านั้น) | ตรวจความถูกต้องไฟล์สำรอง, สร้าง `therice_prerestore_*.db`, กู้คืนฐานข้อมูล และรัน migrations ซ้ำ |
| `read_scale_status` | `buy.*` / `sell.*` | อ่านสถานะจาก `ScaleProvider` *(Stub — พร้อมเชื่อมต่อหัวอ่านในอนาคต)* |
| `save_export_file` / `open_file_in_os` | `.pdf`: `*.view` / `.xlsx`, `.csv`: `reports.export` | บันทึกและเปิดไฟล์เฉพาะนามสกุลที่อนุญาต (`.pdf`, `.xlsx`, `.csv`) ภายใน `exports/` (ป้องกัน path traversal ข้าม OS) |
| `reset_system` | `settings.reset` + ยืนยันรหัสผ่าน (Offline เท่านั้น) | สร้าง `therice_prereset_*.db` แล้วล้างข้อมูลแบบ `transactions_only` หรือ `factory_reset` |

### 4.8 Online Sync & Legacy Migration (`commands/sync_cmd.rs` — Phase 4–5)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `get_sync_config` / `get_sync_status` | Active Auth (`server_url`/`mill_id`/`device_id` เฉพาะ `settings.general`) | อ่านการตั้งค่าโหมด Online/Offline, Station Code และสถานะ Sync worker ปัจจุบัน |
| `get_public_sync_status` | Public | อ่านสถานะโหมด Online/Offline และสถานะการเชื่อมต่อพื้นฐานสำหรับหน้า Login |
| `configure_online_sync` / `switch_to_offline_mode` | `settings.general` | เชื่อมต่อ Cloud Server, ลงทะเบียน Station Code หรือสลับกลับโหมด Offline |
| `trigger_sync_now` | Active Auth | กระตุ้นให้ Background Sync Worker ทำการ Push/Pull ทันที |
| `list_sync_conflicts` / `resolve_sync_conflict` | `settings.audit` / `settings.general` | ดูและตัดสินรายการขัดแย้งจากเครื่องชั่งหลายสถานี |
| `resync_from_cloud` | `settings.backup` | สำรอง `therice_preresync_*.db` แล้วดึงข้อมูลจาก Cloud ลงมาสร้างฐานข้อมูลท้องถิ่นใหม่ทั้งหมด |
| `migration_preflight` / `migration_verify_parity` | `settings.general` | ตรวจสอบความพร้อมก่อนย้ายข้อมูลและเทียบยอด Parity ระหว่าง SQLite กับ Cloud PostgreSQL |
| `migration_upload` / `migration_finalize_online` | `settings.general` + `settings.backup` | อัปโหลดข้อมูลเดิมขึ้น Cloud PostgreSQL และสลับเครื่องเข้าสู่โหมด Online Sync |


---

## 5. Cargo Workspace (Phase 1–3)

Backend แยกเป็น Cargo Workspace (`Cargo.toml` ที่ root):

| Crate | หน้าที่ |
| :--- | :--- |
| `crates/the-rice-core` | Logic ที่ไม่ผูก Tauri/SQLite: `calculator`, `milling`, `auth` (Argon2 + RBAC + `PERMISSIONS`), `models` (DTO), `validation`, `sync_rules` (State Machine และ Hybrid Conflict Policy) |
| `src-tauri` | แอป Desktop: SQLite, migrations, Tauri IPC commands, การเชื่อมต่อ RBAC กับฐานข้อมูล |
| `crates/the-rice-server` | Cloud Sync & REST API Server (Axum + PostgreSQL, Phase 3): Auth/JWT/Refresh Rotation, Device Registration, Idempotent Sync Push/Pull, Real-Time SSE และ Direct REST API |

ข้อผิดพลาดใน core ใช้ `CoreError` แล้วแปลงเป็น `AppError` (ฝั่ง Desktop) และ `ServerError` (ฝั่ง Cloud) ทำให้สูตรและข้อความผิดพลาดสอดคล้องกันทั้ง 2 ฝั่ง

รูปแบบเลขที่เอกสารและตาราง Sync ดูที่ [database-schema.md](./database-schema.md#6-ส่วนขยาย-sync-ready-phase-2)

---

## 6. Cloud API Server (`crates/the-rice-server` — Phase 3)

พัฒนาด้วย **Axum 0.8 + Tokio + SQLx (PostgreSQL) + Tower-HTTP** (CORS, Gzip Compression, Trace, 10 MiB Body Limit, In-Memory Sliding-Window Rate Limiter สำหรับ Auth และ Graceful Shutdown) โดยอ่านค่าคอนฟิกจาก `.env` หรือ Environment Variables ผ่าน `dotenvy`

### 6.1 ระบบยืนยันตัวตนและสิทธิ์ฝั่ง Cloud
- **Access Token**: HS256 JWT (`sub`, `mill_id`, `username`, `role`, `device_id`, `jti`, `iat`, `exp`) อายุเริ่มต้น 15 นาที
- **Refresh Token**: 32-byte CSPRNG เก็บเป็น SHA-256 hash ในตาราง `refresh_tokens` พร้อม `family_id` — เมื่อมีการหมุนโทเค็น (`/auth/refresh`) หากพบการนำโทเค็นเก่าที่ถูก revoke แล้วมาใช้ซ้ำ ระบบจะยกเลิกทั้ง `family_id` ทันที
- **Live RBAC Middleware**: ตรวจสอบ `is_active`, `must_change_password` และคำนวณสิทธิ์จริงจาก `roles` + `role_permissions` + `user_permission_overrides` ทุกคำขอ

### 6.2 รายการ HTTP Endpoints (`/api/v1/...`)

| กลุ่ม | Method & Path | สิทธิ์ / การตรวจ | หน้าที่ |
| :--- | :--- | :--- | :--- |
| **Health** | `GET /health` | Public | ตรวจสอบสถานะเซิร์ฟเวอร์และ `SELECT 1` บน PostgreSQL |
| **Bootstrap** | `POST /api/v1/setup/bootstrap` | Public (One-shot / `X-Bootstrap-Token`) | สร้าง `mill`, system roles (`super_admin`/`operator`), `app_settings` และผู้ดูแลคนแรกเมื่อระบบยังว่าง |
| **Auth** | `POST /api/v1/auth/login` | Public (Rate-limited) | ตรวจ Argon2 ผ่าน `the-rice-core` ออก Access JWT + Refresh Token |
| **Auth** | `POST /api/v1/auth/refresh` | Public (Rate-limited) | หมุน Refresh Token แบบ Atomic พร้อมตรวจ Reuse Detection |
| **Auth** | `POST /api/v1/auth/logout` | Auth | ยกเลิก Refresh Token และบันทึก `LOGOUT` audit log |
| **Auth** | `GET /api/v1/auth/me` | Auth | คืนข้อมูลผู้ใช้และรายการสิทธิ์ที่มีผลจริง |
| **Auth** | `POST /api/v1/auth/change-password` | Auth (รวม `must_change_password`) | เปลี่ยนรหัสผ่าน, เคลียร์ `must_change_password` และยกเลิก refresh tokens เดิม |
| **Devices** | `POST /api/v1/devices/register` | `settings.general` | ผูก `device_id` กับ `station_code` (ห้ามซ้ำในโรงสีเดียวกัน → `409 Conflict`) |
| **Devices** | `GET /api/v1/devices` | `settings.general` | แสดงรายการเครื่องชั่งที่ลงทะเบียนในโรงสี |
| **Sync** | `POST /api/v1/sync/push` | Auth + Per-Table/Op RBAC + Tenant `mill_id` Guard | รับ batch outbox แบบ Idempotent พร้อมตรวจสิทธิ์ทุกตาราง/operation (รวมป้องกัน privilege escalation บน `roles`/`users`), กันเขียนทับข้ามโรงสี และแจ้งเตือนผ่าน SSE |
| **Sync** | `GET /api/v1/sync/pull?cursor=&limit=` | Auth + Device/Permission Filter | ดึง Delta จาก `sync_events` เรียงตาม `seq` (กรองตารางตามสิทธิ์และลบ `password_hash` ออกจาก `users` เมื่อไม่ใช่เครื่องชั่งที่ลงทะเบียน) และอัปเดต `devices.last_pulled_cursor` |
| **Stream** | `GET /api/v1/sync/stream` | Auth (`Bearer` หรือ `?access_token=`) | Real-Time SSE แยก broadcast channel ตาม `mill_id` ส่ง `connected`, `sync_update`, `resync` และ `heartbeat` ทุก 20 วินาที |
| **Reports** | `GET /api/v1/dashboard` | `dashboard.view` | สรุปยอดซื้อ/ขายวันนี้ (เขตเวลา `Asia/Bangkok`) และจำนวนรถรอชั่งออก |
| **Reports** | `GET /api/v1/reports` | `reports.view` | รายงานสรุปตามช่วงวันที่ แยก `by_product`, `by_company`, `by_day` |
| **Tickets** | `GET /api/v1/tickets`, `GET /api/v1/tickets/{id}` | `buy.view` / `sell.view` / `payments.view` / `reports.view` | ค้นหาและดูใบชั่งน้ำหนักตามสิทธิ์ประเภทบิล |
| **Payments** | `POST /api/v1/payments/{ticket_id}/pay` | `payments.pay` + `WEB_WRITE_ENABLED` | บันทึกชำระเงิน ตรวจ State Machine + เขียน `sync_events` และแจ้ง SSE |
| **Warehouse** | `GET/POST/PUT /api/v1/warehouses`, `/stock-summary`, `/movements` | `warehouse.view` / `warehouse.manage` + `WEB_WRITE_ENABLED` | จัดการโกดัง ดูยอดคงเหลือ (จัดกลุ่มด้วย `product_id`) และบัญชีสต็อก |
| **Master** | `GET/POST/PUT /api/v1/master/companies`, `/products` | `companies.*` / `products.*` + `WEB_WRITE_ENABLED` | จัดการข้อมูลคู่ค้าและสินค้าพร้อมบันทึก `sync_events` |
| **Settings** | `GET/PUT /api/v1/settings` | `*.view` (`mill_tax_id` ซ่อนหากไม่มีสิทธิ์) / `settings.general` + `WEB_WRITE_ENABLED` | อ่านและแก้ไขค่าตั้งค่าโรงสี |
| **Conflicts** | `GET /api/v1/conflicts`, `POST /api/v1/conflicts/{id}/resolve` | `settings.audit` / `settings.general` + `WEB_WRITE_ENABLED` | ดูและตัดสินรายการขัดแย้ง (`keep_server`, `apply_incoming`, `dismiss`) |
| **Migration** | `POST /api/v1/migration/import`, `GET /api/v1/migration/parity` | `super_admin` / (`super_admin` หรือ `settings.general` + `settings.backup`) | นำเข้าข้อมูลจาก `therice.db` เดิมแบบ Idempotent Chunk (สูงสุด 500 แถว/ชุด) และเทียบยอด Parity |
| **Web Config** | `GET /api/v1/web/config` | Public | คืนชื่อโรงสีและค่า Capability Flag (`web_write_enabled`) ให้ Web View |

---

## 7. Desktop Hybrid Sync Engine & Legacy Migration (Phase 4–5)

- **Transactional Outbox (`src-tauri/src/db/outbox.rs`)**: ทุกคำสั่งเขียนใน SQLite (`ticket`, `warehouse`, `master`, `milling`, `auth`, `role`, `settings`, `audit`) จะบันทึก event ลงตาราง `sync_outbox` ภายใน `TransactionBehavior::Immediate` เดียวกันเมื่อ `device_config.mode == "online"` หากเกิด Rollback จะไม่มีข้อมูลค้างใน Outbox
- **Background Sync Worker (`src-tauri/src/sync/`)**:
  - `client.rs`: HTTP client สำหรับ Cloud Auth (JWT auto-refresh), Push/Pull และ SSE stream
  - `apply.rs`: นำ Delta จาก `sync_events` ลง SQLite อย่างปลอดภัยโดยไม่วนสร้าง Outbox ซ้ำ
  - `worker.rs`: รันบน Tokio background task รองรับ Immediate Push, SSE real-time pull, 30s fallback polling, Exponential Backoff และส่ง Tauri events (`sync:status`, `sync:data_updated`, `sync:conflict`) ไปยัง React UI (`SyncStatusBar` และ `SyncConflictsPanel`)
- **Backup Guard ในโหมด Online**: ล็อกคำสั่ง `restore_backup` และ `reset_system` ฝั่งเครื่องลูกเมื่อเปิดโหมด Online และให้ใช้ `resync_from_cloud` (ซึ่งสร้าง `therice_preresync_*.db` ก่อนทุกครั้ง) แทน
- **Legacy Migration (`src-tauri/src/sync/migration.rs`)**: ตรวจสอบ Foreign Keys และ UUIDv7 ของ `therice.db`, สร้างสำรอง `therice_premigration_*.db`, อัปโหลดเป็นชุดละ 200 แถวด้วย `event_id = row.uuid` และเทียบยอด Parity 2 ฝั่งก่อนสลับเป็นโหมด Online

---

## 8. Web View Transport Adapter & Security Hardening (Phase 6–7)

- **Transport Adapter (`src/lib/api.ts`, `src/lib/transport/`)**:
  - `TauriIpcTransport`: เรียก Tauri `invoke` เมื่อรันบน Desktop
  - `HttpApiTransport`: เรียก Cloud REST API (`/api/v1/...`) พร้อม Single-Flight JWT Auto-Refresh และ `UuidRegistry` เมื่อรันบน Browser (`pnpm build:web` → `dist-web/`) โดยล็อก API Base URL ไว้ที่ค่า `VITE_API_BASE_URL` ตอน build (หรือ same-origin) ไม่อนุญาตให้เปลี่ยน URL เซิร์ฟเวอร์จากหน้าล็อกอินหรือ `localStorage`
  - **Capability Gates**: หน้าจอต่างๆ ตรวจสอบ `RuntimeCapabilities` (`isDesktop`, `readOnlyMode`, `canWrite`) เพื่อซ่อน/ปิดปุ่มเขียนในโหมด Read-Only Web View และสลับเป็นเปิดเขียนได้ผ่าน `WEB_WRITE_ENABLED=true` (บังคับตรวจซ้ำฝั่ง Server ทุก REST write route)
- **Security Headers & CORS (Phase 7)**:
  - `the-rice-server` รองรับ `PORT` (สำหรับ Railway / Fly.io / Render), `LOG_FORMAT=json`, บังคับใช้ Security Headers (`X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`) และแจ้งเตือนเมื่อ `CORS_ORIGINS` ว่าง
  - `public/_headers` และ `public/_redirects` ถูกคัดลอกเข้า `dist-web/` อัตโนมัติ พร้อม CSP ที่อนุญาต `blob:` และ `data:` สำหรับพรีวิว `pdfmake` และตราประทับ Canvas
- **CI/CD & E2E Simulation**: `.github/workflows/ci.yml` ตรวจสอบ Frontend (`build` + `build:web`), Rust Core + Server (`pg_migrations`, `api_integration`, `sync_simulation` บน PostgreSQL 16), Tauri Backend Tests (Windows) และ `Dockerfile` Build Check ทุก Push/PR

---

## 9. ระบบรับฝากสีข้าว (Custom Rice Milling)

- **Shared Domain & RBAC (`crates/the-rice-core/src/custom_milling.rs`, `auth.rs`, `sync_rules.rs`)**:
  - State Machines สำหรับ Order (`queued → milling → ready → partial_pickup → picked_up | voided`), Bag (`waiting → scanned → milled | voided`) และ Run (`open → completed | voided`)
  - 6 สิทธิ์ใหม่ (`custom_milling.view`, `custom_milling.intake`, `custom_milling.mill`, `custom_milling.pickup`, `custom_milling.void`, `custom_milling.report`) พร้อม Role Presets (`counter_staff`, `miller_staff`)
  - ฟังก์ชันซ่อนเบอร์โทร PDPA (`mask_phone_pdpa`), Parser QR Dual-Mode (`/q/<token>`, `CMBAG:...`), และ Sync Rules ครบทั้ง 7 ตารางใหม่
- **Desktop IPC (`src-tauri/src/commands/custom_milling_cmd.rs` — 15 คำสั่ง)**:
  - `search_cm_customers`, `create_cm_order`, `list_cm_orders`, `get_cm_order`, `get_cm_order_by_qr`, `list_cm_runs`, `create_cm_run`, `get_cm_run`, `scan_cm_bag`, `complete_cm_run_order`, `close_cm_run`, `record_cm_pickup`, `void_cm_order`, `void_cm_run`, `get_cm_reports`
  - เชื่อม Transactional Outbox (`outbox.rs`) และ Pull Apply (`apply.rs`) ครบทั้ง 7 ตารางใหม่และ `warehouses.warehouse_kind`
- **Cloud REST API (`crates/the-rice-server/src/routes/custom_milling.rs`)**:
  - Protected routes ใต้ `/api/v1/custom-milling/*` (บังคับ `WEB_WRITE_ENABLED` + RBAC รายสิทธิ์ + SSE broadcast)
  - Public endpoint `GET /api/v1/public/custom-milling/status/{token}` ไม่ต้องล็อกอิน มี IP Rate Limit และคืนเบอร์โทรแบบ PDPA Masking เท่านั้น
- **Unified Frontend UI (`src/`)**:
  - `CustomMillingIntakePage.tsx` + `CustomMillingIntakeModal.tsx` + `CustomMillingPickupModal.tsx` + `CustomMillingPrintModal.tsx` (Thermal 58/80mm + A5)
  - `CustomMillingRunSection.tsx` + `CompleteCmOrderModal.tsx` + `CloseMillingRunModal.tsx` รวมอยู่ใน `MillingPage.tsx` (โหมด `สีข้าวของโรงสีเอง` | `สีข้าวฝากสีลูกค้า`)
  - `CustomMillingReportsSection.tsx` + `pdfCustomMillingReport.ts` รวมอยู่ใน `ReportsPage.tsx` (PDF / Excel / CSV)
  - `PublicStatusPage.tsx` รองรับ route `/q/:token` และ `/status/:token` ก่อนหน้า Login
