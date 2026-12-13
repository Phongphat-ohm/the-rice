import { spawnSync } from "node:child_process";
import dns from "node:dns/promises";
import os from "node:os";

/**
 * Fetch the server's public IPv4 address via ipify (fallback to ifconfig.me).
 */
export async function getPublicIp() {
  const endpoints = [
    "https://api.ipify.org",
    "https://ipv4.icanhazip.com",
    "https://ifconfig.me/ip",
  ];
  for (const url of endpoints) {
    try {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 5000);
      const res = await fetch(url, { signal: controller.signal });
      clearTimeout(timer);
      if (res.ok) {
        const ip = (await res.text()).trim();
        if (/^\d{1,3}(\.\d{1,3}){3}$/.test(ip)) {
          return ip;
        }
      }
    } catch {
      // try next provider
    }
  }
  return null;
}

/**
 * Return non-internal IPv4 addresses of this machine for LAN access display.
 */
export function getLanIps() {
  const nets = os.networkInterfaces();
  const ips = [];
  for (const list of Object.values(nets)) {
    if (!list) continue;
    for (const iface of list) {
      if (iface.family === "IPv4" && !iface.internal && iface.address) {
        ips.push(iface.address);
      }
    }
  }
  return Array.from(new Set(ips));
}

/**
 * Resolve DNS A records for `domain` and verify whether `expectedIp` is included.
 */
export async function verifyDomainDns(domain, expectedIp) {
  try {
    const resolvedIps = await dns.resolve4(domain.trim());
    const matched = expectedIp ? resolvedIps.includes(expectedIp.trim()) : resolvedIps.length > 0;
    return { matched, resolvedIps, error: null };
  } catch (err) {
    return {
      matched: false,
      resolvedIps: [],
      error: err instanceof Error ? err.message : String(err),
    };
  }
}

/**
 * Detect whether Linux UFW firewall is installed and active.
 */
export function detectLinuxUfw() {
  if (process.platform !== "linux") {
    return { available: false, active: false };
  }
  const res = spawnSync("ufw", ["status"], { encoding: "utf8" });
  if (res.error) {
    return { available: false, active: false };
  }
  const out = `${res.stdout || ""}${res.stderr || ""}`.toLowerCase();
  return {
    available: true,
    active: out.includes("status: active"),
  };
}

/**
 * Allow HTTP (80) and HTTPS (443) through UFW on Linux.
 */
export function allowUfwHttpHttps() {
  if (process.platform !== "linux") {
    return { ok: false, message: "รองรับเฉพาะ Linux UFW" };
  }
  const prefix = process.getuid?.() === 0 ? [] : ["sudo"];
  const cmds = [
    [...prefix, "ufw", "allow", "80/tcp"],
    [...prefix, "ufw", "allow", "443/tcp"],
  ];
  for (const [cmd, ...args] of cmds) {
    const r = spawnSync(cmd, args, { encoding: "utf8" });
    if (r.error || r.status !== 0) {
      return {
        ok: false,
        message: (r.stderr || r.stdout || r.error?.message || "ufw allow failed").trim(),
      };
    }
  }
  return { ok: true, message: "เปิดพอร์ต 80/tcp และ 443/tcp บน UFW เรียบร้อยแล้ว" };
}
