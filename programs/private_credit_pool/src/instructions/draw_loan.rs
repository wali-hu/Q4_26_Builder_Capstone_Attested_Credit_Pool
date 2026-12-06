use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::get_associated_token_address,
    token::{transfer_checked, Mint, Token, TokenAccount, TransferChecked},
};

use crate::{
    constants::{ATT_SEED, DRAW_DOMAIN, LOAN_SEED, POOL_SEED},
    error::PrivatePoolError,
    events::LoanDrawn,
    state::{AttestationRecord, Groth16Proof, LoanRecord, LoanStatus, PrivatePool},
    vk::DRAW_VK,
    zk::{check_attestation_message, ctx_hash, fe_u64, read_attestation, require_field, verify_proof},
};

/// IX-105 (UC-05). The fund relayer submits a borrower's private draw: Ed25519 attestation
/// right before this instruction + a Groth16 proof of KYC and LTV. Pays a fresh address.
#[derive(Accounts)]
#[instruction(proof: Groth16Proof, amount: u64, loan_commitment: [u8; 32], att_commitment: [u8; 32])]
pub struct DrawLoan<'info> {
    /// REQ-120
    #[account(mut, address = pool.relayer @ PrivatePoolError::NotRelayer)]
    pub relayer: Signer<'info>,

    #[account(
        mut,
        seeds = [POOL_SEED, pool.admin.as_ref(), &pool.pool_id.to_le_bytes()],
        bump = pool.bump,
    )]
    pub pool: Box<Account<'info, PrivatePool>>,

    /// REQ-129: a loan commitment is used once.
    #[account(
        init,
        payer = relayer,
        space = 8 + LoanRecord::INIT_SPACE,
        seeds = [LOAN_SEED, pool.key().as_ref(), &loan_commitment],
        bump,
    )]
    pub loan: Box<Account<'info, LoanRecord>>,

    /// REQ-128: an attestation is used once.
    #[account(
        init,
        payer = relayer,
        space = 8 + AttestationRecord::INIT_SPACE,
        seeds = [ATT_SEED, pool.key().as_ref(), &att_commitment],
        bump,
    )]
    pub attestation: Box<Account<'info, AttestationRecord>>,

    #[account(address = pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub usdc_mint: Box<Account<'info, Mint>>,

    /// CHECK: exact address ATA(pool, pool.usdc_mint).
    #[account(
        mut,
        address = get_associated_token_address(&pool.key(), &pool.usdc_mint) @ PrivatePoolError::WrongPool,
    )]
    pub vault: UncheckedAccount<'info>,

    /// REQ-132: any owner (a fresh address), but the pool's stablecoin.
    #[account(mut, constraint = recipient_usdc.mint == pool.usdc_mint @ PrivatePoolError::WrongMint)]
    pub recipient_usdc: Box<Account<'info, TokenAccount>>,

    /// CHECK: address pinned to the instructions sysvar (Ed25519 introspection).
    #[account(address = solana_instructions_sysvar::ID)]
    pub instructions: UncheckedAccount<'info>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<DrawLoan>,
    proof: Groth16Proof,
    amount: u64,
    loan_commitment: [u8; 32],
    att_commitment: [u8; 32],
) -> Result<()> {
    let pool = &ctx.accounts.pool;
    let pool_key = pool.key();
    let now = Clock::get()?.unix_timestamp;

    // REQ-121: the pool must be set up.
    require!(pool.kyc_root != [0u8; 32], PrivatePoolError::KycRootNotSet);
    require!(pool.attestor != Pubkey::default(), PrivatePoolError::AttestorNotSet);
    // REQ-122
    require!(amount > 0, PrivatePoolError::ZeroAmount);
    require!(amount <= pool.idle_usdc, PrivatePoolError::InsufficientLiquidity);

    // REQ-123..127: the attestor's signature, checked by the Ed25519 precompile right before us.
    let att = read_attestation(&ctx.accounts.instructions.to_account_info())?;
    require!(att.signer == pool.attestor.to_bytes(), PrivatePoolError::WrongAttestor);
    check_attestation_message(&att.message, &pool_key, &att_commitment, now, pool.max_attestation_age_secs)?;

    // REQ-131: both commitments are PDA seeds, so x and x + r must not both be accepted.
    require_field(&loan_commitment)?;
    require_field(&att_commitment)?;

    // REQ-130: every public input comes from the pool, the signed message or the accounts;
    // only amount and loan_commitment come from the caller, and both are inside the proof.
    let ctx_hash = ctx_hash(&[DRAW_DOMAIN, pool_key.as_ref(), ctx.accounts.recipient_usdc.key().as_ref()]);
    let inputs = [
        pool.kyc_root,
        fe_u64(pool.max_ltv_bps as u64),
        fe_u64(amount),
        att_commitment,
        loan_commitment,
        ctx_hash,
    ];
    verify_proof(&proof, &inputs, &DRAW_VK)?;

    // Vault -> fresh payout address, the pool PDA signs.
    let pool_id = pool.pool_id.to_le_bytes();
    let seeds: &[&[u8]] = &[POOL_SEED, pool.admin.as_ref(), &pool_id, &[pool.bump]];
    transfer_checked(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.vault.to_account_info(),
                mint: ctx.accounts.usdc_mint.to_account_info(),
                to: ctx.accounts.recipient_usdc.to_account_info(),
                authority: ctx.accounts.pool.to_account_info(),
            },
            &[seeds],
        ),
        amount,
        ctx.accounts.usdc_mint.decimals,
    )?;

    let pool = &mut ctx.accounts.pool;
    let due_at = now.checked_add(pool.loan_term_secs).ok_or(PrivatePoolError::MathOverflow)?;
    pool.idle_usdc -= amount; // amount <= idle checked above
    pool.total_outstanding = pool.total_outstanding.checked_add(amount).ok_or(PrivatePoolError::MathOverflow)?;

    let loan = &mut ctx.accounts.loan;
    loan.pool = pool_key;
    loan.commitment = loan_commitment;
    loan.principal = amount;
    loan.drawn_at = now;
    loan.due_at = due_at;
    loan.status = LoanStatus::Drawn;
    loan.repaid_amount = 0;
    loan.closed_at = 0;
    loan.note_posted = false;
    loan.bump = ctx.bumps.loan;

    let rec = &mut ctx.accounts.attestation;
    rec.pool = pool_key;
    rec.loan_commitment = loan_commitment;
    rec.used_at = now;
    rec.bump = ctx.bumps.attestation;

    emit!(LoanDrawn { pool: pool_key, loan_commitment, amount, due_at });
    Ok(())
}
