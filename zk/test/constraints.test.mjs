// REQ-169: every non-public signal is constrained; public inputs are in the order of SPEC-v2 2.5.
import { test } from "node:test";
import assert from "node:assert/strict";
import { drawInput, withdrawInput, witness, readWtns, readR1cs, satisfied, freeWires, publicNames, B } from "./helpers.mjs";

const PUBLIC = {
  draw: ["main.kycRoot", "main.maxLtvBps", "main.loanAmount", "main.attCommitment", "main.loanCommitment", "main.ctxHash"],
  withdraw: ["main.root", "main.nullifierHash", "main.withdrawShares", "main.changeCommitment", "main.ctxHash"],
};

for (const [circuit, input] of [["draw", drawInput()], ["withdraw", withdrawInput()]]) {
  test(`req_169 ${circuit}: public inputs and every signal constrained`, async () => {
    const r1cs = readR1cs(`${B(circuit)}/${circuit}.r1cs`);
    assert.equal(r1cs.nPubOut, 0, "no public outputs");
    assert.equal(r1cs.nPubIn, PUBLIC[circuit].length);
    assert.deepEqual(publicNames(circuit, r1cs.nPubIn), PUBLIC[circuit]);
    const { w } = readWtns(await witness(circuit, input));
    assert.equal(satisfied(r1cs, w), true, "valid witness satisfies the R1CS (reader sanity)");
    const free = freeWires(r1cs, w);
    assert.deepEqual(free, [], `under-constrained wires: ${free}`);
  });
}
