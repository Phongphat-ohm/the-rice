# The Rice — โปรแกรมบริหารจัดการโรงสีข้าว (Desktop Application)

Desktop Application ประสิทธิภาพสูงสำหรับโรงสีข้าว พัฒนาด้วย **Tauri v2 (Rust + SQLite)** และ **React + TypeScript + Tailwind CSS**

## วิธีเปิดใช้งานทันที
1. **โหมดใช้งาน / พัฒนา (แนะนำ)**:
   ```powershell
   pnpm tauri dev
   ```
2. **สร้างไฟล์ติดตั้ง Windows (`.exe` / `.msi` / NSIS Installer)**:
   ```powershell
   pnpm tauri build
   ```
3. **รันชุดทดสอบฝั่ง Rust**:
   ```powershell
   cargo test --manifest-path src-tauri/Cargo.toml
   ```

## บัญชีเริ่มต้น (ใช้งานครั้งแรก)
- **ชื่อผู้ใช้**: `admin`
- **รหัสผ่าน**: `admin1234`
> เพื่อความปลอดภัย กรุณาเปลี่ยนรหัสผ่านในเมนู **ตั้งค่า & ความปลอดภัย** หลังเข้าสู่ระบบครั้งแรก

## ตำแหน่งจัดเก็บไฟล์ข้อมูล (Windows AppData)
- ฐานข้อมูลหลัก: `%LOCALAPPDATA%\com.therice.app\db\therice.db`
- ไฟล์สำรองอัตโนมัติ: `%LOCALAPPDATA%\com.therice.app\backups\`
- ไฟล์รายงานที่ Export (`.xlsx`, `.csv`): `%LOCALAPPDATA%\com.therice.app\exports\`
