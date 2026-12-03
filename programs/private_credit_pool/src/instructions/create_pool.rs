use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{Mint, Token, TokenAccount},
};

use crate::{
    constants::{POOL_SEED, TREE_SEED},
    state::{NoteTree, PrivatePool},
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
    _ctx: Context<CreatePool>,
    _pool_id: u64,
    _relayer: Pubkey,
    _viewing_pubkey: [u8; 32],
    _max_ltv_bps: u16,
    _loan_term_secs: i64,
    _max_attestation_age_secs: i64,
) -> Result<()> {
    todo!("IX-101 create_pool")
}
