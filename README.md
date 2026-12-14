# The Rice v1.0 — โปรแกรมบริหารจัดการโรงสีข้าว & ระบบฝากสีข้าว (Hybrid Desktop + Cloud Sync & Web View)

**The Rice** เป็นแอปพลิเคชันบริหารจัดการโรงสีข้าวแบบครบวงจรที่ทำงานได้ทั้งแบบ **Offline-First บนเดสก์ท็อป** และ **Hybrid Cloud Sync + Web View** พัฒนาด้วย **Tauri v2 (Rust + SQLite)**, **Cloud API Server (Rust Axum + PostgreSQL)** และ **React 19 + TypeScript + Tailwind CSS** (แชร์ Business Logic ผ่าน `the-rice-core`)

---

## ความสามารถหลักของระบบ

### 1. ตั้งค่าเริ่มต้นครั้งแรก (First-Run Setup Wizard)
- เมื่อเปิดใช้งานครั้งแรก ระบบจะให้เลือกโหมดการทำงานก่อนระหว่าง **โหมดออฟไลน์ (Offline)** หรือ **โหมดออนไลน์ (Online Sync)**
- **โหมดออฟไลน์**: กรอกข้อมูลโรงสี สร้างบัญชีผู้ดูแลระบบ (`super_admin`) ใหม่ด้วยตนเองโดยไม่มีการฝังรหัสผ่านเริ่มต้น ตั้งค่าเลขที่เอกสาร/การพิมพ์/โกดังแรก และเลือกสร้างชุดสินค้าตัวอย่างได้
- **โหมดออนไลน์**: กรอก `Server URL`, รหัสสถานี (`Station Code`) และบัญชีผู้ดูแลระบบบนเซิร์ฟเวอร์ ระบบจะดึงการตั้งค่าโรงสีและข้อมูลทั้งหมดจากเซิร์ฟเวอร์มาให้พร้อมใช้งานทันทีโดยไม่ต้องกรอกซ้ำ

### 2. งานชั่งน้ำหนักและซื้อขาย (รับซื้อเข้า BUY / ขายออก SELL)
- **กระบวนการชั่ง 2 ขั้นตอน**:
  1. **ชั่งเข้า (Weigh-In)**: บันทึกทะเบียนรถ คู่ค้า สินค้า โกดัง และน้ำหนักเข้า พร้อมออก **รหัสคิวรายวัน** (`Q001`, `Q002`, ...) และพิมพ์บัตรคิว
  2. **ชั่งออก (Weigh-Out)**: บันทึกน้ำหนักออก คำนวณน้ำหนักสุทธิและยอดเงิน ปิดบิลพร้อมรันเลขที่เอกสารอัตโนมัติตามปี พ.ศ.-เดือน (เช่น `BUY-256912-0001`, `SELL-256912-0001`)
- **ระบบคำนวณอัตโนมัติ (ฝั่ง Rust)**:
  - รองรับการหักน้ำหนักทั้งแบบ **เปอร์เซ็นต์ (`%`)** และ **กิโลกรัม (`กก.`)**
  - รองรับการตั้งราคาต่อ **กิโลกรัม (`กก.`)** หรือต่อ **ตัน (`ตัน`)**
  - รองรับการหักเงินแบบ **ยอดเหมา (`บาท`)** หรือ **ต่อตัน (`บาท/ตัน`)**
  - เลือกโหมดปัดเศษยอดสุทธิได้ระหว่าง **ทศนิยม 2 ตำแหน่ง** หรือ **ปัดเป็นบาทเต็ม**
- **การยกเลิกบิล (Void)**: ยกเลิกเอกสารพร้อมระบุเหตุผล และบันทึกการคืนยอดสต็อกอัตโนมัติ (`void_reversal`)
- **โครงสร้างรองรับเครื่องชั่งดิจิทัล**: มี `ScaleProvider` trait ฝั่ง Rust เพื่อรองรับการเชื่อมต่อหัวอ่านน้ำหนักผ่าน RS-232 / USB-to-Serial ในอนาคต (ปัจจุบันใช้โหมดกรอกน้ำหนัก `ManualScaleProvider`)

### 3. ระบบการเงิน (จ่ายเงิน / รับเงิน)
- ติดตามสถานะการชำระเงินของบิลซื้อ-ขาย (`unpaid` / `paid`)
- บันทึกการจ่ายเงินหรือรับเงิน รองรับวิธีชำระเงินแบบ **เงินสด**, **โอนเงิน**, และ **เช็ค** พร้อมเลขอ้างอิง

### 4. การพิมพ์เอกสาร PDF (รองรับภาษาไทยสมบูรณ์)
- **บัตรคิวรถชั่งเข้า (Queue Slip)**: รองรับเครื่องพิมพ์ใบเสร็จความร้อนขนาด **58mm** และ **80mm** พร้อม QR Code
- **ใบชั่งน้ำหนัก / ใบเสร็จ (Receipt PDF)**: รองรับขนาดกระดาษ **A5 แนวนอน**, **A4 ครึ่งแผ่น (ต้นฉบับ/สำเนา)** และ **A4 เต็มแผ่น** พร้อมตราประทับ "จ่ายเงินแล้ว / รับเงินแล้ว" อัตโนมัติ และตั้งค่าชื่อผู้ลงนามได้

### 5. ระบบสีข้าว (Milling Batches) และคลังสินค้า / โกดัง (Warehouse & Stock)
- **ระบบสีข้าว (Milling)**: บันทึกชุดการสีข้าวแบบ 2 ขั้นตอน (เริ่มสี → ปิดชุด/แก้ไข) คำนวณเปอร์เซ็นต์ผลผลิต (`yield`) และยอดสูญเสีย (`loss`) ฝั่ง Rust (`the-rice-core`), ตัดสต็อกข้าวเปลือกและรับเข้าข้าวสาร/ปลายข้าว/รำ/แกลบอัตโนมัติ พร้อมประวัติ Revision และยกเลิกคืนสต็อก (`void_reversal`)
- จัดการหลายโกดังพร้อมกำหนดความจุ (ตัน) และดูสรุปยอดคงเหลือจัดกลุ่มด้วย `product_id` แยกตามโกดังและสินค้า
- บันทึกความเคลื่อนไหวสต็อกอัตโนมัติจากบิลรับซื้อ-ขายออกและการสีข้าว (`in`, `out`, `void_reversal`)
- รองรับการ **ปรับยอดสต็อก (`adjust`)** และการ **โอนย้ายสินค้าระหว่างโกดัง (`transfer_in` / `transfer_out`)**

### 6. รายงาน กราฟ และการส่งออกข้อมูล
- หน้าภาพรวมวันนี้ (Dashboard) แสดงยอดรับซื้อ ยอดขายออก และจำนวนรถที่รอชั่งออก
- รายงานสรุปตามช่วงวันที่ แยกมุมมองตาม **สินค้า**, **บริษัทคู่ค้า**, และ **รายวัน** พร้อมกราฟแสดงผล
- ส่งออกข้อมูลเป็นไฟล์ **Excel (`.xlsx`)** และ **CSV (`.csv`)**

### 7. ข้อมูลหลัก (Master Data)
- จัดการ **บริษัทคู่ค้า** (ผู้ขาย / ผู้ซื้อ / ทั้งสองอย่าง)
- จัดการ **สินค้า** ครอบคลุมหมวดหมู่ ข้าวเปลือก (`paddy`), ข้าวสาร (`milled_rice`), ปลายข้าว (`broken_rice`), รำ (`bran`), แกลบ (`husk`), และอื่นๆ (`other`) พร้อมกำหนดราคาและโกดังเริ่มต้น

### 8. ความปลอดภัย การสำรองข้อมูล และบันทึกตรวจสอบ
- **Authentication & RBAC**: เข้ารหัสรหัสผ่านด้วย **Argon2id** พร้อมระบบสิทธิ์แบบ **Permission-Based RBAC** (`super_admin`, `operator`, custom roles และ user overrides) ทั้งฝั่ง Desktop และ Cloud
- **Audit Logs & Error Logs**: บันทึกประวัติการเปลี่ยนแปลงข้อมูลสำคัญในตาราง `audit_logs` และบันทึกข้อผิดพลาดทั้งในฐานข้อมูล (`error_logs`) และไฟล์ `logs/error.log`
- **ฐานข้อมูล SQLite (WAL Mode)**: ใช้ Transaction แบบ `IMMEDIATE` พร้อม Rollback อัตโนมัติเมื่อเกิดข้อผิดพลาด
- **สำรองและกู้คืนข้อมูล**: สำรองฐานข้อมูลอัตโนมัติวันละ 1 ครั้งด้วย SQLite Online Backup API พร้อมสั่งสำรอง กู้คืน (โหมด Offline) หรือ **Re-sync จาก Cloud** (โหมด Online เพื่อป้องกันไฟล์เก่าทับฐานข้อมูลกลาง)

### 9. โหมด Online Cloud Sync และ Web View (Phase 1–7)
- **Hybrid Offline-First Sync**: เครื่องชั่งแต่ละเครื่อง (`S1`, `S2`, ...) ชั่งน้ำหนักแบบออฟไลน์ได้ด้วยเลขเอกสาร/คิวแยกสถานี (`BUY-S1-256912-0001`, `S1-Q001`) และ UUIDv7 เมื่อต่อเน็ตจะ Push จาก Transactional Outbox ขึ้น Cloud ทันที รับสัญญาณ Pull แบบ Real-Time ผ่าน **SSE** พร้อม Fallback Polling ทุก 30 วินาที
- **Conflict Resolution Queue**: ตรวจจับความขัดแย้งอัตโนมัติ (เช่น บิลที่ชำระเงินแล้วเทียบกับการยกเลิกพร้อมกัน) และให้ผู้ดูแลตัดสินใจผ่านหน้า Conflict Queue
- **Legacy Offline-to-Online Migration Wizard**: ตรวจสอบความสมบูรณ์ของ `therice.db` เดิม อัปโหลดแบบ Idempotent Chunk และเทียบยอด Parity 100% ก่อนสลับเป็นโหมด Online
- **Web View (Browser)**: เปิดดู Dashboard, รายงาน, Export Excel/CSV และพรีวิวใบเสร็จ PDF ภาษาไทยบนคอมพิวเตอร์/มือถือผ่าน `HttpApiTransport` (โหมด Read-Only เป็นค่าเริ่มต้น และรองรับเปิดโหมดจัดการข้อมูลผ่าน `WEB_WRITE_ENABLED`)

### 10. ระบบรับฝากสีข้าว (Custom Rice Milling)
- **รับฝากสีข้าว & จัดการคิว (`รับฝากสีข้าว (คิว/QR)`)**: เปิด Modal รับฝาก (`F2`) พร้อมค้นหาลูกค้าเดิม Auto-fill, เลือกพันธุ์ข้าว, จำนวนถุง, น้ำหนักข้าวเปลือก (ไม่บังคับ), โหมดค่าบริการ (`สีฟรีเก็บผลพลอยได้` / `คิดค่าสีเป็นเงิน`) และพิมพ์ **ใบรับฝากพร้อม QR** + **Tag แยกรายถุง** รองรับ **Thermal 58mm / 80mm และกระดาษปกติ A5**
- **หน้าเครื่องสีข้าว (รวมใน `สีข้าว / โรงสี`)**: สลับโหมดเป็น `สีข้าวฝากสีลูกค้า (สแกน Tag)` เปิดรอบสี (`F2`), สแกน Tag ถุงข้าวด้วยเครื่องอ่าน USB ต่อเนื่อง (`F3` + เสียงเตือนซ้ำ/ข้ามพันธุ์), จบใบฝากรายใบกรอกแค่ข้าวสาร (`Enter` คำนวณ `% Yield` อัตโนมัติ) และปิดรอบสีบันทึกผลพลอยได้ (`รำละเอียด`, `รำหยาบ`, `ปลายข้าว`, `แกลบ`) เข้า **คลังโรงสี (`mill`)** อัตโนมัติ โดยแยกสต๊อกฝากสีของลูกค้า (`custody`) ออกจากสต๊อกโรงสี 100%
- **ส่งมอบข้าวสารคืน & Public QR Status**: พนักงานยิง USB Scanner หรือพิมพ์เลขคิวเพื่อส่งมอบครบ/บางส่วนและรับชำระค่าสี ส่วนลูกค้าสแกน QR บนใบฝากเข้าหน้า `/q/<token>` หรือ `/status/<token>` โดยไม่ต้องล็อกอิน (ซ่อนเบอร์โทรตาม PDPA + IP Rate Limit)
- **รายงานระบบฝากสีข้าว (รวมใน `รายงานกราฟ & Excel`)**: สรุป KPI, กราฟรายวัน & สัดส่วนผลพลอยได้, คิวคงค้าง, ประสิทธิภาพรอบสี พร้อมส่งออก **PDF (ภาษาไทย)**, **Excel (`.xlsx`)** และ **CSV**

---

## คีย์ลัดการใช้งาน (Keyboard Shortcuts)

| คีย์ลัด | การทำงาน |
| :--- | :--- |
| `Alt + 1` | ภาพรวมวันนี้ (Dashboard) |
| `Alt + 2` | รับซื้อเข้า (BUY) |
| `Alt + 3` | ขายออก (SELL) |
| `Alt + 4` | การเงิน (จ่าย/รับเงิน) |
| `Alt + 5` | สีข้าว / โรงสี (Milling) |
| `Alt + 6` | คลังสินค้า / โกดัง (Warehouse) |
| `Alt + 7` | จัดการสินค้า (Products) |
| `Alt + 8` | จัดการคู่ค้า / บริษัท (Companies) |
| `Alt + 9` | รายงานกราฟ & Excel (Reports) |
| `Alt + 0` | ตั้งค่า & ความปลอดภัย (Settings) |
| `F2` / `Ctrl + N` | เปิดหน้าต่างชั่งเข้า (Weigh-In) |
| `F3` / `Ctrl + K` | ค้นหา/สแกนรหัสคิวหรือเลขที่บิล |
| `F11` | สลับโหมดเต็มหน้าจอ |

---

## เทคโนโลยีที่ใช้ (Tech Stack)

| ส่วนประกอบ | เทคโนโลยี |
| :--- | :--- |
| **Desktop Framework** | Tauri v2 (`tauri`, `tauri-plugin-dialog`, Windows NSIS Installer) |
| **Shared Core** | Rust Cargo Workspace (`crates/the-rice-core`: calculator, milling, Argon2id + RBAC, sync_rules) |
| **Desktop Backend** | Rust (Edition 2021), `rusqlite` (bundled SQLite WAL + Online Backup), `reqwest`, Tokio Sync Worker |
| **Cloud API Server** | Rust Axum 0.8, SQLx (PostgreSQL 16+), Tower-HTTP (CORS/Security Headers/Gzip), JWT + Refresh Rotation, Real-Time SSE |
| **Frontend (Desktop & Web)** | React 19, TypeScript 5.8, Vite 6, Tailwind CSS v4, Transport Adapter (`TauriIpc` / `HttpApi`) |
| **UI / Charts / Docs** | `lucide-react`, `recharts`, `sweetalert2`, `pdfmake`, `xlsx`, `@fontsource/ibm-plex-sans-thai` |
| **Deployment & CI/CD** | Multi-stage `Dockerfile` (`rust:1-slim-bookworm` + `debian:bookworm-slim`), `railway.toml`, Cloudflare Pages (`_headers`/`_redirects`), GitHub Actions CI |

---

## โครงสร้างโปรเจกต์

```text
the-rice/
├── Cargo.toml                  # Root Cargo Workspace (core, server, src-tauri)
├── Dockerfile                  # Multi-stage Rust release build สำหรับ Cloud API Server
├── Dockerfile.web              # Multi-stage Web UI + Nginx Reverse Proxy
├── docker-compose.yml          # Docker Compose Stack (API + Web + Optional Postgres/Caddy)
├── deploy/                     # คอนฟิก Nginx, Caddy template และ Compose overlays
├── scripts/                    # Interactive Docker Host CLI (`pnpm host`)
├── railway.toml                # คอนฟิก Deploy บน Railway (healthcheck /health)
├── .github/workflows/ci.yml    # GitHub Actions CI (Frontend, Rust/PG, Tauri, Docker)
├── public/                     # Static assets + _headers (CSP/Security) + _redirects
├── src/                        # Frontend (React 19 + TypeScript — แชร์ทั้ง Desktop & Web View)
│   ├── components/             # คอมโพเนนต์กลาง (TitleBar, SyncStatusBar, DataTable, Modal, PDF)
│   ├── lib/                    # Transport Adapter (Tauri/HTTP), calculator, pdfmake ภาษาไทย
│   ├── pages/                  # หน้าจอหลัก (SetupWizard, Login, Dashboard, Trade, Payments, Warehouse, Reports, MasterData, Settings)
│   └── types/                  # TypeScript interfaces & types (models.ts)
├── crates/
│   ├── the-rice-core/          # Shared Rust Business Logic (calculator, milling, auth/RBAC, sync_rules)
│   └── the-rice-server/        # Cloud Sync & REST API Server (Axum + PostgreSQL + SSE + Tests)
└── src-tauri/                  # Desktop Backend (Tauri v2 + SQLite + Outbox + Background Sync Worker)
```

---

## ข้อกำหนดเบื้องต้นสำหรับการพัฒนา

- [Node.js](https://nodejs.org/) (แนะนำ LTS) และ [pnpm](https://pnpm.io/)
- [Rust Toolchain](https://www.rust-lang.org/tools/install) (`rustc`, `cargo`)
- **Windows**: Microsoft C++ Build Tools และ WebView2 Runtime (ติดตั้งมาพร้อม Windows 10/11 อยู่แล้ว)

---

## วิธีติดตั้งและรันโปรเจกต์

1. **ติดตั้ง Dependencies ฝั่ง Frontend**
   ```powershell
   pnpm install
   ```

2. **เปิดใช้งานในโหมดพัฒนา (Tauri Dev)**
   ```powershell
   pnpm tauri dev
   ```

3. **สร้างไฟล์ติดตั้ง (Production Build — Windows NSIS Installer `.exe`)**
   ```powershell
   pnpm build:installer   # สร้าง target/release/bundle/nsis/The Rice_1.0.0_x64-setup.exe
   # หรือทุก target:
   pnpm tauri build
   ```

4. **Host Server & Web View บน Docker แบบ One-Stop Service (แนะนำ)**
   ```bash
   # เครื่องเปล่า Linux VPS (คำสั่งเดียวติดตั้ง Docker/Node/pnpm และเปิดเมนู):
   curl -fsSL https://raw.githubusercontent.com/Phongphat-ohm/the-rice/main/deploy/install.sh | bash

   # เครื่องเปล่า Windows (PowerShell):
   irm https://raw.githubusercontent.com/Phongphat-ohm/the-rice/main/deploy/install.ps1 | iex

   # หรือรันจากในโฟลเดอร์โปรเจกต์โดยตรง:
   pnpm host
   ```
   ดูรายละเอียดครบทุกวิธี (GHCR Pre-built, DNS Auto-Check + Caddy HTTPS, Cloudflare Tunnel, Auto Daily Backup) ที่ [docs/hosting-guide.md](./docs/hosting-guide.md)

5. **รัน Cloud API Server (โหมดพัฒนา / Production)**
   ```powershell
   pnpm api:dev   # เปิด Embedded PostgreSQL อัตโนมัติเมื่อไม่ได้ตั้ง DATABASE_URL
   pnpm api       # เชื่อมต่อ PostgreSQL ตามค่าใน .env
   ```

6. **Build Web View (`dist-web/`) สำหรับ Static Hosting**
   ```powershell
   pnpm build:web
   ```

7. **รันชุดทดสอบทั้งหมด (Workspace + PostgreSQL Integration + Multi-Device Sync Simulation)**
   ```powershell
   pnpm test          # Unit tests ทั้ง Workspace
   pnpm test:server   # PostgreSQL migrations, API integration และ Multi-Device Sync Simulation
   pnpm test:all      # รันชุดทดสอบทั้งหมดในคำสั่งเดียว
   ```

8. **ตรวจสอบ TypeScript และ Build เฉพาะฝั่ง Frontend (Desktop)**
   ```powershell
   pnpm build
   ```

---

## ตำแหน่งจัดเก็บไฟล์ข้อมูล (Windows AppData)

ข้อมูลทั้งหมดของแอปจะถูกจัดเก็บไว้ภายใต้ `%LOCALAPPDATA%\com.therice.app\` ดังนี้:

- **ฐานข้อมูลหลัก**: `%LOCALAPPDATA%\com.therice.app\db\therice.db`
- **ไฟล์สำรองอัตโนมัติและสำรองด้วยตนเอง**: `%LOCALAPPDATA%\com.therice.app\backups\`
- **ไฟล์รายงานที่ Export (`.xlsx`, `.csv`)**: `%LOCALAPPDATA%\com.therice.app\exports\`
- **ไฟล์บันทึกข้อผิดพลาด (Error Log)**: `%LOCALAPPDATA%\com.therice.app\logs\error.log`

---

## เอกสารเพิ่มเติม (Documentation)

- [สารบัญเอกสารทั้งหมด (`docs/README.md`)](./docs/README.md)
- [คู่มือการใช้งาน (`docs/user-guide.md`)](./docs/user-guide.md)
- [สถาปัตยกรรมและ Tauri IPC API (`docs/architecture-and-api.md`)](./docs/architecture-and-api.md)
- [โครงสร้างฐานข้อมูล (`docs/database-schema.md`)](./docs/database-schema.md)
- [คู่มือติดตั้งและดูแลระบบ (`docs/operations-guide.md`)](./docs/operations-guide.md)
- [Project DNA (`DNA.md`)](./DNA.md)
