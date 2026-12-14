import assert from "node:assert/strict";
import test from "node:test";
import {
  buildDatabaseUrl,
  generateSecret,
  getLocalHealthUrl,
  getPublicAccessUrl,
  maskDatabaseUrl,
  normalizeDockerHost,
  parseEnvFile,
  renderCaddyfile,
  rewriteDatabaseUrlForDocker,
  serializeEnvFile,
} from "./env.mjs";
import { buildComposeArgs, checkPortAvailable, runSystemPreflight } from "./docker.mjs";
import { getLanIps } from "./network.mjs";
import { resolveEnvForUpdateMode } from "./operations.mjs";

test("buildDatabaseUrl encodes special characters in credentials", () => {
  const url = buildDatabaseUrl({
    host: "db.example.com",
    port: "5432",
    user: "rice@admin",
    password: "p@ss:word/#1",
    dbName: "the_rice",
    sslMode: "require",
  });
  assert.equal(
    url,
    "postgres://rice%40admin:p%40ss%3Aword%2F%231@db.example.com:5432/the_rice?sslmode=require"
  );
  assert.equal(
    maskDatabaseUrl(url),
    "postgres://rice%40admin:********@db.example.com:5432/the_rice?sslmode=require"
  );
});

test("normalizeDockerHost and rewriteDatabaseUrlForDocker rewrite localhost variants", () => {
  assert.deepEqual(normalizeDockerHost("localhost"), {
    host: "host.docker.internal",
    rewritten: true,
  });
  assert.deepEqual(normalizeDockerHost("127.0.0.1"), {
    host: "host.docker.internal",
    rewritten: true,
  });
  assert.deepEqual(normalizeDockerHost("192.168.1.50"), {
    host: "192.168.1.50",
    rewritten: false,
  });

  const rewritten = rewriteDatabaseUrlForDocker(
    "postgres://postgres:secret@127.0.0.1:5432/therice?sslmode=disable"
  );
  assert.equal(rewritten.rewritten, true);
  assert.equal(
    rewritten.url,
    "postgres://postgres:secret@host.docker.internal:5432/therice?sslmode=disable"
  );
});

test("parseEnvFile and serializeEnvFile round-trip cleanly", () => {
  const input = {
    DB_MODE: "local",
    HOST_PORT: "8080",
    JWT_SECRET: generateSecret(48),
    CORS_ORIGINS: "http://localhost:8080,http://127.0.0.1:8080",
    NOTE_WITH_SPACE: "hello world",
  };
  assert.equal(input.JWT_SECRET.length, 48);
  const serialized = serializeEnvFile(input);
  const parsed = parseEnvFile(serialized);
  assert.deepEqual(parsed, input);
});

test("renderCaddyfile renders domain with and without email", () => {
  const withEmail = renderCaddyfile("mill.example.com", "ops@example.com");
  assert.match(withEmail, /email ops@example\.com/);
  assert.match(withEmail, /mill\.example\.com \{/);
  assert.match(withEmail, /flush_interval -1/);

  const withoutEmail = renderCaddyfile("mill.example.com", "");
  assert.doesNotMatch(withoutEmail, /email /);
  assert.match(withoutEmail, /mill\.example\.com \{/);
});

test("getPublicAccessUrl and getLocalHealthUrl handle HTTP/HTTPS and localhost/domain", () => {
  assert.equal(
    getPublicAccessUrl({ PROXY_MODE: "http", PUBLIC_DOMAIN: "", HOST_PORT: "8080" }),
    "http://localhost:8080"
  );
  assert.equal(
    getPublicAccessUrl({ PROXY_MODE: "http", PUBLIC_DOMAIN: "", HOST_PORT: "80" }),
    "http://localhost"
  );
  assert.equal(
    getPublicAccessUrl({ PROXY_MODE: "https", PUBLIC_DOMAIN: "mill.example.com", HOST_PORT: "443" }),
    "https://mill.example.com"
  );
  assert.equal(
    getPublicAccessUrl({ PROXY_MODE: "tunnel", PUBLIC_DOMAIN: "tunnel.example.com", HOST_PORT: "443" }),
    "https://tunnel.example.com"
  );
  assert.equal(
    getLocalHealthUrl({ PROXY_MODE: "http", HOST_PORT: "9000" }),
    "http://127.0.0.1:9000/health"
  );
});

test("buildComposeArgs selects overlays and profiles correctly", () => {
  const localHttpBuild = buildComposeArgs(
    { DB_MODE: "local", PROXY_MODE: "http", IMAGE_SOURCE: "build", AUTO_BACKUP_ENABLED: "true" },
    ["up", "-d"]
  );
  assert.ok(localHttpBuild.includes("deploy/docker-compose.build.yml"));
  assert.ok(localHttpBuild.includes("deploy/docker-compose.http.yml"));
  assert.ok(localHttpBuild.includes("deploy/docker-compose.local-db.yml"));
  assert.ok(localHttpBuild.includes("local-db"));
  assert.ok(localHttpBuild.includes("auto-backup"));
  assert.ok(!localHttpBuild.includes("https"));

  const extTunnelPrebuilt = buildComposeArgs(
    { DB_MODE: "external", PROXY_MODE: "tunnel", IMAGE_SOURCE: "prebuilt", AUTO_BACKUP_ENABLED: "false" },
    ["up", "-d"]
  );
  assert.ok(!extTunnelPrebuilt.includes("deploy/docker-compose.build.yml"));
  assert.ok(!extTunnelPrebuilt.includes("deploy/docker-compose.http.yml"));
  assert.ok(!extTunnelPrebuilt.includes("deploy/docker-compose.local-db.yml"));
  assert.ok(extTunnelPrebuilt.includes("tunnel"));
  assert.ok(!extTunnelPrebuilt.includes("auto-backup"));
});

test("getLanIps returns an array of IPv4 strings", () => {
  const ips = getLanIps();
  assert.equal(Array.isArray(ips), true);
  for (const ip of ips) {
    assert.match(ip, /^\d{1,3}(\.\d{1,3}){3}$/);
  }
});

test("runSystemPreflight returns structured checks including node and project_files", () => {
  const pre = runSystemPreflight();
  assert.equal(Array.isArray(pre.checks), true);
  const keys = pre.checks.map((c) => c.key);
  assert.deepEqual(keys, [
    "node",
    "docker_cli",
    "docker_compose",
    "docker_daemon",
    "project_files",
  ]);
  const nodeCheck = pre.checks.find((c) => c.key === "node");
  const filesCheck = pre.checks.find((c) => c.key === "project_files");
  assert.equal(nodeCheck.ok, true);
  assert.equal(filesCheck.ok, true);
});

test("checkPortAvailable resolves cleanly on ephemeral port 0", async () => {
  const res = await checkPortAvailable(0);
  assert.equal(res.available, true);
});

test("resolveEnvForUpdateMode switches cleanly between github prebuilt and local build", () => {
  const fromLocalToGithub = resolveEnvForUpdateMode(
    {
      IMAGE_SOURCE: "build",
      API_IMAGE: "the-rice-api:local",
      WEB_IMAGE: "the-rice-web:local",
    },
    "github"
  );
  assert.equal(fromLocalToGithub.IMAGE_SOURCE, "prebuilt");
  assert.equal(fromLocalToGithub.API_IMAGE, "ghcr.io/phongphat-ohm/the-rice-api:latest");
  assert.equal(fromLocalToGithub.WEB_IMAGE, "ghcr.io/phongphat-ohm/the-rice-web:latest");

  const fromGithubToLocal = resolveEnvForUpdateMode(fromLocalToGithub, "normal");
  assert.equal(fromGithubToLocal.IMAGE_SOURCE, "build");
  assert.equal(fromGithubToLocal.API_IMAGE, "the-rice-api:local");
  assert.equal(fromGithubToLocal.WEB_IMAGE, "the-rice-web:local");

  const customRegistryKept = resolveEnvForUpdateMode(
    {
      IMAGE_SOURCE: "prebuilt",
      API_IMAGE: "ghcr.io/custom-org/the-rice-api:v2",
      WEB_IMAGE: "ghcr.io/custom-org/the-rice-web:v2",
    },
    "github"
  );
  assert.equal(customRegistryKept.API_IMAGE, "ghcr.io/custom-org/the-rice-api:v2");
  assert.equal(customRegistryKept.WEB_IMAGE, "ghcr.io/custom-org/the-rice-web:v2");
});
