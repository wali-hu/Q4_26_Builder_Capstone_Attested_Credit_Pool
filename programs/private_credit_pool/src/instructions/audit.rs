use anchor_lang::prelude::*;

use crate::{
    constants::{AUDIT_SEED, GRANT_SEED, MAX_VIEWING_KEY_BLOB, POOL_SEED, TREE_SEED},
    error::PrivatePoolError,
    events::AuditorGranted,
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

/// REQ-138: the viewing key travels encrypted to the auditor's x25519 key; the grant and its
/// time are public, so investors can see who can read the pool.
pub fn grant_auditor(
    ctx: Context<GrantAuditor>,
    auditor: Pubkey,
    auditor_x25519: [u8; 32],
    encrypted_viewing_key: Vec<u8>,
) -> Result<()> {
    require!(encrypted_viewing_key.len() <= MAX_VIEWING_KEY_BLOB, PrivatePoolError::NoteTooLarge);
    let now = Clock::get()?.unix_timestamp;
    let pool = ctx.accounts.pool.key();
    let g = &mut ctx.accounts.grant;
    g.pool = pool;
    g.auditor = auditor;
    g.auditor_x25519 = auditor_x25519;
    g.encrypted_viewing_key = encrypted_viewing_key;
    g.granted_at = now;
    g.bump = ctx.bumps.grant;
    emit!(AuditorGranted { pool, auditor, granted_at: now });
    Ok(())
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

/// REQ-139: the signer must hold THIS pool's grant. The record keeps a snapshot of the public
/// totals the report was checked against.
pub fn record_audit(ctx: Context<RecordAudit>, report_hash: [u8; 32]) -> Result<()> {
    let pool_key = ctx.accounts.pool.key();
    let auditor = ctx.accounts.auditor.key();
    let (expected, _) = Pubkey::find_program_address(&[GRANT_SEED, pool_key.as_ref(), auditor.as_ref()], &crate::ID);
    let info = ctx.accounts.grant.to_account_info();
    require!(info.key() == expected && *info.owner == crate::ID, PrivatePoolError::NotAuditor);
    let grant = {
        let data = info.try_borrow_data()?;
        AuditorGrant::try_deserialize(&mut &data[..]).map_err(|_| error!(PrivatePoolError::NotAuditor))?
    };
    require!(grant.pool == pool_key && grant.auditor == auditor, PrivatePoolError::NotAuditor);

    let next_index = ctx.accounts.tree.load()?.next_index;
    let now = Clock::get()?.unix_timestamp;
    let pool = &mut ctx.accounts.pool;
    let a = &mut ctx.accounts.audit;
    a.pool = pool_key;
    a.auditor = auditor;
    a.index = pool.audit_count;
    a.report_hash = report_hash;
    a.idle_usdc = pool.idle_usdc;
    a.total_outstanding = pool.total_outstanding;
    a.total_shares = pool.total_shares;
    a.next_index = next_index;
    a.audited_at = now;
    a.bump = ctx.bumps.audit;
    pool.audit_count = pool.audit_count.checked_add(1).ok_or(PrivatePoolError::MathOverflow)?;
    Ok(())
}
