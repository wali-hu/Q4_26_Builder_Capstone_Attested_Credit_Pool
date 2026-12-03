//! Seeds, sizes and domain tags (docs/SPEC-v2.md section 2).
pub const POOL_SEED: &[u8] = b"ppool";
pub const TREE_SEED: &[u8] = b"tree";
pub const LOAN_SEED: &[u8] = b"loan";
pub const ATT_SEED: &[u8] = b"att";
pub const NULLIFIER_SEED: &[u8] = b"nullifier";
pub const GRANT_SEED: &[u8] = b"grant";
pub const AUDIT_SEED: &[u8] = b"audit";

/// Note tree depth (2^20 leaves) and how many recent roots a withdraw may use.
pub const TREE_DEPTH: usize = 20;
pub const ROOT_HISTORY: usize = 30;
/// Depth of the admin's off-chain KYC tree (used by the draw circuit only).
pub const KYC_DEPTH: usize = 10;

pub const MAX_NOTE_LEN: usize = 256;
pub const MAX_VIEWING_KEY_BLOB: usize = 128;
pub const MAX_LTV_BPS: u16 = 10_000;
pub const BPS_DENOMINATOR: u128 = 10_000;

/// Attestation message: "ACPV2ATT" || pool (32) || att_commitment (32, BE) || issued_at (i64 LE).
pub const ATT_DOMAIN: &[u8; 8] = b"ACPV2ATT";
pub const ATT_MSG_LEN: usize = 80;
/// Domain tags of the context hash bound into each proof.
pub const DRAW_DOMAIN: &[u8] = b"ACPV2-DRAW";
pub const WITHDRAW_DOMAIN: &[u8] = b"ACPV2-WDRW";
