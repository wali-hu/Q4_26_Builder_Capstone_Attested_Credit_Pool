pragma circom 2.2.3;

// Withdraw circuit (docs/SPEC-v2.md section 5.2, REQ-166..168).
// Proves, without showing which note is spent:
//   1. commitment = H(shares, H(n, r)) is a leaf under `root`;
//   2. nullifierHash = H(n), so the same note cannot be spent twice;
//   3. withdrawShares <= shares (both 64-bit, no wraparound);
//   4. changeCommitment = H(shares - withdrawShares, H(n2, r2)) is the new note for the rest.
// ctxHash binds the proof to one pool, recipient, fee account and fee (checked by the program).
include "lib.circom";
include "circomlib/circuits/comparators.circom";

template Withdraw(depth) {
    signal input root;
    signal input nullifierHash;
    signal input withdrawShares;
    signal input changeCommitment;
    signal input ctxHash;

    signal input shares;
    signal input n;
    signal input r;
    signal input path[depth];
    signal input idx[depth];
    signal input n2;
    signal input r2;

    // 3. Amounts (REQ-167).
    component rc[2];
    rc[0] = RangeCheck(64); rc[0].in <== shares;
    rc[1] = RangeCheck(64); rc[1].in <== withdrawShares;
    component le = LessEqThan(64);
    le.in[0] <== withdrawShares;
    le.in[1] <== shares;
    le.out === 1;

    // 1. Membership (REQ-168).
    component inner = Poseidon(2);
    inner.inputs[0] <== n;
    inner.inputs[1] <== r;
    component note = Poseidon(2);
    note.inputs[0] <== shares;
    note.inputs[1] <== inner.out;
    component tree = MerkleRoot(depth);
    tree.leaf <== note.out;
    for (var i = 0; i < depth; i++) {
        tree.path[i] <== path[i];
        tree.idx[i] <== idx[i];
    }
    root === tree.root;

    // 2. Nullifier.
    component nf = Poseidon(1);
    nf.inputs[0] <== n;
    nullifierHash === nf.out;

    // 4. Change note.
    component inner2 = Poseidon(2);
    inner2.inputs[0] <== n2;
    inner2.inputs[1] <== r2;
    component change = Poseidon(2);
    change.inputs[0] <== shares - withdrawShares;
    change.inputs[1] <== inner2.out;
    changeCommitment === change.out;

    signal ctxSq <== ctxHash * ctxHash;
}

component main {public [root, nullifierHash, withdrawShares, changeCommitment, ctxHash]} = Withdraw(20);
