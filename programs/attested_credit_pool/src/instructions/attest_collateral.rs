use anchor_lang::prelude::*;

// STUB (Day 2): account list and flags only; constraints and logic come in BUILD (IX-04).
#[derive(Accounts)]
pub struct AttestCollateral<'info> {
    pub attestor: Signer<'info>,
    /// CHECK: stub
    pub pool: UncheckedAccount<'info>,
    /// CHECK: stub
    #[account(mut)]
    pub loan: UncheckedAccount<'info>,
}

pub fn handler(
    _ctx: Context<AttestCollateral>,
    _collateral_value: u64,
    _evidence_hash: [u8; 32],
) -> Result<()> {
    todo!("IX-04 attest_collateral")
}
