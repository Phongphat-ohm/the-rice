import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { ENV_DOCKER_PATH, PROJECT_ROOT } from "./env.mjs";

/**
 * Build safe `docker compose` argument array based on saved config.
 */
export function buildComposeArgs(config, extraArgs = []) {
  const dbMode = config?.DB_MODE || "local";
  const proxyMode = config?.PROXY_MODE || "http";

  const args = ["compose", "-f", "docker-compose.yml"];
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
  args.push(...extraArgs);
  return args;
}

/**
 * Verify Docker CLI, Docker Compose plugin, and running Docker daemon.
 */
export function checkDockerReady() {
  const ver = spawnSync("docker", ["--version"], { encoding: "utf8" });
  if (ver.error || ver.status !== 0) {
    return {
      ok: false,
      reason: "ไม่พบคำสั่ง `docker` กรุณาติดตั้ง Docker Desktop (Windows/macOS) หรือ Docker Engine (Linux) ก่อนใช้งาน",
    };
  }

  const compose = spawnSync("docker", ["compose", "version"], { encoding: "utf8" });
  if (compose.error || compose.status !== 0) {
    return {
      ok: false,
      reason: "ไม่พบปลั๊กอิน `docker compose` กรุณาอัปเดต Docker เป็นเวอร์ชันที่มี Compose v2",
    };
  }

  const info = spawnSync("docker", ["info"], { encoding: "utf8" });
  if (info.error || info.status !== 0) {
    return {
      ok: false,
      reason: "Docker Daemon ยังไม่ได้เปิดทำงาน กรุณาเปิด Docker Desktop หรือเริ่มบริการ dockerd แล้วลองอีกครั้ง",
    };
  }

  return {
    ok: true,
    dockerVersion: ver.stdout.trim(),
    composeVersion: compose.stdout.trim(),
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
    inStream.pipe(child.stdin);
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
