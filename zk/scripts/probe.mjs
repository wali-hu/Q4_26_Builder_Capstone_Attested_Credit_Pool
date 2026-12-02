// Spike: make one probe proof, export its verifying key to Rust, and write Poseidon / Merkle
// test vectors, so the zk_probe program can measure CU and check circomlib parity in LiteSVM.
import * as snarkjs from "snarkjs";
import { buildPoseidon } from "circomlibjs";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { be32, proofToBytes, vkToRust, writeJson } from "./lib.mjs";

const B = "zk/build/probe";
const poseidon = await buildPoseidon();
const H = (xs) => poseidon.F.toObject(poseidon(xs));

const secret = 123456789n;
const a = 42n;
const input = { a, b: 7n, c: 8n, d: 9n, e: 10n, h: H([secret, a]), secret };
const { proof, publicSignals } = await snarkjs.groth16.fullProve(
  input,
  `${B}/probe_js/probe.wasm`,
  `${B}/probe_final.zkey`,
);
const vk = JSON.parse(readFileSync(`${B}/verification_key.json`, "utf8"));
const ok = await snarkjs.groth16.verify(vk, publicSignals, proof);
if (!ok) throw new Error("snarkjs rejected its own probe proof");

mkdirSync("programs/zk_probe/src", { recursive: true });
writeFileSync("programs/zk_probe/src/vk.rs", vkToRust(vk, "PROBE_VK"));

// Merkle vectors: zero leaf = 0, zeros[i+1] = H(zeros[i], zeros[i]), depth 20.
const DEPTH = 20;
const zeros = [0n];
for (let i = 0; i < DEPTH; i++) zeros.push(H([zeros[i], zeros[i]]));
const filled = zeros.slice(0, DEPTH);
let next = 0;
const roots = [];
for (const leaf of [11n, 22n, 33n]) {
  let idx = next;
  let cur = leaf;
  for (let i = 0; i < DEPTH; i++) {
    let l, r;
    if (idx % 2 === 0) { l = cur; r = zeros[i]; filled[i] = cur; } else { l = filled[i]; r = cur; }
    cur = H([l, r]);
    idx = Math.floor(idx / 2);
  }
  next++;
  roots.push(cur);
}

const pb = proofToBytes(proof);
writeJson("zk/probe/fixture.json", {
  proof_a: pb.a,
  proof_b: pb.b,
  proof_c: pb.c,
  public_inputs: publicSignals.map(be32),
  poseidon_1_2: be32(H([1n, 2n])),
  zeros: zeros.map(be32),
  roots_after_11_22_33: roots.map(be32),
});
console.log("probe proof ok, nPublic =", vk.nPublic, "public =", publicSignals);
console.log("poseidon(1,2) =", H([1n, 2n]).toString(16));
process.exit(0);
