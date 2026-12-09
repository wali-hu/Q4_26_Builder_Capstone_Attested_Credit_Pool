/**
 * SPEC-v2 section 12 (REQ-194): the relayer posts every reviewed loan note, even when an answer is lost or
 * it restarts. Each case is a named test that prints PASS or FAIL; exit 1 if any fails. LOCAL VALIDATOR ONLY.
 *
 * Needs: solana-test-validator with the program (as for ui-spec.ts), an e2e pool in the same ACP_V2_DIR,
 * ports 8794, 8795, 8796 and 8892 free.
 *   RPC_URL=http://127.0.0.1:8899 ACP_V2_DIR=<local dir> npx tsx scripts/v2/note-spec.ts
 *
 * Every relayer here sends through a test proxy in front of the validator (8892) that counts
 * sendTransaction calls. Armed with `cutAnswer: n` it forwards the n-th send after arming and cuts the
 * connection before the answer; armed with `blockFrom: n` it does not forward the n-th send or any later one.
 *
 * Contract (SPEC-v2 REQ-194): journal file `${ACP_V2_DIR}/relayer-notes-<pool>.json`, an object
 * `{ "<0x loan commitment>": { note, at } }`; closing the server returned by `serve` stops its journal loop.
 */
import * as fs from "fs";
import * as http from "http";
import * as path from "path";
import * as web3 from "@solana/web3.js";
import nacl from "tweetnacl";

const RPC = process.env.RPC_URL ?? "";
if (!RPC.includes("127.0.0.1")) { console.error("local validator only (RPC_URL=http://127.0.0.1:8899)"); process.exit(2); }
const ROOT = path.resolve(__dirname, "../..");
const PROXY = "http://127.0.0.1:8892";
const WS = RPC.replace("http", "ws").replace(/:(\d+)/, (_, p) => `:${Number(p) + 1}`);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const proxy = { sends: 0, sinceArm: 0, cutAnswer: 0, blockFrom: 0 };
const arm = (o: { cutAnswer?: number; blockFrom?: number }) => { proxy.sinceArm = 0; proxy.cutAnswer = o.cutAnswer ?? 0; proxy.blockFrom = o.blockFrom ?? 0; };
const disarm = () => arm({});
function startProxy() {
  return http.createServer(async (req, res) => {
    let body = "";
    for await (const c of req) body += c;
    const j = JSON.parse(body);
    const isSend = (Array.isArray(j) ? j : [j]).some((x: any) => x.method === "sendTransaction");
    let cut = false;
    if (isSend) {
      proxy.sends += 1; proxy.sinceArm += 1;
      if (proxy.blockFrom && proxy.sinceArm >= proxy.blockFrom) return req.socket.destroy();
      cut = proxy.cutAnswer === proxy.sinceArm;
    }
    const up = await fetch(RPC, { method: "POST", headers: { "content-type": "application/json" }, body });
    const text = await up.text();
    if (cut) return req.socket.destroy();
    res.writeHead(up.status, { "content-type": "application/json" });
    res.end(text);
  }).listen(8892, "127.0.0.1");
}

async function main() {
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
  const poolId = BigInt(s0.poolId!);
  const P = L.pdas(ctx.program.programId, admin, poolId, mint);
  const client = B.makeClient(web3, idl, ctx.connection);
  const viewing = L.fromHex(s0.viewingSecret);
  const journalFile = path.join(L.DIR, `relayer-notes-${P.pool.toBase58()}.json`);
  const journal = (): Record<string, { note: string; at: number }> => { try { return JSON.parse(fs.readFileSync(journalFile, "utf8")); } catch { return {}; } };
  const writeJournal = (j: object) => fs.writeFileSync(journalFile, JSON.stringify(j, null, 1));

  const proxySrv = startProxy();
  const servers: http.Server[] = [];
  const startRelayer = (port: number) => {
    const c = L.connect(L.actor("relayer"));
    const rel = new R.Relayer({ ...c, connection: new web3.Connection(PROXY, { commitment: "confirmed", wsEndpoint: WS }) }, admin, poolId, mint);
    const srv = R.serve(rel, port, viewing) as unknown as http.Server;
    servers.push(srv);
    return srv;
  };
  const close = (srv: http.Server) => new Promise<void>((r) => { srv.closeAllConnections?.(); srv.close(() => r()); });

  const attestation = async (k: bigint, signer: web3.Keypair) => {
    await L.zk.initPoseidon();
    const salt = L.zk.randomField();
    const c = L.zk.attCommitment(300_000_000n, L.zk.borrowerId(k), salt);
    const msg = L.zk.attMessage(P.pool.toBytes(), c, await L.clockNow(ctx.connection));
    return { collateral: "300000000", attSalt: salt.toString(), attCommitment: L.toHex(L.zk.be32(c)), attestor: L.toHex(signer.publicKey.toBytes()), message: L.toHex(msg), signature: L.toHex(nacl.sign.detached(msg, signer.secretKey)) };
  };
  const drawBody = async (signer = L.actor("attestor")) => {
    await L.zk.initPoseidon();
    const ks = s0.kyc.map((h) => BigInt(h));
    const cred = L.zk.kycCredential(ks.map((k) => L.zk.borrowerId(k)), ks[1]);
    const att = await attestation(ks[1], signer);
    const mem = (f: string) => ({ type: "mem", data: new Uint8Array(fs.readFileSync(`${ROOT}/${f}`)) });
    const keys = [mem("zk/keys/draw.wasm"), mem("zk/keys/draw_final.zkey"), { singleThread: true }];
    return client.drawRequest(await client.loadPool(P.pool), cred, att, 5_000_000n, 700, web3.Keypair.generate().publicKey, keys, "note-spec");
  };
  const post = async (port: number, body: unknown) => {
    const r = await fetch(`http://127.0.0.1:${port}/draw`, { method: "POST", body: JSON.stringify(body) });
    return { ok: r.ok, status: r.status, j: (await r.json()) as any };
  };
  const loanOf = (lc: string) => P.loan(L.fromHex(lc));
  const loanState = async (lc: string) => (await (ctx.program.account as any).loanRecord.fetchNullable(loanOf(lc), "confirmed")) as { notePosted: boolean } | null;
  /** Successful transactions that touched the loan account: the draw, then each note post. */
  const landed = async (lc: string) => (await ctx.connection.getSignaturesForAddress(loanOf(lc), {}, "confirmed")).filter((x) => !x.err).length;
  const until = async (what: string, f: () => Promise<boolean>, ms = 30_000) => {
    const t0 = Date.now();
    while (Date.now() - t0 < ms) { if (await f()) return; await sleep(1000); }
    throw new Error(`not within ${ms / 1000} s: ${what}`);
  };

  const tests: [string, () => Promise<void>][] = [];
  const t = (name: string, f: () => Promise<void>) => tests.push([name, f]);
  const must = (ok: unknown, what: string) => { if (!ok) throw new Error(what); };

  let relA: http.Server;
  t("REQ-194 a: a draw whose answer is lost still gets its note posted, the draw sent once", async () => {
    relA = startRelayer(8794);
    const body = await drawBody();
    const s0_ = proxy.sends;
    arm({ cutAnswer: 1 });
    const r = await post(8794, body);
    const drawSends = proxy.sends - s0_;
    disarm();
    must(drawSends === 1, `the draw was sent ${drawSends} times`);
    must(!r.ok && /status unknown, check [1-9A-HJ-NP-Za-km-z]{80,90}/.test(String(r.j.error)), `answer was ${r.status} ${r.j.error ?? r.j.sig}`);
    await until("the loan's note is posted", async () => (await loanState(body.loanCommitment))?.notePosted === true);
    await until("the journal entry is removed", async () => !journal()[body.loanCommitment], 10_000);
    must((await landed(body.loanCommitment)) === 2, `expected the draw and one note post, got ${await landed(body.loanCommitment)} transactions`);
  });

  t("REQ-194 b: a landed draw whose note answer is lost is answered 200; the note lands; no second post", async () => {
    const body = await drawBody();
    const s0_ = proxy.sends;
    arm({ cutAnswer: 2 });
    const r = await post(8794, body);
    disarm();
    must(r.ok && /^[1-9A-HJ-NP-Za-km-z]{80,90}$/.test(String(r.j.sig)), `answer was ${r.status} ${r.j.error ?? JSON.stringify(r.j)}`);
    await until("the loan's note is posted", async () => (await loanState(body.loanCommitment))?.notePosted === true);
    await until("the journal entry is removed", async () => !journal()[body.loanCommitment], 15_000);
    await sleep(6_000); // more than one journal round
    must(proxy.sends - s0_ === 2, `expected 2 sends (draw, note), got ${proxy.sends - s0_}`);
    must((await landed(body.loanCommitment)) === 2, `expected the draw and one note post, got ${await landed(body.loanCommitment)} transactions`);
  });

  t("REQ-194 e (must fail): a refused draw leaves no journal entry and sends no note", async () => {
    const body = await drawBody(web3.Keypair.generate());
    const s0_ = proxy.sends;
    const r = await post(8794, body);
    must(!r.ok && /refused/.test(String(r.j.error)), `answer was ${r.status} ${r.j.error ?? r.j.sig}`);
    must(!journal()[body.loanCommitment], "a journal entry was left for a refused draw");
    await sleep(6_000);
    must(proxy.sends - s0_ <= 1, `expected at most the one refused send, got ${proxy.sends - s0_}`);
    must((await loanState(body.loanCommitment)) === null, "a loan exists for a refused draw");
  });

  t("REQ-194 c: a relayer that starts with a journal entry for a loan without a note posts it", async () => {
    await close(relA);
    const relB = startRelayer(8795);
    const body = await drawBody();
    arm({ blockFrom: 2 }); // the draw goes through; no note post gets out while relayer B runs
    const r = await post(8795, body);
    await sleep(6_000);
    await close(relB);
    disarm();
    must(r.ok && r.j.sig, `the draw was answered ${r.status} ${r.j.error ?? JSON.stringify(r.j)}`);
    const st = await loanState(body.loanCommitment);
    must(st && st.notePosted === false, `setup: expected a loan without a note, got ${JSON.stringify(st)}`);
    must(journal()[body.loanCommitment], "setup: the journal has no entry for the loan");
    startRelayer(8796);
    await until("the restarted relayer posts the note", async () => (await loanState(body.loanCommitment))?.notePosted === true);
    await until("the journal entry is removed", async () => !journal()[body.loanCommitment], 10_000);
  });

  t("REQ-194 d (must fail): an old entry for a loan that does not exist is dropped, nothing sent", async () => {
    const lc = L.toHex(nacl.randomBytes(32));
    writeJournal({ ...journal(), [lc]: { note: L.toHex(nacl.randomBytes(64)), at: Date.now() - 3 * 60_000 } });
    const s0_ = proxy.sends;
    await until("the stale entry is dropped", async () => !journal()[lc], 15_000);
    must(proxy.sends - s0_ === 0, `expected no send, got ${proxy.sends - s0_}`);
  });

  // Added after the independent review (on top of the spec cases above).
  t("REQ-194 f (review, must fail): a second request for a loan whose note is pending is refused; the entry stays", async () => {
    const body = await drawBody();
    arm({ blockFrom: 2 }); // the draw lands; no note post gets out yet
    const r1 = await post(8796, body);
    await sleep(3_000); // past the request's own hold on the entry
    const s0_ = proxy.sends;
    const r2 = await post(8796, body);
    const again = proxy.sends - s0_;
    must(r1.ok && r1.j.sig, `first draw: ${r1.status} ${r1.j.error ?? JSON.stringify(r1.j)}`);
    must(!r2.ok && /already sent/.test(String(r2.j.error)), `second request: ${r2.status} ${r2.j.error ?? r2.j.sig}`);
    must(again === 0, `the second request sent ${again} transactions`);
    must(journal()[body.loanCommitment], "the second request removed the pending entry");
    disarm();
    await until("the note is posted", async () => (await loanState(body.loanCommitment))?.notePosted === true);
  });
  t("REQ-194 g (review, must fail): a note over 256 bytes is refused before the draw is sent", async () => {
    const body = await drawBody();
    const s0_ = proxy.sends;
    const r = await post(8796, { ...body, encryptedNote: L.toHex(nacl.randomBytes(300)) });
    must(!r.ok && /at most 256/.test(String(r.j.error)), `answer was ${r.status} ${r.j.error ?? r.j.sig}`);
    must(proxy.sends - s0_ === 0 && !journal()[body.loanCommitment], "something was sent or journaled");
  });

  let failed = 0;
  for (const [name, f] of tests) {
    const t0 = Date.now();
    try { await f(); console.log(`PASS  ${name} (${((Date.now() - t0) / 1000).toFixed(1)} s)`); }
    catch (e: any) { failed++; console.log(`FAIL  ${name}\n      ${String(e.message ?? e).slice(0, 400)}`); }
  }
  console.log(`${tests.length - failed} passed, ${failed} failed, ${tests.length} total`);
  for (const s of servers) s.close();
  proxySrv.close();
  await B.zk.terminate?.();
  process.exit(failed ? 1 : 0);
}
main().catch((e) => { console.error(e); process.exit(1); });
