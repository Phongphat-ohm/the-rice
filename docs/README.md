# เอกสารประกอบโปรเจกต์ The Rice

ศูนย์รวมเอกสารสำหรับผู้ใช้งาน นักพัฒนา และผู้ดูแลระบบของ **The Rice — โปรแกรมบริหารจัดการโรงสีข้าว (Desktop Application)**

## สารบัญเอกสาร

| เอกสาร | กลุ่มเป้าหมาย | เนื้อหาหลัก |
| :--- | :--- | :--- |
| [คู่มือการใช้งาน (User Guide)](./user-guide.md) | พนักงานชั่ง (`operator`) และผู้ดูแลระบบ (`admin`) | การตั้งค่าเริ่มต้น, ชั่งเข้า-ชั่งออก, การเงิน, พิมพ์ใบเสร็จ/บัตรคิว PDF, คลังสินค้า, รายงาน Excel/CSV, คีย์ลัด |
| [สถาปัตยกรรมและ API (Desktop IPC & Cloud REST)](./architecture-and-api.md) | นักพัฒนา (Developer) | ภาพรวมสถาปัตยกรรม, การคำนวณบิล, ระบบสิทธิ์ RBAC, Tauri IPC Commands และ Cloud API (`the-rice-server`) |
| [โครงสร้างฐานข้อมูล (Database Schema)](./database-schema.md) | นักพัฒนา / ผู้ดูแลระบบ | ตาราง SQLite + Sync Metadata, Indexes, Station Sequences และ PostgreSQL Migrations (`0001`–`0002`) |
| [คู่มือติดตั้งและดูแลระบบ (Operations Guide)](./operations-guide.md) | ผู้ดูแลระบบ / IT Support | การ Build & ติดตั้ง, ตำแหน่งไฟล์ใน Windows AppData, การสำรอง/กู้คืน, รัน Cloud Server (`.env`) และชุดคำสั่งทดสอบ |

## เอกสารอื่นในรากโปรเจกต์

- [README.md](../README.md) — ภาพรวมโปรเจกต์และคำสั่งเริ่มต้นใช้งานอย่างรวดเร็ว
- [DNA.md](../DNA.md) — เอกสารวิเคราะห์เชิงลึกของซอร์สโค้ด (Project DNA) สำหรับ AI Agent และผู้ดูแลโค้ดระยะยาว
