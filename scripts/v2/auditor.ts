/**
 * Auditor (UC-08). Reads only public chain data (pool, loan records, attestation records, the
 * grant, every transaction log of the pool), opens the grant with the auditor's x25519 secret and
 * runs zk/scripts/audit-core.mjs: decrypts every note and loan note, re-checks commitments,
 * attestation records and LTV, reconciles the totals, and flags loans whose note was never posted.
 *
 *   npx tsx scripts/v2/auditor.ts            print the report
 *   npx tsx scripts/v2/auditor.ts --record   also record sha256(report) on-chain (record_audit)
 */
import { PublicKey, SystemProgram } from "@solana/web3.js";
import { createHash } from "crypto";
import { actor, connect, Ctx, loadState, logsOf, Pdas, pdas, send, toHex } from "./lib";
// @ts-ignore plain ESM
import { audit } from "../../zk/scripts/audit-core.mjs";

export async function auditInput(ctx: Ctx, P: Pdas, auditorX25519SecretHex: string) {
  const pool = await ctx.program.account.privatePool.fetch(P.pool);
  const grant = await ctx.program.account.auditorGrant.fetch(P.grant(actor("auditor").publicKey));
  const byPool = [{ memcmp: { offset: 8, bytes: P.pool.toBase58() } }];
  const loans = await ctx.program.account.loanRecord.all(byPool);
  const atts = await ctx.program.account.attestationRecord.all(byPool);
  const logs = await logsOf(ctx.connection, P.pool);
  const tree = await ctx.program.account.noteTree.fetch(P.tree);
  const status = (s: any) => Object.keys(s)[0].replace(/^./, (c) => c.toUpperCase());
  return {
    programId: ctx.program.programId.toBase58(), pool: P.pool.toBase58(), maxLtvBps: pool.maxLtvBps,
    totalShares: pool.totalShares.toString(), totalOutstanding: pool.totalOutstanding.toString(),
    grantBlob: toHex(Uint8Array.from(grant.encryptedViewingKey as any)), auditorSecret: auditorX25519SecretHex,
    logs: logs.flat(),
    loans: loans.map((l) => ({ commitment: toHex(Uint8Array.from(l.account.commitment)), principal: l.account.principal.toString(), status: status(l.account.status), notePosted: l.account.notePosted, repaidAmount: l.account.repaidAmount.toString() })),
    treeNextIndex: tree.nextIndex, treeRoot: toHex(Uint8Array.from(tree.roots[tree.rootIndex] as any)),
    attestationAccounts: atts.map((a) => toHex(a.publicKey.toBytes())),
  };
}

export async function recordAudit(ctx: Ctx, P: Pdas, report: unknown) {
  const auditor = actor("auditor");
  const pool = await ctx.program.account.privatePool.fetch(P.pool);
  const hash = createHash("sha256").update(JSON.stringify(report)).digest();
  const ix = await ctx.program.methods.recordAudit(Array.from(hash)).accountsPartial({
    auditor: auditor.publicKey, pool: P.pool, tree: P.tree, grant: P.grant(auditor.publicKey),
    audit: P.audit(pool.auditCount), systemProgram: SystemProgram.programId,
  }).instruction();
  return { ...(await send(ctx, `auditor records audit #${pool.auditCount} (report sha256 ${hash.toString("hex").slice(0, 12)}..)`, [ix], [auditor])), hash: hash.toString("hex") };
}

if (require.main === module) {
  (async () => {
    const s = loadState();
    const ctx = connect(actor("auditor"));
    const P = pdas(ctx.program.programId, actor("admin").publicKey, BigInt(s.poolId!), new PublicKey(s.mint!));
    const report = await audit(await auditInput(ctx, P, s.auditorX25519Secret));
    console.log(JSON.stringify(report, null, 1));
    if (process.argv.includes("--record")) await recordAudit(ctx, P, report);
  })().catch((e) => { console.error(String(e.message ?? e)); process.exit(1); });
}
