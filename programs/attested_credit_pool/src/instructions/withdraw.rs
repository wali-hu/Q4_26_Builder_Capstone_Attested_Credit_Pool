use anchor_lang::{error::ErrorCode as AnchorError, prelude::*};
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{burn, transfer_checked, Burn, Mint, Token, TokenAccount, TransferChecked},
};

use crate::{constants::POOL_SEED, error::CreditPoolError, math::mul_div_floor, state::Pool};

/// IX-08. An investor burns shares and receives their part of the pool value in the stablecoin.
#[derive(Accounts)]
pub struct Withdraw<'info> {
    pub investor: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// REQ-49
    #[account(address = pool.usdc_mint @ CreditPoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    #[account(mut, address = pool.share_mint @ CreditPoolError::WrongPool)]
    pub share_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint); untyped so a fake mint gets WrongMint
    /// (see IX-02). The Token program checks mint and owner in the transfer.
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ CreditPoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    /// REQ-45: the payout can only go to the investor's own account.
    #[account(mut, token::mint = usdc_mint, token::authority = investor)]
    pub investor_usdc: Box<Account<'info, TokenAccount>>,

    /// CHECK: the investor's share account. Untyped for the same reason as the vault: an
    /// investor with no share account who passes a fake mint must still get WrongMint, not
    /// 3012. Owner program, mint and owner are checked at the top of the handler, and the
    /// Token program's burn checks them again.
    #[account(mut)]
    pub investor_shares: UncheckedAccount<'info>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<Withdraw>, shares: u64) -> Result<()> {
    let investor = ctx.accounts.investor.key();

    // The share account must be a classic Token account of this pool's share mint, owned by
    // the signer (same checks `token::mint` / `token::authority` would do).
    let info = ctx.accounts.investor_shares.to_account_info();
    require_keys_eq!(*info.owner, Token::id(), AnchorError::AccountOwnedByWrongProgram);
    let held = TokenAccount::try_deserialize(&mut &info.try_borrow_data()?[..])?;
    require_keys_eq!(held.mint, ctx.accounts.pool.share_mint, AnchorError::ConstraintTokenMint);
    require_keys_eq!(held.owner, investor, AnchorError::ConstraintTokenOwner);

    // REQ-42
    require!(shares > 0, CreditPoolError::ZeroAmount);
    // REQ-41
    require!(held.amount >= shares, CreditPoolError::InsufficientShares);

    // REQ-38: floor(shares * V / S), rounds against the withdrawer. S > 0 here because the
    // investor holds at least `shares` > 0.
    let supply = ctx.accounts.share_mint.supply;
    let value = ctx.accounts.pool.value()?;
    let payout = mul_div_floor(shares, value, supply)?;
    // REQ-71
    require!(payout > 0, CreditPoolError::ZeroPayout);
    // REQ-40: recorded idle, lent-out USDC cannot be withdrawn.
    require!(payout <= ctx.accounts.pool.idle_usdc, CreditPoolError::InsufficientLiquidity);

    // REQ-39: burn the shares (the investor signs).
    burn(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            Burn {
                mint: ctx.accounts.share_mint.to_account_info(),
                from: ctx.accounts.investor_shares.to_account_info(),
                authority: ctx.accounts.investor.to_account_info(),
            },
        ),
        shares,
    )?;

    // REQ-38: vault -> investor, the pool PDA signs.
    let pool = &ctx.accounts.pool;
    let pool_id = pool.pool_id.to_le_bytes();
    let seeds: &[&[u8]] = &[POOL_SEED, pool.admin.as_ref(), &pool_id, &[pool.bump]];
    transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.vault.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.investor_usdc.to_account_info(),
                authority: ctx.accounts.pool.to_account_info(),
            },
            &[seeds],
        ),
        payout,
        ctx.accounts.usdc_mint.decimals,
    )?;

    // REQ-43, REQ-78
    let pool = &mut ctx.accounts.pool;
    pool.idle_usdc = pool.idle_usdc.checked_sub(payout).ok_or(CreditPoolError::MathOverflow)?;
    Ok(())
}
