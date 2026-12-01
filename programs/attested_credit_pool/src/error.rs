use anchor_lang::prelude::*;

/// Order is fixed by docs/SPEC.md ("Expected error codes"): 6000 + index. Never reorder.
#[error_code]
pub enum CreditPoolError {
    #[msg("Threshold must be between 1 and the committee size")]
    InvalidThreshold, // 6000
    #[msg("The committee has more than 5 members")]
    CommitteeTooLarge, // 6001
    #[msg("The committee lists the same wallet twice")]
    DuplicateMember, // 6002
    #[msg("Max LTV must be between 1 and 10,000 bps")]
    InvalidLtv, // 6003
    #[msg("Fee rate is above 2,000 bps")]
    FeeTooHigh, // 6004
    #[msg("The attestor cannot be the fund admin")]
    AttestorIsAdmin, // 6005
    #[msg("The attestor cannot be a committee member")]
    AttestorInCommittee, // 6006
    #[msg("Loan term must be positive")]
    InvalidTerm, // 6007
    #[msg("Max attestation age must be positive")]
    InvalidAttestationAge, // 6008
    #[msg("Amount must be greater than zero")]
    ZeroAmount, // 6009
    #[msg("Deposit would issue zero shares")]
    ZeroShares, // 6010
    #[msg("Token mint is not the pool's stablecoin")]
    WrongMint, // 6011
    #[msg("Signer is not the pool's attestor")]
    NotAttestor, // 6012
    #[msg("Evidence hash does not match the loan request")]
    EvidenceMismatch, // 6013
    #[msg("Loan is already attested")]
    AlreadyAttested, // 6014
    #[msg("The attestor cannot attest their own loan")]
    SelfAttestation, // 6015
    #[msg("Loan belongs to another pool")]
    WrongPool, // 6016
    #[msg("Signer is not a committee member")]
    NotCommitteeMember, // 6017
    #[msg("Member already approved this loan")]
    AlreadyApproved, // 6018
    #[msg("Loan collateral is not attested")]
    NotAttested, // 6019
    #[msg("Action not allowed in the loan's current status")]
    InvalidLoanStatus, // 6020
    #[msg("A committee member cannot approve their own loan")]
    SelfApproval, // 6021
    #[msg("Signer is not the loan's borrower")]
    NotBorrower, // 6022
    #[msg("Loan has fewer approvals than the threshold")]
    NotEnoughApprovals, // 6023
    #[msg("Loan amount exceeds the max LTV of the collateral")]
    LtvExceeded, // 6024
    #[msg("Not enough idle liquidity in the pool")]
    InsufficientLiquidity, // 6025
    #[msg("Attestation is older than the pool's max age")]
    AttestationExpired, // 6026
    #[msg("Loan is not drawn")]
    LoanNotDrawn, // 6027
    #[msg("Not enough shares")]
    InsufficientShares, // 6028
    #[msg("Withdrawal would pay zero")]
    ZeroPayout, // 6029
    #[msg("Signer is not the pool's fund admin")]
    NotAdmin, // 6030
    #[msg("Loan is not yet past its due date")]
    NotYetDue, // 6031
    #[msg("Math overflow")]
    MathOverflow, // 6032
    #[msg("Pool has shares outstanding and zero value")]
    PoolValueZero, // 6033
}
