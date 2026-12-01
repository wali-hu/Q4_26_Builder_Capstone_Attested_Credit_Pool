//! Forged accounts: wrong owner program, wrong PDA address, wrong account type, a fake token
//! program, and re-initialisation.
//! Byte offsets: Loan = disc 8 | pool 8..40 | borrower 40..72 | nonce 72..80 | amount 80..88 ...
//!               Pool = disc 8 | admin 8..40 | pool_id 40..48 | usdc 48..80 | shares 80..112 | attestor 112..144
use crate::adv::*;
use crate::common::*;
use anchor_lang::solana_program::system_program;
use Who::*;

/// An approved P1 loan copied to a new address owned by this program (the "fake approved loan"
/// attack): its stored fields derive a different PDA, so the seeds check refuses it.
#[test]
fn forged_loan_at_non_pda_address_refused() {
    let mut s = scene();
    let real = s.l1[2];
    // exact copy, bigger amount written in
    let copy = forge(&mut s.w, &real, attested_credit_pool::id(), |d| d[80..88].copy_from_slice(&u(5_000).to_le_bytes()));
    let w = &s.w;
    let ix = w.ix_draw(w.key(Bor), s.p1.pool, copy, w.usdc, s.p1.vault, w.usdc_ata(Bor));
    refused(&mut s, ix, Bor, Some(SEEDS), "draw a copied loan at another address");
    // copy rewritten so the attacker X is the borrower
    let x = s.w.key(X);
    let mine = forge(&mut s.w, &real, attested_credit_pool::id(), |d| d[40..72].copy_from_slice(x.as_ref()));
    let w = &s.w;
    let ix = w.ix_draw(x, s.p1.pool, mine, w.usdc, s.p1.vault, w.usdc_ata(X));
    refused(&mut s, ix, X, Some(SEEDS), "draw a loan rewritten to the attacker");
    // the real loan still draws
    let w = &s.w;
    let ix = w.ix_draw(w.key(Bor), s.p1.pool, real, w.usdc, s.p1.vault, w.usdc_ata(Bor));
    s.w.send_ix(ix, Bor).unwrap();
}

/// Loan data owned by another program (System, Token-2022): Anchor owner check, 3007.
#[test]
fn loan_owned_by_other_program_refused() {
    let mut s = scene();
    for owner in [system_program::ID, TOKEN_2022_ID] {
        let copy = forge(&mut s.w, &s.l1[2], owner, |_| {});
        let w = &s.w;
        let ix = w.ix_draw(w.key(Bor), s.p1.pool, copy, w.usdc, s.p1.vault, w.usdc_ata(Bor));
        refused(&mut s, ix, Bor, Some(WRONG_OWNER), "draw a loan owned by another program");
    }
}

/// A copy of P1 at a new address, owned by this program, naming the attacker X as attestor.
#[test]
fn forged_pool_at_non_pda_address_refused() {
    let mut s = scene();
    let x = s.w.key(X);
    let fake_pool = forge(&mut s.w, &s.p1.pool, attested_credit_pool::id(), |d| d[112..144].copy_from_slice(x.as_ref()));
    let w = &s.w;
    let ix = w.ix_attest(x, fake_pool, s.l1[0], u(1_000_000), w.ev(Bor, 0));
    refused(&mut s, ix, X, Some(SEEDS), "attest through a copied pool naming the attacker");
    // and a pool owned by another program
    let other = forge(&mut s.w, &s.p1.pool, system_program::ID, |_| {});
    let w = &s.w;
    let ix = w.ix_attest(w.key(Att), other, s.l1[0], u(1_000), w.ev(Bor, 0));
    refused(&mut s, ix, Att, Some(WRONG_OWNER), "attest through a pool owned by another program");
}

/// Wrong account type: a Loan where a Pool is expected and the other way round (discriminator, 3002).
#[test]
fn wrong_account_type_refused() {
    let mut s = scene();
    let w = &s.w;
    let ix = w.ix_attest(w.key(Att), s.l1[1], s.l1[0], u(1_000), w.ev(Bor, 0));
    refused(&mut s, ix, Att, Some(DISCRIMINATOR), "a loan passed as the pool");
    let w = &s.w;
    let ix = w.ix_approve(w.key(MA), s.p1.pool, s.p1.pool);
    refused(&mut s, ix, MA, Some(DISCRIMINATOR), "the pool passed as the loan");
}

/// Another program in the token program slot (Token-2022, System): Anchor `Program<Token>`, 3008.
/// The draw and withdraw cases matter most: the pool PDA signs that CPI.
#[test]
fn fake_token_program_refused() {
    let mut s = scene();
    for fake_prog in [TOKEN_2022_ID, system_program::ID] {
        let (w, p1) = (&s.w, s.p1);
        let ix = w.ix_draw(w.key(Bor), p1.pool, s.l1[2], w.usdc, p1.vault, w.usdc_ata(Bor));
        let ix = swap_account(ix, anchor_spl::token::ID, fake_prog);
        refused(&mut s, ix, Bor, Some(WRONG_PROGRAM_ID), "draw with a fake token program");
        let (w, p1) = (&s.w, s.p1);
        let ix = w.ix_withdraw(w.key(Inv), p1.pool, w.usdc, p1.share_mint, p1.vault, w.usdc_ata(Inv), w.share_ata(&p1, Inv), u(100));
        let ix = swap_account(ix, anchor_spl::token::ID, fake_prog);
        refused(&mut s, ix, Inv, Some(WRONG_PROGRAM_ID), "withdraw with a fake token program");
        let (w, p1) = (&s.w, s.p1);
        let ix = w.ix_deposit(w.key(Inv), p1.pool, w.usdc, p1.share_mint, p1.vault, w.usdc_ata(Inv), w.share_ata(&p1, Inv), u(100));
        let ix = swap_account(ix, anchor_spl::token::ID, fake_prog);
        refused(&mut s, ix, Inv, Some(WRONG_PROGRAM_ID), "deposit with a fake token program");
        let (w, p1) = (&s.w, s.p1);
        let ix = w.ix_repay(w.key(Bor), p1.pool, s.l1[3], w.usdc, p1.vault, w.usdc_ata(Bor));
        let ix = swap_account(ix, anchor_spl::token::ID, fake_prog);
        refused(&mut s, ix, Bor, Some(WRONG_PROGRAM_ID), "repay with a fake token program");
    }
}

/// Re-initialisation: an existing loan (same borrower and nonce, new hash) and an existing pool
/// cannot be created again; System AccountAlreadyInUse, Custom(0).
#[test]
fn reinit_refused() {
    let mut s = scene();
    let w = &s.w;
    let h = w.ev(Bor, 77);
    let ix = w.ix_request(w.key(Bor), s.p1.pool, s.l1[3], w.evidence_pda(&s.p1, &h), 3, u(1), h);
    refused(&mut s, ix, Bor, Some(0), "request again over a drawn loan");
    let w = &s.w;
    let st = w.settings_p1();
    let ix = w.ix_create_pool(w.key(Adm), w.usdc, &st);
    refused(&mut s, ix, Adm, Some(0), "create P1 again");
}
