/**
 * SPEC-v2 section 11 (REQ-189 to REQ-193): one-command demo, demo issuer, lighter reload, true status, devnet
 * checks. Each REQ case is a named test that prints PASS or FAIL; the exit code is 1 if any fails. LOCAL
 * VALIDATOR ONLY (it injects a demo key into the page).
 *
 * Needs: solana-test-validator with the program and `--limit-ledger-size 50000000`, an e2e pool on it
 * (`scripts/v2/e2e.ts --pool N`, same ACP_V2_DIR), ports 8080, 8787, 8788, 8890, 8891 and 9337 free, Chromium.
 *   RPC_URL=http://127.0.0.1:8899 FUNDER_KEYPAIR=<local key> ACP_V2_DIR=<local dir> \
 *     npx tsx scripts/v2/demo-spec.ts [--only REQ-190]
 *
 * Started here: `scripts/v2/demo.ts` itself (page server 8080, relayer 8787, demo issuer 8788) and a test
 * proxy in front of the validator (8890, websocket pipe 8891) that counts getTransaction calls and can hide the
 * newest signature of one getSignaturesForAddress answer.
 *
 * Page contract added by section 11 (web/v2/index.html): #issuerUrl (demo issuer, default
 * http://127.0.0.1:8788), #demoKyc and #demoAtt (Borrow tab buttons, shown only when the issuer answers for the
 * loaded pool). Everything from ui-spec.ts stays.
 */
import { spawn, ChildProcess } from "child_process";
import * as fs from "fs";
import * as http from "http";
import * as net from "net";
import * as os from "os";
import * as path from "path";

process.env.RELAYER_ORIGINS = "http://127.0.0.1:8080";
const RPC = process.env.RPC_URL ?? "";
if (!RPC.includes("127.0.0.1")) { console.error("local validator only (RPC_URL=http://127.0.0.1:8899)"); process.exit(2); }
const CHROME = process.env.CHROME ?? `${os.homedir()}/.cache/ms-playwright/chromium-1140/chrome-linux/chrome`;
const ROOT = path.resolve(__dirname, "../..");
const PROXY = "http://127.0.0.1:8890";
const ISSUER = "http://127.0.0.1:8788";
const PAGE_ORIGIN = "http://127.0.0.1:8080";
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const only = process.argv.includes("--only") ? process.argv[process.argv.indexOf("--only") + 1] : "";

// ---------- test proxy in front of the validator ----------
const proxy = { gtx: 0, hideNewestOnce: false, hid: false };
function startProxy() {
  return http.createServer(async (req, res) => {
    res.setHeader("Access-Control-Allow-Origin", "*");
    res.setHeader("Access-Control-Allow-Headers", "*");
    if (req.method === "OPTIONS") return res.end();
    let body = "";
    for await (const c of req) body += c;
    const j = JSON.parse(body);
    const methods: string[] = (Array.isArray(j) ? j : [j]).map((x: any) => x.method);
    if (methods.includes("getTransaction")) proxy.gtx += 1;
    const up = await fetch(RPC, { method: "POST", headers: { "content-type": "application/json" }, body });
    let text = await up.text();
    if (methods.includes("getSignaturesForAddress") && proxy.hideNewestOnce && !proxy.hid) {
      const r = JSON.parse(text);
      if (Array.isArray(r.result) && r.result.length) { r.result = r.result.slice(1); proxy.hid = true; text = JSON.stringify(r); }
    }
    res.writeHead(up.status, { "content-type": "application/json" });
    res.end(text);
  }).listen(8890, "127.0.0.1");
}
function startWsPipe() {
  return net.createServer((c) => { const u = net.connect(Number(new URL(RPC).port) + 1, "127.0.0.1"); c.pipe(u).pipe(c); c.on("error", () => u.destroy()); u.on("error", () => c.destroy()); }).listen(8891, "127.0.0.1");
}

// ---------- the demo process (scripts/v2/demo.ts), one node process ----------
async function startDemo(flags: string[]): Promise<{ child: ChildProcess; out: () => string }> {
  const child = spawn(process.execPath, ["--import", "tsx", "scripts/v2/demo.ts", ...flags], { cwd: ROOT, env: process.env });
  let out = "";
  child.stdout?.on("data", (d) => (out += d));
  child.stderr?.on("data", (d) => (out += d));
  for (const t0 = Date.now(); Date.now() - t0 < 60_000; await sleep(250)) {
    if (out.includes("http://127.0.0.1:8080/web/v2/")) return { child, out: () => out };
    if (child.exitCode !== null) break;
  }
  child.kill("SIGKILL");
  throw new Error(`demo.ts did not print the page URL: ${out.slice(-300)}`);
}
const stopDemo = async (d: { child: ChildProcess } | null) => {
  if (!d || d.child.exitCode !== null) return;
  d.child.kill("SIGINT");
  for (let i = 0; i < 40 && d.child.exitCode === null; i++) await sleep(100);
  if (d.child.exitCode === null) d.child.kill("SIGKILL");
};
/** Raw HTTP, so the path is sent exactly as written (fetch would normalise "..") and any Origin can be set. */
const raw = (port: number, method: string, p: string, headers: Record<string, string> = {}, body?: string) =>
  new Promise<{ status: number; headers: http.IncomingHttpHeaders; body: string }>((resolve, reject) => {
    const r = http.request({ host: "127.0.0.1", port, method, path: p, headers: { ...headers, ...(body ? { "content-type": "application/json" } : {}) } }, (res) => {
      let b = ""; res.on("data", (c) => (b += c)); res.on("end", () => resolve({ status: res.statusCode ?? 0, headers: res.headers, body: b }));
    });
    r.on("error", reject);
    if (body) r.write(body);
    r.end();
  });
const runScript = (args: string[]) => new Promise<{ status: number | null; out: string }>((resolve) => {
  const c = spawn(process.execPath, ["--import", "tsx", ...args], { cwd: ROOT, env: process.env });
  let out = "";
  c.stdout.on("data", (d) => (out += d)); c.stderr.on("data", (d) => (out += d));
  const timer = setTimeout(() => c.kill(), 300_000);
  c.on("close", (status) => { clearTimeout(timer); resolve({ status, out }); });
});

// ---------- a fresh headless Chromium per test ----------
type Page = Awaited<ReturnType<typeof openPage>>;
async function openPage() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pcp-demo-"));
  if (await fetch("http://127.0.0.1:9337/json/version").then(() => true, () => false)) throw new Error("port 9337 is in use (an old Chromium?); stop it first");
  const chrome = spawn(CHROME, ["--headless=new", "--no-sandbox", "--disable-gpu", "--remote-debugging-port=9337", `--user-data-dir=${dir}`, "about:blank"], { stdio: "ignore" });
  let targets: any[] = [];
  for (let i = 0; i < 60 && !targets.length; i++) { await sleep(250); targets = await fetch("http://127.0.0.1:9337/json").then((r) => r.json()).catch(() => []); }
  const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const pending = new Map<number, (v: any) => void>();
  const cdp = (method: string, params: any = {}) => new Promise<any>((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  ws.onmessage = (m) => {
    const j = JSON.parse(String(m.data));
    if (j.id && pending.has(j.id)) { pending.get(j.id)!(j); pending.delete(j.id); }
    if (j.method === "Page.javascriptDialogOpening") void cdp("Page.handleJavaScriptDialog", { accept: true });
  };
  await cdp("Page.enable");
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
  const click = (sel: string) => evalJs(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error("no element ${sel.replace(/"/g, "'")}"); e.click(); })()`);
  const set = (sel: string, v: string) => evalJs(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error("no element ${sel.replace(/"/g, "'")}"); e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  const goto = async (url: string) => { await cdp("Page.navigate", { url }); await waitFor(`!!window.solanaWeb3 && !!document.getElementById("load")?.onclick`, "page ready"); };
  const close = () => { chrome.kill(); ws.close(); setTimeout(() => fs.rmSync(dir, { recursive: true, force: true }), 500); };
  return { cdp, evalJs, waitFor, text, click, set, goto, close };
}
const pageUrl = (rpc = RPC) => `http://127.0.0.1:8080/web/v2/?rpc=${encodeURIComponent(rpc)}`;
const visible = (sel: string) => `(() => { const e = document.querySelector(${JSON.stringify(sel)}); return !!e && e.offsetParent !== null; })()`;

async function main() {
  const web3 = await import("@solana/web3.js");
  const L = await import("./lib");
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
  const inv = L.actor("investor2");
  const chainEvents = async () => (await client.events(P.pool)).length;

  const servers: any[] = [startProxy(), startWsPipe()];
  let demo: { child: ChildProcess; out: () => string } | null = null;

  const injectWallet = (p: Page) => p.evalJs(`(() => { const kp = solanaWeb3.Keypair.fromSecretKey(Uint8Array.from(${JSON.stringify(Array.from(inv.secretKey))}));
    window.solana = { publicKey: kp.publicKey, connect: async () => ({ publicKey: kp.publicKey }), disconnect: async () => {}, signTransaction: async (tx) => { tx.partialSign(kp); return tx; } }; })()`);
  const loadPool = async (p: Page) => {
    await p.set("#poolAddr", P.pool.toBase58());
    await p.set("#relayerUrl", "http://127.0.0.1:8787");
    await p.click("#load");
    await p.waitFor(`/pool loaded|events/.test(document.getElementById("msg-load").innerText) && document.getElementById("idle").innerText.trim() !== "-"`, "pool loaded", 120_000);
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
  const waitRowsEqualChain = async (p: Page, what: string) => {
    const want = await chainEvents();
    await p.waitFor(`document.querySelectorAll("#events tr").length === ${want} && !/reading/.test(document.getElementById("sync").innerText)`, `${what}: ${want} rows`, 60_000);
    return want;
  };

  const tests: [string, () => Promise<void>][] = [];
  const t = (name: string, f: (p: Page) => Promise<void>, opts: { noPage?: boolean } = {}) =>
    tests.push([name, async () => { if (opts.noPage) return f(undefined as any); const p = await openPage(); try { await f(p); } finally { p.close(); await sleep(400); } }]);
  const must = (ok: unknown, what: string) => { if (!ok) throw new Error(what); };

  // ---------------- REQ-189 One command for the local demo ----------------
  t("REQ-189 a: npm run demo starts the page server, the relayer and (with the flag) the issuer; Ctrl+C stops them", async () => {
    // Without --demo-issuer: no issuer.
    const plain = await startDemo([]);
    try {
      const issuer = await raw(8788, "GET", "/info").then(() => "answered", () => "refused");
      must(issuer === "refused", "the demo issuer answers without --demo-issuer");
      must((await raw(8787, "GET", "/info")).status === 200, "relayer /info is not 200");
    } finally { await stopDemo(plain); }
    must(plain.child.exitCode !== null, "Ctrl+C (SIGINT) did not stop demo.ts");
    await sleep(500);
    demo = await startDemo(["--demo-issuer"]); // kept running for the following tests
    for (const p of ["/web/v2/", "/web/v2/client.bundle.js", "/web/v2/idl.json", "/zk/keys/withdraw_final.zkey"]) {
      const r = await raw(8080, "GET", p);
      must(r.status === 200, `${p} answered ${r.status}`);
    }
    const root = await raw(8080, "GET", "/");
    must([301, 302, 307, 308].includes(root.status) && String(root.headers.location).endsWith("/web/v2/"), `"/" answered ${root.status} ${root.headers.location}`);
    must((await raw(8788, "GET", "/info", { origin: PAGE_ORIGIN })).status === 200, "issuer /info is not 200 with --demo-issuer");
  }, { noPage: true });
  t("REQ-189 b (must fail): the page server serves nothing outside web/v2 and zk/keys, and lists no directory", async () => {
    must(demo, "demo.ts is not running (REQ-189 a failed)");
    const bad = ["/.git/config", "/.git/HEAD", "/package.json", "/scripts/v2/lib.ts", "/web/v2/../../.git/HEAD", "/web/v2/%2e%2e/%2e%2e/.git/HEAD",
      "/web/v2/..%2f..%2f.git%2fHEAD", "/zk/", "/zk/keys/", "/web/", "/zk/keys/../../package.json", "/target/idl/private_credit_pool.json"];
    const got: string[] = [];
    for (const p of bad) { const r = await raw(8080, "GET", p); if (r.status !== 404) got.push(`${p} -> ${r.status}`); }
    must(!got.length, `served: ${got.join(", ")}`);
  }, { noPage: true });

  // ---------------- REQ-190 Demo issuer from the page ----------------
  t("REQ-190 a: the Borrow tab's demo buttons fill both boxes and a draw of 50 at 900 bps lands", async (p) => {
    must(demo, "demo.ts is not running");
    await p.goto(pageUrl());
    await loadPool(p);
    await p.click(`[role=tab][data-p="borrow"]`);
    await p.waitFor(visible("#demoKyc") + " && " + visible("#demoAtt"), "demo buttons shown", 15_000);
    await p.click("#demoKyc");
    await p.waitFor(`(() => { try { return "k" in JSON.parse(document.getElementById("cred").value); } catch { return false; } })()`, "KYC box filled", 15_000);
    await p.click("#demoAtt");
    await p.waitFor(`(() => { try { return "attCommitment" in JSON.parse(document.getElementById("att").value); } catch { return false; } })()`, "attestation box filled", 15_000);
    await p.set("#drawAmt", "50");
    await p.set("#rate", "900");
    await p.click("#draw");
    await waitLine(p, "drew", "draw");
    await p.waitFor(`document.getElementById("events").innerText.includes("loan drawn\\t50 USDC")`, "LoanDrawn 50 row", 60_000);
  });
  t("REQ-190 b (must fail): with no issuer the buttons are hidden and pasted JSON still draws", async (p) => {
    await p.goto(pageUrl());
    await p.set("#issuerUrl", "http://127.0.0.1:8798"); // nothing listens there
    await loadPool(p);
    await p.click(`[role=tab][data-p="borrow"]`);
    await sleep(3000);
    must(!(await p.evalJs(visible("#demoKyc"))) && !(await p.evalJs(visible("#demoAtt"))), "demo buttons shown although the issuer does not answer");
    await L.zk.initPoseidon();
    const ks = s0.kyc.map((h: string) => BigInt(h));
    const cred = L.zk.kycCredential(ks.map((k: bigint) => L.zk.borrowerId(k)), ks[1]);
    const salt = L.zk.randomField();
    const c = L.zk.attCommitment(100_000_000n, L.zk.borrowerId(ks[1]), salt);
    const msg = L.zk.attMessage(P.pool.toBytes(), c, await L.clockNow(ctx.connection));
    const nacl = (await import("tweetnacl")).default;
    const att = { collateral: "100000000", attSalt: salt.toString(), attCommitment: L.toHex(L.zk.be32(c)), attestor: L.toHex(L.actor("attestor").publicKey.toBytes()), message: L.toHex(msg), signature: L.toHex(nacl.sign.detached(msg, L.actor("attestor").secretKey)) };
    await p.set("#cred", JSON.stringify(cred));
    await p.set("#att", JSON.stringify(att));
    await p.set("#drawAmt", "20");
    await p.click("#draw");
    await waitLine(p, "drew", "draw");
  });
  t("REQ-190 c (must fail): the issuer refuses other origins and bad input, and has no pool parameter", async () => {
    must(demo, "demo.ts is not running");
    const evil = await raw(8788, "GET", "/kyc/1", { origin: "https://evil.example" });
    must(evil.status === 403 && !evil.headers["access-control-allow-origin"], `other origin: ${evil.status} ${evil.headers["access-control-allow-origin"] ?? ""}`);
    const ok = await raw(8788, "GET", "/kyc/1", { origin: PAGE_ORIGIN });
    must(ok.status === 200 && ok.headers["access-control-allow-origin"] === PAGE_ORIGIN && "k" in JSON.parse(ok.body), `page origin: ${ok.status}`);
    const k = BigInt(JSON.parse(ok.body).k);
    await L.zk.initPoseidon();
    const bid = L.zk.hex(L.zk.be32(L.zk.borrowerId(k)));
    const bad: string[] = [];
    for (const p of ["/kyc/0", "/kyc/3", "/kyc/x", "/kyc/1.5"]) { const r = await raw(8788, "GET", p, { origin: PAGE_ORIGIN }); if (r.status !== 400) bad.push(`${p} -> ${r.status}`); }
    for (const body of [{ borrowerId: bid, collateral: "-1" }, { borrowerId: bid, collateral: "abc" }, { borrowerId: bid, collateral: "0" }, { borrowerId: bid, collateral: "18446744073710" },
      { borrowerId: "0x12", collateral: "100" }, { borrowerId: "0x" + "zz".repeat(32), collateral: "100" }, { collateral: "100" }]) {
      const r = await raw(8788, "POST", "/attest", { origin: PAGE_ORIGIN }, JSON.stringify(body));
      if (r.status !== 400) bad.push(`attest ${JSON.stringify(body).slice(0, 60)} -> ${r.status}`);
    }
    must(!bad.length, `accepted: ${bad.join(", ")}`);
    const other = web3.Keypair.generate().publicKey.toBase58();
    const r = await raw(8788, "POST", "/attest", { origin: PAGE_ORIGIN }, JSON.stringify({ borrowerId: bid, collateral: "100", pool: other }));
    must(r.status === 200, `valid attest answered ${r.status} ${r.body.slice(0, 100)}`);
    const att = JSON.parse(r.body);
    must(att.pool === P.pool.toBase58(), `attested pool ${att.pool}, the relayer's pool is ${P.pool.toBase58()}`);
    must(L.toHex(L.actor("attestor").publicKey.toBytes()) === att.attestor, "not signed by the attestor key");
  }, { noPage: true });

  // ---------------- REQ-191 Lighter reload after an action ----------------
  t("REQ-191 a: the reload after a deposit sends at most 2 getTransaction and the table equals the chain", async (p) => {
    await p.goto(pageUrl(PROXY));
    await injectWallet(p);
    await p.click("#connect");
    await loadPool(p);
    await waitRowsEqualChain(p, "after load");
    proxy.gtx = 0;
    await p.set("#depAmt", "1");
    await p.click("#deposit");
    await waitLine(p, "deposited", "deposit");
    await waitRowsEqualChain(p, "after the deposit's reload");
    must(proxy.gtx <= 2, `${proxy.gtx} getTransaction calls for one deposit and its reload`);
  });
  t("REQ-191 b (must fail): a hidden newest signature makes the page fall back to a full read", async (p) => {
    await p.goto(pageUrl(PROXY));
    await injectWallet(p);
    await p.click("#connect");
    await loadPool(p);
    await waitRowsEqualChain(p, "after load");
    proxy.hideNewestOnce = true; proxy.hid = false;
    try {
      await p.set("#depAmt", "1");
      await p.click("#deposit");
      await waitLine(p, "deposited", "deposit");
      await waitRowsEqualChain(p, "after the reload with a hidden signature");
      must(proxy.hid, "the proxy did not hide a signature (no getSignaturesForAddress after the deposit)");
    } finally { proxy.hideNewestOnce = false; }
  });

  // ---------------- REQ-192 Status that stays true ----------------
  t("REQ-192 a: after a deposit, #msg-load names the same event count as the table", async (p) => {
    await p.goto(pageUrl());
    await injectWallet(p);
    await p.click("#connect");
    await loadPool(p);
    await p.set("#depAmt", "1");
    await p.click("#deposit");
    await waitLine(p, "deposited", "deposit");
    const n = await waitRowsEqualChain(p, "after the deposit");
    await p.waitFor(`new RegExp("\\\\b" + ${n} + " events").test(document.getElementById("msg-load").innerText)`, `#msg-load says ${n} events`, 10_000);
  });
  t("REQ-192 b (must fail): note cards show USDC with 2 decimals, never 6", async (p) => {
    await p.goto(pageUrl());
    await p.evalJs(`localStorage.setItem("pcp-notes", JSON.stringify([{ label: "probe", pool: ${JSON.stringify(P.pool.toBase58())}, shares: "19305019", n: "1", r: "2", commitment: "3" }]))`);
    await p.goto(pageUrl());
    await loadPool(p);
    const cards = String(await p.text("#noteCards"));
    must(/about [\d,]+\.\d{2} USDC/.test(cards), `no 2-decimal USDC value in: ${cards}`);
    must(!/\d\.\d{3,} USDC/.test(cards), `a USDC value with more than 2 decimals: ${cards}`);
  });

  // ---------------- REQ-193 Devnet tests without spending SOL ----------------
  t("REQ-193 a: test:devnet on a local e2e pool prints only PASS lines and exits 0", async () => {
    const r = await runScript(["scripts/v2/devnet-check.ts", "--pool", String(s0.poolId)]);
    const pass = (r.out.match(/^PASS/gm) ?? []).length, fail = (r.out.match(/^FAIL/gm) ?? []).length;
    must(r.status === 0 && fail === 0 && pass >= 13, `exit ${r.status}, ${pass} PASS, ${fail} FAIL: ${r.out.slice(-400)}`);
    const pkg = JSON.parse(fs.readFileSync(`${ROOT}/package.json`, "utf8"));
    must(/devnet-check\.ts/.test(pkg.scripts?.["test:devnet"] ?? ""), "no npm script test:devnet running devnet-check.ts");
    must(/demo\.ts/.test(pkg.scripts?.demo ?? ""), "no npm script demo running demo.ts");
  }, { noPage: true });
  t("REQ-193 b (must fail): a pool id with no pool gives FAIL lines and exit 1, no stack trace", async () => {
    const r = await runScript(["scripts/v2/devnet-check.ts", "--pool", "999"]);
    must(r.status === 1, `exit ${r.status}`);
    must(/^FAIL/m.test(r.out), "no FAIL line");
    must(!/\n\s+at .+:\d+:\d+/.test(r.out), `stack trace in the output: ${r.out.slice(-300)}`);
  }, { noPage: true });

  // ---------------- run ----------------
  let failed = 0, ran = 0;
  try {
    for (const [name, f] of tests) {
      if (only && !name.startsWith(only)) continue;
      if (only && !demo && /REQ-19[0-2]/.test(name) && !name.startsWith("REQ-190 b")) { try { demo = await startDemo(["--demo-issuer"]); } catch (e: any) { console.log(`      (demo.ts: ${e.message})`); } }
      ran++;
      const t0 = Date.now();
      try { await f(); console.log(`PASS  ${name} (${((Date.now() - t0) / 1000).toFixed(1)} s)`); }
      catch (e: any) { failed++; console.log(`FAIL  ${name}\n      ${String(e.message ?? e).slice(0, 400)}`); }
    }
  } finally {
    await stopDemo(demo);
    for (const s of servers) s?.close?.();
  }
  console.log(`\n${ran - failed} passed, ${failed} failed, ${ran} total`);
  await B.zk.terminate?.();
  await L.zk.terminate?.();
  process.exit(failed ? 1 : 0);
}

main().catch((e) => { console.error(e); process.exit(1); });
