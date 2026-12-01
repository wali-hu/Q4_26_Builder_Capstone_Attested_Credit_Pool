//! UC-02 Deposit (IX-02 deposit). docs/SPEC.md REQ-10, 11, 12, 58, 80.
use crate::common::*;
use Who::*;

#[test]
fn req_10_first_deposit_one_to_one() {
    let mut w = World::new();
    let p = w.p1();
    let before = w.usdc_of(Inv);
    w.deposit(&p, Inv, u(1_000)).unwrap();
    assert_eq!(w.shares_of(&p, Inv), u(1_000));
    assert_eq!(w.supply(&p), u(1_000));
    assert_eq!(w.value(&p), u(1_000));
    assert_eq!(w.pool_state(&p).idle_usdc, u(1_000));
    assert_eq!(w.vault_bal(&p), u(1_000));
    assert_eq!(before - w.usdc_of(Inv), u(1_000));
}

#[test]
fn req_11_later_deposit_pro_rata_floor() {
    let mut w = World::new();
    // F9: V = 1,100 with S = 1,000 through a real repayment (fee 1,000 bps on a 1,000 loan)
    let p = w.pool_with(|s| s.fee_bps = 1_000);
    w.deposit(&p, Inv, u(1_000)).unwrap();
    w.repaid(&p, Bor, 0, u(1_000), u(2_000));
    assert_eq!(w.value(&p), u(1_100));
    assert_eq!(w.supply(&p), u(1_000));
    w.deposit(&p, Inv2, u(110)).unwrap();
    assert_eq!(w.shares_of(&p, Inv2), u(100));
    // now S = 1,100, V = 1,210: (110 USDC + 1) * 1,100 / 1,210 = 100.000000909 shares -> floor
    w.deposit(&p, Inv, u(110) + 1).unwrap();
    assert_eq!(w.shares_of(&p, Inv), u(1_000) + u(100));
}

#[test]
fn req_12_zero_deposit_refused() {
    let mut w = World::new();
    let p = w.p1();
    let before = w.usdc_of(Inv);
    assert_err(w.deposit(&p, Inv, 0), 6009);
    assert_eq!(w.usdc_of(Inv), before);
    assert_eq!(w.vault_bal(&p), 0);
    assert_eq!(w.supply(&p), 0);
    w.deposit(&p, Inv, 1).unwrap();
    assert_eq!(w.shares_of(&p, Inv), 1);
}

#[test]
fn req_58_zero_share_deposit_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    w.repaid(&p, Bor, 0, u(500), u(1_000)); // fee 10 -> V = 1,010
    assert_eq!(w.value(&p), u(1_010));
    let (usdc_before, vault_before, supply_before) = (w.usdc_of(Inv2), w.vault_bal(&p), w.supply(&p));
    // 1 * 1,000,000,000 / 1,010,000,000 = 0 shares
    assert_err(w.deposit(&p, Inv2, 1), 6010);
    assert_eq!(w.usdc_of(Inv2), usdc_before);
    assert_eq!(w.vault_bal(&p), vault_before);
    assert_eq!(w.supply(&p), supply_before);
    // 2 base units -> 1 share
    w.deposit(&p, Inv2, 2).unwrap();
    assert_eq!(w.shares_of(&p, Inv2), 1);
}

#[test]
fn req_80_deposit_into_zero_value_pool_refused() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    w.written_off(&p, Bor, 0, u(1_000), u(2_000));
    assert_eq!(w.value(&p), 0);
    assert_eq!(w.supply(&p), u(1_000));
    let (usdc_before, vault_before) = (w.usdc_of(Inv2), w.vault_bal(&p));
    assert_err(w.deposit(&p, Inv2, u(100)), 6033);
    assert_eq!(w.usdc_of(Inv2), usdc_before);
    assert_eq!(w.vault_bal(&p), vault_before);
    assert_eq!(w.supply(&p), u(1_000));
}
