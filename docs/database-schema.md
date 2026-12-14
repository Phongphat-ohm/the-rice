# โครงสร้างฐานข้อมูล (Database Schema — v1.0)

ฐานข้อมูลฝั่ง Desktop ของ **The Rice v1.0** ใช้ **SQLite** (แบบ embedded ผ่าน `rusqlite` `0.32` feature `bundled`, `backup`) จัดเก็บที่ `%LOCALAPPDATA%\com.therice.app\db\therice.db` โดยนิยาม Schema และ Migration อยู่ใน `src-tauri/src/db/migrations.rs` และฝั่ง Cloud ใช้ **PostgreSQL 16+** (`crates/the-rice-server/migrations/`)

---

## 1. การตั้งค่าการเชื่อมต่อ SQLite (`db/mod.rs`)

ทุกครั้งที่เปิดการเชื่อมต่อ (`open_connection`) ระบบจะกำหนด PRAGMA ดังนี้:
- `PRAGMA journal_mode = WAL;` — รองรับการอ่านและทำ Online Backup ควบคู่กับการเขียน
- `PRAGMA foreign_keys = ON;` — บังคับใช้ Foreign Key constraints
- `PRAGMA synchronous = NORMAL;` — สมดุลระหว่างความปลอดภัยของข้อมูลกับความเร็วบน WAL
- `busy_timeout = 5 seconds` — รอ lock หากมี thread สำรองข้อมูลทำงานพร้อมกัน

---

## 2. แผนภาพความสัมพันธ์ (ER Overview)

```text
warehouses (id) ◄───────── products (default_warehouse_id)
     ▲                           ▲
     │ (warehouse_id)            │ (product_id)
     ├──────────────┐            │
     │              ▼            │
stock_movements   weigh_tickets ─┴──► companies (company_id)

ตารางอิสระ (ไม่มี FK):
- users
- doc_sequences
- queue_sequences
- app_settings
- audit_logs
- error_logs
```

---

## 3. รายละเอียดตารางหลักฝั่ง Desktop (SQLite)

### 3.1 `users`, `roles`, `role_permissions`, `user_permission_overrides` — บัญชีและสิทธิ์ (RBAC)
| คอลัมน์หลักใน `users` | ชนิดข้อมูล | ข้อกำหนด | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `id` | `INTEGER` | PK AUTOINCREMENT | รหัสผู้ใช้ |
| `username` | `TEXT` | NOT NULL UNIQUE | ชื่อผู้ใช้ (เก็บเป็นตัวพิมพ์เล็ก) |
| `password_hash` | `TEXT` | NOT NULL | รหัสผ่านที่เข้ารหัสด้วย Argon2id |
| `full_name` | `TEXT` | NOT NULL | ชื่อ-นามสกุลที่แสดงในระบบและเอกสาร |
| `role` | `TEXT` | NOT NULL | รหัสบทบาท (`super_admin`, `operator` หรือ custom role code) |
| `is_active` | `INTEGER` | DEFAULT `1` | สถานะใช้งาน (`1` เปิด, `0` ระงับ) |
| `must_change_password` | `INTEGER` | DEFAULT `0` | บังคับเปลี่ยนรหัสผ่านฝั่ง Backend ก่อนใช้งานคำสั่งอื่น |
| `created_at` | `TEXT` | NOT NULL | เวลาสร้าง (RFC3339) |

ตารางสิทธิ์เพิ่มเติม:
- `roles(id, code UNIQUE, name, description, is_system, created_at)` — บทบาทระบบ (`super_admin`, `operator`) และ Custom Roles
- `role_permissions(role_id, permission_key)` — สิทธิ์ที่ผูกกับแต่ละบทบาทตาม `the_rice_core::auth::PERMISSIONS`
- `user_permission_overrides(user_id, permission_key, effect)` — กำหนด `grant` หรือ `deny` รายบุคคลทับสิทธิ์จากบทบาท

### 3.2 `companies` — บริษัทคู่ค้า / เกษตรกร
| คอลัมน์ | ชนิดข้อมูล | ข้อกำหนด | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `id` | `INTEGER` | PK AUTOINCREMENT | รหัสอ้างอิง |
| `code` | `TEXT` | NOT NULL UNIQUE | รหัสบริษัท (ตัวพิมพ์ใหญ่) |
| `name` | `TEXT` | NOT NULL | ชื่อบริษัท/คู่ค้า |
| `phone`, `address`, `tax_id` | `TEXT` | DEFAULT `''` | ข้อมูลติดต่อและเลขผู้เสียภาษี |
| `company_type` | `TEXT` | CHECK (`supplier`, `buyer`, `both`) | ประเภทคู่ค้า |
| `is_active` | `INTEGER` | DEFAULT `1` | สถานะใช้งาน |
| `created_at` | `TEXT` | NOT NULL | เวลาสร้าง (RFC3339) |

### 3.3 `warehouses` — โกดัง / คลังสินค้า
| คอลัมน์ | ชนิดข้อมูล | ข้อกำหนด | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `id` | `INTEGER` | PK AUTOINCREMENT | รหัสโกดัง |
| `code` | `TEXT` | NOT NULL UNIQUE | รหัสโกดัง (เช่น `WH01`) |
| `name` | `TEXT` | NOT NULL | ชื่อโกดัง |
| `location` | `TEXT` | DEFAULT `''` | ที่ตั้ง |
| `capacity_tons` | `REAL` | DEFAULT `0` | ความจุ (ตัน) |
| `warehouse_kind` | `TEXT` | DEFAULT `'mill'` CHECK (`mill`, `custody`) | ประเภทคลัง (`mill` = สต๊อกโรงสี, `custody` = สต๊อกฝากสีของลูกค้า) |
| `is_active` | `INTEGER` | DEFAULT `1` | สถานะใช้งาน |
| `created_at` | `TEXT` | NOT NULL | เวลาสร้าง |

### 3.4 `products` — รายการสินค้า
| คอลัมน์ | ชนิดข้อมูล | ข้อกำหนด | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `id` | `INTEGER` | PK AUTOINCREMENT | รหัสสินค้า |
| `code` | `TEXT` | NOT NULL UNIQUE | รหัสสินค้า (เช่น `P001`) |
| `name` | `TEXT` | NOT NULL | ชื่อสินค้า |
| `category` | `TEXT` | CHECK (`paddy`, `milled_rice`, `broken_rice`, `bran`, `husk`, `other`) | หมวดหมู่ |
| `default_price` | `REAL` | DEFAULT `0` | ราคาเริ่มต้น |
| `default_price_unit` | `TEXT` | CHECK (`kg`, `ton`) | หน่วยราคาเริ่มต้น |
| `default_warehouse_id` | `INTEGER` | FK → `warehouses(id)` | โกดังเริ่มต้น |
| `is_active` | `INTEGER` | DEFAULT `1` | สถานะใช้งาน |
| `created_at` | `TEXT` | NOT NULL | เวลาสร้าง |

### 3.5 `weigh_tickets` — ใบชั่งน้ำหนักและบิลซื้อขาย
เก็บทั้ง Foreign Key (`company_id`, `product_id`, `warehouse_id`) และ **Snapshot Columns** (`company_name_snapshot`, `product_name_snapshot`, `product_category_snapshot`, `warehouse_name_snapshot`) เพื่อรักษาชื่อเดิมในประวัติเอกสารแม้มีการแก้ไขข้อมูลหลักในภายหลัง

- **คอลัมน์ระบุตัวตนและสถานะ**: `id`, `ticket_no` (UNIQUE), `queue_code`, `transaction_type` (`buy`/`sell`), `status` (`pending_out`/`completed`/`voided`), `license_plate`
- **เวลา**: `time_in`, `time_out`, `created_at`, `updated_at`
- **เงื่อนไขและผลคำนวณ**: `weight_deduct_value`, `weight_deduct_mode` (`percent`/`kg`), `unit_price`, `price_unit` (`kg`/`ton`), `money_deduct_value`, `money_deduct_mode` (`flat`/`per_ton`), `weight_in`, `weight_out`, `net_weight`, `weight_deduct_amount`, `remaining_weight`, `gross_amount`, `money_deduct_amount`, `net_amount`, `remarks`
- **การเงิน**: `payment_status` (`unpaid`/`paid`), `payment_method` (`''`/`cash`/`transfer`/`cheque`), `payment_reference`, `paid_at`, `paid_by`
- **การยกเลิก**: `void_reason`, `voided_by`, `voided_at`
- **ผู้บันทึก**: `created_by`

### 3.6 `stock_movements` — บัญชีความเคลื่อนไหวสต็อก (Append-Only Ledger)
| คอลัมน์ | ชนิดข้อมูล | ข้อกำหนด | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `id` | `INTEGER` | PK AUTOINCREMENT | รหัสรายการ |
| `warehouse_id` | `INTEGER` | NOT NULL FK → `warehouses(id)` | โกดัง |
| `warehouse_name_snapshot` | `TEXT` | NOT NULL | ชื่อโกดัง ณ เวลาบันทึก |
| `product_id` | `INTEGER` | FK → `products(id)` | สินค้า |
| `product_name_snapshot` | `TEXT` | NOT NULL | ชื่อสินค้า ณ เวลาบันทึก (การจัดกลุ่มยอดคงเหลือใช้ `COALESCE(product_id, product_name_snapshot)`) |
| `product_category_snapshot` | `TEXT` | DEFAULT `'paddy'` | หมวดหมู่สินค้า |
| `movement_type` | `TEXT` | CHECK (`in`, `out`, `adjust`, `transfer_in`, `transfer_out`, `void_reversal`) | ประเภทความเคลื่อนไหว |
| `quantity_kg` | `REAL` | NOT NULL | จำนวน กก. (ค่าบวก = เพิ่ม, ค่าลบ = ลด) |
| `reference_no` | `TEXT` | DEFAULT `''` | เลขที่บิล (`BUY-...`/`SELL-...`) หรือ `ADJ-...`/`TRF-...` |
| `note`, `created_by`, `created_at` | `TEXT` | NOT NULL | หมายเหตุ ผู้ทำรายการ และเวลา |

### 3.7 `doc_sequences` & `queue_sequences` — ตัวรันเลขที่เอกสารและบัตรคิว
- `doc_sequences(transaction_type, year_month, last_seq)`: Primary Key `(transaction_type, year_month)` รันเลขแบบ Atomic เช่น `BUY-256912-0001` (ปี พ.ศ. = ค.ศ. + 543)
- `queue_sequences(queue_date, last_seq)`: Primary Key `queue_date` (`YYYY-MM-DD`) รันเลขคิวรายวัน `Q001`, `Q002`, ...

### 3.8 `milling_batches` & `milling_revisions` — ระบบสีข้าว
- `milling_batches`: เก็บข้อมูลชุดสีข้าว (เลขชุด `MILL-...` หรือ `MILL-S1-...`, โกดัง/สินค้าข้าวเปลือกตั้งต้น, น้ำหนักเข้า, ผลผลิตแยกตามชนิดสินค้า, เปอร์เซ็นต์ผลผลิต/สูญเสีย, สถานะ `in_progress`/`completed`/`voided`)
- `milling_revisions`: เก็บประวัติการแก้ไขชุดสีข้าวที่ปิดแล้วพร้อมเหตุผลและส่วนต่างสต็อก

### 3.9 `app_settings`, `audit_logs`, `error_logs`
- `app_settings(key PK, value)`: เก็บค่าคอนฟิกทั้งหมดของโรงสีและการพิมพ์แบบ Key-Value
- `audit_logs(id, user_id, username, action, entity_type, entity_id, before_json, after_json, created_at)`: บันทึกประวัติการแก้ไขและเข้า/ออกระบบ
- `error_logs(id, operation, username, error_message, context, created_at)`: บันทึกข้อผิดพลาดจาก Transaction ที่ Rollback

---

## 4. Indexes ที่สร้างไว้

- `idx_tickets_status` บน `weigh_tickets(status)`
- `idx_tickets_type_date` บน `weigh_tickets(transaction_type, created_at)`
- `idx_tickets_plate` บน `weigh_tickets(license_plate)`
- `idx_tickets_queue_code` บน `weigh_tickets(queue_code)`
- `idx_stock_wh_prod` บน `stock_movements(warehouse_id, product_name_snapshot)`
- `idx_audit_created` บน `audit_logs(created_at DESC)`
- `idx_error_logs_created` บน `error_logs(created_at DESC)`

---

## 5. แนวทางการทำ Migration

`migrations.rs::run_migrations` ทำงานแบบ **Idempotent และ Non-destructive**:
1. สร้างตารางและ Index ด้วย `CREATE TABLE IF NOT EXISTS` / `CREATE INDEX IF NOT EXISTS`
2. ตรวจสอบคอลัมน์เดิมผ่าน `PRAGMA table_info(...)` แล้วรัน `ALTER TABLE ... ADD COLUMN` เฉพาะคอลัมน์ที่ยังไม่มี เพื่อให้สามารถเปิดหรือกู้คืนไฟล์สำรอง `.db` จากเวอร์ชันเก่ากว่าได้โดยไม่เสียข้อมูล


---

## 6. ส่วนขยาย Sync-Ready (Phase 2)

ทุก migration เป็นแบบ Additive และรันซ้ำได้ ฐานข้อมูลเดิมเปิดได้โดยข้อมูลไม่หาย

### 6.1 คอลัมน์ Sync Metadata (11 ตาราง)
ตาราง `users`, `companies`, `warehouses`, `products`, `weigh_tickets`, `stock_movements`, `audit_logs`, `milling_batches`, `milling_revisions`, `roles`, `app_settings` มีคอลัมน์เพิ่ม:

| คอลัมน์ | คำอธิบาย |
| :--- | :--- |
| `uuid` | UUIDv7 (UNIQUE) แถวเดิมถูก Backfill ตามลำดับ `rowid` แถวใหม่ได้จาก Trigger `trg_<table>_uuid_default` |
| `mill_id` | รหัสโรงสี (ว่างเมื่อทำงานแบบ Offline ล้วน) |
| `version` | เลขเวอร์ชันของแถว (เริ่มที่ 1) |
| `updated_at` | เวลาแก้ไขล่าสุด (แถวเดิมคัดลอกจาก `created_at`) ใช้ตัดสิน Last-Write-Wins |
| `deleted_at` | เวลาลบแบบ Soft delete |
| `synced_at` | เวลาที่ส่งขึ้น Cloud สำเร็จ |
| `origin_device_id` | เครื่องที่สร้างข้อมูล |

### 6.2 ตารางสำหรับ Sync
- `device_config` — แถวเดียว (`id = 1`): `mode` (`offline`/`online`), `server_url`, `mill_id`, `station_code`, `device_id`, `access_token`, `refresh_token`, `last_pulled_cursor`
- `sync_outbox` — เหตุการณ์รอส่งขึ้น Cloud (`event_id` UNIQUE, `operation`: `insert`/`update`/`delete`, `payload_json`, `retry_count`, `pushed_at`) มี Partial Index `idx_sync_outbox_pending` เฉพาะรายการที่ยังไม่ส่ง
- `sync_conflicts` — รายการขัดแย้งรอผู้ดูแลตัดสิน (`status`: `pending`/`resolved`/`dismissed`)
- `station_sequences` — ตัวนับเลขแยกตามสถานี `(station_code, seq_kind, period)` โดย `seq_kind` เป็น `buy`/`sell`/`mill`/`queue`

### 6.3 รูปแบบเลขที่เอกสาร
| โหมด | เลขที่บิล | บัตรคิว | ตัวนับ |
| :--- | :--- | :--- | :--- |
| Offline (ค่าเริ่มต้น) | `BUY-256912-0001` | `Q001` | `doc_sequences`, `queue_sequences` |
| Online + Station Code | `BUY-S1-256912-0001` | `S1-Q001` | `station_sequences` |

การค้นหาคิวรองรับ `1`, `Q001` และ `S1-Q001` ตัวนับเดิมไม่ถูกแตะเมื่อสลับโหมด และ `reset_system` ล้าง `station_sequences`, `sync_outbox`, `sync_conflicts` (และ `device_config` เมื่อ Factory Reset)

### 6.4 PostgreSQL (`crates/the-rice-server/migrations/`)
- `0001_init.sql` (Phase 2): Schema ฝั่ง Cloud ใช้ `UUID` เป็นคีย์หลักและมี `mill_id` ในทุกตารางธุรกิจ น้ำหนักและเงินใช้ `NUMERIC` ตารางเพิ่มเติม: `mills`, `devices` (`UNIQUE (mill_id, station_code)`), `refresh_tokens`, `sync_events` (`seq BIGSERIAL` เป็น Cursor สำหรับ Pull), `sync_conflicts`
- `0002_phase3_server_support.sql` (Phase 3): Additive migration เพิ่มตาราง `user_permission_overrides` (RBAC grant/deny ต่อผู้ใช้ตรงกับ Desktop), คอลัมน์ `app_settings.auto_open_queue_slip`, คอลัมน์ `refresh_tokens.family_id` (สำหรับตรวจ Refresh Token Reuse Detection) และ `uq_sync_conflicts_mill_event` (`UNIQUE (mill_id, event_id)`)
- `0003_custom_milling.sql`: เพิ่มคอลัมน์ `warehouses.warehouse_kind` (`mill`/`custody`) และ 7 ตารางระบบฝากสีข้าว (`custom_milling_customers`, `custom_milling_orders`, `custom_milling_bags`, `custom_milling_runs`, `custom_milling_run_orders`, `custom_milling_byproducts`, `custom_milling_pickups`) พร้อม Indexes
- `0004_unified_milling_run_link.sql`: เพิ่มคอลัมน์ `milling_batches.run_id` อ้างอิง `custom_milling_runs(id)` พร้อม Index เพื่อให้รอบสีข้าวหน้าเครื่องรองรับทั้งสต๊อกโรงสีและถุงฝากสีลูกค้าในรอบเดียวกันได้
- ทดสอบ Migration และ API Integration บน PostgreSQL ได้ด้วย `pnpm test:server` (หรือ `cargo test -p the-rice-server -- --include-ignored`)

---

## 7. ตารางระบบฝากสีข้าว (Custom Rice Milling)

เพิ่มใน PostgreSQL migration `crates/the-rice-server/migrations/0003_custom_milling.sql` และ SQLite additive migration `src-tauri/src/db/migrations.rs` โดยแยกสต๊อกของโรงสี (`warehouse_kind = 'mill'`) ออกจากคลังฝากสีของลูกค้า (`warehouse_kind = 'custody'`, auto-seed คลัง `CUSTODY`):

| ตาราง | หน้าที่หลัก |
| :--- | :--- |
| `warehouses.warehouse_kind` | คอลัมน์จำแนกประเภทคลัง (`'mill'` = สต๊อกโรงสี, `'custody'` = สต๊อกฝากสีของลูกค้า) |
| `custom_milling_customers` | ทะเบียนลูกค้าฝากสีข้าว (ชื่อ, เบอร์โทร, ที่อยู่, หมายเหตุ) สำหรับค้นหา Auto-fill |
| `custom_milling_orders` | ใบรับฝากสีข้าว (`order_no`, `queue_code`, `public_token`, พันธุ์ข้าว, จำนวนถุง, นน.ข้าวเปลือกไม่บังคับ, ข้าวสารที่ได้, ยอดรับคืน, ค่าบริการ, สถานะ) |
| `custom_milling_bags` | Tag แยกรายถุง (`01/N..N/N`, `bag_tag_code`, `status`, `run_id`, `scanned_at`, `scanned_by`) ป้องกันการสแกนถุงซ้ำ |
| `custom_milling_runs` | รอบการสีข้าวฝากสี (`run_no`, `status`, ยอดรวมใบฝาก/ถุง/ข้าวเปลือก/ข้าวสาร/ผลพลอยได้) |
| `custom_milling_run_orders` | ความเชื่อมโยงระหว่างรอบสีกับใบฝากสีแต่ละใบ (`scanned_bags`, `milled_rice_kg`, `completed_at`) |
| `custom_milling_byproducts` | บันทึกผลผลิตเพิ่มเติมเมื่อปิดรอบ (`fine_bran`, `coarse_bran`, `broken_rice`, `husk`, `other`, `belongs_to_mill`, คลังโรงสีปลายทาง) |
| `custom_milling_pickups` | ประวัติการส่งมอบข้าวสารคืนลูกค้า (รองรับรับบางส่วน/รับครบ, ผู้รับ, การชำระค่าบริการ) |
