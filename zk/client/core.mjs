// Client-side ZK code shared by the Node scripts (scripts/v2) and the browser (web/v2, bundled with
// esbuild). No Node-only imports here: hashing uses WebCrypto, files are fetched by the caller.
// Encodings follow docs/SPEC-v2.md 2.3 to 2.5.
import { buildPoseidon } from "circomlibjs";
import * as snarkjs from "snarkjs";

export const FR = 21888242871839275222246405745257275088548364400416034343698204186575808495617n;
export const FQ = 21888242871839275222246405745257275088696311157297823662689037894645226208583n;
export const KYC_DEPTH = 10;
export const TREE_DEPTH = 20;

// ---------- bytes and field elements ----------
export function be32(x) {
  let v = BigInt(x);
  if (v < 0n || v >= 1n << 256n) throw new Error("be32 out of range");
  const out = new Uint8Array(32);
  for (let i = 31; i >= 0; i--) { out[i] = Number(v & 0xffn); v >>= 8n; }
  return out;
}
export const fromBe = (bytes) => [...bytes].reduce((v, b) => (v << 8n) | BigInt(b), 0n);
export const hex = (b) => "0x" + [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
export const unhex = (h) => Uint8Array.from((h.replace(/^0x/, "").match(/../g) || []).map((x) => parseInt(x, 16)));
export const concat = (...parts) => { const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0)); let o = 0; for (const p of parts) { out.set(p, o); o += p.length; } return out; };
export const le64 = (x) => { const b = new Uint8Array(8); let v = BigInt(x); for (let i = 0; i < 8; i++) { b[i] = Number(v & 0xffn); v >>= 8n; } return b; };
export const leI64 = (x) => le64(BigInt.asUintN(64, BigInt(x)));
const ascii = (s) => new TextEncoder().encode(s);

/** A random field element (248 bits, always below r). */
export function randomField() {
  const b = new Uint8Array(31);
  globalThis.crypto.getRandomValues(b);
  return fromBe(b);
}

// ---------- Poseidon ----------
let P;
export async function initPoseidon() { if (!P) P = await buildPoseidon(); return P; }
export function H(xs) {
  if (!P) throw new Error("call initPoseidon() first");
  return P.F.toObject(P(xs.map(BigInt)));
}

/** Plain Poseidon Merkle tree (zero leaf = 0), the same as the circuits and the program. */
export class Tree {
  constructor(depth, leaves = []) {
    this.depth = depth;
    this.leaves = leaves.map(BigInt);
    this.zeros = [0n];
    for (let i = 0; i < depth; i++) this.zeros.push(H([this.zeros[i], this.zeros[i]]));
  }
  layers() {
    const L = [this.leaves.slice()];
    for (let l = 0; l < this.depth; l++) {
      const cur = L[l], next = [];
      for (let i = 0; i < cur.length; i += 2) next.push(H([cur[i], i + 1 < cur.length ? cur[i + 1] : this.zeros[l]]));
      L.push(next);
    }
    return L;
  }
  root() { return this.leaves.length ? this.layers()[this.depth][0] : this.zeros[this.depth]; }
  path(idx) {
    const L = this.layers();
    const path = [], bits = [];
    let i = idx;
    for (let l = 0; l < this.depth; l++) {
      const s = i ^ 1;
      path.push(s < L[l].length ? L[l][s] : this.zeros[l]);
      bits.push(i & 1);
      i >>= 1;
    }
    return { path, bits };
  }
}

// ---------- notes, identities, commitments ----------
/** A fresh investor note secret; inner = H(n, r) is what the deposit sends. */
export function newNoteSecret() {
  const n = randomField(), r = randomField();
  return { n, r, inner: H([n, r]), nullifierHash: H([n]) };
}
export const noteCommitment = (shares, inner) => H([shares, inner]);
export const borrowerId = (k) => H([k]);
export const attCommitment = (collateral, id, attSalt) => H([collateral, id, attSalt]);
export const loanCommitment = (amount, id, rateBps, loanSalt) => H([amount, id, rateBps, loanSalt]);

// ---------- context hashes and the attestation message ----------
async function sha256(bytes) { return new Uint8Array(await globalThis.crypto.subtle.digest("SHA-256", bytes)); }
async function ctxHash(...parts) { const h = await sha256(concat(...parts)); h[0] = 0; return fromBe(h); }
/** pool, recipient: 32-byte public keys (Uint8Array). */
export const drawCtx = (pool, recipientUsdc) => ctxHash(ascii("ACPV2-DRAW"), pool, recipientUsdc);
export const withdrawCtx = (pool, recipientUsdc, feeUsdc, fee) => ctxHash(ascii("ACPV2-WDRW"), pool, recipientUsdc, feeUsdc, le64(fee));
export const attMessage = (pool, attC, issuedAt) => concat(ascii("ACPV2ATT"), pool, be32(attC), leI64(issuedAt));

// ---------- circuit inputs ----------
export function drawInput({ kycIds, k, maxLtvBps, amount, collateral, rateBps, attSalt, loanSalt, ctx }) {
  const id = borrowerId(k);
  const kyc = new Tree(KYC_DEPTH, kycIds);
  const pos = kyc.leaves.findIndex((x) => x === id);
  if (pos < 0) throw new Error("this borrower is not in the KYC list");
  const { path, bits } = kyc.path(pos);
  return {
    kycRoot: kyc.root(), maxLtvBps, loanAmount: amount, attCommitment: attCommitment(collateral, id, attSalt),
    loanCommitment: loanCommitment(amount, id, rateBps, loanSalt), ctxHash: ctx,
    k, kycPath: path, kycIdx: bits, collateralValue: collateral, attSalt, rateBps, loanSalt,
  };
}

/** The KYC credential the admin hands one borrower privately: k and its Merkle path (no full list). */
export function kycCredential(kycIds, k) {
  const kyc = new Tree(KYC_DEPTH, kycIds);
  const pos = kyc.leaves.findIndex((x) => x === borrowerId(k));
  if (pos < 0) throw new Error("this borrower is not in the KYC list");
  const { path, bits } = kyc.path(pos);
  return { k: k.toString(), kycRoot: kyc.root().toString(), kycPath: path.map(String), kycIdx: bits };
}

/** Draw input from a KYC credential instead of the whole list (what the browser has). */
export function drawInputFromCredential({ cred, maxLtvBps, amount, collateral, rateBps, attSalt, loanSalt, ctx }) {
  const k = BigInt(cred.k);
  const id = borrowerId(k);
  return {
    kycRoot: BigInt(cred.kycRoot), maxLtvBps, loanAmount: amount, attCommitment: attCommitment(collateral, id, attSalt),
    loanCommitment: loanCommitment(amount, id, rateBps, loanSalt), ctxHash: ctx,
    k, kycPath: cred.kycPath.map(BigInt), kycIdx: cred.kycIdx, collateralValue: collateral, attSalt, rateBps, loanSalt,
  };
}

/** leaves: every note commitment of the pool in leaf order (from NoteCreated events). */
export function withdrawInput({ leaves, note, w, change, ctx }) {
  const t = new Tree(TREE_DEPTH, leaves);
  const idx = t.leaves.findIndex((x) => x === BigInt(note.commitment));
  if (idx < 0) throw new Error("note commitment not found in the tree");
  const { path, bits } = t.path(idx);
  const changeShares = BigInt(note.shares) - BigInt(w);
  return {
    root: t.root(), nullifierHash: H([note.n]), withdrawShares: w,
    changeCommitment: noteCommitment(changeShares, change.inner), ctxHash: ctx,
    shares: note.shares, n: note.n, r: note.r, path, idx: bits, n2: change.n, r2: change.r,
  };
}

// ---------- proving ----------
const str = (o) => JSON.parse(JSON.stringify(o, (_, v) => (typeof v === "bigint" ? v.toString() : v)));
const g1 = (p) => concat(be32(p[0]), be32(p[1]));
const g2 = (p) => concat(be32(p[0][1]), be32(p[0][0]), be32(p[1][1]), be32(p[1][0]));
/** snarkjs proof -> bytes for groth16-solana: A negated, G2 as c1 || c0, big-endian. */
export function proofToBytes(proof) {
  const ay = BigInt(proof.pi_a[1]);
  return { a: g1([proof.pi_a[0], ay === 0n ? 0n : FQ - ay]), b: g2(proof.pi_b), c: g1(proof.pi_c) };
}
/** wasm, zkey: paths (Node), URLs or { type: "mem", data } (browser). opts.singleThread: no workers. */
export async function prove(input, wasm, zkey, opts = {}) {
  const { proof, publicSignals } = await snarkjs.groth16.fullProve(str(input), wasm, zkey, undefined, {}, { singleThread: !!opts.singleThread });
  return { proof: proofToBytes(proof), publicSignals };
}
export async function terminate() { if (globalThis.curve_bn128) await globalThis.curve_bn128.terminate(); }
