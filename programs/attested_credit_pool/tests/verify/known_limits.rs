//! Known limitations of v1, proven as they are (not fixed). Each test documents one entry of the
//! README section "Known limitations"; if a later version fixes the limitation, the test must be
//! turned around into a refusal test, not deleted.
use crate::common::*;
use Who::*;

/// B1 / RT-17: a loan's fee enters the pool value only when the loan is repaid, so a deposit made
/// just before the repayment takes most of a fee it carried no risk for.
/// Numbers from the review: V 1,000, S 1,000, one drawn loan with fee 10, a deposit of 100,000
/// right before the repayment, withdrawn right after.
#[test]
fn known_limitation_fee_sniping() {
    let mut w = World::new();
    let p = w.pool_with(|s| s.fee_bps = 100); // 1% of a 1,000 loan = fee 10
    let honest_start = w.usdc_of(Inv);
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.drawn(&p, Bor, 0, u(1_000), u(2_000));
    assert_eq!(w.loan_state(&loan).fee, u(10));
    assert_eq!((w.value(&p), w.supply(&p)), (u(1_000), u(1_000)));

    // The sniper deposits just before the repayment: 1:1, because V = S.
    let sniper_start = w.usdc_of(Inv2);
    w.deposit(&p, Inv2, u(100_000)).unwrap();
    assert_eq!(w.shares_of(&p, Inv2), u(100_000));

    // Repayment: V grows by the fee, 101,000 -> 101,010, spread over all 101,000 shares.
    w.repay(&p, Bor, loan).unwrap();
    assert_eq!((w.value(&p), w.supply(&p)), (u(101_010), u(101_000)));

    // The sniper leaves at once: floor(100,000 * 101,010 / 101,000) = 100,009.900990 USDC.
    w.withdraw(&p, Inv2, u(100_000)).unwrap();
    let sniper_gain = w.usdc_of(Inv2) - sniper_start;
    assert_eq!(sniper_gain, 9_900_990); // 9.900990 of the 10 USDC fee

    // The investor who funded the loan for its whole term gets what is left.
    w.withdraw(&p, Inv, u(1_000)).unwrap();
    let honest_gain = w.usdc_of(Inv) - honest_start;
    assert_eq!(honest_gain, 99_010); // 0.099010 USDC

    // Nothing is lost or created: the two gains are exactly the fee, the pool is empty again.
    assert_eq!(sniper_gain + honest_gain, u(10));
    assert_eq!((w.value(&p), w.supply(&p), w.vault_bal(&p)), (0, 0, 0));
}

/// B4: after a near-total write-off, V is tiny while S stays large, so shares = amount * S / V
/// no longer fits in u64 for a normal deposit: refused with MathOverflow, nothing moves. Small
/// deposits still work and are priced fairly. Here V = 1 unit, S = 1,000.000001 shares. Two caps:
/// our u128 math refuses above floor(u64::MAX / S) = 18,446.744055 USDC (6032), and the Token
/// program's MintTo refuses when the new supply S + shares passes u64::MAX (Token error 14,
/// Overflow), which already hits at 18,446.744055. Largest deposit that works: 18,446.744054 USDC.
#[test]
fn known_limitation_deposit_overflow_after_write_off() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000) + 1).unwrap();
    w.written_off(&p, Bor, 0, u(1_000), u(2_000));
    assert_eq!((w.value(&p), w.supply(&p)), (1, u(1_000) + 1));

    let before = (w.data(&p.pool), w.vault_bal(&p), w.usdc_of(Inv2));
    assert_err(w.deposit(&p, Inv2, u(100_000)), 6032);
    assert_err(w.deposit(&p, Inv2, 18_446_744_056), 6032);
    assert_err(w.deposit(&p, Inv2, 18_446_744_055), 14); // Token program: supply overflow
    assert_eq!((w.data(&p.pool), w.vault_bal(&p), w.usdc_of(Inv2)), before);

    w.deposit(&p, Inv2, 18_446_744_054).unwrap();
    assert_eq!(w.shares_of(&p, Inv2), 18_446_744_054 * (u(1_000) + 1));
}
