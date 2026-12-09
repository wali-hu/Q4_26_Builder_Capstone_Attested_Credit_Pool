# Private Credit Pool (v2): spec and test plan

Source of truth for the product: `assignments/capstone-loi/LOI-submission.md` (overview, 2-week demo, value
proposition, "What stays hidden and what stays visible", UC-01 to UC-09, red-team table). This file turns it into
requirements REQ-101+ with must-succeed / must-fail cases, the circuit constraints, and testable privacy claims.

Status: APPROVED 3 Dec 2026 (Q1 to Q4 accepted, REQ-175 added, see section 9). v1 (`attested_credit_pool`, REQ-01 to REQ-80, tag `v1.0-public`) is not changed.

## 0. Verified before design (2 Dec 2026)

Each line was checked on this machine or on devnet, not recalled. Commands and output are in `NOTES.md`.
The `zk_probe` spike program cited below was removed before the merge to main; it is kept in commit `4f46177` (`git show 4f46177:programs/zk_probe/tests/probe.rs`).

| Question | Result | How checked |
|---|---|---|
| Groth16 verifier crate for Anchor 1.1.2 / solana 3 | `groth16-solana = "=0.3.1"`: on-chain it calls the alt_bn128 syscalls through `pinocchio 0.10`, off-chain `solana-bn254 3`. `verify()` refuses public inputs >= the field modulus. | crate source (`Cargo.toml`, `src/groth16.rs` lines 178 to 260) and the `zk_probe` build |
| CU of one verify, 6 public inputs | 101,269 CU for the whole tx (compute budget + verify instruction), LiteSVM. A proof with one public input changed is refused; a public input `+ r` is refused | `zk_probe` test `groth16_verify_cu_and_binding` |
| alt_bn128 syscalls on devnet | active since epoch 546 (`A16q37op...`), compression epoch 716, SIMD-0222 fix epoch 920 | `solana feature status -u devnet` |
| Poseidon syscall on devnet | active since epoch 719 (`FL9RsQA6...`) | same |
| Ed25519 precompile on devnet | active since epoch 253, strict verification (SIMD-0152) since epoch 791 | same |
| LiteSVM 0.10.0 support | all syscalls on (`FeatureSet::all_enabled()`); the Ed25519 precompile only with the cargo feature `precompiles` (off by default) | `litesvm-0.10.0/src/lib.rs` lines 429 to 470, `Cargo.toml` |
| Poseidon syscall == circomlib Poseidon | yes: `H(1, 2) = 0x115cc0f5...189a` on-chain equals circomlibjs, and the on-chain roots after inserting 11, 22, 33 equal the circomlibjs roots | `zk_probe` test `poseidon_matches_circomlib_and_merkle_insert_cu` |
| Merkle insert cost, depth 20, 30-root history | 24,465 CU per insert (zero-copy account). A borsh `Account<Tree>` of 2.2 KB does not build: it exceeds the 4 KB SBF stack frame, so the tree is `#[account(zero_copy)]` (needs `bytemuck` as a direct dependency) | same test |
| Ed25519 precompile + introspection | 1,877 CU (whole tx). A wrong signature is refused by the precompile itself (`InstructionError(0, Custom(2))`) in LiteSVM | `zk_probe` test `ed25519_precompile_and_introspection` |
| Draw tx size (legacy) | 1,040 bytes without the loan note; 1,234 bytes with a 190-byte encrypted note (2 bytes over 1,232) | `zk_probe` test `draw_transaction_size` |
| circom / snarkjs | circom 2.2.3, snarkjs 0.7.6 (pinned in `package.json`), circomlib 2.0.5, circomlibjs 0.1.7 | `circom --version`, `npm ls` |
| Powers of Tau | Hermez files are no longer public (Google bucket and S3 return AccessDenied). Using PSE Perpetual Powers of Tau, contribution 0080 + public beacon, `ppot_0080_14.ptau` (2^14 = 16,384 constraints). PSE publishes no checksum for the prepared file, so its lineage was matched instead: the contribution records inside the file (read with `zk/scripts/ptau-lineage.mjs`) show Carter Feldman's response hash `28af03a3...8d04edb1`, the challenge hash before it `d9ec6fad...d0afa2e8` and the next challenge `4bf672f3...d3954174`, all equal to the hashes in PSE's `0080_carter_response/README.md`, followed by a beacon contribution with the announced randao value `af941599...feeded` and 31 iterations. Size 18,967,698 bytes = S3 `Content-Length` (the S3 ETag is multipart, not an MD5). The full `snarkjs powersoftau verify` (point checks) did not finish in 15 minutes on this machine and was stopped to keep RAM for builds | download + `b2sum` + `snarkjs powersoftau verify` |

`ppot_0080_14.ptau`: sha256 `3ca1149e9349b22b0ee0649399cfb787677129b7b1189d1899fc0d615d9583db`,
blake2b `a91842802f01b33fd42f5f69c3e49879ae03f0ae1f448b0c151244c9957024bd30bf5e3cc999ff2aeb02ebb959124a3a6a3cc20691cb4843a1234a02232072f3`.

## 1. Design choice: a new program

New program `private_credit_pool` in the same Anchor workspace. v1 is not bent, because v1 stores `loan.borrower`,
the collateral value and public committee approvals per loan; each of those links a loan to an SME.

What carries over from v1, and how:

| v1 idea | v2 |
|---|---|
| Recorded idle balance, never price from the vault balance | Kept: `pool.idle_usdc`, `V = idle + outstanding`. A donation changes nothing. |
| Zero-share refusal, `V = 0 && S > 0` refusal (REQ-80) | Kept for deposits. |
| Rounding toward the pool | Kept: shares `floor`, payout `floor`. |
| Bind every account to its pool | Kept: every PDA has the pool in its seeds; proofs bind the pool through `ctxHash`. |
| Classic SPL Token only | Kept. |
| Evidence hash used once | Becomes: an attestation commitment is used once (record PDA). |
| Max attestation age | Kept: the attestor signs `issued_at`; the program refuses old or future attestations. |
| Attestor cannot be admin; no self-approval | Attestor cannot be the admin or the fund relayer. |
| Due date and admin write-off | Kept. The loan term is one public number per pool, so it says nothing about a borrower. |
| Committee threshold approvals (on-chain, per loan) | Moved off-chain. On-chain approval = the fund relayer's signature on the draw. Members would sign only a commitment, so the program could not check what they approved; the fund's committee reviews the plaintext loan file before the relayer submits. A Squads-held relayer is future work (the Ed25519 introspection expects the draw at top level). |
| Fixed loan fee `fee_bps` | Replaced by a hidden rate bound inside the loan commitment. On-chain repay only checks `amount >= principal`; the auditor checks the interest (the LOI accepts this). |

## 2. Architecture

### 2.1 Actors and keys

| Actor | Key | Signs |
|---|---|---|
| Fund admin | Solana wallet | create pool, set KYC root, set attestor, grant auditor, write off |
| Fund relayer | Solana wallet (`pool.relayer`) | every draw and loan note post; may also submit withdrawals |
| Attestor (custodian / valuer) | Ed25519 key (`pool.attestor`) | an off-chain message per collateral commitment (no transaction) |
| Investor | any Solana wallet; note secrets in the browser | deposit; a withdraw is submitted by any wallet |
| Borrower (SME) | KYC secret `k` in the browser; no wallet needed to draw | nothing on-chain for a draw; any wallet for repay |
| Auditor | Solana wallet + x25519 key | record audit |
| Viewing key | x25519 key pair of the fund; public half in `pool.viewing_pubkey` | nothing; notes are encrypted to it |

### 2.2 Accounts (PDAs)

| Account | Seeds | Main fields |
|---|---|---|
| `PrivatePool` | `["ppool", admin, pool_id u64 LE]` | admin, pool_id, usdc_mint, relayer, attestor (default = unset), viewing_pubkey [u8;32], max_ltv_bps u16, loan_term_secs i64, max_attestation_age_secs i64, kyc_root [u8;32] (zero = unset), idle_usdc, total_outstanding, total_shares, audit_count, bumps |
| `NoteTree` | `["tree", pool]` | pool, next_index u32, root_index u8, filled_subtrees [[u8;32];20], roots [[u8;32];30] |
| vault | ATA(pool, usdc_mint) | USDC |
| `LoanRecord` | `["loan", pool, loan_commitment]` | pool, commitment, principal, drawn_at, due_at, status (Drawn, Repaid, WrittenOff), repaid_amount, closed_at, note_posted |
| `AttestationRecord` | `["att", pool, att_commitment]` | pool, loan_commitment, used_at |
| `NullifierRecord` | `["nullifier", pool, nullifier_hash]` | pool, spent_at |
| `AuditorGrant` | `["grant", pool, auditor]` | pool, auditor, auditor_x25519 [u8;32], encrypted_viewing_key (<= 128 bytes), granted_at |
| `AuditRecord` | `["audit", pool, audit_count u32 LE]` | pool, auditor, report_hash [u8;32], snapshot (idle, outstanding, total_shares, next_index), audited_at |

The Merkle tree zero values (`zeros[i]`, zero leaf = 0) are program constants generated with circomlibjs.

### 2.3 Hashes and encodings

- `H` = Poseidon over BN254 (circomlib parameters; on-chain `sol_poseidon`, `Bn254X5`, big-endian).
- Field elements travel as 32-byte big-endian. Every 32-byte value the program receives as a field element must be
  below the field modulus `r`, else `InvalidFieldElement`.
- `ctxHash` = SHA-256 of a domain tag and the transaction context, with the first byte set to 0 (so it is below `r`).
  The program computes it; the client cannot choose it. It binds the proof to its pool and payout accounts.
  - draw: `sha256("ACPV2-DRAW" || pool || recipient_token_account)`
  - withdraw: `sha256("ACPV2-WDRW" || pool || recipient_token_account || fee_token_account || relayer_fee u64 LE)`
- Attestation message (signed by the attestor, 80 bytes): `"ACPV2ATT" || pool (32) || att_commitment (32 BE) || issued_at (i64 LE)`.

### 2.4 Notes

- **Investor note:** `inner = H(n, r)` (n = nullifier secret, r = secret, both random in the browser);
  `commitment = H(shares, inner)`. The program computes `shares` and the commitment on-chain, so a deposit needs no
  proof and cannot claim more shares than it paid for. Spending reveals only `nullifierHash = H(n)`.
- **Borrower identity:** KYC leaf `borrowerId = H(k)`; the admin's allowlist is a depth-10 Poseidon tree of these
  leaves (off-chain), root stored in the pool.
- **Attestation commitment:** `attCommitment = H(collateralValue, borrowerId, attSalt)`. The attestor computes it
  after checking the collateral and signs it. It hides the value but ties it to this borrower.
- **Loan commitment:** `loanCommitment = H(loanAmount, borrowerId, rateBps, loanSalt)`. Binds amount, borrower and
  hidden rate, so the auditor can check the decrypted loan note against the chain.
- **Encrypted notes** (<= 256 bytes each): `nacl.box` (x25519, XSalsa20-Poly1305) to `pool.viewing_pubkey`, emitted
  in events. Investor note plaintext: `shares, inner, nullifierHash, label`. Loan note plaintext: `borrowerId,
  collateralValue, rateBps, attSalt, loanSalt, label`. Spending secrets (n, r, k) are never in a note.

### 2.5 Circuits (Groth16, BN254)

**`draw.circom`** (KYC depth 10). Public inputs, in this order:
`[kycRoot, maxLtvBps, loanAmount, attCommitment, loanCommitment, ctxHash]`.
The program fills `kycRoot` and `maxLtvBps` from the pool, `attCommitment` from the signed Ed25519 message,
`ctxHash` itself; only `loanAmount` and `loanCommitment` come from the instruction data.
Private: `k, kycPath[10], kycIdx[10], collateralValue, attSalt, rateBps, loanSalt`.
Constraints:
1. `borrowerId = H(k)`; Merkle path from `borrowerId` with `kycIdx` (each bit constrained 0/1) gives `kycRoot`.
2. `attCommitment === H(collateralValue, borrowerId, attSalt)`.
3. `loanCommitment === H(loanAmount, borrowerId, rateBps, loanSalt)`.
4. Range: `loanAmount`, `collateralValue` in 64 bits; `maxLtvBps`, `rateBps` in 16 bits (Num2Bits).
5. `loanAmount * 10000 <= collateralValue * maxLtvBps` with `LessEqThan(81)` on the two products (both < 2^80, so no
   field wraparound).
6. `ctxHash` is squared into a dummy signal so it appears in a constraint.

**`withdraw.circom`** (note tree depth 20). Public inputs, in this order:
`[root, nullifierHash, withdrawShares, changeCommitment, ctxHash]`.
Private: `shares, n, r, path[20], idx[20], n2, r2`.
Constraints:
1. `commitment = H(shares, H(n, r))`; Merkle path with `idx` (each bit 0/1) gives `root`.
2. `nullifierHash === H(n)`.
3. Range: `shares`, `withdrawShares` in 64 bits; `withdrawShares <= shares` (`LessEqThan(64)`).
4. `changeCommitment === H(shares - withdrawShares, H(n2, r2))`.
5. `ctxHash` squared into a dummy signal.

No circuit for deposit (shares and commitment are computed on-chain) and none for repay (repay is permissionless;
paying someone's loan harms no one; `amount >= principal` is checked on-chain).

Trusted setup: phase 1 = PSE ppot 0080 (above), phase 2 = one contribution per circuit plus a beacon. The README
states this is a demo setup: whoever knows the phase-2 randomness could forge proofs. Verifying keys are exported
to Rust constants in the program (`src/vk/draw.rs`, `src/vk/withdraw.rs`).

### 2.6 Transaction layouts

**Draw** (legacy, signed by the relayer only):
`[0] ComputeBudget set_compute_unit_limit`, `[1] Ed25519 precompile (1 signature, attestor key, 80-byte message)`,
`[2] draw_loan(proof 256 bytes, loan_amount, loan_commitment)`. Accounts: relayer, pool, loan record, attestation
record, vault, recipient token account, mint, token program, system program, instructions sysvar.
Measured size: 1,040 bytes (limit 1,232). The encrypted loan note goes in a second transaction (`post_loan_note`) so the
draw stays under 1232 bytes without an address lookup table.

**Withdraw** (legacy, any signer): `[0] ComputeBudget`, `[1] withdraw(proof, root, nullifier_hash, withdraw_shares,
change_commitment, relayer_fee, encrypted_change_note)`.

### 2.7 Instructions

| IX | Name | Signer | UC |
|---|---|---|---|
| IX-101 | create_pool | admin | UC-01 |
| IX-102 | set_kyc_root | admin | UC-02 |
| IX-103 | set_attestor | admin | UC-03 |
| IX-104 | deposit | investor | UC-04 |
| IX-105 | draw_loan | relayer | UC-05 |
| IX-106 | post_loan_note | relayer | UC-05 |
| IX-107 | repay_loan | any wallet | UC-06 |
| IX-108 | write_off_loan | admin | (v1 carry-over) |
| IX-109 | grant_auditor | admin | UC-07 |
| IX-110 | record_audit | auditor with a grant | UC-08 |
| IX-111 | withdraw | any wallet | UC-09 |

## 3. Conventions for the tests

- Amounts in USDC base units (6 decimals). `V = idle + outstanding`, `S = pool.total_shares`.
- Default pool `Q1`: admin F, relayer L, attestor T (set by IX-103), viewing key W, max LTV 6,000 bps, term 90 days,
  max attestation age 30 days, pool_id 1, KYC tree with borrowers B1, B2. Second pool `Q2` (pool_id 2) for
  cross-pool cases.
- "Refused" means: the transaction fails with the named error and nothing the case names changed.
- Program tests: LiteSVM (feature `precompiles`), Rust, one test per REQ named `req_1NN_...`. Proofs are made by
  `node zk/scripts/prove.mjs` called from the test helper (results cached by input hash).
- Circuit tests: `node --test zk/test/`, witness tests with snarkjs; "malicious witness" = a valid `.wtns` with one
  signal changed, checked with `snarkjs wtns check` against the `.r1cs`.
- Framework errors: a second `init` of a PDA = System `Custom(0)`; missing account = Anchor 3012.

### Error codes (6000 + index, fixed order)

| Code | Name | Code | Name | Code | Name |
|---|---|---|---|---|---|
| 6000 | InvalidLtv | 6012 | BadEd25519Layout | 6024 | ZeroPayout |
| 6001 | InvalidTerm | 6013 | WrongAttestor | 6025 | FeeTooHigh |
| 6002 | InvalidAttestationAge | 6014 | BadAttestationMessage | 6026 | WrongPool |
| 6003 | InvalidAttestor | 6015 | AttestationExpired | 6027 | WrongMint |
| 6004 | ZeroAmount | 6016 | AttestationFromFuture | 6028 | NoteTooLarge |
| 6005 | ZeroShares | 6017 | InvalidProof | 6029 | NotePosted |
| 6006 | PoolValueZero | 6018 | InsufficientLiquidity | 6030 | TreeFull |
| 6007 | NotAdmin | 6019 | UnknownRoot | 6031 | InsufficientShares |
| 6008 | NotRelayer | 6020 | LoanNotDrawn | 6032 | MathOverflow |
| 6009 | KycRootNotSet | 6021 | RepayTooLow | 6033 | NotAuditor |
| 6010 | AttestorNotSet | 6022 | NotYetDue | 6034 | SharesMoved |
| 6011 | InvalidFieldElement | 6023 | MissingEd25519 | | |

---

## 4. Requirements

### UC-01 Create a lending pool (IX-101 create_pool)

**REQ-101** Pool records its settings; tree and vault are created.
- Must succeed: Q1 settings -> pool shows F, 1, M, L, W, 6,000, 90 days, 30 days; attestor unset; KYC root zero;
  idle, outstanding, total_shares, audit_count 0; tree next_index 0 and `roots[0]` = the depth-20 zero root
  (circomlibjs value); vault = ATA(pool, M) with 0 USDC.
- Must fail: any field differs.

**REQ-102** Max LTV outside 1..=10,000 refused.
- Must succeed: 1 and 10,000.
- Must fail: 0 -> 6000 InvalidLtv; 10,001 -> 6000.

**REQ-103** Loan term or attestation age `<= 0` refused.
- Must succeed: 1 second each.
- Must fail: term 0 or -1 -> 6001 InvalidTerm; age 0 or -1 -> 6002 InvalidAttestationAge.

**REQ-104** Same admin and pool_id refused.
- Must succeed: F creates id 1 and id 2.
- Must fail: F creates id 1 again -> System `Custom(0)`.

**REQ-105** Stablecoin not owned by classic SPL Token refused.
- Must succeed: classic mint.
- Must fail: Token-2022 mint -> Anchor 3007.

### UC-02 Set the KYC allowlist root (IX-102 set_kyc_root)

**REQ-106** Admin sets the root.
- Must succeed: F sets R1 -> `pool.kyc_root == R1`; F replaces it with R2 -> R2.
- Must fail: X sets a root -> 6007 NotAdmin, root unchanged.

**REQ-107** Root must be a non-zero field element.
- Must succeed: `r - 1`.
- Must fail: `r` -> 6011 InvalidFieldElement; `2^256 - 1` -> 6011; zero -> 6011.

**REQ-108** A replaced root no longer works.
- Must succeed: proof made against R2 after F set R2.
- Must fail: proof made against R1 after F set R2 -> 6017 InvalidProof.

### UC-03 Register a collateral attestor (IX-103 set_attestor)

**REQ-109** Admin sets the attestor.
- Must succeed: F sets T -> `pool.attestor == T`; F rotates to T2 -> T2.
- Must fail: X sets -> 6007 NotAdmin.

**REQ-110** Attestor cannot be the admin, the relayer or the default key.
- Must succeed: T.
- Must fail: F, L or `Pubkey::default()` -> 6003 InvalidAttestor.

**REQ-111** After rotation the old attestor's signatures are refused.
- Must succeed: draw with T2's signature after rotation.
- Must fail: draw with T's signature after rotation -> 6013 WrongAttestor.

### UC-04 Deposit USDC (IX-104 deposit)

**REQ-112** First deposit: shares = amount; note inserted.
- Must succeed: 1,000 USDC into Q1 -> shares 1,000,000,000; leaf 0 = `H(shares, inner)`; new root equals the
  circomlibjs root; root added to history; S, idle +1,000; vault +1,000; investor -1,000.
- Must fail: any of these values differ.

**REQ-113** Later deposit: shares = floor(amount * S / V).
- Must succeed: S 1,000, V 1,100 (after a repaid loan with interest), deposit 550 -> 500 shares.
- Must fail: rounded up.

**REQ-114** Zero amount, zero shares, and `V = 0 && S > 0` refused.
- Must succeed: 1 base unit into an empty pool.
- Must fail: 0 -> 6004 ZeroAmount; an amount that gives 0 shares -> 6005 ZeroShares; S > 0, V = 0 (every loan
  written off, nothing idle) -> 6006 PoolValueZero.

**REQ-115** `inner` must be a field element.
- Must succeed: `r - 1`.
- Must fail: `r` -> 6011 InvalidFieldElement.

**REQ-116** Encrypted note is emitted with the commitment and leaf index; size capped.
- Must succeed: a 256-byte note -> event `NoteCreated { pool, commitment, leaf_index, encrypted_note }`.
- Must fail: 257 bytes -> 6028 NoteTooLarge.

**REQ-117** Full tree refused.
- Must succeed: insert at index `2^20 - 1` (tree state written directly).
- Must fail: insert at `2^20` -> 6030 TreeFull.

**REQ-118** Mint and vault bound to the pool.
- Must succeed: M and Q1's vault.
- Must fail: another mint -> 6027 WrongMint; Q2's vault -> 6026 WrongPool.

**REQ-155** The depositor states the shares it expects (`expected_shares`); the program refuses a deposit whose
computed shares differ, because the note the client keeps commits to that number. (Added 6 Dec 2026 after the
independent review, approved 6 Dec.) Checked after REQ-114's refusals.
- Must succeed: S 1,000, V 1,100, deposit 550 with `expected_shares` 500 -> 500 shares, leaf = `H(500, inner)`.
- Must fail: the same deposit with `expected_shares` 499 or 501 -> 6034 SharesMoved; a repay that lands after the
  client read the pool (expected computed from the old S and V) -> 6034. Nothing changes on a refusal (S, idle,
  vault, tree, investor balance).

### UC-05 Draw a private loan (IX-105 draw_loan, IX-106 post_loan_note)

**REQ-119** Valid draw pays out and records the loan.
- Must succeed: B1 (collateral 10,000, LTV 6,000 bps) draws 6,000 to a fresh address A1 -> A1 +6,000; idle -6,000;
  outstanding +6,000; `LoanRecord` { commitment, principal 6,000, drawn_at = now, due_at = now + 90 days, Drawn };
  `AttestationRecord` created; event `LoanDrawn { pool, loan_commitment, amount, due_at }`.
- Must fail: any of these values differ.

**REQ-120** Only the pool's relayer submits a draw.
- Must succeed: L signs.
- Must fail: B1's wallet, F or X signs -> 6008 NotRelayer.

**REQ-121** Draw before setup refused.
- Must succeed: after IX-102 and IX-103.
- Must fail: no KYC root -> 6009 KycRootNotSet; no attestor -> 6010 AttestorNotSet.

**REQ-122** Amount checks.
- Must succeed: amount = idle.
- Must fail: 0 -> 6004 ZeroAmount; idle + 1 -> 6018 InsufficientLiquidity.

**REQ-123** The Ed25519 instruction must be right before the draw.
- Must succeed: layout of 2.6.
- Must fail: no Ed25519 instruction -> 6023 MissingEd25519; Ed25519 instruction at index 0 with another instruction
  between it and the draw -> 6023; a different program at index draw-1 -> 6023.

**REQ-124** Ed25519 layout is fixed (offset-spoofing defence).
- Must succeed: 1 signature, offsets 16 / 48 / 112, all three instruction indexes `u16::MAX`, message 80 bytes.
- Must fail (each -> 6012 BadEd25519Layout): 2 signatures; `public_key_instruction_index` pointing at another
  instruction that carries T's key while the signature is by X; `message_instruction_index` pointing elsewhere;
  any offset moved; message length 79 or 81.

**REQ-125** Signer must be the pool's attestor.
- Must succeed: T.
- Must fail: signed by X, F, L or B1 -> 6013 WrongAttestor.

**REQ-126** Signed message must be for this pool.
- Must succeed: domain `ACPV2ATT`, pool Q1.
- Must fail: domain changed -> 6014 BadAttestationMessage; pool Q2 in the message while drawing from Q1 -> 6014.

**REQ-127** Attestation age.
- Must succeed: `now - issued_at` = 0 and = 30 days.
- Must fail: 30 days + 1 s -> 6015 AttestationExpired; `issued_at = now + 1` -> 6016 AttestationFromFuture.

**REQ-128** An attestation is used once.
- Must succeed: first draw with `attCommitment` C.
- Must fail: second draw with C (new loan commitment, new proof) -> System `Custom(0)`; first loan unchanged.

**REQ-129** A loan commitment is used once.
- Must succeed: first draw with loan commitment D.
- Must fail: second draw with D and a fresh attestation -> System `Custom(0)`.

**REQ-130** The proof is bound to everything the draw does (each case -> 6017 InvalidProof).
- Must succeed: the proof made for exactly this draw.
- Must fail: amount changed in the instruction; recipient token account changed (front-run to the attacker's
  account); proof for Q1 sent to Q2 (Q2 has the same KYC root, LTV and attestor); loan commitment changed;
  signed `attCommitment` differs from the proof's; pool's max LTV changed after proving (new pool with 5,000).

**REQ-131** Field elements below `r`.
- Must succeed: values below `r`.
- Must fail: loan commitment `+ r` (same field element) -> 6011 InvalidFieldElement; `attCommitment` `>= r` in the
  signed message -> 6011.

**REQ-132** Payout account must hold the pool's stablecoin.
- Must succeed: A1's token account for M.
- Must fail: token account of another mint -> 6027 WrongMint; Q2's vault as source -> 6026 WrongPool.

**REQ-133** Relayer posts the encrypted loan note once.
- Must succeed: L posts a 256-byte note for a drawn loan -> event `LoanNotePosted`, `note_posted = true`.
- Must fail: X posts -> 6008 NotRelayer; second post -> 6029 NotePosted; 257 bytes -> 6028 NoteTooLarge.

### UC-06 Repay a loan (IX-107 repay_loan, IX-108 write_off_loan)

**REQ-134** Any wallet repays at least the principal.
- Must succeed: a fresh wallet pays 6,300 on a 6,000 loan -> vault +6,300; idle +6,300; outstanding -6,000;
  status Repaid; repaid_amount 6,300; closed_at = now; V/S rises by 300/S.
- Must fail: 5,999 -> 6021 RepayTooLow.

**REQ-135** Only a drawn loan can be repaid.
- Must succeed: Drawn loan; a late repay (after due, not written off) also succeeds.
- Must fail: Repaid or WrittenOff -> 6020 LoanNotDrawn.

**REQ-136** Loan and vault of another pool refused.
- Must succeed: Q1 loan, Q1 vault.
- Must fail: Q2 loan with Q1 pool -> 6026 WrongPool (seeds use `loan.pool`).

**REQ-137** Admin writes off an overdue loan.
- Must succeed: F at `due_at + 1` -> outstanding -6,000; status WrittenOff; closed_at.
- Must fail: X -> 6007 NotAdmin; at `due_at` -> 6022 NotYetDue; Repaid loan -> 6020 LoanNotDrawn.

### UC-07 Grant auditor access (IX-109 grant_auditor)

**REQ-138** Admin records a grant with its time.
- Must succeed: F grants auditor U (x25519 key, 104-byte encrypted viewing key) -> `AuditorGrant` with
  granted_at = now; event `AuditorGranted`.
- Must fail: X grants -> 6007 NotAdmin; F grants U twice -> System `Custom(0)`; 129-byte key blob -> 6028
  NoteTooLarge.

### UC-08 Record an audit attestation (IX-110 record_audit)

**REQ-139** A granted auditor records a signed audit.
- Must succeed: U records `report_hash` -> `AuditRecord` #0 with idle, outstanding, total_shares, next_index of
  that moment and audited_at = now; `audit_count` 1; a second audit -> #1.
- Must fail: X (no grant) -> 6033 NotAuditor; U's Q1 grant used for Q2 -> 6033 NotAuditor.

### UC-09 Withdraw principal and yield (IX-111 withdraw)

**REQ-140** Valid withdraw pays shares x share value and re-inserts the change.
- Must succeed: note 1,000 shares, S 1,000, V 1,100, withdraw 400 shares, fee 1 USDC -> payout floor(400 * 1,100 /
  1,000) = 440; recipient +439, fee account +1; S 600; idle -440; nullifier record created; change commitment
  inserted at the next leaf; events `NoteSpent { nullifier_hash, withdraw_shares, payout }` and `NoteCreated`.
- Must fail: any of these values differ.

**REQ-141** Change note can be spent later; a full withdraw leaves a zero-share change note.
- Must succeed: withdraw the remaining 600 from the change note (new proof against the new root); withdraw
  `w = shares` -> change note with 0 shares is inserted.
- Must fail: n/a (covered by REQ-142 and circuit tests).

**REQ-142** Double spend refused.
- Must succeed: first withdraw with nullifier N.
- Must fail: second withdraw with N (any root, any amount) -> System `Custom(0)`; balances unchanged.

**REQ-143** Root must be in the pool's last 30 roots.
- Must succeed: a root that is 29 inserts old.
- Must fail: a root 30 inserts old (evicted) -> 6019 UnknownRoot; a random root -> 6019; Q2's root in Q1 -> 6019.

**REQ-144** Amount checks.
- Must succeed: payout 1 base unit.
- Must fail: `withdraw_shares` 0 -> 6004 ZeroAmount; payout rounds to 0 -> 6024 ZeroPayout; payout > idle ->
  6018 InsufficientLiquidity; fee > payout -> 6025 FeeTooHigh.

**REQ-145** The proof is bound to everything the withdraw does (each case -> 6017 InvalidProof).
- Must succeed: the proof made for exactly this withdraw.
- Must fail: recipient changed; fee account changed; fee changed; `withdraw_shares` changed; change commitment
  changed; nullifier hash changed; proof for Q1 sent to Q2 with Q1's root copied into Q2's history.

**REQ-146** Field elements below `r`.
- Must succeed: values below `r`.
- Must fail: nullifier hash `+ r` (would be a second nullifier for the same note) -> 6011 InvalidFieldElement;
  root, change commitment `>= r` -> 6011.

**REQ-147** Any wallet may submit; payout accounts must hold the pool's stablecoin.
- Must succeed: L submits; a fresh wallet submits.
- Must fail: recipient of another mint -> 6027 WrongMint.

**REQ-148** Defensive share check.
- Must succeed: `withdraw_shares <= S`.
- Must fail: `withdraw_shares > S` (state written directly) -> 6031 InsufficientShares.

### Verifying keys

**REQ-149** The program's verifying keys equal the exported `verification_key.json` of the final zkeys.
- Must succeed: bytes generated from the JSON equal `src/vk/*.rs`.
- Must fail: any byte differs.

### Rules (one seeded sequence test `rules_sequence_two_pools`, checked after every step)

| Rule | Must hold after every step |
|---|---|
| REQ-150 | `idle + outstanding == deposits + interest - payouts - written_off_principal` per pool, where `interest = repaid amount - repaid principal` (erratum E1) |
| REQ-151 | after any step except a write-off: `V_new * S_old >= V_old * S_new` (u128, when both S > 0) |
| REQ-152 | `idle <= vault balance`; a direct donation changes neither V nor S |
| REQ-153 | `S == sum of shares of unspent notes` (harness tracks notes) |
| REQ-154 | every vault decrease = one draw signed by the relayer or one withdraw with a fresh nullifier |

## 5. Circuit requirements (witness tests, `zk/test/`)

**REQ-160 (draw) valid witness proves and verifies.** Must succeed: B1, collateral 10,000, LTV 6,000, loan 6,000.

**REQ-161 (draw) LTV boundary.** Must succeed: `loan * 10000 == collateral * maxLtv`. Must fail: one base unit
more -> witness generation fails.

**REQ-162 (draw) no wraparound.** Must fail: collateral `= r - 1` (a "negative" value), collateral `= 2^64`, loan
`= 2^64`, maxLtv `= 2^16`, rate `= 2^16`, and a crafted collateral where `collateral * maxLtv` wraps mod `r` to a
large number.

**REQ-163 (draw) KYC membership.** Must fail: leaf not in the tree; correct leaf with a wrong path element; an index
bit of 2 (malicious witness, `wtns check` fails).

**REQ-164 (draw) attested value is the value used.** Must fail: `attCommitment` made with collateral 20,000 while
the LTV check uses 10,000 (any mismatch).

**REQ-165 (draw) loan commitment binds amount, borrower, rate.** Must fail: any of the four inputs differs.

**REQ-166 (withdraw) valid witness proves and verifies.** Must succeed: note of 1,000 shares, withdraw 400.

**REQ-167 (withdraw) amounts.** Must succeed: `w = shares`. Must fail: `w = shares + 1`; `w = r - 1`;
`shares = 2^64`.

**REQ-168 (withdraw) membership, nullifier, change.** Must fail: wrong root; index bit 2 (malicious witness);
`nullifierHash != H(n)`; change commitment not `H(shares - w, H(n2, r2))`.

**REQ-169 (both) every signal is constrained.** Must fail: for each non-public signal of a valid witness, the
same witness with that one signal changed fails `snarkjs wtns check` (catches under-constrained signals). Public
input count and order equal 2.5.

## 6. Privacy claims (observer view), each a test

An observer reads every transaction, log and account of the program.

**REQ-170 Cannot learn who borrowed.** In the draw transaction, its logs and every account it creates or changes,
none of these byte strings appears: B1's wallet, `borrowerId`, `k`, collateral value (u64 LE and 32-byte BE),
`rateBps`, `attSalt`, `loanSalt`. The only signer is L; the recipient is a fresh address with no history.

**REQ-171 Cannot learn the collateral value or LTV.** The signed attestation message, the loan record and the
events contain `attCommitment` and the amount only. (Same byte scan as REQ-170, also over the Ed25519 instruction.)

**REQ-172 Cannot link a withdraw to its deposit.** The withdraw transaction, logs and changed accounts contain none
of: the spent note's commitment, `inner`, `n`, `r`, the depositor's wallet. The nullifier hash appears nowhere on
chain before the withdraw. Two withdraws of different notes in the same pool have the same account list shape and
instruction layout.

**REQ-173 Can see the totals and the edges.** Anyone can read `idle_usdc`, `total_outstanding`, `total_shares`, each
deposit's amount, wallet and commitment, each draw's amount and recipient, each repay's amount and payer, each
withdraw's payout and recipient.

**REQ-174 Auditor sees everything, others nothing.** Without the viewing key no encrypted note opens (wrong key
fails). With U's grant, `scripts/auditor.ts` decrypts the viewing key, then every note and loan, and checks:
each investor note `H(shares, inner)` equals its on-chain commitment; each loan note gives the on-chain loan
commitment and an `attCommitment` equal to the signed one, and its LTV is within the pool's limit; the sum of
unspent note shares equals `total_shares`; the sum of Drawn principals equals `total_outstanding`.

**REQ-175 Repay does not reveal the borrower.** A repay submitted by the fresh payout address A1, or by the
relayer L, contains none of: B1's wallet, `borrowerId`, `k`, collateral value, `rateBps`, `attSalt`, `loanSalt`
(byte scan over the transaction, its logs and changed accounts). Repaying from the borrower's own known wallet
links that wallet to the loan; this is a known limitation written in the README.

**Withdraw path for REQ-172:** the web UI and the end-to-end script submit withdrawals through the relayer by
default (signer L, relayer fee paid from the payout). The REQ-172 test uses this path.

**What stays visible (stated, not hidden, matches the LOI):** USDC amounts at the edges, which wallet deposited
how much (its first note is linked to it until it is spent with change), timing, the relayer as the payer of every
draw. Known to insiders: the fund (relayer and admin) knows its KYC list and sees loan files off-chain; the
attestor knows the borrower and the collateral. The anonymity set is the pool's own notes and borrowers, small in
the demo.

## 7. Off-chain parts (checked by the end-to-end run, not by REQs)

- `scripts/relayer.ts`: takes `{ proof, loanAmount, loanCommitment, attestation, recipient }` from the browser,
  builds the draw transaction (2.6), signs as L, submits; then posts the loan note.
- `scripts/viewing-key.ts` (fund key, grant blob) and `scripts/auditor.ts` (decrypt and reconcile, REQ-174);
  the auditor report flags every loan with `note_posted = false`.
- Withdraw in the web UI and the e2e script goes through the relayer by default, with a relayer fee.
- `web/`: snarkjs prover in the browser for draw and withdraw (deposit only makes secrets and the encrypted note);
  the borrower fills a normal loan form.
- `scripts/devnet-e2e-v2.ts` and `DEVNET-v2.md`: every transaction of a full private run plus an "observer view".

## 8. Counts

50 program and rule requirements (REQ-101 to REQ-155), 10 circuit requirements (REQ-160 to REQ-169), 6 privacy
requirements (REQ-170 to REQ-175): 66 in total (REQ-155 added 6 Dec). Adversarial and CU tests come on top.
Web page v2.1 (section 10): 9 more, REQ-180 to REQ-188, tested in headless Chromium and Node, not in the program.

## 9. Decisions (approved 3 Dec 2026)

- Q1 approved (as in the LOI). Stretch, only if time is left: on-chain committee approvals keyed by the loan
  commitment.
- Q2 approved. Q3 approved; `auditor.ts` flags loans with `note_posted = false`. Q4 approved.
- Added REQ-175 (repay privacy) and the relayer-default withdraw path for REQ-172.

**Erratum E1 (3 Dec 2026, approved 3 Dec).** REQ-150 first said `deposits + repaid - payouts - written_off`.
That is wrong: a draw moves USDC from idle to outstanding (V unchanged), and a repay adds `amount` to idle but
removes `principal` from outstanding, so V grows only by the interest (v1 REQ-43 had "fees received" for the same
reason). The test checks the corrected identity, which is stricter, not weaker.

**Erratum E2 (6 Dec 2026, approved 6 Dec), from the independent review.** No test changes.
1. Section 2.2: `NoteTree.root_index` is a `u32` (the code and the client read 4 bytes), not a `u8`.
2. Privacy, what this design does not hide: once a loan is repaid, `repaid_amount - principal` is public, so with
   the flat-rate model the rate can be computed; the attestor can follow the loan its attestation was used for
   (`AttestationRecord.loan_commitment`), so it learns that loan's amount, payout address and repay; a deposit's
   share count can be computed from public data and each withdraw shows its share count, so a withdraw of a
   note's exact share count (or timing) can link it to its deposit. REQ-170 to REQ-175 test the absence of
   identifiers in accounts and logs, not these linkages.
3. REQ-174: an event counts only if the program wrote it inside its own invoke frame (another program can log
   look-alike bytes in a transaction that lists the pool), and the `NoteCreated` leaves must rebuild the tree's
   current on-chain root with `next_index` leaves.
4. Interest model (section 1, "the auditor checks the interest"): flat rate per loan term; the auditor flags a
   repaid loan with `repaid_amount < principal + principal * rateBps / 10000`.
5. REQ-169: changing one witness wire by +1 is a heuristic for under-constrained signals, not a proof that every
   signal is uniquely determined.

**Interface note (no rule change).** `draw_loan` also takes `att_commitment` as an argument, because it is a seed
of the attestation record; the program refuses it unless it equals the commitment in the signed message.

Original questions:

- Q1. Committee threshold moves off-chain behind the relayer signature (section 1). OK?
- Q2. Withdraw supports partial amounts with a change note (always inserted, even with 0 shares), so the payout
  amount does not have to equal the deposit amount. This goes slightly beyond "the note is nullified" in the LOI.
  OK?
- Q3. The loan note is posted in a second transaction (`post_loan_note`) to keep the draw under 1232 bytes; the
  auditor can detect a missing note. OK, or use a v0 transaction with a lookup table instead?
- Q4. Encrypted notes are written by the client and not proven correct in the circuit; the auditor's
  reconciliation (REQ-174) catches wrong share totals. In-circuit encryption is future work. OK?

## 10. Web page v2.1 (approved 8 Dec 2026)

Why: the first Phantom test on devnet (6 Dec) failed to load pool 2 with HTTP 429 from the public devnet RPC
(it allows about 10 `getTransaction` in a burst; the page sends one per pool transaction, 11 for pool 2). The
owner also asked for a dark theme and a better page. The program does not change. Tests run in headless
Chromium (`scripts/v2/browser-check.ts`) and in Node (`scripts/v2/web-check.ts`) against a local validator.

**REQ-180 Light and dark theme.** A theme switch with Light, Dark and System. System follows
`prefers-color-scheme`. The choice is kept in localStorage and applied before first paint (no flash).
- must succeed: switch to Dark, reload, the page is still dark; with System and an emulated dark OS the page is dark.
- must succeed: body text, muted text, buttons and the error and success colours reach a WCAG AA contrast of
  at least 4.5:1 on their background in both themes (computed from the CSS in the test).
- must fail: a colour written outside the theme variables (the test scans the stylesheet for hex or rgb values
  outside the `:root` and dark theme blocks).

**REQ-181 RPC that survives the public rate limit.** Reading the pool's events paces `getTransaction` calls and
waits and retries on 429 (backoff, up to a time limit). The RPC URL can be set in the page (kept in localStorage);
`?rpc=` still works.
- must succeed: a pool with 30 transactions loads through a test RPC proxy that answers 429 after 10
  `getTransaction` per 10 s; the observer table shows all 30.
- must fail: when the proxy refuses for longer than the limit, the page shows one readable error ("the RPC is
  rate limiting; set a dedicated RPC") and keeps the previous pool data; it never shows a partial event list, and
  withdraw stays refused (the existing tree count check).

**REQ-182 Clear steps and state.** The page shows three steps: 1 wallet, 2 pool, 3 action (Investor, Borrower,
Observer as tabs). A disabled button says why (for example "connect a wallet first", "load the pool first").
- must succeed: before connect, the deposit button is disabled and shows "connect a wallet first"; after connect
  and load it is enabled.
- must fail: an action started while the pool is reloading after the previous one waits for the reload (the
  "events show 5 notes, the tree holds 6" case seen on 6 Dec cannot be reached by clicking).

**REQ-183 Readable progress and errors.** Each action shows its stage (proving, waiting for wallet, sending,
confirmed) with the explorer link at the end. Errors appear as a short message near the action and in the
activity log; raw JSON-RPC bodies only in the log's details.
- must succeed: a deposit shows "waiting for wallet", then "confirmed" with a link.
- must fail: a 429 or a relayer error is never shown only as raw JSON.
- must fail: Draw with an empty or half-pasted KYC or attestation box says which box is wrong ("paste the KYC
  credential JSON"), not "Unexpected end of JSON input" (seen on 8 Dec).

**REQ-184 Wallet panel.** After connect the header shows the short address, SOL and pool USDC balance, the
cluster, and a Disconnect button.
- must succeed: balances match the chain after a deposit (USDC down by the amount).
- must fail: no Solana wallet installed gives "install Phantom or Solflare (devnet)" and no exception.

**REQ-185 Pool address.** The pool field starts empty with a "Demo pools" list (pool 1 and pool 2 from
DEVNET-v2.md) and a copy button; the relayer check stays.
- must succeed: choosing pool 2 with pool 2's relayer loads.
- must fail: a pool that is not the relayer's pool is refused (unchanged message).

**REQ-186 Small screens.** At 375 px width the page is one column and has no horizontal scroll.
- must succeed: `document.documentElement.scrollWidth <= innerWidth` at 375 px, in both themes.

**REQ-187 No safety regressions.** Text from the relayer, the chain or files is still set as text only; the fee
limit, confirm dialog, notes kept before sending and the SharesMoved message stay.
- must succeed: web-check 14/14 and the existing browser-check 6/6 still pass.

**REQ-188 Relayer survives a short RPC failure.** Before it signs, the relayer retries a failed RPC read
(network error or 429, for example `getLatestBlockhash`) a few times with backoff. Seen on 8 Dec: one draw failed
with "failed to get recent blockhash: TypeError: fetch failed".
- must succeed: with a test RPC proxy that drops the first `getLatestBlockhash`, a draw still lands.
- must fail: a send whose result is unknown is never sent again with a new blockhash; the relayer answers
  "status unknown, check <signature>" (a second draw with the same attestation is refused on-chain anyway).

Style (owner's choice, 8 Dec): dark first, purple accent in the spirit of a wallet app (own colours and layout,
no copied assets or branding); Light and System stay available (REQ-180).

Process: before code, a static mockup (light and dark, desktop and 375 px) is rendered in headless Chromium and
shown to the owner. No bundler or framework is added; the page stays one HTML file plus `client.bundle.js`.

## 11. Demo and submission readiness (approved 8 Dec 2026, owner's blanket approval)

Why: the owner's v2.1 run on devnet (8 Dec) worked, but a draw still needed two terminal commands (KYC
credential, attestation) and the page server (`python3 -m http.server`) lists the whole repo, `.git` included.
The capstone brief (due 14 Dec 04:59 PKT) asks for tests passing on devnet with a screenshot in the README, and a
demo of under 5 minutes. The program does not change. Local tests: `scripts/v2/demo-spec.ts` (local validator).

**REQ-189 One command for the local demo.** `npm run demo` (`scripts/v2/demo.ts`) starts in one process the
page server on 127.0.0.1:8080, the pool's relayer on 127.0.0.1:8787 and the demo issuer (REQ-190) on
127.0.0.1:8788, prints the page URL and stops all three on Ctrl+C. The page server serves only `web/v2/` and
`zk/keys/`; `/` redirects to `/web/v2/`.
- must succeed: `/web/v2/`, `/web/v2/client.bundle.js` and `/zk/keys/withdraw_final.zkey` answer 200; `/` redirects.
- must fail: `/.git/config`, `/package.json`, `/scripts/v2/lib.ts`, `/web/v2/../../.git/HEAD` (also
  percent-encoded) and `/zk/` answer 404; no directory listing anywhere.

**REQ-190 Demo issuer from the page.** A local stand-in for the fund admin and the attestor, only on
127.0.0.1 and only when started with `--demo-issuer` (`npm run demo` sets it). `GET /kyc/<1|2>` returns that
demo borrower's KYC credential; `POST /attest {borrowerId, collateral}` returns a fresh attestation for the
relayer's pool, signed by the attestor key. The Borrow tab shows "Get demo KYC credential" and "Get demo
attestation" only when the issuer answers, and fills the boxes; pasting JSON works as before.
- must succeed: on a local validator, the two buttons fill both boxes and a draw of 50 USDC at 900 bps lands
  (LoanDrawn row in the observer table).
- must fail: issuer not running: the buttons are hidden and a pasted credential and attestation still draw.
- must fail: a request with another Origin than the page is refused (no CORS header, 403); a borrower other than
  1 or 2, a collateral that is not a positive USDC amount within u64, or a borrowerId that is not 32-byte hex
  gives 400; there is no pool parameter (it never signs for another pool).

**REQ-191 Lighter reload after an action.** "Load pool" reads the whole history (REQ-181 unchanged). The
reload after an action reads only signatures newer than the newest one already read and appends their
events; if the NoteCreated count then differs from the tree's next index, it reads the whole history instead.
- must succeed: after a deposit through the test proxy, the reload sends at most 2 `getTransaction` calls and the
  observer table equals the chain's events.
- must fail: when the proxy hides the newest signature once, the incremental list disagrees with the tree and the
  page falls back to a full read; the table still equals the chain.

**REQ-192 Status that stays true.** After any reload, `#msg-load` gives the current event count; note cards show
USDC values with 2 decimals.
- must succeed: after a deposit, `#msg-load` names the same count as the `#events` rows.
- must fail: a note worth 19.9999994 USDC is not shown as "19.999999" (it shows "20.00").

**REQ-193 Devnet tests without spending SOL.** `npm run test:devnet -- --pool <id>` runs on the deployed program
and pool: the refusal checks by simulation (`devnet-negative.ts`) and read-only checks (program account
executable and owned by the upgradeable loader; vault USDC at least `idle`; tree next index equals the
NoteCreated events; each loan's `note_posted` flag matches its LoanNotePosted events, at most one per loan, and
there is one loan account per LoanDrawn). Loans without a posted note are listed on an INFO line, not as a FAIL:
e2e leaves "sme-2" without a note on purpose so that the auditor flags it (section 9, Q3; changed 8 Dec 2026 with
the owner's approval). It prints PASS or FAIL lines and a summary, and exits 1 on any FAIL. Its output is the
screenshot in the README.
- must succeed: on a local validator with an e2e pool, every line PASS, exit 0.
- must fail: pointed at a pool id with no pool, it prints FAIL lines and exits 1 (no crash, no stack trace).

## 12. No loan without its note (approved 8 Dec 2026, owner's blanket approval)

Why: the relayer sends `draw_loan` and `post_loan_note` as two transactions. In REQ-188 b the draw lands, its
answer is lost, the relayer rightly does not send it again, and then it never posts the note (shown by the
failing run of REQ-194 a: no note within 30 s). The fund admin cannot see such a loan with the viewing key.
(e2e's loan "sme-2" has no note on purpose, so that the auditor flags it; that is not this bug.) The program already allows one note per loan (`note_posted`, REQ-133), so posting again
is safe. The program does not change. Local tests: `scripts/v2/note-spec.ts` (local validator).

**REQ-194 The relayer posts every reviewed loan note.** Before it sends a draw, the relayer writes the
reviewed encrypted note to a journal file in the demo state folder (one file per pool), keyed by the loan
commitment. It removes the entry when the loan's `note_posted` is true, or when no loan exists 2 minutes after
the entry was written (the draw can no longer land), or at once when the draw is refused. It checks the journal
when it starts and every 5 seconds, and posts the note of any loan that exists without one. A draw that landed
is answered 200 with its signature even if the note could not be posted yet.
Journal file: `relayer-notes-<pool address>.json` in `ACP_V2_DIR`, a JSON object
`{ "<0x loan commitment>": { "note": "<0x encrypted note>", "at": <ms since 1970> } }`. Closing the relayer's
HTTP server stops its journal loop.
- must succeed a: a draw whose sendTransaction answer is lost (answer "status unknown", draw sent once, REQ-188
  b unchanged) has its LoanNotePosted within 30 s, and the journal entry is gone.
- must succeed b: a draw that lands while the answer to its `post_loan_note` is lost is answered 200 with the
  draw signature; the note is on chain within 30 s and no second `post_loan_note` is sent.
- must succeed c: a relayer that starts with a journal entry for a loan that exists without a note posts it
  within 30 s.
- must fail d: an entry for a loan that does not exist and is older than 2 minutes is dropped and nothing is
  sent.
- must fail e: a draw the program refuses (attestation signed by another key) leaves no journal entry and sends
  no `post_loan_note`.
