/**
 * One command for the local demo (SPEC-v2 REQ-189, REQ-190). Starts, in this one process:
 *   - the page server on http://127.0.0.1:8080: only web/v2/ and zk/keys/ (no repo files, no listing)
 *   - the pool's relayer on http://127.0.0.1:8787 (scripts/v2/relayer.ts)
 *   - with --demo-issuer: the demo issuer on http://127.0.0.1:8788, a local stand-in for the fund admin (KYC
 *     credentials of the two demo borrowers) and the attestor (signs a collateral attestation for this pool).
 * Ctrl+C stops all three.
 *
 *   npm run demo                         devnet, pool and mint from the demo state (POOL_ID, MINT, RPC_URL to override)
 *   RPC_URL=http://127.0.0.1:8899 ACP_V2_DIR=... npx tsx scripts/v2/demo.ts --demo-issuer      local validator
 *
 * The issuer is for a demo only: anyone who can reach it gets a borrower's KYC secret. It listens on 127.0.0.1
 * and answers only requests without an Origin or from the page's origin (RELAYER_ORIGINS).
 */
import * as fs from "fs";
import * as http from "http";
import * as path from "path";
import { PublicKey } from "@solana/web3.js";
import nacl from "tweetnacl";
import { actor, clockNow, connect, fromHex, loadState, pdas, toHex, zk } from "./lib";
import { Relayer, serve } from "./relayer";

const ROOT = path.resolve(__dirname, "../..");
const ORIGINS = (process.env.RELAYER_ORIGINS ?? "http://127.0.0.1:8080,http://localhost:8080").split(",");
const TYPES: Record<string, string> = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".mjs": "text/javascript", ".json": "application/json", ".wasm": "application/wasm", ".zkey": "application/octet-stream" };
const U64_MAX = 0xffffffffffffffffn;
const FIELD = 21888242871839275222246405745257275088548364400416034343698204186575808495617n; // BN254 scalar field

/** A clear message instead of a stack trace when a port is taken (for example an old `npm run web:v2`). */
function listenOrExit(server: http.Server, port: number, what: string) {
  server.on("error", (e: any) => {
    console.error(e?.code === "EADDRINUSE" ? `port ${port} is in use: stop the other ${what} (Ctrl+C in its terminal), then run this again` : `${what}: ${e?.message ?? e}`);
    process.exit(1);
  });
  return server.listen(port, "127.0.0.1");
}

/** Static files: only regular files under web/v2/ and zk/keys/; `/web/v2/` is its index.html; `/` redirects. */
export function pageServer(port = 8080) {
  const allowed = [path.join(ROOT, "web/v2") + path.sep, path.join(ROOT, "zk/keys") + path.sep];
  const server = http.createServer((req, res) => {
    const notFound = () => { res.statusCode = 404; res.end("not found"); };
    let p: string;
    try { p = decodeURIComponent(new URL(req.url ?? "/", "http://x").pathname); } catch { return notFound(); }
    if (req.method !== "GET" && req.method !== "HEAD") { res.statusCode = 405; return res.end(); }
    if (p === "/" || p === "/web/v2") { res.statusCode = 302; res.setHeader("location", "/web/v2/"); return res.end(); }
    if (p.includes("\0")) return notFound();
    let f = path.resolve(ROOT, "." + p);
    if (p === "/web/v2/") f = path.join(ROOT, "web/v2/index.html");
    if (!allowed.some((a) => f.startsWith(a))) return notFound();
    let st: fs.Stats;
    try { st = fs.statSync(f); } catch { return notFound(); }
    if (!st.isFile()) return notFound();
    res.setHeader("content-type", TYPES[path.extname(f)] ?? "application/octet-stream");
    res.setHeader("x-content-type-options", "nosniff");
    if (req.method === "HEAD") return res.end();
    // A file that vanishes between stat and open (a rebuild of the bundle) must not stop the demo.
    fs.createReadStream(f).on("error", () => { if (!res.headersSent) res.statusCode = 404; res.end(); }).pipe(res);
  });
  return listenOrExit(server, port, "page server");
}

/** The demo issuer (REQ-190): GET /info, GET /kyc/<1|2>, POST /attest {borrowerId, collateral}. */
export function demoIssuer(pool: PublicKey, port = 8788) {
  const s = loadState();
  const ks = s.kyc.map((h) => BigInt(h));
  const ctx = connect(actor("attestor"));
  const attestor = actor("attestor");
  const server = http.createServer(async (req, res) => {
    const origin = req.headers.origin;
    const reply = (code: number, body: unknown) => {
      res.statusCode = code; res.setHeader("content-type", "application/json"); res.setHeader("x-content-type-options", "nosniff");
      res.end(JSON.stringify(body));
    };
    // Only 127.0.0.1 or localhost by name: a site whose name is re-pointed at 127.0.0.1 (DNS rebinding) is refused.
    if (!new RegExp(`^(127\\.0\\.0\\.1|localhost):${port}$`).test(String(req.headers.host ?? ""))) return reply(403, { error: "host not allowed" });
    // Only the page (or a local tool without an Origin) may use it; another site gets no CORS header.
    if (origin !== undefined && !ORIGINS.includes(origin)) return reply(403, { error: "origin not allowed" });
    if (origin) { res.setHeader("Access-Control-Allow-Origin", origin); res.setHeader("Vary", "Origin"); }
    res.setHeader("Access-Control-Allow-Headers", "content-type");
    res.setHeader("Access-Control-Allow-Methods", "GET, POST");
    if (req.method === "OPTIONS") return res.end();
    try {
      await zk.initPoseidon();
      const url = new URL(req.url ?? "/", "http://x").pathname;
      if (req.method === "GET" && url === "/info") return reply(200, { demo: true, pool: pool.toBase58(), attestor: toHex(attestor.publicKey.toBytes()), borrowers: ks.length });
      const kyc = /^\/kyc\/(.*)$/.exec(url);
      if (req.method === "GET" && kyc) {
        if (!/^[12]$/.test(kyc[1]) || Number(kyc[1]) > ks.length) return reply(400, { error: "borrower must be 1 or 2" });
        return reply(200, zk.kycCredential(ks.map((k) => zk.borrowerId(k)), ks[Number(kyc[1]) - 1]));
      }
      if (req.method === "POST" && url === "/attest") {
        let raw = "";
        for await (const c of req) { raw += c; if (raw.length > 4096) return reply(400, { error: "body too large" }); }
        let j: any;
        try { j = JSON.parse(raw); } catch { return reply(400, { error: "body is not JSON" }); }
        if (typeof j?.borrowerId !== "string" || !/^0x[0-9a-fA-F]{64}$/.test(j.borrowerId)) return reply(400, { error: "borrowerId must be 32-byte hex (0x...)" });
        const m = /^(\d{1,20})(?:\.(\d{1,6}))?$/.exec(String(j.collateral ?? ""));
        const collateral = m ? BigInt(m[1]) * 1_000_000n + BigInt((m[2] ?? "").padEnd(6, "0")) : 0n;
        if (!m || collateral <= 0n || collateral > U64_MAX) return reply(400, { error: "collateral must be a positive USDC amount" });
        // The pool is always the relayer's pool: a request cannot choose another one.
        const id = BigInt(j.borrowerId);
        if (id >= FIELD) return reply(400, { error: "borrowerId must be below the field modulus" });
        const attSalt = zk.randomField();
        const attC = zk.attCommitment(collateral, id, attSalt);
        const issuedAt = await clockNow(ctx.connection);
        const message = zk.attMessage(pool.toBytes(), attC, issuedAt);
        return reply(200, {
          pool: pool.toBase58(), attestor: toHex(attestor.publicKey.toBytes()), collateral: collateral.toString(), attSalt: attSalt.toString(),
          attCommitment: toHex(zk.be32(attC)), issuedAt: issuedAt.toString(), message: toHex(message), signature: toHex(nacl.sign.detached(message, attestor.secretKey)),
        });
      }
      reply(404, { error: "not found" });
    } catch (e: any) {
      reply(500, { error: String(e?.message ?? e).slice(0, 200) });
    }
  });
  server.requestTimeout = 10_000; // a request that never sends its body does not hold a socket for minutes
  return listenOrExit(server, port, "demo issuer");
}

if (require.main === module) {
  const s = loadState();
  if (!(process.env.POOL_ID ?? s.poolId) || !(process.env.MINT ?? s.mint)) {
    console.error("no pool id or mint: set POOL_ID and MINT, or run e2e first so the demo state names the pool");
    process.exit(1);
  }
  const poolId = BigInt(process.env.POOL_ID ?? s.poolId!);
  const mint = new PublicKey(process.env.MINT ?? s.mint!);
  const admin = actor("admin").publicKey;
  const rel = new Relayer(connect(actor("relayer")), admin, poolId, mint);
  const pool = pdas(rel.ctx.program.programId, admin, poolId, mint).pool;
  pageServer(8080);
  serve(rel, 8787, fromHex(s.viewingSecret)).on("error", (e: any) => {
    console.error(e?.code === "EADDRINUSE" ? "port 8787 is in use: stop the other relayer (Ctrl+C in its terminal), then run this again" : `relayer: ${e?.message ?? e}`);
    process.exit(1);
  });
  if (process.argv.includes("--demo-issuer")) {
    demoIssuer(pool, 8788);
    console.log("demo issuer (stands in for the fund admin and the attestor, local only) on http://127.0.0.1:8788");
  }
  console.log(`pool ${pool.toBase58()} (pool id ${poolId}), RPC ${process.env.RPC_URL ?? "https://api.devnet.solana.com"}`);
  console.log("open http://127.0.0.1:8080/web/v2/  (Ctrl+C stops everything)");
  process.on("SIGINT", () => { console.log("\nstopped"); process.exit(0); });
  process.on("SIGTERM", () => process.exit(0));
}
