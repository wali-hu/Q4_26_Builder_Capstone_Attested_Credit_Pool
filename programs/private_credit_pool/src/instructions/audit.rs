use anchor_lang::prelude::*;

use crate::{
    constants::{AUDIT_SEED, GRANT_SEED, POOL_SEED, TREE_SEED},
    error::PrivatePoolError,
    state::{AuditRecord, AuditorGrant, NoteTree, PrivatePool},
};

/// IX-109 (UC-07): the admin records that an auditor received the viewing key, and when.
#[derive(Accounts)]
#[instruction(auditor: Pubkey)]
pub struct GrantAuditor<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
        has_one = admin @ PrivatePoolError::NotAdmin,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(
        init,
        payer = admin,
        space = 8 + AuditorGrant::INIT_SPACE,
        seeds = [GRANT_SEED, pool.key().as_ref(), auditor.as_ref()],
        bump,
    )]
    pub grant: Box<Account<'info, AuditorGrant>>,

    pub system_program: Program<'info, System>,
}

pub fn grant_auditor(
    _ctx: Context<GrantAuditor>,
    _auditor: Pubkey,
    _auditor_x25519: [u8; 32],
    _encrypted_viewing_key: Vec<u8>,
) -> Result<()> {
    todo!("IX-109 grant_auditor")
}

/// IX-110 (UC-08): a granted auditor records a signed audit with a snapshot of the pool.
#[derive(Accounts)]
pub struct RecordAudit<'info> {
    #[account(mut)]
    pub auditor: Signer<'info>,

    #[account(mut, seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()], bump = pool.bump)]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(seeds = [TREE_SEED, pool.key().as_ref()], bump = pool.tree_bump)]
    pub tree: AccountLoader<'info, NoteTree>,

    /// CHECK: must be this pool's grant for the signer; checked in the handler so a missing or
    /// foreign grant gives NotAuditor (REQ-139).
    pub grant: UncheckedAccount<'info>,

    #[account(
        init,
        payer = auditor,
        space = 8 + AuditRecord::INIT_SPACE,
        seeds = [AUDIT_SEED, pool.key().as_ref(), &pool.audit_count.to_le_bytes()],
        bump,
    )]
    pub audit: Box<Account<'info, AuditRecord>>,

    pub system_program: Program<'info, System>,
}

pub fn record_audit(_ctx: Context<RecordAudit>, _report_hash: [u8; 32]) -> Result<()> {
    let _ = PrivatePoolError::NotAuditor;
    todo!("IX-110 record_audit")
}
