# คู่มือติดตั้งและดูแลระบบ (Operations Guide — v1.0)

เอกสารนี้ครอบคลุมการเตรียมเครื่อง การ Build ตัวติดตั้ง โครงสร้างไฟล์ข้อมูลบน Windows การสำรองและกู้คืนฐานข้อมูล การตรวจสอบ Log และการรีเซ็ตระบบ

---

## 1. ข้อกำหนดของเครื่อง (Prerequisites)

### สำหรับผู้ใช้งานปลายทาง (Windows)
- Windows 10 หรือ Windows 11 (64-bit)
- Microsoft Edge WebView2 Runtime (ติดตั้งมาพร้อม Windows 10/11 รุ่นปัจจุบันอยู่แล้ว)

### สำหรับนักพัฒนาและสร้างตัวติดตั้ง
- **Node.js** (แนะนำ LTS) และ **pnpm**
- **Rust Toolchain** (`rustc`, `cargo`)
- **Microsoft C++ Build Tools** (Desktop development with C++)

---

## 2. คำสั่ง Build, Dev และ Test

```powershell
# 1. ติดตั้ง Frontend dependencies
pnpm install

# 2. รันโหมดพัฒนา (เปิด Vite พอร์ต 1420 + หน้าต่าง Tauri)
pnpm tauri dev

# 3. ตรวจสอบ TypeScript และ Build Frontend (Desktop dist/ และ Web dist-web/)
pnpm build
pnpm build:web

# 4. รันชุดทดสอบฝั่ง Rust (Unit Tests ทั้ง Workspace)
pnpm test

# 5. รันชุดทดสอบ Phase 3 Server + PostgreSQL Integration Tests (ใช้ Embedded PG อัตโนมัติ)
pnpm test:server

# 6. รันชุดทดสอบทั้งหมดทั้งโปรเจกต์ในคำสั่งเดียว
pnpm test:all

# 7. เปิดเมนู Interactive CLI สำหรับ Host Server & Web บน Docker
pnpm host

# 8. สร้างไฟล์ติดตั้ง Windows NSIS (.exe — ติดตั้ง / อัปเดต / Repair)
pnpm build:installer

# 9. สร้างไฟล์ติดตั้งทุก Target (.exe / .msi)
pnpm tauri build
```
*(ดูขั้นตอนการ Host บน Docker และ PaaS แบบละเอียดได้ที่ [คู่มือการ Host Server & Web](./hosting-guide.md))*

ผลลัพธ์จากการ `pnpm build:installer` จะถูกสร้างใน `target/release/bundle/nsis/The Rice_1.0.0_x64-setup.exe` โดยมีคุณสมบัติ:
- **ติดตั้งครั้งแรก**: ติดตั้งแบบ Per-User (`%LOCALAPPDATA%\Programs\The Rice`, ไม่ต้องขอสิทธิ์ Admin), ตรวจสอบ WebView2 Runtime (`downloadBootstrapper`), สร้างทางลัด Desktop/Start Menu และเปิดโปรแกรมทันทีหลังติดตั้งเสร็จ
- **ติดตั้งซ้ำบนเครื่องที่มีโปรแกรมอยู่แล้ว (Maintenance Mode)**:
  - **ป้องกันการ Downgrade**: บล็อกทันทีหากตัวติดตั้งเก่ากว่าเวอร์ชันปัจจุบันบนเครื่อง
  - **อัปเดต (Update)**: ปิดแอปที่เปิดอยู่ → สำรอง `therice.db` อัตโนมัติลง `backups\therice_preupdate_*.db` → อัปเดตไฟล์โปรแกรมโดยเก็บข้อมูลเดิม 100%
  - **ซ่อมแซม (Repair)**: ปิดแอปที่เปิดอยู่ → เขียนทับไฟล์โปรแกรม, ตรวจซ่อม WebView2, สร้างทางลัดและ Registry ใหม่โดยไม่แตะข้อมูลใน `%LOCALAPPDATA%\com.therice.app\`
  - **ติดตั้งใหม่ (Reinstall)**: เลือกโฟลเดอร์ติดตั้งได้และเก็บ `therice.db` ไว้เป็นค่าเริ่มต้น (มีตัวเลือกเสริม Factory Clean ที่ปิดไว้เป็นค่าเริ่มต้น พร้อมสำรอง `therice_preclean_*.db` ก่อนล้าง)

---

## 3. ตำแหน่งจัดเก็บไฟล์ข้อมูล (Windows AppData — แยก Dev และ Production)

แอปใช้ `resolve_data_dir(app_local_data_dir(), cfg!(debug_assertions))` ใน `src-tauri/src/db/mod.rs` เพื่อแยกฐานข้อมูลระหว่างโหมดพัฒนาและตัวติดตั้งจริงออกจากกันอย่างเด็ดขาด:

- **ตัวติดตั้งจริง (Release / NSIS Installer):** `%LOCALAPPDATA%\com.therice.app\` (เริ่มด้วยฐานข้อมูลสะอาด 0 ผู้ใช้ -> เข้าหน้า Setup Wizard ทันที)
- **โหมดพัฒนา/ทดสอบ (`pnpm tauri dev` / Debug):** `%LOCALAPPDATA%\com.therice.app.dev\` (ไม่ปนกับฐานข้อมูลจริงของเครื่อง)

```text
%LOCALAPPDATA%\com.therice.app\
├── db\
│   ├── therice.db          # ฐานข้อมูล SQLite หลัก
│   ├── therice.db-wal      # Write-Ahead Log (สร้างขณะใช้งาน)
│   └── therice.db-shm      # Shared memory index (สร้างขณะใช้งาน)
├── backups\
│   ├── therice_auto_YYYYMMDD_HHMMSS.db         # สำรองอัตโนมัติรายวัน
│   ├── therice_manual_YYYYMMDD_HHMMSS.db       # สำรองด้วยตนเองจากเมนูตั้งค่า
│   ├── therice_prerestore_YYYYMMDD_HHMMSS.db   # สำรองอัตโนมัติก่อนกู้คืน
│   └── therice_prereset_YYYYMMDD_HHMMSS.db     # สำรองอัตโนมัติก่อนล้างข้อมูล
├── exports\
│   └── *.pdf / *.xlsx / *.csv                  # ไฟล์ใบเสร็จ บัตรคิว และรายงานที่บันทึกออก
└── logs\
    └── error.log                               # ไฟล์บันทึกข้อผิดพลาดแบบ append-only
```

---

## 4. การสำรองและกู้คืนฐานข้อมูล (Backup & Restore)

### การสำรองข้อมูล
- **อัตโนมัติรายวัน**: ทุกครั้งที่เปิดโปรแกรม Background Thread ใน `src-tauri/src/lib.rs` จะตรวจสอบว่าวันนี้มีไฟล์ `therice_auto_YYYYMMDD_*.db` แล้วหรือยัง หากยังไม่มีจะใช้ **SQLite Online Backup API** สำรองฐานข้อมูลทันที (ปลอดภัยแม้กำลังใช้งานโหมด WAL)
- **ด้วยตนเอง**: ผู้ดูแลระบบ (`admin`) เข้าเมนู **ตั้งค่า & ความปลอดภัย → สำรอง / กู้คืนข้อมูล** แล้วกดสร้างไฟล์สำรอง (`therice_manual_*.db`)
- **ข้อแนะนำ**: ควรคัดลอกโฟลเดอร์ `backups\` ไปเก็บไว้นอกเครื่อง (เช่น External Drive หรือ Cloud Drive) เป็นประจำ เนื่องจากระบบทำงานแบบ Offline บนเครื่องเดียว

### การกู้คืนข้อมูล (Restore)
1. ผู้ดูแลระบบเข้าเมนู **ตั้งค่า & ความปลอดภัย → สำรอง / กู้คืนข้อมูล**
2. เลือกไฟล์สำรอง `.db` จากรายการหรือเลือกไฟล์จากดิสก์ผ่านหน้าต่างเลือกไฟล์
3. ระบบจะดำเนินการตามลำดับความปลอดภัย:
   - ตรวจสอบความถูกต้องของไฟล์ (`validate_backup_file`) ว่ามีตารางหลักครบ (`users`, `weigh_tickets`, `products`, `companies`)
   - สร้างไฟล์สำรองความปลอดภัยของฐานข้อมูลปัจจุบันไว้ที่ `backups\therice_prerestore_*.db`
   - คัดลอกข้อมูลจากไฟล์สำรองเข้าฐานข้อมูลหลักผ่าน SQLite Backup API
   - เปิดการเชื่อมต่อใหม่และรัน `migrations::run_migrations` เผื่อไฟล์สำรองมาจากเวอร์ชันเก่า
   - บันทึกเหตุการณ์ `RESTORE_BACKUP` ลง `audit_logs`

---

## 5. การตรวจสอบปัญหาและ Logs

- **ในแอป (ตามสิทธิ์ RBAC)**: ดูได้จากเมนู **ตั้งค่า & ความปลอดภัย → บันทึกการใช้งาน (Audit Logs)** (`settings.audit`) และ **บันทึกข้อผิดพลาด (Error Logs)** (`settings.errors`)
- **บนดิสก์ (กรณีเปิดแอปไม่ได้หรือ DB ล็อก)**: ตรวจสอบไฟล์ `%LOCALAPPDATA%\com.therice.app\logs\error.log` ซึ่งบันทึกรูปแบบ:
  ```text
  [TIMESTAMP] [user=<username>] [op=<OPERATION>] <error_message> | ctx=<context>
  ```

---

## 6. การล้างข้อมูลและรีเซ็ตระบบ (Reset System)

เฉพาะผู้ดูแลระบบ (`admin`) และต้องกรอก **รหัสผ่าน Admin ยืนยันอีกครั้ง** ระบบจะสร้างไฟล์สำรอง `backups\therice_prereset_*.db` ก่อนเสมอ มี 2 โหมด:

1. **ล้างเฉพาะข้อมูลรายการ (`transactions_only`)**:
   - ล้างตาราง `stock_movements`, `weigh_tickets`, `doc_sequences`, `queue_sequences`
   - **คงไว้**: ผู้ใช้งาน, การตั้งค่าโรงสี, โกดัง, สินค้า, บริษัทคู่ค้า และ Logs
2. **คืนค่าโรงงาน (`factory_reset`)**:
   - ล้างข้อมูลทุกตารางทั้ง 11 ตาราง และล้าง Session ปัจจุบัน
   - โปรแกรมจะกลับไปแสดงหน้า **Setup Wizard** เหมือนติดตั้งใหม่ครั้งแรก

---

## 7. การรัน Cloud API Server (`the-rice-server` — Phase 3)

เซิร์ฟเวอร์ฝั่ง Cloud อ่านค่าคอนฟิกจากไฟล์ `.env` ที่รากโปรเจกต์ (หรือ Environment Variables ของระบบ โดยค่าของ OS จะมีความสำคัญสูงกว่า `.env`)

### 7.1 การตั้งค่า `.env`
คัดลอกไฟล์ต้นแบบ [.env.example](../.env.example) เป็น `.env` (ไฟล์ `.env` ถูกกันไว้ใน `.gitignore` แล้ว):

```powershell
Copy-Item .env.example .env
```

ตัวแปรสำคัญ:
- `DATABASE_URL` — Connection string ของ PostgreSQL (เช่น `postgres://user:pass@127.0.0.1:5433/therice?sslmode=disable`)
- `JWT_SECRET` — Secret key สำหรับเซ็น JWT (ต้องยาวอย่างน้อย 32 ตัวอักษร)
- `BIND_ADDR` — พอร์ตที่เปิดรับ HTTP (ค่าเริ่มต้น `0.0.0.0:8080` หรือ `127.0.0.1:8080`)
- `CORS_ORIGINS` — Origin ที่อนุญาตคั่นด้วย `,`
- `BOOTSTRAP_TOKEN` — (Optional) โทเค็นสำหรับป้องกัน `POST /api/v1/setup/bootstrap`

### 7.2 คำสั่งรันเซิร์ฟเวอร์
```powershell
# รัน production binary โดยเชื่อมกับ PostgreSQL ตาม DATABASE_URL ใน .env
pnpm api

# รันโหมดพัฒนา (หากเว้น/comment DATABASE_URL ไว้ จะเปิด Embedded PostgreSQL ให้อัตโนมัติ)
pnpm api:dev
```
*(หมายเหตุ: ใช้ `pnpm api` แทน `pnpm server` เพราะ `server` เป็นคำสั่ง built-in ของตัว pnpm)*

ตรวจสอบว่าเซิร์ฟเวอร์ทำงานปกติได้ที่ `GET http://127.0.0.1:8080/health` (ต้องตอบกลับ `{"status":"ok","version":"1.0.0","db":"ok"}`) และกด `Ctrl+C` เพื่อปิดเซิร์ฟเวอร์แบบ Graceful Shutdown

---

## 8. การ Deploy ขึ้น Managed Cloud PaaS (Phase 7.1)

โปรเจกต์มี `Dockerfile` (Multi-stage Rust release build พร้อม non-root user และ `HEALTHCHECK`) และ `railway.toml` พร้อมใช้งานทันที

### 8.1 ขั้นตอนติดตั้งบน Railway (หรือ Fly.io / Render)
1. สร้าง **Managed PostgreSQL 16+** service และเปิดใช้งาน **Automated Daily Backup / Point-in-Time Recovery (PITR)**
2. สร้าง Web Service เชื่อมกับ Git Repository (ระบบจะอ่าน `railway.toml` และ build จาก `Dockerfile` อัตโนมัติ)
3. ตั้งค่า Environment Variables ใน PaaS Dashboard:
   - `DATABASE_URL` = Connection string ของ Managed PostgreSQL (แนะนำให้เปิด SSL เช่น `?sslmode=require`)
   - `JWT_SECRET` = ค่าสุ่มความยาวอย่างน้อย 32–64 ตัวอักษร
   - `CORS_ORIGINS` = โดเมน HTTPS ของ Web View เช่น `https://app.yourmill.com` (ห้ามปล่อยว่างใน Production)
   - `BOOTSTRAP_TOKEN` = โทเค็นลับสำหรับป้องกัน `POST /api/v1/setup/bootstrap`
   - `RUN_MIGRATIONS=true` (รัน `sqlx` migrations อัตโนมัติเมื่อคอนเทนเนอร์เริ่มทำงาน)
   - `LOG_FORMAT=json` (สำหรับ Log Aggregator ของ PaaS)
   - `WEB_WRITE_ENABLED=false` (เปิด Read-Only Web View เป็นค่าเริ่มต้น; เปลี่ยนเป็น `true` เมื่อต้องการเปิดการจัดการข้อมูลบนเว็บ)
   - *หมายเหตุ*: ไม่ต้องตั้ง `BIND_ADDR` เพราะเซิร์ฟเวอร์จะอ่าน `PORT` ที่ PaaS ส่งเข้ามาและ bind `0.0.0.0:$PORT` อัตโนมัติ
4. ตรวจสอบหลัง Deploy: เรียก `GET https://<api-domain>/health` ต้องได้ HTTP 200 พร้อม `{"status":"ok","version":"1.0.0","db":"ok"}`

---

## 9. การ Deploy Web View บน Static Hosting (Phase 7.2)

### 9.1 ขั้นตอนติดตั้งบน Cloudflare Pages (หรือ Vercel)
1. เชื่อมต่อ Git Repository ใน Cloudflare Pages
2. กำหนดค่า Build:
   - **Build command**: `pnpm build:web`
   - **Build output directory**: `dist-web`
   - **Environment variable**: `VITE_API_BASE_URL=https://<api-domain>` *(ล็อกเป็น URL เซิร์ฟเวอร์เดียวตอน build ไม่อนุญาตให้ผู้ใช้แก้ URL ปลายทางจากหน้าล็อกอิน)*
3. ไฟล์ `public/_headers` (Security Headers + Strict CSP รองรับ `pdfmake` `blob:`/`data:`) และ `public/_redirects` (SPA fallback) จะถูกคัดลอกเข้า `dist-web/` อัตโนมัติ
4. ตรวจสอบว่าโดเมน Web View ถูกเพิ่มใน `CORS_ORIGINS` ของ `the-rice-server` แล้ว
5. ทดสอบเปิดผ่าน HTTPS, ล็อกอิน, ดู Dashboard/Reports, Export Excel/CSV และพรีวิวใบเสร็จ PDF ภาษาไทยโดยไม่มี CORS หรือ CSP error

---

## 10. คู่มือการกู้คืนระบบเมื่อเกิดเหตุขัดข้อง (Disaster Recovery Runbook)

### กรณีที่ 1: เครื่องชั่งน้ำหนัก (Desktop PC) เสียหรือต้องเปลี่ยนเครื่องใหม่ (โหมด Online Sync)
1. ติดตั้งแอป **The Rice Desktop** บนเครื่องใหม่
2. ในหน้า **Setup Wizard** เลือกโหมด **เชื่อมต่อระบบ Online Sync** กรอก `Server URL` (HTTPS) และล็อกอินด้วยบัญชีผู้ดูแลระบบ
3. ตั้งรหัสสถานีเดิม (หรือรหัสสถานีใหม่ เช่น `S3` หากต้องการเก็บประวัติสถานีเก่าแยกไว้)
4. ไปที่ **ตั้งค่า & ความปลอดภัย → ซิงค์ข้อมูลออนไลน์** แล้วกด **Re-sync / สร้างฐานข้อมูลใหม่จาก Cloud**
   - ระบบจะสำรองฐานข้อมูลท้องถิ่นไว้ที่ `backups\therice_preresync_*.db` ก่อนเสมอ แล้วดึงข้อมูลทั้งหมดจาก `sync_events` ลงเครื่องใหม่จนครบ 100%

### กรณีที่ 2: พบรายการขัดแย้ง (Sync Conflict) จากการทำงานออฟไลน์พร้อมกัน
1. ผู้ดูแลระบบสังเกตตัวเลขแจ้งเตือนสีแดงที่แถบ **SyncStatusBar** ด้านล่างหน้าจอ
2. ไปที่ **ตั้งค่า & ความปลอดภัย → รายการขัดแย้ง (Conflict Queue)**
3. ตรวจสอบ Diff เปรียบเทียบข้อมูลฝั่งเซิร์ฟเวอร์กับข้อมูลที่ส่งเข้ามา (เช่น บิลที่ชำระเงินแล้วเทียบกับการยกเลิกพร้อมกัน)
4. เลือกตัดสินใจ (`เก็บข้อมูลบนเซิร์ฟเวอร์` / `ใช้ข้อมูลใหม่ที่ส่งเข้ามา` / `ปิดรายการ`) ระบบจะบันทึก `audit_logs` และส่งสัญญาณ SSE ให้เครื่องชั่งทุกเครื่องอัปเดตตรงกัน

### กรณีที่ 3: ฐานข้อมูลกลาง (Cloud PostgreSQL) เกิดความเสียหาย
1. ใช้ฟีเจอร์ **Point-in-Time Recovery (PITR)** หรือ Daily Snapshot ของ Managed PostgreSQL เพื่อกู้คืนไปยังเวลาก่อนเกิดเหตุ
2. ตรวจสอบความพร้อมผ่าน `GET /health` และแจ้งเครื่องชั่งแต่ละสถานีตรวจสอบสถานะ Sync (ข้อมูลที่ค้างใน `sync_outbox` บนเครื่องลูกจะถูก Push ซ้ำแบบ Idempotent อัตโนมัติ)
