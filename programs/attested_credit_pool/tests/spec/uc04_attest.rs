//! UC-04 Attest collateral (IX-04 attest_collateral). docs/SPEC.md REQ-15 to 19, 47, 51.
use crate::common::*;
use Who::*;

#[test]
fn req_15_non_attestor_refused() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.requested(&p, Bor, 0, u(500));
    let h = w.ev(Bor, 0);
    let before = w.data(&loan);
    assert_err(w.attest(&p, X, loan, u(1_000), h), 6012);
    assert_eq!(w.data(&loan), before);
    w.attest(&p, Att, loan, u(1_000), h).unwrap();
}

#[test]
fn req_16_attestation_records_value() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.requested(&p, Bor, 0, u(500));
    let h = w.ev(Bor, 0);
    w.attest(&p, Att, loan, u(1_000), h).unwrap();
    let l = w.loan_state(&loan);
    assert_eq!(l.collateral_value, u(1_000));
    assert_eq!(l.status, LoanStatus::Attested);
}

#[test]
fn req_47_attestation_time_recorded() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.requested(&p, Bor, 0, u(500));
    w.set_time(T0 + 3 * DAY + 7);
    let h = w.ev(Bor, 0);
    w.attest(&p, Att, loan, u(1_000), h).unwrap();
    assert_eq!(w.loan_state(&loan).attested_at, T0 + 3 * DAY + 7);
}

#[test]
fn req_17_evidence_mismatch_refused() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.requested(&p, Bor, 0, u(500));
    let h2 = w.ev(Bor, 99);
    assert_err(w.attest(&p, Att, loan, u(1_000), h2), 6013);
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Requested);
    let h = w.ev(Bor, 0);
    w.attest(&p, Att, loan, u(1_000), h).unwrap();
}

#[test]
fn req_18_second_attestation_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.attested(&p, Bor, 0, u(500), u(1_000));
    let h = w.ev(Bor, 0);
    assert_err(w.attest(&p, Att, loan, u(2_000), h), 6014);
    assert_eq!(w.loan_state(&loan).collateral_value, u(1_000));
    // also refused once drawn (attest only from Requested)
    for m in [MA, MC] {
        w.approve(&p, m, loan).unwrap();
    }
    w.draw(&p, Bor, loan).unwrap();
    assert_err(w.attest(&p, Att, loan, u(2_000), h), 6014);
    assert_eq!(w.loan_state(&loan).collateral_value, u(1_000));
}

#[test]
fn req_19_zero_collateral_refused() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.requested(&p, Bor, 0, u(500));
    let h = w.ev(Bor, 0);
    assert_err(w.attest(&p, Att, loan, 0, h), 6009);
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Requested);
    w.attest(&p, Att, loan, 1, h).unwrap();
    assert_eq!(w.loan_state(&loan).collateral_value, 1);
}

#[test]
fn req_51_self_attestation_refused() {
    let mut w = World::new();
    let p = w.p1();
    let own = w.requested(&p, Att, 0, u(500));
    let h = w.ev(Att, 0);
    assert_err(w.attest(&p, Att, own, u(1_000), h), 6015);
    assert_eq!(w.loan_state(&own).status, LoanStatus::Requested);
    // the attestor may attest someone else's loan
    let loan = w.requested(&p, Bor, 0, u(500));
    let hb = w.ev(Bor, 0);
    w.attest(&p, Att, loan, u(1_000), hb).unwrap();
}
