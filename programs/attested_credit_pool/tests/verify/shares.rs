//! Withdraw's `investor_shares` is an `UncheckedAccount` checked in the handler: owner program must
//! be classic Token (3007), mint must be the pool's share mint (2014), owner must be the signer (2015).
use crate::adv::*;
use crate::common::*;
use anchor_lang::solana_program::system_program;
use Who::*;

fn withdraw_with(s: &mut Scene, shares_acc: Pubkey, what: &str, code: u32) {
    let (w, p1) = (&s.w, s.p1);
    let ix = w.ix_withdraw(w.key(Inv), p1.pool, w.usdc, p1.share_mint, p1.vault, w.usdc_ata(Inv), shares_acc, u(100));
    refused(s, ix, Inv, Some(code), what);
}

/// A byte-for-byte copy of Inv's real share account (a big balance written in), owned by a program
/// other than classic Token: Token-2022, System, and this program itself.
#[test]
fn shares_account_of_other_program_refused() {
    let mut s = scene();
    let real = s.w.share_ata(&s.p1, Inv);
    for (owner, name) in [
        (TOKEN_2022_ID, "Token-2022"),
        (system_program::ID, "System"),
        (attested_credit_pool::id(), "this program"),
    ] {
        let forged = forge(&mut s.w, &real, owner, |d| d[64..72].copy_from_slice(&u64::MAX.to_le_bytes()));
        withdraw_with(&mut s, forged, &format!("share account owned by {name}"), WRONG_OWNER);
    }
    // an address with no account at all
    withdraw_with(&mut s, Keypair::new().pubkey(), "share account that does not exist", WRONG_OWNER);
}

/// Real Token accounts of the signer, but of another mint: USDC, the fake mint, the other pool's shares.
#[test]
fn shares_account_of_wrong_mint_refused() {
    let mut s = scene();
    let usdc_acc = s.w.usdc_ata(Inv);
    let fake_acc = get_associated_token_address(&s.w.key(Inv), &s.fake);
    let other_pool_shares = s.w.share_ata(&s.p2, Inv);
    withdraw_with(&mut s, usdc_acc, "the signer's USDC account", TOKEN_MINT);
    withdraw_with(&mut s, fake_acc, "the signer's fake-mint account", TOKEN_MINT);
    withdraw_with(&mut s, other_pool_shares, "the signer's shares of the other pool", TOKEN_MINT);
}

/// Another investor's share account (Inv2 holds P1 shares), signed by Inv; also by a stranger.
#[test]
fn shares_account_of_other_investor_refused() {
    let mut s = scene();
    let inv2_shares = s.w.share_ata(&s.p1, Inv2);
    withdraw_with(&mut s, inv2_shares, "another investor's share account", TOKEN_OWNER);
    let (w, p1) = (&s.w, s.p1);
    let ix = w.ix_withdraw(w.key(X), p1.pool, w.usdc, p1.share_mint, p1.vault, w.usdc_ata(X), w.share_ata(&p1, Inv), u(100));
    refused(&mut s, ix, X, Some(TOKEN_OWNER), "stranger with the investor's share account");
    // the real account still works
    let (w, p1) = (&s.w, s.p1);
    let ix = w.ix_withdraw(w.key(Inv), p1.pool, w.usdc, p1.share_mint, p1.vault, w.usdc_ata(Inv), w.share_ata(&p1, Inv), u(100));
    s.w.send_ix(ix, Inv).unwrap();
}
