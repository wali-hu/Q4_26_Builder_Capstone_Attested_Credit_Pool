use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{Mint, Token, TokenAccount},
};

use crate::{
    constants::{MAX_COMMITTEE, MAX_FEE_BPS, MAX_LTV_BPS, POOL_SEED, SHARES_SEED},
    error::CreditPoolError,
    state::Pool,
};

/// IX-01. The fund admin opens a pool. Every setting is fixed here and never changes.
#[derive(Accounts)]
#[instruction(pool_id: u64)]
pub struct CreatePool<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    /// Classic SPL Token mint only (REQ-55): `Account<Mint>` checks owner == Token program,
    /// so a Token-2022 mint fails with Anchor 3007 before anything is created.
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// One pool per (admin, pool_id) (REQ-09): a second `init` at the same address fails in
    /// the System program with AccountAlreadyInUse.
    #[account(
        init,
        payer = admin,
        space = 8 + Pool::INIT_SPACE,
        seeds = [POOL_SEED, admin.key().as_ref(), &pool_id.to_le_bytes()],
        bump,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// Pool shares: same decimals as the stablecoin, only the pool PDA can mint.
    #[account(
        init,
        payer = admin,
        seeds = [SHARES_SEED, pool.key().as_ref()],
        bump,
        mint::decimals = usdc_mint.decimals,
        mint::authority = pool,
        mint::token_program = token_program,
    )]
    pub share_mint: Box<Account<'info, Mint>>,

    /// The pool's stablecoin vault = ATA(pool, usdc_mint). `init_if_needed` because anyone can
    /// pre-create an ATA address; Anchor still checks its mint and authority.
    #[account(
        init_if_needed,
        payer = admin,
        associated_token::mint = usdc_mint,
        associated_token::authority = pool,
        associated_token::token_program = token_program,
    )]
    pub vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

#[allow(clippy::too_many_arguments)]
pub fn handler(
    ctx: Context<CreatePool>,
    pool_id: u64,
    attestor: Pubkey,
    committee: Vec<Pubkey>,
    threshold: u8,
    max_ltv_bps: u16,
    fee_bps: u16,
    loan_term_secs: i64,
    max_attestation_age_secs: i64,
) -> Result<()> {
    let admin = ctx.accounts.admin.key();
    let len = committee.len();

    // REQ-05: at most 5 members.
    require!(len <= MAX_COMMITTEE, CreditPoolError::CommitteeTooLarge);
    // REQ-03, REQ-04: 1 <= threshold <= committee size.
    require!(threshold >= 1 && (threshold as usize) <= len, CreditPoolError::InvalidThreshold);
    // REQ-06: no wallet twice.
    for i in 0..len {
        for j in (i + 1)..len {
            require_keys_neq!(committee[i], committee[j], CreditPoolError::DuplicateMember);
        }
    }
    // REQ-07, REQ-52: 1 <= max LTV <= 10,000 bps.
    require!(max_ltv_bps >= 1 && max_ltv_bps <= MAX_LTV_BPS, CreditPoolError::InvalidLtv);
    // REQ-08: fee <= 2,000 bps (0 allowed).
    require!(fee_bps <= MAX_FEE_BPS, CreditPoolError::FeeTooHigh);
    // REQ-53: attestor != admin.
    require_keys_neq!(attestor, admin, CreditPoolError::AttestorIsAdmin);
    // REQ-54: attestor not in the committee.
    require!(!committee.contains(&attestor), CreditPoolError::AttestorInCommittee);
    // REQ-56, REQ-57 (F2): zero or negative refused.
    require!(loan_term_secs > 0, CreditPoolError::InvalidTerm);
    require!(max_attestation_age_secs > 0, CreditPoolError::InvalidAttestationAge);

    let mut members = [Pubkey::default(); MAX_COMMITTEE];
    members[..len].copy_from_slice(&committee);

    // REQ-01, REQ-02: record the settings and the signer as admin.
    ctx.accounts.pool.set_inner(Pool {
        admin,
        pool_id,
        usdc_mint: ctx.accounts.usdc_mint.key(),
        share_mint: ctx.accounts.share_mint.key(),
        attestor,
        committee: members,
        committee_len: len as u8,
        threshold,
        max_ltv_bps,
        fee_bps,
        loan_term_secs,
        max_attestation_age_secs,
        idle_usdc: 0,
        total_outstanding: 0,
        bump: ctx.bumps.pool,
        share_bump: ctx.bumps.share_mint,
    });
    Ok(())
}
