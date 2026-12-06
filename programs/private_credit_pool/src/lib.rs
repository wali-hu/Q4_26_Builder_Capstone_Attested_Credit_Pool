//! Private Credit Pool (spec: docs/SPEC-v2.md).
//! A USDC lending pool where a borrower proves in zero knowledge (Groth16) that it is on the
//! fund's KYC allowlist and that its loan is within the LTV limit of an attested collateral
//! value, and investors hold their pool shares as private notes in a Poseidon Merkle tree.
#![allow(unexpected_cfgs)]
#![allow(ambiguous_glob_reexports)]

pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod state;
pub mod vk;
pub mod zeros;
pub mod zk;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::Groth16Proof;

declare_id!("EXB4gXKedBYu7UKvYvifdq4K9fARbeZyALroQUdUftjJ");

#[program]
pub mod private_credit_pool {
    use super::*;

    /// IX-101 (UC-01)
    pub fn create_pool(
        ctx: Context<CreatePool>,
        pool_id: u64,
        relayer: Pubkey,
        viewing_pubkey: [u8; 32],
        max_ltv_bps: u16,
        loan_term_secs: i64,
        max_attestation_age_secs: i64,
    ) -> Result<()> {
        instructions::create_pool::handler(
            ctx,
            pool_id,
            relayer,
            viewing_pubkey,
            max_ltv_bps,
            loan_term_secs,
            max_attestation_age_secs,
        )
    }

    /// IX-102 (UC-02)
    pub fn set_kyc_root(ctx: Context<AdminOnly>, root: [u8; 32]) -> Result<()> {
        instructions::admin::set_kyc_root(ctx, root)
    }

    /// IX-103 (UC-03)
    pub fn set_attestor(ctx: Context<AdminOnly>, attestor: Pubkey) -> Result<()> {
        instructions::admin::set_attestor(ctx, attestor)
    }

    /// IX-104 (UC-04)
    pub fn deposit(
        ctx: Context<Deposit>,
        amount: u64,
        inner: [u8; 32],
        encrypted_note: Vec<u8>,
        expected_shares: u64,
    ) -> Result<()> {
        instructions::deposit::handler(ctx, amount, inner, encrypted_note, expected_shares)
    }

    /// IX-105 (UC-05). `att_commitment` must equal the one in the signed Ed25519 message; it is
    /// an argument only because it is a seed of the attestation record.
    pub fn draw_loan(
        ctx: Context<DrawLoan>,
        proof: Groth16Proof,
        amount: u64,
        loan_commitment: [u8; 32],
        att_commitment: [u8; 32],
    ) -> Result<()> {
        instructions::draw_loan::handler(ctx, proof, amount, loan_commitment, att_commitment)
    }

    /// IX-106 (UC-05)
    pub fn post_loan_note(ctx: Context<PostLoanNote>, encrypted_note: Vec<u8>) -> Result<()> {
        instructions::loan_admin::post_loan_note(ctx, encrypted_note)
    }

    /// IX-107 (UC-06)
    pub fn repay_loan(ctx: Context<RepayLoan>, amount: u64) -> Result<()> {
        instructions::loan_admin::repay_loan(ctx, amount)
    }

    /// IX-108
    pub fn write_off_loan(ctx: Context<WriteOffLoan>) -> Result<()> {
        instructions::loan_admin::write_off_loan(ctx)
    }

    /// IX-109 (UC-07)
    pub fn grant_auditor(
        ctx: Context<GrantAuditor>,
        auditor: Pubkey,
        auditor_x25519: [u8; 32],
        encrypted_viewing_key: Vec<u8>,
    ) -> Result<()> {
        instructions::audit::grant_auditor(ctx, auditor, auditor_x25519, encrypted_viewing_key)
    }

    /// IX-110 (UC-08)
    pub fn record_audit(ctx: Context<RecordAudit>, report_hash: [u8; 32]) -> Result<()> {
        instructions::audit::record_audit(ctx, report_hash)
    }

    /// IX-111 (UC-09)
    #[allow(clippy::too_many_arguments)]
    pub fn withdraw(
        ctx: Context<Withdraw>,
        proof: Groth16Proof,
        root: [u8; 32],
        nullifier_hash: [u8; 32],
        withdraw_shares: u64,
        change_commitment: [u8; 32],
        relayer_fee: u64,
        encrypted_note: Vec<u8>,
    ) -> Result<()> {
        instructions::withdraw::handler(
            ctx,
            proof,
            root,
            nullifier_hash,
            withdraw_shares,
            change_commitment,
            relayer_fee,
            encrypted_note,
        )
    }
}
