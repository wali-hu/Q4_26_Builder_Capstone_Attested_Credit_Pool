use anchor_lang::prelude::*;
use anchor_spl::token::Token;

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-07).
#[derive(Accounts)]
pub struct RepayLoan<'info> {
    pub borrower: Signer<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub pool: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub loan: UncheckedAccount<'info>,
    /// CHECK: stub
    pub usdc_mint: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub borrower_usdc: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

pub fn handler(_ctx: Context<RepayLoan>) -> Result<()> {
    todo!("IX-07 repay_loan")
}
