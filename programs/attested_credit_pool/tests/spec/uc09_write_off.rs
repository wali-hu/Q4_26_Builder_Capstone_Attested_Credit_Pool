//! UC-09 Write off a loan (IX-09 write_off_loan). docs/SPEC.md REQ-72 to 76.
use crate::common::*;
use Who::*;

/// P1 with 1,000 USDC deposited and Bor's 500 loan drawn at T0 (due T0 + 90 days).
fn setup() -> (World, PoolKeys, Pubkey) {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.drawn(&p, Bor, 0, u(500), u(1_000));
    (w, p, loan)
}

#[test]
fn req_72_non_admin_write_off_refused() {
    let (mut w, p, loan) = setup();
    let due = w.loan_state(&loan).due_at;
    w.set_time(due + 1);
    assert_err(w.write_off(&p, X, loan), 6030);
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Drawn);
    assert_eq!(w.pool_state(&p).total_outstanding, u(500));
    w.write_off(&p, Adm, loan).unwrap();
}

#[test]
fn req_73_write_off_reduces_outstanding() {
    let (mut w, p, loan) = setup();
    assert_eq!(w.value(&p), u(1_000));
    let due = w.loan_state(&loan).due_at;
    w.set_time(due + 1);
    w.write_off(&p, Adm, loan).unwrap();
    assert_eq!(w.pool_state(&p).total_outstanding, 0);
    assert_eq!(w.value(&p), u(500));
    assert_eq!(w.pool_state(&p).idle_usdc, u(500));
}

#[test]
fn req_74_write_off_sets_status() {
    let (mut w, p, loan) = setup();
    let due = w.loan_state(&loan).due_at;
    w.set_time(due + 1);
    w.write_off(&p, Adm, loan).unwrap();
    let l = w.loan_state(&loan);
    assert_eq!(l.status, LoanStatus::WrittenOff);
    assert_eq!(l.closed_at, due + 1);
}

#[test]
fn req_75_write_off_before_due_refused() {
    let (mut w, p, loan) = setup();
    let d = w.loan_state(&loan).due_at;
    assert_eq!(d, T0 + 90 * DAY);
    w.set_time(d - 1);
    assert_err(w.write_off(&p, Adm, loan), 6031);
    w.set_time(d); // F3: the due second still belongs to the borrower
    assert_err(w.write_off(&p, Adm, loan), 6031);
    assert_eq!(w.loan_state(&loan).status, LoanStatus::Drawn);
    w.set_time(d + 1);
    w.write_off(&p, Adm, loan).unwrap();
}

#[test]
fn req_76_write_off_not_drawn_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(2_000)).unwrap();
    let requested = w.requested(&p, Bor, 0, u(100));
    let attested = w.attested(&p, Bor, 1, u(100), u(1_000));
    let repaid = w.repaid(&p, Bor, 2, u(500), u(1_000));
    let drawn = w.drawn(&p, Bor, 3, u(500), u(1_000));
    w.set_time(T0 + 200 * DAY); // past every due date
    for loan in [requested, attested, repaid] {
        let before = w.data(&loan);
        assert_err(w.write_off(&p, Adm, loan), 6027);
        assert_eq!(w.data(&loan), before);
    }
    w.write_off(&p, Adm, drawn).unwrap();
    // a written-off loan cannot be written off again
    let pool_before = w.data(&p.pool);
    assert_err(w.write_off(&p, Adm, drawn), 6027);
    assert_eq!(w.data(&p.pool), pool_before);
}
