use anchor_lang::prelude::*;
use anchor_spl::{associated_token::AssociatedToken, token::Token};

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-02).
#[derive(Accounts)]
pub struct Deposit<'info> {
    #[account(mut)]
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
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn handler(_ctx: Context<Deposit>, _amount: u64) -> Result<()> {
    todo!("IX-02 deposit")
}
