//! Rules (all use cases), one deterministic case each. docs/SPEC.md REQ-43, 44, 45, 46, 49, 59, 77, 78.
//! The random-sequence version of every rule is in fuzz.rs.
use crate::common::*;
use Who::*;

/// REQ-43: idle + outstanding == deposits + fees - withdrawals - written off.
fn check_43(w: &World, p: &PoolKeys, d: u64, fr: u64, wd: u64, x: u64) {
    let s = w.pool_state(p);
    assert_eq!(s.idle_usdc + s.total_outstanding, d + fr - wd - x, "REQ-43 accounting identity broken");
}

#[test]
fn req_43_accounting_identity() {
    let mut w = World::new();
    let p = w.p1();
    let (mut d, mut fr, mut wd, mut x) = (0u64, 0u64, 0u64, 0u64);
    check_43(&w, &p, d, fr, wd, x);
    w.deposit(&p, Inv, u(1_000)).unwrap();
    d += u(1_000);
    check_43(&w, &p, d, fr, wd, x);
    w.deposit(&p, Inv2, u(500)).unwrap();
    d += u(500);
    check_43(&w, &p, d, fr, wd, x);
    let a = w.drawn(&p, Bor, 0, u(500), u(1_000));
    check_43(&w, &p, d, fr, wd, x);
    w.repay(&p, Bor, a).unwrap();
    fr += w.loan_state(&a).fee;
    check_43(&w, &p, d, fr, wd, x);
    let before = w.usdc_of(Inv);
    w.withdraw(&p, Inv, u(200)).unwrap();
    wd += w.usdc_of(Inv) - before;
    check_43(&w, &p, d, fr, wd, x);
    w.donate(&p, u(50)); // not counted (REQ-59)
    check_43(&w, &p, d, fr, wd, x);
    w.written_off(&p, Bor2, 0, u(300), u(1_000));
    x += u(300);
    check_43(&w, &p, d, fr, wd, x);
}

/// REQ-44 helper: the share value did not fall since `last`; moves `last` forward.
fn assert_value_kept(w: &World, p: &PoolKeys, last: &mut (u64, u64)) {
    let now = (w.value(p), w.supply(p));
    assert!(price_not_lower(last.0, last.1, now.0, now.1), "REQ-44: share value fell");
    *last = now;
}

#[test]
fn req_44_share_value_never_drops_except_write_off() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let mut last = (w.value(&p), w.supply(&p));
    let a = w.approved(&p, Bor, 0, u(500), u(1_000));
    assert_value_kept(&w, &p, &mut last);
    w.draw(&p, Bor, a).unwrap();
    assert_value_kept(&w, &p, &mut last);
    w.repay(&p, Bor, a).unwrap();
    assert_value_kept(&w, &p, &mut last);
    w.deposit(&p, Inv2, u(333) + 7).unwrap();
    assert_value_kept(&w, &p, &mut last);
    w.withdraw(&p, Inv, u(123) + 1).unwrap();
    assert_value_kept(&w, &p, &mut last);
    w.donate(&p, u(77));
    assert_value_kept(&w, &p, &mut last);
    let b = w.drawn(&p, Bor, 1, u(600), u(1_000));
    assert_value_kept(&w, &p, &mut last);
    // the one exception: a write-off lowers the share value
    let due = w.loan_state(&b).due_at;
    w.set_time(due + 1);
    w.write_off(&p, Adm, b).unwrap();
    let now = (w.value(&p), w.supply(&p));
    assert!(!price_not_lower(last.0, last.1, now.0, now.1), "a write-off must lower the share value");
}

#[test]
fn req_45_pool_usdc_only_to_own_borrower_or_investor() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.approved(&p, Bor, 0, u(500), u(1_000));
    let vault = w.vault_bal(&p);
    // a stranger draws the borrower's loan
    assert!(w.draw(&p, X, loan).is_err());
    // the borrower draws to someone else's account
    let ix = w.ix_draw(w.key(Bor), p.pool, loan, p.usdc, p.vault, w.usdc_ata(X));
    assert!(w.send_ix(ix, Bor).is_err());
    // a stranger withdraws with the investor's shares
    let ix = w.ix_withdraw(w.key(X), p.pool, p.usdc, p.share_mint, p.vault, w.usdc_ata(X), w.share_ata(&p, Inv), u(100));
    assert!(w.send_ix(ix, X).is_err());
    // the investor withdraws to someone else's account
    let ix = w.ix_withdraw(w.key(Inv), p.pool, p.usdc, p.share_mint, p.vault, w.usdc_ata(X), w.share_ata(&p, Inv), u(100));
    assert!(w.send_ix(ix, Inv).is_err());
    assert_eq!(w.vault_bal(&p), vault, "no refused action may move pool USDC");
    // the two allowed exits, each matched exactly
    let bor = w.usdc_of(Bor);
    w.draw(&p, Bor, loan).unwrap();
    assert_eq!(vault - w.vault_bal(&p), w.usdc_of(Bor) - bor);
    let (vault, inv) = (w.vault_bal(&p), w.usdc_of(Inv));
    w.withdraw(&p, Inv, u(100)).unwrap();
    assert_eq!(vault - w.vault_bal(&p), w.usdc_of(Inv) - inv);
}

#[test]
fn req_46_no_payout_without_attestor() {
    let mut w = World::new();
    let p = w.p1();
    w.p2();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.requested(&p, Bor, 0, u(500));
    let h = w.ev(Bor, 0);
    for who in [X, Att2, MA, Adm, Bor] {
        assert!(w.attest(&p, who, loan, u(1_000), h).is_err(), "{who:?} must not attest");
    }
    for m in [MA, MC] {
        assert!(w.approve(&p, m, loan).is_err());
    }
    assert!(w.draw(&p, Bor, loan).is_err());
    let l = w.loan_state(&loan);
    assert_eq!(l.status, LoanStatus::Requested);
    assert_eq!(l.attested_at, 0);
    assert_eq!(w.vault_bal(&p), u(1_000));
    // only the pool's attestor unlocks the path to Drawn
    w.attest(&p, Att, loan, u(1_000), h).unwrap();
    for m in [MA, MC] {
        w.approve(&p, m, loan).unwrap();
    }
    w.draw(&p, Bor, loan).unwrap();
}

#[test]
fn req_49_wrong_mint_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let fake = w.fake_mint();
    let fake_vault = get_associated_token_address(&p.pool, &fake);
    let fata = |w: &World, who: Who| get_associated_token_address(&w.key(who), &fake);
    let snap = |w: &World| (w.data(&p.pool), w.vault_bal(&p), w.bal(&fata(w, Inv)), w.bal(&fata(w, Bor)));
    let before = snap(&w);

    // deposit of the fake token
    let ix = w.ix_deposit(w.key(Inv), p.pool, fake, p.share_mint, fake_vault, fata(&w, Inv), w.share_ata(&p, Inv), u(100));
    assert_err(w.send_ix(ix, Inv), 6011);
    // real mint named, but the fake token account as the source
    let ix = w.ix_deposit(w.key(Inv), p.pool, p.usdc, p.share_mint, p.vault, fata(&w, Inv), w.share_ata(&p, Inv), u(100));
    assert!(w.send_ix(ix, Inv).is_err());
    assert_eq!(snap(&w), before, "a refused fake-mint action changed state");
    // draw paid in the fake token
    let loan = w.approved(&p, Bor, 0, u(500), u(1_000));
    let before = snap(&w);
    let ix = w.ix_draw(w.key(Bor), p.pool, loan, fake, fake_vault, fata(&w, Bor));
    assert_err(w.send_ix(ix, Bor), 6011);
    assert_eq!(snap(&w), before, "a refused fake-mint action changed state");
    // repay in the fake token
    w.draw(&p, Bor, loan).unwrap();
    let before = snap(&w);
    let ix = w.ix_repay(w.key(Bor), p.pool, loan, fake, fake_vault, fata(&w, Bor));
    assert_err(w.send_ix(ix, Bor), 6011);
    // withdraw in the fake token
    let ix = w.ix_withdraw(w.key(Inv), p.pool, fake, p.share_mint, fake_vault, fata(&w, Inv), w.share_ata(&p, Inv), u(100));
    assert_err(w.send_ix(ix, Inv), 6011);
    assert_eq!(snap(&w), before, "a refused fake-mint action changed state");
}

#[test]
fn req_59_donation_not_counted() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let (v, s, idle) = (w.value(&p), w.supply(&p), w.pool_state(&p).idle_usdc);
    w.donate(&p, u(500));
    assert_eq!(w.vault_bal(&p), u(1_500));
    assert_eq!(w.value(&p), v);
    assert_eq!(w.supply(&p), s);
    assert_eq!(w.pool_state(&p).idle_usdc, idle);
    // the share price did not move: 100 USDC still buys 100 shares
    w.deposit(&p, Inv2, u(100)).unwrap();
    assert_eq!(w.shares_of(&p, Inv2), u(100));
    // and the first investor's 1,000 shares still pay 1,000, not a part of the donation
    let before = w.usdc_of(Inv);
    w.withdraw(&p, Inv, u(1_000)).unwrap();
    assert_eq!(w.usdc_of(Inv) - before, u(1_000));
}

#[test]
fn req_77_loan_of_other_pool_refused() {
    let mut w = World::new();
    let p1 = w.p1();
    let p2 = w.p2();
    w.deposit(&p1, Inv, u(1_000)).unwrap();
    w.deposit(&p2, Inv2, u(1_000)).unwrap();
    let p1_before = (w.data(&p1.pool), w.vault_bal(&p1));
    let l2 = w.requested(&p2, Bor, 0, u(500));
    let h = w.ev(Bor, 0);
    // attest a P2 loan through P1 (signed by P1's attestor)
    assert_err(w.attest(&p1, Att, l2, u(1_000), h), 6016);
    w.attest(&p2, Att2, l2, u(1_000), h).unwrap();
    // approve through P1 (signed by a P1 member)
    assert_err(w.approve(&p1, MA, l2), 6016);
    w.approve(&p2, MD, l2).unwrap();
    // draw through P1 (would be paid from P1's vault)
    assert_err(w.draw(&p1, Bor, l2), 6016);
    w.draw(&p2, Bor, l2).unwrap();
    // repay through P1
    assert_err(w.repay(&p1, Bor, l2), 6016);
    // write off through P1 (signed by P1's admin)
    let due = w.loan_state(&l2).due_at;
    w.set_time(due + 1);
    assert_err(w.write_off(&p1, Adm, l2), 6016);
    assert_eq!((w.data(&p1.pool), w.vault_bal(&p1)), p1_before, "P1 must be unchanged");
    assert_eq!(w.loan_state(&l2).status, LoanStatus::Drawn);
    assert_eq!(w.loan_state(&l2).pool, p2.pool);
    // the other direction: a P1 loan through P2
    let l1 = w.requested(&p1, Bor2, 0, u(100));
    let h1 = w.ev(Bor2, 0);
    assert_err(w.attest(&p2, Att2, l1, u(1_000), h1), 6016);
    assert_eq!(w.loan_state(&l1).status, LoanStatus::Requested);
}

#[test]
fn req_78_idle_never_exceeds_vault() {
    let mut w = World::new();
    let p = w.p1();
    let check = |w: &World| assert!(w.pool_state(&p).idle_usdc <= w.vault_bal(&p), "REQ-78 broken");
    check(&w);
    w.deposit(&p, Inv, u(1_000)).unwrap();
    check(&w);
    w.donate(&p, u(10));
    check(&w);
    let a = w.drawn(&p, Bor, 0, u(500), u(1_000));
    check(&w);
    w.repay(&p, Bor, a).unwrap();
    check(&w);
    w.withdraw(&p, Inv, u(300)).unwrap();
    check(&w);
    w.written_off(&p, Bor, 1, u(400), u(1_000));
    check(&w);
}
