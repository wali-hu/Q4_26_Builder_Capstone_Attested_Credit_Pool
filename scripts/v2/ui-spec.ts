/**
 * SPEC-v2 section 10 (REQ-180 to REQ-188): web page v2.1 and relayer RPC retries. Each REQ case is a
 * named test that prints PASS or FAIL; the exit code is 1 if any fails. LOCAL VALIDATOR ONLY (it
 * injects a demo key into the page).
 *
 * Needs: solana-test-validator with the private pool program and `--limit-ledger-size 50000000` (the
 * default keeps 10,000 shreds and drops the pool's early transactions, so the page cannot rebuild its tree), `scripts/v2/e2e.ts --pool 1` run on it
 * with the same ACP_V2_DIR, ports 8080, 8787, 8789, 8790, 8890 and 8891 free, Chromium at $CHROME.
 *   RPC_URL=http://127.0.0.1:8899 FUNDER_KEYPAIR=<local key> ACP_V2_DIR=<local dir> \
 *     npx tsx scripts/v2/ui-spec.ts [--only REQ-181]
 *
 * Started here: a static server for the repo (8080), the pool's relayer (8787), a fake relayer that
 * answers every action with an HTML error (8789), a second relayer whose RPC goes through a test
 * proxy (8790), and the test proxy in front of the validator (8890). Its modes: "pass", "limit10"
 * (429 after 10 getTransaction per 10 s, like the public devnet RPC), "always429" (every
 * getTransaction), "dropFirstBlockhash" (cuts the first getLatestBlockhash), "dropSendResponse"
 * (forwards sendTransaction, then cuts the connection before the answer).
 *
 * Page contract these tests rely on (web/v2/index.html):
 *   kept from v2:  #poolAddr #relayerUrl #maxFee #load #idle #out #shares #price #poolMeta #connect
 *                  #depAmt #deposit #noteSel(select) #wdShares #withdraw #cred #att #drawAmt #rate
 *                  #draw #events(tbody rows) #log(one div per line, errors "<action>: ...")
 *                  window.solanaWeb3, `$("load").onclick` set when the page is ready
 *   new:           button[data-theme-choice=light|dark|system], html[data-theme=light|dark],
 *                  localStorage "pcp-theme" and "pcp-rpc", #rpcUrl, #msg-<action> (load, connect,
 *                  deposit, withdraw, draw), #stage-deposit, #why-deposit, #wallet, #walletSol,
 *                  #walletUsdc, #cluster, #disconnect, #demoPools, #copyPool,
 *                  [role=tab][data-p=invest|borrow|observe], CSS variables --bg --surface --surface2
 *                  --text --muted --accent --ok --err --warn --btn --btn-text
 */
import { spawn } from "child_process";
import * as fs from "fs";
import * as http from "http";
import * as net from "net";
import * as os from "os";
import * as path from "path";
import nacl from "tweetnacl";

process.env.RELAYER_ORIGINS = "http://127.0.0.1:8080";
const RPC = process.env.RPC_URL ?? "";
if (!RPC.includes("127.0.0.1")) { console.error("local validator only (RPC_URL=http://127.0.0.1:8899)"); process.exit(2); }
const CHROME = process.env.CHROME ?? `${os.homedir()}/.cache/ms-playwright/chromium-1140/chrome-linux/chrome`;
const ROOT = path.resolve(__dirname, "../..");
const PROXY = "http://127.0.0.1:8890";
const DEVNET_POOLS = ["8hbUL2CVLAc5yQD1cwaCoe5bQshDXRZz56VDb92vUXNL", "EBaYfh6hCCevyYJ38vp3Epgp8cDoJ2RR7nQ9y4vDWae6"];
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const only = process.argv.includes("--only") ? process.argv[process.argv.indexOf("--only") + 1] : "";

// ---------- test proxy in front of the validator ----------
type Mode = "pass" | "limit10" | "always429" | "dropFirstBlockhash" | "dropSendResponse";
const proxy = { mode: "pass" as Mode, gtx: [] as number[], sends: 0, droppedBlockhash: false, delaySigsMs: 0 };
function startProxy() {
  return http.createServer(async (req, res) => {
    res.setHeader("Access-Control-Allow-Origin", "*");
    res.setHeader("Access-Control-Allow-Headers", "*");
    if (req.method === "OPTIONS") return res.end();
    let body = "";
    for await (const c of req) body += c;
    const j = JSON.parse(body);
    const methods: string[] = (Array.isArray(j) ? j : [j]).map((x: any) => x.method);
    const id = Array.isArray(j) ? null : j.id;
    if (methods.includes("getTransaction") && (proxy.mode === "limit10" || proxy.mode === "always429")) {
      const now = Date.now();
      proxy.gtx = proxy.gtx.filter((t) => now - t < 10_000);
      if (proxy.mode === "always429" || proxy.gtx.length >= 10) {
        res.writeHead(429, { "content-type": "application/json" });
        return res.end(JSON.stringify({ jsonrpc: "2.0", error: { code: 429, message: "Too many requests for a specific RPC call" }, id }));
      }
      proxy.gtx.push(now);
    }
    if (methods.includes("getLatestBlockhash") && proxy.mode === "dropFirstBlockhash" && !proxy.droppedBlockhash) {
      proxy.droppedBlockhash = true;
      return req.socket.destroy();
    }
    if (methods.includes("getSignaturesForAddress") && proxy.delaySigsMs) await sleep(proxy.delaySigsMs);
    if (methods.includes("sendTransaction")) proxy.sends += 1;
    const up = await fetch(RPC, { method: "POST", headers: { "content-type": "application/json" }, body });
    const text = await up.text();
    if (methods.includes("sendTransaction") && proxy.mode === "dropSendResponse") return req.socket.destroy();
    res.writeHead(up.status, { "content-type": "application/json" });
    res.end(text);
  }).listen(8890, "127.0.0.1");
}
// Websocket of the proxy (web3 uses the RPC port + 1): a plain TCP pipe to the validator's websocket.
function startWsPipe() {
  return net.createServer((c) => { const u = net.connect(Number(new URL(RPC).port) + 1, "127.0.0.1"); c.pipe(u).pipe(c); c.on("error", () => u.destroy()); u.on("error", () => c.destroy()); }).listen(8891, "127.0.0.1");
}
// Runs a check script without blocking this process (its page server and relayer must keep answering).
const run = (args: string[]) => new Promise<{ status: number | null; out: string }>((resolve) => {
  const c = spawn("npx", args, { cwd: ROOT, env: process.env });
  let out = "";
  c.stdout.on("data", (d) => (out += d)); c.stderr.on("data", (d) => (out += d));
  const timer = setTimeout(() => c.kill(), 600_000);
  c.on("close", (status) => { clearTimeout(timer); resolve({ status, out }); });
});

// ---------- static server for the repo (as `npm run web:v2`) ----------
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".json": "application/json", ".wasm": "application/wasm", ".css": "text/css" };
function startStatic() {
  return http.createServer((req, res) => {
    const u = new URL(req.url ?? "/", "http://x");
    let f = path.join(ROOT, decodeURIComponent(u.pathname));
    if (!f.startsWith(ROOT)) { res.statusCode = 403; return res.end(); }
    if (fs.existsSync(f) && fs.statSync(f).isDirectory()) f = path.join(f, "index.html");
    if (!fs.existsSync(f)) { res.statusCode = 404; return res.end(); }
    res.setHeader("content-type", TYPES[path.extname(f)] ?? "application/octet-stream");
    fs.createReadStream(f).pipe(res);
  }).listen(8080, "127.0.0.1");
}

// ---------- a fresh headless Chromium per test ----------
type Page = Awaited<ReturnType<typeof openPage>>;
async function openPage(opts: { mobile?: boolean; width?: number } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pcp-ui-"));
  // Never attach to a browser left over from an earlier run (its localStorage would leak into this one).
  if (await fetch("http://127.0.0.1:9335/json/version").then(() => true, () => false)) throw new Error("port 9335 is in use (an old Chromium?); stop it first");
  const chrome = spawn(CHROME, ["--headless=new", "--no-sandbox", "--disable-gpu", "--remote-debugging-port=9335", `--user-data-dir=${dir}`, "about:blank"], { stdio: "ignore" });
  let targets: any[] = [];
  for (let i = 0; i < 60 && !targets.length; i++) { await sleep(250); targets = await fetch("http://127.0.0.1:9335/json").then((r) => r.json()).catch(() => []); }
  const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const pending = new Map<number, (v: any) => void>();
  const exceptions: string[] = [];
  const cdp = (method: string, params: any = {}) => new Promise<any>((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  ws.onmessage = (m) => {
    const j = JSON.parse(String(m.data));
    if (j.id && pending.has(j.id)) { pending.get(j.id)!(j); pending.delete(j.id); }
    if (j.method === "Page.javascriptDialogOpening") void cdp("Page.handleJavaScriptDialog", { accept: true });
    if (j.method === "Runtime.exceptionThrown") exceptions.push(String(j.params.exceptionDetails?.exception?.description ?? j.params.exceptionDetails?.text));
  };
  await cdp("Page.enable");
  await cdp("Runtime.enable");
  if (opts.width) await cdp("Emulation.setDeviceMetricsOverride", { width: opts.width, height: 900, deviceScaleFactor: 1, mobile: !!opts.mobile });
  const evalJs = async (expr: string) => {
    const r = await cdp("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
    if (r.result?.exceptionDetails) throw new Error(`page eval failed: ${r.result.exceptionDetails.exception?.description ?? r.result.exceptionDetails.text}`);
    return r.result?.result?.value;
  };
  const waitFor = async (expr: string, what: string, ms = 60_000) => {
    for (const t0 = Date.now(); Date.now() - t0 < ms; await sleep(250)) if (await evalJs(`(() => { try { return ${expr}; } catch { return false; } })()`)) return;
    throw new Error(`timeout: ${what}; log: ${String(await evalJs(`document.getElementById("log")?.innerText ?? ""`)).split("\n").slice(0, 4).join(" | ")}`);
  };
  const text = (sel: string) => evalJs(`document.querySelector(${JSON.stringify(sel)})?.innerText ?? null`);
  const has = (sel: string) => evalJs(`!!document.querySelector(${JSON.stringify(sel)})`);
  const click = (sel: string) => evalJs(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error("no element ${sel.replace(/"/g, "'")}"); e.click(); })()`);
  const set = (sel: string, v: string) => evalJs(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error("no element ${sel.replace(/"/g, "'")}"); e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  const goto = async (url: string) => {
    await cdp("Page.navigate", { url });
    await waitFor(`!!window.solanaWeb3 && !!document.getElementById("load")?.onclick`, "page ready");
  };
  const close = () => { chrome.kill(); ws.close(); setTimeout(() => fs.rmSync(dir, { recursive: true, force: true }), 500); };
  return { cdp, evalJs, waitFor, text, has, click, set, goto, close, exceptions };
}
const pageUrl = (rpc = RPC) => `http://127.0.0.1:8080/web/v2/?rpc=${encodeURIComponent(rpc)}`;

// ---------- WCAG contrast ----------
function lum(c: string) {
  const m = c.trim().match(/^#([0-9a-f]{6})$/i) ?? c.trim().match(/^#([0-9a-f]{3})$/i);
  if (!m) throw new Error(`colour is not #rgb or #rrggbb: "${c}"`);
  const h = m[1].length === 3 ? m[1].split("").map((x) => x + x).join("") : m[1];
  const v = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((x) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
  return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
}
const contrast = (a: string, b: string) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

async function main() {
  // Libraries read RPC_URL and RELAYER_ORIGINS when they load, so they are imported after the env is set.
  const web3 = await import("@solana/web3.js");
  const L = await import("./lib");
  const R = await import("./relayer");
  (globalThis as any).Worker ??= class { constructor() { throw new Error("no Web Workers in Node"); } };
  (globalThis as any).self ??= globalThis;
  // @ts-ignore plain ESM
  const B = await import("../../web/v2/client.bundle.js");
  const idl = JSON.parse(fs.readFileSync(`${ROOT}/web/v2/idl.json`, "utf8"));
  const s0 = L.loadState();
  const ctx = L.connect();
  const admin = L.actor("admin").publicKey;
  const mint = new web3.PublicKey(s0.mint!);
  const P = L.pdas(ctx.program.programId, admin, BigInt(s0.poolId!), mint);
  const client = B.makeClient(web3, idl, ctx.connection);
  const viewing = Uint8Array.from(Buffer.from(s0.viewingSecret.replace(/^0x/, ""), "hex"));
  const inv = L.actor("investor2");
  const usdcOf = async (owner: any) => BigInt((await ctx.connection.getTokenAccountBalance(L.ata(mint, owner))).value.amount);

  const servers: any[] = [startStatic(), startProxy(), startWsPipe()];
  const rel = new R.Relayer(L.connect(L.actor("relayer")), admin, BigInt(s0.poolId!), mint);
  servers.push(R.serve(rel, 8787, viewing) as any);
  // Relayer 2: same key, its RPC through the test proxy (websocket confirmations go to the validator).
  const c2 = L.connect(L.actor("relayer"));
  const rel2 = new R.Relayer({ ...c2, connection: new web3.Connection(PROXY, { commitment: "confirmed", wsEndpoint: RPC.replace("http", "ws").replace("8899", "8900") }) }, admin, BigInt(s0.poolId!), mint);
  servers.push(R.serve(rel2, 8790, viewing) as any);
  // Fake relayer: the real /info, an HTML error for every action.
  servers.push(http.createServer(async (req, res) => {
    res.setHeader("Access-Control-Allow-Origin", "http://127.0.0.1:8080");
    res.setHeader("Access-Control-Allow-Headers", "content-type");
    if (req.method === "OPTIONS") return res.end();
    for await (const _ of req) { /* drain */ }
    if (req.url === "/info") { res.setHeader("content-type", "application/json"); return res.end(await (await fetch("http://127.0.0.1:8787/info")).text()); }
    res.writeHead(400, { "content-type": "application/json" });
    res.end(JSON.stringify({ error: `<img src=x onerror="window.__pwned=1">boom` }));
  }).listen(8789, "127.0.0.1"));
  const info = await (await fetch("http://127.0.0.1:8787/info")).json();

  // The pool needs at least 30 transactions for REQ-181 (deposits of 1 USDC by investor1).
  const countSigs = async () => (await ctx.connection.getSignaturesForAddress(P.pool, { limit: 1000 }, "confirmed")).length;
  for (let n = await countSigs(); n < 30; n++) {
    const s = await client.loadPool(P.pool);
    const { tx } = await client.depositTx(L.actor("investor1").publicKey, s, 1_000_000n, `fill-${n}`);
    tx.recentBlockhash = (await ctx.connection.getLatestBlockhash()).blockhash;
    tx.sign(L.actor("investor1"));
    await ctx.connection.confirmTransaction(await ctx.connection.sendRawTransaction(tx.serialize()), "confirmed");
  }
  console.log(`setup: pool ${P.pool.toBase58()}, ${await countSigs()} transactions, relayer ${info.relayer}`);

  // Page helpers shared by tests.
  const injectWallet = (p: Page, delayMs = 0) => p.evalJs(`(() => { const kp = solanaWeb3.Keypair.fromSecretKey(Uint8Array.from(${JSON.stringify(Array.from(inv.secretKey))}));
    window.solana = { isPhantom: true, publicKey: kp.publicKey, connect: async () => ({ publicKey: kp.publicKey }), disconnect: async () => {},
      signTransaction: async (tx) => { await new Promise((r) => setTimeout(r, ${delayMs})); tx.partialSign(kp); return tx; } }; })()`);
  const loadPool = async (p: Page, relayer = "http://127.0.0.1:8787") => {
    await p.set("#poolAddr", P.pool.toBase58());
    await p.set("#relayerUrl", relayer);
    await p.click("#load");
    await p.waitFor(`document.getElementById("idle").innerText.trim() !== "-" && document.getElementById("idle").innerText.trim() !== ""`, "pool loaded", 120_000);
  };
  const logLines = async (p: Page) => String((await p.text("#log")) ?? "").split("\n");
  const waitLine = async (p: Page, done: string, label: string, ms = 120_000) => {
    for (const t0 = Date.now(); Date.now() - t0 < ms; await sleep(300)) {
      const lines = await logLines(p);
      const err = lines.find((l) => l.startsWith(`${label}: `));
      if (err) throw new Error(`page error: ${err}`);
      if (lines.some((l) => l.startsWith(`${done} `))) return;
    }
    throw new Error(`timeout waiting for "${done}"`);
  };
  const freshAttestation = async (k: bigint, collateral: bigint) => {
    await L.zk.initPoseidon();
    const salt = L.zk.randomField();
    const c = L.zk.attCommitment(collateral, L.zk.borrowerId(k), salt);
    const msg = L.zk.attMessage(P.pool.toBytes(), c, await L.clockNow(ctx.connection));
    return { collateral: collateral.toString(), attSalt: salt.toString(), attCommitment: L.toHex(L.zk.be32(c)), attestor: L.toHex(L.actor("attestor").publicKey.toBytes()), message: L.toHex(msg), signature: L.toHex(nacl.sign.detached(msg, L.actor("attestor").secretKey)) };
  };
  const drawBody = async (amount: bigint) => {
    await L.zk.initPoseidon();
    const ks = s0.kyc.map((h) => BigInt(h));
    const cred = L.zk.kycCredential(ks.map((k) => L.zk.borrowerId(k)), ks[1]);
    const att = await freshAttestation(ks[1], 300_000_000n);
    const mem = (f: string) => ({ type: "mem", data: new Uint8Array(fs.readFileSync(`${ROOT}/${f}`)) });
    const keys = [mem("zk/keys/draw.wasm"), mem("zk/keys/draw_final.zkey"), { singleThread: true }];
    return client.drawRequest(await client.loadPool(P.pool), cred, att, amount, 700, web3.Keypair.generate().publicKey, keys, "ui-spec");
  };

  const tests: [string, () => Promise<void>][] = [];
  const t = (name: string, f: (p: Page) => Promise<void>, opts: { mobile?: boolean; width?: number; noPage?: boolean } = {}) =>
    tests.push([name, async () => { if (opts.noPage) return f(undefined as any); const p = await openPage(opts); try { await f(p); } finally { p.close(); await sleep(400); } }]);
  const must = (ok: unknown, what: string) => { if (!ok) throw new Error(what); };

  // ---------------- REQ-180 Light and dark theme ----------------
  t("REQ-180 a: Light then Dark is chosen with the switch and kept after reload", async (p) => {
    await p.goto(pageUrl());
    must(await p.has(`button[data-theme-choice="light"]`), "no theme switch button[data-theme-choice]");
    await p.click(`button[data-theme-choice="light"]`);
    must((await p.evalJs(`document.documentElement.dataset.theme`)) === "light", "Light did not set html[data-theme=light]");
    await p.click(`button[data-theme-choice="dark"]`);
    await p.goto(pageUrl());
    must((await p.evalJs(`document.documentElement.dataset.theme`)) === "dark", "Dark was not kept after reload");
  });
  t("REQ-180 b: System follows the OS colour scheme", async (p) => {
    await p.goto(pageUrl());
    must(await p.has(`button[data-theme-choice="system"]`), "no System choice");
    await p.click(`button[data-theme-choice="system"]`);
    for (const os_ of ["dark", "light"]) {
      await p.cdp("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: os_ }] });
      await p.goto(pageUrl());
      must((await p.evalJs(`document.documentElement.dataset.theme`)) === os_, `System with an OS in ${os_} mode gave ${await p.evalJs(`document.documentElement.dataset.theme`)}`);
    }
  });
  t("REQ-180 c: text, muted, accent, ok, err, warn and button text reach 4.5:1 in both themes", async (p) => {
    await p.goto(pageUrl());
    const low: string[] = [];
    for (const theme of ["light", "dark"]) {
      must(await p.has(`button[data-theme-choice="${theme}"]`), "no theme switch");
      await p.click(`button[data-theme-choice="${theme}"]`);
      const v = JSON.parse(await p.evalJs(`JSON.stringify(Object.fromEntries(["bg","surface","surface2","text","muted","accent","ok","err","warn","btn","btn-text"].map((k) => [k, getComputedStyle(document.documentElement).getPropertyValue("--" + k).trim()])))`));
      for (const fg of ["text", "muted", "accent", "ok", "err", "warn"]) for (const bg of ["bg", "surface", "surface2"]) {
        const r = contrast(v[fg], v[bg]); if (!(r >= 4.5)) low.push(`${theme} ${fg} on ${bg} ${r.toFixed(2)}`);
      }
      const r = contrast(v["btn-text"], v.btn); if (!(r >= 4.5)) low.push(`${theme} btn-text on btn ${r.toFixed(2)}`);
    }
    must(!low.length, `below 4.5:1: ${low.join(", ")}`);
  });
  t("REQ-180 d: the theme is applied by a head script before the stylesheet (no flash)", async () => {
    const html = fs.readFileSync(`${ROOT}/web/v2/index.html`, "utf8");
    const head = html.slice(0, html.indexOf("</head>"));
    const script = head.search(/<script>[^<]*pcp-theme[^<]*data(set\.theme|-theme)/s);
    const style = head.search(/<style|<link[^>]+stylesheet/);
    must(script >= 0, "no inline head script that reads pcp-theme and sets the theme");
    must(style < 0 || script < style, "the theme script comes after the stylesheet");
  }, { noPage: true });
  t("REQ-180 e (must fail): no colour outside the theme variable blocks", async () => {
    const html = fs.readFileSync(`${ROOT}/web/v2/index.html`, "utf8");
    const css = [...html.matchAll(/<style>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join("\n");
    const outside = css.replace(/(?:^|})\s*([^{}]*)\{([^{}]*)\}/g, (all, sel: string) => (/^\s*(:root|\[data-theme="?(light|dark)"?\])(\s*,\s*(:root|\[data-theme="?(light|dark)"?\]))*\s*$/.test(sel) ? "}" : all));
    const bad = [...outside.matchAll(/#[0-9a-fA-F]{3,8}\b|\b(rgba?|hsla?)\(/g)].map((m) => m[0]);
    const inline = [...html.matchAll(/style="[^"]*(#[0-9a-fA-F]{3,8}\b|rgba?\()/g)].map((m) => m[1]);
    must(!bad.length && !inline.length, `colours outside the theme blocks: ${[...new Set([...bad, ...inline])].slice(0, 8).join(" ")}`);
  }, { noPage: true });

  // ---------------- REQ-181 RPC that survives the public rate limit ----------------
  t("REQ-181 a: a pool of 30+ transactions loads through an RPC that 429s after 10 getTransaction per 10 s", async (p) => {
    const want = (await client.events(P.pool)).length;
    proxy.mode = "limit10"; proxy.gtx = [];
    try {
      await p.goto(pageUrl(PROXY));
      await loadPool(p);
      await p.waitFor(`document.querySelectorAll("#events tr").length >= ${want}`, `${want} rows in the observer table`, 150_000);
      const rows = await p.evalJs(`document.querySelectorAll("#events tr").length`);
      must(rows === want, `observer table has ${rows} rows, the chain has ${want} events`);
    } finally { proxy.mode = "pass"; }
  });
  t("REQ-181 b: the RPC can be set in the page and is kept", async (p) => {
    await p.goto(`http://127.0.0.1:8080/web/v2/`);
    must(await p.has("#rpcUrl"), "no #rpcUrl field");
    await p.set("#rpcUrl", RPC);
    await p.goto(`http://127.0.0.1:8080/web/v2/`);
    must((await p.evalJs(`document.getElementById("rpcUrl").value`)) === RPC, "the RPC was not kept after reload");
    await loadPool(p);
  });
  t("REQ-181 c (must fail): a lasting 429 gives one readable error and keeps the previous pool data", async (p) => {
    proxy.mode = "pass";
    await p.goto(pageUrl(PROXY));
    await loadPool(p);
    const before = { idle: await p.text("#idle"), rows: await p.evalJs(`document.querySelectorAll("#events tr").length`) };
    proxy.mode = "always429";
    try {
      await p.click("#load");
      await p.waitFor(`/rate limit/i.test(document.getElementById("msg-load")?.innerText ?? "")`, "a rate-limit message in #msg-load", 150_000);
      const msg = String(await p.text("#msg-load"));
      must(!/jsonrpc|"error"/.test(msg), `raw JSON in the message: ${msg}`);
      must((await p.text("#idle")) === before.idle, "pool numbers changed after the failed load");
      must((await p.evalJs(`document.querySelectorAll("#events tr").length`)) === before.rows, "the observer table changed (partial list)");
    } finally { proxy.mode = "pass"; }
  });

  // ---------------- REQ-182 Clear steps and state ----------------
  t("REQ-182 a: a disabled deposit says why (connect a wallet first, then load the pool first)", async (p) => {
    await p.goto(pageUrl());
    must(await p.evalJs(`document.getElementById("deposit").disabled`), "deposit is not disabled before connect");
    must(/connect a wallet first/i.test(String(await p.text("#why-deposit"))), "#why-deposit does not say 'connect a wallet first'");
    await injectWallet(p);
    await p.click("#connect");
    await sleep(500);
    must(await p.evalJs(`document.getElementById("deposit").disabled`), "deposit enabled before the pool is loaded");
    must(/load the pool first/i.test(String(await p.text("#why-deposit"))), "#why-deposit does not say 'load the pool first'");
    await loadPool(p);
    must(!(await p.evalJs(`document.getElementById("deposit").disabled`)), "deposit still disabled after connect and load");
  });
  t("REQ-182 b (must fail): a withdraw clicked right after a deposit waits for the reload", async (p) => {
    // The proxy slows getSignaturesForAddress by 3 s, so the click always lands while the page reloads
    // its events after the deposit (on 6 Dec a fast click got "events show 5 notes, the tree holds 6").
    await p.goto(pageUrl(PROXY));
    await injectWallet(p);
    await p.click("#connect");
    await loadPool(p);
    proxy.delaySigsMs = 3000;
    try {
      await p.set("#depAmt", "2");
      await p.click("#deposit");
      await waitLine(p, "deposited", "deposit");
      await p.evalJs(`(() => { const s = document.getElementById("noteSel"); s.value = String(s.options.length - 1); s.dispatchEvent(new Event("change")); })()`);
      await p.set("#wdShares", "1");
      await p.click("#withdraw");
      await waitLine(p, "withdrew", "withdraw");
    } finally { proxy.delaySigsMs = 0; }
  });

  // ---------------- REQ-183 Readable progress and errors ----------------
  t("REQ-183 a: a deposit shows 'waiting for wallet', then 'confirmed' with a link", async (p) => {
    await p.goto(pageUrl());
    await injectWallet(p, 2500);
    await p.click("#connect");
    await loadPool(p);
    await p.set("#depAmt", "1");
    await p.click("#deposit");
    await p.waitFor(`/waiting for wallet/i.test(document.getElementById("stage-deposit")?.innerText ?? "")`, "#stage-deposit 'waiting for wallet'", 5_000);
    await p.waitFor(`/confirmed/i.test(document.getElementById("stage-deposit")?.innerText ?? "") && !!document.querySelector("#stage-deposit a[href*='explorer']")`, "#stage-deposit 'confirmed' with an explorer link", 60_000);
  });
  t("REQ-183 b (must fail): Draw with an empty KYC box names the box, no parser message", async (p) => {
    await p.goto(pageUrl());
    await loadPool(p);
    await p.set("#cred", "");
    await p.set("#att", JSON.stringify(await freshAttestation(BigInt(s0.kyc[0]), 100_000_000n)));
    await p.set("#drawAmt", "5");
    await p.click("#draw");
    await p.waitFor(`/paste the KYC credential JSON/i.test(document.getElementById("msg-draw")?.innerText ?? "")`, "#msg-draw 'paste the KYC credential JSON'", 10_000);
    must(!(await logLines(p)).some((l) => /Unexpected end of JSON/.test(l)), "the parser message is still shown");
  });
  t("REQ-183 c / REQ-187 (must fail): a relayer error is shown as text, never as HTML or raw JSON", async (p) => {
    await p.goto(pageUrl());
    await injectWallet(p);
    await p.click("#connect");
    await loadPool(p, "http://127.0.0.1:8789");
    await p.set("#depAmt", "2");
    await p.click("#deposit");
    await waitLine(p, "deposited", "deposit");
    await sleep(1500);
    await p.evalJs(`(() => { const s = document.getElementById("noteSel"); s.value = String(s.options.length - 1); s.dispatchEvent(new Event("change")); })()`);
    await p.set("#wdShares", "1");
    await p.click("#withdraw");
    await p.waitFor(`/boom/.test(document.getElementById("msg-withdraw")?.innerText ?? "")`, "the relayer error in #msg-withdraw", 60_000);
    must(!(await p.evalJs(`!!document.querySelector("#msg-withdraw img, #log img")`)), "the relayer's HTML became an element");
    must((await p.evalJs(`window.__pwned`)) === undefined, "the relayer's HTML ran script");
    must(!/\{"error"/.test(String(await p.text("#msg-withdraw"))), "raw JSON shown");
  });

  // ---------------- REQ-184 Wallet panel ----------------
  t("REQ-184 a: the header shows address, SOL, USDC and cluster, follows a deposit and disconnects", async (p) => {
    await p.goto(pageUrl());
    await injectWallet(p);
    await p.click("#connect");
    await loadPool(p);
    for (const id of ["#wallet", "#walletSol", "#walletUsdc", "#cluster", "#disconnect"]) must(await p.has(id), `no ${id}`);
    must(String(await p.text("#wallet")).includes(inv.publicKey.toBase58().slice(0, 4)), "#wallet does not show the address");
    must(/local/i.test(String(await p.text("#cluster"))), `#cluster is "${await p.text("#cluster")}" for a local RPC`);
    const sol = (await ctx.connection.getBalance(inv.publicKey)) / 1e9;
    must(Math.abs(parseFloat(String(await p.text("#walletSol")).replace(/,/g, "")) - sol) < 0.001, `#walletSol ${await p.text("#walletSol")} vs chain ${sol}`);
    const u0 = await usdcOf(inv.publicKey);
    const shown = (s: unknown) => Math.round(parseFloat(String(s).replace(/,/g, "")) * 1e6);
    must(shown(await p.text("#walletUsdc")) === Number(u0), `#walletUsdc ${await p.text("#walletUsdc")} vs chain ${u0}`);
    await p.set("#depAmt", "3");
    await p.click("#deposit");
    await waitLine(p, "deposited", "deposit");
    await p.waitFor(`Math.round(parseFloat(document.getElementById("walletUsdc").innerText.replace(/,/g, "")) * 1e6) === ${Number(u0) - 3_000_000}`, "#walletUsdc down by 3", 20_000);
    await p.click("#disconnect");
    await p.waitFor(`/connect/i.test(document.getElementById("connect").innerText)`, "Connect shown again after Disconnect", 5_000);
  });
  t("REQ-184 b (must fail): no wallet installed gives a message and no exception", async (p) => {
    await p.goto(pageUrl());
    await p.evalJs(`delete window.solana; delete window.phantom; delete window.solflare; delete window.backpack;`);
    await p.click("#connect");
    await p.waitFor(`/install Phantom or Solflare/i.test(document.getElementById("msg-connect")?.innerText ?? "")`, "#msg-connect 'install Phantom or Solflare'", 5_000);
    must(!p.exceptions.length, `exceptions: ${p.exceptions.join(" | ")}`);
  });

  // ---------------- REQ-185 Pool address ----------------
  t("REQ-185 a: the pool field starts empty, with the demo pools and a copy button", async (p) => {
    await p.goto(`http://127.0.0.1:8080/web/v2/`);
    must((await p.evalJs(`document.getElementById("poolAddr").value`)) === "", `pool field starts with "${await p.evalJs(`document.getElementById("poolAddr").value`)}"`);
    must(await p.has("#demoPools"), "no #demoPools");
    const list = String(await p.evalJs(`document.getElementById("demoPools").innerHTML`));
    for (const a of DEVNET_POOLS) must(list.includes(a), `demo pools miss ${a}`);
    must(await p.has("#copyPool"), "no #copyPool");
  });
  t("REQ-185 b (must fail): a relayer for another pool is refused", async (p) => {
    // The fake relayer reports the real pool; type another real account as the pool instead.
    await p.goto(pageUrl());
    await p.set("#poolAddr", P.tree.toBase58());
    await p.set("#relayerUrl", "http://127.0.0.1:8787");
    await p.click("#load");
    await p.waitFor(`/relayer serves pool|not a pool|not the pool/i.test((document.getElementById("msg-load")?.innerText ?? "") + document.getElementById("log").innerText)`, "a refusal for the wrong pool", 30_000);
  });

  // ---------------- REQ-186 Small screens ----------------
  t("REQ-186: at 375 px no horizontal scroll, both themes, every tab", async (p) => {
    const bad: string[] = [];
    for (const theme of ["dark", "light"]) {
      await p.goto(pageUrl());
      await p.evalJs(`localStorage.setItem("pcp-theme", "${theme}")`);
      await p.goto(pageUrl());
      const tabs = await p.evalJs(`[...document.querySelectorAll('[role=tab][data-p]')].map((x) => x.dataset.p)`);
      must(Array.isArray(tabs) && tabs.length === 3, "no Invest / Borrow / Observe tabs");
      for (const tab of tabs) {
        await p.click(`[role=tab][data-p="${tab}"]`);
        const [sw, iw] = await p.evalJs(`[document.documentElement.scrollWidth, innerWidth]`);
        if (sw > iw) bad.push(`${theme}/${tab}: ${sw} > ${iw}`);
      }
    }
    must(!bad.length, `horizontal scroll: ${bad.join(", ")}`);
  }, { mobile: true, width: 375 });

  // ---------------- REQ-187 No safety regressions ----------------
  t("REQ-187 a: web-check still passes", async () => {
    const r = await run(["tsx", "scripts/v2/web-check.ts"]);
    const pass = (r.out.match(/^PASS/gm) ?? []).length, fail = (r.out.match(/^FAIL/gm) ?? []).length;
    must(r.status === 0 && fail === 0 && pass === 14, `web-check: exit ${r.status}, ${pass} PASS, ${fail} FAIL ${r.out.slice(-300)}`);
  }, { noPage: true });
  t("REQ-187 b: browser-check still passes", async () => {
    const r = await run(["tsx", "scripts/v2/browser-check.ts"]);
    const pass = (r.out.match(/^PASS/gm) ?? []).length;
    must(r.status === 0 && pass === 6, `browser-check: exit ${r.status}, ${pass} PASS ${r.out.split("\n").filter((l) => /FAIL/.test(l)).join(" | ")}`);
  }, { noPage: true });

  // ---------------- REQ-188 Relayer survives a short RPC failure ----------------
  t("REQ-188 a: a draw lands although the relayer's first getLatestBlockhash is cut", async () => {
    const body = await drawBody(5_000_000n);
    proxy.mode = "dropFirstBlockhash"; proxy.droppedBlockhash = false;
    try {
      const r = await fetch("http://127.0.0.1:8790/draw", { method: "POST", body: JSON.stringify(body) });
      const j = await r.json();
      must(proxy.droppedBlockhash, "the proxy did not cut a getLatestBlockhash");
      must(r.ok && j.sig, `draw refused: ${j.error}`);
    } finally { proxy.mode = "pass"; }
  }, { noPage: true });
  t("REQ-188 b (must fail): a send with an unknown result is not sent again", async () => {
    const body = await drawBody(5_000_000n);
    proxy.mode = "dropSendResponse";
    const sends0 = proxy.sends;
    try {
      const r = await fetch("http://127.0.0.1:8790/draw", { method: "POST", body: JSON.stringify(body) });
      const j = await r.json();
      must(proxy.sends - sends0 === 1, `the relayer sent ${proxy.sends - sends0} times`);
      must(!r.ok && /status unknown, check [1-9A-HJ-NP-Za-km-z]{80,90}/.test(String(j.error)), `answer was: ${r.status} ${j.error ?? j.sig}`);
    } finally { proxy.mode = "pass"; }
  }, { noPage: true });

  // ---------------- run ----------------
  let failed = 0, ran = 0;
  for (const [name, f] of tests) {
    if (only && !name.startsWith(only)) continue;
    ran++;
    const t0 = Date.now();
    try { await f(); console.log(`PASS  ${name} (${((Date.now() - t0) / 1000).toFixed(1)} s)`); }
    catch (e: any) { failed++; console.log(`FAIL  ${name}\n      ${String(e.message ?? e).slice(0, 400)}`); }
  }
  console.log(`\n${ran - failed} passed, ${failed} failed, ${ran} total`);
  for (const s of servers) s?.close?.();
  await B.zk.terminate?.();
  await L.zk.terminate?.();
  process.exit(failed ? 1 : 0);
}

main().catch((e) => { console.error(e); process.exit(1); });
