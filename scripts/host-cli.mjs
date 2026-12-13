#!/usr/bin/env node
import * as p from "@clack/prompts";
import { checkDockerReady } from "./host-cli/docker.mjs";
import { getPublicAccessUrl, loadDockerEnv } from "./host-cli/env.mjs";
import {
  backupRestoreMenu,
  manageServicesMenu,
  runBootstrapMill,
  showStatusAndHealth,
  updateAndRebuild,
  viewLogsMenu,
} from "./host-cli/operations.mjs";
import { runSetupWizard } from "./host-cli/wizard.mjs";

async function main() {
  p.intro("The Rice — Docker Server & Web Host Manager");

  const docker = checkDockerReady();
  if (!docker.ok) {
    p.log.error(docker.reason);
    p.outro("กรุณาตรวจสอบ Docker แล้วรัน `pnpm host` ใหม่อีกครั้ง");
    process.exit(1);
  }
  p.log.info(`ตรวจพบ ${docker.dockerVersion} | ${docker.composeVersion}`);

  while (true) {
    const env = loadDockerEnv();
    const statusHint = env
      ? `ตั้งค่าแล้ว (${env.DB_MODE === "local" ? "Docker DB" : "External DB"} • ${getPublicAccessUrl(env)})`
      : "ยังไม่ได้ตั้งค่า (.env.docker)";

    const action = await p.select({
      message: `เลือกคำสั่งที่ต้องการ [${statusHint}]`,
      options: [
        {
          value: "setup",
          label: "ตั้งค่าและเปิดใช้งานระบบ (Setup & Deploy)",
          hint: env ? "แก้ไขค่าเดิมและ Deploy ใหม่" : "เริ่มต้นที่นี่",
        },
        {
          value: "status",
          label: "ดูสถานะและตรวจสอบสุขภาพระบบ (Status & Health)",
        },
        {
          value: "logs",
          label: "ดู Log แบบเรียลไทม์ (View Logs)",
        },
        {
          value: "services",
          label: "จัดการบริการ (Start / Stop / Restart / Down)",
        },
        {
          value: "backup",
          label: "สำรองและกู้คืนฐานข้อมูล (Backup / Restore DB)",
        },
        {
          value: "bootstrap",
          label: "สร้างข้อมูลโรงสีแรก (Bootstrap First Mill)",
          hint: "สำหรับฐานข้อมูลใหม่ที่ยังไม่มีโรงสี",
        },
        {
          value: "update",
          label: "อัปเดตและ Build Container ใหม่ (Update & Rebuild)",
        },
        {
          value: "exit",
          label: "ออกจากโปรแกรม",
        },
      ],
    });

    if (p.isCancel(action) || action === "exit") {
      p.outro("ออกจาก The Rice Host Manager แล้ว");
      break;
    }

    switch (action) {
      case "setup":
        await runSetupWizard();
        break;
      case "status":
        await showStatusAndHealth();
        break;
      case "logs":
        await viewLogsMenu();
        break;
      case "services":
        await manageServicesMenu();
        break;
      case "backup":
        await backupRestoreMenu();
        break;
      case "bootstrap": {
        const currentEnv = loadDockerEnv();
        if (!currentEnv) {
          p.log.warn("ยังไม่ได้ตั้งค่า Docker (.env.docker) กรุณาตั้งค่าและเปิดใช้งานระบบก่อน");
        } else {
          await runBootstrapMill(currentEnv);
        }
        break;
      }
      case "update":
        await updateAndRebuild();
        break;
    }
  }
}

main().catch((err) => {
  p.log.error(err instanceof Error ? err.stack || err.message : String(err));
  process.exit(1);
});
