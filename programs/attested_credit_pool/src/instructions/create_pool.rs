use anchor_lang::prelude::*;
use anchor_spl::{associated_token::AssociatedToken, token::Token};

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-01).
#[derive(Accounts)]
pub struct CreatePool<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    /// CHECK: stub
    pub usdc_mint: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub pool: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub share_mint: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

#[allow(clippy::too_many_arguments)]
pub fn handler(
    _ctx: Context<CreatePool>,
    _pool_id: u64,
    _attestor: Pubkey,
    _committee: Vec<Pubkey>,
    _threshold: u8,
    _max_ltv_bps: u16,
    _fee_bps: u16,
    _loan_term_secs: i64,
    _max_attestation_age_secs: i64,
) -> Result<()> {
    todo!("IX-01 create_pool")
}
