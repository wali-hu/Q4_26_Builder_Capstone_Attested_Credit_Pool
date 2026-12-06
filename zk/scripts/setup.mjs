// Demo trusted setup, phase 2, for one circuit: node zk/scripts/setup.mjs <draw|withdraw>
// Phase 1 is the PSE perpetual powers of tau file ppot_0080_14.ptau (lineage in NOTES.md).
// Phase 2 here: one contribution with fresh OS randomness, then a public beacon. This is a demo
// ceremony (SPEC-v2 section 9): one party, so that party could forge proofs if it kept its toxic
// waste. The intermediate zkeys stay in zk/build/ (gitignored); only the final zkey is committed.
import * as snarkjs from "snarkjs";
import { randomBytes, createHash } from "node:crypto";
import { readFileSync, copyFileSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { vkToRust } from "./lib.mjs";

const c = process.argv[2];
if (!["draw", "withdraw"].includes(c)) throw new Error("usage: setup.mjs <draw|withdraw>");
const PTAU = "zk/ptau/ppot_0080_14.ptau";
const B = `zk/build/${c}`;
const K = "zk/keys";
mkdirSync(K, { recursive: true });
const log = { info() {}, debug() {}, warn: console.warn, error: console.error };

await snarkjs.zKey.newZKey(`${B}/${c}.r1cs`, PTAU, `${B}/${c}_0000.zkey`, log);
const entropy = randomBytes(64).toString("hex");
const h1 = await snarkjs.zKey.contribute(`${B}/${c}_0000.zkey`, `${B}/${c}_0001.zkey`, "wali-hu demo", entropy, log);
// Beacon: a value published here before use; 10 = 2^10 SHA-256 iterations.
const beacon = createHash("sha256").update(`ACPV2 beacon ${c} 2026-12-03`).digest("hex");
const h2 = await snarkjs.zKey.beacon(`${B}/${c}_0001.zkey`, `${K}/${c}_final.zkey`, "beacon", beacon, 10, log);
rmSync(`${B}/${c}_0000.zkey`);
rmSync(`${B}/${c}_0001.zkey`);

const ok = await snarkjs.zKey.verifyFromR1cs(`${B}/${c}.r1cs`, PTAU, `${K}/${c}_final.zkey`, log);
if (!ok) throw new Error("final zkey does not verify against r1cs + ptau");
const vk = await snarkjs.zKey.exportVerificationKey(`${K}/${c}_final.zkey`, log);
writeFileSync(`${K}/${c}_vk.json`, JSON.stringify(vk, null, 1) + "\n");
copyFileSync(`${B}/${c}_js/${c}.wasm`, `${K}/${c}.wasm`);
mkdirSync("programs/private_credit_pool/src/vk", { recursive: true });
writeFileSync(`programs/private_credit_pool/src/vk/${c}.rs`, vkToRust(vk, `${c.toUpperCase()}_VK`));

const hex = (b) => Buffer.from(b).toString("hex");
const sha = (f) => createHash("sha256").update(readFileSync(f)).digest("hex");
console.log(JSON.stringify({
  circuit: c, nPublic: vk.nPublic, contributionHash: hex(h1), beaconHash: hex(h2), beacon, beaconIterationsExp: 10,
  zkeySha256: sha(`${K}/${c}_final.zkey`), wasmSha256: sha(`${K}/${c}.wasm`), verifiedAgainstPtau: ok,
}, null, 1));
process.exit(0);
