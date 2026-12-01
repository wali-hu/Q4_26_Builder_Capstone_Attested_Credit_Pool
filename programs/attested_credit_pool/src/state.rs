use anchor_lang::prelude::*;

/// PDA ["pool", admin, pool_id.to_le_bytes()]. Created by IX-01.
#[account]
#[derive(InitSpace)]
pub struct Pool {
    pub admin: Pubkey,
    pub pool_id: u64,
    pub usdc_mint: Pubkey,
    pub share_mint: Pubkey,
    pub attestor: Pubkey,
    pub committee: [Pubkey; 5],
    pub committee_len: u8,
    pub threshold: u8,
    pub max_ltv_bps: u16,
    pub fee_bps: u16,
    pub loan_term_secs: i64,
    pub max_attestation_age_secs: i64,
    /// Recorded idle stablecoin (never the vault balance).
    pub idle_usdc: u64,
    /// Principal lent out, not repaid or written off.
    pub total_outstanding: u64,
    pub bump: u8,
    pub share_bump: u8,
}

impl Pool {
    /// V = recorded idle + outstanding. Never the vault balance, so a donation to the vault
    /// does not change the share price (REQ-59).
    pub fn value(&self) -> Result<u64> {
        self.idle_usdc
            .checked_add(self.total_outstanding)
            .ok_or(error!(crate::error::CreditPoolError::MathOverflow))
    }
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, Debug, InitSpace)]
pub enum LoanStatus {
    Requested,
    Attested,
    Drawn,
    Repaid,
    WrittenOff,
}

/// PDA ["loan", pool, borrower, nonce.to_le_bytes()]. Created by IX-03.
#[account]
#[derive(InitSpace)]
pub struct Loan {
    pub pool: Pubkey,
    pub borrower: Pubkey,
    pub nonce: u64,
    pub amount: u64,
    pub evidence_hash: [u8; 32],
    pub collateral_value: u64,
    /// Bitmap: bit i = committee[i] approved.
    pub approvals: u8,
    pub approval_count: u8,
    pub fee: u64,
    pub status: LoanStatus,
    pub requested_at: i64,
    pub attested_at: i64,
    pub drawn_at: i64,
    pub due_at: i64,
    /// Repaid or written off.
    pub closed_at: i64,
    pub bump: u8,
}

/// PDA ["evidence", pool, evidence_hash]. Created by IX-03; its existence refuses a reused hash.
#[account]
#[derive(InitSpace)]
pub struct EvidenceRecord {
    pub pool: Pubkey,
    pub loan: Pubkey,
    pub bump: u8,
}
