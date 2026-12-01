use anchor_lang::prelude::*;

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-09).
#[derive(Accounts)]
pub struct WriteOffLoan<'info> {
    pub admin: Signer<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub pool: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub loan: UncheckedAccount<'info>,
}

pub fn handler(_ctx: Context<WriteOffLoan>) -> Result<()> {
    todo!("IX-09 write_off_loan")
}
