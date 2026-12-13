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
    getLocalHealthUrl({ PROXY_MODE: "http", HOST_PORT: "9000" }),
    "http://127.0.0.1:9000/health"
  );
});

test("buildComposeArgs selects overlays and profiles correctly", () => {
  const localHttp = buildComposeArgs({ DB_MODE: "local", PROXY_MODE: "http" }, ["up", "-d"]);
  assert.ok(localHttp.includes("deploy/docker-compose.http.yml"));
  assert.ok(localHttp.includes("deploy/docker-compose.local-db.yml"));
  assert.ok(localHttp.includes("local-db"));
  assert.ok(!localHttp.includes("https"));

  const extHttps = buildComposeArgs({ DB_MODE: "external", PROXY_MODE: "https" }, ["up", "-d"]);
  assert.ok(!extHttps.includes("deploy/docker-compose.http.yml"));
  assert.ok(!extHttps.includes("deploy/docker-compose.local-db.yml"));
  assert.ok(!extHttps.includes("local-db"));
  assert.ok(extHttps.includes("https"));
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
