use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{transfer_checked, Mint, Token, TokenAccount, TransferChecked},
};

use crate::{
    constants::{MAX_NOTE_LEN, NULLIFIER_SEED, POOL_SEED, TREE_SEED, WITHDRAW_DOMAIN},
    error::PrivatePoolError,
    events::{NoteCreated, NoteSpent},
    instructions::deposit::mul_div_floor,
    state::{Groth16Proof, NoteTree, NullifierRecord, PrivatePool},
    vk::WITHDRAW_VK,
    zk::{ctx_hash, fe_u64, insert_leaf, is_known_root, require_field, verify_proof},
};

/// IX-111 (UC-09). Anyone submits a withdraw proof: spends a note (nullifier), pays
/// shares x share value, and inserts the change note.
#[derive(Accounts)]
#[instruction(proof: Groth16Proof, root: [u8; 32], nullifier_hash: [u8; 32])]
pub struct Withdraw<'info> {
    #[account(mut)]
    pub submitter: Signer<'info>,

    #[account(mut, seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()], bump = pool.bump)]
    pub pool: Box<Account<'info, PrivatePool>>,

    #[account(mut, seeds = [TREE_SEED, pool.key().as_ref()], bump = pool.tree_bump)]
    pub tree: AccountLoader<'info, NoteTree>,

    /// REQ-142: double spend refused by `init`.
    #[account(
        init,
        payer = submitter,
        space = 8 + NullifierRecord::INIT_SPACE,
        seeds = [NULLIFIER_SEED, pool.key().as_ref(), &nullifier_hash],
        bump,
    )]
    pub nullifier: Box<Account<'info, NullifierRecord>>,

    #[account(address = pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint).
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ PrivatePoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    #[account(mut, constraint = recipient_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub recipient_usdc: Box<Account<'info, TokenAccount>>,

    /// REQ-147: may be the recipient itself (a fresh wallet that submits its own withdraw).
    /// `dup` lifts Anchor's duplicate-mutable check for this field only; a token account is not
    /// written back by Anchor on exit (not owned by this program), so a duplicate is safe.
    #[account(mut, dup, constraint = fee_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub fee_usdc: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[allow(clippy::too_many_arguments)]
pub fn handler(
    ctx: Context<Withdraw>,
    proof: Groth16Proof,
    root: [u8; 32],
    nullifier_hash: [u8; 32],
    withdraw_shares: u64,
    change_commitment: [u8; 32],
    relayer_fee: u64,
    encrypted_note: Vec<u8>,
) -> Result<()> {
    // REQ-146: nullifier + r would be a second nullifier PDA for the same note.
    require_field(&nullifier_hash)?;
    require_field(&root)?;
    require_field(&change_commitment)?;
    require!(encrypted_note.len() <= MAX_NOTE_LEN, PrivatePoolError::NoteTooLarge);
    // REQ-143: a recent root of THIS pool's tree.
    require!(is_known_root(&*ctx.accounts.tree.load()?, &root), PrivatePoolError::UnknownRoot);

    // REQ-144, REQ-148: payout = floor(w * V / S), rounds against the withdrawer.
    let pool = &ctx.accounts.pool;
    require!(withdraw_shares > 0, PrivatePoolError::ZeroAmount);
    require!(withdraw_shares <= pool.total_shares, PrivatePoolError::InsufficientShares);
    let payout = mul_div_floor(withdraw_shares, pool.value()?, pool.total_shares)?;
    require!(payout > 0, PrivatePoolError::ZeroPayout);
    require!(payout <= pool.idle_usdc, PrivatePoolError::InsufficientLiquidity);
    require!(relayer_fee <= payout, PrivatePoolError::FeeTooHigh);

    // REQ-145: recipient, fee account and fee are bound through ctxHash; w, nullifier and
    // change through the public inputs.
    let pool_key = pool.key();
    let bind = ctx_hash(&[
        WITHDRAW_DOMAIN,
        pool_key.as_ref(),
        ctx.accounts.recipient_usdc.key().as_ref(),
        ctx.accounts.fee_usdc.key().as_ref(),
        &relayer_fee.to_le_bytes(),
    ]);
    let inputs = [root, nullifier_hash, fe_u64(withdraw_shares), change_commitment, bind];
    verify_proof(&proof, &inputs, &WITHDRAW_VK)?;

    // Pay out, the pool PDA signs.
    let pool_id = pool.pool_id.to_le_bytes();
    let seeds: &[&[u8]] = &[POOL_SEED, pool.admin.as_ref(), &pool_id, &[pool.bump]];
    for (to, amount) in [
        (ctx.accounts.recipient_usdc.to_account_info(), payout - relayer_fee),
        (ctx.accounts.fee_usdc.to_account_info(), relayer_fee),
    ] {
        if amount == 0 {
            continue;
        }
        transfer_checked(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.key(),
                TransferChecked {
                    from: ctx.accounts.vault.to_account_info(),
                    mint: ctx.accounts.usdc_mint.to_account_info(),
                    to,
                    authority: ctx.accounts.pool.to_account_info(),
                },
                &[seeds],
            ),
            amount,
            ctx.accounts.usdc_mint.decimals,
        )?;
    }

    let now = Clock::get()?.unix_timestamp;
    let pool = &mut ctx.accounts.pool;
    pool.idle_usdc -= payout; // payout <= idle checked above
    pool.total_shares -= withdraw_shares; // w <= S checked above

    let nf = &mut ctx.accounts.nullifier;
    nf.pool = pool_key;
    nf.spent_at = now;
    nf.bump = ctx.bumps.nullifier;

    // REQ-140, REQ-141: the change note (possibly 0 shares) goes into the next leaf.
    let leaf_index = {
        let mut tree = ctx.accounts.tree.load_mut()?;
        insert_leaf(&mut tree, &change_commitment)?
    };
    emit!(NoteSpent { pool: pool_key, nullifier_hash, withdraw_shares, payout });
    emit!(NoteCreated { pool: pool_key, commitment: change_commitment, leaf_index, encrypted_note });
    Ok(())
}
