use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{Mint, Token, TokenAccount},
};

use crate::{
    constants::{POOL_SEED, TREE_SEED},
    error::PrivatePoolError,
    state::{NoteTree, PrivatePool},
};

/// IX-104 (UC-04). An investor deposits USDC; the program computes the shares and inserts the
/// note commitment H(shares, inner) into the pool's tree.
#[derive(Accounts)]
pub struct Deposit<'info> {
    pub investor: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(mut, seeds = [TREE_SEED, pool.key().as_ref()], bump = pool.tree_bump)]
    pub tree: AccountLoader<'info, NoteTree>,

    /// REQ-118
    #[account(address = pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint); the Token program checks it in the transfer.
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ PrivatePoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    #[account(
        mut,
        token::authority = investor,
        constraint = investor_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint,
    )]
    pub investor_usdc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(
    _ctx: Context<Deposit>,
    _amount: u64,
    _inner: [u8; 32],
    _encrypted_note: Vec<u8>,
) -> Result<()> {
    todo!("IX-104 deposit")
}
