use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{transfer_checked, Mint, Token, TokenAccount, TransferChecked},
};

use crate::{
    constants::{BPS_DENOMINATOR, LOAN_SEED, POOL_SEED},
    error::CreditPoolError,
    math::mul_div_ceil,
    state::{Loan, LoanStatus, Pool},
};

/// IX-06. The borrower draws an attested, approved loan from the pool's vault.
#[derive(Accounts)]
pub struct DrawLoan<'info> {
    pub borrower: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// Real loan PDA of THIS pool (REQ-77), drawn only by its own borrower (REQ-25).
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

    /// REQ-45: the pool's USDC can only go to the borrower's own account.
    #[account(mut, token::mint = usdc_mint, token::authority = borrower)]
    pub borrower_usdc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<DrawLoan>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let pool = &ctx.accounts.pool;
    let loan = &ctx.accounts.loan;
    let amount = loan.amount;

    // REQ-48 (not attested), REQ-32 and REQ-68 (draw only from Attested).
    match loan.status {
        LoanStatus::Attested => {}
        LoanStatus::Requested => return err!(CreditPoolError::NotAttested),
        _ => return err!(CreditPoolError::InvalidLoanStatus),
    }
    // REQ-29
    require!(loan.approval_count >= pool.threshold, CreditPoolError::NotEnoughApprovals);
    // REQ-30: amount * 10,000 <= collateral * max LTV, in u128 so it cannot overflow.
    require!(
        (amount as u128) * BPS_DENOMINATOR
            <= (loan.collateral_value as u128) * (pool.max_ltv_bps as u128),
        CreditPoolError::LtvExceeded
    );
    // REQ-67 (F3): exactly max age old still draws; one second more does not.
    let age = now.checked_sub(loan.attested_at).ok_or(CreditPoolError::MathOverflow)?;
    require!(age <= pool.max_attestation_age_secs, CreditPoolError::AttestationExpired);
    // REQ-31: recorded idle, never the vault balance (a donation does not count).
    require!(pool.idle_usdc >= amount, CreditPoolError::InsufficientLiquidity);

    // REQ-28: fee fixed now, rounded up (in the pool's favour).
    let fee = mul_div_ceil(amount, pool.fee_bps as u64, BPS_DENOMINATOR as u64)?;
    // REQ-66
    let due_at = now.checked_add(pool.loan_term_secs).ok_or(CreditPoolError::MathOverflow)?;

    // REQ-26: vault -> borrower, the pool PDA signs.
    let pool_id = pool.pool_id.to_le_bytes();
    let seeds: &[&[u8]] = &[POOL_SEED, pool.admin.as_ref(), &pool_id, &[pool.bump]];
    transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.vault.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.borrower_usdc.to_account_info(),
                authority: ctx.accounts.pool.to_account_info(),
            },
            &[seeds],
        ),
        amount,
        ctx.accounts.usdc_mint.decimals,
    )?;

    // REQ-26, REQ-27, REQ-43: value moves from idle to outstanding, V unchanged.
    let pool = &mut ctx.accounts.pool;
    pool.idle_usdc = pool.idle_usdc.checked_sub(amount).ok_or(CreditPoolError::MathOverflow)?;
    pool.total_outstanding =
        pool.total_outstanding.checked_add(amount).ok_or(CreditPoolError::MathOverflow)?;

    // REQ-28, REQ-64, REQ-65, REQ-66
    let loan = &mut ctx.accounts.loan;
    loan.fee = fee;
    loan.status = LoanStatus::Drawn;
    loan.drawn_at = now;
    loan.due_at = due_at;
    Ok(())
}
