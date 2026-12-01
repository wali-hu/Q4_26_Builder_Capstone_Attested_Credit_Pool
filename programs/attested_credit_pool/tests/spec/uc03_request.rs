//! UC-03 Request a loan (IX-03 request_loan). docs/SPEC.md REQ-13, 14, 60, 61, 62.
use crate::common::*;
use Who::*;

#[test]
fn req_60_any_wallet_can_request() {
    let mut w = World::new();
    let p = w.p1();
    let h = w.ev(X, 0);
    w.request(&p, X, 0, u(500), h).unwrap();
    let loan = w.loan_pda(&p, X, 0);
    assert!(w.exists(&loan));
    assert_eq!(w.loan_state(&loan).borrower, w.key(X));
}

#[test]
fn req_13_request_recorded_requested() {
    let mut w = World::new();
    let p = w.p1();
    let h = w.ev(Bor, 0);
    w.request(&p, Bor, 0, u(500), h).unwrap();
    let loan = w.loan_pda(&p, Bor, 0);
    let l = w.loan_state(&loan);
    assert_eq!(l.pool, p.pool);
    assert_eq!(l.borrower, w.key(Bor));
    assert_eq!(l.nonce, 0);
    assert_eq!(l.amount, u(500));
    assert_eq!(l.evidence_hash, h);
    assert_eq!(l.status, LoanStatus::Requested);
    assert_eq!(l.collateral_value, 0);
    assert_eq!(l.approvals, 0);
    assert_eq!(l.approval_count, 0);
    assert_eq!(l.fee, 0);
    let e = w.evidence_state(&w.evidence_pda(&p, &h));
    assert_eq!(e.pool, p.pool);
    assert_eq!(e.loan, loan);
}

#[test]
fn req_62_request_time_recorded() {
    let mut w = World::new();
    let p = w.p1();
    w.set_time(T0 + 12_345);
    let loan = w.requested(&p, Bor, 0, u(500));
    assert_eq!(w.loan_state(&loan).requested_at, T0 + 12_345);
}

#[test]
fn req_14_zero_request_refused() {
    let mut w = World::new();
    let p = w.p1();
    let h = w.ev(Bor, 0);
    assert_err(w.request(&p, Bor, 0, 0, h), 6009);
    assert!(!w.exists(&w.loan_pda(&p, Bor, 0)));
    assert!(!w.exists(&w.evidence_pda(&p, &h)));
    w.request(&p, Bor, 0, 1, h).unwrap();
    assert_eq!(w.loan_state(&w.loan_pda(&p, Bor, 0)).amount, 1);
}

#[test]
fn req_61_reused_evidence_hash_refused() {
    let mut w = World::new();
    let p1 = w.p1();
    let p2 = w.p2();
    let h = w.ev(Bor, 0);
    w.request(&p1, Bor, 0, u(500), h).unwrap();
    // another borrower, same hash, same pool
    assert_err(w.request(&p1, Bor2, 0, u(500), h), 0); // System AccountAlreadyInUse (F4)
    assert!(!w.exists(&w.loan_pda(&p1, Bor2, 0)));
    // same borrower, new nonce, same hash
    assert_err(w.request(&p1, Bor, 1, u(500), h), 0);
    assert!(!w.exists(&w.loan_pda(&p1, Bor, 1)));
    // same hash in another pool: fine
    w.request(&p2, Bor2, 0, u(500), h).unwrap();
    // another hash in the same pool: fine
    let h2 = w.ev(Bor2, 7);
    w.request(&p1, Bor2, 0, u(500), h2).unwrap();
}
