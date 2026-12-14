# เอกสารประกอบโปรเจกต์ The Rice (v1.0)

ศูนย์รวมเอกสารสำหรับผู้ใช้งาน นักพัฒนา และผู้ดูแลระบบของ **The Rice v1.0 — โปรแกรมบริหารจัดการโรงสีข้าว & ระบบฝากสีข้าว (Hybrid Offline-First Desktop + Cloud Sync & Web View)**

## สารบัญเอกสาร

| เอกสาร | กลุ่มเป้าหมาย | เนื้อหาหลัก |
| :--- | :--- | :--- |
| [คู่มือการใช้งาน (User Guide)](./user-guide.md) | พนักงานชั่ง (`operator`), พนักงานฝากสี (`counter_staff`/`miller_staff`), ผู้ดูแลระบบ (`super_admin`) และผู้ใช้ Web View | การตั้งค่าเริ่มต้น, ชั่งเข้า-ชั่งออก, การเงิน, ระบบสีข้าว (โรงสี & ฝากสีลูกค้า), รับฝากสีข้าว/Tag ถุง/QR, คลังสินค้า, พิมพ์ PDF, รายงาน, โหมด Online Sync, Web View และคีย์ลัด |
| [สถาปัตยกรรมและ API (Desktop IPC & Cloud REST)](./architecture-and-api.md) | นักพัฒนา (Developer) | ภาพรวมสถาปัตยกรรม v1.0, สูตรคำนวณ `the-rice-core`, Permission-Based RBAC 3 ชั้น (UI/Tauri/Cloud), 84 Tauri IPC Commands (69 หลัก + 15 ฝากสีข้าว), Cloud REST/SSE/Public QR API และ Transport Adapter |
| [โครงสร้างฐานข้อมูล (Database Schema)](./database-schema.md) | นักพัฒนา / ผู้ดูแลระบบ | ตาราง SQLite (รวม RBAC, Milling, 7 ตาราง Custom Milling, `warehouses.warehouse_kind` และ Sync Outbox/Conflicts), Indexes, Station Sequences และ PostgreSQL Migrations (`0001`–`0004`) |
| [คู่มือติดตั้งและดูแลระบบ (Operations Guide)](./operations-guide.md) | ผู้ดูแลระบบ / DevOps / IT Support | การ Build (Desktop + Web) & ติดตั้ง NSIS, ตำแหน่งไฟล์ Windows AppData (แยก Dev/Prod), Backup/Restore และ Disaster Recovery Runbook |
| [คู่มือการ Host Server & Web (Hosting Guide)](./hosting-guide.md) | ผู้ดูแลระบบ / DevOps | การ Host API + Web UI บน Docker ด้วย Interactive CLI (`pnpm host`), Managed PaaS (Railway + Cloudflare Pages), Public QR Status Route (`/q/:token`), Rate Limit, การเชื่อมต่อ Desktop และ Troubleshooting |

## เอกสารอื่นในรากโปรเจกต์

- [README.md](../README.md) — ภาพรวมโปรเจกต์ v1.0 และคำสั่งเริ่มต้นใช้งานอย่างรวดเร็ว
- [plans.html](../plans.html) — กระดานติดตามแผนการพัฒนาระบบฝากสีข้าว (Phase 0–7, 100%)
- [DNA.md](../DNA.md) — เอกสารวิเคราะห์เชิงลึกของซอร์สโค้ด (Project DNA) สำหรับ AI Agent และผู้ดูแลโค้ดระยะยาว
