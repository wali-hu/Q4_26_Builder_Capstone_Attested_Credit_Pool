//! The vault is an `UncheckedAccount` pinned to the address ATA(pool, pool.usdc_mint). Every other
//! account in its place must be refused (6016 WrongPool, decision A1) with no state change, in all four
//! instructions that move USDC.
use crate::adv::*;
use crate::common::*;
use anchor_lang::solana_program::instruction::Instruction;
use Who::*;

/// Wrong vaults: the other pool's vault, the attacker's own USDC account, a USDC token account owned
/// by the pool PDA at a non-ATA address (holding 100 USDC), and the pool's ATA of the wrong mint.
fn bad_vaults(s: &mut Scene) -> Vec<(&'static str, Pubkey)> {
    let (usdc, pool, fake) = (s.w.usdc, s.p1.pool, s.fake);
    let non_ata = token_account(&mut s.w, &usdc, &pool, u(100));
    let wrong_mint_ata = ata(&mut s.w, &fake, &pool);
    vec![
        ("other pool's vault", s.p2.vault),
        ("attacker's own USDC account", s.w.usdc_ata(X)),
        ("pool-owned USDC account at a non-ATA address", non_ata),
        ("pool's ATA of the wrong mint", wrong_mint_ata),
    ]
}

fn run(name: &str, signer: Who, build: impl Fn(&Scene, Pubkey) -> Instruction) {
    let mut s = scene();
    for (what, bad) in bad_vaults(&mut s) {
        let ix = build(&s, bad);
        refused(&mut s, ix, signer, Some(WRONG_POOL), &format!("{name} with {what}"));
    }
    // the real vault still works, so the refusals above came from the vault and nothing else
    let ix = build(&s, s.p1.vault);
    s.w.send_ix(ix, signer).unwrap();
}

#[test]
fn vault_substitution_refused_on_deposit() {
    run("deposit", Inv, |s, vault| {
        let w = &s.w;
        w.ix_deposit(w.key(Inv), s.p1.pool, w.usdc, s.p1.share_mint, vault, w.usdc_ata(Inv), w.share_ata(&s.p1, Inv), u(100))
    });
}

#[test]
fn vault_substitution_refused_on_draw() {
    run("draw", Bor, |s, vault| {
        let w = &s.w;
        w.ix_draw(w.key(Bor), s.p1.pool, s.l1[2], w.usdc, vault, w.usdc_ata(Bor))
    });
}

#[test]
fn vault_substitution_refused_on_repay() {
    run("repay", Bor, |s, vault| {
        let w = &s.w;
        w.ix_repay(w.key(Bor), s.p1.pool, s.l1[3], w.usdc, vault, w.usdc_ata(Bor))
    });
}

#[test]
fn vault_substitution_refused_on_withdraw() {
    run("withdraw", Inv, |s, vault| {
        let w = &s.w;
        w.ix_withdraw(w.key(Inv), s.p1.pool, w.usdc, s.p1.share_mint, vault, w.usdc_ata(Inv), w.share_ata(&s.p1, Inv), u(100))
    });
}

/// The vault passed again as the user's own token account (duplicate mutable account): refused.
#[test]
fn vault_as_user_account_refused() {
    let mut s = scene();
    let (w, p1) = (&s.w, s.p1);
    let ix = w.ix_withdraw(w.key(Inv), p1.pool, w.usdc, p1.share_mint, p1.vault, p1.vault, w.share_ata(&p1, Inv), u(100));
    refused(&mut s, ix, Inv, None, "withdraw paying into the vault itself");
    let w = &s.w;
    let ix = w.ix_draw(w.key(Bor), p1.pool, s.l1[2], w.usdc, p1.vault, p1.vault);
    refused(&mut s, ix, Bor, None, "draw paying into the vault itself");
    let w = &s.w;
    let ix = w.ix_deposit(w.key(Inv), p1.pool, w.usdc, p1.share_mint, p1.vault, p1.vault, w.share_ata(&p1, Inv), u(100));
    refused(&mut s, ix, Inv, None, "deposit paying from the vault itself");
}
