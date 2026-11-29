// Mock itch.io for the E2E harness (docs/stores-itch-plan.md, Phase 1 C).
//
// Plain node:http, ESM, no npm dependencies. One server stands in for the
// itch.io addresses GRID's browser sign-in and art cache use: an e2e build of
// the app reads GRID_LAUNCHER_E2E_ITCH_BASE (wdio.conf.ts forwards
// E2E_ITCH_URL as it), so the OAuth authorize page and the covers live at
// this server's root. The fake butler (fake-tools/butler.mjs) reads the same
// variable for the cover URLs in fixtures-itch/library.json and owns the
// owned list, the token exchange and the installs; nothing here sees a
// token. No real account: the only code is the fixture
// FAKE-ITCH-CODE-not-real, which the fake butler's
// Profile.LoginWithOAuthCode accepts.
//
// Routes:
//   GET /user/oauth?client_id&scope&response_type=code&redirect_uri&state
//                  &code_challenge&code_challenge_method=S256
//        the page a browser opens. The params must be GRID's (client_id
//        5c627be71bdcab532d6ff92fe96b98b9, redirect_uri
//        http://127.0.0.1:41275/itch/callback, method S256, a challenge, a
//        state); a bad request is a 400 page. Otherwise a 302 to
//        redirect_uri?code=FAKE-ITCH-CODE-not-real&state=<state>, or to
//        redirect_uri?error=access_denied&state=<state> when the user
//        denies: `&deny=1` on the URL, or after POST /__e2e__/deny.
//   GET /covers/<name>.png                 a tiny solid-colour PNG
//
// Control routes:
//   POST /__e2e__/deny | /__e2e__/allow    every authorize redirect denies /
//        grants from now on
//   GET  /__e2e__/state                    {authorizeLoads, denied}
//
// The request log (one JSON line per request, last-run-itch-requests.log)
// carries the method and the path; never a header, a query string or a body.
//
// Standalone (e2e.sh scrapes the MOCK_ITCH_URL= line off stdout):
//   node mock-itch.mjs --port 0 [--log <path>]

import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { appendFileSync } from "node:fs";
import { deflateSync } from "node:zlib";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

export const DEFAULT_LOG_PATH = path.join(__dirname, "..", "last-run-itch-requests.log");
/** The code the authorize page hands out. Not a secret: a fixture. */
export const GOOD_CODE = "FAKE-ITCH-CODE-not-real";
export const CLIENT_ID = "5c627be71bdcab532d6ff92fe96b98b9";
export const REDIRECT_URI = "http://127.0.0.1:41275/itch/callback";
export const AUTHORIZE_PATH = "/user/oauth";

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC_TABLE[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}

/** An 8x8 RGB PNG in one colour derived from `name`, so covers differ. */
export function coverPng(name) {
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  const rgb = [64 + (h & 0x7f), 64 + ((h >> 7) & 0x7f), 64 + ((h >> 14) & 0x7f)];
  const size = 8;
  const raw = Buffer.alloc((size * 3 + 1) * size);
  for (let y = 0; y < size; y++) {
    raw[y * (size * 3 + 1)] = 0;
    for (let x = 0; x < size; x++) rgb.forEach((v, i) => { raw[y * (size * 3 + 1) + 1 + x * 3 + i] = v; });
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 2; // RGB
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

function sendJson(res, status, body) {
  const text = JSON.stringify(body);
  res.writeHead(status, { "content-type": "application/json", "content-length": Buffer.byteLength(text) });
  res.end(text);
}

function sendHtml(res, status, html) {
  res.writeHead(status, { "content-type": "text/html; charset=utf-8", "content-length": Buffer.byteLength(html) });
  res.end(html);
}

/** Why an authorize request is not GRID's, or null when it is. */
export function authorizeProblem(q) {
  if (q.get("client_id") !== CLIENT_ID) return "unknown client_id";
  if (q.get("response_type") !== "code") return "response_type must be code";
  if (q.get("redirect_uri") !== REDIRECT_URI) return "redirect_uri does not match the registered one";
  if (q.get("code_challenge_method") !== "S256") return "code_challenge_method must be S256";
  if (!q.get("code_challenge")) return "missing code_challenge";
  if (!q.get("state")) return "missing state";
  const scopes = (q.get("scope") ?? "").split(/\s+/).filter(Boolean);
  if (!scopes.includes("profile:me")) return "scope must include profile:me";
  return null;
}

async function handleRequest(req, res, state) {
  const url = new URL(req.url, "http://mock");
  const p = url.pathname;
  state.log({ method: req.method, path: p });

  if (req.method === "POST" && p === "/__e2e__/deny") { state.denied = true; return sendJson(res, 200, {}); }
  if (req.method === "POST" && p === "/__e2e__/allow") { state.denied = false; return sendJson(res, 200, {}); }
  if (req.method === "GET" && p === "/__e2e__/state") {
    return sendJson(res, 200, { authorizeLoads: state.authorizeLoads, denied: state.denied });
  }

  if (req.method === "GET" && p === AUTHORIZE_PATH) {
    state.authorizeLoads += 1;
    const q = url.searchParams;
    const problem = authorizeProblem(q);
    if (problem) {
      return sendHtml(res, 400, `<!doctype html><title>itch.io (mock)</title><p id="oauth-error">Invalid request: ${problem}</p>`);
    }
    const target = new URL(REDIRECT_URI);
    if (state.denied || q.get("deny") === "1") target.searchParams.set("error", "access_denied");
    else target.searchParams.set("code", GOOD_CODE);
    target.searchParams.set("state", q.get("state"));
    res.writeHead(302, { location: target.toString() });
    res.end();
    return;
  }
  if (req.method === "GET" && /^\/covers\/[A-Za-z0-9_-]+\.png$/.test(p)) {
    const png = coverPng(path.basename(p, ".png"));
    res.writeHead(200, { "content-type": "image/png", "content-length": png.length });
    res.end(png);
    return;
  }
  sendJson(res, 404, { errors: ["not found"] });
}

/**
 * Starts the mock itch server.
 * @returns {Promise<{port:number,url:string,requestLog:Array<object>,state:object,close:()=>Promise<void>}>}
 */
export async function startMockItch({ port = 0, logPath = DEFAULT_LOG_PATH } = {}) {
  const requestLog = [];
  const state = {
    denied: false,
    authorizeLoads: 0,
    log(entry) {
      requestLog.push(entry);
      if (!logPath) return;
      try {
        appendFileSync(logPath, `${JSON.stringify(entry)}\n`, "utf8");
      } catch {
        // A debugging aid only.
      }
    },
  };
  const server = http.createServer((req, res) => {
    handleRequest(req, res, state).catch(() => {
      try { sendJson(res, 500, { errors: ["mock error"] }); } catch { /* closed */ }
    });
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => {
      server.removeListener("error", reject);
      resolve();
    });
  });
  const actualPort = server.address().port;
  return {
    port: actualPort,
    url: `http://127.0.0.1:${actualPort}`,
    requestLog,
    state,
    close: () => new Promise((resolve, reject) => {
      server.closeAllConnections?.();
      server.close((err) => (err ? reject(err) : resolve()));
    }),
  };
}

function isMainModule() {
  return process.argv[1] && import.meta.url === `file://${process.argv[1]}`;
}

if (isMainModule()) {
  const args = process.argv.slice(2);
  let port = 0;
  let logPath = DEFAULT_LOG_PATH;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--port" && args[i + 1]) { port = Number(args[++i]); }
    else if (args[i] === "--log" && args[i + 1]) { logPath = path.resolve(args[++i]); }
  }
  const handle = await startMockItch({ port, logPath });
  // e2e.sh scrapes this exact line.
  console.log(`MOCK_ITCH_URL=${handle.url}`);
  const shutdown = async () => { await handle.close(); process.exit(0); };
  process.on("SIGINT", shutdown);
  process.on("SIGTERM", shutdown);
}
