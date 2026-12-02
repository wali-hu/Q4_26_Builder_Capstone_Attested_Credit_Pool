// Shared helpers for the circuit scripts: field encoding, Groth16 proof and verifying key
// conversion to the byte layout that groth16-solana expects (big-endian, G2 as c1 || c0,
// proof A negated).
import { writeFileSync } from "node:fs";

export const FR = 21888242871839275222246405745257275088548364400416034343698204186575808495617n;
export const FQ = 21888242871839275222246405745257275088696311157297823662689037894645226208583n;

export function be32(x) {
  let v = BigInt(x);
  if (v < 0n || v >= 1n << 256n) throw new Error("be32 out of range");
  const out = new Array(32).fill(0);
  for (let i = 31; i >= 0; i--) {
    out[i] = Number(v & 0xffn);
    v >>= 8n;
  }
  return out;
}

export function fromBe(bytes) {
  let v = 0n;
  for (const b of bytes) v = (v << 8n) | BigInt(b);
  return v;
}

const g1 = (p) => [...be32(p[0]), ...be32(p[1])];
const g2 = (p) => [...be32(p[0][1]), ...be32(p[0][0]), ...be32(p[1][1]), ...be32(p[1][0])];

/** snarkjs proof -> { a: 64 bytes (negated), b: 128 bytes, c: 64 bytes } */
export function proofToBytes(proof) {
  const ay = BigInt(proof.pi_a[1]);
  const negA = [proof.pi_a[0], ay === 0n ? 0n : FQ - ay];
  return { a: g1(negA), b: g2(proof.pi_b), c: g1(proof.pi_c) };
}

/** snarkjs verification_key.json -> Rust source with a Groth16Verifyingkey const. */
export function vkToRust(vk, constName) {
  const arr = (bytes) => `[${bytes.join(", ")}]`;
  const ic = vk.IC.map((p) => `    ${arr(g1(p))},`).join("\n");
  return `// Generated from snarkjs verification_key.json by zk/scripts. Do not edit by hand.
use groth16_solana::groth16::Groth16Verifyingkey;

pub const ${constName}: Groth16Verifyingkey = Groth16Verifyingkey {
    nr_pubinputs: ${vk.nPublic},
    vk_alpha_g1: ${arr(g1(vk.vk_alpha_1))},
    vk_beta_g2: ${arr(g2(vk.vk_beta_2))},
    vk_gamma_g2: ${arr(g2(vk.vk_gamma_2))},
    vk_delta_g2: ${arr(g2(vk.vk_delta_2))},
    vk_ic: &[
${ic}
    ],
    vk_commitment: None,
};
`;
}

export function writeJson(path, obj) {
  writeFileSync(path, JSON.stringify(obj, (_, v) => (typeof v === "bigint" ? v.toString() : v), 2));
}
