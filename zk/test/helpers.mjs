// Helpers for the circuit tests (docs/SPEC-v2.md section 5): Poseidon trees, witness generation,
// and a small R1CS / WTNS reader so a test can change one witness wire and re-check constraints.
import * as snarkjs from "snarkjs";
import { buildPoseidon } from "circomlibjs";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { createHash } from "node:crypto";
import { after } from "node:test";

// snarkjs keeps the bn128 curve's worker threads alive; without this the test process never exits.
after(async () => {
  if (globalThis.curve_bn128) await globalThis.curve_bn128.terminate();
});

export const P = 21888242871839275222246405745257275088548364400416034343698204186575808495617n;
export const B = (c) => `zk/build/${c}`;
export const K = "zk/keys";

const poseidon = await buildPoseidon();
export const H = (xs) => poseidon.F.toObject(poseidon(xs.map(BigInt)));
export const secret = (tag, i) => BigInt("0x" + createHash("sha256").update(`${tag}:${i}`).digest("hex").slice(2));

export class Tree {
  constructor(depth) {
    this.depth = depth;
    this.leaves = [];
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
  root() {
    return this.leaves.length ? this.layers()[this.depth][0] : this.zeros[this.depth];
  }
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

const str = (o) => JSON.parse(JSON.stringify(o, (_, v) => (typeof v === "bigint" ? v.toString() : v)));

/** Valid draw input; `o` overrides any field before commitments are computed (see `after`). */
export function drawInput(o = {}, after = {}) {
  const ks = [secret("kyc", 1), secret("kyc", 2)];
  const tree = new Tree(10);
  for (const k of ks) tree.leaves.push(H([k]));
  const v = {
    borrower: 0, k: undefined, collateralValue: 10_000_000_000n, loanAmount: 6_000_000_000n, maxLtvBps: 6000n,
    rateBps: 800n, attSalt: secret("att", 1), loanSalt: secret("loan", 1), ctxHash: secret("ctx", 1), ...o,
  };
  const k = v.k ?? ks[v.borrower];
  const borrowerId = H([k]);
  const { path, bits } = tree.path(Math.min(v.borrower, 1));
  const input = {
    kycRoot: tree.root(), maxLtvBps: v.maxLtvBps, loanAmount: v.loanAmount,
    attCommitment: H([v.collateralValue, borrowerId, v.attSalt]),
    loanCommitment: H([v.loanAmount, borrowerId, v.rateBps, v.loanSalt]),
    ctxHash: v.ctxHash, k, kycPath: path, kycIdx: bits, collateralValue: v.collateralValue,
    attSalt: v.attSalt, rateBps: v.rateBps, loanSalt: v.loanSalt, ...after,
  };
  return str(input);
}

/** Valid withdraw input for a note of `shares` at leaf 3 of a 5-leaf tree. */
export function withdrawInput(o = {}, after = {}) {
  const v = { shares: 1_000_000_000n, w: 400_000_000n, n: secret("n", 1), r: secret("r", 1), n2: secret("n2", 1), r2: secret("r2", 1), ctxHash: secret("ctx", 2), ...o };
  const t = new Tree(20);
  for (let i = 0; i < 5; i++) t.leaves.push(i === 3 ? H([v.shares, H([v.n, v.r])]) : secret("leaf", i));
  const { path, bits } = t.path(3);
  const input = {
    root: t.root(), nullifierHash: H([v.n]), withdrawShares: v.w,
    changeCommitment: H([(v.shares - v.w + P) % P, H([v.n2, v.r2])]), ctxHash: v.ctxHash,
    shares: v.shares, n: v.n, r: v.r, path, idx: bits, n2: v.n2, r2: v.r2, ...after,
  };
  return str(input);
}

let wcount = 0;
/** Writes a witness file; throws if the circuit's witness calculator rejects the input. */
export async function witness(circuit, input) {
  mkdirSync("zk/cache/wtns", { recursive: true });
  const f = `zk/cache/wtns/${circuit}-${process.pid}-${wcount++}.wtns`;
  await snarkjs.wtns.calculate(input, `${K}/${circuit}.wasm`, f);
  return f;
}

/** True only when the circuit itself rejects the input; a missing build or any I/O error is rethrown. */
export async function fails(circuit, input) {
  readFileSync(`${K}/${circuit}.wasm`); // throws ENOENT before the circuit exists
  try {
    await witness(circuit, input);
    return false;
  } catch (e) {
    if (e && (e.code === "ENOENT" || e.code === "EACCES")) throw e;
    return true;
  }
}

export async function proveAndVerify(circuit, input) {
  const { proof, publicSignals } = await snarkjs.groth16.fullProve(input, `${K}/${circuit}.wasm`, `${K}/${circuit}_final.zkey`);
  const vk = JSON.parse(readFileSync(`${K}/${circuit}_vk.json`, "utf8"));
  return { ok: await snarkjs.groth16.verify(vk, publicSignals, proof), publicSignals };
}

// ---------- binary readers (iden3 formats: magic, version, sections of (type u32, size u64)) ----------

function sections(buf) {
  const out = {};
  let pos = 12;
  const n = buf.readUInt32LE(8);
  for (let i = 0; i < n; i++) {
    const type = buf.readUInt32LE(pos);
    const size = Number(buf.readBigUInt64LE(pos + 4));
    out[type] = { start: pos + 12, size };
    pos += 12 + size;
  }
  return out;
}
const le = (buf, off, n8) => {
  let v = 0n;
  for (let i = n8 - 1; i >= 0; i--) v = (v << 8n) | BigInt(buf[off + i]);
  return v;
};

export function readWtns(file) {
  const buf = readFileSync(file);
  const s = sections(buf);
  const n8 = buf.readUInt32LE(s[1].start);
  const nWit = buf.readUInt32LE(s[1].start + 4 + n8);
  const w = [];
  for (let i = 0; i < nWit; i++) w.push(le(buf, s[2].start + i * n8, n8));
  return { buf, sections: s, n8, w };
}

export function writeWtns(src, file, wires) {
  const buf = Buffer.from(src.buf);
  wires.forEach((v, i) => {
    let x = ((v % P) + P) % P;
    for (let b = 0; b < src.n8; b++) {
      buf[src.sections[2].start + i * src.n8 + b] = Number(x & 0xffn);
      x >>= 8n;
    }
  });
  writeFileSync(file, buf);
}

export function readR1cs(file) {
  const buf = readFileSync(file);
  const s = sections(buf);
  let p = s[1].start;
  const n8 = buf.readUInt32LE(p);
  p += 4 + n8;
  const [nWires, nPubOut, nPubIn, nPrvIn] = [0, 1, 2, 3].map((i) => buf.readUInt32LE(p + 4 * i));
  const nConstraints = buf.readUInt32LE(p + 4 * 4 + 8);
  const cons = [];
  let q = s[2].start;
  for (let c = 0; c < nConstraints; c++) {
    const lcs = [];
    for (let k = 0; k < 3; k++) {
      const nTerms = buf.readUInt32LE(q);
      q += 4;
      const lc = [];
      for (let t = 0; t < nTerms; t++) {
        lc.push([buf.readUInt32LE(q), le(buf, q + 4, n8)]);
        q += 4 + n8;
      }
      lcs.push(lc);
    }
    cons.push(lcs);
  }
  return { nWires, nPubOut, nPubIn, nPrvIn, cons };
}

const dot = (lc, w) => lc.reduce((acc, [i, c]) => (acc + c * w[i]) % P, 0n);
export const satisfied = (r1cs, w) => r1cs.cons.every(([a, b, c]) => (dot(a, w) * dot(b, w) - dot(c, w)) % P === 0n);

/** Wires (by index) that can be changed by +1 without breaking any constraint: under-constrained. */
export function freeWires(r1cs, w) {
  const touch = new Map();
  r1cs.cons.forEach((con, ci) => con.forEach((lc) => lc.forEach(([i]) => {
    if (!touch.has(i)) touch.set(i, new Set());
    touch.get(i).add(ci);
  })));
  const firstPrivate = 1 + r1cs.nPubOut + r1cs.nPubIn;
  const free = [];
  for (let i = firstPrivate; i < r1cs.nWires; i++) {
    const cs = touch.get(i);
    if (!cs) { free.push(i); continue; }
    const w2 = w.slice();
    w2[i] = (w2[i] + 1n) % P;
    const broken = [...cs].some((ci) => {
      const [a, b, c] = r1cs.cons[ci];
      return (dot(a, w2) * dot(b, w2) - dot(c, w2)) % P !== 0n;
    });
    if (!broken) free.push(i);
  }
  return free;
}

/** Wire index of a signal name like "main.kycIdx[0]" from the .sym file. */
export function wireOf(circuit, name) {
  const line = readFileSync(`${B(circuit)}/${circuit}.sym`, "utf8").split("\n").find((l) => l.split(",")[3] === name);
  if (!line) throw new Error(`no signal ${name}`);
  return Number(line.split(",")[1]);
}

/** Public input signal names in wire order 1..nPub. */
export function publicNames(circuit, n) {
  const rows = readFileSync(`${B(circuit)}/${circuit}.sym`, "utf8").split("\n").filter(Boolean).map((l) => l.split(","));
  const byWire = new Map(rows.map((r) => [Number(r[1]), r[3]]));
  return Array.from({ length: n }, (_, i) => byWire.get(i + 1));
}

export async function wtnsCheck(circuit, file) {
  return snarkjs.wtns.check(`${B(circuit)}/${circuit}.r1cs`, file, { info() {}, warn() {}, error() {}, debug() {} });
}
