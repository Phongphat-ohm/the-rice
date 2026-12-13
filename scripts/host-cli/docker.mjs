import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import zlib from "node:zlib";
import { ENV_DOCKER_PATH, PROJECT_ROOT } from "./env.mjs";

const REQUIRED_DOCKER_FILES = [
  "Dockerfile",
  "Dockerfile.web",
  "docker-compose.yml",
  "deploy/nginx/default.conf",
  "deploy/docker-compose.http.yml",
  "deploy/docker-compose.local-db.yml",
  "deploy/docker-compose.build.yml",
  "deploy/caddy/Caddyfile.template",
  "deploy/scripts/auto-backup.sh",
];

/**
 * Build safe `docker compose` argument array based on saved config.
 */
export function buildComposeArgs(config, extraArgs = []) {
  const dbMode = config?.DB_MODE || "local";
  const proxyMode = config?.PROXY_MODE || "http";
  const imageSource = config?.IMAGE_SOURCE || "build";
  const autoBackup = config?.AUTO_BACKUP_ENABLED === "true";

  const args = ["compose", "-f", "docker-compose.yml"];
  if (imageSource === "build") {
    args.push("-f", "deploy/docker-compose.build.yml");
  }
  if (proxyMode === "http") {
    args.push("-f", "deploy/docker-compose.http.yml");
  }
  if (dbMode === "local") {
    args.push("-f", "deploy/docker-compose.local-db.yml");
  }
  if (fs.existsSync(ENV_DOCKER_PATH)) {
    args.push("--env-file", ".env.docker");
  }
  if (dbMode === "local") {
    args.push("--profile", "local-db");
  }
  if (proxyMode === "https") {
    args.push("--profile", "https");
  }
  if (proxyMode === "tunnel") {
    args.push("--profile", "tunnel");
  }
  if (autoBackup) {
    args.push("--profile", "auto-backup");
  }
  args.push(...extraArgs);
  return args;
}

/**
 * Verify Node.js, Docker CLI, Docker Compose v2, Docker Daemon, and required project files.
 */
export function runSystemPreflight() {
  const checks = [];

  // 1. Node.js >= 18
  const nodeVer = process.versions.node || "0.0.0";
  const nodeMajor = Number(nodeVer.split(".")[0] || 0);
  checks.push({
    key: "node",
    label: "Node.js",
    ok: nodeMajor >= 18,
    detail: `v${nodeVer}`,
    fix: nodeMajor >= 18 ? null : "กรุณาอัปเดต Node.js เป็นเวอร์ชัน 18 ขึ้นไป (แนะนำ LTS)",
  });

  // 2. Docker CLI
  const ver = spawnSync("docker", ["--version"], { encoding: "utf8" });
  const hasDockerCli = !ver.error && ver.status === 0;
  checks.push({
    key: "docker_cli",
    label: "Docker CLI",
    ok: hasDockerCli,
    detail: hasDockerCli ? ver.stdout.trim() : "ไม่พบคำสั่ง docker",
    fix: hasDockerCli
      ? null
      : process.platform === "win32"
      ? "ติดตั้ง Docker Desktop: winget install Docker.DockerDesktop หรือ https://www.docker.com/products/docker-desktop/"
      : process.platform === "darwin"
      ? "ติดตั้ง Docker Desktop: brew install --cask docker"
      : "ติดตั้ง Docker Engine: curl -fsSL https://get.docker.com | sh",
  });

  // 3. Docker Compose v2
  const compose = hasDockerCli
    ? spawnSync("docker", ["compose", "version"], { encoding: "utf8" })
    : { error: true, status: 1, stdout: "" };
  const hasCompose = !compose.error && compose.status === 0;
  checks.push({
    key: "docker_compose",
    label: "Docker Compose v2",
    ok: hasCompose,
    detail: hasCompose ? compose.stdout.trim() : "ไม่พบปลั๊กอิน docker compose",
    fix: hasCompose
      ? null
      : "กรุณาอัปเดต Docker Desktop หรือติดตั้ง docker-compose-plugin (Compose v2)",
  });

  // 4. Docker Daemon running
  const info = hasDockerCli
    ? spawnSync("docker", ["info", "--format", "{{.ServerVersion}}"], { encoding: "utf8" })
    : { error: true, status: 1, stdout: "" };
  const daemonRunning = !info.error && info.status === 0;
  checks.push({
    key: "docker_daemon",
    label: "Docker Daemon",
    ok: daemonRunning,
    detail: daemonRunning
      ? `พร้อมใช้งาน (Engine ${info.stdout.trim() || "Running"})`
      : "Docker ยังไม่ได้เปิดทำงาน",
    fix: daemonRunning
      ? null
      : process.platform === "win32"
      ? "กรุณาเปิดโปรแกรม Docker Desktop แล้วรอให้ไอคอนเป็นสีเขียว"
      : process.platform === "darwin"
      ? "กรุณาเปิด Docker Desktop (open -a Docker)"
      : "รันคำสั่ง: sudo systemctl start docker",
  });

  // 5. Required Docker & Compose files
  const missingFiles = REQUIRED_DOCKER_FILES.filter(
    (rel) => !fs.existsSync(path.join(PROJECT_ROOT, rel))
  );
  checks.push({
    key: "project_files",
    label: "ไฟล์ Docker Stack",
    ok: missingFiles.length === 0,
    detail:
      missingFiles.length === 0
        ? `ครบถ้วน (${REQUIRED_DOCKER_FILES.length}/${REQUIRED_DOCKER_FILES.length} ไฟล์)`
        : `ขาด ${missingFiles.length} ไฟล์: ${missingFiles.join(", ")}`,
    fix:
      missingFiles.length === 0
        ? null
        : "ตรวจสอบว่าคุณรันคำสั่งจากโฟลเดอร์หลักของโปรเจกต์ the-rice และไฟล์ไม่ถูกลบ",
  });

  return {
    ok: checks.every((c) => c.ok),
    hasDockerCli,
    daemonRunning,
    checks,
  };
}

/**
 * Attempt to start Docker Desktop (Windows/macOS) when CLI is installed but daemon is stopped.
 */
export function tryStartDockerDesktop() {
  if (process.platform === "win32") {
    const candidates = [
      "C:\\Program Files\\Docker\\Docker\\Docker Desktop.exe",
      path.join(process.env.LOCALAPPDATA || "", "Docker", "Docker Desktop.exe"),
    ];
    const exe = candidates.find((p) => p && fs.existsSync(p));
    if (!exe) {
      return { ok: false, message: "ไม่พบไฟล์ Docker Desktop.exe ในตำแหน่งมาตรฐาน" };
    }
    try {
      const child = spawn(exe, [], { detached: true, stdio: "ignore" });
      child.unref();
      return { ok: true, message: `สั่งเปิด ${exe} แล้ว` };
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : String(err) };
    }
  }
  if (process.platform === "darwin") {
    try {
      const child = spawn("open", ["-a", "Docker"], { detached: true, stdio: "ignore" });
      child.unref();
      return { ok: true, message: "สั่งเปิด Docker Desktop แล้ว" };
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : String(err) };
    }
  }
  return { ok: false, message: "บน Linux กรุณารันคำสั่ง: sudo systemctl start docker" };
}

/**
 * Poll until Docker Daemon responds to `docker info` or timeout expires.
 */
export async function waitForDockerDaemon(timeoutMs = 45000, intervalMs = 2000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const info = spawnSync("docker", ["info"], { encoding: "utf8" });
    if (!info.error && info.status === 0) return true;
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  return false;
}

/**
 * Check whether a local TCP port is free to bind on 0.0.0.0.
 */
export function checkPortAvailable(port) {
  return new Promise((resolve) => {
    const srv = net.createServer();
    srv.once("error", (err) => {
      resolve({ available: false, code: err.code || "IN_USE" });
    });
    srv.once("listening", () => {
      srv.close(() => resolve({ available: true }));
    });
    srv.listen(Number(port), "0.0.0.0");
  });
}

/**
 * Verify Docker CLI, Docker Compose plugin, and running Docker daemon.
 */
export function checkDockerReady() {
  const pre = runSystemPreflight();
  if (!pre.ok) {
    const failed = pre.checks.find((c) => !c.ok);
    return {
      ok: false,
      reason: failed ? `${failed.label}: ${failed.detail}${failed.fix ? ` (${failed.fix})` : ""}` : "ระบบยังไม่พร้อม",
    };
  }
  return {
    ok: true,
    dockerVersion: pre.checks.find((c) => c.key === "docker_cli")?.detail || "",
    composeVersion: pre.checks.find((c) => c.key === "docker_compose")?.detail || "",
  };
}

/**
 * Find existing Docker volume name matching `therice_pgdata` (e.g. `the-rice_therice_pgdata`).
 */
export function findLocalPostgresVolume() {
  const res = spawnSync(
    "docker",
    ["volume", "ls", "--filter", "name=therice_pgdata", "--format", "{{.Name}}"],
    { encoding: "utf8" }
  );
  if (res.error || res.status !== 0) return null;
  const name = res.stdout
    .split(/\r?\n/)
    .map((s) => s.trim())
    .find((s) => s.endsWith("therice_pgdata"));
  return name || null;
}

/**
 * Remove the local Docker Postgres volume (after stopping compose stack).
 */
export function removeDockerVolume(volumeName) {
  const res = spawnSync("docker", ["volume", "rm", "-f", volumeName], { encoding: "utf8" });
  return { ok: !res.error && res.status === 0, message: (res.stderr || res.stdout || "").trim() };
}

/**
 * Test an external PostgreSQL connection using a one-shot `postgres:16-alpine` container.
 * Runs from inside Docker's network perspective (with host.docker.internal mapped).
 */
export function testPostgresConnection(databaseUrl) {
  return new Promise((resolve) => {
    const child = spawn(
      "docker",
      [
        "run",
        "--rm",
        "--add-host=host.docker.internal:host-gateway",
        "-e",
        "PGCONNECT_TIMEOUT=8",
        "postgres:16-alpine",
        "psql",
        databaseUrl,
        "-tAc",
        "SELECT version();",
      ],
      { cwd: PROJECT_ROOT, stdio: ["ignore", "pipe", "pipe"] }
    );

    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => {
      stdout += chunk.toString("utf8");
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk.toString("utf8");
    });

    child.on("error", (err) => {
      resolve({ ok: false, message: `ไม่สามารถเรียก Docker เพื่อทดสอบได้: ${err.message}` });
    });

    child.on("close", (code) => {
      if (code === 0) {
        const versionLine = stdout.trim().split(/\r?\n/)[0] || "PostgreSQL connected";
        resolve({ ok: true, message: versionLine });
      } else {
        const errMsg =
          stderr
            .split(/\r?\n/)
            .map((l) => l.trim())
            .filter((l) => l && !l.startsWith("Unable to find image") && !l.startsWith("Pulling"))
            .slice(-3)
            .join(" | ") || `psql exited with code ${code}`;
        resolve({ ok: false, message: errMsg });
      }
    });
  });
}

/**
 * Run a `docker compose` command with inherited or captured stdio.
 */
export function runCompose(config, extraArgs, { inheritStdio = true } = {}) {
  const args = buildComposeArgs(config, extraArgs);
  return new Promise((resolve) => {
    const child = spawn("docker", args, {
      cwd: PROJECT_ROOT,
      stdio: inheritStdio ? "inherit" : ["ignore", "pipe", "pipe"],
    });

    let stdout = "";
    let stderr = "";
    if (!inheritStdio) {
      child.stdout.on("data", (c) => {
        stdout += c.toString("utf8");
      });
      child.stderr.on("data", (c) => {
        stderr += c.toString("utf8");
      });
    }

    child.on("error", (err) => {
      resolve({ ok: false, code: -1, stdout, stderr: err.message });
    });

    child.on("close", (code) => {
      resolve({ ok: code === 0, code: code ?? -1, stdout, stderr });
    });
  });
}

/**
 * Poll a health URL until it returns HTTP 200 or times out.
 */
export async function waitForHealth(url, timeoutMs = 60000, intervalMs = 2000) {
  const deadline = Date.now() + timeoutMs;
  let lastErr = "ยังไม่ได้รับการตอบกลับจากเซิร์ฟเวอร์";
  while (Date.now() < deadline) {
    try {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 4000);
      const res = await fetch(url, { signal: controller.signal });
      clearTimeout(timer);
      if (res.ok) {
        const body = await res.json().catch(() => null);
        return { ok: true, status: res.status, body };
      }
      lastErr = `HTTP ${res.status}`;
    } catch (err) {
      lastErr = err instanceof Error ? err.message : String(err);
    }
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  return { ok: false, message: lastErr };
}

/**
 * Dump PostgreSQL database to a SQL file on the host.
 */
export function backupDatabase(config, outputFilePath) {
  fs.mkdirSync(path.dirname(outputFilePath), { recursive: true });
  return new Promise((resolve) => {
    const dbMode = config.DB_MODE || "local";
    let args;
    if (dbMode === "local") {
      const pgUser = config.POSTGRES_USER || "therice";
      const pgDb = config.POSTGRES_DB || "therice";
      args = buildComposeArgs(config, [
        "exec",
        "-T",
        "postgres",
        "pg_dump",
        "-U",
        pgUser,
        "-d",
        pgDb,
        "--clean",
        "--if-exists",
      ]);
    } else {
      args = [
        "run",
        "--rm",
        "--add-host=host.docker.internal:host-gateway",
        "postgres:16-alpine",
        "pg_dump",
        config.DATABASE_URL,
        "--clean",
        "--if-exists",
      ];
    }

    const outStream = fs.createWriteStream(outputFilePath);
    const child = spawn("docker", args, {
      cwd: PROJECT_ROOT,
      stdio: ["ignore", "pipe", "pipe"],
    });

    let stderr = "";
    child.stdout.pipe(outStream);
    child.stderr.on("data", (c) => {
      stderr += c.toString("utf8");
    });

    child.on("error", (err) => {
      outStream.close();
      resolve({ ok: false, message: err.message });
    });

    child.on("close", (code) => {
      outStream.end(() => {
        if (code === 0) {
          const stat = fs.statSync(outputFilePath);
          resolve({ ok: true, sizeBytes: stat.size });
        } else {
          try {
            fs.unlinkSync(outputFilePath);
          } catch {
            // ignore cleanup failure
          }
          resolve({ ok: false, message: stderr.trim() || `pg_dump exited with code ${code}` });
        }
      });
    });
  });
}

/**
 * Restore PostgreSQL database from a SQL file on the host.
 */
export function restoreDatabase(config, inputFilePath) {
  return new Promise((resolve) => {
    const dbMode = config.DB_MODE || "local";
    let args;
    if (dbMode === "local") {
      const pgUser = config.POSTGRES_USER || "therice";
      const pgDb = config.POSTGRES_DB || "therice";
      args = buildComposeArgs(config, [
        "exec",
        "-T",
        "postgres",
        "psql",
        "-v",
        "ON_ERROR_STOP=1",
        "-U",
        pgUser,
        "-d",
        pgDb,
      ]);
    } else {
      args = [
        "run",
        "--rm",
        "-i",
        "--add-host=host.docker.internal:host-gateway",
        "postgres:16-alpine",
        "psql",
        "-v",
        "ON_ERROR_STOP=1",
        config.DATABASE_URL,
      ];
    }

    const inStream = fs.createReadStream(inputFilePath);
    const child = spawn("docker", args, {
      cwd: PROJECT_ROOT,
      stdio: ["pipe", "pipe", "pipe"],
    });

    let stderr = "";
    if (inputFilePath.endsWith(".gz")) {
      inStream.pipe(zlib.createGunzip()).pipe(child.stdin);
    } else {
      inStream.pipe(child.stdin);
    }
    child.stderr.on("data", (c) => {
      stderr += c.toString("utf8");
    });

    child.on("error", (err) => {
      resolve({ ok: false, message: err.message });
    });

    child.on("close", (code) => {
      if (code === 0) {
        resolve({ ok: true });
      } else {
        resolve({ ok: false, message: stderr.trim() || `psql exited with code ${code}` });
      }
    });
  });
}
