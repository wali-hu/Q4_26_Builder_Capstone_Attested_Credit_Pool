// Private Credit Pool (v2): browser client core. No Anchor in the browser: the only instruction the
// browser builds itself is `deposit` (the investor's wallet signs it); draws and withdrawals go to
// the relayer as JSON, and the relayer builds and signs those transactions. Everything else is
// reading: the pool account by byte offset and the program's events from transaction logs.
// web3 is injected, so the same file runs in Node (scripts/v2/web-check.ts).
import * as zk from "../../zk/client/core.mjs";
import { encrypt, decrypt, toHex, fromHex } from "../../zk/scripts/notecrypt.mjs";
import { programDataLines } from "../../zk/client/logs.mjs";

export { zk, encrypt, decrypt, toHex, fromHex };
export const USDC = 1_000_000n;
const TOKEN = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const ATA = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";

const le = (b, o, n) => { let v = 0n; for (let i = n - 1; i >= 0; i--) v = (v << 8n) | BigInt(b[o + i]); return v; };
const u64le = (x) => zk.le64(x);
const u32le = (n) => Uint8Array.of(n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >>> 24) & 255);

export function fmt(x) {
  const v = BigInt(x);
  const frac = (v % USDC).toString().padStart(6, "0").replace(/0+$/, "");
  return (v / USDC).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (frac ? "." + frac : "");
}
export function parseUsdc(s) {
  const m = /^(\d+)(?:\.(\d{1,6}))?$/.exec(String(s).trim());
  if (!m) throw new Error(`not an amount: ${s}`);
  const v = BigInt(m[1]) * USDC + BigInt((m[2] ?? "").padEnd(6, "0"));
  // Amounts go on-chain as u64: a larger value would wrap silently in the little-endian encoding.
  if (v > 0xffffffffffffffffn) throw new Error(`amount too large: ${s}`);
  return v;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const RATE_LIMIT_MSG = "the RPC is rate limiting (HTTP 429); set a dedicated RPC under Advanced (relayer, fee limit, RPC)";
const isRate = (e) => /\b429\b|too many requests/i.test(String(e?.message ?? e));
const isNet = (e) => /fetch failed|failed to fetch|networkerror|load failed|ECONNRESET|ECONNREFUSED|socket hang up|other side closed/i.test(String(e?.message ?? e) + String(e?.cause?.message ?? ""));

/**
 * One RPC read, retried on HTTP 429 or a network error (REQ-181): waits 1 s, doubling up to 8 s, for
 * at most `budgetMs` in all, then throws one readable error. Any other error is thrown at once.
 */
export async function rpcRetry(f, what = "read", budgetMs = 45_000, onRate) {
  let waited = 0, delay = 1000, rate = false;
  for (;;) {
    try { return await f(); }
    catch (e) {
      if (!isRate(e) && !isNet(e)) throw e;
      if (isRate(e)) { rate = true; onRate?.(); }
      if (waited >= budgetMs) throw new Error(rate ? RATE_LIMIT_MSG : `the RPC does not answer (${what}); check the RPC address`);
      await sleep(delay);
      waited += delay;
      delay = Math.min(delay * 2, 8000);
    }
  }
}

export function makeClient(web3, idl, connection) {
  const { PublicKey, TransactionInstruction, Transaction } = web3;
  const programId = new PublicKey(idl.address);
  const disc = (kind, name) => Uint8Array.from(idl[kind].find((x) => x.name === name).discriminator);
  const ata = (mint, owner) => PublicKey.findProgramAddressSync([owner.toBytes(), new PublicKey(TOKEN).toBytes(), mint.toBytes()], new PublicKey(ATA))[0];
  const pda = (...seeds) => PublicKey.findProgramAddressSync(seeds, programId)[0];
  const ascii = (s) => new TextEncoder().encode(s);

  /** PrivatePool by byte offset (state.rs order, after the 8-byte discriminator). */
  async function loadPool(poolAddr) {
    const pool = new PublicKey(poolAddr);
    const acc = await rpcRetry(() => connection.getAccountInfo(pool, "confirmed"), "pool account");
    if (!acc || !acc.owner.equals(programId)) throw new Error("not a private pool of this program");
    const d = acc.data;
    const pk = (o) => new PublicKey(d.slice(o, o + 32));
    const s = {
      pool, admin: pk(8), poolId: le(d, 40, 8), mint: pk(48), relayer: pk(80), attestor: pk(112),
      viewingPub: Uint8Array.from(d.slice(144, 176)), maxLtvBps: Number(le(d, 176, 2)),
      kycRoot: zk.fromBe(d.slice(194, 226)), idle: le(d, 226, 8), outstanding: le(d, 234, 8), shares: le(d, 242, 8),
      auditCount: Number(le(d, 250, 4)),
    };
    s.tree = pda(ascii("tree"), pool.toBytes());
    s.vault = ata(s.mint, pool);
    s.value = s.idle + s.outstanding;
    return s;
  }

  /** Program events of every transaction that touched the pool, oldest first. Only lines our program
   *  wrote itself count (zk/client/logs.mjs); every page of signatures is read. Each read is retried on
   *  a rate limit; the list is complete or the call throws (never a partial list, REQ-181).
   *  `onProgress(done, total)` is called after each transaction. */
  async function events(pool, onProgress) {
    return (await history(pool, { onProgress })).events;
  }

  /**
   * Events of the pool's transactions newer than `until` (all of them without `until`), oldest first, and
   * `newest`: the newest signature seen (failed transactions included), to pass as `until` next time (REQ-191).
   */
  async function history(pool, { until, onProgress } = {}) {
    const all = [];
    for (let before; ;) {
      const page = await rpcRetry(() => connection.getSignaturesForAddress(pool, { before, until, limit: 1000 }, "confirmed"), "signatures");
      all.push(...page);
      if (page.length < 1000) break;
      before = page[page.length - 1].signature;
    }
    const newest = all.length ? all[0].signature : until;
    const sigs = all.filter((x) => !x.err).reverse();
    // Pacing: as fast as the RPC allows until its first 429, then one getTransaction a second (the
    // public devnet limit is per 10 s), so a long history loads at a steady rate instead of in bursts.
    const pace = { gapMs: 0 };
    const out = [];
    for (const [i, { signature, blockTime }] of sigs.entries()) {
      if (i && pace.gapMs) await sleep(pace.gapMs);
      out.push(...(await txEvents(pool, signature, blockTime, pace)));
      onProgress?.(i + 1, sigs.length);
    }
    return { events: out, newest };
  }

  /** Program events of one transaction for `pool`. The transaction must exist: a missing one is read
   *  again a few times, then the call throws (an RPC without full history cannot rebuild the tree). */
  async function txEvents(pool, signature, blockTime, pace) {
    let tx = null;
    for (let k = 0; k < 5 && !tx; k++) {
      if (k) await sleep(1000);
      tx = await rpcRetry(() => connection.getTransaction(signature, { commitment: "confirmed", maxSupportedTransactionVersion: 0 }), "transaction", 45_000, () => { if (pace) pace.gapMs = 1000; });
    }
    if (!tx) throw new Error(`the RPC has no record of transaction ${signature.slice(0, 12)}... (it may not keep the full history); use an RPC with full history`);
    const names = Object.fromEntries(idl.events.map((e) => [toHex(Uint8Array.from(e.discriminator)), e.name]));
    const out = [];
    for (const data of programDataLines(tx.meta?.logMessages ?? [], programId.toBase58())) {
      const b = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
      const name = names[toHex(b.slice(0, 8))];
      if (!name) continue;
      const ev = decodeEvent(name, b);
      if (ev.pool.equals(pool)) out.push({ name, signature, blockTime: blockTime ?? tx.blockTime, ...ev });
    }
    return out;
  }

  /** The tree's on-chain state: next leaf index and the 30 known roots (NoteTree, zero-copy layout). */
  async function loadTree(s) {
    const d = (await rpcRetry(() => connection.getAccountInfo(s.tree, "confirmed"), "tree account")).data;
    const nextIndex = Number(le(d, 40, 4)), rootIndex = Number(le(d, 44, 4));
    const roots = [];
    for (let i = 0; i < 30; i++) roots.push(zk.fromBe(d.slice(688 + 32 * i, 720 + 32 * i)));
    return { nextIndex, root: roots[rootIndex], roots };
  }
  function decodeEvent(name, b) {
    let o = 8;
    const bytes = (n) => { const v = b.slice(o, o + n); o += n; return v; };
    const u64 = () => { const v = le(b, o, 8); o += 8; return v; };
    const u32 = () => { const v = Number(le(b, o, 4)); o += 4; return v; };
    const i64 = () => BigInt.asIntN(64, u64());
    const vec = () => { const n = Number(le(b, o, 4)); o += 4; return bytes(n); };
    const pool = new PublicKey(bytes(32));
    switch (name) {
      case "NoteCreated": return { pool, commitment: bytes(32), leafIndex: u32(), note: vec() };
      case "NoteSpent": return { pool, nullifierHash: bytes(32), withdrawShares: u64(), payout: u64() };
      case "LoanDrawn": return { pool, loanCommitment: bytes(32), amount: u64(), dueAt: i64() };
      case "LoanNotePosted": return { pool, loanCommitment: bytes(32), note: vec() };
      case "AuditorGranted": return { pool, auditor: new PublicKey(bytes(32)), grantedAt: i64() };
      default: return { pool };
    }
  }
  /** Note commitments in leaf order: the client's mirror of the on-chain tree. */
  const leavesOf = (evs) => {
    const l = [];
    for (const e of evs) if (e.name === "NoteCreated") {
      if (l[e.leafIndex] !== undefined) throw new Error(`two NoteCreated events for leaf ${e.leafIndex}`);
      l[e.leafIndex] = zk.fromBe(e.commitment);
    }
    return l;
  };

  /** Shares a deposit of `amount` gets now (the program does the same floor division). */
  const sharesFor = (s, amount) => (s.shares === 0n ? amount : (amount * s.shares) / s.value);

  /**
   * Deposit: a fresh note secret, the note encrypted to the pool's viewing key, the instruction.
   * Returns { tx, note }: the caller must keep `note` (it is the only way to withdraw).
   */
  async function depositTx(wallet, s, amount, label = "deposit") {
    await zk.initPoseidon();
    const sec = zk.newNoteSecret();
    const shares = sharesFor(s, amount);
    const enc = encrypt(s.viewingPub, { kind: "investor", shares: shares.toString(), inner: toHex(zk.be32(sec.inner)), nullifierHash: toHex(zk.be32(sec.nullifierHash)), label });
    // expected_shares last (REQ-155): if the pool moves before this runs, the program refuses it instead of
    // inserting a leaf this note does not match.
    const data = Uint8Array.from([...disc("instructions", "deposit"), ...u64le(amount), ...zk.be32(sec.inner), ...u32le(enc.length), ...enc, ...u64le(shares)]);
    const keys = [
      [wallet, true, false], [s.pool, false, true], [s.tree, false, true], [s.mint, false, false],
      [s.vault, false, true], [ata(s.mint, wallet), false, true], [new PublicKey(TOKEN), false, false],
    ].map(([pubkey, isSigner, isWritable]) => ({ pubkey, isSigner, isWritable }));
    const tx = new Transaction().add(new TransactionInstruction({ programId, keys, data }));
    tx.feePayer = wallet;
    const note = { label, pool: s.pool.toBase58(), shares: shares.toString(), n: sec.n.toString(), r: sec.r.toString(), commitment: zk.noteCommitment(shares, sec.inner).toString() };
    return { tx, note };
  }

  /** Withdraw request for the relayer: the proof is made here, in the browser. The relayer's fee and
   *  fee account go into the proof, so the caller caps the fee (`maxFee`) before anything is proved. */
  async function withdrawRequest(s, evs, note, w, recipientOwner, info, keys, maxFee) {
    await zk.initPoseidon();
    const fee = BigInt(info.minFee);
    if (maxFee === undefined || fee > BigInt(maxFee)) throw new Error(`relayer fee ${fmt(fee)} USDC is above your limit ${maxFee === undefined ? "(none set)" : fmt(maxFee)}`);
    const recipientUsdc = ata(s.mint, recipientOwner);
    const feeUsdc = new PublicKey(info.feeUsdc);
    const change = zk.newNoteSecret();
    const ctx = await zk.withdrawCtx(s.pool.toBytes(), recipientUsdc.toBytes(), feeUsdc.toBytes(), fee);
    const n = { shares: BigInt(note.shares), n: BigInt(note.n), r: BigInt(note.r), commitment: BigInt(note.commitment) };
    const leaves = leavesOf(evs);
    const tree = await loadTree(s);
    if (leaves.length !== tree.nextIndex || leaves.includes(undefined)) throw new Error(`events show ${leaves.length} notes, the tree holds ${tree.nextIndex}: reload the pool`);
    const input = zk.withdrawInput({ leaves, note: n, w, change, ctx });
    if (!tree.roots.includes(input.root)) throw new Error("the notes in the events do not give an on-chain root: reload the pool");
    const { proof } = await zk.prove(input, ...keys);
    const changeShares = n.shares - w;
    const enc = encrypt(s.viewingPub, { kind: "investor", shares: changeShares.toString(), inner: toHex(zk.be32(change.inner)), nullifierHash: toHex(zk.be32(change.nullifierHash)), label: `${note.label}-change` });
    const changeNote = { label: `${note.label}-change`, pool: note.pool, shares: changeShares.toString(), n: change.n.toString(), r: change.r.toString(), commitment: zk.noteCommitment(changeShares, change.inner).toString() };
    const body = {
      proof: { a: toHex(proof.a), b: toHex(proof.b), c: toHex(proof.c) }, root: toHex(zk.be32(input.root)), nullifierHash: toHex(zk.be32(input.nullifierHash)),
      w: w.toString(), changeCommitment: toHex(zk.be32(input.changeCommitment)), fee: fee.toString(), recipientUsdc: recipientUsdc.toBase58(),
      recipientOwner: recipientOwner.toBase58(), feeUsdc: feeUsdc.toBase58(), note: toHex(enc),
    };
    return { body, changeNote, payout: (w * s.value) / s.shares, fee };
  }

  /** Draw request for the relayer, from the borrower's KYC credential and the attestor's JSON. */
  async function drawRequest(s, cred, att, amount, rateBps, payoutOwner, keys, label = "loan") {
    await zk.initPoseidon();
    const recipientUsdc = ata(s.mint, payoutOwner);
    const ctx = await zk.drawCtx(s.pool.toBytes(), recipientUsdc.toBytes());
    const loanSalt = zk.randomField();
    const input = zk.drawInputFromCredential({ cred, maxLtvBps: s.maxLtvBps, amount, collateral: BigInt(att.collateral), rateBps, attSalt: BigInt(att.attSalt), loanSalt, ctx });
    if (toHex(zk.be32(input.attCommitment)) !== att.attCommitment) throw new Error("this attestation is not for this borrower and collateral");
    const { proof } = await zk.prove(input, ...keys);
    const id = zk.borrowerId(BigInt(cred.k));
    const enc = encrypt(s.viewingPub, { kind: "loan", borrowerId: toHex(zk.be32(id)), collateralValue: att.collateral, rateBps, attSalt: toHex(zk.be32(BigInt(att.attSalt))), loanSalt: toHex(zk.be32(loanSalt)), amount: amount.toString(), label });
    return {
      proof: { a: toHex(proof.a), b: toHex(proof.b), c: toHex(proof.c) }, amount: amount.toString(), loanCommitment: toHex(zk.be32(input.loanCommitment)),
      attCommitment: att.attCommitment, attestor: att.attestor, message: att.message, signature: att.signature,
      recipientOwner: payoutOwner.toBase58(), encryptedNote: toHex(enc),
    };
  }

  return { programId, ata, loadPool, loadTree, events, history, txEvents, leavesOf, sharesFor, depositTx, withdrawRequest, drawRequest };
}
