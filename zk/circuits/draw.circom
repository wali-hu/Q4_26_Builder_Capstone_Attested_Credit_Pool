pragma circom 2.2.3;

// Draw circuit (docs/SPEC-v2.md section 5.1, REQ-160..165).
// Proves, without showing who the borrower is or what the collateral is worth:
//   1. borrowerId = H(k) is a leaf of the admin's KYC tree (kycRoot);
//   2. attCommitment = H(collateralValue, borrowerId, attSalt) is the value the attestor signed;
//   3. loanAmount * 10000 <= collateralValue * maxLtvBps (the LTV rule);
//   4. loanCommitment = H(loanAmount, borrowerId, rateBps, loanSalt) records this loan.
// ctxHash binds the proof to one pool and one payout account (checked by the program).
include "lib.circom";
include "circomlib/circuits/comparators.circom";

template Draw(kycDepth) {
    // Public inputs, in the order the program passes them (declaration order = wire order).
    signal input kycRoot;
    signal input maxLtvBps;
    signal input loanAmount;
    signal input attCommitment;
    signal input loanCommitment;
    signal input ctxHash;

    // Private inputs.
    signal input k;
    signal input kycPath[kycDepth];
    signal input kycIdx[kycDepth];
    signal input collateralValue;
    signal input attSalt;
    signal input rateBps;
    signal input loanSalt;

    // Range checks first: with every factor small, the LTV products below are < 2^81 and cannot
    // wrap modulo r (REQ-162).
    component rc[4];
    rc[0] = RangeCheck(64); rc[0].in <== collateralValue;
    rc[1] = RangeCheck(64); rc[1].in <== loanAmount;
    rc[2] = RangeCheck(16); rc[2].in <== maxLtvBps;
    rc[3] = RangeCheck(16); rc[3].in <== rateBps;

    // 1. KYC membership (REQ-163).
    component id = Poseidon(1);
    id.inputs[0] <== k;
    signal borrowerId <== id.out;
    component kyc = MerkleRoot(kycDepth);
    kyc.leaf <== borrowerId;
    for (var i = 0; i < kycDepth; i++) {
        kyc.path[i] <== kycPath[i];
        kyc.idx[i] <== kycIdx[i];
    }
    kycRoot === kyc.root;

    // 2. The attested value is the value used (REQ-164).
    component att = Poseidon(3);
    att.inputs[0] <== collateralValue;
    att.inputs[1] <== borrowerId;
    att.inputs[2] <== attSalt;
    attCommitment === att.out;

    // 3. LTV: loanAmount * 10000 <= collateralValue * maxLtvBps (REQ-161).
    signal cap <== collateralValue * maxLtvBps;
    component le = LessEqThan(81);
    le.in[0] <== loanAmount * 10000;
    le.in[1] <== cap;
    le.out === 1;

    // 4. Loan commitment (REQ-165).
    component loan = Poseidon(4);
    loan.inputs[0] <== loanAmount;
    loan.inputs[1] <== borrowerId;
    loan.inputs[2] <== rateBps;
    loan.inputs[3] <== loanSalt;
    loanCommitment === loan.out;

    // ctxHash takes part in no rule; a square keeps it inside a constraint.
    signal ctxSq <== ctxHash * ctxHash;
}

component main {public [kycRoot, maxLtvBps, loanAmount, attCommitment, loanCommitment, ctxHash]} = Draw(10);
