use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{transfer_checked, Mint, Token, TokenAccount, TransferChecked},
};

use crate::{
    constants::{MAX_NOTE_LEN, POOL_SEED, TREE_SEED},
    error::PrivatePoolError,
    events::NoteCreated,
    state::{NoteTree, PrivatePool},
    zk::{fe_u64, insert_leaf, poseidon, require_field},
};

/// IX-104 (UC-04). An investor deposits USDC; the program computes the shares and inserts the
/// note commitment H(shares, inner) into the pool's tree.
#[derive(Accounts)]
pub struct Deposit<'info> {
    pub investor: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(mut, seeds = [TREE_SEED, pool.key().as_ref()], bump = pool.tree_bump)]
    pub tree: AccountLoader<'info, NoteTree>,

    /// REQ-118
    #[account(address = pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint); the Token program checks it in the transfer.
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ PrivatePoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    #[account(
        mut,
        token::authority = investor,
        constraint = investor_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint,
    )]
    pub investor_usdc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handler(ctx: Context<Deposit>, amount: u64, inner: [u8; 32], encrypted_note: Vec<u8>, expected_shares: u64) -> Result<()> {
    require!(amount > 0, PrivatePoolError::ZeroAmount); // REQ-114
    require_field(&inner)?; // REQ-115
    require!(encrypted_note.len() <= MAX_NOTE_LEN, PrivatePoolError::NoteTooLarge); // REQ-116

    // Shares are computed here, on-chain, so the note cannot claim more than was paid (2.4).
    let pool = &ctx.accounts.pool;
    let supply = pool.total_shares; // S
    let value = pool.value()?; // V
    let shares = if supply == 0 {
        amount // REQ-112: first deposit 1:1
    } else {
        require!(value > 0, PrivatePoolError::PoolValueZero); // REQ-114
        mul_div_floor(amount, supply, value)? // REQ-113: rounds against the depositor
    };
    require!(shares > 0, PrivatePoolError::ZeroShares);
    // REQ-155: the client's note commits to the shares it predicted; refuse if the pool moved since.
    require!(shares == expected_shares, PrivatePoolError::SharesMoved);

    // commitment = H(shares, inner); inner = H(n, r) was made in the browser.
    let commitment = poseidon(&[&fe_u64(shares), &inner])?;
    let leaf_index = {
        let mut tree = ctx.accounts.tree.load_mut()?;
        insert_leaf(&mut tree, &commitment)? // REQ-117 TreeFull inside
    };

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

    let pool = &mut ctx.accounts.pool;
    pool.idle_usdc = pool.idle_usdc.checked_add(amount).ok_or(PrivatePoolError::MathOverflow)?;
    pool.total_shares = pool.total_shares.checked_add(shares).ok_or(PrivatePoolError::MathOverflow)?;
    emit!(NoteCreated { pool: pool.key(), commitment, leaf_index, encrypted_note });
    Ok(())
}

/// floor(a * b / c) in u128; errors if c = 0 or the result does not fit u64.
pub fn mul_div_floor(a: u64, b: u64, c: u64) -> Result<u64> {
    require!(c > 0, PrivatePoolError::MathOverflow);
    u64::try_from((a as u128) * (b as u128) / (c as u128)).map_err(|_| error!(PrivatePoolError::MathOverflow))
}
