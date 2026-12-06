// REQ-166 to REQ-168: withdraw circuit witness tests (docs/SPEC-v2.md section 5).
import { test } from "node:test";
import assert from "node:assert/strict";
import { withdrawInput, fails, proveAndVerify, witness, readWtns, writeWtns, wtnsCheck, wireOf, H, P } from "./helpers.mjs";

test("req_166 valid withdraw witness proves and verifies", async () => {
  const { ok, publicSignals } = await proveAndVerify("withdraw", withdrawInput());
  assert.equal(ok, true);
  assert.equal(publicSignals.length, 5);
});

test("req_167 amounts", async () => {
  assert.equal(await fails("withdraw", withdrawInput({ w: 1_000_000_000n })), false, "w = shares");
  assert.equal(await fails("withdraw", withdrawInput({ w: 1_000_000_001n })), true, "w = shares + 1");
  assert.equal(await fails("withdraw", withdrawInput({ w: P - 1n })), true, "w = r - 1");
  assert.equal(await fails("withdraw", withdrawInput({ shares: 1n << 64n, w: 1n })), true, "shares = 2^64");
});

test("req_168 membership, nullifier, change", async () => {
  const v = withdrawInput();
  assert.equal(await fails("withdraw", withdrawInput({}, { root: (BigInt(v.root) + 1n).toString() })), true, "wrong root");
  assert.equal(await fails("withdraw", withdrawInput({}, { nullifierHash: H([BigInt(v.n) + 1n]).toString() })), true, "nullifierHash != H(n)");
  const wrongChange = H([600_000_001n, H([BigInt(v.n2), BigInt(v.r2)])]);
  assert.equal(await fails("withdraw", withdrawInput({}, { changeCommitment: wrongChange.toString() })), true, "change commitment");
  const f = await witness("withdraw", withdrawInput());
  const wt = readWtns(f);
  const w = wt.w.slice();
  w[wireOf("withdraw", "main.idx[0]")] = 2n;
  writeWtns(wt, f + ".bad", w);
  assert.equal(await wtnsCheck("withdraw", f + ".bad"), false, "index bit 2 (malicious witness)");
});
