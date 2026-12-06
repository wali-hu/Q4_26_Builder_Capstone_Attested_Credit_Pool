use anchor_lang::prelude::*;

/// Order is fixed by docs/SPEC-v2.md ("Error codes"): 6000 + index. Never reorder.
#[error_code]
pub enum PrivatePoolError {
    #[msg("Max LTV must be between 1 and 10,000 bps")]
    InvalidLtv, // 6000
    #[msg("Loan term must be positive")]
    InvalidTerm, // 6001
    #[msg("Max attestation age must be positive")]
    InvalidAttestationAge, // 6002
    #[msg("Attestor cannot be the admin, the relayer or the default key")]
    InvalidAttestor, // 6003
    #[msg("Amount must be greater than zero")]
    ZeroAmount, // 6004
    #[msg("Deposit would issue zero shares")]
    ZeroShares, // 6005
    #[msg("Pool has shares but no value")]
    PoolValueZero, // 6006
    #[msg("Signer is not the pool admin")]
    NotAdmin, // 6007
    #[msg("Signer is not the pool relayer")]
    NotRelayer, // 6008
    #[msg("KYC root is not set")]
    KycRootNotSet, // 6009
    #[msg("Attestor is not set")]
    AttestorNotSet, // 6010
    #[msg("Value is not a field element below the BN254 modulus")]
    InvalidFieldElement, // 6011
    #[msg("Ed25519 instruction layout is not the expected one")]
    BadEd25519Layout, // 6012
    #[msg("Attestation is not signed by the pool attestor")]
    WrongAttestor, // 6013
    #[msg("Attestation message is not for this pool")]
    BadAttestationMessage, // 6014
    #[msg("Attestation is too old")]
    AttestationExpired, // 6015
    #[msg("Attestation is dated in the future")]
    AttestationFromFuture, // 6016
    #[msg("Proof is not valid")]
    InvalidProof, // 6017
    #[msg("Not enough idle stablecoin in the pool")]
    InsufficientLiquidity, // 6018
    #[msg("Root is not in the pool's recent root history")]
    UnknownRoot, // 6019
    #[msg("Loan is not drawn")]
    LoanNotDrawn, // 6020
    #[msg("Repay amount is below the principal")]
    RepayTooLow, // 6021
    #[msg("Loan is not yet past its due date")]
    NotYetDue, // 6022
    #[msg("No Ed25519 instruction right before this one")]
    MissingEd25519, // 6023
    #[msg("Payout would be zero")]
    ZeroPayout, // 6024
    #[msg("Relayer fee is above the payout")]
    FeeTooHigh, // 6025
    #[msg("Account belongs to another pool")]
    WrongPool, // 6026
    #[msg("Token mint is not the pool's stablecoin")]
    WrongMint, // 6027
    #[msg("Encrypted blob is too large")]
    NoteTooLarge, // 6028
    #[msg("Loan note already posted")]
    NotePosted, // 6029
    #[msg("Note tree is full")]
    TreeFull, // 6030
    #[msg("More shares than the pool has")]
    InsufficientShares, // 6031
    #[msg("Math overflow")]
    MathOverflow, // 6032
    #[msg("Signer has no auditor grant for this pool")]
    NotAuditor, // 6033
    #[msg("The pool changed: the deposit would get other shares than expected")]
    SharesMoved, // 6034
}
