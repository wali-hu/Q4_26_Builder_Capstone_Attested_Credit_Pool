use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{Mint, Token, TokenAccount},
};

use crate::{
    constants::{MAX_LTV_BPS, POOL_SEED, TREE_SEED},
    error::PrivatePoolError,
    state::{NoteTree, PrivatePool},
    zk::init_tree,
};

/// IX-101 (UC-01). The fund admin opens a private pool, its note tree and its vault.
#[derive(Accounts)]
#[instruction(pool_id: u64)]
pub struct CreatePool<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    /// REQ-105: classic SPL Token only (`Account<Mint>` checks owner, Token-2022 gets 3007).
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// REQ-104: a second `init` at the same address fails with System Custom(0).
    #[account(
        init,
        payer = admin,
        space = 8 + PrivatePool::INIT_SPACE,
        seeds = [POOL_SEED, admin.key().as_ref(), &pool_id.to_le_bytes()],
        bump,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(
        init,
        payer = admin,
        space = 8 + core::mem::size_of::<NoteTree>(),
        seeds = [TREE_SEED, pool.key().as_ref()],
        bump,
    )]
    pub tree: AccountLoader<'info, NoteTree>,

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

pub fn handler(
    ctx: Context<CreatePool>,
    pool_id: u64,
    relayer: Pubkey,
    viewing_pubkey: [u8; 32],
    max_ltv_bps: u16,
    loan_term_secs: i64,
    max_attestation_age_secs: i64,
) -> Result<()> {
    // REQ-102, REQ-103
    require!((1..=MAX_LTV_BPS).contains(&max_ltv_bps), PrivatePoolError::InvalidLtv);
    require!(loan_term_secs > 0, PrivatePoolError::InvalidTerm);
    require!(max_attestation_age_secs > 0, PrivatePoolError::InvalidAttestationAge);

    let pool_key = ctx.accounts.pool.key();
    let pool = &mut ctx.accounts.pool;
    pool.admin = ctx.accounts.admin.key();
    pool.pool_id = pool_id;
    pool.usdc_mint = ctx.accounts.usdc_mint.key();
    pool.relayer = relayer;
    pool.attestor = Pubkey::default(); // unset until IX-103
    pool.viewing_pubkey = viewing_pubkey;
    pool.max_ltv_bps = max_ltv_bps;
    pool.loan_term_secs = loan_term_secs;
    pool.max_attestation_age_secs = max_attestation_age_secs;
    pool.kyc_root = [0; 32]; // unset until IX-102
    pool.idle_usdc = 0;
    pool.total_outstanding = 0;
    pool.total_shares = 0;
    pool.audit_count = 0;
    pool.bump = ctx.bumps.pool;
    pool.tree_bump = ctx.bumps.tree;

    // REQ-101: empty tree, roots[0] = the depth-20 zero root.
    let mut tree = ctx.accounts.tree.load_init()?;
    init_tree(&mut tree, pool_key);
    Ok(())
}
