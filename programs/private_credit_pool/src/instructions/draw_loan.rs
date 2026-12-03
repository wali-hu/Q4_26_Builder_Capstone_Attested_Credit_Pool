use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{Mint, Token, TokenAccount},
};

use crate::{
    constants::{ATT_SEED, LOAN_SEED, POOL_SEED},
    error::PrivatePoolError,
    state::{AttestationRecord, Groth16Proof, LoanRecord, PrivatePool},
};

/// IX-105 (UC-05). The fund relayer submits a borrower's private draw: Ed25519 attestation
/// right before this instruction + a Groth16 proof of KYC and LTV. Pays a fresh address.
#[derive(Accounts)]
#[instruction(proof: Groth16Proof, amount: u64, loan_commitment: [u8; 32], att_commitment: [u8; 32])]
pub struct DrawLoan<'info> {
    /// REQ-120
    #[account(mut, address = pool.relayer @ PrivatePoolError::NotRelayer)]
    pub relayer: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,

    /// REQ-129: a loan commitment is used once.
    #[account(
        init,
        payer = relayer,
        space = 8 + LoanRecord::INIT_SPACE,
        seeds = [LOAN_SEED, pool.key().as_ref(), &loan_commitment],
        bump,
    )]
    pub loan: Box<Account<'info, LoanRecord>>,

    /// REQ-128: an attestation is used once.
    #[account(
        init,
        payer = relayer,
        space = 8 + AttestationRecord::INIT_SPACE,
        seeds = [ATT_SEED, pool.key().as_ref(), &att_commitment],
        bump,
    )]
    pub attestation: Box<Account<'info, AttestationRecord>>,

    #[account(address = pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint).
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ PrivatePoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    /// REQ-132: any owner (a fresh address), but the pool's stablecoin.
    #[account(mut, constraint = recipient_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub recipient_usdc: Box<Account<'info, TokenAccount>>,

    /// CHECK: address pinned to the instructions sysvar (Ed25519 introspection).
    #[account(address = solana_instructions_sysvar::ID)]
    pub instructions: UncheckedAccount<'info>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn handler(
    _ctx: Context<DrawLoan>,
    _proof: Groth16Proof,
    _amount: u64,
    _loan_commitment: [u8; 32],
    _att_commitment: [u8; 32],
) -> Result<()> {
    todo!("IX-105 draw_loan")
}
