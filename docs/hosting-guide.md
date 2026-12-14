# คู่มือการ Host Server และ Web View (Hosting Guide — v1.0)

เอกสารนี้อธิบายวิธีการโฮสต์ **The Rice Cloud API Server (`the-rice-server`)** และ **Web View (`dist-web`)** ครบทุกแนวทาง ตั้งแต่การรันบนเครื่อง/VPS ด้วย Docker CLI (`pnpm host`) ไปจนถึง Managed PaaS (Railway + Cloudflare Pages) และการเชื่อมต่อแอป Desktop เข้ากับเซิร์ฟเวอร์

---

## เปรียบเทียบแนวทางการ Host

| แนวทาง | เหมาะสำหรับ | จุดเด่น |
| :--- | :--- | :--- |
| **1. Docker + Interactive CLI (`pnpm host`)** *(แนะนำ)* | เครื่องเซิร์ฟเวอร์ในโรงสี (LAN), VPS (Ubuntu/Debian/Windows), หรือเครื่องทดสอบ | ตั้งค่าผ่านเมนูถาม-ตอบใน Terminal, รวม API + Web UI ไว้พอร์ตเดียวผ่าน Nginx/Caddy, ทดสอบ DB จริงก่อน Deploy, มีเมนู Backup/Restore และ Bootstrap โรงสีแรกครบในตัว |
| **2. Managed PaaS (Railway / Fly.io) + Cloudflare Pages** | ผู้ที่ไม่ต้องการดูแลเครื่องเซิร์ฟเวอร์เอง | แยก Deploy API (`Dockerfile` / `railway.toml`) + Managed PostgreSQL + Static Web View (`dist-web/`) |
| **3. Local Dev Mode (`pnpm api:dev` + `pnpm dev:web`)** | นักพัฒนา / ทดสอบฟีเจอร์บนเครื่องพัฒนา | เปิด Embedded PostgreSQL อัตโนมัติโดยไม่ต้องติดตั้ง PostgreSQL หรือ Docker |

---

## วิธีที่ 1: One-Stop Service บน Docker (`pnpm host`)

### ติดตั้งเครื่องเปล่าด้วยคำสั่งเดียว (1-Line Installer)
หากเป็นเครื่อง VPS เปล่า หรือ Windows เครื่องใหม่ที่ยังไม่มี Docker / Node.js สามารถรันคำสั่งเดียวเพื่อติดตั้งเครื่องมือที่จำเป็นและเปิด `pnpm host` ทันที:

- **Linux VPS (Ubuntu / Debian / Rocky):**
  ```bash
  curl -fsSL https://raw.githubusercontent.com/Phongphat-ohm/the-rice/main/deploy/install.sh | bash
  ```
- **Windows (PowerShell):**
  ```powershell
  irm https://raw.githubusercontent.com/Phongphat-ohm/the-rice/main/deploy/install.ps1 | iex
  ```

### ขั้นตอนการติดตั้งและเปิดใช้งาน (Day-1 Setup)

1. หากมีโปรเจกต์อยู่แล้ว เปิด Terminal แล้วรัน `pnpm host` (ระบบจะตรวจความพร้อมของ Node.js, Docker CLI, Docker Compose v2, Docker Daemon พร้อมเปิด Docker Desktop ให้อัตโนมัติ และตรวจไฟล์ Docker Stack)
2. เลือกเมนู **"ตั้งค่าและเปิดใช้งานระบบ (Setup & Deploy)"** แบ่งเป็น 5 กลุ่ม:
   - **กลุ่มที่ 1: แหล่ง Docker Image**
     - **Pre-built Image (`ghcr.io` — แนะนำ)**: ดึง Image สำเร็จรูปจาก GitHub Container Registry เปิดใช้งานได้ใน ~30 วินาทีแม้บน VPS RAM 1 GB (หากดึงไม่ได้ ระบบมีตัวเลือกสลับไป Build ในเครื่องให้อัตโนมัติ)
     - **Build จากซอร์สโค้ดในเครื่อง**: สำหรับนักพัฒนาที่แก้ไขโค้ดเอง
   - **กลุ่มที่ 2: ฐานข้อมูล PostgreSQL + Auto Daily Backup**
     - **มีฐานข้อมูลอยู่แล้ว (External PostgreSQL)**: กรอกแยกช่องหรือวาง `DATABASE_URL` -> ทดสอบเชื่อมต่อจริงผ่าน `postgres:16-alpine` (พร้อมแปลง `localhost` -> `host.docker.internal` และวนลองใหม่/แก้ไข/สลับไป Docker DB ได้)
     - **สร้าง PostgreSQL 16 ใน Docker อัตโนมัติ**: สุ่มรหัสผ่านปลอดภัย พร้อมตัวแจ้งเตือนล้าง Volume หากเปลี่ยนรหัสผ่าน
     - **Auto Daily Backup**: เลือกเปิดสำรองฐานข้อมูลอัตโนมัติทุกคืนตี 02:00 ลง `deploy/backups/*.sql.gz` พร้อมลบไฟล์เก่าตามจำนวนวันที่ตั้ง (ค่าเริ่มต้น 14 วัน)
   - **กลุ่มที่ 3: รูปแบบการเข้าถึง โดเมน และ HTTPS (3 โหมด)**
     1. **VPS + โดเมน (Caddy Auto-HTTPS)**: ดึง Public IP เครื่องอัตโนมัติ -> แสดงค่า DNS `A` Record ที่ต้องชี้ -> ตรวจ DNS สดด้วย `dns.resolve4` จนชี้มาถูก IP -> ตรวจพอร์ต 80/443 และบน Linux เสนอเปิด Firewall (`ufw`) อัตโนมัติ -> Caddy ออกใบรับรอง Let's Encrypt อัตโนมัติ
     2. **เครื่องในโรงสีหลัง Router / ไม่มี Public IP (Cloudflare Tunnel)**: แค่วาง Cloudflare Tunnel Token และชี้ Public Hostname ไปที่ `http://web:80` ได้ HTTPS ทันทีโดยไม่ต้อง Forward Port
     3. **LAN / Localhost (HTTP)**: ใช้งานผ่าน `http://localhost:<port>` และ `http://<LAN-IP>:<port>` ผ่าน Nginx พอร์ตเดียว
   - **กลุ่มที่ 4: ความปลอดภัยและสิทธิ์หน้าเว็บ**: สุ่ม `JWT_SECRET`, เลือก `WEB_WRITE_ENABLED` (Read-Only / Read-Write), ตั้ง `BOOTSTRAP_TOKEN` และ `LOG_FORMAT`
   - **กลุ่มที่ 5: สรุป Deploy, Bootstrap โรงสีแรก และ Station Onboarding Card**: สร้าง `.env.docker` -> เปิด Container -> รอ `/health` -> ถามสร้างโรงสีแรก (ถ้า DB ยังว่าง) -> แสดง **Station Onboarding Card** พร้อม URL/LAN IP สำหรับต่อเครื่องชั่ง Desktop

### เมนูจัดการระบบหลังติดตั้ง (Day-2 Operations)

รัน `pnpm host` เพื่อเข้าถึงเมนูจัดการได้ตลอดเวลา:
- **แก้ไขการตั้งค่าระบบ (Edit Settings)**: แก้เฉพาะจุดได้ทันทีโดยไม่ต้องรัน Wizard ใหม่ทั้งหมด (เช่น สลับ `WEB_WRITE_ENABLED`, เปลี่ยนแหล่ง Image, เปิด/ปิด Auto Backup, เปลี่ยนพอร์ต/โดเมน/Tunnel, แก้ `CORS_ORIGINS`, เปลี่ยนฐานข้อมูล, สุ่ม Token, เปลี่ยน `LOG_FORMAT`) แล้วบันทึกและรีสตาร์ททันที
- **ข้อมูลเชื่อมต่อเครื่องชั่ง (Station Onboarding Card)**: แสดง Web URL, Desktop Sync URL, LAN IP และขั้นตอนต่อเครื่องชั่ง `S1`, `S2`, ...
- **ดูสถานะและตรวจสอบสุขภาพระบบ (Status & Health)**: แสดง `docker compose ps`, ตรวจ `/health` และ `/api/v1/web/config`
- **ดู Log แบบเรียลไทม์ (View Logs)**: เลือกดูทั้งหมดหรือแยกเฉพาะ `api`, `web`, `postgres`, `caddy`, `cloudflared`, `db-backup`
- **จัดการบริการ (Start / Stop / Restart / Down)**: เริ่ม, หยุด, รีสตาร์ท หรือปิด Container (ไม่ลบ Volume ฐานข้อมูล)
- **สำรองและกู้คืนฐานข้อมูล (Backup / Restore DB)**: สำรอง `.sql` และกู้คืนได้ทั้งไฟล์ `.sql` และ `.sql.gz` จาก Auto Daily Backup
- **สร้างข้อมูลโรงสีแรก (Bootstrap First Mill)**: เรียกซ้ำได้กรณีข้ามขั้นตอนในครั้งแรก
- **อัปเดตและ Build Container ใหม่ (Update & Rebuild)**: ดึง Image ล่าสุดจาก GHCR (`pull && up -d --force-recreate`) หรือเลือก Build ใหม่แบบใช้ Cache (`up -d --build --force-recreate`) / Clean Build (`build --no-cache && up -d --force-recreate`) เพื่อบังคับอัปเดตทั้ง `api` และ `web` ทันที

### ตัวแปรสภาพแวดล้อมสำหรับระบบฝากสีข้าว
- `WEB_WRITE_ENABLED=true`: เปิดสิทธิ์ให้พนักงานใช้งานหน้าเว็บในการรับฝากสีข้าว, สแกน Tag หน้าเครื่องสี และส่งมอบข้าวคืน (หากเป็น `false` หน้าเว็บจะเป็น Read-Only)
- `PUBLIC_QR_RATE_LIMIT_MAX` (ค่าเริ่มต้น `60`) และ `PUBLIC_QR_RATE_LIMIT_WINDOW_SECS` (ค่าเริ่มต้น `60`): จำกัดจำนวนครั้งต่อ IP สำหรับหน้าตรวจสอบสถานะสาธารณะ `/q/:token` และ `/status/:token` (มี `public/_redirects` รองรับ SPA fallback อัตโนมัติ)

### โครงสร้างไฟล์ Docker ที่เกี่ยวข้อง

```text
├── Dockerfile                       # API Server (Rust multi-stage release build)
├── Dockerfile.web                   # Web UI + Nginx Reverse Proxy (dist-web/)
├── docker-compose.yml               # Base services (api, web, postgres [local-db], caddy [https])
├── .env.docker                      # ค่าตั้งค่าจริงที่สร้างโดย pnpm host (gitignored)
├── deploy/
│   ├── docker-compose.http.yml      # Overlay เปิดพอร์ต HTTP (${HOST_PORT}:80)
│   ├── docker-compose.local-db.yml  # Overlay ให้ api รอ postgres healthy ก่อนเริ่ม
│   ├── nginx/default.conf           # Nginx SPA (no-cache index.html) + /api/* + SSE proxy (buffering off)
│   ├── caddy/Caddyfile.template     # เทมเพลต Caddy Auto-HTTPS
│   └── backups/                     # ไฟล์สำรอง .sql (gitignored)
└── scripts/
    ├── host-cli.mjs                 # Entry point ของ pnpm host
    └── host-cli/                    # โมดูล wizard, operations, docker, env และ unit tests
```

---

## วิธีที่ 2: Deploy บน Managed PaaS (Railway / Fly.io / Render) + Web View

### 1. Deploy API Server (`the-rice-server`)
- ใช้ `Dockerfile` (รากโปรเจกต์) และ `railway.toml` (ตรวจสุขภาพ `/health`)
- สร้าง Managed PostgreSQL แล้วตั้ง Environment Variables:
  - `DATABASE_URL`: `postgres://...?sslmode=require`
  - `JWT_SECRET`: สตริงสุ่มอย่างน้อย 32 ตัวอักษร
  - `CORS_ORIGINS`: โดเมนของ Web View เช่น `https://app.yourmill.com`
  - `BOOTSTRAP_TOKEN`: โทเคนสำหรับป้องกัน `POST /api/v1/setup/bootstrap`
  - `WEB_WRITE_ENABLED`: `false` (Read-Only) หรือ `true`
  - `RUN_MIGRATIONS`: `true`
  - `LOG_FORMAT`: `json`
  *(ไม่ต้องตั้ง `BIND_ADDR` — เซิร์ฟเวอร์จะ bind `0.0.0.0:$PORT` จากตัวแปร `PORT` ของ PaaS อัตโนมัติ)*

### 2. Deploy Web View (`dist-web/`) บน Cloudflare Pages / Vercel
- ตั้งค่า Build Command: `pnpm build:web`
- Output Directory: `dist-web`
- Build Environment Variable: `VITE_API_BASE_URL=https://api.yourmill.com` *(Web View ล็อก URL เซิร์ฟเวอร์ไว้ที่ค่าตอน build เท่านั้น ไม่อนุญาตให้ผู้ใช้แก้ URL เซิร์ฟเวอร์จากหน้าล็อกอิน)*
- ไฟล์ `public/_headers` (Security Headers / CSP) และ `public/_redirects` (SPA fallback) จะถูกคัดลอกเข้า `dist-web/` อัตโนมัติ

---

## วิธีที่ 3: รันในเครื่องสำหรับพัฒนา (Local Dev)

```powershell
# เทอร์มินัลที่ 1: รัน API Server (เปิด Embedded PostgreSQL อัตโนมัติถ้าไม่ได้ตั้ง DATABASE_URL)
pnpm api:dev

# เทอร์มินัลที่ 2: รัน Web View (พอร์ต 5173, proxy /api ไปยัง 127.0.0.1:8080)
pnpm dev:web
```

---

## การเชื่อมต่อแอป Desktop เข้ากับ Server ที่ Host ไว้

### กรณีติดตั้งเครื่องใหม่ (Clean Install)
1. ติดตั้งและเปิด **The Rice Desktop** (`The Rice_1.0.0_x64-setup.exe`)
2. หน้า **ตั้งค่าเริ่มต้นครั้งแรก** จะให้เลือกโหมดก่อน -> เลือก **"เชื่อมต่อแบบออนไลน์ (Online Sync)"**
3. กรอก:
   - **Server URL**: URL จากขั้นตอน Host (เช่น `http://192.168.1.10:8080` หรือ `https://mill.example.com`)
   - **รหัสสถานี (Station Code)**: เช่น `S1`, `S2` (ไม่ซ้ำกันในแต่ละเครื่องชั่ง)
   - **ชื่อผู้ใช้และรหัสผ่านผู้ดูแลระบบ** ที่สร้างไว้บนเซิร์ฟเวอร์
4. กด **"เชื่อมต่อและดึงข้อมูลจากเซิร์ฟเวอร์"** — แอปจะลงทะเบียนเครื่อง ดึงการตั้งค่าโรงสี (`GET /api/v1/settings`) และดึงข้อมูลคลัง สินค้า คู่ค้า และรายการทั้งหมดมาให้พร้อมใช้งานทันที

### กรณีมีข้อมูล Offline เดิมอยู่แล้ว
- เปิดแอป Desktop -> เข้าเมนู **ตั้งค่า & ความปลอดภัย → ย้ายข้อมูลขึ้น Cloud (Migration Wizard)** เพื่อตรวจสอบ Pre-Flight, อัปโหลดข้อมูลเดิมขึ้น Server และเทียบยอด Parity 100% ก่อนสลับเป็นโหมด Online

---

## การแก้ปัญหาที่พบบ่อย (Troubleshooting)

1. **Container `therice-api` ขึ้น `unhealthy` หลังเปลี่ยนรหัสผ่าน DB ใน `pnpm host`**
   - PostgreSQL ใน Docker ใช้รหัสผ่านจาก `POSTGRES_PASSWORD` เฉพาะตอนสร้าง Volume ครั้งแรกเท่านั้น หากเปลี่ยนรหัสผ่านให้รัน `pnpm host` -> ตั้งค่าใหม่ -> เลือก **"ลบ Volume เดิมและสร้างฐานข้อมูลใหม่"** (หรือใช้รหัสผ่านเดิม)
2. **ทดสอบ External PostgreSQL ไม่ผ่านด้วย `connection refused` บน `localhost`**
   - ภายใน Docker Container คำว่า `localhost` หมายถึงตัว Container เอง ให้ใช้ `host.docker.internal` (ตัวช่วย `pnpm host` จะถามแปลงให้อัตโนมัติ) และตรวจว่า `postgresql.conf` เปิด `listen_addresses = '*'` รวมถึงอนุญาต subnet ของ Docker ใน `pg_hba.conf`
3. **เปิด Web View จากเครื่องอื่นในวง LAN ไม่ได้**
   - ตรวจสอบ Windows Defender Firewall / `ufw` ให้เปิดพอร์ตขาเข้าตามค่า `HOST_PORT` (เช่น `8080` หรือ `7849`) หรือพอร์ต `80`/`443` สำหรับโหมด Caddy HTTPS
4. **Real-Time Sync (SSE) ไม่เด้งอัตโนมัติเมื่อต่อหลัง Proxy ภายนอก**
   - ตรวจสอบว่า Proxy ภายนอกปิด `proxy_buffering` สำหรับเส้นทาง `/api/v1/sync/stream` และตั้ง read timeout อย่างน้อย 3600 วินาที (Nginx และ Caddy ใน `deploy/` ตั้งค่านี้ไว้ให้เรียบร้อยแล้ว)
5. **อัปเดตและ Rebuild แล้วหน้าเว็บยังแสดงเวอร์ชันเก่า**
   - `deploy/nginx/default.conf` ปิดแคชสำหรับ `/index.html` (`Cache-Control: no-cache, no-store, must-revalidate`) และเมนู **Update & Rebuild** ใน `pnpm host` ใช้ `--force-recreate` (พร้อมตัวเลือก `--no-cache`) เพื่อให้เบราว์เซอร์เห็นเวอร์ชันใหม่ทันที หากเคยเปิดเว็บก่อนอัปเดต Nginx ให้กด `Ctrl + Shift + R` ครั้งเดียวเพื่อล้างแคชเก่า
