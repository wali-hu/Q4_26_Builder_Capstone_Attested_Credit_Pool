//! Checked integer math in u128. Every rounding favours the pool (docs/SPEC.md REQ-11, 28, 38).
use anchor_lang::prelude::*;

use crate::error::CreditPoolError;

/// floor(a * b / c). Used for shares on deposit (REQ-11) and the payout on withdraw (REQ-38).
pub fn mul_div_floor(a: u64, b: u64, c: u64) -> Result<u64> {
    require!(c > 0, CreditPoolError::MathOverflow);
    let q = (a as u128) * (b as u128) / (c as u128);
    u64::try_from(q).map_err(|_| error!(CreditPoolError::MathOverflow))
}

/// ceil(a * b / c). Used for the loan fee (REQ-28).
pub fn mul_div_ceil(a: u64, b: u64, c: u64) -> Result<u64> {
    require!(c > 0, CreditPoolError::MathOverflow);
    let c = c as u128;
    let q = ((a as u128) * (b as u128)).div_ceil(c);
    u64::try_from(q).map_err(|_| error!(CreditPoolError::MathOverflow))
}
