// Drives the built app in real Chrome. Each suite gets its own server and temporary
// database, so the suites run side by side. Usage: node run.mjs [suite ...]
//   BIN=<path to unibridge.exe>  use another build    CHANNEL=msedge  use Edge
//   SITE=<site folder>  its browser files. Both must come from the same build, debug or release.
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";
import { suites } from "./suites.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const exe = process.platform === "win32" ? "unibridge.exe" : "unibridge";
const bin = process.env.BIN ?? join(root, "target/debug", exe);
export const shots = join(here, "shots");
mkdirSync(shots, { recursive: true });

function serve(dir) {
  const child = spawn(bin, [], {
    cwd: dir,
    env: {
      ...process.env, PORT: "0", LEPTOS_OUTPUT_NAME: "unibridge", LEPTOS_SITE_ROOT: process.env.SITE ?? join(root, "target/site"),
      AI_BASE_URL: "http://127.0.0.1:0", UNIBRIDGE_ADMIN_PASSWORD: "", ALLOWED_EMAIL_DOMAINS: "durham.ac.uk",
    },
    stdio: ["ignore", "pipe", "inherit"],
  });
  return new Promise((done, fail) => {
    let out = "";
    child.on("exit", (code) => fail(new Error(`server stopped (${code})`)));
    child.stdout.on("data", (d) => {
      out += d;
      const url = out.match(/http:\/\/\S+/)?.[0];
      if (url && out.includes("\n")) done({ child, url });
    });
  });
}

const wanted = process.argv.slice(2);
const chosen = Object.entries(suites).filter(([name]) => !wanted.length || wanted.includes(name));
const browser = await chromium.launch({ channel: process.env.CHANNEL ?? "chrome" });
let passed = 0;
let failed = 0;

await Promise.all(chosen.map(async ([name, suite]) => {
  const dir = mkdtempSync(join(tmpdir(), "unibridge-e2e-"));
  const lines = [];
  const check = (label, ok, detail = "") => {
    ok ? passed++ : failed++;
    lines.push(`${ok ? "PASS" : "FAIL"}  ${label}${ok || !detail ? "" : `  (${detail})`}`);
  };
  let server;
  const problems = [];
  // Every page is watched for script errors, including hydration mismatches.
  const open = async (options = {}) => {
    const context = await browser.newContext({ baseURL: server.url, viewport: { width: 1280, height: 900 }, ...options });
    context.setDefaultTimeout(10_000);
    const page = await context.newPage();
    page.on("pageerror", (e) => problems.push(e.message.slice(0, 300)));
    page.on("console", (m) => {
      const refusedOnPurpose = /Failed to load resource.*(40[0-9]|500)/.test(m.text());
      if (["error", "warning"].includes(m.type()) && !refusedOnPurpose) problems.push(m.text().slice(0, 300));
    });
    return page;
  };
  try {
    server = await serve(dir);
    await suite({ open, check, shots, url: server.url });
  } catch (e) {
    check("suite finished", false, e.message.split("\n").slice(0, 22).join(" | "));
  } finally {
    check("no script or hydration errors", problems.length === 0, [...new Set(problems)].slice(0, 4).join(" || "));
    server?.child.removeAllListeners("exit");
    server?.child.kill();
    await new Promise((r) => setTimeout(r, 300));
    try { rmSync(dir, { recursive: true, force: true }); } catch {}
    console.log(`\n== ${name}\n${lines.join("\n")}`);
  }
}));

await browser.close();
console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
