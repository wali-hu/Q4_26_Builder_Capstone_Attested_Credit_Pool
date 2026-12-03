use anchor_lang::prelude::*;

#[event]
pub struct NoteCreated {
    pub pool: Pubkey,
    pub commitment: [u8; 32],
    pub leaf_index: u32,
    pub encrypted_note: Vec<u8>,
}

#[event]
pub struct LoanDrawn {
    pub pool: Pubkey,
    pub loan_commitment: [u8; 32],
    pub amount: u64,
    pub due_at: i64,
}

#[event]
pub struct LoanNotePosted {
    pub pool: Pubkey,
    pub loan_commitment: [u8; 32],
    pub encrypted_note: Vec<u8>,
}

#[event]
pub struct NoteSpent {
    pub pool: Pubkey,
    pub nullifier_hash: [u8; 32],
    pub withdraw_shares: u64,
    pub payout: u64,
}

#[event]
pub struct AuditorGranted {
    pub pool: Pubkey,
    pub auditor: Pubkey,
    pub granted_at: i64,
}
