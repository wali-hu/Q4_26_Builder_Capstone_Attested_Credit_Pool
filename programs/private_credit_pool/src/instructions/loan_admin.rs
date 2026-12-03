use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{Mint, Token, TokenAccount},
};

use crate::{
    constants::{LOAN_SEED, POOL_SEED},
    error::PrivatePoolError,
    state::{LoanRecord, PrivatePool},
};

/// IX-106 (UC-05): the relayer posts the encrypted loan note once.
#[derive(Accounts)]
pub struct PostLoanNote<'info> {
    #[account(address = pool.relayer @ PrivatePoolError::NotRelayer)]
    pub relayer: Signer<'info>,

    #[account(seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()], bump = pool.bump)]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(
        mut,
        seeds = [LOAN_SEED, loan.pool.as_ref(), &loan.commitment],
        bump = loan.bump,
        has_one = pool @ PrivatePoolError::WrongPool,
    )]
    pub loan: Box<Account<'info, LoanRecord>>,
}

pub fn post_loan_note(_ctx: Context<PostLoanNote>, _encrypted_note: Vec<u8>) -> Result<()> {
    todo!("IX-106 post_loan_note")
}

/// IX-107 (UC-06): any wallet repays at least the principal.
#[derive(Accounts)]
pub struct RepayLoan<'info> {
    pub payer: Signer<'info>,

    #[account(mut, seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()], bump = pool.bump)]
    pub pool: Box<Account<'info, PrivatePool>>,

    /// REQ-136
    #[account(
        mut,
        seeds = [LOAN_SEED, loan.pool.as_ref(), &loan.commitment],
        bump = loan.bump,
        has_one = pool @ PrivatePoolError::WrongPool,
    )]
    pub loan: Box<Account<'info, LoanRecord>>,

    #[account(address = pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint).
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ PrivatePoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    #[account(
        mut,
        token::authority = payer,
        constraint = payer_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint,
    )]
    pub payer_usdc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn repay_loan(_ctx: Context<RepayLoan>, _amount: u64) -> Result<()> {
    todo!("IX-107 repay_loan")
}

/// IX-108: the admin writes off a drawn loan after its due date.
#[derive(Accounts)]
pub struct WriteOffLoan<'info> {
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
        has_one = admin @ PrivatePoolError::NotAdmin,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(
        mut,
        seeds = [LOAN_SEED, loan.pool.as_ref(), &loan.commitment],
        bump = loan.bump,
        has_one = pool @ PrivatePoolError::WrongPool,
    )]
    pub loan: Box<Account<'info, LoanRecord>>,
}

pub fn write_off_loan(_ctx: Context<WriteOffLoan>) -> Result<()> {
    todo!("IX-108 write_off_loan")
}
