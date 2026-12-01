use anchor_lang::prelude::*;

use crate::{
    constants::{LOAN_SEED, POOL_SEED},
    error::CreditPoolError,
    state::{Loan, LoanStatus, Pool},
};

/// IX-05. A committee member approves an attested loan, once per member.
#[derive(Accounts)]
pub struct ApproveLoan<'info> {
    pub member: Signer<'info>,

    #[account(
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// Real loan PDA (own seeds) of THIS pool (has_one), see IX-04.
    #[account(
        mut,
        seeds = [LOAN_SEED, loan.pool.as_ref(), loan.borrower.as_ref(), &loan.nonce.to_le_bytes()],
        bump = loan.bump,
        has_one = pool @ CreditPoolError::WrongPool,
    )]
    pub loan: Box<Account<'info, Loan>>,
}

pub fn handler(ctx: Context<ApproveLoan>) -> Result<()> {
    let pool = &ctx.accounts.pool;
    let member = ctx.accounts.member.key();

    // REQ-20: the signer's slot in the committee is its bit in the approvals bitmap.
    let index = pool.committee[..pool.committee_len as usize]
        .iter()
        .position(|m| *m == member)
        .ok_or(CreditPoolError::NotCommitteeMember)?;

    let loan = &mut ctx.accounts.loan;
    // REQ-23 (not yet attested), REQ-24 and REQ-63 (approval only from Attested).
    match loan.status {
        LoanStatus::Attested => {}
        LoanStatus::Requested => return err!(CreditPoolError::NotAttested),
        _ => return err!(CreditPoolError::InvalidLoanStatus),
    }
    // REQ-50: a member cannot approve their own loan.
    require_keys_neq!(loan.borrower, member, CreditPoolError::SelfApproval);
    // REQ-22: once per member.
    let bit = 1u8 << index;
    require!(loan.approvals & bit == 0, CreditPoolError::AlreadyApproved);

    // REQ-21
    loan.approvals |= bit;
    loan.approval_count = loan.approval_count.checked_add(1).ok_or(CreditPoolError::MathOverflow)?;
    Ok(())
}
