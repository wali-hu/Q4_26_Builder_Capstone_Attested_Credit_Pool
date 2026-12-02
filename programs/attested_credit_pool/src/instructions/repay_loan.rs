use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{transfer_checked, Mint, Token, TokenAccount, TransferChecked},
};

use crate::{
    constants::{LOAN_SEED, POOL_SEED},
    error::CreditPoolError,
    state::{Loan, LoanStatus, Pool},
};

/// IX-07. The borrower repays principal plus the fee fixed at draw.
#[derive(Accounts)]
pub struct RepayLoan<'info> {
    pub borrower: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// Real loan PDA of THIS pool (REQ-77), repaid only by its own borrower (REQ-33).
    #[account(
        mut,
        seeds = [LOAN_SEED, loan.pool.as_ref(), loan.borrower.as_ref(), &loan.nonce.to_le_bytes()],
        bump = loan.bump,
        has_one = pool @ CreditPoolError::WrongPool,
        has_one = borrower @ CreditPoolError::NotBorrower,
    )]
    pub loan: Box<Account<'info, Loan>>,

    /// REQ-49
    #[account(address = pool.usdc_mint @ CreditPoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint); untyped so a fake mint gets WrongMint
    /// (see IX-02). The Token program checks mint and owner in the transfer.
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ CreditPoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    #[account(mut, token::mint = usdc_mint, token::authority = borrower)]
    pub borrower_usdc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<RepayLoan>) -> Result<()> {
    let loan = &ctx.accounts.loan;

    // REQ-36 (not drawn yet), REQ-37 and REQ-79 (repay only from Drawn).
    match loan.status {
        LoanStatus::Drawn => {}
        LoanStatus::Requested | LoanStatus::Attested => return err!(CreditPoolError::LoanNotDrawn),
        LoanStatus::Repaid | LoanStatus::WrittenOff => {
            return err!(CreditPoolError::InvalidLoanStatus)
        }
    }
    let principal = loan.amount;
    let total = principal.checked_add(loan.fee).ok_or(CreditPoolError::MathOverflow)?;

    // REQ-34: borrower -> vault, the borrower signs.
    transfer_checked(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.borrower_usdc.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.vault.to_account_info(),
                authority: ctx.accounts.borrower.to_account_info(),
            },
        ),
        total,
        ctx.accounts.usdc_mint.decimals,
    )?;

    // REQ-34, REQ-35, REQ-43: principal back to idle plus the fee; V grows by the fee.
    let pool = &mut ctx.accounts.pool;
    pool.idle_usdc = pool.idle_usdc.checked_add(total).ok_or(CreditPoolError::MathOverflow)?;
    pool.total_outstanding =
        pool.total_outstanding.checked_sub(principal).ok_or(CreditPoolError::MathOverflow)?;

    // REQ-69, REQ-70
    let loan = &mut ctx.accounts.loan;
    loan.status = LoanStatus::Repaid;
    loan.closed_at = Clock::get()?.unix_timestamp;
    Ok(())
}
