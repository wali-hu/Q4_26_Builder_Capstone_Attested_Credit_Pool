// Auditor core (UC-08, REQ-174): opens the viewing-key grant with the auditor's x25519 secret,
// decrypts every note and loan note the pool emitted, re-checks each against the chain, and
// reconciles the totals. Input (stdin JSON) is only data an observer can read plus the auditor's
// own secret; output is a report JSON. Used by scripts/auditor.ts (devnet) and by the spec test.
//
// Input: { programId, pool, maxLtvBps, totalShares, totalOutstanding, grantBlob, auditorSecret,
//          logs: [string], loans: [{commitment, principal, status, notePosted, repaidAmount?}],
//          attestationAccounts: [hex], treeNextIndex?, treeRoot? (hex, the tree's current root) }
// Only events written by the program itself count (zk/client/logs.mjs): another program can log
// look-alike bytes in a transaction that lists the pool.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { buildPoseidon } from "circomlibjs";
import { PublicKey } from "@solana/web3.js";
import { decrypt, fromHex, toHex } from "./notecrypt.mjs";
import { programDataLines } from "../client/logs.mjs";

let poseidon;
const H = (xs) => poseidon.F.toObject(poseidon(xs.map(BigInt)));
const big = (b) => BigInt(toHex(b));
const hex32 = (x) => "0x" + BigInt(x).toString(16).padStart(64, "0");
const disc = (name) => createHash("sha256").update(`event:${name}`).digest().subarray(0, 8);

// Borsh readers for the event structs in programs/private_credit_pool/src/events.rs.
class R {
  constructor(b) { this.b = b; this.o = 8; }
  bytes(n) { const v = this.b.subarray(this.o, this.o + n); this.o += n; return v; }
  u32() { const v = this.b.readUInt32LE(this.o); this.o += 4; return v; }
  u64() { const v = this.b.readBigUInt64LE(this.o); this.o += 8; return v; }
  vec() { return this.bytes(this.u32()); }
}
const EVENTS = {
  NoteCreated: (r) => ({ pool: r.bytes(32), commitment: r.bytes(32), leafIndex: r.u32(), note: r.vec() }),
  NoteSpent: (r) => ({ pool: r.bytes(32), nullifierHash: r.bytes(32), withdrawShares: r.u64(), payout: r.u64() }),
  LoanNotePosted: (r) => ({ pool: r.bytes(32), loanCommitment: r.bytes(32), note: r.vec() }),
};

export function parseEvents(logs, pool, programId) {
  const out = { NoteCreated: [], NoteSpent: [], LoanNotePosted: [] };
  const poolBytes = new PublicKey(pool).toBuffer();
  for (const data of programDataLines(logs, programId)) {
    const b = Buffer.from(data, "base64");
    for (const [name, read] of Object.entries(EVENTS)) {
      if (b.length >= 8 && b.subarray(0, 8).equals(disc(name))) {
        const ev = read(new R(b));
        if (Buffer.from(ev.pool).equals(poolBytes)) out[name].push(ev);
      }
    }
  }
  return out;
}

// Root of the depth-20 Poseidon tree with these leaves (zero leaf = 0), as the program builds it.
const TREE_DEPTH = 20;
function treeRoot(leaves) {
  let level = leaves.slice(), zero = 0n;
  for (let d = 0; d < TREE_DEPTH; d++) {
    const next = [];
    for (let i = 0; i < level.length; i += 2) next.push(H([level[i], i + 1 < level.length ? level[i + 1] : zero]));
    level = next.length ? next : [];
    zero = H([zero, zero]);
  }
  return level.length ? level[0] : zero;
}

export async function audit(input) {
  poseidon ??= await buildPoseidon();
  const errors = [];
  const flags = [];
  const grant = decrypt(fromHex(input.auditorSecret), fromHex(input.grantBlob));
  if (!grant || !grant.viewingSecret) {
    return { ok: false, errors: ["cannot open the viewing key grant with this auditor key"], notes: [], loans: [], flags };
  }
  const vs = fromHex(grant.viewingSecret);
  const ev = parseEvents(input.logs, input.pool, input.programId);
  const spent = new Set(ev.NoteSpent.map((e) => toHex(e.nullifierHash)));

  // Investor notes: decrypt, check commitment = H(shares, inner), mark spent by nullifier hash.
  const notes = [];
  for (const e of ev.NoteCreated) {
    const pt = decrypt(vs, e.note);
    if (!pt) { errors.push(`note at leaf ${e.leafIndex} cannot be decrypted with the viewing key`); continue; }
    const ok = H([pt.shares, pt.inner]) === big(e.commitment);
    if (!ok) errors.push(`note at leaf ${e.leafIndex}: commitment does not match its plaintext`);
    notes.push({ leaf: e.leafIndex, label: pt.label, shares: String(pt.shares), spent: spent.has(hex32(pt.nullifierHash)), commitmentOk: ok });
  }
  // The leaves must be exactly the on-chain tree: indexes 0..n-1 once each, and the same root.
  if (input.treeRoot !== undefined) {
    const leaves = [];
    for (const e of ev.NoteCreated) {
      if (leaves[e.leafIndex] !== undefined) errors.push(`two NoteCreated events for leaf ${e.leafIndex}`);
      leaves[e.leafIndex] = big(e.commitment);
    }
    if (leaves.length !== Number(input.treeNextIndex) || leaves.includes(undefined)) {
      errors.push(`NoteCreated events cover ${leaves.filter((x) => x !== undefined).length} leaves, the tree holds ${input.treeNextIndex}`);
    } else if (treeRoot(leaves) !== BigInt(input.treeRoot)) {
      errors.push("the notes in the events do not give the tree's current on-chain root");
    }
  }
  const sumUnspent = notes.filter((n) => !n.spent).reduce((s, n) => s + BigInt(n.shares), 0n);
  if (sumUnspent !== BigInt(input.totalShares)) errors.push(`unspent note shares ${sumUnspent} != pool total_shares ${input.totalShares}`);

  // Loans: decrypt posted notes, check the loan commitment, the attestation record and the LTV.
  const posted = new Map(ev.LoanNotePosted.map((e) => [toHex(e.loanCommitment), e]));
  const attSet = new Set((input.attestationAccounts || []).map((a) => a.toLowerCase()));
  const loans = [];
  let sumOutstanding = 0n;
  for (const l of input.loans) {
    if (l.status === "Drawn") sumOutstanding += BigInt(l.principal);
    const e = posted.get(l.commitment);
    if (!l.notePosted || !e) { flags.push({ loan: l.commitment, reason: "note_posted=false" }); continue; }
    const pt = decrypt(vs, e.note);
    if (!pt) { errors.push(`loan ${l.commitment}: note cannot be decrypted`); continue; }
    const commitmentOk = H([pt.amount, pt.borrowerId, pt.rateBps, pt.loanSalt]) === BigInt(l.commitment);
    if (!commitmentOk) errors.push(`loan ${l.commitment}: commitment does not match its plaintext`);
    if (BigInt(pt.amount) !== BigInt(l.principal)) errors.push(`loan ${l.commitment}: note amount != principal`);
    const att = H([pt.collateralValue, pt.borrowerId, pt.attSalt]);
    const [attPda] = PublicKey.findProgramAddressSync(
      [Buffer.from("att"), new PublicKey(input.pool).toBuffer(), Buffer.from(hex32(att).slice(2), "hex")],
      new PublicKey(input.programId));
    const attestationOk = attSet.has(toHex(attPda.toBuffer()));
    if (!attestationOk) errors.push(`loan ${l.commitment}: no attestation record for its collateral commitment`);
    const ltvBps = Number((BigInt(pt.amount) * 10000n) / BigInt(pt.collateralValue));
    if (ltvBps > Number(input.maxLtvBps)) errors.push(`loan ${l.commitment}: LTV ${ltvBps} above max`);
    // Interest (off-chain by design, SPEC-v2 section 1): flat rate per loan term, as the demo pool uses.
    if (l.status === "Repaid" && l.repaidAmount !== undefined) {
      const due = BigInt(pt.amount) + (BigInt(pt.amount) * BigInt(pt.rateBps)) / 10000n;
      if (BigInt(l.repaidAmount) < due) flags.push({ loan: l.commitment, reason: `repaid ${l.repaidAmount} < principal + interest ${due}` });
    }
    loans.push({ commitment: l.commitment, label: pt.label, amount: String(pt.amount), collateralValue: String(pt.collateralValue),
      rateBps: Number(pt.rateBps), ltvBps, status: l.status, commitmentOk, attestationOk });
  }
  if (sumOutstanding !== BigInt(input.totalOutstanding)) errors.push(`drawn principal ${sumOutstanding} != pool total_outstanding ${input.totalOutstanding}`);

  return { ok: errors.length === 0, errors, notes, loans, flags, sumUnspentShares: String(sumUnspent), sumOutstanding: String(sumOutstanding) };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  audit(JSON.parse(readFileSync(0, "utf8"))).then((r) => {
    process.stdout.write(JSON.stringify(r));
    process.exit(0);
  });
}
