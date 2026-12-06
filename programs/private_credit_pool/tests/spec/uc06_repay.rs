//! UC-06 Repay a loan (IX-107) and the v1 carry-over write-off (IX-108).
use crate::common::*;

fn drawn_pool(w: &mut World) -> (PoolRef, DrawArgs) {
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, u(10_000));
    let a = w.drawn(&p, &DrawSpec::default());
    (p, a)
}

#[test]
fn req_134_any_wallet_repays_at_least_principal() {
    let mut w = World::new();
    let (p, a) = drawn_pool(&mut w);
    w.fund(Who::A2, 1_000_000_000, u(10_000)); // a fresh wallet
    assert_err(w.repay(&p, &a.loan_commitment, Who::A2, u(6_000) - 1), 6021);
    let (v0, s0) = (w.value(&p), w.pool_state(&p).total_shares);
    let vault0 = w.vault_bal(&p);
    let idle0 = w.pool_state(&p).idle_usdc;
    let now = w.now();
    w.repay(&p, &a.loan_commitment, Who::A2, u(6_300)).expect("a fresh wallet repays");
    assert_eq!(w.vault_bal(&p), vault0 + u(6_300));
    let s = w.pool_state(&p);
    assert_eq!(s.idle_usdc, idle0 + u(6_300));
    assert_eq!(s.total_outstanding, 0);
    let l = w.loan_state(&p.key, &a.loan_commitment);
    assert_eq!((l.status, l.repaid_amount, l.closed_at), (LoanStatus::Repaid, u(6_300), now));
    assert_eq!(w.value(&p), v0 + u(300), "share value rises by 300 / S");
    assert_eq!(s.total_shares, s0);
}

#[test]
fn req_135_only_drawn_loan_repaid() {
    let mut w = World::new();
    let (p, a) = drawn_pool(&mut w);
    let due = w.loan_state(&p.key, &a.loan_commitment).due_at;
    w.set_time(due + 10 * DAY);
    w.repay(&p, &a.loan_commitment, Who::Inv2, u(6_000)).expect("late repay, not written off");
    assert_err(w.repay(&p, &a.loan_commitment, Who::Inv2, u(6_000)), 6020);

    let mut w2 = World::new();
    let (p2, b) = drawn_pool(&mut w2);
    let due = w2.loan_state(&p2.key, &b.loan_commitment).due_at;
    w2.set_time(due + 1);
    w2.write_off(&p2, &b.loan_commitment, Who::Adm).unwrap();
    assert_err(w2.repay(&p2, &b.loan_commitment, Who::Inv2, u(6_000)), 6020);
}

#[test]
fn req_136_loan_of_other_pool_refused() {
    let mut w = World::new();
    let (p, a) = drawn_pool(&mut w);
    let mut q2 = w.q2();
    w.deposited(&mut q2, Who::Inv, u(10_000));
    let b = w.drawn(&q2, &DrawSpec { salt: 2, recipient: Who::A2, ..Default::default() });
    let ix = w.ix_repay(&p.key, w.loan_pda(&q2.key, &b.loan_commitment), Who::Inv2, u(6_000));
    assert_err(w.send_ix(ix, Who::Inv2), 6026);
    let ix = w.ix_write_off(&p.key, w.loan_pda(&q2.key, &b.loan_commitment), Who::Adm);
    assert_err(w.send_ix(ix, Who::Adm), 6026);
    w.repay(&p, &a.loan_commitment, Who::Inv2, u(6_000)).expect("own loan");
}

#[test]
fn req_137_admin_writes_off_overdue_loan() {
    let mut w = World::new();
    let (p, a) = drawn_pool(&mut w);
    let due = w.loan_state(&p.key, &a.loan_commitment).due_at;
    w.set_time(due);
    assert_err(w.write_off(&p, &a.loan_commitment, Who::Adm), 6022);
    w.set_time(due + 1);
    assert_err(w.write_off(&p, &a.loan_commitment, Who::X), 6007);
    w.write_off(&p, &a.loan_commitment, Who::Adm).expect("due + 1");
    let s = w.pool_state(&p);
    assert_eq!(s.total_outstanding, 0);
    assert_eq!(s.idle_usdc, u(4_000));
    let l = w.loan_state(&p.key, &a.loan_commitment);
    assert_eq!((l.status, l.closed_at), (LoanStatus::WrittenOff, due + 1));

    let mut w2 = World::new();
    let (p2, b) = drawn_pool(&mut w2);
    w2.repay(&p2, &b.loan_commitment, Who::Inv2, u(6_000)).unwrap();
    let due = w2.loan_state(&p2.key, &b.loan_commitment).due_at;
    w2.set_time(due + 1);
    assert_err(w2.write_off(&p2, &b.loan_commitment, Who::Adm), 6020);
}
