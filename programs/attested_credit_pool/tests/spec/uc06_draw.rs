//! UC-06 Draw a loan (IX-06 draw_loan). docs/SPEC.md REQ-25 to 32, 48, 64 to 68.
use crate::common::*;
use Who::*;

/// P1 with 1,000 USDC deposited and Bor's 500 loan (collateral 1,000) approved by MA and MC.
fn setup() -> (World, PoolKeys, Pubkey) {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.approved(&p, Bor, 0, u(500), u(1_000));
    (w, p, loan)
}

#[test]
fn req_25_non_borrower_draw_refused() {
    let (mut w, p, loan) = setup();
    let (vault, x_bal) = (w.vault_bal(&p), w.usdc_of(X));
    assert_err(w.draw(&p, X, loan), 6022);
    assert_eq!(w.vault_bal(&p), vault);
    assert_eq!(w.usdc_of(X), x_bal);
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Attested);
    w.draw(&p, Bor, loan).unwrap();
}

#[test]
fn req_26_draw_transfers_amount() {
    let (mut w, p, loan) = setup();
    let bor_before = w.usdc_of(Bor);
    w.draw(&p, Bor, loan).unwrap();
    assert_eq!(w.usdc_of(Bor) - bor_before, u(500));
    assert_eq!(w.vault_bal(&p), u(500));
    assert_eq!(w.pool_state(&p).idle_usdc, u(500));
}

#[test]
fn req_27_draw_adds_outstanding() {
    let (mut w, p, loan) = setup();
    assert_eq!(w.pool_state(&p).total_outstanding, 0);
    w.draw(&p, Bor, loan).unwrap();
    assert_eq!(w.pool_state(&p).total_outstanding, u(500));
    assert_eq!(w.value(&p), u(1_000));
}

#[test]
fn req_28_fee_fixed_rounded_up() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(2_000)).unwrap();
    let a = w.approved(&p, Bor, 0, u(500), u(1_000));
    assert_eq!(w.loan_state(&a).fee, 0, "fee is fixed at draw, not before");
    w.draw(&p, Bor, a).unwrap();
    assert_eq!(w.loan_state(&a).fee, u(10));
    // 500.000001 USDC * 200 / 10,000 = 10.00000002 -> rounded up to 10.000001
    let b = w.drawn(&p, Bor, 1, u(500) + 1, u(1_000));
    assert_eq!(w.loan_state(&b).fee, u(10) + 1);
}

#[test]
fn req_64_draw_sets_drawn() {
    let (mut w, p, loan) = setup();
    w.draw(&p, Bor, loan).unwrap();
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Drawn);
}

#[test]
fn req_65_draw_time_recorded() {
    let (mut w, p, loan) = setup();
    w.set_time(T0 + 2 * DAY + 11);
    w.draw(&p, Bor, loan).unwrap();
    assert_eq!(w.loan_state(&loan).drawn_at, T0 + 2 * DAY + 11);
}

#[test]
fn req_66_due_date_set() {
    let (mut w, p, loan) = setup();
    w.set_time(T0 + 5 * DAY);
    w.draw(&p, Bor, loan).unwrap();
    assert_eq!(w.loan_state(&loan).due_at, T0 + 5 * DAY + 90 * DAY);
}

#[test]
fn req_29_not_enough_approvals_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.attested(&p, Bor, 0, u(500), u(1_000));
    w.approve(&p, MA, loan).unwrap();
    let vault = w.vault_bal(&p);
    assert_err(w.draw(&p, Bor, loan), 6023);
    assert_eq!(w.vault_bal(&p), vault);
    w.approve(&p, MC, loan).unwrap();
    w.draw(&p, Bor, loan).unwrap();
}

#[test]
fn req_30_ltv_exceeded_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    // collateral 1,000 at 6,000 bps allows exactly 600
    let over = w.approved(&p, Bor, 0, u(600) + 1, u(1_000));
    assert_err(w.draw(&p, Bor, over), 6024);
    assert_eq!(w.vault_bal(&p), u(1_000));
    let at_limit = w.approved(&p, Bor, 1, u(600), u(1_000));
    w.draw(&p, Bor, at_limit).unwrap();
}

#[test]
fn req_31_insufficient_liquidity_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(400)).unwrap();
    let loan = w.approved(&p, Bor, 0, u(500), u(1_000));
    assert_err(w.draw(&p, Bor, loan), 6025);
    // a direct donation does not count as idle liquidity (REQ-59)
    w.donate(&p, u(100));
    assert_eq!(w.vault_bal(&p), u(500));
    assert_err(w.draw(&p, Bor, loan), 6025);
    w.deposit(&p, Inv, u(100)).unwrap();
    w.draw(&p, Bor, loan).unwrap();
}

#[test]
fn req_32_double_draw_refused() {
    let (mut w, p, loan) = setup();
    w.draw(&p, Bor, loan).unwrap();
    let (vault, bor) = (w.vault_bal(&p), w.usdc_of(Bor));
    assert_err(w.draw(&p, Bor, loan), 6020);
    assert_eq!(w.vault_bal(&p), vault);
    assert_eq!(w.usdc_of(Bor), bor);
    assert_eq!(w.pool_state(&p).total_outstanding, u(500));
}

#[test]
fn req_48_draw_unattested_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.requested(&p, Bor, 0, u(500));
    assert_err(w.draw(&p, Bor, loan), 6019);
    assert_eq!(w.vault_bal(&p), u(1_000));
    let h = w.ev(Bor, 0);
    w.attest(&p, Att, loan, u(1_000), h).unwrap();
    for m in [MA, MC] {
        w.approve(&p, m, loan).unwrap();
    }
    w.draw(&p, Bor, loan).unwrap();
}

#[test]
fn req_67_stale_attestation_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let old = w.approved(&p, Bor, 0, u(500), u(1_000)); // attested at T0
    w.set_time(T0 + DAY);
    let fresh = w.approved(&p, Bor, 1, u(500), u(1_000)); // attested at T0 + 1 day
    w.set_time(T0 + 31 * DAY);
    // old: 31 days > 30 days
    assert_err(w.draw(&p, Bor, old), 6026);
    assert_eq!(w.vault_bal(&p), u(1_000));
    // fresh: exactly 30 days, still allowed (F3)
    w.draw(&p, Bor, fresh).unwrap();
}

#[test]
fn req_68_draw_repaid_refused() {
    let (mut w, p, loan) = setup();
    w.draw(&p, Bor, loan).unwrap();
    w.repay(&p, Bor, loan).unwrap();
    let (vault, bor) = (w.vault_bal(&p), w.usdc_of(Bor));
    assert_err(w.draw(&p, Bor, loan), 6020);
    assert_eq!(w.vault_bal(&p), vault);
    assert_eq!(w.usdc_of(Bor), bor);
}
