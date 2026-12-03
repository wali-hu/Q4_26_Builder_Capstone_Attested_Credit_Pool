use anchor_lang::prelude::*;

use crate::{constants::POOL_SEED, error::PrivatePoolError, state::PrivatePool, zk::is_field};

/// IX-102 (UC-02) and IX-103 (UC-03): admin-only settings.
#[derive(Accounts)]
pub struct AdminOnly<'info> {
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
        has_one = admin @ PrivatePoolError::NotAdmin,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,
}

/// REQ-106, REQ-107: a non-zero field element (zero means "unset").
pub fn set_kyc_root(ctx: Context<AdminOnly>, root: [u8; 32]) -> Result<()> {
    require!(root != [0u8; 32] && is_field(&root), PrivatePoolError::InvalidFieldElement);
    ctx.accounts.pool.kyc_root = root;
    Ok(())
}

/// REQ-109, REQ-110: the attestor is a third party, never the admin, the relayer or unset.
pub fn set_attestor(ctx: Context<AdminOnly>, attestor: Pubkey) -> Result<()> {
    let pool = &mut ctx.accounts.pool;
    require!(
        attestor != Pubkey::default() && attestor != pool.admin && attestor != pool.relayer,
        PrivatePoolError::InvalidAttestor
    );
    pool.attestor = attestor;
    Ok(())
}
