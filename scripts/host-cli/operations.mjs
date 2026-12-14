import fs from "node:fs";
import path from "node:path";
import * as p from "@clack/prompts";
import {
  BACKUPS_DIR,
  generateSecret,
  getLocalHealthUrl,
  getPublicAccessUrl,
  loadDockerEnv,
  maskDatabaseUrl,
  saveDockerEnv,
  writeCaddyfile,
} from "./env.mjs";
import {
  backupDatabase,
  removeDockerVolume,
  restoreDatabase,
  runCompose,
  waitForHealth,
} from "./docker.mjs";
import {
  promptAutoBackupGroup,
  promptDatabaseGroup,
  promptImageSourceGroup,
  promptNetworkGroup,
} from "./wizard.mjs";
import { getLanIps } from "./network.mjs";

function abortIfCancelled(value) {
  if (p.isCancel(value)) {
    p.cancel("ยกเลิกคำสั่งแล้ว");
    return true;
  }
  return false;
}

function getApiBaseForHost(env) {
  const healthUrl = getLocalHealthUrl(env);
  return healthUrl.replace(/\/health$/, "");
}

/**
 * Interactive first-mill bootstrap calling POST /api/v1/setup/bootstrap.
 */
export async function runBootstrapMill(env) {
  const baseUrl = getApiBaseForHost(env);

  // Check whether a mill already exists
  try {
    const cfgRes = await fetch(`${baseUrl}/api/v1/web/config`);
    if (cfgRes.ok) {
      const cfg = await cfgRes.json();
      if (cfg?.is_initialized) {
        p.log.info(`ระบบมีข้อมูลโรงสีแล้ว (${cfg.mill_name || "Initialized"}) ไม่จำเป็นต้อง Bootstrap ซ้ำ`);
        return;
      }
    }
  } catch {
    // proceed and let bootstrap call report connection issue if any
  }

  p.log.step("สร้างข้อมูลโรงสีแรกและบัญชี Super Admin");

  const millName = await p.text({
    message: "ชื่อโรงสีข้าว",
    placeholder: "เช่น โรงสีข้าวทรัพย์เจริญ จำกัด",
    validate: (v) => (!v || !v.trim() ? "กรุณากรอกชื่อโรงสี" : undefined),
  });
  if (abortIfCancelled(millName)) return;

  const millAddress = await p.text({
    message: "ที่อยู่โรงสี (ไม่บังคับ)",
    placeholder: "เว้นว่างได้",
  });
  if (abortIfCancelled(millAddress)) return;

  const millPhone = await p.text({
    message: "เบอร์โทรศัพท์โรงสี (ไม่บังคับ)",
    placeholder: "เว้นว่างได้",
  });
  if (abortIfCancelled(millPhone)) return;

  const adminUsername = await p.text({
    message: "ชื่อผู้ใช้ผู้ดูแลระบบ (Super Admin Username)",
    placeholder: "เช่น admin",
    validate: (v) =>
      !v || v.trim().length < 3 ? "ต้องมีอย่างน้อย 3 ตัวอักษร" : undefined,
  });
  if (abortIfCancelled(adminUsername)) return;

  const adminFullName = await p.text({
    message: "ชื่อ-นามสกุลผู้ดูแลระบบ",
    placeholder: "กรอกชื่อ-นามสกุล",
    validate: (v) => (!v || !v.trim() ? "กรุณากรอกชื่อ-นามสกุล" : undefined),
  });
  if (abortIfCancelled(adminFullName)) return;

  const adminPassword = await p.password({
    message: "รหัสผ่านผู้ดูแลระบบ (อย่างน้อย 4 ตัวอักษร)",
    validate: (v) => (!v || v.length < 4 ? "รหัสผ่านต้องมีอย่างน้อย 4 ตัวอักษร" : undefined),
  });
  if (abortIfCancelled(adminPassword)) return;

  const confirmPw = await p.password({
    message: "ยืนยันรหัสผ่านอีกครั้ง",
    validate: (v) => (v !== adminPassword ? "รหัสผ่านไม่ตรงกัน" : undefined),
  });
  if (abortIfCancelled(confirmPw)) return;

  const spin = p.spinner();
  spin.start("กำลังสร้างโรงสีแรกและบัญชี Super Admin บนเซิร์ฟเวอร์...");

  try {
    const headers = { "Content-Type": "application/json" };
    if (env.BOOTSTRAP_TOKEN) {
      headers["X-Bootstrap-Token"] = env.BOOTSTRAP_TOKEN;
    }

    const res = await fetch(`${baseUrl}/api/v1/setup/bootstrap`, {
      method: "POST",
      headers,
      body: JSON.stringify({
        mill_name: millName.trim(),
        mill_address: (millAddress || "").trim(),
        mill_phone: (millPhone || "").trim(),
        mill_tax_id: "",
        admin_username: adminUsername.trim().toLowerCase(),
        admin_full_name: adminFullName.trim(),
        admin_password: adminPassword,
      }),
    });

    const body = await res.json().catch(() => null);
    if (!res.ok) {
      const msg = body?.error?.message || `HTTP ${res.status}`;
      spin.stop(`สร้างโรงสีไม่สำเร็จ: ${msg}`);
      return;
    }

    spin.stop(`สร้างโรงสี "${millName.trim()}" และบัญชี "${adminUsername.trim().toLowerCase()}" เรียบร้อยแล้ว`);
  } catch (err) {
    spin.stop(`เชื่อมต่อเซิร์ฟเวอร์ไม่ได้: ${err instanceof Error ? err.message : String(err)}`);
  }
}

export async function showStatusAndHealth() {
  const env = loadDockerEnv();
  if (!env) {
    p.log.warn("ยังไม่ได้ตั้งค่า Docker (.env.docker) กรุณาเลือกเมนู 'ตั้งค่าและเปิดใช้งานระบบ' ก่อน");
    return;
  }

  p.log.step("สถานะ Docker Containers");
  await runCompose(env, ["ps"], { inheritStdio: true });

  const healthUrl = getLocalHealthUrl(env);
  const publicUrl = getPublicAccessUrl(env);
  const spin = p.spinner();
  spin.start(`กำลังตรวจสอบสุขภาพเซิร์ฟเวอร์ (${healthUrl})...`);

  const health = await waitForHealth(healthUrl, 6000, 1000);
  if (health.ok) {
    spin.stop(`API Health OK (${health.status})`);
  } else {
    spin.stop(`API Health ไม่ตอบสนอง: ${health.message}`);
  }

  try {
    const base = getApiBaseForHost(env);
    const webRes = await fetch(`${base}/api/v1/web/config`);
    if (webRes.ok) {
      const cfg = await webRes.json();
      p.note(
        [
          `Web & API URL : ${publicUrl}`,
          `ชื่อโรงสี       : ${cfg.mill_name || "(ยังไม่ได้สร้างโรงสีแรก)"}`,
          `สถานะตั้งค่า   : ${cfg.is_initialized ? "พร้อมใช้งานแล้ว" : "ยังไม่ Bootstrap โรงสีแรก"}`,
          `สิทธิ์หน้าเว็บ  : ${cfg.read_only_mode ? "ดูข้อมูลเท่านั้น (Read-Only)" : "แก้ไขข้อมูลได้ (Read/Write)"}`,
          `เวอร์ชัน       : ${cfg.version || "-"}`,
        ].join("\n"),
        "ข้อมูลเซิร์ฟเวอร์ปัจจุบัน"
      );
    }
  } catch {
    // ignore if server is down
  }
}

export async function viewLogsMenu() {
  const env = loadDockerEnv();
  if (!env) {
    p.log.warn("ยังไม่ได้ตั้งค่า Docker (.env.docker)");
    return;
  }

  const options = [
    { value: "all", label: "ทุกบริการ (All Services)" },
    { value: "api", label: "API Server (the-rice-server)" },
    { value: "web", label: "Web UI & Nginx (web)" },
  ];
  if (env.DB_MODE === "local") {
    options.push({ value: "postgres", label: "PostgreSQL Database (postgres)" });
  }
  if (env.PROXY_MODE === "https") {
    options.push({ value: "caddy", label: "Caddy Auto-HTTPS (caddy)" });
  }
  if (env.PROXY_MODE === "tunnel") {
    options.push({ value: "cloudflared", label: "Cloudflare Tunnel (cloudflared)" });
  }
  if (env.AUTO_BACKUP_ENABLED === "true") {
    options.push({ value: "db-backup", label: "Auto Daily Backup (db-backup)" });
  }

  const target = await p.select({
    message: "เลือกบริการที่ต้องการดู Log (กด Ctrl+C เพื่อหยุดดู)",
    options,
  });
  if (abortIfCancelled(target)) return;

  const args = ["logs", "-f", "--tail=100"];
  if (target !== "all") args.push(target);
  await runCompose(env, args, { inheritStdio: true });
}

export async function manageServicesMenu() {
  const env = loadDockerEnv();
  if (!env) {
    p.log.warn("ยังไม่ได้ตั้งค่า Docker (.env.docker)");
    return;
  }

  const action = await p.select({
    message: "เลือกคำสั่งจัดการบริการ Docker",
    options: [
      { value: "up", label: "เริ่มทำงาน (Start / Up -d)" },
      { value: "restart", label: "รีสตาร์ททุกบริการ (Restart)" },
      { value: "stop", label: "หยุดชั่วคราว (Stop — ข้อมูลยังอยู่)" },
      { value: "down", label: "ปิดและลบ Container (Down — Volume DB ยังอยู่)" },
      { value: "back", label: "กลับเมนูหลัก" },
    ],
  });
  if (abortIfCancelled(action) || action === "back") return;

  if (action === "stop" || action === "down") {
    const ok = await p.confirm({
      message:
        action === "down"
          ? "ยืนยันปิดและลบ Container ทั้งหมด? (ข้อมูลใน Volume ฐานข้อมูลจะไม่ถูกลบ)"
          : "ยืนยันหยุดบริการทั้งหมดชั่วคราว?",
      initialValue: false,
    });
    if (abortIfCancelled(ok) || !ok) return;
  }

  const map = {
    up: ["up", "-d"],
    restart: ["restart"],
    stop: ["stop"],
    down: ["down"],
  };
  const res = await runCompose(env, map[action], { inheritStdio: true });
  if (res.ok) {
    p.log.success("ดำเนินการเรียบร้อยแล้ว");
  } else {
    p.log.error(`คำสั่งล้มเหลว (exit code ${res.code})`);
  }
}

export async function backupRestoreMenu() {
  const env = loadDockerEnv();
  if (!env) {
    p.log.warn("ยังไม่ได้ตั้งค่า Docker (.env.docker)");
    return;
  }

  const action = await p.select({
    message: "เลือกการทำงานสำรอง/กู้คืนฐานข้อมูล PostgreSQL",
    options: [
      { value: "backup", label: "สำรองฐานข้อมูล (Backup เป็นไฟล์ .sql)" },
      { value: "restore", label: "กู้คืนฐานข้อมูลจากไฟล์สำรอง (Restore)" },
      { value: "back", label: "กลับเมนูหลัก" },
    ],
  });
  if (abortIfCancelled(action) || action === "back") return;

  if (action === "backup") {
    const now = new Date();
    const pad = (n) => String(n).padStart(2, "0");
    const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}_${pad(
      now.getHours()
    )}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
    const outPath = path.join(BACKUPS_DIR, `therice_pg_${stamp}.sql`);

    const spin = p.spinner();
    spin.start("กำลังสำรองฐานข้อมูลด้วย pg_dump...");
    const res = await backupDatabase(env, outPath);
    if (res.ok) {
      const kb = (res.sizeBytes / 1024).toFixed(1);
      spin.stop(`สำรองฐานข้อมูลเรียบร้อย (${kb} KB)`);
      p.log.info(`ตำแหน่งไฟล์: ${outPath}`);
    } else {
      spin.stop(`สำรองฐานข้อมูลไม่สำเร็จ: ${res.message}`);
    }
    return;
  }

  // Restore
  if (!fs.existsSync(BACKUPS_DIR)) {
    p.log.warn("ยังไม่มีโฟลเดอร์ไฟล์สำรอง (deploy/backups/)");
    return;
  }
  const files = fs
    .readdirSync(BACKUPS_DIR)
    .filter((f) => f.endsWith(".sql") || f.endsWith(".sql.gz"))
    .sort()
    .reverse();

  if (files.length === 0) {
    p.log.warn("ไม่พบไฟล์สำรอง .sql หรือ .sql.gz ใน deploy/backups/");
    return;
  }

  const selected = await p.select({
    message: "เลือกไฟล์สำรองที่ต้องการกู้คืน",
    options: files.map((f) => {
      const stat = fs.statSync(path.join(BACKUPS_DIR, f));
      return {
        value: f,
        label: f,
        hint: `${(stat.size / 1024).toFixed(1)} KB`,
      };
    }),
  });
  if (abortIfCancelled(selected)) return;

  const ok = await p.confirm({
    message: `คำเตือน: การกู้คืนจาก ${selected} จะเขียนทับข้อมูลปัจจุบันในฐานข้อมูล ยืนยันหรือไม่?`,
    initialValue: false,
  });
  if (abortIfCancelled(ok) || !ok) return;

  const spin = p.spinner();
  spin.start("กำลังกู้คืนฐานข้อมูล...");
  const res = await restoreDatabase(env, path.join(BACKUPS_DIR, selected));
  if (res.ok) {
    spin.stop("กู้คืนฐานข้อมูลเรียบร้อยแล้ว");
  } else {
    spin.stop(`กู้คืนไม่สำเร็จ: ${res.message}`);
  }
}

const DEFAULT_GHCR_API_IMAGE = "ghcr.io/phongphat-ohm/the-rice-api:latest";
const DEFAULT_GHCR_WEB_IMAGE = "ghcr.io/phongphat-ohm/the-rice-web:latest";
const DEFAULT_LOCAL_API_IMAGE = "the-rice-api:local";
const DEFAULT_LOCAL_WEB_IMAGE = "the-rice-web:local";

export function resolveEnvForUpdateMode(env, mode) {
  const next = { ...env };
  if (mode === "github") {
    next.IMAGE_SOURCE = "prebuilt";
    if (!next.API_IMAGE || next.API_IMAGE.endsWith(":local") || !next.API_IMAGE.includes("/")) {
      next.API_IMAGE = DEFAULT_GHCR_API_IMAGE;
    }
    if (!next.WEB_IMAGE || next.WEB_IMAGE.endsWith(":local") || !next.WEB_IMAGE.includes("/")) {
      next.WEB_IMAGE = DEFAULT_GHCR_WEB_IMAGE;
    }
  } else {
    next.IMAGE_SOURCE = "build";
    if (!next.API_IMAGE || next.API_IMAGE.startsWith("ghcr.io/")) {
      next.API_IMAGE = DEFAULT_LOCAL_API_IMAGE;
    }
    if (!next.WEB_IMAGE || next.WEB_IMAGE.startsWith("ghcr.io/")) {
      next.WEB_IMAGE = DEFAULT_LOCAL_WEB_IMAGE;
    }
  }
  return next;
}

export async function updateAndRebuild() {
  const env = loadDockerEnv();
  if (!env) {
    p.log.warn("ยังไม่ได้ตั้งค่า Docker (.env.docker)");
    return;
  }

  const mode = await p.select({
    message: "เลือกรูปแบบการอัปเดต Docker Container (API + Web UI)",
    options: [
      {
        value: "github",
        label: "ดึง Image เวอร์ชันล่าสุดที่ Build พร้อมแล้วจาก GitHub (GHCR)",
        hint: "เร็ว (~30 วินาที) ไม่ต้อง Build เองบนเครื่อง",
      },
      {
        value: "normal",
        label: "Build ใหม่และสร้าง Container ใหม่ (เร็ว, ใช้ Docker Cache)",
      },
      {
        value: "nocache",
        label: "Clean Build ใหม่ทั้งหมดแบบไม่ใช้ Cache (--no-cache)",
        hint: "ใช้เมื่อต้องการบังคับ Build ใหม่ทุกชั้น",
      },
      {
        value: "cancel",
        label: "ยกเลิก",
      },
    ],
    initialValue: env.IMAGE_SOURCE === "prebuilt" ? "github" : "normal",
  });
  if (abortIfCancelled(mode) || mode === "cancel") return;

  const targetEnv = resolveEnvForUpdateMode(env, mode);
  if (
    targetEnv.IMAGE_SOURCE !== env.IMAGE_SOURCE ||
    targetEnv.API_IMAGE !== env.API_IMAGE ||
    targetEnv.WEB_IMAGE !== env.WEB_IMAGE
  ) {
    saveDockerEnv(targetEnv);
    p.log.info(
      `อัปเดต .env.docker -> IMAGE_SOURCE=${targetEnv.IMAGE_SOURCE} (${targetEnv.API_IMAGE}, ${targetEnv.WEB_IMAGE})`
    );
  }

  let res;
  if (mode === "github") {
    p.log.step("กำลังดึง Image ล่าสุดจาก GitHub Container Registry (GHCR)...");
    const pullRes = await runCompose(targetEnv, ["pull"], { inheritStdio: true });
    if (!pullRes.ok) {
      p.log.error(`ดึง Image ไม่สำเร็จ (exit code ${pullRes.code})`);
      return;
    }
    p.log.step("กำลังสร้างและเปิด Container ใหม่ (--force-recreate)...");
    res = await runCompose(targetEnv, ["up", "-d", "--force-recreate"], { inheritStdio: true });
  } else if (mode === "nocache") {
    p.log.step("กำลัง Clean Build Image ใหม่ทั้งหมด (--no-cache)...");
    const buildRes = await runCompose(targetEnv, ["build", "--no-cache"], { inheritStdio: true });
    if (!buildRes.ok) {
      p.log.error(`Build Image ไม่สำเร็จ (exit code ${buildRes.code})`);
      return;
    }
    p.log.step("กำลังสร้างและเปิด Container ใหม่ (--force-recreate)...");
    res = await runCompose(targetEnv, ["up", "-d", "--force-recreate"], { inheritStdio: true });
  } else {
    p.log.step("กำลัง Build และสร้าง Container ใหม่ (--build --force-recreate)...");
    res = await runCompose(targetEnv, ["up", "-d", "--build", "--force-recreate"], {
      inheritStdio: true,
    });
  }
  if (!res.ok) {
    p.log.error(`Update/Deploy ไม่สำเร็จ (exit code ${res.code})`);
    return;
  }

  const healthUrl = getLocalHealthUrl(targetEnv);
  const spin = p.spinner();
  spin.start(`รอตรวจสอบสุขภาพเซิร์ฟเวอร์ (${healthUrl})...`);
  const health = await waitForHealth(healthUrl, 60000, 2000);
  if (health.ok) {
    spin.stop("อัปเดตและเปิดใช้งานเรียบร้อยแล้ว!");
  } else {
    spin.stop(`Container เริ่มทำงานแล้ว แต่ยังไม่ตอบ /health: ${health.message}`);
  }
}

/**
 * Print a ready-to-use Station Onboarding Card for connecting Desktop weighing stations & Web browsers.
 */
export function printStationOnboardingCard(env) {
  const publicUrl = getPublicAccessUrl(env);
  const lanUrls =
    env.PROXY_MODE === "http"
      ? getLanIps().map((ip) =>
          (env.HOST_PORT || "8080") === "80" ? `http://${ip}` : `http://${ip}:${env.HOST_PORT || "8080"}`
        )
      : [];

  const lines = [
    `Web View URL       : ${publicUrl}`,
    `Desktop Sync URL   : ${publicUrl}`,
    ...(lanUrls.length > 0 ? [`LAN URLs (วงแลน)    : ${lanUrls.join(" , ")}`] : []),
    `Health Check       : ${publicUrl}/health`,
    `สิทธิ์หน้าเว็บ       : ${env.WEB_WRITE_ENABLED === "true" ? "Read/Write" : "Read-Only"}`,
    `Auto Daily Backup  : ${
      env.AUTO_BACKUP_ENABLED === "true"
        ? `เปิด (เก็บ ${env.BACKUP_RETENTION_DAYS || "14"} วัน ใน deploy/backups/)`
        : "ปิด"
    }`,
    "",
    "วิธีเชื่อมต่อเครื่องชั่ง Desktop (The Rice):",
    "  1. เปิดโปรแกรม The Rice ครั้งแรก -> เลือก 'เชื่อมต่อแบบออนไลน์ (Online Sync)'",
    `  2. กรอก Server URL: ${lanUrls[0] || publicUrl}`,
    "  3. ตั้ง Station Code ไม่ซ้ำกันในแต่ละเครื่อง (เช่น S1, S2, S3)",
    "  4. ล็อกอินด้วยบัญชี Super Admin -> ระบบจะดึงการตั้งค่าและข้อมูลทั้งหมดให้อัตโนมัติ",
  ];

  p.note(lines.join("\n"), "Station Onboarding Card (พร้อมใช้งาน)");
}

/**
 * Interactive Edit Settings menu for modifying individual settings after initial setup.
 */
export async function editSettingsMenu() {
  const originalEnv = loadDockerEnv();
  if (!originalEnv) {
    p.log.warn("ยังไม่ได้ตั้งค่า Docker (.env.docker) กรุณาเลือกเมนู 'ตั้งค่าและเปิดใช้งานระบบ' ก่อน");
    return;
  }

  let draft = { ...originalEnv };
  let resetLocalVolume = null;
  let dirty = false;

  while (true) {
    const summaryLines = [
      `สิทธิ์หน้าเว็บ (WEB_WRITE_ENABLED) : ${draft.WEB_WRITE_ENABLED === "true" ? "แก้ไขข้อมูลได้ (Read/Write)" : "ดูข้อมูลเท่านั้น (Read-Only)"}`,
      `แหล่ง Image (IMAGE_SOURCE)        : ${draft.IMAGE_SOURCE === "prebuilt" ? "GHCR Pre-built" : "Local Build"}`,
      `โหมดและ URL เข้าใช้งาน             : ${
        draft.PROXY_MODE === "https"
          ? "Caddy Auto-HTTPS"
          : draft.PROXY_MODE === "tunnel"
          ? "Cloudflare Tunnel"
          : "Nginx HTTP"
      } (${getPublicAccessUrl(draft)})`,
      `CORS_ORIGINS                      : ${draft.CORS_ORIGINS || "(เปิดทั้งหมด *)"}`,
      `ฐานข้อมูล                          : ${
        draft.DB_MODE === "local"
          ? `Docker PostgreSQL (db=${draft.POSTGRES_DB}, user=${draft.POSTGRES_USER})`
          : `External (${maskDatabaseUrl(draft.DATABASE_URL || "")})`
      }`,
      `Auto Daily Backup                 : ${
        draft.AUTO_BACKUP_ENABLED === "true"
          ? `เปิด (เก็บ ${draft.BACKUP_RETENTION_DAYS || "14"} วัน)`
          : "ปิด"
      }`,
      `Bootstrap Token                   : ${draft.BOOTSTRAP_TOKEN ? "เปิดใช้งาน" : "ไม่ได้ตั้ง"}`,
      `Log Format / Level                : ${draft.LOG_FORMAT || "json"} (${draft.RUST_LOG || "the_rice_server=info"})`,
    ];
    p.note(summaryLines.join("\n"), dirty ? "การตั้งค่าปัจจุบัน (มีการแก้ไขที่ยังไม่บันทึก)" : "การตั้งค่าปัจจุบัน");

    const choice = await p.select({
      message: "เลือกหัวข้อที่ต้องการแก้ไข",
      options: [
        {
          value: "web_write",
          label: "สิทธิ์การใช้งานหน้าเว็บ (Read-Only / Read-Write)",
          hint: draft.WEB_WRITE_ENABLED === "true" ? "ปัจจุบัน: Read/Write" : "ปัจจุบัน: Read-Only",
        },
        {
          value: "network",
          label: "โดเมน พอร์ต และโหมด HTTP / HTTPS",
          hint: getPublicAccessUrl(draft),
        },
        {
          value: "cors",
          label: "แก้ไข CORS_ORIGINS (โดเมนที่อนุญาตเชื่อมต่อ API)",
        },
        {
          value: "database",
          label: "ตั้งค่าฐานข้อมูล PostgreSQL (External / Docker DB)",
          hint: draft.DB_MODE === "local" ? "Docker DB" : "External DB",
        },
        {
          value: "auto_backup",
          label: "ระบบสำรองฐานข้อมูลอัตโนมัติรายวัน (Auto Daily Backup)",
          hint: draft.AUTO_BACKUP_ENABLED === "true" ? `เปิด (${draft.BACKUP_RETENTION_DAYS || "14"} วัน)` : "ปิด",
        },
        {
          value: "image_source",
          label: "แหล่ง Docker Image (GHCR Pre-built / Local Build)",
          hint: draft.IMAGE_SOURCE === "prebuilt" ? "GHCR" : "Local Build",
        },
        {
          value: "security",
          label: "ความปลอดภัย (JWT Secret / Bootstrap Token / Token TTL)",
        },
        {
          value: "logging",
          label: "รูปแบบ Log (LOG_FORMAT / RUST_LOG)",
          hint: draft.LOG_FORMAT || "json",
        },
        {
          value: "save",
          label: dirty
            ? "บันทึกและรีสตาร์ทบริการเพื่อให้ค่าใหม่มีผล (Save & Apply)"
            : "รีสตาร์ทบริการด้วยค่าปัจจุบัน (Apply)",
        },
        {
          value: "back",
          label: dirty ? "ยกเลิกการแก้ไขและกลับเมนูหลัก" : "กลับเมนูหลัก",
        },
      ],
    });

    if (p.isCancel(choice) || choice === "back") {
      if (dirty) {
        const discard = await p.confirm({
          message: "มีการแก้ไขที่ยังไม่บันทึก ต้องการยกเลิกและกลับเมนูหลักใช่หรือไม่?",
          initialValue: false,
        });
        if (p.isCancel(discard) || !discard) continue;
      }
      return;
    }

    if (choice === "web_write") {
      const nextWrite = await p.select({
        message: "เลือกสิทธิ์การใช้งานผ่านหน้าเว็บ (Web View)",
        options: [
          {
            value: "false",
            label: "ดูข้อมูลและรายงานเท่านั้น (Read-Only)",
          },
          {
            value: "true",
            label: "อนุญาตแก้ไขข้อมูลผ่านหน้าเว็บได้ (Read/Write: การเงิน, สินค้า, คู่ค้า, โกดัง, ตั้งค่า)",
          },
        ],
        initialValue: draft.WEB_WRITE_ENABLED === "true" ? "true" : "false",
      });
      if (!p.isCancel(nextWrite)) {
        draft.WEB_WRITE_ENABLED = nextWrite;
        dirty = true;
      }
      continue;
    }

    if (choice === "network") {
      const netCfg = await promptNetworkGroup(draft);
      if (netCfg) {
        draft = { ...draft, ...netCfg };
        dirty = true;
      }
      continue;
    }

    if (choice === "cors") {
      const nextCors = await p.text({
        message: "ระบุ CORS_ORIGINS คั่นด้วยเครื่องหมายจุลภาค (เว้นว่างเพื่ออนุญาตทุกโดเมน *)",
        placeholder: "เช่น https://app.yourmill.com,http://localhost:8080",
        initialValue: draft.CORS_ORIGINS || "",
      });
      if (!p.isCancel(nextCors)) {
        draft.CORS_ORIGINS = (nextCors || "").trim();
        dirty = true;
      }
      continue;
    }

    if (choice === "database") {
      const dbCfg = await promptDatabaseGroup(draft);
      if (dbCfg) {
        resetLocalVolume = dbCfg.__resetLocalVolume || null;
        const { __resetLocalVolume: _ignored, ...cleanDb } = dbCfg;
        draft = { ...draft, ...cleanDb };
        dirty = true;
      }
      continue;
    }

    if (choice === "auto_backup") {
      const bCfg = await promptAutoBackupGroup(draft);
      if (bCfg) {
        draft = { ...draft, ...bCfg };
        dirty = true;
      }
      continue;
    }

    if (choice === "image_source") {
      const iCfg = await promptImageSourceGroup(draft);
      if (iCfg) {
        draft = { ...draft, ...iCfg };
        dirty = true;
      }
      continue;
    }

    if (choice === "security") {
      const secAction = await p.select({
        message: "เลือกค่าความปลอดภัยที่ต้องการแก้ไข",
        options: [
          { value: "bootstrap", label: "ตั้งค่า / สุ่มใหม่ / ปิด Bootstrap Token" },
          { value: "jwt", label: "สุ่ม JWT_SECRET ใหม่ (ผู้ใช้ที่ล็อกอินอยู่จะต้องเข้าสู่ระบบใหม่)" },
          { value: "ttl", label: "แก้ไขอายุ Token (Access TTL / Refresh Days)" },
          { value: "back", label: "ย้อนกลับ" },
        ],
      });
      if (p.isCancel(secAction) || secAction === "back") continue;

      if (secAction === "bootstrap") {
        const mode = await p.select({
          message: "จัดการ BOOTSTRAP_TOKEN",
          options: [
            { value: "auto", label: "สุ่ม Token ใหม่ (32 ตัวอักษร)" },
            { value: "custom", label: "กำหนด Token เอง" },
            { value: "disable", label: "ปิดการใช้งาน (เว้นว่าง)" },
          ],
        });
        if (p.isCancel(mode)) continue;
        if (mode === "auto") {
          draft.BOOTSTRAP_TOKEN = generateSecret(32);
          dirty = true;
          p.log.info("สุ่ม BOOTSTRAP_TOKEN ใหม่แล้ว");
        } else if (mode === "custom") {
          const val = await p.text({
            message: "กรอก BOOTSTRAP_TOKEN",
            validate: (v) => (!v || v.trim().length < 8 ? "ควรมีอย่างน้อย 8 ตัวอักษร" : undefined),
          });
          if (!p.isCancel(val)) {
            draft.BOOTSTRAP_TOKEN = val.trim();
            dirty = true;
          }
        } else {
          draft.BOOTSTRAP_TOKEN = "";
          dirty = true;
        }
      } else if (secAction === "jwt") {
        const ok = await p.confirm({
          message: "ยืนยันสุ่ม JWT_SECRET ใหม่? (ทุกเครื่องที่เชื่อมต่ออยู่จะต้องรีเฟรช/ล็อกอินใหม่)",
          initialValue: false,
        });
        if (!p.isCancel(ok) && ok) {
          draft.JWT_SECRET = generateSecret(48);
          dirty = true;
          p.log.info("สุ่ม JWT_SECRET ใหม่ (48 ตัวอักษร) แล้ว");
        }
      } else if (secAction === "ttl") {
        const accessTtl = await p.text({
          message: "ACCESS_TOKEN_TTL_SECS (วินาที, ขั้นต่ำ 60)",
          initialValue: draft.ACCESS_TOKEN_TTL_SECS || "900",
          validate: (v) => (Number(v) < 60 || !Number.isInteger(Number(v)) ? "ต้องเป็นจำนวนเต็ม >= 60" : undefined),
        });
        if (p.isCancel(accessTtl)) continue;
        const refreshDays = await p.text({
          message: "REFRESH_TOKEN_TTL_DAYS (วัน, ขั้นต่ำ 1)",
          initialValue: draft.REFRESH_TOKEN_TTL_DAYS || "30",
          validate: (v) => (Number(v) < 1 || !Number.isInteger(Number(v)) ? "ต้องเป็นจำนวนเต็ม >= 1" : undefined),
        });
        if (p.isCancel(refreshDays)) continue;
        draft.ACCESS_TOKEN_TTL_SECS = accessTtl.trim();
        draft.REFRESH_TOKEN_TTL_DAYS = refreshDays.trim();
        dirty = true;
      }
      continue;
    }

    if (choice === "logging") {
      const fmt = await p.select({
        message: "รูปแบบ Log (LOG_FORMAT)",
        options: [
          { value: "json", label: "json (แนะนำสำหรับ Docker / Production)" },
          { value: "pretty", label: "pretty (อ่านง่ายใน Terminal)" },
        ],
        initialValue: draft.LOG_FORMAT || "json",
      });
      if (p.isCancel(fmt)) continue;

      const rustLog = await p.text({
        message: "ระดับ Log (RUST_LOG)",
        initialValue: draft.RUST_LOG || "the_rice_server=info,tower_http=info",
      });
      if (p.isCancel(rustLog)) continue;

      draft.LOG_FORMAT = fmt;
      draft.RUST_LOG = (rustLog || "the_rice_server=info,tower_http=info").trim();
      dirty = true;
      continue;
    }

    if (choice === "save") {
      // Save .env.docker & Caddyfile if needed, then apply via docker compose up -d
      const modeChanged =
        originalEnv.PROXY_MODE !== draft.PROXY_MODE || originalEnv.DB_MODE !== draft.DB_MODE;

      if (modeChanged || resetLocalVolume) {
        p.log.step("กำลังหยุดบริการเดิมเพื่อสลับโหมด/รีเซ็ตตามการตั้งค่าใหม่...");
        await runCompose(originalEnv, ["down"], { inheritStdio: false });
      }
      if (resetLocalVolume) {
        const rmRes = removeDockerVolume(resetLocalVolume);
        if (rmRes.ok) {
          p.log.success(`ลบ Volume ${resetLocalVolume} เรียบร้อยแล้ว`);
        } else {
          p.log.warn(`ไม่สามารถลบ Volume ${resetLocalVolume}: ${rmRes.message}`);
        }
      }

      saveDockerEnv(draft);
      p.log.success("บันทึกไฟล์ .env.docker เรียบร้อยแล้ว");

      if (draft.PROXY_MODE === "https" && draft.PUBLIC_DOMAIN) {
        const caddyPath = writeCaddyfile(draft.PUBLIC_DOMAIN, draft.CADDY_EMAIL || "");
        p.log.success(`อัปเดตไฟล์ Caddyfile แล้วที่ ${caddyPath}`);
      }

      p.log.step("กำลังรีสตาร์ทบริการ Docker ด้วยการตั้งค่าใหม่...");
      const upRes = await runCompose(draft, ["up", "-d", "--force-recreate"], { inheritStdio: true });
      if (!upRes.ok) {
        p.log.error(`ไม่สามารถเปิดบริการได้ (exit code ${upRes.code})`);
        const apiLogs = await runCompose(draft, ["logs", "--tail=25", "api"], { inheritStdio: false });
        if (apiLogs.stdout.trim() || apiLogs.stderr.trim()) {
          p.note((apiLogs.stdout || apiLogs.stderr).trim(), "Log ล่าสุดของ therice-api");
        }
        return;
      }

      const healthUrl = getLocalHealthUrl(draft);
      const spin = p.spinner();
      spin.start(`รอตรวจสอบสุขภาพเซิร์ฟเวอร์ (${healthUrl})...`);
      const health = await waitForHealth(healthUrl, 60000, 2000);
      if (health.ok) {
        spin.stop(`บันทึกและเปิดใช้งานการตั้งค่าใหม่สำเร็จ! (${getPublicAccessUrl(draft)})`);
      } else {
        spin.stop(`Container เริ่มทำงานแล้ว แต่ยังไม่ตอบ /health: ${health.message}`);
      }
      return;
    }
  }
}
