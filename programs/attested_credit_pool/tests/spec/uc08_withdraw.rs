//! UC-08 Withdraw (IX-08 withdraw). docs/SPEC.md REQ-38 to 42, 71.
use crate::common::*;
use Who::*;

#[test]
fn req_38_withdraw_pays_pro_rata_floor() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    w.repaid(&p, Bor, 0, u(500), u(1_000)); // V = 1,010, all idle
    let start = w.usdc_of(Inv);
    // 3 * 1,010,000,000 / 1,000,000,000 = 3.03 -> 3 (rounded down)
    w.withdraw(&p, Inv, 3).unwrap();
    assert_eq!(w.usdc_of(Inv) - start, 3);
    // the rest: (10^9 - 3) * (1,010,000,000 - 3) / (10^9 - 3) = 1,009,999,997
    w.withdraw(&p, Inv, u(1_000) - 3).unwrap();
    assert_eq!(w.usdc_of(Inv) - start, u(1_010));
    assert_eq!(w.supply(&p), 0);
    assert_eq!(w.value(&p), 0);
}

#[test]
fn req_39_withdraw_burns_shares() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    w.withdraw(&p, Inv, u(400)).unwrap();
    assert_eq!(w.supply(&p), u(600));
    assert_eq!(w.shares_of(&p, Inv), u(600));
}

#[test]
fn req_40_withdraw_insufficient_liquidity_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    w.drawn(&p, Bor, 0, u(500), u(1_000)); // idle 500, V 1,000
    let usdc = w.usdc_of(Inv);
    assert_err(w.withdraw(&p, Inv, u(600)), 6025);
    assert_eq!(w.usdc_of(Inv), usdc);
    assert_eq!(w.shares_of(&p, Inv), u(1_000));
    w.withdraw(&p, Inv, u(500)).unwrap();
    assert_eq!(w.usdc_of(Inv) - usdc, u(500));
}

#[test]
fn req_41_withdraw_more_than_held_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(100)).unwrap();
    w.deposit(&p, Inv2, u(900)).unwrap(); // the pool has enough for 101
    assert_err(w.withdraw(&p, Inv, u(101)), 6028);
    assert_eq!(w.shares_of(&p, Inv), u(100));
    w.withdraw(&p, Inv, u(100)).unwrap();
    assert_eq!(w.shares_of(&p, Inv), 0);
}

#[test]
fn req_42_withdraw_zero_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(100)).unwrap();
    assert_err(w.withdraw(&p, Inv, 0), 6009);
    let usdc = w.usdc_of(Inv);
    w.withdraw(&p, Inv, 1).unwrap();
    assert_eq!(w.usdc_of(Inv) - usdc, 1);
}

#[test]
fn req_71_zero_payout_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    w.written_off(&p, Bor, 0, u(600), u(1_000)); // V = 400, S = 1,000
    assert_eq!(w.value(&p), u(400));
    // 1 * 400,000,000 / 1,000,000,000 = 0
    let usdc = w.usdc_of(Inv);
    assert_err(w.withdraw(&p, Inv, 1), 6029);
    assert_eq!(w.shares_of(&p, Inv), u(1_000), "share must not be burned");
    assert_eq!(w.usdc_of(Inv), usdc);
    // 3 * 400,000,000 / 1,000,000,000 = 1.2 -> 1
    w.withdraw(&p, Inv, 3).unwrap();
    assert_eq!(w.usdc_of(Inv) - usdc, 1);
}
