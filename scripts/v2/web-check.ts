/**
 * Runs the browser bundle (web/v2/client.bundle.js, exactly what index.html loads) in Node against a
 * cluster where scripts/v2/e2e.ts already created the pool: a deposit built by the bundle and signed
 * by a demo key, then a withdraw and a draw whose proofs the bundle makes and the relayer (started
 * here) submits. Each check prints PASS or FAIL.
 *   RPC_URL=... FUNDER_KEYPAIR=... ACP_V2_DIR=... npx tsx scripts/v2/web-check.ts
 */
import * as web3 from "@solana/web3.js";
import nacl from "tweetnacl";
import * as fs from "fs";
import { actor, clockNow, connect, loadState, ROOT, zk as nodeZk } from "./lib";
import { Relayer, serve } from "./relayer";

function check(ok: boolean, what: string) {
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}`);
  if (!ok) process.exitCode = 1;
}
const mem = (f: string) => ({ type: "mem", data: new Uint8Array(fs.readFileSync(`${ROOT}/${f}`)) });

async function main() {
  // The bundle's web-worker shim reads the global Worker when it loads (browsers have it). Node does
  // not; the check proves single-threaded, so constructing one is an error.
  (globalThis as any).Worker ??= class { constructor() { throw new Error("no Web Workers in the Node check"); } };
  (globalThis as any).self ??= globalThis; // tweetnacl (browser build) finds crypto.getRandomValues on self
  // @ts-ignore the bundle is plain ESM
  const B = await import("../../web/v2/client.bundle.js");
  const idl = JSON.parse(fs.readFileSync(`${ROOT}/web/v2/idl.json`, "utf8"));
  const s0 = loadState();
  const ctx = connect();
  const client = B.makeClient(web3, idl, ctx.connection);
  const admin = actor("admin").publicKey;
  const poolAddr = web3.PublicKey.findProgramAddressSync([Buffer.from("ppool"), admin.toBuffer(), Buffer.from(new BigUint64Array([BigInt(s0.poolId!)]).buffer)], client.programId)[0];
  let s = await client.loadPool(poolAddr);
  check(s.maxLtvBps === 6000 && s.mint.toBase58() === s0.mint, "pool decoded by byte offset (max LTV, mint)");

  // Relayer on a spare port, as the web page would reach it.
  const rel = new Relayer(connect(actor("relayer")), admin, BigInt(s0.poolId!), s.mint);
  serve(rel, 8788, Uint8Array.from(Buffer.from(s0.viewingSecret.replace(/^0x/, ""), "hex")));
  const info = await (await fetch("http://127.0.0.1:8788/info")).json();
  check(info.pool === poolAddr.toBase58(), "relayer /info names the pool");

  // Deposit built by the bundle, signed by investor2.
  const inv = actor("investor2");
  const { tx, note } = await client.depositTx(inv.publicKey, s, 50n * B.USDC, "web-1");
  tx.recentBlockhash = (await ctx.connection.getLatestBlockhash()).blockhash;
  tx.sign(inv);
  const sig = await ctx.connection.sendRawTransaction(tx.serialize());
  await ctx.connection.confirmTransaction(sig, "confirmed");
  let evs = await client.events(poolAddr);
  const created = evs.filter((e: any) => e.name === "NoteCreated").pop();
  check(BigInt(B.toHex(created.commitment)) === BigInt(note.commitment), "deposit: the note commitment the bundle computed is the leaf the program inserted");

  // Withdraw: proof in the bundle, submitted by the relayer.
  s = await client.loadPool(poolAddr);
  const recipient = web3.Keypair.generate().publicKey;
  const single = { singleThread: true }; // Node has no Web Worker; the browser uses workers
  const keysW = [mem("zk/keys/withdraw.wasm"), mem("zk/keys/withdraw_final.zkey"), single];
  const t0 = Date.now();
  const w = BigInt(note.shares) / 2n;
  const req = await client.withdrawRequest(s, evs, note, w, recipient, info, keysW, 1_000_000n);
  const proveMs = Date.now() - t0;
  const r = await fetch("http://127.0.0.1:8788/withdraw", { method: "POST", body: JSON.stringify(req.body) });
  const rj = await r.json();
  check(r.ok, `withdraw relayed (proof ${proveMs} ms) ${rj.sig ?? rj.error}`);
  const bal = await ctx.connection.getTokenAccountBalance(client.ata(s.mint, recipient));
  const net = (req.payout as bigint) - (req.fee as bigint);
  check(BigInt(bal.value.amount) === net, `recipient got payout - fee = ${net}`);

  // Draw: credential + attestation, proof in the bundle, relayed with the encrypted loan note.
  await nodeZk.initPoseidon();
  const ks = s0.kyc.map((h) => BigInt(h));
  const cred = nodeZk.kycCredential(ks.map((k) => nodeZk.borrowerId(k)), ks[1]);
  const collateral = 300n * B.USDC, attSalt = nodeZk.randomField();
  const attC = nodeZk.attCommitment(collateral, nodeZk.borrowerId(ks[1]), attSalt);
  const msg = nodeZk.attMessage(poolAddr.toBytes(), attC, await clockNow(ctx.connection));
  const att = { collateral: collateral.toString(), attSalt: attSalt.toString(), attCommitment: B.toHex(nodeZk.be32(attC)), attestor: B.toHex(actor("attestor").publicKey.toBytes()), message: B.toHex(msg), signature: B.toHex(nacl.sign.detached(msg, actor("attestor").secretKey)) };
  const payout = web3.Keypair.generate().publicKey;
  const keysD = [mem("zk/keys/draw.wasm"), mem("zk/keys/draw_final.zkey"), single];
  const body = await client.drawRequest(s, cred, att, 150n * B.USDC, 700, payout, keysD, "web-loan");
  const d = await fetch("http://127.0.0.1:8788/draw", { method: "POST", body: JSON.stringify(body) });
  const dj = await d.json();
  check(d.ok, `draw relayed ${dj.sig ?? dj.error}`);
  const pb = await ctx.connection.getTokenAccountBalance(client.ata(s.mint, payout));
  check(pb.value.amount === (150n * B.USDC).toString(), "fresh payout address got 150 USDC");
  evs = await client.events(poolAddr);
  check(evs.some((e: any) => e.name === "LoanNotePosted" && B.toHex(e.loanCommitment) === body.loanCommitment), "loan note posted for the new loan");

  // Refusals added after the independent review (nothing may reach the chain in any of them).
  const sigsBefore = (await ctx.connection.getSignaturesForAddress(poolAddr, { limit: 1 }, "confirmed"))[0].signature;
  const rel400 = async (path: string, j: unknown) => { const x = await fetch(`http://127.0.0.1:8788${path}`, { method: "POST", body: JSON.stringify(j) }); return { status: x.status, error: (await x.json()).error as string }; };
  let refused = await client.withdrawRequest(s, evs, req.changeNote, 1n, recipient, info, keysW, 1n).then(() => "", (e: any) => String(e.message));
  check(/above your limit/.test(refused), `client refuses a relayer fee above the user's limit (${refused})`);
  let rr = await rel400("/draw", { ...body, encryptedNote: undefined });
  check(rr.status === 400 && /encrypted loan note/.test(rr.error), `relayer refuses a draw without its loan note (${rr.error})`);
  const attSalt2 = nodeZk.randomField();
  const attC2 = nodeZk.attCommitment(collateral, nodeZk.borrowerId(ks[1]), attSalt2);
  const msg2 = nodeZk.attMessage(poolAddr.toBytes(), attC2, await clockNow(ctx.connection));
  const att2 = { ...att, attSalt: attSalt2.toString(), attCommitment: B.toHex(nodeZk.be32(attC2)), message: B.toHex(msg2), signature: B.toHex(nacl.sign.detached(msg2, actor("attestor").secretKey)) };
  const lowRate = await client.drawRequest(s, cred, att2, 10n * B.USDC, 50, web3.Keypair.generate().publicKey, keysD, "low-rate");
  rr = await rel400("/draw", lowRate);
  check(rr.status === 400 && /below the fund's minimum/.test(rr.error), `relayer refuses a rate below policy (${rr.error})`);
  const other = await client.drawRequest(s, cred, att2, 10n * B.USDC, 700, web3.Keypair.generate().publicKey, keysD, "swapped-note");
  rr = await rel400("/draw", { ...lowRate, encryptedNote: other.encryptedNote });
  check(rr.status === 400 && /not the loan in the proof/.test(rr.error), `relayer refuses a note that is not the proved loan (${rr.error})`);
  rr = await rel400("/withdraw", { ...req.body, recipientOwner: web3.Keypair.generate().publicKey.toBase58() });
  check(rr.status === 400 && /recipientOwner/.test(rr.error), `relayer refuses a recipient account of another owner (${rr.error})`);
  const sigsAfter = (await ctx.connection.getSignaturesForAddress(poolAddr, { limit: 1 }, "confirmed"))[0].signature;
  check(sigsBefore === sigsAfter, "no transaction touched the pool during the refusals");
  await B.zk.terminate();
  await nodeZk.terminate();
}

main().then(() => process.exit(process.exitCode ?? 0)).catch((e) => { console.error(e); process.exit(1); });
