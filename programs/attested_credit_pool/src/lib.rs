//! Attested Credit Pool (spec: docs/SPEC.md, source SPEC-final.md Section 1).
//! A USDC lending pool: a loan pays out only after the pool's attestor attested the collateral
//! against the loan's evidence hash, the committee approved it up to the threshold, and the
//! program checked the LTV and the age of the attestation.
#![allow(unexpected_cfgs)]

pub mod constants;
pub mod error;
pub mod instructions;
pub mod math;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;

declare_id!("GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm");

#[program]
pub mod attested_credit_pool {
    use super::*;

    /// IX-01: fund admin opens a pool with fixed settings.
    #[allow(clippy::too_many_arguments)]
    pub fn create_pool(
        ctx: Context<CreatePool>,
        pool_id: u64,
        attestor: Pubkey,
        committee: Vec<Pubkey>,
        threshold: u8,
        max_ltv_bps: u16,
        fee_bps: u16,
        loan_term_secs: i64,
        max_attestation_age_secs: i64,
    ) -> Result<()> {
        instructions::create_pool::handler(
            ctx,
            pool_id,
            attestor,
            committee,
            threshold,
            max_ltv_bps,
            fee_bps,
            loan_term_secs,
            max_attestation_age_secs,
        )
    }

    /// IX-02: investor deposits the stablecoin for shares.
    pub fn deposit(ctx: Context<Deposit>, amount: u64) -> Result<()> {
        instructions::deposit::handler(ctx, amount)
    }

    /// IX-03: any wallet requests a loan with an evidence hash.
    pub fn request_loan(
        ctx: Context<RequestLoan>,
        nonce: u64,
        amount: u64,
        evidence_hash: [u8; 32],
    ) -> Result<()> {
        instructions::request_loan::handler(ctx, nonce, amount, evidence_hash)
    }

    /// IX-04: the pool's attestor records the collateral value.
    pub fn attest_collateral(
        ctx: Context<AttestCollateral>,
        collateral_value: u64,
        evidence_hash: [u8; 32],
    ) -> Result<()> {
        instructions::attest_collateral::handler(ctx, collateral_value, evidence_hash)
    }

    /// IX-05: a committee member approves an attested loan.
    pub fn approve_loan(ctx: Context<ApproveLoan>) -> Result<()> {
        instructions::approve_loan::handler(ctx)
    }

    /// IX-06: the borrower draws an approved loan.
    pub fn draw_loan(ctx: Context<DrawLoan>) -> Result<()> {
        instructions::draw_loan::handler(ctx)
    }

    /// IX-07: the borrower repays principal plus the fee.
    pub fn repay_loan(ctx: Context<RepayLoan>) -> Result<()> {
        instructions::repay_loan::handler(ctx)
    }

    /// IX-08: investor burns shares for the stablecoin.
    pub fn withdraw(ctx: Context<Withdraw>, shares: u64) -> Result<()> {
        instructions::withdraw::handler(ctx, shares)
    }

    /// IX-09: fund admin writes off an overdue loan.
    pub fn write_off_loan(ctx: Context<WriteOffLoan>) -> Result<()> {
        instructions::write_off_loan::handler(ctx)
    }
}
