use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{Mint, Token, TokenAccount},
};

use crate::{
    constants::{NULLIFIER_SEED, POOL_SEED, TREE_SEED},
    error::PrivatePoolError,
    state::{Groth16Proof, NoteTree, NullifierRecord, PrivatePool},
};

/// IX-111 (UC-09). Anyone submits a withdraw proof: spends a note (nullifier), pays
/// shares x share value, and inserts the change note.
#[derive(Accounts)]
#[instruction(proof: Groth16Proof, root: [u8; 32], nullifier_hash: [u8; 32])]
pub struct Withdraw<'info> {
    #[account(mut)]
    pub submitter: Signer<'info>,

    #[account(mut, seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()], bump = pool.bump)]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(mut, seeds = [TREE_SEED, pool.key().as_ref()], bump = pool.tree_bump)]
    pub tree: AccountLoader<'info, NoteTree>,

    /// REQ-142: double spend refused by `init`.
    #[account(
        init,
        payer = submitter,
        space = 8 + NullifierRecord::INIT_SPACE,
        seeds = [NULLIFIER_SEED, pool.key().as_ref(), &nullifier_hash],
        bump,
    )]
    pub nullifier: Box<Account<'info, NullifierRecord>>,

    #[account(address = pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint).
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ PrivatePoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    #[account(mut, constraint = recipient_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub recipient_usdc: Box<Account<'info, TokenAccount>>,

    #[account(mut, constraint = fee_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub fee_usdc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[allow(clippy::too_many_arguments)]
pub fn handler(
    _ctx: Context<Withdraw>,
    _proof: Groth16Proof,
    _root: [u8; 32],
    _nullifier_hash: [u8; 32],
    _withdraw_shares: u64,
    _change_commitment: [u8; 32],
    _relayer_fee: u64,
    _encrypted_note: Vec<u8>,
) -> Result<()> {
    todo!("IX-111 withdraw")
}
