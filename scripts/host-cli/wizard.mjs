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
  findLocalPostgresVolume,
  removeDockerVolume,
  runCompose,
  testPostgresConnection,
  waitForHealth,
} from "./docker.mjs";
import { runBootstrapMill } from "./operations.mjs";

function isCancelled(value) {
  if (p.isCancel(value)) {
    p.cancel("ยกเลิกการตั้งค่าแล้ว");
    return true;
  }
  return false;
}

/**
 * Group 1: Configure PostgreSQL (External with live test + retry loop, or Docker Postgres 16).
 */
export async function promptDatabaseGroup(existingEnv) {
  p.log.step("กลุ่มที่ 1/4: ตั้งค่าฐานข้อมูล PostgreSQL");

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

  // External DB loop with test -> retry / edit / switch to local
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

      // Live connection test via one-shot Docker postgres:16-alpine container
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
 * Group 2: Domain, HTTP/HTTPS proxy mode, and port.
 */
export async function promptNetworkGroup(existingEnv) {
  p.log.step("กลุ่มที่ 2/4: ตั้งค่าโดเมนและพอร์ตการเข้าถึง");

  const rawDomain = await p.text({
    message: "ชื่อโดเมนที่ต้องการใช้งาน (เว้นว่างเพื่อเข้าผ่าน localhost / LAN IP)",
    placeholder: "เช่น mill.example.com (หรือกด Enter เพื่อข้าม)",
    initialValue: existingEnv?.PUBLIC_DOMAIN || "",
    validate: (v) => {
      const s = (v || "").trim();
      if (!s) return undefined;
      if (s.includes("://") || s.includes("/") || /\s/.test(s)) {
        return "กรุณากรอกเฉพาะชื่อโดเมน เช่น mill.example.com (ไม่ต้องใส่ http:// หรือ /)";
      }
      return undefined;
    },
  });
  if (isCancelled(rawDomain)) return null;

  const domain = (rawDomain || "").trim().toLowerCase();

  if (!domain) {
    const hostPort = await p.text({
      message: "พอร์ตสำหรับเข้าใช้งาน Web & API บนเครื่องนี้",
      initialValue: existingEnv?.HOST_PORT || "8080",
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
    return {
      PROXY_MODE: "http",
      PUBLIC_DOMAIN: "",
      CADDY_EMAIL: "",
      HOST_PORT: cleanPort,
      CORS_ORIGINS: `${origin},http://127.0.0.1:${cleanPort}`,
    };
  }

  // Domain was provided — ask HTTP (Nginx) vs Auto-HTTPS (Caddy)
  const tlsChoice = await p.select({
    message: `เลือกรูปแบบการเชื่อมต่อสำหรับโดเมน ${domain}`,
    options: [
      {
        value: "https",
        label: "Auto HTTPS ด้วย Caddy (แนะนำสำหรับ VPS / Public IP)",
        hint: "ออกใบรับรอง Let's Encrypt อัตโนมัติ ใช้พอร์ต 80 และ 443",
      },
      {
        value: "http",
        label: "HTTP ผ่าน Nginx (สำหรับต่อหลัง Cloudflare Tunnel / Reverse Proxy)",
        hint: "เปิดพอร์ต HTTP เดียว ให้ Proxy ภายนอกจัดการ SSL",
      },
    ],
    initialValue: existingEnv?.PROXY_MODE === "https" ? "https" : "http",
  });
  if (isCancelled(tlsChoice)) return null;

  if (tlsChoice === "https") {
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
      HOST_PORT: "443",
      CORS_ORIGINS: `https://${domain}`,
    };
  }

  const hostPort = await p.text({
    message: "พอร์ต HTTP ภายในสำหรับ Nginx",
    initialValue: existingEnv?.HOST_PORT || "8080",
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
  return {
    PROXY_MODE: "http",
    PUBLIC_DOMAIN: domain,
    CADDY_EMAIL: "",
    HOST_PORT: cleanPort,
    CORS_ORIGINS: `https://${domain},http://${domain},http://localhost:${cleanPort}`,
  };
}

/**
 * Group 3: Security & Web View options.
 */
async function promptSecurityGroup(existingEnv) {
  p.log.step("กลุ่มที่ 3/4: ความปลอดภัยและสิทธิ์การใช้งานหน้าเว็บ");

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
 * Full Day-1 Setup & Deploy Wizard.
 */
export async function runSetupWizard() {
  const existingEnv = loadDockerEnv();
  if (existingEnv) {
    p.log.info("พบไฟล์ตั้งค่า .env.docker เดิมอยู่แล้ว ค่าเดิมจะถูกแสดงเป็นตัวเลือกเริ่มต้น");
  }

  const dbCfg = await promptDatabaseGroup(existingEnv);
  if (!dbCfg) return;

  const netCfg = await promptNetworkGroup(existingEnv);
  if (!netCfg) return;

  const secCfg = await promptSecurityGroup(existingEnv);
  if (!secCfg) return;

  const resetLocalVolume = dbCfg.__resetLocalVolume || null;
  const { __resetLocalVolume: _ignored, ...cleanDbCfg } = dbCfg;
  const merged = {
    ...cleanDbCfg,
    ...netCfg,
    ...secCfg,
  };

  // Group 4: Review & Confirm
  p.log.step("กลุ่มที่ 4/4: ตรวจสอบสรุปการตั้งค่าและเริ่มติดตั้ง");
  const accessUrl = getPublicAccessUrl(merged);
  const summaryLines = [
    `ฐานข้อมูล     : ${
      merged.DB_MODE === "local"
        ? `Docker PostgreSQL 16 (db=${merged.POSTGRES_DB}, user=${merged.POSTGRES_USER})`
        : `External (${maskDatabaseUrl(merged.DATABASE_URL)})`
    }`,
    `โหมดเครือข่าย : ${
      merged.PROXY_MODE === "https"
        ? `Caddy Auto-HTTPS (${merged.PUBLIC_DOMAIN})`
        : `Nginx HTTP (พอร์ต ${merged.HOST_PORT}${merged.PUBLIC_DOMAIN ? `, โดเมน ${merged.PUBLIC_DOMAIN}` : ", localhost"})`
    }`,
    `URL เข้าใช้งาน : ${accessUrl}`,
    `Web View      : ${merged.WEB_WRITE_ENABLED === "true" ? "Read/Write" : "Read-Only"}`,
    `JWT Secret    : ******** (48+ chars)`,
    `Bootstrap Key : ${merged.BOOTSTRAP_TOKEN ? "เปิดใช้งาน (บันทึกใน .env.docker)" : "ไม่ได้ตั้ง"}`,
  ];
  p.note(summaryLines.join("\n"), "สรุปการตั้งค่าก่อน Deploy");

  const confirmDeploy = await p.confirm({
    message: "ยืนยันบันทึกไฟล์ตั้งค่าและเริ่ม Build & Deploy บน Docker เลยหรือไม่?",
    initialValue: true,
  });
  if (isCancelled(confirmDeploy) || !confirmDeploy) {
    p.log.warn("ยกเลิกการ Deploy (ยังไม่ได้บันทึกไฟล์)");
    return;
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
    if (rmRes.ok) {
      p.log.success(`ลบ Volume ${resetLocalVolume} เรียบร้อยแล้ว`);
    } else {
      p.log.warn(`ไม่สามารถลบ Volume ${resetLocalVolume}: ${rmRes.message}`);
    }
  }

  p.log.step("กำลัง Build และเริ่ม Docker Containers (ครั้งแรกอาจใช้เวลา 2-5 นาทีเพื่อคอมไพล์ Rust)...");
  const upRes = await runCompose(merged, ["up", "-d", "--build"], { inheritStdio: true });
  if (!upRes.ok) {
    p.log.error(`ไม่สามารถเปิดบริการ Docker ได้ (exit code ${upRes.code})`);
    const apiLogs = await runCompose(merged, ["logs", "--tail=25", "api"], { inheritStdio: false });
    if (apiLogs.stdout.trim() || apiLogs.stderr.trim()) {
      p.note((apiLogs.stdout || apiLogs.stderr).trim(), "Log ล่าสุดของ therice-api");
    }
    p.log.info("คุณสามารถเลือกเมนู 'ดู Log แบบเรียลไทม์' เพื่อตรวจสอบเพิ่มเติมได้");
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
    p.log.warn("ลองตรวจสอบ Log หรือเปิดหน้าเว็บดูอีกครั้งในภายหลัง");
    return;
  }

  // Group 5: Optional First-Mill Bootstrap if DB has 0 mills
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

  p.note(
    [
      `Web View URL       : ${accessUrl}`,
      `Desktop Online URL : ${accessUrl}`,
      `Health Check       : ${accessUrl}/health`,
    ].join("\n"),
    "Deploy เสร็จสมบูรณ์"
  );
}
