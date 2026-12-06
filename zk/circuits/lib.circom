pragma circom 2.2.3;

// Shared pieces for the draw and withdraw circuits (docs/SPEC-v2.md section 5).
include "circomlib/circuits/poseidon.circom";
include "circomlib/circuits/bitify.circom";

// Poseidon Merkle root of `leaf` along `path`. idx[i] = 1 means the current node is the RIGHT child
// at level i (the same bit order as the on-chain insert and the JS Tree helper).
template MerkleRoot(depth) {
    signal input leaf;
    signal input path[depth];
    signal input idx[depth];
    signal output root;

    signal cur[depth + 1];
    signal left[depth];
    component h[depth];
    cur[0] <== leaf;
    for (var i = 0; i < depth; i++) {
        // An index bit must be 0 or 1: a 2 would let a prover pick a different left/right mix.
        idx[i] * (idx[i] - 1) === 0;
        // left = idx ? path : cur, right = cur + path - left (one multiplication per level).
        left[i] <== cur[i] + idx[i] * (path[i] - cur[i]);
        h[i] = Poseidon(2);
        h[i].inputs[0] <== left[i];
        h[i].inputs[1] <== cur[i] + path[i] - left[i];
        cur[i + 1] <== h[i].out;
    }
    root <== cur[depth];
}

// Constrains `in` to fit in n bits, so later arithmetic cannot wrap around the field.
template RangeCheck(n) {
    signal input in;
    component b = Num2Bits(n);
    b.in <== in;
}
