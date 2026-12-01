//! UC-05 Approve a loan (IX-05 approve_loan). docs/SPEC.md REQ-20 to 24, 50, 63.
use crate::common::*;
use Who::*;

#[test]
fn req_20_non_member_refused() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.attested(&p, Bor, 0, u(500), u(1_000));
    assert_err(w.approve(&p, X, loan), 6017);
    assert_eq!(w.loan_state(&loan).approval_count, 0);
    w.approve(&p, MA, loan).unwrap();
}

#[test]
fn req_21_approval_increments() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.attested(&p, Bor, 0, u(500), u(1_000));
    w.approve(&p, MA, loan).unwrap();
    let l = w.loan_state(&loan);
    assert_eq!(l.approval_count, 1);
    assert_eq!(l.approvals, 0b001);
    w.approve(&p, MB, loan).unwrap();
    let l = w.loan_state(&loan);
    assert_eq!(l.approval_count, 2);
    assert_eq!(l.approvals, 0b011);
    assert_eq!(l.status, LoanStatus::Attested);
}

#[test]
fn req_22_double_approval_refused() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.attested(&p, Bor, 0, u(500), u(1_000));
    w.approve(&p, MA, loan).unwrap();
    assert_err(w.approve(&p, MA, loan), 6018);
    assert_eq!(w.loan_state(&loan).approval_count, 1);
    w.approve(&p, MB, loan).unwrap();
    assert_eq!(w.loan_state(&loan).approval_count, 2);
}

#[test]
fn req_23_approve_unattested_refused() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.requested(&p, Bor, 0, u(500));
    assert_err(w.approve(&p, MA, loan), 6019);
    assert_eq!(w.loan_state(&loan).approval_count, 0);
    let h = w.ev(Bor, 0);
    w.attest(&p, Att, loan, u(1_000), h).unwrap();
    w.approve(&p, MA, loan).unwrap();
}

#[test]
fn req_24_approve_drawn_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.drawn(&p, Bor, 0, u(500), u(1_000)); // approved by MA and MC
    let before = w.data(&loan);
    assert_err(w.approve(&p, MB, loan), 6020);
    assert_eq!(w.data(&loan), before);
}

#[test]
fn req_63_approve_repaid_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.repaid(&p, Bor, 0, u(500), u(1_000));
    let before = w.data(&loan);
    assert_err(w.approve(&p, MB, loan), 6020);
    assert_eq!(w.data(&loan), before);
}

#[test]
fn req_50_self_approval_refused() {
    let mut w = World::new();
    let p = w.p1();
    let loan = w.attested(&p, MA, 0, u(500), u(1_000)); // committee member A is the borrower
    assert_err(w.approve(&p, MA, loan), 6021);
    assert_eq!(w.loan_state(&loan).approval_count, 0);
    w.approve(&p, MB, loan).unwrap();
}
