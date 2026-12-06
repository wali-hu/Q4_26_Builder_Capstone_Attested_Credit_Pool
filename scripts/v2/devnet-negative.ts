/**
 * Refusal checks against the deployed SBPF v3 binary, by simulation only (nothing is sent, no SOL is
 * spent). LiteSVM 0.10 cannot load the new v3 format, so this is how the exact devnet binary is checked
 * for the main draw refusals. Needs the state of an e2e run (pool with idle USDC, KYC list, attestor).
 *   npx tsx scripts/v2/devnet-negative.ts [--pool 1]
 * Each line prints PASS when the program answered as expected.
 */
import { Keypair, PublicKey, Transaction, TransactionInstruction } from "@solana/web3.js";
import nacl from "tweetnacl";
import { KEYS, actor, ata, attestationIx, clockNow, connect, cuIx, explain, ixDeposit, ixDraw, loadState, pdas, zk } from "./lib";

let failed = 0;
function check(ok: boolean, what: string, got: string) {
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}  (${got})`);
  if (!ok) failed++;
}

async function main() {
  const poolId = BigInt(process.argv.includes("--pool") ? process.argv[process.argv.indexOf("--pool") + 1] : "1");
  await zk.initPoseidon();
  const ctx = connect();
  const s = loadState();
  const mint = new PublicKey(s.mint!);
  const admin = actor("admin").publicKey, relayer = actor("relayer"), attestor = actor("attestor");
  const P = pdas(ctx.program.programId, admin, poolId, mint);
  console.log(`program ${ctx.program.programId.toBase58()}, pool ${P.pool.toBase58()}`);
  const kycK = s.kyc.map((h) => BigInt(h));
  const kycIds = kycK.map((k) => zk.borrowerId(k));

  /** A fresh, valid draw for `amount` against `collateral`, paying `recipientUsdc`. */
  async function draw(amount: bigint, collateral: bigint, recipientUsdc: PublicKey, attSalt = zk.randomField()) {
    const id = zk.borrowerId(kycK[0]);
    const attC = zk.attCommitment(collateral, id, attSalt);
    const msg = zk.attMessage(P.pool.toBytes(), attC, await clockNow(ctx.connection));
    const ctxH = await zk.drawCtx(P.pool.toBytes(), recipientUsdc.toBytes());
    const input = zk.drawInput({ kycIds, k: kycK[0], maxLtvBps: 6000, amount, collateral, rateBps: 900, attSalt, loanSalt: zk.randomField(), ctx: ctxH });
    const { proof } = await zk.prove(input, ...KEYS.draw);
    return { proof, msg, attC: zk.be32(attC), loanC: zk.be32(input.loanCommitment), amount, recipientUsdc };
  }
  async function simulate(ixs: TransactionInstruction[], payer: Keypair = relayer): Promise<{ ok: boolean; why: string; cu?: number }> {
    const tx = new Transaction().add(...ixs);
    tx.feePayer = payer.publicKey;
    tx.recentBlockhash = (await ctx.connection.getLatestBlockhash("confirmed")).blockhash;
    tx.sign(payer);
    const r = await ctx.connection.simulateTransaction(tx);
    if (!r.value.err) return { ok: true, why: "ok", cu: r.value.unitsConsumed };
    return { ok: false, why: explain({ message: JSON.stringify(r.value.err) }, r.value.logs ?? []) };
  }
  const drawIxs = async (d: Awaited<ReturnType<typeof draw>>, o: { signer?: Keypair; recipient?: PublicKey; amount?: bigint; noEd?: boolean; proof?: any } = {}) => [
    cuIx(400_000),
    ...(o.noEd ? [] : [attestationIx(o.signer ?? attestor, d.msg)]),
    await ixDraw(ctx, P, mint, relayer.publicKey, { proof: o.proof ?? d.proof, amount: o.amount ?? d.amount, loanCommitment: d.loanC, attCommitment: d.attC, recipientUsdc: o.recipient ?? d.recipientUsdc }),
  ];

  const R = ata(mint, relayer.publicKey); // an existing USDC account; simulation only, nothing moves
  const other = ata(mint, actor("investor1").publicKey); // exists (investor1 deposited)
  const d = await draw(50_000_000n, 100_000_000n, R);

  const ok = await simulate(await drawIxs(d));
  check(ok.ok, "valid draw simulates fine", `${ok.why}, ${ok.cu} CU`);

  let r = await simulate(await drawIxs(d, { recipient: other }));
  check(/InvalidProof/.test(r.why), "same proof, payout redirected to another account", r.why);

  r = await simulate(await drawIxs(d, { amount: 60_000_000n }));
  check(/InvalidProof/.test(r.why), "same proof, larger amount", r.why);

  r = await simulate(await drawIxs(d, { signer: Keypair.generate() }));
  check(/WrongAttestor/.test(r.why), "attestation signed by another key", r.why);

  r = await simulate(await drawIxs(d, { noEd: true }));
  check(/MissingEd25519/.test(r.why), "no Ed25519 instruction before the draw", r.why);

  const junk = { a: nacl.randomBytes(64), b: nacl.randomBytes(128), c: nacl.randomBytes(64) };
  r = await simulate(await drawIxs(d, { proof: junk }));
  check(/InvalidProof/.test(r.why), "random bytes as the proof", r.why);

  // An attestation already used on devnet (loan sme-1 of the e2e run): the same commitment again.
  const used = s.loans.find((l) => l.label === "sme-1");
  if (used) {
    const again = await draw(50_000_000n, BigInt(used.collateral), R, BigInt(used.attSalt));
    r = await simulate(await drawIxs(again));
    check(/AccountAlreadyInUse|already in use/.test(r.why), "attestation commitment already used by sme-1", r.why);
  }
  // REQ-155 (added 6 Dec): a deposit whose expected shares differ from what the program computes.
  const inv = actor("investor1");
  const pl = await ctx.program.account.privatePool.fetch(P.pool);
  const S = BigInt(pl.totalShares.toString()), V = BigInt(pl.idleUsdc.toString()) + BigInt(pl.totalOutstanding.toString());
  const amt = 1_000_000n, right = S === 0n ? amt : (amt * S) / V;
  const sec = zk.newNoteSecret();
  r = await simulate([await ixDeposit(ctx, P, mint, inv.publicKey, amt, zk.be32(sec.inner), new Uint8Array(0), right)], inv);
  check(r.ok, `deposit of 1 USDC with the right expected shares (${right}) simulates fine`, r.why);
  r = await simulate([await ixDeposit(ctx, P, mint, inv.publicKey, amt, zk.be32(sec.inner), new Uint8Array(0), right + 1n)], inv);
  check(/SharesMoved/.test(r.why), "deposit with expected shares + 1", r.why);
  await zk.terminate();
  console.log(failed ? `${failed} FAILED` : "all refusals as expected");
  process.exit(failed ? 1 : 0);
}

main().catch((e) => { console.error("FAIL", e.message ?? e); process.exit(1); });
