use anchor_lang::prelude::*;

use crate::{constants::POOL_SEED, error::PrivatePoolError, state::PrivatePool};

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

pub fn set_kyc_root(_ctx: Context<AdminOnly>, _root: [u8; 32]) -> Result<()> {
    todo!("IX-102 set_kyc_root")
}

pub fn set_attestor(_ctx: Context<AdminOnly>, _attestor: Pubkey) -> Result<()> {
    todo!("IX-103 set_attestor")
}
