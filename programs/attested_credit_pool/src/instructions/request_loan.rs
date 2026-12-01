use anchor_lang::prelude::*;

use crate::{
    constants::{EVIDENCE_SEED, LOAN_SEED, POOL_SEED},
    error::CreditPoolError,
    state::{EvidenceRecord, Loan, LoanStatus, Pool},
};

/// IX-03. Any wallet requests a loan and commits to the hash of its collateral documents.
#[derive(Accounts)]
#[instruction(nonce: u64, amount: u64, evidence_hash: [u8; 32])]
pub struct RequestLoan<'info> {
    #[account(mut)]
    pub borrower: Signer<'info>,

    /// Read only: requests do not write-lock the pool, so they never contend with each other.
    #[account(
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// One loan per (pool, borrower, nonce); the borrower picks the nonce.
    #[account(
        init,
        payer = borrower,
        space = 8 + Loan::INIT_SPACE,
        seeds = [LOAN_SEED, pool.key().as_ref(), borrower.key().as_ref(), &nonce.to_le_bytes()],
        bump,
    )]
    pub loan: Box<Account<'info, Loan>>,

    /// REQ-61: one evidence hash per pool. A reused hash hits an existing address and the
    /// System program refuses the second `init` with AccountAlreadyInUse.
    #[account(
        init,
        payer = borrower,
        space = 8 + EvidenceRecord::INIT_SPACE,
        seeds = [EVIDENCE_SEED, pool.key().as_ref(), evidence_hash.as_ref()],
        bump,
    )]
    pub evidence: Box<Account<'info, EvidenceRecord>>,

    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<RequestLoan>,
    nonce: u64,
    amount: u64,
    evidence_hash: [u8; 32],
) -> Result<()> {
    // REQ-14
    require!(amount > 0, CreditPoolError::ZeroAmount);

    let pool = ctx.accounts.pool.key();
    let loan_key = ctx.accounts.loan.key();
    let now = Clock::get()?.unix_timestamp;

    // REQ-13, REQ-62: status Requested, everything else empty until the next steps fill it.
    ctx.accounts.loan.set_inner(Loan {
        pool,
        borrower: ctx.accounts.borrower.key(),
        nonce,
        amount,
        evidence_hash,
        collateral_value: 0,
        approvals: 0,
        approval_count: 0,
        fee: 0,
        status: LoanStatus::Requested,
        requested_at: now,
        attested_at: 0,
        drawn_at: 0,
        due_at: 0,
        closed_at: 0,
        bump: ctx.bumps.loan,
    });
    ctx.accounts.evidence.set_inner(EvidenceRecord { pool, loan: loan_key, bump: ctx.bumps.evidence });
    Ok(())
}
