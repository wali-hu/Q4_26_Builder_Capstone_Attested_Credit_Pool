use anchor_lang::prelude::*;

use crate::constants::{ROOT_HISTORY, TREE_DEPTH};

/// PDA ["ppool", admin, pool_id LE]. Created by IX-101.
#[account]
#[derive(InitSpace)]
pub struct PrivatePool {
    pub admin: Pubkey,
    pub pool_id: u64,
    pub usdc_mint: Pubkey,
    /// The fund relayer: the only signer of draws and loan notes.
    pub relayer: Pubkey,
    /// Ed25519 key of the collateral attestor; `Pubkey::default()` = unset.
    pub attestor: Pubkey,
    /// x25519 public key every note is encrypted to.
    pub viewing_pubkey: [u8; 32],
    pub max_ltv_bps: u16,
    pub loan_term_secs: i64,
    pub max_attestation_age_secs: i64,
    /// Root of the admin's KYC allowlist tree (big-endian field element); zero = unset.
    pub kyc_root: [u8; 32],
    /// Recorded idle stablecoin (never the vault balance).
    pub idle_usdc: u64,
    pub total_outstanding: u64,
    /// Sum of the shares of all unspent notes.
    pub total_shares: u64,
    pub audit_count: u32,
    pub bump: u8,
    pub tree_bump: u8,
}

impl PrivatePool {
    /// V = recorded idle + outstanding.
    pub fn value(&self) -> Result<u64> {
        self.idle_usdc
            .checked_add(self.total_outstanding)
            .ok_or(error!(crate::error::PrivatePoolError::MathOverflow))
    }
}

/// PDA ["tree", pool]. Incremental Poseidon Merkle tree of note commitments. Zero-copy: a borsh
/// account of this size overflows the 4 KB SBF stack (NOTES.md, 2 Dec).
#[account(zero_copy)]
pub struct NoteTree {
    pub pool: Pubkey,
    pub next_index: u32,
    /// Index in `roots` of the current root.
    pub root_index: u32,
    pub filled_subtrees: [[u8; 32]; TREE_DEPTH],
    pub roots: [[u8; 32]; ROOT_HISTORY],
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, Debug, InitSpace)]
pub enum LoanStatus {
    Drawn,
    Repaid,
    WrittenOff,
}

/// PDA ["loan", pool, loan_commitment]. Created by IX-105. Holds no borrower data.
#[account]
#[derive(InitSpace)]
pub struct LoanRecord {
    pub pool: Pubkey,
    pub commitment: [u8; 32],
    pub principal: u64,
    pub drawn_at: i64,
    pub due_at: i64,
    pub status: LoanStatus,
    pub repaid_amount: u64,
    pub closed_at: i64,
    pub note_posted: bool,
    pub bump: u8,
}

/// PDA ["att", pool, att_commitment]. Its existence refuses a reused attestation.
#[account]
#[derive(InitSpace)]
pub struct AttestationRecord {
    pub pool: Pubkey,
    pub loan_commitment: [u8; 32],
    pub used_at: i64,
    pub bump: u8,
}

/// PDA ["nullifier", pool, nullifier_hash]. Its existence refuses a double spend.
#[account]
#[derive(InitSpace)]
pub struct NullifierRecord {
    pub pool: Pubkey,
    pub spent_at: i64,
    pub bump: u8,
}

/// PDA ["grant", pool, auditor]. Created by IX-109.
#[account]
#[derive(InitSpace)]
pub struct AuditorGrant {
    pub pool: Pubkey,
    pub auditor: Pubkey,
    pub auditor_x25519: [u8; 32],
    #[max_len(128)]
    pub encrypted_viewing_key: Vec<u8>,
    pub granted_at: i64,
    pub bump: u8,
}

/// PDA ["audit", pool, index LE]. Created by IX-110.
#[account]
#[derive(InitSpace)]
pub struct AuditRecord {
    pub pool: Pubkey,
    pub auditor: Pubkey,
    pub index: u32,
    pub report_hash: [u8; 32],
    pub idle_usdc: u64,
    pub total_outstanding: u64,
    pub total_shares: u64,
    pub next_index: u32,
    pub audited_at: i64,
    pub bump: u8,
}

/// Groth16 proof in groth16-solana's byte layout (A negated, big-endian, G2 as c1 || c0).
#[derive(AnchorSerialize, AnchorDeserialize, Clone, PartialEq, Eq, Debug)]
pub struct Groth16Proof {
    pub a: [u8; 64],
    pub b: [u8; 128],
    pub c: [u8; 64],
}
