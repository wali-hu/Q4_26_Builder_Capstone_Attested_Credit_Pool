//! Spike program (never deployed). It measures, in LiteSVM, the three costs the v2 design
//! depends on: one Groth16 verify with 6 public inputs, one insert into a depth-20 Poseidon
//! Merkle tree with a root history, and reading an Ed25519 precompile instruction through the
//! instructions sysvar. It also checks that the Poseidon syscall matches circomlib.
#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;
use groth16_solana::groth16::Groth16Verifier;
use solana_poseidon::{hashv, Endianness, Parameters};

mod vk;

declare_id!("HUzAyV4j9QxnDfpLH2wRNUB3yR5jGmnxwwvt46629dJ6");

pub const DEPTH: usize = 20;
pub const ROOTS: usize = 30;
pub const ED25519_ID: Pubkey = pubkey!("Ed25519SigVerify111111111111111111111111111");

fn h2(a: &[u8; 32], b: &[u8; 32]) -> Result<[u8; 32]> {
    hashv(Parameters::Bn254X5, Endianness::BigEndian, &[a, b])
        .map(|h| h.to_bytes())
        .map_err(|_| error!(ProbeError::Poseidon))
}

#[program]
pub mod zk_probe {
    use super::*;

    pub fn verify(
        _ctx: Context<Noop>,
        proof_a: [u8; 64],
        proof_b: [u8; 128],
        proof_c: [u8; 64],
        inputs: [[u8; 32]; 6],
    ) -> Result<()> {
        let mut v = Groth16Verifier::new(&proof_a, &proof_b, &proof_c, &inputs, &vk::PROBE_VK)
            .map_err(|_| error!(ProbeError::BadProof))?;
        v.verify().map_err(|_| error!(ProbeError::BadProof))?;
        Ok(())
    }

    pub fn hash2(_ctx: Context<Noop>, a: [u8; 32], b: [u8; 32]) -> Result<()> {
        let out = h2(&a, &b)?;
        anchor_lang::solana_program::program::set_return_data(&out);
        Ok(())
    }

    pub fn init_tree(ctx: Context<InitTree>) -> Result<()> {
        let t = &mut ctx.accounts.tree.load_init()?;
        let mut z = [0u8; 32];
        for i in 0..DEPTH {
            t.zeros[i] = z;
            t.filled[i] = z;
            z = h2(&z, &z)?;
        }
        t.roots[0] = z;
        Ok(())
    }

    pub fn insert(ctx: Context<Insert>, leaf: [u8; 32]) -> Result<()> {
        let t = &mut ctx.accounts.tree.load_mut()?;
        let mut idx = t.next_index;
        let mut cur = leaf;
        for i in 0..DEPTH {
            let (l, r) = if idx % 2 == 0 {
                t.filled[i] = cur;
                (cur, t.zeros[i])
            } else {
                (t.filled[i], cur)
            };
            cur = h2(&l, &r)?;
            idx /= 2;
        }
        t.next_index += 1;
        t.root_index = ((t.root_index as usize + 1) % ROOTS) as u32;
        let ri = t.root_index as usize;
        t.roots[ri] = cur;
        anchor_lang::solana_program::program::set_return_data(&cur);
        Ok(())
    }

    /// Reads the instruction just before this one and checks it is a one-signature Ed25519
    /// precompile instruction whose offsets all point into itself at the fixed layout.
    pub fn check_ed(ctx: Context<CheckEd>, pubkey: [u8; 32], msg: Vec<u8>) -> Result<()> {
        use solana_instructions_sysvar::{load_current_index_checked, load_instruction_at_checked};
        let sysvar = &ctx.accounts.instructions;
        let cur = load_current_index_checked(sysvar)?;
        require!(cur > 0, ProbeError::BadEd);
        let ix = load_instruction_at_checked(cur as usize - 1, sysvar)?;
        require_keys_eq!(ix.program_id, ED25519_ID, ProbeError::BadEd);
        let d = &ix.data;
        require!(d.len() == 112 + msg.len() && d[0] == 1, ProbeError::BadEd);
        let u = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
        require!(
            u(2) == 48 && u(4) == u16::MAX && u(6) == 16 && u(8) == u16::MAX
                && u(10) == 112 && u(12) as usize == msg.len() && u(14) == u16::MAX,
            ProbeError::BadEd
        );
        require!(d[16..48] == pubkey && d[112..] == msg[..], ProbeError::BadEd);
        Ok(())
    }
}

#[account(zero_copy)]
pub struct Tree {
    pub next_index: u32,
    pub root_index: u32,
    pub filled: [[u8; 32]; DEPTH],
    pub zeros: [[u8; 32]; DEPTH],
    pub roots: [[u8; 32]; ROOTS],
}

#[derive(Accounts)]
pub struct Noop<'info> {
    pub signer: Signer<'info>,
}

#[derive(Accounts)]
pub struct InitTree<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(init, payer = payer, space = 8 + core::mem::size_of::<Tree>(), seeds = [b"tree"], bump)]
    pub tree: AccountLoader<'info, Tree>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Insert<'info> {
    pub signer: Signer<'info>,
    #[account(mut, seeds = [b"tree"], bump)]
    pub tree: AccountLoader<'info, Tree>,
}

#[derive(Accounts)]
pub struct CheckEd<'info> {
    pub signer: Signer<'info>,
    /// CHECK: address pinned to the instructions sysvar.
    #[account(address = solana_instructions_sysvar::ID)]
    pub instructions: UncheckedAccount<'info>,
}

#[error_code]
pub enum ProbeError {
    BadProof,
    Poseidon,
    BadEd,
}
