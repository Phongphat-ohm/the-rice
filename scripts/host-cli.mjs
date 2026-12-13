#!/usr/bin/env node
import * as p from "@clack/prompts";
import {
  runSystemPreflight,
  tryStartDockerDesktop,
  waitForDockerDaemon,
} from "./host-cli/docker.mjs";
import { getPublicAccessUrl, loadDockerEnv } from "./host-cli/env.mjs";
import {
  backupRestoreMenu,
  editSettingsMenu,
  manageServicesMenu,
  printStationOnboardingCard,
  runBootstrapMill,
  showStatusAndHealth,
  updateAndRebuild,
  viewLogsMenu,
} from "./host-cli/operations.mjs";
import { runSetupWizard } from "./host-cli/wizard.mjs";

function formatPreflightNote(checks) {
  return checks
    .map((c) => {
      const icon = c.ok ? "[✓]" : "[✗]";
      const line = `${icon} ${c.label.padEnd(18, " ")} : ${c.detail}`;
      return c.fix ? `${line}\n    → แนวทางแก้ไข: ${c.fix}` : line;
    })
    .join("\n");
}

async function ensureSystemReady() {
  while (true) {
    const pre = runSystemPreflight();
    p.note(formatPreflightNote(pre.checks), "ตรวจสอบความพร้อมของระบบ (System Pre-Flight)");

    if (pre.ok) {
      return true;
    }

    const canAutoStartDocker =
      pre.hasDockerCli &&
      !pre.daemonRunning &&
      (process.platform === "win32" || process.platform === "darwin");

    const options = [];
    if (canAutoStartDocker) {
      options.push({
        value: "start_docker",
        label: "เปิด Docker Desktop อัตโนมัติและรอให้พร้อมทำงาน",
      });
    }
    options.push(
      { value: "retry", label: "ตรวจสอบความพร้อมอีกครั้ง (Retry)" },
      { value: "exit", label: "ออกจากโปรแกรม" }
    );

    const choice = await p.select({
      message: "ระบบยังไม่พร้อมใช้งาน ต้องการดำเนินการอย่างไร?",
      options,
    });

    if (p.isCancel(choice) || choice === "exit") {
      p.outro("กรุณาแก้ไขรายการที่ไม่ผ่านแล้วรัน `pnpm host` ใหม่อีกครั้ง");
      return false;
    }

    if (choice === "start_docker") {
      const started = tryStartDockerDesktop();
      if (!started.ok) {
        p.log.error(started.message);
        continue;
      }
      const spin = p.spinner();
      spin.start(`${started.message} — กำลังรอ Docker Daemon พร้อมทำงาน (สูงสุด 45 วินาที)...`);
      const ready = await waitForDockerDaemon(45000, 2000);
      if (ready) {
        spin.stop("Docker Daemon พร้อมทำงานแล้ว!");
      } else {
        spin.stop("Docker Desktop ยังเปิดไม่เสร็จ — กด 'ตรวจสอบความพร้อมอีกครั้ง' เมื่อพร้อม");
      }
    }
  }
}

async function main() {
  p.intro("The Rice — Docker Server & Web Host Manager");

  const ready = await ensureSystemReady();
  if (!ready) {
    process.exit(1);
  }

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
          hint: env ? "ตั้งค่าใหม่ทั้งหมดและ Build ใหม่" : "เริ่มต้นที่นี่",
        },
        ...(env
          ? [
              {
                value: "edit_settings",
                label: "แก้ไขการตั้งค่าระบบ (Edit Settings)",
                hint: "แก้เฉพาะจุด เช่น Web Write, พอร์ต, โดเมน/Tunnel, DB, Auto Backup",
              },
              {
                value: "station_card",
                label: "ข้อมูลเชื่อมต่อเครื่องชั่ง (Station Onboarding Card)",
                hint: "แสดง URL, LAN IP และวิธีเชื่อมต่อเครื่องชั่ง Desktop",
              },
            ]
          : []),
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
      case "edit_settings":
        await editSettingsMenu();
        break;
      case "station_card": {
        const currentEnv = loadDockerEnv();
        if (currentEnv) printStationOnboardingCard(currentEnv);
        break;
      }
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
