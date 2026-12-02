use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::{get_associated_token_address, AssociatedToken},
    token::{mint_to, transfer_checked, Mint, MintTo, Token, TokenAccount, TransferChecked},
};

use crate::{constants::POOL_SEED, error::CreditPoolError, math::mul_div_floor, state::Pool};

/// IX-02. An investor deposits the stablecoin and receives pool shares.
#[derive(Accounts)]
pub struct Deposit<'info> {
    #[account(mut)]
    pub investor: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, Pool>>,

    /// REQ-49: only the pool's own stablecoin. Checked before the vault and user accounts.
    #[account(address = pool.usdc_mint @ CreditPoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    #[account(mut, address = pool.share_mint @ CreditPoolError::WrongPool)]
    pub share_mint: Box<Account<'info, Mint>>,

    /// CHECK: the exact address ATA(pool, pool.usdc_mint), created in IX-01. Not deserialized
    /// here because Anchor deserializes every typed account before any constraint runs: with a
    /// typed vault, a fake mint (whose vault does not exist) would fail with 3012 instead of
    /// WrongMint. The Token program checks mint and owner again in the transfer.
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ CreditPoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    #[account(mut, token::mint = usdc_mint, token::authority = investor)]
    pub investor_usdc: Box<Account<'info, TokenAccount>>,

    /// Created on the first deposit (the investor pays the rent).
    #[account(
        init_if_needed,
        payer = investor,
        associated_token::mint = share_mint,
        associated_token::authority = investor,
        associated_token::token_program = token_program,
    )]
    pub investor_shares: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<Deposit>, amount: u64) -> Result<()> {
    // REQ-12
    require!(amount > 0, CreditPoolError::ZeroAmount);

    let supply = ctx.accounts.share_mint.supply; // S
    let value = ctx.accounts.pool.value()?; // V (recorded, REQ-59)
    let shares = if supply == 0 {
        // REQ-10: first deposit, 1:1.
        amount
    } else {
        // REQ-80: shares outstanding but nothing left to price them against.
        require!(value > 0, CreditPoolError::PoolValueZero);
        // REQ-11: floor(amount * S / V), rounds against the depositor.
        mul_div_floor(amount, supply, value)?
    };
    // REQ-58
    require!(shares > 0, CreditPoolError::ZeroShares);

    // Investor -> vault (investor signs).
    transfer_checked(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.investor_usdc.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.vault.to_account_info(),
                authority: ctx.accounts.investor.to_account_info(),
            },
        ),
        amount,
        ctx.accounts.usdc_mint.decimals,
    )?;

    // Shares -> investor (pool PDA signs as mint authority).
    let pool = &ctx.accounts.pool;
    let pool_id = pool.pool_id.to_le_bytes();
    let seeds: &[&[u8]] = &[POOL_SEED, pool.admin.as_ref(), &pool_id, &[pool.bump]];
    mint_to(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            MintTo {
                mint: ctx.accounts.share_mint.to_account_info(),
                to: ctx.accounts.investor_shares.to_account_info(),
                authority: ctx.accounts.pool.to_account_info(),
            },
            &[seeds],
        ),
        shares,
    )?;

    // REQ-43, REQ-78: recorded idle grows by exactly what entered the vault.
    let pool = &mut ctx.accounts.pool;
    pool.idle_usdc = pool.idle_usdc.checked_add(amount).ok_or(CreditPoolError::MathOverflow)?;
    Ok(())
}
