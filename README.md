# The Rice — โปรแกรมบริหารจัดการโรงสีข้าว (Desktop Application)

**The Rice** เป็นแอปพลิเคชันเดสก์ท็อปสำหรับบริหารจัดการโรงสีข้าวแบบครบวงจร ทำงานแบบ Offline-first บนเครื่องคอมพิวเตอร์โดยตรง พัฒนาด้วย **Tauri v2 (Rust + SQLite)** ร่วมกับ **React + TypeScript + Tailwind CSS**

---

## ความสามารถหลักของระบบ

### 1. ตั้งค่าเริ่มต้นครั้งแรก (First-Run Setup Wizard)
- เมื่อเปิดใช้งานครั้งแรก ระบบจะพาเข้าสู่หน้าตั้งค่าเริ่มต้นเพื่อกำหนดข้อมูลโรงสี (ชื่อ ที่อยู่ เบอร์โทร เลขประจำตัวผู้เสียภาษี)
- สร้างบัญชีผู้ดูแลระบบ (`admin`) ใหม่ด้วยตนเองโดยไม่มีการฝังรหัสผ่านเริ่มต้นไว้ในระบบ
- ตั้งค่ารูปแบบเลขที่เอกสาร โหมดปัดเศษ ขนาดกระดาษพิมพ์ สร้างโกดังหลักแห่งแรก และเลือกนำเข้าชุดสินค้าตัวอย่างได้ทันที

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

### 5. คลังสินค้า / โกดัง (Warehouse & Stock)
- จัดการหลายโกดังพร้อมกำหนดความจุ (ตัน) และดูสรุปยอดคงเหลือแยกตามโกดังและสินค้า
- บันทึกความเคลื่อนไหวสต็อกอัตโนมัติจากบิลรับซื้อ-ขายออก (`in`, `out`, `void_reversal`)
- รองรับการ **ปรับยอดสต็อก (`adjust`)** และการ **โอนย้ายสินค้าระหว่างโกดัง (`transfer_in` / `transfer_out`)**

### 6. รายงาน กราฟ และการส่งออกข้อมูล
- หน้าภาพรวมวันนี้ (Dashboard) แสดงยอดรับซื้อ ยอดขายออก และจำนวนรถที่รอชั่งออก
- รายงานสรุปตามช่วงวันที่ แยกมุมมองตาม **สินค้า**, **บริษัทคู่ค้า**, และ **รายวัน** พร้อมกราฟแสดงผล
- ส่งออกข้อมูลเป็นไฟล์ **Excel (`.xlsx`)** และ **CSV (`.csv`)**

### 7. ข้อมูลหลัก (Master Data)
- จัดการ **บริษัทคู่ค้า** (ผู้ขาย / ผู้ซื้อ / ทั้งสองอย่าง)
- จัดการ **สินค้า** ครอบคลุมหมวดหมู่ ข้าวเปลือก (`paddy`), ข้าวสาร (`milled_rice`), ปลายข้าว (`broken_rice`), รำ (`bran`), แกลบ (`husk`), และอื่นๆ (`other`) พร้อมกำหนดราคาและโกดังเริ่มต้น

### 8. ความปลอดภัย การสำรองข้อมูล และบันทึกตรวจสอบ
- **Authentication & RBAC**: เข้ารหัสรหัสผ่านด้วย **Argon2** แบ่งสิทธิ์ผู้ใช้เป็น `admin` (ผู้ดูแลระบบ) และ `operator` (พนักงานชั่ง)
- **Audit Logs & Error Logs**: บันทึกประวัติการเปลี่ยนแปลงข้อมูลสำคัญในตาราง `audit_logs` และบันทึกข้อผิดพลาดทั้งในฐานข้อมูล (`error_logs`) และไฟล์ `logs/error.log`
- **ฐานข้อมูล SQLite (WAL Mode)**: ใช้ Transaction แบบ `IMMEDIATE` พร้อม Rollback อัตโนมัติเมื่อเกิดข้อผิดพลาด
- **สำรองและกู้คืนข้อมูล**: สำรองฐานข้อมูลอัตโนมัติวันละ 1 ครั้งด้วย SQLite Online Backup API พร้อมสั่งสำรอง กู้คืน (พร้อมตรวจสอบความถูกต้องของไฟล์ก่อนกู้คืน) และรีเซ็ตระบบ (Factory Reset)

---

## คีย์ลัดการใช้งาน (Keyboard Shortcuts)

| คีย์ลัด | การทำงาน |
| :--- | :--- |
| `Alt + 1` | ภาพรวมวันนี้ (Dashboard) |
| `Alt + 2` | รับซื้อเข้า (BUY) |
| `Alt + 3` | ขายออก (SELL) |
| `Alt + 4` | การเงิน (จ่าย/รับเงิน) |
| `Alt + 5` | คลังสินค้า / โกดัง |
| `Alt + 6` | รายงานกราฟ & Excel |
| `Alt + 7` | สินค้าและบริษัท (Master Data) |
| `Alt + 8` | ตั้งค่า & ความปลอดภัย |
| `F2` | เปิดหน้าต่างชั่งเข้า (Weigh-In) |
| `F11` | สลับโหมดเต็มหน้าจอ |

---

## เทคโนโลยีที่ใช้ (Tech Stack)

| ส่วนประกอบ | เทคโนโลยี |
| :--- | :--- |
| **Desktop Framework** | Tauri v2 (`tauri`, `tauri-plugin-dialog`) |
| **Backend** | Rust (Edition 2021), `rusqlite` (bundled SQLite + backup), `argon2`, `chrono`, `serde`, `thiserror` |
| **Frontend** | React 19, TypeScript 5.8, Vite 6, Tailwind CSS v4 |
| **UI / Charts / Docs** | `lucide-react`, `recharts`, `sweetalert2`, `pdfmake`, `xlsx`, `@fontsource/ibm-plex-sans-thai` |

---

## โครงสร้างโปรเจกต์

```text
the-rice/
├── src/                        # Frontend (React + TypeScript)
│   ├── components/             # คอมโพเนนต์กลาง (TitleBar, DataTable, Modal, WeighIn/WeighOut, PDF/QueueSlip)
│   ├── lib/                    # Tauri API wrapper, ฟังก์ชันคำนวณ/จัดรูปแบบ, ตัวสร้าง PDF ภาษาไทย
│   ├── pages/                  # หน้าจอหลัก (SetupWizard, Login, Dashboard, Trade, Payments, Warehouse, Reports, MasterData, Settings)
│   ├── types/                  # TypeScript interfaces & types (models.ts)
│   ├── App.tsx                 # Layout หลัก, Sidebar Navigation และ Keyboard Shortcuts
│   └── main.tsx                # Entry point ของฝั่ง Frontend
├── src-tauri/                  # Backend (Tauri v2 + Rust)
│   ├── src/
│   │   ├── commands/           # Tauri IPC commands (setup, auth, master, warehouse, ticket, report, system)
│   │   ├── db/                 # การเชื่อมต่อ SQLite, migrations, running number, audit/error logs, backup
│   │   ├── domain/             # Business logic การคำนวณบิล (calculator.rs) และ ScaleProvider (scale.rs)
│   │   ├── security/           # Argon2 password hashing และ RBAC guards
│   │   ├── error.rs            # โครงสร้าง Error กลางของระบบ
│   │   ├── state.rs            # AppState (DB connection, session, paths)
│   │   └── lib.rs              # การตั้งค่า Tauri Builder และลงทะเบียน commands
│   ├── Cargo.toml              # Rust dependencies
│   └── tauri.conf.json         # ค่าคอนฟิกแอป Tauri (window, CSP, bundle)
├── package.json                # Node dependencies และ scripts
└── vite.config.ts              # ค่าคอนฟิก Vite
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

3. **สร้างไฟล์ติดตั้ง (Production Build — `.exe` / `.msi` / NSIS Installer)**
   ```powershell
   pnpm tauri build
   ```

4. **รันชุดทดสอบฝั่ง Rust (Unit & Integration Tests)**
   ```powershell
   cargo test --manifest-path src-tauri/Cargo.toml
   ```

5. **ตรวจสอบ TypeScript และ Build เฉพาะฝั่ง Frontend**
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
