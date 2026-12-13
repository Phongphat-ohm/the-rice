# สถาปัตยกรรมระบบและ Tauri IPC API

เอกสารนี้อธิบายสถาปัตยกรรมเชิงเทคนิค โครงสร้างโค้ด สูตรการคำนวณ ระบบสิทธิ์ และรายการ Tauri IPC Commands ทั้งหมด 42 คำสั่งของ **The Rice**

---

## 1. ภาพรวมสถาปัตยกรรม

```text
┌───────────────────────────────────────────────────────────────────┐
│  Frontend (WebView2 / React 19 + TypeScript + Tailwind CSS v4)    │
│  - src/App.tsx (State-driven navigation, Alt+1..8, lazy pages)    │
│  - src/lib/api.ts (41 typed Tauri invoke wrappers)                │
│  - src/lib/calculator.ts (Live UI calculation preview)            │
│  - src/lib/pdfReceipt.ts & pdfQueueSlip.ts (pdfmake + Thai fonts) │
│  - Recharts (Charts) & SheetJS xlsx (Excel/CSV export)            │
└───────────────────────────────┬───────────────────────────────────┘
                                │ Tauri v2 IPC (invoke)
                                ▼
┌───────────────────────────────────────────────────────────────────┐
│  Backend (Rust / Tauri v2 — src-tauri/src/)                       │
│  - lib.rs: Startup init, daily backup thread, 42 IPC handlers     │
│  - state.rs: AppState { db, session, paths, scale }               │
│  - security/auth.rs: Argon2id hashing + require_auth/admin        │
│  - domain/calculator.rs: Authoritative ticket financial math      │
│  - domain/scale.rs: ScaleProvider trait + ManualScaleProvider     │
│  - db/mod.rs & migrations.rs: SQLite WAL, IMMEDIATE tx, backup    │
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

## 3. การยืนยันตัวตนและสิทธิ์ (Auth & RBAC)

- **การเข้ารหัสรหัสผ่าน**: Argon2 (`argon2::Argon2::default()`) พร้อม random salt ต่อผู้ใช้ ความยาวรหัสผ่านขั้นต่ำ 4 ตัวอักษร (`src-tauri/src/security/auth.rs`)
- **Session**: เก็บ `Option<SessionUser>` ในหน่วยความจำ (`AppState.session`) ไม่มี Token บนดิสก์ (ปิดแอปแล้ว Session หาย)
- **ระดับสิทธิ์ใน Backend**:
  - `Public`: ไม่ต้องล็อกอิน
  - `Auth` (`require_auth`): ต้องล็อกอิน (`admin` หรือ `operator`)
  - `Admin` (`require_admin`): เฉพาะ `role == "admin"`

---

## 4. รายการ Tauri IPC Commands (ทั้งหมด 42 คำสั่ง)

ลงทะเบียนใน `src-tauri/src/lib.rs:41-84` และเรียกผ่าน `src/lib/api.ts`

### 4.1 Setup (`commands/setup_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `get_setup_status` | Public | ตรวจสอบว่ามีผู้ใช้ `admin` ในระบบแล้วหรือยัง |
| `complete_initial_setup` | Public (ใช้ได้ครั้งเดียวเมื่อยังไม่มี admin) | บันทึกค่าเริ่มต้นโรงสี, สร้าง `admin`, สร้างโกดังแรก, สร้างสินค้าตัวอย่าง (optional) และล็อกอินทันที |

### 4.2 Authentication & Users (`commands/auth_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `login` | Public | ตรวจสอบชื่อผู้ใช้/รหัสผ่าน (Argon2) และสถานะ `is_active`, บันทึก `LOGIN` audit log และตั้ง Session |
| `logout` | Public | ล้าง Session และบันทึก `LOGOUT` audit log |
| `get_current_user` | Public | คืนค่า `Option<SessionUser>` ปัจจุบัน |
| `change_password` | Auth | เปลี่ยนรหัสผ่านตนเอง (ตรวจรหัสผ่านเดิม) และเคลียร์ `must_change_password = 0` |
| `list_users` | Admin | แสดงรายชื่อผู้ใช้ทั้งหมด |
| `create_user` | Admin | สร้างผู้ใช้ใหม่ (`admin` หรือ `operator`) |
| `update_user_status` | Admin | เปิด/ปิดใช้งานบัญชีผู้ใช้ (ห้ามระงับบัญชีตนเอง) |
| `reset_user_password` | Admin | รีเซ็ตรหัสผ่านผู้ใช้และตั้งค่า `must_change_password = 1` *(หมายเหตุ: ยังไม่มีปุ่มเรียกใช้ในหน้า `SettingsPage.tsx`)* |

### 4.3 Master Data (`commands/master_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `list_companies` | Auth | ดึงรายชื่อบริษัทคู่ค้า (กรอง `active_only` ได้) |
| `upsert_company` | Auth | เพิ่มหรือแก้ไขบริษัทคู่ค้า (รหัสแปลงเป็นตัวพิมพ์ใหญ่และห้ามซ้ำ) |
| `list_products` | Auth | ดึงรายชื่อสินค้าพร้อมชื่อโกดังเริ่มต้น |
| `upsert_product` | Auth | เพิ่มหรือแก้ไขสินค้า |

### 4.4 Warehouse & Stock (`commands/warehouse_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `list_warehouses` | Auth | ดึงรายชื่อโกดังทั้งหมด |
| `upsert_warehouse` | Auth | เพิ่มหรือแก้ไขข้อมูลโกดัง |
| `get_warehouse_stock_summary` | Auth | สรุปยอดคงเหลือ (`SUM(quantity_kg)`) แยกตามโกดังและชื่อสินค้า |
| `list_stock_movements` | Auth | ดึงประวัติความเคลื่อนไหวสต็อก (จำกัด 1–2,000 รายการ) |
| `adjust_stock` | Auth | ปรับยอดสต็อก (`movement_type = 'adjust'`) |
| `transfer_stock` | Auth | โอนย้ายสินค้าระหว่าง 2 โกดัง (`transfer_out` + `transfer_in` ใน Transaction เดียว) |

### 4.5 Weigh Tickets & Payments (`commands/ticket_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `save_pending_ticket` | Auth | บันทึกรถชั่งเข้า (`status = 'pending_out'`) พร้อมรัน `ticket_no` และ `queue_code` |
| `complete_ticket` | Auth | ปิดบิลชั่งออก (อัปเดตบิลเดิมหรือสร้างใหม่), คำนวณยอดผ่าน `calculator.rs` และบันทึก `stock_movements` |
| `list_pending_tickets` | Auth | ดึงรายการรถรอชั่งออก (กรอง `buy`/`sell` ได้) |
| `list_tickets` | Auth | ค้นหาและกรองบิลตามวันที่, ประเภท, สถานะ, คำค้นหา (จำกัด 1–5,000 รายการ) |
| `get_ticket` | Auth | ดึงข้อมูลบิลตาม `ticket_id` *(หมายเหตุ: ยังไม่ได้เรียกใช้งานจากหน้า UI)* |
| `find_pending_by_code` | Auth | ค้นหารถค้างชั่งจากรหัสคิว (`"1"` → `"Q001"`), เลขที่เอกสาร หรือทะเบียนรถ |
| `find_completed_by_code` | Auth | ค้นหาบิลที่ชั่งสำเร็จแล้วจากเลขที่เอกสาร, รหัสคิว หรือทะเบียนรถ |
| `mark_ticket_paid` | Auth | บันทึกการจ่าย/รับเงิน (`cash` / `transfer` / `cheque`) เฉพาะบิล `completed` ที่ยังไม่จ่าย |
| `void_ticket` | Admin | ยกเลิกบิลพร้อมเหตุผล และบันทึก `void_reversal` คืนสต็อกหากบิลเคย `completed` |

### 4.6 Dashboard & Reports (`commands/report_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `get_dashboard_summary` | Auth | สรุปยอดซื้อ/ขายวันนี้และจำนวนรถรอชั่งออก |
| `get_report_summary` | Auth | สรุปยอดตามช่วงวันที่ แยกกลุ่ม `by_product`, `by_company`, `by_day` |

### 4.7 System, Backup & Files (`commands/system_cmd.rs`)
| Command | สิทธิ์ | หน้าที่ |
| :--- | :--- | :--- |
| `get_settings` | Public | อ่านค่าการตั้งค่าจาก `app_settings` พร้อม `data_dir` และ `backups_dir` |
| `update_settings` | Admin | อัปเดตข้อมูลโรงสี, Prefix เอกสาร, โหมดปัดเศษ, การพิมพ์ และชื่อผู้ลงนาม |
| `list_audit_logs` | Admin | ดึงประวัติ Audit Logs (1–1,000 รายการล่าสุด) |
| `list_error_logs` | Admin | ดึงประวัติ Error Logs (1–1,000 รายการล่าสุด) |
| `create_backup` | Admin | สำรองฐานข้อมูลทันทีด้วย SQLite Online Backup API |
| `list_backups` | Admin | แสดงรายการไฟล์ `.db` ในโฟลเดอร์ `backups/` |
| `restore_backup` | Admin | ตรวจความถูกต้องไฟล์สำรอง, สร้าง `therice_prerestore_*.db`, กู้คืนฐานข้อมูล และรัน migrations ซ้ำ |
| `read_scale_status` | Auth | อ่านสถานะจาก `ScaleProvider` *(Stub — ยังไม่ได้เชื่อมกับ UI)* |
| `save_export_file` | Auth | บันทึกไฟล์ `.pdf`/`.xlsx`/`.csv` ลงโฟลเดอร์ `exports/` (ตัด path traversal ด้วย `file_name()`) |
| `open_file_in_os` | Auth | เปิดไฟล์ `.pdf`/`.xlsx`/`.csv` ด้วยโปรแกรมเริ่มต้นของ Windows (`cmd /C start`) |
| `reset_system` | Admin + ยืนยันรหัสผ่าน | สร้าง `therice_prereset_*.db` แล้วล้างข้อมูลแบบ `transactions_only` หรือ `factory_reset` |


---

## 5. Cargo Workspace (Phase 1–2)

Backend แยกเป็น Cargo Workspace (`Cargo.toml` ที่ root):

| Crate | หน้าที่ |
| :--- | :--- |
| `crates/the-rice-core` | Logic ที่ไม่ผูก Tauri/SQLite: `calculator`, `milling`, `auth` (Argon2 + RBAC + `PERMISSIONS`), `models` (DTO), `validation`, `sync_rules` (State Machine และ Hybrid Conflict Policy) |
| `src-tauri` | แอป Desktop: SQLite, migrations, Tauri IPC commands, การเชื่อมต่อ RBAC กับฐานข้อมูล |
| `crates/the-rice-server` | ฝั่ง Cloud (Phase 3+): ปัจจุบันมี PostgreSQL schema (`migrations/0001_init.sql`) และชุดทดสอบ Migration |

ข้อผิดพลาดใน core ใช้ `CoreError` แล้วแปลงเป็น `AppError` ผ่าน `From<CoreError>` ทำให้ข้อความและรูปแบบ IPC เหมือนเดิม

รูปแบบเลขที่เอกสารและตาราง Sync ดูที่ [database-schema.md](./database-schema.md#6-ส่วนขยาย-sync-ready-phase-2)
