pragma circom 2.2.3;

// Spike only: a circuit with 6 public inputs (the planned draw circuit's count) so the program
// can measure one Groth16 verify in LiteSVM. Not part of the product.
include "circomlib/circuits/poseidon.circom";

template Probe() {
    signal input a;
    signal input b;
    signal input c;
    signal input d;
    signal input e;
    signal input h;
    signal input secret;

    component p = Poseidon(2);
    p.inputs[0] <== secret;
    p.inputs[1] <== a;
    h === p.out;

    // Touch every public input so each one appears in a constraint.
    signal sq[4];
    sq[0] <== b * b;
    sq[1] <== c * c;
    sq[2] <== d * d;
    sq[3] <== e * e;
}

component main {public [a, b, c, d, e, h]} = Probe();
