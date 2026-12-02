//! Decision F5 (Day 7): every instruction gets the other pool's pool / loan accounts, in both
//! directions. Every pool-bound account must fail with 6016 WrongPool: the loan (IX-04, 05, 06, 07,
//! 09) through `has_one`, the share mint and vault (IX-02, 06, 07, 08) through `address @ WrongPool`
//! (decision A1).
//! IX-03 creates the loan and evidence PDAs from the pool key, so the other pool's addresses fail
//! the seeds check (2006). IX-01 creates its own pool: nothing to mix.
use crate::adv::*;
use crate::common::*;
use Who::*;

#[test]
fn wrong_pool_attest() {
    let mut s = scene();
    let w = &s.w;
    let ix = w.ix_attest(w.key(Att2), s.p2.pool, s.l1[0], u(1_000), w.ev(Bor, 0));
    refused(&mut s, ix, Att2, Some(WRONG_POOL), "attest a P1 loan through P2");
    let w = &s.w;
    let ix = w.ix_attest(w.key(Att), s.p1.pool, s.l2[0], u(1_000), w.ev(Bor2, 0));
    refused(&mut s, ix, Att, Some(WRONG_POOL), "attest a P2 loan through P1");
}

#[test]
fn wrong_pool_approve() {
    let mut s = scene();
    let w = &s.w;
    let ix = w.ix_approve(w.key(MD), s.p2.pool, s.l1[1]);
    refused(&mut s, ix, MD, Some(WRONG_POOL), "approve a P1 loan through P2");
    let w = &s.w;
    let ix = w.ix_approve(w.key(MA), s.p1.pool, s.l2[1]);
    refused(&mut s, ix, MA, Some(WRONG_POOL), "approve a P2 loan through P1");
}

#[test]
fn wrong_pool_draw() {
    let mut s = scene();
    let w = &s.w;
    // a P1 loan paid out of P2's vault (signed by P2's PDA)
    let ix = w.ix_draw(w.key(Bor), s.p2.pool, s.l1[2], w.usdc, s.p2.vault, w.usdc_ata(Bor));
    refused(&mut s, ix, Bor, Some(WRONG_POOL), "draw a P1 loan through P2");
    let w = &s.w;
    let ix = w.ix_draw(w.key(Bor2), s.p1.pool, s.l2[2], w.usdc, s.p1.vault, w.usdc_ata(Bor2));
    refused(&mut s, ix, Bor2, Some(WRONG_POOL), "draw a P2 loan through P1");
}

#[test]
fn wrong_pool_repay() {
    let mut s = scene();
    let w = &s.w;
    let ix = w.ix_repay(w.key(Bor), s.p2.pool, s.l1[3], w.usdc, s.p2.vault, w.usdc_ata(Bor));
    refused(&mut s, ix, Bor, Some(WRONG_POOL), "repay a P1 loan into P2");
    let w = &s.w;
    let ix = w.ix_repay(w.key(Bor2), s.p1.pool, s.l2[3], w.usdc, s.p1.vault, w.usdc_ata(Bor2));
    refused(&mut s, ix, Bor2, Some(WRONG_POOL), "repay a P2 loan into P1");
}

#[test]
fn wrong_pool_write_off() {
    let mut s = scene();
    s.w.warp(200 * DAY); // both drawn loans overdue
    let w = &s.w;
    let ix = w.ix_write_off(w.key(Adm2), s.p2.pool, s.l1[3]);
    refused(&mut s, ix, Adm2, Some(WRONG_POOL), "write off a P1 loan through P2");
    let w = &s.w;
    let ix = w.ix_write_off(w.key(Adm), s.p1.pool, s.l2[3]);
    refused(&mut s, ix, Adm, Some(WRONG_POOL), "write off a P2 loan through P1");
}

#[test]
fn wrong_pool_deposit() {
    let mut s = scene();
    let w = &s.w;
    // P2 pool with P1's share mint and vault
    let ix = w.ix_deposit(w.key(Inv), s.p2.pool, w.usdc, s.p1.share_mint, s.p1.vault, w.usdc_ata(Inv), w.share_ata(&s.p1, Inv), u(100));
    refused(&mut s, ix, Inv, Some(WRONG_POOL), "deposit: P2 pool with P1 share mint and vault");
    let w = &s.w;
    // P1 pool with P2's share mint (P1 vault): shares of P2 minted for P1 money
    let ix = w.ix_deposit(w.key(Inv), s.p1.pool, w.usdc, s.p2.share_mint, s.p1.vault, w.usdc_ata(Inv), w.share_ata(&s.p2, Inv), u(100));
    refused(&mut s, ix, Inv, Some(WRONG_POOL), "deposit: P1 pool with P2 share mint");
    let w = &s.w;
    // P1 pool and share mint, P2's vault
    let ix = w.ix_deposit(w.key(Inv), s.p1.pool, w.usdc, s.p1.share_mint, s.p2.vault, w.usdc_ata(Inv), w.share_ata(&s.p1, Inv), u(100));
    refused(&mut s, ix, Inv, Some(WRONG_POOL), "deposit: P1 pool with P2 vault");
}

#[test]
fn wrong_pool_withdraw() {
    let mut s = scene();
    let w = &s.w;
    let ix = w.ix_withdraw(w.key(Inv), s.p2.pool, w.usdc, s.p1.share_mint, s.p1.vault, w.usdc_ata(Inv), w.share_ata(&s.p1, Inv), u(100));
    refused(&mut s, ix, Inv, Some(WRONG_POOL), "withdraw: P2 pool with P1 share mint and vault");
    let w = &s.w;
    // P2 shares burned to take P1 money
    let ix = w.ix_withdraw(w.key(Inv), s.p1.pool, w.usdc, s.p2.share_mint, s.p1.vault, w.usdc_ata(Inv), w.share_ata(&s.p2, Inv), u(100));
    refused(&mut s, ix, Inv, Some(WRONG_POOL), "withdraw: P1 pool with P2 share mint");
    let w = &s.w;
    // P1 shares burned, paid from P2's vault
    let ix = w.ix_withdraw(w.key(Inv), s.p1.pool, w.usdc, s.p1.share_mint, s.p2.vault, w.usdc_ata(Inv), w.share_ata(&s.p1, Inv), u(100));
    refused(&mut s, ix, Inv, Some(WRONG_POOL), "withdraw: P1 pool paid from P2 vault");
}

#[test]
fn wrong_pool_request() {
    let mut s = scene();
    let w = &s.w;
    let h = w.ev(Bor, 50);
    // P2 pool, loan and evidence addresses derived from P1
    let loan = w.loan_pda(&s.p1, Bor, 50);
    let ev = w.evidence_pda(&s.p1, &h);
    let ix = w.ix_request(w.key(Bor), s.p2.pool, loan, ev, 50, u(100), h);
    refused(&mut s, ix, Bor, Some(SEEDS), "request: P2 pool with P1 loan / evidence addresses");
    assert!(!s.w.exists(&loan) && !s.w.exists(&ev));
}
