/**
 * End-to-end private flow (SPEC-v2 section 7) against a real cluster: local validator or devnet.
 *
 *   RPC_URL=http://127.0.0.1:8899 FUNDER_KEYPAIR=<local key> npx tsx scripts/v2/e2e.ts --pool 1
 *   npx tsx scripts/v2/e2e.ts --pool 1                      (devnet, funder ~/.config/solana/turbin3.json)
 *
 * Writes a record of every step (signatures, sizes, what an observer sees) to
 * ~/.config/solana/acp-demo/v2/e2e-<pool>.json for DEVNET-v2.md.
 */
import { createMint, mintTo, getOrCreateAssociatedTokenAccount } from "@solana/spl-token";
import { Keypair, LAMPORTS_PER_SOL, PublicKey, SystemProgram } from "@solana/web3.js";
import * as fs from "fs";
import * as path from "path";
import {
  BN, KEYS, USDC, actor, keyAt, arr, ata, attestationIx, clockNow, connect, cuIx, DIR, encrypt, fmt, freshPayout, ixDeposit, ixRepay, ixWithdraw,
  leavesFrom, loadState, logsOf, pdas, saveState, send, toHex, zk, explorerAddr, LoanRec,
} from "./lib";
import { Relayer } from "./relayer";
import { grantAuditor, viewingPub } from "./viewing-key";
import { auditInput, recordAudit } from "./auditor";
// @ts-ignore plain ESM
import { audit } from "../../zk/scripts/audit-core.mjs";
import nacl from "tweetnacl";

const DAY = 86_400;
const record: any = { steps: [] as any[] };
const step = (name: string, out: any, extra: any = {}) => record.steps.push({ name, sig: out?.sig, size: out?.size, ...extra });

async function main() {
  const poolId = BigInt(process.argv.includes("--pool") ? process.argv[process.argv.indexOf("--pool") + 1] : "1");
  await zk.initPoseidon();
  const s = loadState();
  const ctx = connect();
  const { connection, funder } = ctx;
  const A = Object.fromEntries((["admin", "relayer", "attestor", "investor1", "investor2", "auditor"] as const).map((n) => [n, actor(n)])) as Record<string, Keypair>;
  record.cluster = connection.rpcEndpoint;
  record.programId = ctx.program.programId.toBase58();
  console.log(`cluster ${connection.rpcEndpoint}, program ${record.programId}, funder ${funder.publicKey.toBase58()}`);

  // 0. SOL for the actors that sign (the attestor never sends a transaction).
  const need: [string, number][] = [["admin", 0.08], ["relayer", 0.08], ["investor1", 0.02], ["investor2", 0.02], ["auditor", 0.02]];
  for (const [n, sol] of need) {
    const bal = await connection.getBalance(A[n].publicKey);
    if (bal < sol * LAMPORTS_PER_SOL / 2) {
      await send(ctx, `fund ${n} with ${sol} SOL`, [SystemProgram.transfer({ fromPubkey: funder.publicKey, toPubkey: A[n].publicKey, lamports: Math.round(sol * LAMPORTS_PER_SOL) })], [funder]);
    }
  }

  // 1. Test USDC (6 decimals), the admin is mint authority. One mint per pool id, kept in the state.
  let mint: PublicKey;
  if (s.mint && s.poolId === poolId.toString()) mint = new PublicKey(s.mint);
  else {
    mint = await createMint(connection, A.admin, A.admin.publicKey, null, 6);
    s.mint = mint.toBase58(); s.poolId = poolId.toString(); s.notes = []; s.loans = []; saveState(s);
  }
  for (const n of ["investor1", "investor2"]) {
    const acc = await getOrCreateAssociatedTokenAccount(connection, A.admin, mint, A[n].publicKey);
    if (acc.amount < 2_000n * USDC) await mintTo(connection, A.admin, mint, acc.address, A.admin, 2_000n * USDC);
  }
  const P = pdas(ctx.program.programId, A.admin.publicKey, poolId, mint);
  record.pool = P.pool.toBase58(); record.mint = mint.toBase58(); record.vault = P.vault.toBase58();
  console.log(`pool ${P.pool.toBase58()}  ${explorerAddr(P.pool)}`);

  // 2. Create the pool, set the KYC root and the attestor.
  const kycK = s.kyc.map((h) => BigInt(h));
  const kycIds = kycK.map((k) => zk.borrowerId(k));
  const kycRoot = new zk.Tree(zk.KYC_DEPTH, kycIds).root();
  if (!(await connection.getAccountInfo(P.pool))) {
    const ix = await ctx.program.methods.createPool(new BN(poolId.toString()), A.relayer.publicKey, arr(viewingPub(s.viewingSecret)), 6000, new BN(90 * DAY), new BN(30 * DAY))
      .accountsPartial({ admin: A.admin.publicKey, usdcMint: mint, pool: P.pool, tree: P.tree, vault: P.vault }).instruction();
    step("create_pool", await send(ctx, "admin creates the private pool", [ix], [A.admin]));
    const k1 = await ctx.program.methods.setKycRoot(arr(zk.be32(kycRoot))).accountsPartial({ admin: A.admin.publicKey, pool: P.pool }).instruction();
    const k2 = await ctx.program.methods.setAttestor(A.attestor.publicKey).accountsPartial({ admin: A.admin.publicKey, pool: P.pool }).instruction();
    step("set_kyc_root + set_attestor", await send(ctx, "admin sets KYC root (2 borrowers) and the attestor", [k1, k2], [A.admin]));
  }
  const vp = viewingPub(s.viewingSecret);

  // 3. Two private deposits. The note secret stays here; the chain sees inner = H(n, r) only.
  for (const [n, amount, label] of [["investor1", 1_000n, "inv-1"], ["investor2", 500n, "inv-2"]] as const) {
    if (s.notes.find((x) => x.label === label)) continue;
    const sec = zk.newNoteSecret();
    // Shares from the pool state now (REQ-112/113); the program refuses the deposit if they differ (REQ-155).
    const pl = await ctx.program.account.privatePool.fetch(P.pool);
    const S = BigInt(pl.totalShares.toString()), V = BigInt(pl.idleUsdc.toString()) + BigInt(pl.totalOutstanding.toString());
    const shares = S === 0n ? amount * USDC : (amount * USDC * S) / V;
    const note = encrypt(vp, { kind: "investor", shares: shares.toString(), inner: toHex(zk.be32(sec.inner)), nullifierHash: toHex(zk.be32(sec.nullifierHash)), label });
    const ix = await ixDeposit(ctx, P, mint, A[n].publicKey, amount * USDC, zk.be32(sec.inner), note, shares);
    const out = await send(ctx, `${n} deposits ${amount} USDC (encrypted note ${note.length} bytes)`, [ix], [A[n]]);
    step(`deposit ${label}`, out, { visible: `${n} wallet, ${amount} USDC, commitment` });
    s.notes.push({ label, pool: P.pool.toBase58(), shares: shares.toString(), n: sec.n.toString(), r: sec.r.toString(), inner: sec.inner.toString(), commitment: zk.noteCommitment(shares, sec.inner).toString() });
    saveState(s);
  }
  const pool0 = await ctx.program.account.privatePool.fetch(P.pool);
  console.log(`  pool: idle ${fmt(pool0.idleUsdc.toString())} USDC, shares ${fmt(pool0.totalShares.toString())}`);

  const relayer = new Relayer(connect(A.relayer), A.admin.publicKey, poolId, mint);

  // 4. Private draw by borrower 1 through the relayer, to a fresh address.
  async function privateDraw(label: string, borrower: number, amount: bigint, collateral: bigint, rateBps: number, postNote: boolean): Promise<LoanRec> {
    if (s.loans.find((x) => x.label === label)) return s.loans.find((x) => x.label === label)!;
    const k = kycK[borrower];
    const id = zk.borrowerId(k);
    const attSalt = zk.randomField(), loanSalt = zk.randomField();
    // Off-chain: the attestor checks the collateral, computes the commitment and signs it.
    const attC = zk.attCommitment(collateral, id, attSalt);
    const issuedAt = await clockNow(connection);
    const msg = zk.attMessage(P.pool.toBytes(), attC, issuedAt);
    const signature = nacl.sign.detached(msg, A.attestor.secretKey);
    // Borrower: fresh payout owner, proof bound to the payout token account.
    const payout = freshPayout(s);
    const recipientUsdc = ata(mint, payout.publicKey);
    const ctxH = await zk.drawCtx(P.pool.toBytes(), recipientUsdc.toBytes());
    const t0 = Date.now();
    const input = zk.drawInput({ kycIds, k, maxLtvBps: 6000, amount, collateral, rateBps, attSalt, loanSalt, ctx: ctxH });
    const { proof } = await zk.prove(input, ...KEYS.draw);
    const proveMs = Date.now() - t0;
    const loanC = zk.be32(input.loanCommitment);
    const out = await relayer.draw({ proof, amount, loanCommitment: loanC, attCommitment: zk.be32(attC), attestor: A.attestor.publicKey.toBytes(), message: msg, signature, recipientOwner: payout.publicKey });
    step(`draw ${label}`, out, { proveMs, payout: payout.publicKey.toBase58(), visible: "relayer, fresh payout address, amount, loan commitment" });
    const loan: LoanRec = { label, pool: P.pool.toBase58(), commitment: toHex(loanC), attCommitment: toHex(zk.be32(attC)), amount: amount.toString(), collateral: collateral.toString(), rateBps, borrowerId: toHex(zk.be32(id)), attSalt: toHex(zk.be32(attSalt)), loanSalt: toHex(zk.be32(loanSalt)), payout: payout.publicKey.toBase58() };
    s.loans.push(loan); saveState(s);
    if (postNote) {
      const note = encrypt(vp, { kind: "loan", borrowerId: loan.borrowerId, collateralValue: loan.collateral, rateBps, attSalt: loan.attSalt, loanSalt: loan.loanSalt, amount: loan.amount, label });
      step(`post_loan_note ${label}`, await relayer.postNote(loanC, note));
    }
    return loan;
  }
  const l1 = await privateDraw("sme-1", 0, 600n * USDC, 2_000n * USDC, 900, true);
  const l2 = await privateDraw("sme-2", 1, 100n * USDC, 1_000n * USDC, 800, false); // note never posted: the auditor must flag it

  // 5. Repay loan 1 from its payout address (gets SOL for the fee from the fund; interest earned off-chain).
  if (!l1.repaid) {
    const payout = [...Array(s.payouts).keys()].map((i) => keyAt(`payout-${i + 1}`)).find((k) => k.publicKey.toBase58() === l1.payout)!;
    const interest = 54n * USDC; // 9% of 600
    await send(ctx, "fund sends the payout address SOL for one fee", [SystemProgram.transfer({ fromPubkey: funder.publicKey, toPubkey: payout.publicKey, lamports: 0.003 * LAMPORTS_PER_SOL })], [funder]);
    await mintTo(connection, A.admin, mint, ata(mint, payout.publicKey), A.admin, interest);
    const ix = await ixRepay(ctx, P, mint, payout.publicKey, zk.unhex(l1.commitment), BigInt(l1.amount) + interest);
    step("repay sme-1", await send(ctx, `payout address repays ${fmt(BigInt(l1.amount) + interest)} USDC`, [ix], [payout]), { visible: "payout address, amount, loan record" });
    l1.repaid = true; saveState(s);
  }

  // 6. Private withdraw of 400 shares of inv-1 through the relayer, fee 0.1 USDC, to a fresh address.
  const n1 = s.notes.find((x) => x.label === "inv-1")!;
  if (!n1.spent) {
    const leaves = leavesFrom(ctx, P.pool, await logsOf(connection, P.pool));
    const w = 400n * USDC, fee = 100_000n;
    const change = zk.newNoteSecret();
    const recipient = freshPayout(s);
    const recipientUsdc = ata(mint, recipient.publicKey);
    const ctxH = await zk.withdrawCtx(P.pool.toBytes(), recipientUsdc.toBytes(), relayer.feeAccount.toBytes(), fee);
    const note = { shares: BigInt(n1.shares), n: BigInt(n1.n), r: BigInt(n1.r), commitment: BigInt(n1.commitment) };
    const t0 = Date.now();
    const input = zk.withdrawInput({ leaves, note, w, change, ctx: ctxH });
    const { proof } = await zk.prove(input, ...KEYS.withdraw);
    const proveMs = Date.now() - t0;
    const changeShares = BigInt(n1.shares) - w;
    const enc = encrypt(vp, { kind: "investor", shares: changeShares.toString(), inner: toHex(zk.be32(change.inner)), nullifierHash: toHex(zk.be32(change.nullifierHash)), label: "inv-1-change" });
    await relayer.ensureAta(recipient.publicKey);
    await getOrCreateAssociatedTokenAccount(connection, funder, mint, A.relayer.publicKey);
    const req = { proof, root: zk.be32(input.root), nullifierHash: zk.be32(input.nullifierHash), w, changeCommitment: zk.be32(input.changeCommitment), fee, recipientUsdc, feeUsdc: relayer.feeAccount, note: enc };
    const out = await relayer.withdraw(req);
    step("withdraw inv-1 400 shares", out, { proveMs, recipient: recipient.publicKey.toBase58(), visible: "relayer, fresh recipient, nullifier hash, shares, payout" });
    n1.spent = true;
    s.notes.push({ label: "inv-1-change", pool: P.pool.toBase58(), shares: changeShares.toString(), n: change.n.toString(), r: change.r.toString(), inner: change.inner.toString(), commitment: zk.noteCommitment(changeShares, change.inner).toString() });
    saveState(s);
    // The same withdraw again: the nullifier record exists, so it must be refused.
    try {
      await send(ctx, "replay of the same withdraw (must be refused)", [cuIx(400_000), await ixWithdraw(relayer.ctx, P, mint, A.relayer.publicKey, req)], [A.relayer]);
      throw new Error("double spend was accepted");
    } catch (e: any) {
      if (String(e.message).includes("double spend")) throw e;
      console.log(`  refused as expected: ${e.message}`);
      record.doubleSpend = String(e.message);
    }
  }

  // 7. Grant the auditor, audit, record.
  if (!(await connection.getAccountInfo(P.grant(A.auditor.publicKey)))) {
    step("grant_auditor", await grantAuditor(ctx, P, A.auditor.publicKey, nacl.box.keyPair.fromSecretKey(zk.unhex(s.auditorX25519Secret)).publicKey, s.viewingSecret));
  }
  const auditorCtx = connect(A.auditor);
  const report = await audit(await auditInput(auditorCtx, P, s.auditorX25519Secret));
  console.log(JSON.stringify({ ok: report.ok, errors: report.errors, sumUnspentShares: report.sumUnspentShares, sumOutstanding: report.sumOutstanding, loans: report.loans.map((l: any) => [l.label, l.ltvBps, l.status]), flags: report.flags }, null, 1));
  record.report = report;
  if (!report.ok) throw new Error("audit failed: " + report.errors.join("; "));
  if (report.flags[0]?.loan !== l2.commitment) throw new Error("the unposted loan note was not flagged");
  const rec = await recordAudit(auditorCtx, P, report);
  step("record_audit", rec, { reportSha256: rec.hash });

  const pool1 = await ctx.program.account.privatePool.fetch(P.pool);
  record.final = { idle: pool1.idleUsdc.toString(), outstanding: pool1.totalOutstanding.toString(), shares: pool1.totalShares.toString(), audits: pool1.auditCount };
  fs.writeFileSync(path.join(DIR, `e2e-${poolId}.json`), JSON.stringify(record, null, 1));
  console.log(`done. idle ${fmt(record.final.idle)} USDC, outstanding ${fmt(record.final.outstanding)}, shares ${fmt(record.final.shares)}; record in ${DIR}/e2e-${poolId}.json`);
  await zk.terminate();
}

main().then(() => process.exit(0)).catch(async (e) => { console.error(String(e.message ?? e)); await zk.terminate(); process.exit(1); });
