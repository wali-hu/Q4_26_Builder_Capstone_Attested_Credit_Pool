use anchor_lang::prelude::*;

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-05).
#[derive(Accounts)]
pub struct ApproveLoan<'info> {
    pub member: Signer<'info>,
    /// CHECK: stub
    pub pool: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub loan: UncheckedAccount<'info>,
}

pub fn handler(_ctx: Context<ApproveLoan>) -> Result<()> {
    todo!("IX-05 approve_loan")
}
