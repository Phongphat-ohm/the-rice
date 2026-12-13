import * as p from "@clack/prompts";
import {
  buildDatabaseUrl,
  generateSecret,
  getLocalHealthUrl,
  getPublicAccessUrl,
  loadDockerEnv,
  maskDatabaseUrl,
  normalizeDockerHost,
  rewriteDatabaseUrlForDocker,
  saveDockerEnv,
  writeCaddyfile,
} from "./env.mjs";
import {
  checkPortAvailable,
  findLocalPostgresVolume,
  removeDockerVolume,
  runCompose,
  testPostgresConnection,
  waitForHealth,
} from "./docker.mjs";
import {
  allowUfwHttpHttps,
  detectLinuxUfw,
  getLanIps,
  getPublicIp,
  verifyDomainDns,
} from "./network.mjs";
import { printStationOnboardingCard, runBootstrapMill } from "./operations.mjs";

function isCancelled(value) {
  if (p.isCancel(value)) {
    p.cancel("ยกเลิกการตั้งค่าแล้ว");
    return true;
  }
  return false;
}

/**
 * Image delivery mode: Pre-built from GHCR (~30s) or Local Source Build.
 */
export async function promptImageSourceGroup(existingEnv) {
  const source = await p.select({
    message: "เลือกแหล่ง Docker Image ที่ต้องการใช้งาน",
    options: [
      {
        value: "prebuilt",
        label: "Pre-built Image สำเร็จรูปจาก GHCR (แนะนำ — ติดตั้งเสร็จใน ~30 วินาที)",
        hint: "ไม่ต้องคอมไพล์ Rust ใช้ได้แม้บน VPS RAM 1 GB",
      },
      {
        value: "build",
        label: "Build Image จากซอร์สโค้ดบนเครื่องนี้",
        hint: "เหมาะสำหรับนักพัฒนาที่แก้ไขโค้ดเอง (ครั้งแรกใช้เวลา 3-8 นาที)",
      },
    ],
    initialValue: existingEnv?.IMAGE_SOURCE === "build" ? "build" : "prebuilt",
  });
  if (isCancelled(source)) return null;

  if (source === "prebuilt") {
    const apiImage = existingEnv?.API_IMAGE || "ghcr.io/phongphat-ohm/the-rice-api:latest";
    const webImage = existingEnv?.WEB_IMAGE || "ghcr.io/phongphat-ohm/the-rice-web:latest";
    return {
      IMAGE_SOURCE: "prebuilt",
      API_IMAGE: apiImage,
      WEB_IMAGE: webImage,
    };
  }

  return {
    IMAGE_SOURCE: "build",
    API_IMAGE: existingEnv?.API_IMAGE || "the-rice-api:local",
    WEB_IMAGE: existingEnv?.WEB_IMAGE || "the-rice-web:local",
  };
}

/**
 * Automated daily PostgreSQL backup configuration.
 */
export async function promptAutoBackupGroup(existingEnv) {
  const enableBackup = await p.select({
    message: "ต้องการเปิดระบบสำรองฐานข้อมูลอัตโนมัติทุกวัน (Auto Daily Backup) หรือไม่?",
    options: [
      {
        value: "true",
        label: "เปิดใช้งาน (แนะนำ — สำรองทุกคืนตี 02:00 ลง deploy/backups/ เป็น .sql.gz)",
      },
      {
        value: "false",
        label: "ปิดไว้ก่อน (ใช้การกดสำรองเองจากเมนู Backup/Restore)",
      },
    ],
    initialValue: existingEnv?.AUTO_BACKUP_ENABLED === "false" ? "false" : "true",
  });
  if (isCancelled(enableBackup)) return null;

  if (enableBackup === "false") {
    return {
      AUTO_BACKUP_ENABLED: "false",
      BACKUP_CRON: existingEnv?.BACKUP_CRON || "0 2 * * *",
      BACKUP_RETENTION_DAYS: existingEnv?.BACKUP_RETENTION_DAYS || "14",
    };
  }

  const retention = await p.text({
    message: "เก็บไฟล์สำรองอัตโนมัติย้อนหลังกี่วัน? (ไฟล์เก่ากว่านี้จะถูกลบอัตโนมัติ)",
    initialValue: existingEnv?.BACKUP_RETENTION_DAYS || "14",
    validate: (v) => {
      const n = Number((v || "").trim());
      return !Number.isInteger(n) || n < 1 || n > 365 ? "กรุณากรอกจำนวนวัน 1 - 365" : undefined;
    },
  });
  if (isCancelled(retention)) return null;

  return {
    AUTO_BACKUP_ENABLED: "true",
    BACKUP_CRON: existingEnv?.BACKUP_CRON || "0 2 * * *",
    BACKUP_RETENTION_DAYS: retention.trim(),
  };
}

/**
 * Group 1: Configure PostgreSQL (External with live test + retry loop, or Docker Postgres 16).
 */
export async function promptDatabaseGroup(existingEnv) {
  p.log.step("ฐานข้อมูล PostgreSQL");

  let dbChoice = await p.select({
    message: "คุณมีฐานข้อมูล PostgreSQL อยู่แล้วหรือไม่?",
    options: [
      {
        value: "external",
        label: "มีฐานข้อมูลอยู่แล้ว (External PostgreSQL)",
        hint: "กรอกข้อมูลเชื่อมต่อและทดสอบการเชื่อมต่อทันที",
      },
      {
        value: "local",
        label: "ยังไม่มี — สร้าง PostgreSQL 16 ใน Docker อัตโนมัติ",
        hint: "สะดวกที่สุด เก็บข้อมูลใน Docker Volume",
      },
    ],
    initialValue: existingEnv?.DB_MODE === "external" ? "external" : "local",
  });
  if (isCancelled(dbChoice)) return null;

  if (dbChoice === "external") {
    let databaseUrl = existingEnv?.DB_MODE === "external" ? existingEnv.DATABASE_URL || "" : "";
    let needInput = true;

    while (dbChoice === "external") {
      if (needInput) {
        const inputMode = await p.select({
          message: "ต้องการกรอกข้อมูลเชื่อมต่อฐานข้อมูลแบบไหน?",
          options: [
            {
              value: "fields",
              label: "กรอกแยกทีละช่อง (Host, Port, User, Password, Database)",
            },
            {
              value: "url",
              label: "วาง Connection URL เต็ม (postgres://...)",
            },
          ],
        });
        if (isCancelled(inputMode)) return null;

        if (inputMode === "url") {
          const rawUrl = await p.text({
            message: "วาง DATABASE_URL",
            placeholder: "postgres://user:pass@host:5432/therice?sslmode=require",
            initialValue: databaseUrl,
            validate: (v) =>
              !v || (!v.startsWith("postgres://") && !v.startsWith("postgresql://"))
                ? "ต้องขึ้นต้นด้วย postgres:// หรือ postgresql://"
                : undefined,
          });
          if (isCancelled(rawUrl)) return null;

          const rewritten = rewriteDatabaseUrlForDocker(rawUrl);
          if (rewritten.rewritten) {
            const useDockerHost = await p.confirm({
              message:
                "ตรวจพบ localhost/127.0.0.1 — ต้องการแปลงเป็น host.docker.internal เพื่อให้ Container เชื่อมต่อ DB บนเครื่อง Host ได้หรือไม่?",
              initialValue: true,
            });
            if (isCancelled(useDockerHost)) return null;
            databaseUrl = useDockerHost ? rewritten.url : rawUrl.trim();
          } else {
            databaseUrl = rawUrl.trim();
          }
        } else {
          const rawHost = await p.text({
            message: "Host / IP ของ PostgreSQL",
            placeholder: "เช่น db.example.com หรือ 192.168.1.10 หรือ host.docker.internal",
            validate: (v) => (!v || !v.trim() ? "กรุณากรอก Host" : undefined),
          });
          if (isCancelled(rawHost)) return null;

          let finalHost = rawHost.trim();
          const norm = normalizeDockerHost(finalHost);
          if (norm.rewritten) {
            const useDockerHost = await p.confirm({
              message:
                "คุณกรอก localhost/127.0.0.1 — ต้องการแปลงเป็น host.docker.internal เพื่อให้ Docker Container เชื่อมต่อ DB บนเครื่องนี้ได้หรือไม่?",
              initialValue: true,
            });
            if (isCancelled(useDockerHost)) return null;
            if (useDockerHost) finalHost = norm.host;
          }

          const port = await p.text({
            message: "Port",
            initialValue: "5432",
            validate: (v) =>
              !/^\d+$/.test((v || "").trim()) ? "กรุณากรอกหมายเลขพอร์ตเป็นตัวเลข" : undefined,
          });
          if (isCancelled(port)) return null;

          const dbName = await p.text({
            message: "ชื่อฐานข้อมูล (Database Name)",
            placeholder: "เช่น therice",
            validate: (v) => (!v || !v.trim() ? "กรุณากรอกชื่อฐานข้อมูล" : undefined),
          });
          if (isCancelled(dbName)) return null;

          const dbUser = await p.text({
            message: "ชื่อผู้ใช้ (Username)",
            placeholder: "เช่น postgres",
            validate: (v) => (!v || !v.trim() ? "กรุณากรอกชื่อผู้ใช้" : undefined),
          });
          if (isCancelled(dbUser)) return null;

          const dbPass = await p.password({
            message: "รหัสผ่าน (Password)",
          });
          if (isCancelled(dbPass)) return null;

          const sslMode = await p.select({
            message: "โหมด SSL (sslmode)",
            options: [
              { value: "prefer", label: "prefer (ใช้ SSL ถ้าเซิร์ฟเวอร์รองรับ)" },
              { value: "require", label: "require (บังคับ SSL — แนะนำสำหรับ Cloud DB)" },
              { value: "disable", label: "disable (ไม่ใช้ SSL — สำหรับ LAN / Local DB)" },
            ],
            initialValue: "prefer",
          });
          if (isCancelled(sslMode)) return null;

          databaseUrl = buildDatabaseUrl({
            host: finalHost,
            port: port.trim(),
            user: dbUser.trim(),
            password: dbPass || "",
            dbName: dbName.trim(),
            sslMode,
          });
        }
      }

      const spin = p.spinner();
      spin.start(`กำลังทดสอบการเชื่อมต่อฐานข้อมูล (${maskDatabaseUrl(databaseUrl)})...`);
      const testRes = await testPostgresConnection(databaseUrl);

      if (testRes.ok) {
        spin.stop(`เชื่อมต่อฐานข้อมูลสำเร็จ! (${testRes.message})`);
        return {
          DB_MODE: "external",
          DATABASE_URL: databaseUrl,
        };
      }

      spin.stop("เชื่อมต่อฐานข้อมูลไม่สำเร็จ");
      p.log.error(testRes.message);

      const nextAction = await p.select({
        message: "ต้องการทำอย่างไรต่อ?",
        options: [
          { value: "retry", label: "ลองทดสอบการเชื่อมต่ออีกครั้ง (Retry)" },
          { value: "edit", label: "แก้ไขข้อมูลการเชื่อมต่อใหม่ (Edit)" },
          {
            value: "switch_local",
            label: "เปลี่ยนไปสร้าง PostgreSQL 16 ใน Docker แทน",
          },
          { value: "cancel", label: "ยกเลิกการตั้งค่า" },
        ],
      });
      if (isCancelled(nextAction) || nextAction === "cancel") return null;

      if (nextAction === "retry") {
        needInput = false;
      } else if (nextAction === "edit") {
        needInput = true;
      } else if (nextAction === "switch_local") {
        dbChoice = "local";
      }
    }
  }

  // Local Docker PostgreSQL 16 setup
  const pgDb = await p.text({
    message: "ชื่อฐานข้อมูลที่จะสร้างใน Docker",
    initialValue: existingEnv?.POSTGRES_DB || "therice",
    validate: (v) =>
      !/^[a-zA-Z0-9_]+$/.test((v || "").trim())
        ? "ใช้ได้เฉพาะตัวอักษรภาษาอังกฤษ ตัวเลข และ _"
        : undefined,
  });
  if (isCancelled(pgDb)) return null;

  const pgUser = await p.text({
    message: "ชื่อผู้ใช้ PostgreSQL",
    initialValue: existingEnv?.POSTGRES_USER || "therice",
    validate: (v) =>
      !/^[a-zA-Z0-9_]+$/.test((v || "").trim())
        ? "ใช้ได้เฉพาะตัวอักษรภาษาอังกฤษ ตัวเลข และ _"
        : undefined,
  });
  if (isCancelled(pgUser)) return null;

  const pwMode = await p.select({
    message: "รหัสผ่านฐานข้อมูล PostgreSQL",
    options: [
      ...(existingEnv?.POSTGRES_PASSWORD
        ? [{ value: "keep", label: "ใช้รหัสผ่านเดิมที่บันทึกไว้" }]
        : []),
      { value: "auto", label: "สุ่มรหัสผ่านความปลอดภัยสูงให้อัตโนมัติ (แนะนำ)" },
      { value: "custom", label: "กำหนดรหัสผ่านเอง" },
    ],
    initialValue: existingEnv?.POSTGRES_PASSWORD ? "keep" : "auto",
  });
  if (isCancelled(pwMode)) return null;

  let pgPassword;
  if (pwMode === "keep") {
    pgPassword = existingEnv.POSTGRES_PASSWORD;
  } else if (pwMode === "auto") {
    pgPassword = generateSecret(24);
    p.log.info("สร้างรหัสผ่านฐานข้อมูลอัตโนมัติแล้ว (จะบันทึกไว้ใน .env.docker)");
  } else {
    const customPw = await p.password({
      message: "กรอกรหัสผ่านฐานข้อมูล (อย่างน้อย 8 ตัวอักษร)",
      validate: (v) => (!v || v.length < 8 ? "ต้องมีอย่างน้อย 8 ตัวอักษร" : undefined),
    });
    if (isCancelled(customPw)) return null;
    pgPassword = customPw;
  }

  const databaseUrl = buildDatabaseUrl({
    host: "postgres",
    port: "5432",
    user: pgUser.trim(),
    password: pgPassword,
    dbName: pgDb.trim(),
    sslMode: "disable",
  });

  // Guard against stale Postgres volume holding old credentials
  let resetLocalVolume = null;
  const existingVol = findLocalPostgresVolume();
  const credentialsChanged =
    !existingEnv ||
    existingEnv.DB_MODE !== "local" ||
    existingEnv.POSTGRES_DB !== pgDb.trim() ||
    existingEnv.POSTGRES_USER !== pgUser.trim() ||
    existingEnv.POSTGRES_PASSWORD !== pgPassword;

  if (existingVol && credentialsChanged) {
    p.log.warn(
      `ตรวจพบ Volume ฐานข้อมูลเดิม (${existingVol}) แต่ชื่อผู้ใช้/รหัสผ่าน/ชื่อ DB เปลี่ยนไปจากเดิม`
    );
    const volAction = await p.select({
      message: "PostgreSQL จะไม่เปลี่ยนรหัสผ่านใน Volume เดิม ต้องการทำอย่างไร?",
      options: [
        {
          value: "reset",
          label: "ลบ Volume เดิมและสร้างฐานข้อมูลใหม่ให้ตรงกับค่าที่ตั้ง (แนะนำหากเป็น DB ทดสอบ)",
        },
        {
          value: "keep",
          label: "เก็บ Volume เดิมไว้ (ต้องใช้ชื่อผู้ใช้/รหัสผ่านเดิมที่เคยสร้างไว้)",
        },
      ],
      initialValue: "reset",
    });
    if (isCancelled(volAction)) return null;
    if (volAction === "reset") {
      resetLocalVolume = existingVol;
    }
  }

  return {
    DB_MODE: "local",
    POSTGRES_DB: pgDb.trim(),
    POSTGRES_USER: pgUser.trim(),
    POSTGRES_PASSWORD: pgPassword,
    DATABASE_URL: databaseUrl,
    __resetLocalVolume: resetLocalVolume,
  };
}

/**
 * Group 2: Network mode — VPS Auto-HTTPS (DNS check + UFW), Cloudflare Tunnel, or LAN/Localhost HTTP.
 */
export async function promptNetworkGroup(existingEnv) {
  p.log.step("รูปแบบการเข้าถึง โดเมน และ HTTPS");

  const modeChoice = await p.select({
    message: "เลือกรูปแบบการเข้าถึงเซิร์ฟเวอร์",
    options: [
      {
        value: "https",
        label: "VPS + โดเมน (Auto HTTPS ด้วย Caddy — ชี้ DNS A Record แล้วใช้งานได้เลย)",
        hint: "ตรวจ Public IP, ตรวจ DNS สด, เปิด Firewall UFW และออก SSL อัตโนมัติ",
      },
      {
        value: "tunnel",
        label: "เครื่องในโรงสีหลัง Router / ไม่มี Public IP (Cloudflare Tunnel)",
        hint: "ไม่ต้อง Forward Port แค่วาง Tunnel Token ก็ได้ HTTPS ทันที",
      },
      {
        value: "http",
        label: "ใช้งานในวง LAN / Localhost (HTTP พอร์ตเดียวผ่าน Nginx)",
        hint: "เข้าผ่าน http://localhost:<port> หรือ LAN IP (รองรับต่อหลัง Proxy ภายนอกด้วย)",
      },
    ],
    initialValue: existingEnv?.PROXY_MODE || "http",
  });
  if (isCancelled(modeChoice)) return null;

  // --- Mode 1: VPS + Domain (Caddy Auto-HTTPS + Public IP + Live DNS Check + UFW) ---
  if (modeChoice === "https") {
    const ipSpin = p.spinner();
    ipSpin.start("กำลังตรวจหา Public IPv4 ของเซิร์ฟเวอร์นี้...");
    const publicIp = await getPublicIp();
    if (publicIp) {
      ipSpin.stop(`ตรวจพบ Public IP ของเครื่องนี้: ${publicIp}`);
    } else {
      ipSpin.stop("ไม่สามารถดึง Public IP อัตโนมัติได้ (สามารถกรอกโดเมนและดำเนินการต่อได้)");
    }

    let domain = existingEnv?.PUBLIC_DOMAIN || "";
    while (true) {
      const rawDomain = await p.text({
        message: "กรอกชื่อโดเมนที่ต้องการใช้งาน (เช่น mill.example.com)",
        placeholder: "mill.example.com",
        initialValue: domain,
        validate: (v) => {
          const s = (v || "").trim();
          if (!s) return "กรุณากรอกชื่อโดเมน";
          if (s.includes("://") || s.includes("/") || /\s/.test(s) || !s.includes(".")) {
            return "กรุณากรอกเฉพาะชื่อโดเมน เช่น mill.example.com (ไม่ต้องใส่ https:// หรือ /)";
          }
          return undefined;
        },
      });
      if (isCancelled(rawDomain)) return null;
      domain = rawDomain.trim().toLowerCase();

      if (publicIp) {
        p.note(
          [
            `Type  : A`,
            `Name  : ${domain}`,
            `Value : ${publicIp}`,
            `TTL   : Auto / 300`,
          ].join("\n"),
          "ตั้งค่า DNS Record ที่ผู้ให้บริการโดเมนของคุณ"
        );
      }

      // Live DNS verification loop
      let dnsDone = false;
      while (!dnsDone) {
        const dnsSpin = p.spinner();
        dnsSpin.start(`กำลังตรวจสอบ DNS A Record ของ ${domain}...`);
        const dnsRes = await verifyDomainDns(domain, publicIp);

        if (dnsRes.matched) {
          dnsSpin.stop(
            `DNS พร้อมแล้ว! ${domain} ชี้มาที่ ${dnsRes.resolvedIps.join(", ")}`
          );
          dnsDone = true;
          break;
        }

        dnsSpin.stop("DNS ยังไม่ชี้มาที่เครื่องนี้");
        if (dnsRes.resolvedIps.length > 0) {
          p.log.warn(
            `${domain} ปัจจุบันชี้ไปที่: ${dnsRes.resolvedIps.join(", ")} (คาดหวัง: ${publicIp || "IP เครื่องนี้"})`
          );
        } else {
          p.log.warn(`ยังไม่พบ A Record สำหรับ ${domain} (${dnsRes.error || "NXDOMAIN"})`);
        }

        const dnsAction = await p.select({
          message: "ต้องการทำอย่างไรต่อ?",
          options: [
            { value: "retry", label: "ตรวจสอบ DNS อีกครั้ง (Retry — หลังอัปเดต DNS แล้ว)" },
            { value: "edit", label: "แก้ไขชื่อโดเมน" },
            { value: "skip", label: "ข้ามการตรวจ DNS และดำเนินการต่อ (Caddy จะออก SSL เมื่อ DNS พร้อม)" },
          ],
        });
        if (isCancelled(dnsAction)) return null;
        if (dnsAction === "edit") {
          break; // break inner loop to re-enter domain
        }
        if (dnsAction === "skip") {
          dnsDone = true;
        }
      }
      if (dnsDone) break;
    }

    // Check ports 80 & 443 and Linux UFW
    const p80 = await checkPortAvailable(80);
    const p443 = await checkPortAvailable(443);
    if (!p80.available || !p443.available) {
      p.log.warn(
        `คำเตือน: พอร์ต ${!p80.available ? "80 " : ""}${!p443.available ? "443" : ""} กำลังถูกใช้งานอยู่ (หากเป็น therice-caddy เดิมจะถูกแทนที่อัตโนมัติ แต่ถ้าเป็น Nginx/Apache อื่นกรุณาหยุดก่อน)`
      );
    }

    const ufw = detectLinuxUfw();
    if (ufw.available && ufw.active) {
      const openUfw = await p.confirm({
        message: "ตรวจพบ Linux Firewall (UFW) เปิดอยู่ — ต้องการเปิดพอร์ต 80 และ 443 ให้อัตโนมัติหรือไม่?",
        initialValue: true,
      });
      if (!isCancelled(openUfw) && openUfw) {
        const r = allowUfwHttpHttps();
        if (r.ok) p.log.success(r.message);
        else p.log.warn(`เปิดพอร์ต UFW ไม่สำเร็จ: ${r.message}`);
      }
    }

    const email = await p.text({
      message: "อีเมลสำหรับแจ้งเตือนใบรับรอง Let's Encrypt (ไม่บังคับ)",
      placeholder: "admin@example.com (หรือกด Enter เพื่อข้าม)",
      initialValue: existingEnv?.CADDY_EMAIL || "",
    });
    if (isCancelled(email)) return null;

    return {
      PROXY_MODE: "https",
      PUBLIC_DOMAIN: domain,
      CADDY_EMAIL: (email || "").trim(),
      CLOUDFLARE_TUNNEL_TOKEN: "",
      HOST_PORT: "443",
      CORS_ORIGINS: `https://${domain}`,
    };
  }

  // --- Mode 2: Cloudflare Tunnel (Behind Router / CGNAT, Zero Port Forwarding) ---
  if (modeChoice === "tunnel") {
    p.note(
      [
        "ขั้นตอนฝั่ง Cloudflare Zero Trust (ทำครั้งเดียว):",
        "1. เข้า Cloudflare One -> Networks -> Tunnels -> Create a tunnel (Cloudflared)",
        "2. คัดลอก Tunnel Token มาวางด้านล่าง",
        "3. ในแท็บ Public Hostname เพิ่มโดเมนของคุณ แล้วชี้ Service ไปที่:",
        "   Type: HTTP  |  URL: web:80",
      ].join("\n"),
      "วิธีตั้งค่า Cloudflare Tunnel (ไม่ต้อง Forward Port)"
    );

    const rawDomain = await p.text({
      message: "ชื่อโดเมนที่ผูกไว้ใน Cloudflare Tunnel (เช่น mill.example.com)",
      placeholder: "mill.example.com",
      initialValue: existingEnv?.PUBLIC_DOMAIN || "",
      validate: (v) => {
        const s = (v || "").trim();
        if (!s) return "กรุณากรอกชื่อโดเมน";
        if (s.includes("://") || s.includes("/") || /\s/.test(s) || !s.includes(".")) {
          return "กรุณากรอกเฉพาะชื่อโดเมน เช่น mill.example.com";
        }
        return undefined;
      },
    });
    if (isCancelled(rawDomain)) return null;
    const domain = rawDomain.trim().toLowerCase();

    const token = await p.password({
      message: existingEnv?.CLOUDFLARE_TUNNEL_TOKEN
        ? "วาง Cloudflare Tunnel Token ใหม่ (หรือกด Enter เพื่อใช้ Token เดิม)"
        : "วาง Cloudflare Tunnel Token",
      validate: (v) => {
        if (!v && existingEnv?.CLOUDFLARE_TUNNEL_TOKEN) return undefined;
        return !v || v.trim().length < 20 ? "กรุณาวาง Tunnel Token ให้ครบถ้วน" : undefined;
      },
    });
    if (isCancelled(token)) return null;

    const finalToken = token && token.trim() ? token.trim() : existingEnv.CLOUDFLARE_TUNNEL_TOKEN;
    return {
      PROXY_MODE: "tunnel",
      PUBLIC_DOMAIN: domain,
      CADDY_EMAIL: "",
      CLOUDFLARE_TUNNEL_TOKEN: finalToken,
      HOST_PORT: "443",
      CORS_ORIGINS: `https://${domain}`,
    };
  }

  // --- Mode 3: Localhost / LAN HTTP ---
  const rawDomain = await p.text({
    message: "ชื่อโดเมน (ไม่บังคับ — เว้นว่างเพื่อเข้าผ่าน localhost / LAN IP)",
    placeholder: "กด Enter เพื่อข้าม",
    initialValue: existingEnv?.PROXY_MODE === "http" ? existingEnv?.PUBLIC_DOMAIN || "" : "",
  });
  if (isCancelled(rawDomain)) return null;
  const domain = (rawDomain || "").trim().toLowerCase();

  const hostPort = await p.text({
    message: "พอร์ตสำหรับเข้าใช้งาน Web & API บนเครื่องนี้",
    initialValue: existingEnv?.PROXY_MODE === "http" ? existingEnv?.HOST_PORT || "8080" : "8080",
    validate: (v) => {
      const n = Number((v || "").trim());
      if (!Number.isInteger(n) || n < 1 || n > 65535) {
        return "กรุณากรอกพอร์ตระหว่าง 1 - 65535";
      }
      return undefined;
    },
  });
  if (isCancelled(hostPort)) return null;

  const cleanPort = hostPort.trim();
  const origin = cleanPort === "80" ? "http://localhost" : `http://localhost:${cleanPort}`;
  const lanOrigins = getLanIps().map((ip) =>
    cleanPort === "80" ? `http://${ip}` : `http://${ip}:${cleanPort}`
  );
  const corsList = [origin, `http://127.0.0.1:${cleanPort}`, ...lanOrigins];
  if (domain) {
    corsList.unshift(`https://${domain}`, `http://${domain}`);
  }

  return {
    PROXY_MODE: "http",
    PUBLIC_DOMAIN: domain,
    CADDY_EMAIL: "",
    CLOUDFLARE_TUNNEL_TOKEN: "",
    HOST_PORT: cleanPort,
    CORS_ORIGINS: Array.from(new Set(corsList)).join(","),
  };
}

/**
 * Security & Web View options.
 */
async function promptSecurityGroup(existingEnv) {
  p.log.step("ความปลอดภัยและสิทธิ์การใช้งานหน้าเว็บ");

  let jwtSecret = existingEnv?.JWT_SECRET || "";
  if (jwtSecret.length >= 32) {
    const keepJwt = await p.confirm({
      message: "คงค่า JWT_SECRET เดิมไว้หรือไม่? (แนะนำ เพื่อไม่ให้ผู้ใช้ที่ล็อกอินอยู่หลุดเซสชัน)",
      initialValue: true,
    });
    if (isCancelled(keepJwt)) return null;
    if (!keepJwt) jwtSecret = generateSecret(48);
  } else {
    jwtSecret = generateSecret(48);
    p.log.info("สุ่มรหัสลับ JWT_SECRET (48 ตัวอักษร) ให้อัตโนมัติแล้ว");
  }

  const webWrite = await p.select({
    message: "สิทธิ์การใช้งานผ่านหน้าเว็บ (Web View)",
    options: [
      {
        value: "false",
        label: "ดูรายงานและข้อมูลเท่านั้น (Read-Only — แนะนำ)",
        hint: "ปลอดภัยกว่า เหมาะสำหรับผู้บริหารดูผ่านมือถือ/เบราว์เซอร์",
      },
      {
        value: "true",
        label: "อนุญาตให้แก้ไขข้อมูลผ่านหน้าเว็บได้ (Read/Write)",
        hint: "เฉพาะบัญชีที่มีสิทธิ์ตาม RBAC เท่านั้น",
      },
    ],
    initialValue: existingEnv?.WEB_WRITE_ENABLED === "true" ? "true" : "false",
  });
  if (isCancelled(webWrite)) return null;

  const useBootstrapToken = await p.select({
    message: "ต้องการตั้ง Bootstrap Token เพื่อป้องกันการเรียก /api/v1/setup/bootstrap โดยไม่ได้รับอนุญาตหรือไม่?",
    options: [
      { value: "auto", label: "สุ่ม Bootstrap Token ให้อัตโนมัติ (แนะนำ)" },
      ...(existingEnv?.BOOTSTRAP_TOKEN
        ? [{ value: "keep", label: "ใช้ Bootstrap Token เดิม" }]
        : []),
      { value: "none", label: "ไม่ตั้ง (ใช้เฉพาะในเครือข่ายปิด)" },
    ],
    initialValue: existingEnv?.BOOTSTRAP_TOKEN ? "keep" : "auto",
  });
  if (isCancelled(useBootstrapToken)) return null;

  let bootstrapToken = "";
  if (useBootstrapToken === "keep") bootstrapToken = existingEnv.BOOTSTRAP_TOKEN;
  else if (useBootstrapToken === "auto") bootstrapToken = generateSecret(32);

  const logFormat = await p.select({
    message: "รูปแบบ Log ของเซิร์ฟเวอร์",
    options: [
      { value: "json", label: "json (แนะนำสำหรับ Docker / Production)" },
      { value: "pretty", label: "pretty (อ่านง่ายในหน้าจอ Terminal)" },
    ],
    initialValue: existingEnv?.LOG_FORMAT || "json",
  });
  if (isCancelled(logFormat)) return null;

  return {
    JWT_SECRET: jwtSecret,
    WEB_WRITE_ENABLED: webWrite,
    BOOTSTRAP_TOKEN: bootstrapToken,
    LOG_FORMAT: logFormat,
    RUST_LOG: "the_rice_server=info,tower_http=info",
    ACCESS_TOKEN_TTL_SECS: existingEnv?.ACCESS_TOKEN_TTL_SECS || "900",
    REFRESH_TOKEN_TTL_DAYS: existingEnv?.REFRESH_TOKEN_TTL_DAYS || "30",
    DB_MAX_CONNECTIONS: existingEnv?.DB_MAX_CONNECTIONS || "16",
    RUN_MIGRATIONS: "true",
  };
}

/**
 * Full Day-1 One-Stop Setup & Deploy Wizard.
 */
export async function runSetupWizard() {
  const existingEnv = loadDockerEnv();
  if (existingEnv) {
    p.log.info("พบไฟล์ตั้งค่า .env.docker เดิมอยู่แล้ว ค่าเดิมจะถูกแสดงเป็นตัวเลือกเริ่มต้น");
  }

  p.log.step("กลุ่มที่ 1/5: แหล่ง Docker Image");
  const imgCfg = await promptImageSourceGroup(existingEnv);
  if (!imgCfg) return;

  p.log.step("กลุ่มที่ 2/5: ฐานข้อมูลและระบบสำรองอัตโนมัติ");
  const dbCfg = await promptDatabaseGroup(existingEnv);
  if (!dbCfg) return;
  const backupCfg = await promptAutoBackupGroup(existingEnv);
  if (!backupCfg) return;

  p.log.step("กลุ่มที่ 3/5: เครือข่าย โดเมน และ HTTPS");
  const netCfg = await promptNetworkGroup(existingEnv);
  if (!netCfg) return;

  p.log.step("กลุ่มที่ 4/5: ความปลอดภัยและหน้าเว็บ");
  const secCfg = await promptSecurityGroup(existingEnv);
  if (!secCfg) return;

  const resetLocalVolume = dbCfg.__resetLocalVolume || null;
  const { __resetLocalVolume: _ignored, ...cleanDbCfg } = dbCfg;
  const merged = {
    ...imgCfg,
    ...cleanDbCfg,
    ...backupCfg,
    ...netCfg,
    ...secCfg,
  };

  p.log.step("กลุ่มที่ 5/5: ตรวจสอบสรุปและเริ่ม Deploy");
  const accessUrl = getPublicAccessUrl(merged);
  const proxyLabel =
    merged.PROXY_MODE === "https"
      ? `Caddy Auto-HTTPS (${merged.PUBLIC_DOMAIN})`
      : merged.PROXY_MODE === "tunnel"
      ? `Cloudflare Tunnel (${merged.PUBLIC_DOMAIN})`
      : `Nginx HTTP (พอร์ต ${merged.HOST_PORT}${merged.PUBLIC_DOMAIN ? `, โดเมน ${merged.PUBLIC_DOMAIN}` : ", localhost/LAN"})`;

  const summaryLines = [
    `แหล่ง Image   : ${merged.IMAGE_SOURCE === "prebuilt" ? "GHCR Pre-built (~30s)" : "Build จากซอร์สโค้ดในเครื่อง"}`,
    `ฐานข้อมูล     : ${
      merged.DB_MODE === "local"
        ? `Docker PostgreSQL 16 (db=${merged.POSTGRES_DB}, user=${merged.POSTGRES_USER})`
        : `External (${maskDatabaseUrl(merged.DATABASE_URL)})`
    }`,
    `Auto Backup   : ${
      merged.AUTO_BACKUP_ENABLED === "true"
        ? `เปิดใช้งาน (ทุกคืน 02:00, เก็บ ${merged.BACKUP_RETENTION_DAYS} วัน)`
        : "ปิด"
    }`,
    `โหมดเครือข่าย : ${proxyLabel}`,
    `URL เข้าใช้งาน : ${accessUrl}`,
    `Web View      : ${merged.WEB_WRITE_ENABLED === "true" ? "Read/Write" : "Read-Only"}`,
    `JWT Secret    : ******** (48+ chars)`,
    `Bootstrap Key : ${merged.BOOTSTRAP_TOKEN ? "เปิดใช้งาน (บันทึกใน .env.docker)" : "ไม่ได้ตั้ง"}`,
  ];
  p.note(summaryLines.join("\n"), "สรุปการตั้งค่าก่อน Deploy");

  const confirmDeploy = await p.confirm({
    message: "ยืนยันบันทึกไฟล์ตั้งค่าและเริ่ม Deploy บน Docker เลยหรือไม่?",
    initialValue: true,
  });
  if (isCancelled(confirmDeploy) || !confirmDeploy) {
    p.log.warn("ยกเลิกการ Deploy (ยังไม่ได้บันทึกไฟล์)");
    return;
  }

  if (existingEnv && existingEnv.PROXY_MODE !== merged.PROXY_MODE) {
    await runCompose(existingEnv, ["down"], { inheritStdio: false });
  }

  saveDockerEnv(merged);
  p.log.success("บันทึกการตั้งค่าลง .env.docker เรียบร้อยแล้ว");

  if (merged.PROXY_MODE === "https") {
    const caddyPath = writeCaddyfile(merged.PUBLIC_DOMAIN, merged.CADDY_EMAIL);
    p.log.success(`สร้างไฟล์ Caddyfile แล้วที่ ${caddyPath}`);
  }

  if (resetLocalVolume) {
    p.log.step(`กำลังล้าง Volume ฐานข้อมูลเดิม (${resetLocalVolume}) เพื่อสร้างใหม่...`);
    await runCompose(merged, ["down"], { inheritStdio: false });
    const rmRes = removeDockerVolume(resetLocalVolume);
    if (rmRes.ok) p.log.success(`ลบ Volume ${resetLocalVolume} เรียบร้อยแล้ว`);
    else p.log.warn(`ไม่สามารถลบ Volume ${resetLocalVolume}: ${rmRes.message}`);
  }

  let upRes;
  if (merged.IMAGE_SOURCE === "prebuilt") {
    p.log.step("กำลังดึง Pre-built Image จาก GHCR และเริ่มบริการ...");
    const pullRes = await runCompose(merged, ["pull"], { inheritStdio: true });
    if (!pullRes.ok) {
      p.log.warn("ไม่สามารถดึง Pre-built Image ได้ (อาจเป็น Private Repo หรือยังไม่ได้ publish)");
      const fallbackBuild = await p.confirm({
        message: "ต้องการสลับไป Build Image จากซอร์สโค้ดบนเครื่องนี้แทนหรือไม่?",
        initialValue: true,
      });
      if (isCancelled(fallbackBuild) || !fallbackBuild) return;
      merged.IMAGE_SOURCE = "build";
      saveDockerEnv(merged);
      upRes = await runCompose(merged, ["up", "-d", "--build"], { inheritStdio: true });
    } else {
      upRes = await runCompose(merged, ["up", "-d"], { inheritStdio: true });
    }
  } else {
    p.log.step("กำลัง Build และเริ่ม Docker Containers (ครั้งแรกอาจใช้เวลา 3-8 นาทีเพื่อคอมไพล์ Rust)...");
    upRes = await runCompose(merged, ["up", "-d", "--build"], { inheritStdio: true });
  }

  if (!upRes.ok) {
    p.log.error(`ไม่สามารถเปิดบริการ Docker ได้ (exit code ${upRes.code})`);
    const apiLogs = await runCompose(merged, ["logs", "--tail=25", "api"], { inheritStdio: false });
    if (apiLogs.stdout.trim() || apiLogs.stderr.trim()) {
      p.note((apiLogs.stdout || apiLogs.stderr).trim(), "Log ล่าสุดของ therice-api");
    }
    return;
  }

  const healthUrl = getLocalHealthUrl(merged);
  const spin = p.spinner();
  spin.start(`กำลังรอ API Server พร้อมทำงาน (${healthUrl})...`);
  const health = await waitForHealth(healthUrl, 90000, 2000);
  if (health.ok) {
    spin.stop("เซิร์ฟเวอร์พร้อมใช้งานแล้ว! (GET /health -> 200 OK)");
  } else {
    spin.stop(`Container รันอยู่แต่ยังไม่ตอบ /health ภายในเวลาที่กำหนด (${health.message})`);
    p.log.warn("หากเพิ่งตั้งค่า DNS หรือ Cloudflare Tunnel อาจต้องรอสักครู่แล้วลองเช็คที่เมนู Status");
  }

  if (health.ok) {
    try {
      const baseUrl = healthUrl.replace(/\/health$/, "");
      const webRes = await fetch(`${baseUrl}/api/v1/web/config`);
      if (webRes.ok) {
        const webCfg = await webRes.json();
        if (!webCfg?.is_initialized) {
          const doBootstrap = await p.confirm({
            message:
              "ฐานข้อมูลยังไม่มีข้อมูลโรงสี (0 โรงสี) — ต้องการสร้างโรงสีแรกและบัญชี Super Admin ตอนนี้เลยหรือไม่?",
            initialValue: true,
          });
          if (!isCancelled(doBootstrap) && doBootstrap) {
            await runBootstrapMill(merged);
          }
        }
      }
    } catch {
      // non-fatal
    }
  }

  printStationOnboardingCard(merged);
}
