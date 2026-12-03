// Groth16 prover used by the Rust spec tests and the relayer:
//   node zk/scripts/prove.mjs <draw|withdraw>   (snarkjs input JSON on stdin)
// Prints {a, b, c, publicSignals} with a, b, c in groth16-solana's byte layout. Results are cached
// in zk/cache/ by sha256(circuit, verifying key, input) so test reruns are fast.
import * as snarkjs from "snarkjs";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { proofToBytes } from "./lib.mjs";

const circuit = process.argv[2];
if (!["draw", "withdraw"].includes(circuit)) throw new Error("usage: prove.mjs <draw|withdraw>");
const K = "zk/keys";
const wasm = `${K}/${circuit}.wasm`;
const zkey = `${K}/${circuit}_final.zkey`;
const vkPath = `${K}/${circuit}_vk.json`;
for (const f of [wasm, zkey, vkPath]) if (!existsSync(f)) throw new Error(`missing ${f} (run the trusted setup first)`);

const stdin = readFileSync(0, "utf8");
const input = JSON.parse(stdin);
const vkRaw = readFileSync(vkPath);
const key = createHash("sha256").update(circuit).update(vkRaw).update(JSON.stringify(input)).digest("hex");
mkdirSync("zk/cache", { recursive: true });
const cached = `zk/cache/${key}.json`;
if (existsSync(cached)) {
  process.stdout.write(readFileSync(cached, "utf8"));
  process.exit(0);
}
const { proof, publicSignals } = await snarkjs.groth16.fullProve(input, wasm, zkey);
const ok = await snarkjs.groth16.verify(JSON.parse(vkRaw), publicSignals, proof);
if (!ok) throw new Error("snarkjs rejected its own proof");
const b = proofToBytes(proof);
const out = JSON.stringify({ a: b.a, b: b.b, c: b.c, publicSignals });
writeFileSync(cached, out);
process.stdout.write(out);
process.exit(0);
