// REQ-160 to REQ-165: draw circuit witness tests (docs/SPEC-v2.md section 5).
import { test } from "node:test";
import assert from "node:assert/strict";
import { drawInput, fails, proveAndVerify, witness, readWtns, writeWtns, wtnsCheck, wireOf, H, P, secret } from "./helpers.mjs";

test("req_160 valid draw witness proves and verifies", async () => {
  const { ok, publicSignals } = await proveAndVerify("draw", drawInput());
  assert.equal(ok, true);
  assert.equal(publicSignals.length, 6);
});

test("req_161 LTV boundary", async () => {
  assert.equal(await fails("draw", drawInput({ loanAmount: 6_000_000_000n })), false, "equal is allowed");
  assert.equal(await fails("draw", drawInput({ loanAmount: 6_000_000_001n })), true, "one unit more");
});

test("req_162 no field wraparound", async () => {
  const inv = (a) => { let [t, nt, r, nr] = [0n, 1n, P, a % P]; while (nr) { const q = r / nr; [t, nt] = [nt, t - q * nt]; [r, nr] = [nr, r - q * nr]; } return (t + P) % P; };
  const cases = {
    "collateral r-1": { collateralValue: P - 1n },
    "collateral 2^64": { collateralValue: 1n << 64n },
    "loan 2^64": { loanAmount: 1n << 64n, collateralValue: 1n << 63n, maxLtvBps: 10000n },
    "maxLtv 2^16": { maxLtvBps: 1n << 16n },
    "rate 2^16": { rateBps: 1n << 16n },
    "collateral * maxLtv wraps to r-1": { collateralValue: ((P - 1n) * inv(6000n)) % P },
  };
  for (const [name, o] of Object.entries(cases)) assert.equal(await fails("draw", drawInput(o)), true, name);
});

test("req_163 KYC membership", async () => {
  assert.equal(await fails("draw", drawInput({ k: secret("kyc", 99) })), true, "leaf not in tree");
  const bad = drawInput();
  bad.kycPath[3] = (BigInt(bad.kycPath[3]) + 1n).toString();
  assert.equal(await fails("draw", bad), true, "wrong path element");
  const idx2 = drawInput();
  idx2.kycIdx[0] = "2";
  assert.equal(await fails("draw", idx2), true, "index bit 2 as input");
  // Malicious witness: valid witness with the index bit wire set to 2.
  const f = await witness("draw", drawInput());
  const wt = readWtns(f);
  const w = wt.w.slice();
  w[wireOf("draw", "main.kycIdx[0]")] = 2n;
  writeWtns(wt, f + ".bad", w);
  assert.equal(await wtnsCheck("draw", f + ".bad"), false);
});

test("req_164 attested value is the value used", async () => {
  const v = drawInput();
  const k = BigInt(v.k);
  const other = H([20_000_000_000n, H([k]), BigInt(v.attSalt)]);
  assert.equal(await fails("draw", drawInput({}, { attCommitment: other.toString() })), true);
});

test("req_165 loan commitment binds amount, borrower, rate, salt", async () => {
  const v = drawInput();
  const id = H([BigInt(v.k)]);
  const parts = [BigInt(v.loanAmount), id, BigInt(v.rateBps), BigInt(v.loanSalt)];
  for (let i = 0; i < 4; i++) {
    const p = parts.slice();
    p[i] = p[i] + 1n;
    assert.equal(await fails("draw", drawInput({}, { loanCommitment: H(p).toString() })), true, `input ${i} differs`);
  }
});
