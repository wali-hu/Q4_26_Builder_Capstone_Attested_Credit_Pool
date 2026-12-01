use anchor_lang::prelude::*;

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-03).
#[derive(Accounts)]
pub struct RequestLoan<'info> {
    #[account(mut)]
    pub borrower: Signer<'info>,
    /// CHECK: stub
    pub pool: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub loan: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub evidence: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

pub fn handler(
    _ctx: Context<RequestLoan>,
    _nonce: u64,
    _amount: u64,
    _evidence_hash: [u8; 32],
) -> Result<()> {
    todo!("IX-03 request_loan")
}
