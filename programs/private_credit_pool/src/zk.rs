//! The cryptographic checks the instructions share: field elements, Poseidon, the note tree,
//! context hashes, Groth16 verification and the Ed25519 attestation read from the instructions
//! sysvar. Each function is small and does one check, so a test failure points at one place.
use anchor_lang::prelude::*;
use groth16_solana::groth16::{Groth16Verifier, Groth16Verifyingkey};
#[allow(deprecated)] // solana-poseidon 3.x marks the API "unstable"; pinned =3.1.14, parity verified in the probe
use solana_poseidon::{hashv, Endianness, Parameters};

use crate::{
    constants::{ATT_DOMAIN, ATT_MSG_LEN, ROOT_HISTORY, TREE_DEPTH},
    error::PrivatePoolError,
    state::{Groth16Proof, NoteTree},
    zeros::ZEROS,
};

/// BN254 scalar field modulus r, big-endian.
pub const FIELD_R: [u8; 32] = [
    0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58, 0x5d,
    0x28, 0x33, 0xe8, 0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00, 0x00, 0x01,
];

pub const ED25519_PROGRAM_ID: Pubkey = pubkey!("Ed25519SigVerify111111111111111111111111111");

/// A 32-byte big-endian value is a canonical field element only if it is below r. Without this
/// check, x and x + r would be two different byte strings for the same number: two nullifier
/// PDAs for one note (double spend), or two loan records for one commitment.
pub fn is_field(x: &[u8; 32]) -> bool {
    x < &FIELD_R // byte arrays compare lexicographically = big-endian numeric order
}

pub fn require_field(x: &[u8; 32]) -> Result<()> {
    require!(is_field(x), PrivatePoolError::InvalidFieldElement);
    Ok(())
}

/// u64 as a 32-byte big-endian field element.
pub fn fe_u64(v: u64) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[24..].copy_from_slice(&v.to_be_bytes());
    out
}

/// Poseidon (circomlib parameters) over 32-byte big-endian inputs.
#[allow(deprecated)]
pub fn poseidon(inputs: &[&[u8]]) -> Result<[u8; 32]> {
    hashv(Parameters::Bn254X5, Endianness::BigEndian, inputs)
        .map(|h| h.to_bytes())
        .map_err(|_| error!(PrivatePoolError::InvalidFieldElement))
}

/// SHA-256 of the parts with the first byte cleared, so the result is below r (2^248 < r).
pub fn ctx_hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = solana_sha256_hasher::hashv(parts).to_bytes();
    h[0] = 0;
    h
}

/// Empty tree: filled_subtrees = zeros, roots[0] = the empty root.
pub fn init_tree(t: &mut NoteTree, pool: Pubkey) {
    t.pool = pool;
    t.next_index = 0;
    t.root_index = 0;
    t.filled_subtrees.copy_from_slice(&ZEROS[..TREE_DEPTH]);
    t.roots = [[0u8; 32]; ROOT_HISTORY];
    t.roots[0] = ZEROS[TREE_DEPTH];
}

/// Appends a leaf (incremental Merkle tree) and pushes the new root into the 30-root ring.
/// Returns the leaf index used.
pub fn insert_leaf(t: &mut NoteTree, leaf: &[u8; 32]) -> Result<u32> {
    let index = t.next_index;
    require!((index as u64) < (1u64 << TREE_DEPTH), PrivatePoolError::TreeFull); // REQ-117
    let mut idx = index;
    let mut cur = *leaf;
    for i in 0..TREE_DEPTH {
        cur = if idx % 2 == 0 {
            // Left child: remember it; its right sibling is still empty.
            t.filled_subtrees[i] = cur;
            poseidon(&[&cur, &ZEROS[i]])?
        } else {
            poseidon(&[&t.filled_subtrees[i], &cur])?
        };
        idx /= 2;
    }
    t.next_index = index + 1;
    t.root_index = (t.root_index + 1) % ROOT_HISTORY as u32;
    t.roots[t.root_index as usize] = cur;
    Ok(index)
}

/// REQ-143: the root must be one of the last 30 roots of THIS pool's tree. The zero byte string
/// never counts (unused ring slots hold it).
pub fn is_known_root(t: &NoteTree, root: &[u8; 32]) -> bool {
    *root != [0u8; 32] && t.roots.iter().any(|r| r == root)
}

/// Groth16 over BN254 via the alt_bn128 syscalls. Any failure is InvalidProof.
pub fn verify_proof<const N: usize>(
    proof: &Groth16Proof,
    inputs: &[[u8; 32]; N],
    vk: &Groth16Verifyingkey,
) -> Result<()> {
    let mut v = Groth16Verifier::new(&proof.a, &proof.b, &proof.c, inputs, vk)
        .map_err(|_| error!(PrivatePoolError::InvalidProof))?;
    v.verify().map_err(|_| error!(PrivatePoolError::InvalidProof))?;
    Ok(())
}

/// What the attestor signed, read from the Ed25519 precompile instruction.
pub struct Attestation {
    pub signer: [u8; 32],
    pub message: [u8; ATT_MSG_LEN],
}

// Fixed Ed25519 instruction layout: 2-byte header, one 14-byte offsets record, then
// pubkey (32) at 16, signature (64) at 48, message (80) at 112.
const PK_OFF: usize = 16;
const SIG_OFF: usize = 48;
const MSG_OFF: usize = 112;
const ED_LEN: usize = MSG_OFF + ATT_MSG_LEN;

/// REQ-123 / REQ-124. The runtime has already checked the signature in the precompile
/// instruction before any program runs; this function makes sure that instruction checked
/// OUR data: it is right before this instruction, carries exactly one signature, and every
/// offset points into itself at the fixed layout (otherwise an attacker could make the precompile
/// verify X's signature while the bytes we read show T's key: offset spoofing).
pub fn read_attestation(ix_sysvar: &AccountInfo) -> Result<Attestation> {
    use solana_instructions_sysvar::{load_current_index_checked, load_instruction_at_checked};
    let cur = load_current_index_checked(ix_sysvar)? as usize;
    require!(cur > 0, PrivatePoolError::MissingEd25519);
    let ix = load_instruction_at_checked(cur - 1, ix_sysvar)?;
    require_keys_eq!(ix.program_id, ED25519_PROGRAM_ID, PrivatePoolError::MissingEd25519);

    let d = &ix.data;
    require!(d.len() == ED_LEN && d[0] == 1, PrivatePoolError::BadEd25519Layout);
    let u = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
    let ok = u(2) as usize == SIG_OFF
        && u(4) == u16::MAX
        && u(6) as usize == PK_OFF
        && u(8) == u16::MAX
        && u(10) as usize == MSG_OFF
        && u(12) as usize == ATT_MSG_LEN
        && u(14) == u16::MAX;
    require!(ok, PrivatePoolError::BadEd25519Layout);

    let mut a = Attestation { signer: [0; 32], message: [0; ATT_MSG_LEN] };
    a.signer.copy_from_slice(&d[PK_OFF..PK_OFF + 32]);
    a.message.copy_from_slice(&d[MSG_OFF..ED_LEN]);
    Ok(a)
}

/// REQ-126 / REQ-127: domain, pool, commitment and age of the signed message.
/// Returns nothing; every mismatch is a named error.
pub fn check_attestation_message(
    msg: &[u8; ATT_MSG_LEN],
    pool: &Pubkey,
    att_commitment: &[u8; 32],
    now: i64,
    max_age: i64,
) -> Result<()> {
    require!(
        &msg[0..8] == ATT_DOMAIN && msg[8..40] == pool.to_bytes() && msg[40..72] == att_commitment[..],
        PrivatePoolError::BadAttestationMessage
    );
    let mut t = [0u8; 8];
    t.copy_from_slice(&msg[72..80]);
    let issued_at = i64::from_le_bytes(t);
    require!(issued_at <= now, PrivatePoolError::AttestationFromFuture);
    let age = now.checked_sub(issued_at).ok_or(PrivatePoolError::MathOverflow)?;
    require!(age <= max_age, PrivatePoolError::AttestationExpired);
    Ok(())
}
