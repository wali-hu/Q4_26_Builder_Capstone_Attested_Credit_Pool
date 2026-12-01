use anchor_lang::prelude::*;

use crate::{
    constants::{LOAN_SEED, POOL_SEED},
    error::CreditPoolError,
    state::{Loan, LoanStatus, Pool},
};

/// IX-04. The pool's attestor records the collateral value against the loan's evidence hash.
#[derive(Accounts)]
pub struct AttestCollateral<'info> {
    pub attestor: Signer<'info>,

    /// REQ-15: only this pool's attestor.
    #[account(
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
        has_one = attestor @ CreditPoolError::NotAttestor,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// Seeds from the loan's own stored fields prove it is a real loan PDA of this program;
    /// `has_one = pool` then binds it to THIS pool (REQ-77). Seeds run before has_one, so seeds
    /// built from `pool.key()` would give a generic 2006 instead of WrongPool (F5).
    #[account(
        mut,
        seeds = [LOAN_SEED, loan.pool.as_ref(), loan.borrower.as_ref(), &loan.nonce.to_le_bytes()],
        bump = loan.bump,
        has_one = pool @ CreditPoolError::WrongPool,
    )]
    pub loan: Box<Account<'info, Loan>>,
}

pub fn handler(
    ctx: Context<AttestCollateral>,
    collateral_value: u64,
    evidence_hash: [u8; 32],
) -> Result<()> {
    let loan = &mut ctx.accounts.loan;

    // REQ-18: attest only from Requested (also refuses Drawn, Repaid, WrittenOff).
    require!(loan.status == LoanStatus::Requested, CreditPoolError::AlreadyAttested);
    // REQ-51: the attestor cannot attest their own loan.
    require_keys_neq!(loan.borrower, ctx.accounts.attestor.key(), CreditPoolError::SelfAttestation);
    // REQ-17: the documents reviewed must be the ones the borrower committed to.
    require!(loan.evidence_hash == evidence_hash, CreditPoolError::EvidenceMismatch);
    // REQ-19
    require!(collateral_value > 0, CreditPoolError::ZeroAmount);

    // REQ-16, REQ-47
    loan.collateral_value = collateral_value;
    loan.attested_at = Clock::get()?.unix_timestamp;
    loan.status = LoanStatus::Attested;
    Ok(())
}
