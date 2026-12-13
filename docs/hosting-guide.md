# คู่มือการ Host Server และ Web View (Hosting Guide — v2.0.0)

เอกสารนี้อธิบายวิธีการโฮสต์ **The Rice Cloud API Server (`the-rice-server`)** และ **Web View (`dist-web`)** ครบทุกแนวทาง ตั้งแต่การรันบนเครื่อง/VPS ด้วย Docker CLI (`pnpm host`) ไปจนถึง Managed PaaS (Railway + Cloudflare Pages) และการเชื่อมต่อแอป Desktop เข้ากับเซิร์ฟเวอร์

---

## เปรียบเทียบแนวทางการ Host

| แนวทาง | เหมาะสำหรับ | จุดเด่น |
| :--- | :--- | :--- |
| **1. Docker + Interactive CLI (`pnpm host`)** *(แนะนำ)* | เครื่องเซิร์ฟเวอร์ในโรงสี (LAN), VPS (Ubuntu/Debian/Windows), หรือเครื่องทดสอบ | ตั้งค่าผ่านเมนูถาม-ตอบใน Terminal, รวม API + Web UI ไว้พอร์ตเดียวผ่าน Nginx/Caddy, ทดสอบ DB จริงก่อน Deploy, มีเมนู Backup/Restore และ Bootstrap โรงสีแรกครบในตัว |
| **2. Managed PaaS (Railway / Fly.io) + Cloudflare Pages** | ผู้ที่ไม่ต้องการดูแลเครื่องเซิร์ฟเวอร์เอง | แยก Deploy API (`Dockerfile` / `railway.toml`) + Managed PostgreSQL + Static Web View (`dist-web/`) |
| **3. Local Dev Mode (`pnpm api:dev` + `pnpm dev:web`)** | นักพัฒนา / ทดสอบฟีเจอร์บนเครื่องพัฒนา | เปิด Embedded PostgreSQL อัตโนมัติโดยไม่ต้องติดตั้ง PostgreSQL หรือ Docker |

---

## วิธีที่ 1: Host บน Docker ด้วย Interactive CLI (`pnpm host`)

### ข้อกำหนดเบื้องต้น
- **Docker** + **Docker Compose v2** (Windows/macOS ใช้ [Docker Desktop](https://www.docker.com/products/docker-desktop/), Linux ใช้ Docker Engine + Compose Plugin)
- **Node.js (LTS)** และ **pnpm** สำหรับรันตัวช่วย CLI (`pnpm install` ครั้งแรกก่อนใช้งาน)

### ขั้นตอนการติดตั้งและเปิดใช้งาน (Day-1 Setup)

1. เปิด Terminal (CMD / PowerShell / Bash) ในโฟลเดอร์โปรเจกต์แล้วรัน:
   ```bash
   pnpm host
   ```
2. เลือกเมนู **"ตั้งค่าและเปิดใช้งานระบบ (Setup & Deploy)"** ระบบจะถามข้อมูลแบ่งเป็น 4 กลุ่ม:
   - **กลุ่มที่ 1: ฐานข้อมูล PostgreSQL**
     - **มีฐานข้อมูลอยู่แล้ว (External PostgreSQL)**: เลือกกรอกแยกทีละช่อง (Host, Port, User, Password, DB, SSL) หรือวาง `DATABASE_URL` เต็ม
       - หากกรอก `localhost` หรือ `127.0.0.1` ระบบจะเสนอแปลงเป็น `host.docker.internal` อัตโนมัติเพื่อให้ Container เชื่อมต่อ DB บนเครื่อง Host ได้
       - ระบบจะรัน Container ชั่วคราว (`postgres:16-alpine`) ทดสอบเชื่อมต่อจริงทันที หากไม่ผ่านสามารถเลือก **ลองทดสอบอีกครั้ง**, **แก้ไขข้อมูล**, หรือ **เปลี่ยนไปสร้าง PostgreSQL ใน Docker แทน** ได้โดยไม่หลุดจากตัวช่วย
     - **ยังไม่มี (สร้าง PostgreSQL 16 ใน Docker อัตโนมัติ)**: กำหนดชื่อ DB/User และให้ระบบสุ่มรหัสผ่านความปลอดภัยสูงให้อัตโนมัติ (เก็บข้อมูลถาวรใน Volume `the-rice_therice_pgdata`)
       - หากเคยมี Volume เดิมอยู่แล้วแต่เปลี่ยนรหัสผ่าน/ชื่อผู้ใช้ ระบบจะแจ้งเตือนและมีตัวเลือก **ลบ Volume เดิมสร้างใหม่** เพื่อป้องกันปัญหารหัสผ่านไม่ตรง
   - **กลุ่มที่ 2: โดเมนและพอร์ตการเข้าถึง**
     - **ไม่กรอกโดเมน (เว้นว่าง)**: ใช้งานผ่าน `http://localhost:<port>` หรือ `http://<LAN-IP>:<port>` ผ่าน Nginx พอร์ตเดียว (เสิร์ฟ Web UI ที่ `/` และ proxy `/api/v1/*` + SSE ไปที่ API Server)
     - **กรอกชื่อโดเมน (เช่น `mill.example.com`)**: เลือกได้ 2 แบบ
       1. **Auto HTTPS ด้วย Caddy** (แนะนำสำหรับ VPS ที่มี Public IP): ออกใบรับรอง Let's Encrypt อัตโนมัติบนพอร์ต `80` และ `443`
       2. **HTTP ผ่าน Nginx**: สำหรับต่อหลัง Cloudflare Tunnel หรือ Reverse Proxy ภายนอก
   - **กลุ่มที่ 3: ความปลอดภัยและสิทธิ์หน้าเว็บ**
     - สุ่ม `JWT_SECRET` (48 ตัวอักษร) อัตโนมัติ หรือคงค่าเดิมหากตั้งค่าซ้ำ
     - เลือกสิทธิ์ Web View: **Read-Only (`WEB_WRITE_ENABLED=false`, แนะนำ)** หรือ **Read/Write (`true`)**
     - ตั้ง `BOOTSTRAP_TOKEN` (สุ่มอัตโนมัติหรือปิด) และรูปแบบ Log (`json` / `pretty`)
   - **กลุ่มที่ 4: สรุปและเริ่ม Deploy**
     - ตรวจสอบสรุปค่า (ซ่อนรหัสผ่าน/Secret) -> ยืนยัน -> บันทึกลง `.env.docker` (gitignored) -> สั่ง `docker compose ... up -d --build` -> รอ `GET /health` ตอบ `200 OK`
3. **สร้างข้อมูลโรงสีแรก (Bootstrap First Mill)**
   - หากฐานข้อมูลยังว่าง (0 โรงสี) ระบบจะถามต่อทันทีเพื่อกรอกชื่อโรงสี ที่อยู่/เบอร์โทร และบัญชี Super Admin แล้วยิง `POST /api/v1/setup/bootstrap` ให้อัตโนมัติ

### เมนูจัดการระบบหลังติดตั้ง (Day-2 Operations)

รัน `pnpm host` เพื่อเข้าถึงเมนูจัดการได้ตลอดเวลา:
- **แก้ไขการตั้งค่าระบบ (Edit Settings)**: แก้เฉพาะจุดได้ทันทีโดยไม่ต้องรัน Wizard ใหม่ทั้งหมด (เช่น สลับ `WEB_WRITE_ENABLED`, เปลี่ยนพอร์ต/โดเมน/HTTP-HTTPS, แก้ `CORS_ORIGINS`, เปลี่ยนฐานข้อมูล, สุ่ม `JWT_SECRET`/`BOOTSTRAP_TOKEN`, เปลี่ยน `LOG_FORMAT`) แล้วบันทึกและรีสตาร์ทบริการทันที
- **ดูสถานะและตรวจสอบสุขภาพระบบ (Status & Health)**: แสดง `docker compose ps`, ตรวจ `/health` และ `/api/v1/web/config`
- **ดู Log แบบเรียลไทม์ (View Logs)**: เลือกดูทั้งหมดหรือแยกเฉพาะ `api`, `web`, `postgres`, `caddy`
- **จัดการบริการ (Start / Stop / Restart / Down)**: เริ่ม, หยุด, รีสตาร์ท หรือปิด Container (ไม่ลบ Volume ฐานข้อมูล)
- **สำรองและกู้คืนฐานข้อมูล (Backup / Restore DB)**:
  - **Backup**: ดัมป์ PostgreSQL ด้วย `pg_dump` เก็บที่ `deploy/backups/therice_pg_YYYYMMDD_HHMMSS.sql` (รองรับทั้ง Docker DB และ External DB)
  - **Restore**: เลือกไฟล์ `.sql` จากรายการพร้อมยืนยันก่อนกู้คืน
- **สร้างข้อมูลโรงสีแรก (Bootstrap First Mill)**: เรียกซ้ำได้กรณีข้ามขั้นตอนในครั้งแรก
- **อัปเดตและ Build Container ใหม่ (Update & Rebuild)**: หลัง `git pull` สามารถกดเมนูนี้เพื่อ build image ใหม่และรีสตาร์ทบริการได้ในขั้นตอนเดียว

### โครงสร้างไฟล์ Docker ที่เกี่ยวข้อง

```text
├── Dockerfile                       # API Server (Rust multi-stage release build)
├── Dockerfile.web                   # Web UI + Nginx Reverse Proxy (dist-web/)
├── docker-compose.yml               # Base services (api, web, postgres [local-db], caddy [https])
├── .env.docker                      # ค่าตั้งค่าจริงที่สร้างโดย pnpm host (gitignored)
├── deploy/
│   ├── docker-compose.http.yml      # Overlay เปิดพอร์ต HTTP (${HOST_PORT}:80)
│   ├── docker-compose.local-db.yml  # Overlay ให้ api รอ postgres healthy ก่อนเริ่ม
│   ├── nginx/default.conf           # Nginx SPA + /api/* + SSE proxy (buffering off)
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
- Build Environment Variable: `VITE_API_BASE_URL=https://api.yourmill.com`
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
1. ติดตั้งและเปิด **The Rice Desktop** (`The Rice_2.0.0_x64-setup.exe`)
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
