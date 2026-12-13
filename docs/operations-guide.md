# คู่มือติดตั้งและดูแลระบบ (Operations Guide)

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

# 3. ตรวจสอบ TypeScript และ Build เฉพาะ Frontend (dist/)
pnpm build

# 4. รันชุดทดสอบฝั่ง Rust (Unit Tests ทั้ง Workspace)
pnpm test

# 5. รันชุดทดสอบ Phase 3 Server + PostgreSQL Integration Tests (ใช้ Embedded PG อัตโนมัติ)
pnpm test:server

# 6. รันชุดทดสอบทั้งหมดทั้งโปรเจกต์ในคำสั่งเดียว
pnpm test:all

# 7. สร้างไฟล์ติดตั้ง Windows (.exe / .msi / NSIS)
pnpm tauri build
```

ผลลัพธ์จากการ `pnpm tauri build` จะถูกสร้างใน `src-tauri/target/release/bundle/`

---

## 3. ตำแหน่งจัดเก็บไฟล์ข้อมูล (Windows AppData)

แอปใช้ Tauri `app_local_data_dir()` ซึ่งบน Windows คือ `%LOCALAPPDATA%\com.therice.app\` (ตัว Identifier กำหนดใน `src-tauri/tauri.conf.json`):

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

- **ในแอป (เฉพาะ Admin)**: ดูได้จากเมนู **ตั้งค่า & ความปลอดภัย → บันทึกการใช้งาน (Audit Logs)** และ **บันทึกข้อผิดพลาด (Error Logs)**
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

ตรวจสอบว่าเซิร์ฟเวอร์ทำงานปกติได้ที่ `GET http://127.0.0.1:8080/health` (ต้องตอบกลับ `{"status":"ok","version":"2.0.0","db":"ok"}`) และกด `Ctrl+C` เพื่อปิดเซิร์ฟเวอร์แบบ Graceful Shutdown
