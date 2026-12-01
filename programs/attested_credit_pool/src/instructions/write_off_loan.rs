use anchor_lang::prelude::*;

use crate::{
    constants::{LOAN_SEED, POOL_SEED},
    error::CreditPoolError,
    state::{Loan, LoanStatus, Pool},
};

/// IX-09. The fund admin writes off a drawn loan after its due date. No USDC moves: the loss
/// is recorded by taking the principal out of the pool value, so the share price falls.
#[derive(Accounts)]
pub struct WriteOffLoan<'info> {
    pub admin: Signer<'info>,

    /// REQ-72: only this pool's admin.
    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
        has_one = admin @ CreditPoolError::NotAdmin,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// Real loan PDA of THIS pool (REQ-77), see IX-04.
    #[account(
        mut,
        seeds = [LOAN_SEED, loan.pool.as_ref(), loan.borrower.as_ref(), &loan.nonce.to_le_bytes()],
        bump = loan.bump,
        has_one = pool @ CreditPoolError::WrongPool,
    )]
    pub loan: Box<Account<'info, Loan>>,
}

pub fn handler(ctx: Context<WriteOffLoan>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let loan = &mut ctx.accounts.loan;

    // REQ-76: only a Drawn loan (Requested, Attested, Repaid, WrittenOff refused).
    require!(loan.status == LoanStatus::Drawn, CreditPoolError::LoanNotDrawn);
    // REQ-75 (F3): the due second still belongs to the borrower.
    require!(now > loan.due_at, CreditPoolError::NotYetDue);

    // REQ-73, REQ-43: the principal leaves the pool value.
    let pool = &mut ctx.accounts.pool;
    pool.total_outstanding =
        pool.total_outstanding.checked_sub(loan.amount).ok_or(CreditPoolError::MathOverflow)?;

    // REQ-74
    loan.status = LoanStatus::WrittenOff;
    loan.closed_at = now;
    Ok(())
}
