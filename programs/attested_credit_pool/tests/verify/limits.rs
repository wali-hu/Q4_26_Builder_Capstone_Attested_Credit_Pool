//! Max values and overflow: no instruction panics or wraps; extreme inputs are refused with a
//! clean error and change nothing.
use crate::adv::*;
use crate::common::*;
use Who::*;

/// u64::MAX deposit: the investor does not have it, the Token program refuses, nothing changes.
#[test]
fn deposit_u64_max_refused() {
    let mut s = scene();
    let (w, p1) = (&s.w, s.p1);
    let ix = w.ix_deposit(w.key(Inv), p1.pool, w.usdc, p1.share_mint, p1.vault, w.usdc_ata(Inv), w.share_ata(&p1, Inv), u64::MAX);
    refused(&mut s, ix, Inv, None, "deposit u64::MAX");
}

/// Loan of u64::MAX with collateral u64::MAX: the LTV check runs in u128 (no overflow). With 60%
/// LTV it is LtvExceeded; with 100% LTV it passes LTV and stops at InsufficientLiquidity.
#[test]
fn loan_u64_max_refused_cleanly() {
    let mut w = World::new();
    let p = w.p1();
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.approved(&p, Bor, 0, u64::MAX, u64::MAX);
    let vault = w.vault_bal(&p);
    assert_err(w.draw(&p, Bor, loan), 6024);
    let q = w.pool_with(|s| {
        s.pool_id = 2;
        s.max_ltv_bps = 10_000;
        s.fee_bps = 2_000;
    });
    w.deposit(&q, Inv, u(1_000)).unwrap();
    let loan = w.approved(&q, Bor, 0, u64::MAX, u64::MAX);
    assert_err(w.draw(&q, Bor, loan), 6025);
    assert_eq!(w.vault_bal(&p), vault);
    assert_eq!(w.pool_state(&q).total_outstanding, 0);
}

/// Loan term i64::MAX is accepted at create (spec: only <= 0 refused), but `now + term` overflows,
/// so every draw is refused with MathOverflow and nothing moves (no wrap to a past due date).
#[test]
fn loan_term_i64_max_draw_refused() {
    let mut w = World::new();
    let p = w.pool_with(|s| s.loan_term_secs = i64::MAX);
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.approved(&p, Bor, 0, u(500), u(1_000));
    let before = (w.data(&p.pool), w.data(&loan), w.vault_bal(&p));
    assert_err(w.draw(&p, Bor, loan), MATH_OVERFLOW);
    assert_eq!((w.data(&p.pool), w.data(&loan), w.vault_bal(&p)), before);
}

/// Biggest committee: 5 members, threshold 5. All five approve (bits 0..4), then the draw works.
#[test]
fn committee_of_five_threshold_five() {
    let mut w = World::new();
    let members = [MA, MB, MC, MD, ME];
    let keys: Vec<Pubkey> = members.iter().map(|m| w.key(*m)).collect();
    let p = w.pool_with(move |s| {
        s.committee = keys;
        s.threshold = 5;
    });
    w.deposit(&p, Inv, u(1_000)).unwrap();
    let loan = w.attested(&p, Bor, 0, u(500), u(1_000));
    for (i, m) in members.iter().enumerate() {
        if i == 4 {
            assert_err(w.draw(&p, Bor, loan), 6023); // 4 of 5 is not enough
        }
        w.approve(&p, *m, loan).unwrap();
    }
    let l = w.loan_state(&loan);
    assert_eq!((l.approvals, l.approval_count), (0b1_1111, 5));
    w.draw(&p, Bor, loan).unwrap();
}
