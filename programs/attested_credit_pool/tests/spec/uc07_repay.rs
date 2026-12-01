//! UC-07 Repay a loan (IX-07 repay_loan). docs/SPEC.md REQ-33 to 37, 69, 70, 79.
use crate::common::*;
use Who::*;

/// P1 with 1,000 USDC deposited and Bor's 500 loan drawn (fee 10).
fn setup() -> (World, PoolKeys, Pubkey) {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.drawn(&p, Bor, 0, u(500), u(1_000));
    (w, p, loan)
}

#[test]
fn req_33_non_borrower_repay_refused() {
    let (mut w, p, loan) = setup();
    let (vault, x_bal) = (w.vault_bal(&p), w.usdc_of(X));
    assert_err(w.repay(&p, X, loan), 6022);
    assert_eq!(w.vault_bal(&p), vault);
    assert_eq!(w.usdc_of(X), x_bal);
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Drawn);
    w.repay(&p, Bor, loan).unwrap();
}

#[test]
fn req_34_repay_transfers_amount_plus_fee() {
    let (mut w, p, loan) = setup();
    let (bor, vault, idle) = (w.usdc_of(Bor), w.vault_bal(&p), w.pool_state(&p).idle_usdc);
    w.repay(&p, Bor, loan).unwrap();
    assert_eq!(bor - w.usdc_of(Bor), u(510));
    assert_eq!(w.vault_bal(&p) - vault, u(510));
    assert_eq!(w.pool_state(&p).idle_usdc - idle, u(510));
}

#[test]
fn req_35_repay_reduces_outstanding() {
    let (mut w, p, loan) = setup();
    assert_eq!(w.pool_state(&p).total_outstanding, u(500));
    w.repay(&p, Bor, loan).unwrap();
    assert_eq!(w.pool_state(&p).total_outstanding, 0);
    assert_eq!(w.value(&p), u(1_010));
}

#[test]
fn req_69_repay_sets_repaid() {
    let (mut w, p, loan) = setup();
    w.repay(&p, Bor, loan).unwrap();
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Repaid);
}

#[test]
fn req_70_repay_time_recorded() {
    let (mut w, p, loan) = setup();
    w.set_time(T0 + 40 * DAY + 9);
    w.repay(&p, Bor, loan).unwrap();
    assert_eq!(w.loan_state(&loan).closed_at, T0 + 40 * DAY + 9);
}

#[test]
fn req_36_repay_undrawn_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let requested = w.requested(&p, Bor, 0, u(500));
    assert_err(w.repay(&p, Bor, requested), 6027);
    let attested = w.approved(&p, Bor, 1, u(500), u(1_000));
    let bor = w.usdc_of(Bor);
    assert_err(w.repay(&p, Bor, attested), 6027);
    assert_eq!(w.usdc_of(Bor), bor);
    w.draw(&p, Bor, attested).unwrap();
    w.repay(&p, Bor, attested).unwrap();
}

#[test]
fn req_37_double_repay_refused() {
    let (mut w, p, loan) = setup();
    w.repay(&p, Bor, loan).unwrap();
    let (vault, bor) = (w.vault_bal(&p), w.usdc_of(Bor));
    assert_err(w.repay(&p, Bor, loan), 6020);
    assert_eq!(w.vault_bal(&p), vault);
    assert_eq!(w.usdc_of(Bor), bor);
}

#[test]
fn req_79_repay_written_off_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(2_000)).unwrap();
    let late = w.drawn(&p, Bor, 1, u(500), u(1_000));
    let gone = w.written_off(&p, Bor, 0, u(500), u(1_000)); // clock now past both due dates
    let (vault, bor) = (w.vault_bal(&p), w.usdc_of(Bor));
    assert_err(w.repay(&p, Bor, gone), 6020);
    assert_eq!(w.vault_bal(&p), vault);
    assert_eq!(w.usdc_of(Bor), bor);
    // a late loan that was not written off can still be repaid (F3 side effect)
    w.repay(&p, Bor, late).unwrap();
    assert_eq!(w.loan_state(&late).status, LoanStatus::Repaid);
}
