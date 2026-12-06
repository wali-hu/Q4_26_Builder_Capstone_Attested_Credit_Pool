use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{transfer_checked, Mint, Token, TokenAccount, TransferChecked},
};

use crate::{
    constants::{LOAN_SEED, MAX_NOTE_LEN, POOL_SEED},
    error::PrivatePoolError,
    events::LoanNotePosted,
    state::{LoanRecord, LoanStatus, PrivatePool},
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

/// REQ-133: once per loan, at most 256 bytes; the note itself is only in the event.
pub fn post_loan_note(ctx: Context<PostLoanNote>, encrypted_note: Vec<u8>) -> Result<()> {
    require!(encrypted_note.len() <= MAX_NOTE_LEN, PrivatePoolError::NoteTooLarge);
    let loan = &mut ctx.accounts.loan;
    require!(!loan.note_posted, PrivatePoolError::NotePosted);
    loan.note_posted = true;
    emit!(LoanNotePosted { pool: loan.pool, loan_commitment: loan.commitment, encrypted_note });
    Ok(())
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

/// REQ-134, REQ-135: any wallet pays at least the principal of a Drawn loan. The interest rate is
/// hidden in the loan commitment, so "enough interest" is checked off-chain by the auditor.
pub fn repay_loan(ctx: Context<RepayLoan>, amount: u64) -> Result<()> {
    let loan = &ctx.accounts.loan;
    require!(loan.status == LoanStatus::Drawn, PrivatePoolError::LoanNotDrawn);
    require!(amount >= loan.principal, PrivatePoolError::RepayTooLow);
    let principal = loan.principal;

    transfer_checked(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.payer_usdc.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.vault.to_account_info(),
                authority: ctx.accounts.payer.to_account_info(),
            },
        ),
        amount,
        ctx.accounts.usdc_mint.decimals,
    )?;

    let now = Clock::get()?.unix_timestamp;
    let pool = &mut ctx.accounts.pool;
    pool.idle_usdc = pool.idle_usdc.checked_add(amount).ok_or(PrivatePoolError::MathOverflow)?;
    pool.total_outstanding = pool.total_outstanding.checked_sub(principal).ok_or(PrivatePoolError::MathOverflow)?;
    let loan = &mut ctx.accounts.loan;
    loan.status = LoanStatus::Repaid;
    loan.repaid_amount = amount;
    loan.closed_at = now;
    Ok(())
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

/// REQ-137: only after the due date; the loss lowers V, so every note loses value pro rata.
pub fn write_off_loan(ctx: Context<WriteOffLoan>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let loan = &mut ctx.accounts.loan;
    require!(loan.status == LoanStatus::Drawn, PrivatePoolError::LoanNotDrawn);
    require!(now > loan.due_at, PrivatePoolError::NotYetDue);
    let pool = &mut ctx.accounts.pool;
    pool.total_outstanding = pool.total_outstanding.checked_sub(loan.principal).ok_or(PrivatePoolError::MathOverflow)?;
    loan.status = LoanStatus::WrittenOff;
    loan.closed_at = now;
    Ok(())
}
