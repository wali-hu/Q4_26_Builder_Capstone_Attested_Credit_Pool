use anchor_lang::prelude::*;
use anchor_spl::token::Token;

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-08).
#[derive(Accounts)]
pub struct Withdraw<'info> {
    pub investor: Signer<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub pool: UncheckedAccount<'info>,
    /// CHECK: stub
    pub usdc_mint: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub share_mint: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub investor_usdc: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub investor_shares: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(_ctx: Context<Withdraw>, _shares: u64) -> Result<()> {
    todo!("IX-08 withdraw")
}
