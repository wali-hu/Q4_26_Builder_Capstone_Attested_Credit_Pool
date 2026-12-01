# Attested Credit Pool: test spec (rule list)

Source of truth: `assignments/capstone-spec/SPEC-final.md` Section 1 (v3, 19 Nov 2026). This file turns every
requirement into a must-succeed / must-fail case and names the test that will check it. Requirement text is not
changed here; anything that needs a change is listed under "Flags" at the end and waits for approval.

Status: APPROVED 1 Dec 2026 with decisions F1 to F9 (see "Decisions" at the end). REQ-80 added (F1).

## Conventions

- Amounts in USDC base units (6 decimals). `1,000 USDC` = `1_000_000_000`. Shares have the same decimals.
- **V** = pool value = `pool.idle_usdc + pool.total_outstanding` (recorded, never the vault balance).
  **S** = share mint supply.
- Default pool `P1` (used unless a case says otherwise): admin F, stablecoin M (classic SPL Token, 6 decimals),
  attestor T, committee [A, B, C], threshold 2, max LTV 6,000 bps, fee 200 bps, loan term 90 days,
  max attestation age 30 days, pool_id 1.
- Borrower B in the spec examples is a different wallet from committee member B. In tests: borrower `bor`,
  committee `m_a`, `m_b`, `m_c`, attestor `att`, admin `adm`, investor `inv`, stranger `x`.
- "Refused" means: the transaction fails with the named error AND the state the case names is unchanged
  (accounts, token balances).
- Each test triggers exactly one failure condition, so the order of checks inside an instruction does not
  change the expected error.
- Tests: LiteSVM, Rust, one test per requirement named `req_NN_...`. Rules (REQ-43, 44, 45, 46, 49, 59, 77, 78)
  are checked by one seeded random-sequence fuzz test over two pools that asserts every rule after every step.

### Expected error codes

Custom errors (`#[error_code]`, 6000 + index), in this fixed order:

| Code | Name | Code | Name | Code | Name |
|---|---|---|---|---|---|
| 6000 | InvalidThreshold | 6011 | WrongMint | 6022 | NotBorrower |
| 6001 | CommitteeTooLarge | 6012 | NotAttestor | 6023 | NotEnoughApprovals |
| 6002 | DuplicateMember | 6013 | EvidenceMismatch | 6024 | LtvExceeded |
| 6003 | InvalidLtv | 6014 | AlreadyAttested | 6025 | InsufficientLiquidity |
| 6004 | FeeTooHigh | 6015 | SelfAttestation | 6026 | AttestationExpired |
| 6005 | AttestorIsAdmin | 6016 | WrongPool | 6027 | LoanNotDrawn |
| 6006 | AttestorInCommittee | 6017 | NotCommitteeMember | 6028 | InsufficientShares |
| 6007 | InvalidTerm | 6018 | AlreadyApproved | 6029 | ZeroPayout |
| 6008 | InvalidAttestationAge | 6019 | NotAttested | 6030 | NotAdmin |
| 6009 | ZeroAmount | 6020 | InvalidLoanStatus | 6031 | NotYetDue |
| 6010 | ZeroShares | 6021 | SelfApproval | 6032 | MathOverflow |
|  |  |  |  | 6033 | PoolValueZero |

Framework errors (see flag F4): duplicate `init` = System `Custom(0)` (AccountAlreadyInUse);
non-classic-Token mint in `Account<Mint>` = Anchor 3007 (AccountOwnedByWrongProgram).

---

## UC-01 Create a lending pool (IX-01 create_pool)

**REQ-01** Pool records the settings it was given.
- Must succeed: P1 settings -> pool shows M, T, [A, B, C] (len 3, slots 3 and 4 = default), threshold 2, 6,000, 200,
  7,776,000 s, 2,592,000 s; idle 0, outstanding 0; share mint has decimals 6 and authority = pool PDA; vault = ATA(pool, M).
- Must fail: any field differs from the input.
- Test: `req_01_create_pool_records_settings`

**REQ-02** Signer is recorded as admin.
- Must succeed: F signs -> `pool.admin == F`.
- Must fail: admin is any other key.
- Test: `req_02_signer_is_admin`

**REQ-03** Threshold 0 refused.
- Must succeed: threshold 1 with [A, B, C] creates.
- Must fail: threshold 0 with [A, B, C] -> 6000 InvalidThreshold; pool account does not exist.
- Test: `req_03_zero_threshold_refused`

**REQ-04** Threshold above committee size refused.
- Must succeed: threshold 3 with [A, B, C] creates.
- Must fail: threshold 4 with [A, B, C] -> 6000 InvalidThreshold.
- Test: `req_04_threshold_above_committee_refused`

**REQ-05** More than 5 members refused.
- Must succeed: 5 members creates.
- Must fail: 6 members -> 6001 CommitteeTooLarge.
- Test: `req_05_six_members_refused`

**REQ-06** Duplicate member refused.
- Must succeed: [A, B, C] creates.
- Must fail: [A, B, A] -> 6002 DuplicateMember.
- Test: `req_06_duplicate_member_refused`

**REQ-07** Max LTV above 10,000 bps refused.
- Must succeed: 10,000 bps creates.
- Must fail: 10,001 bps -> 6003 InvalidLtv.
- Test: `req_07_ltv_above_10000_refused`

**REQ-08** Fee above 2,000 bps refused.
- Must succeed: 2,000 bps creates (0 bps also creates).
- Must fail: 2,001 bps -> 6004 FeeTooHigh.
- Test: `req_08_fee_above_2000_refused`

**REQ-09** Same admin + same identifier refused.
- Must succeed: F creates pool_id 1, then F creates pool_id 2; another admin G creates pool_id 1.
- Must fail: F creates pool_id 1 again -> System `Custom(0)`; pool 1 bytes unchanged.
- Test: `req_09_duplicate_pool_id_refused`

**REQ-52** Max LTV 0 refused.
- Must succeed: 1 bps creates.
- Must fail: 0 bps -> 6003 InvalidLtv.
- Test: `req_52_zero_ltv_refused`

**REQ-53** Attestor = admin refused.
- Must succeed: attestor T != F creates.
- Must fail: F names F as attestor -> 6005 AttestorIsAdmin.
- Test: `req_53_attestor_is_admin_refused`

**REQ-54** Attestor in committee refused.
- Must succeed: attestor T, committee [A, B].
- Must fail: attestor T, committee [A, T] -> 6006 AttestorInCommittee.
- Test: `req_54_attestor_in_committee_refused`

**REQ-55** Non-classic-Token stablecoin refused.
- Must succeed: classic SPL Token mint creates.
- Must fail: Token-2022 mint -> Anchor 3007 AccountOwnedByWrongProgram; no pool.
- Test: `req_55_token2022_mint_refused`

**REQ-56** Loan term 0 refused.
- Must succeed: 1 s creates.
- Must fail: 0 s -> 6007 InvalidTerm; -1 s -> 6007 InvalidTerm (F2).
- Test: `req_56_zero_loan_term_refused`

**REQ-57** Max attestation age 0 refused.
- Must succeed: 1 s creates.
- Must fail: 0 s -> 6008 InvalidAttestationAge; -1 s -> 6008 InvalidAttestationAge (F2).
- Test: `req_57_zero_attestation_age_refused`

## UC-02 Deposit (IX-02 deposit)

**REQ-10** First deposit: shares = deposit.
- Must succeed: empty P1, investor I deposits 1,000 -> I holds 1,000 shares, V = 1,000, idle = 1,000, vault = 1,000.
- Must fail: shares != deposit.
- Test: `req_10_first_deposit_one_to_one`

**REQ-11** Later deposit: shares = floor(deposit * S / V).
- Must succeed: pool with V = 1,100 and S = 1,000 (setup, flag F9: fee 1,000 bps, 1,000 deposited, a 1,000 loan
  drawn and repaid with a 100 fee); deposit 110 -> 100 shares.
- Must fail: rounding up (extra case: deposit 1 base unit more than an exact multiple still gives the floor).
- Test: `req_11_later_deposit_pro_rata_floor`

**REQ-12** Zero deposit refused.
- Must succeed: deposit 1 base unit into an empty pool.
- Must fail: deposit 0 -> 6009 ZeroAmount; balances unchanged.
- Test: `req_12_zero_deposit_refused`

**REQ-58** Deposit that mints 0 shares refused.
- Must succeed: S = 1,000, V = 1,010 (a repaid 500 loan with fee 10), deposit 2 base units -> 1 share.
- Must fail: deposit 1 base unit -> 6010 ZeroShares; no USDC moves, S unchanged.
- Test: `req_58_zero_share_deposit_refused`

**REQ-80** (added 1 Dec 2026, F1) Refusal. If a pool has shares outstanding and a pool value of zero, the program
shall refuse a deposit. UC-02.
- Must succeed: n/a (a pool with S > 0 and V = 0 is dead by design); a pool with S > 0 and V > 0 still accepts deposits.
- Must fail: S = 1,000, V = 0 (1,000 deposited, a 1,000 loan with collateral 2,000 drawn and written off),
  deposit 100 -> 6033 PoolValueZero; no USDC moves.
- Test: `req_80_deposit_into_zero_value_pool_refused`

## UC-03 Request a loan (IX-03 request_loan)

**REQ-60** Any wallet may request.
- Must succeed: wallet B unknown to the pool requests 500 with a new hash -> loan exists.
- Must fail: none (open access by design).
- Test: `req_60_any_wallet_can_request`

**REQ-13** Request recorded with status Requested.
- Must succeed: B requests 500 with hash H, nonce 0 -> loan {pool P1, borrower B, nonce 0, amount 500, hash H,
  status Requested, approvals 0, collateral 0, fee 0}; evidence record {pool P1, loan} exists.
- Must fail: any field differs.
- Test: `req_13_request_recorded_requested`

**REQ-62** Request time recorded.
- Must succeed: clock t -> `loan.requested_at == t`.
- Must fail: any other time.
- Test: `req_62_request_time_recorded`

**REQ-14** Zero amount refused.
- Must succeed: amount 1 base unit.
- Must fail: amount 0 -> 6009 ZeroAmount; loan and evidence accounts do not exist.
- Test: `req_14_zero_request_refused`

**REQ-61** Evidence hash reused in the same pool refused.
- Must succeed: same hash H in a different pool P2 is accepted; a different hash in P1 is accepted.
- Must fail: any borrower (B or B2) requests with H again in P1 -> System `Custom(0)`; no new loan.
- Test: `req_61_reused_evidence_hash_refused`

## UC-04 Attest collateral (IX-04 attest_collateral)

**REQ-15** Only the pool's attestor.
- Must succeed: T attests.
- Must fail: X attests -> 6012 NotAttestor; loan unchanged.
- Test: `req_15_non_attestor_refused`

**REQ-16** Value recorded, status Attested.
- Must succeed: T attests 1,000 with H -> collateral 1,000, status Attested.
- Must fail: value or status differs.
- Test: `req_16_attestation_records_value`

**REQ-47** Attestation time recorded.
- Must succeed: clock t -> `loan.attested_at == t`.
- Must fail: any other time.
- Test: `req_47_attestation_time_recorded`

**REQ-17** Hash mismatch refused.
- Must succeed: attest with H.
- Must fail: attest with H2 -> 6013 EvidenceMismatch.
- Test: `req_17_evidence_mismatch_refused`

**REQ-18** Second attestation refused.
- Must succeed: first attestation 1,000.
- Must fail: second attestation 2,000 -> 6014 AlreadyAttested; value stays 1,000. (Also refused from Drawn,
  Repaid, WrittenOff: attest only from Requested.)
- Test: `req_18_second_attestation_refused`

**REQ-19** Zero value refused.
- Must succeed: value 1 base unit.
- Must fail: value 0 -> 6009 ZeroAmount.
- Test: `req_19_zero_collateral_refused`

**REQ-51** Attestor attesting own loan refused.
- Must succeed: T attests B's loan.
- Must fail: T requests a loan, T attests it -> 6015 SelfAttestation.
- Test: `req_51_self_attestation_refused`

## UC-05 Approve a loan (IX-05 approve_loan)

**REQ-20** Only committee members.
- Must succeed: A approves.
- Must fail: X approves -> 6017 NotCommitteeMember.
- Test: `req_20_non_member_refused`

**REQ-21** Count rises by one.
- Must succeed: A approves -> approval_count 1, bit 0 set; then B -> count 2.
- Must fail: count changes by other than 1.
- Test: `req_21_approval_increments`

**REQ-22** Second approval by the same member refused.
- Must succeed: A then B.
- Must fail: A then A -> 6018 AlreadyApproved; count stays 1.
- Test: `req_22_double_approval_refused`

**REQ-23** Unattested loan refused.
- Must succeed: approve after attestation.
- Must fail: approve a Requested loan -> 6019 NotAttested.
- Test: `req_23_approve_unattested_refused`

**REQ-24** Drawn loan refused.
- Must succeed: a member approves an Attested loan (REQ-21).
- Must fail: member B (not yet approved; A and C approved before the draw) approves a Drawn loan -> 6020
  InvalidLoanStatus. B instead of the spec's C so the case triggers one condition only (C would also be AlreadyApproved).
- Test: `req_24_approve_drawn_refused`

**REQ-63** Repaid loan refused.
- Must succeed: (as REQ-24).
- Must fail: member B approves a Repaid loan -> 6020 InvalidLoanStatus (B, as in REQ-24).
- Test: `req_63_approve_repaid_refused`

**REQ-50** Member approving own loan refused.
- Must succeed: B approves A's loan.
- Must fail: A requests, A approves own loan -> 6021 SelfApproval.
- Test: `req_50_self_approval_refused`

## UC-06 Draw a loan (IX-06 draw_loan)

Draw setup unless stated: P1, I deposited 1,000; borrower B requested 500 with H; T attested 1,000; members A and C approved.

**REQ-25** Only the loan's borrower.
- Must succeed: B draws.
- Must fail: X draws (with X's own USDC account) -> 6022 NotBorrower; no USDC moves.
- Test: `req_25_non_borrower_draw_refused`

**REQ-26** Amount moves pool -> borrower.
- Must succeed: B receives 500; vault 500; idle 500.
- Must fail: any other amount.
- Test: `req_26_draw_transfers_amount`

**REQ-27** Outstanding += amount.
- Must succeed: outstanding 0 -> 500.
- Must fail: other value.
- Test: `req_27_draw_adds_outstanding`

**REQ-28** Fee = ceil(amount * fee_bps / 10,000), fixed at draw.
- Must succeed: 500 at 200 bps -> fee 10. Extra: 500.000001 at 200 bps -> fee 10.000001 (rounded up).
- Must fail: fee rounded down.
- Test: `req_28_fee_fixed_rounded_up`

**REQ-64** Status Drawn.
- Must succeed: status Drawn after draw.
- Must fail: any other status.
- Test: `req_64_draw_sets_drawn`

**REQ-65** Draw time recorded.
- Must succeed: clock t -> `drawn_at == t`.
- Must fail: any other time.
- Test: `req_65_draw_time_recorded`

**REQ-66** Due = draw time + loan term.
- Must succeed: t -> `due_at == t + 7,776,000`.
- Must fail: any other value.
- Test: `req_66_due_date_set`

**REQ-29** Approvals below threshold refused.
- Must succeed: 2 approvals with threshold 2.
- Must fail: 1 approval -> 6023 NotEnoughApprovals.
- Test: `req_29_not_enough_approvals_refused`

**REQ-30** amount * 10,000 > collateral * max LTV refused.
- Must succeed: collateral 1,000, loan 600.000000 draws.
- Must fail: collateral 1,000, loan 600.000001 -> 6024 LtvExceeded.
- Test: `req_30_ltv_exceeded_refused`

**REQ-31** Recorded idle < amount refused.
- Must succeed: idle 500, loan 500.
- Must fail: idle 400, loan 500 -> 6025 InsufficientLiquidity (also when someone donated 100 directly to the vault).
- Test: `req_31_insufficient_liquidity_refused`

**REQ-32** Second draw refused.
- Must succeed: first draw.
- Must fail: draw again -> 6020 InvalidLoanStatus; no USDC moves.
- Test: `req_32_double_draw_refused`

**REQ-48** Unattested loan refused.
- Must succeed: attested loan draws.
- Must fail: Requested loan -> 6019 NotAttested; no USDC moves.
- Test: `req_48_draw_unattested_refused`

**REQ-67** Attestation older than max age refused.
- Must succeed: drawn exactly 30 days after attestation (`now - attested_at == max_age`, F3).
- Must fail: drawn 31 days after attestation -> 6026 AttestationExpired.
- Test: `req_67_stale_attestation_refused`

**REQ-68** Repaid loan refused.
- Must succeed: (as REQ-26).
- Must fail: draw a Repaid loan -> 6020 InvalidLoanStatus; no USDC moves.
- Test: `req_68_draw_repaid_refused`

## UC-07 Repay a loan (IX-07 repay_loan)

**REQ-33** Only the borrower.
- Must succeed: B repays.
- Must fail: X repays -> 6022 NotBorrower.
- Test: `req_33_non_borrower_repay_refused`

**REQ-34** Amount + fee moves borrower -> pool.
- Must succeed: B pays 510; vault +510; idle +510.
- Must fail: other amount.
- Test: `req_34_repay_transfers_amount_plus_fee`

**REQ-35** Outstanding -= amount.
- Must succeed: 500 -> 0.
- Must fail: other value.
- Test: `req_35_repay_reduces_outstanding`

**REQ-69** Status Repaid.
- Must succeed: status Repaid.
- Must fail: other status.
- Test: `req_69_repay_sets_repaid`

**REQ-70** Repay time recorded.
- Must succeed: clock t -> `closed_at == t`.
- Must fail: other time.
- Test: `req_70_repay_time_recorded`

**REQ-36** Undrawn loan refused.
- Must succeed: Drawn loan repays.
- Must fail: Attested loan -> 6027 LoanNotDrawn (Requested also 6027).
- Test: `req_36_repay_undrawn_refused`

**REQ-37** Second repay refused.
- Must succeed: first repay.
- Must fail: repay again -> 6020 InvalidLoanStatus; no USDC moves.
- Test: `req_37_double_repay_refused`

**REQ-79** Written-off loan refused.
- Must succeed: (as REQ-34).
- Must fail: repay a WrittenOff loan -> 6020 InvalidLoanStatus; no USDC moves.
- Test: `req_79_repay_written_off_refused`

## UC-08 Withdraw (IX-08 withdraw)

**REQ-38** Payout = floor(shares * V / S).
- Must succeed: S = 1,000, V = 1,010 all idle, withdraw 1,000 -> receives 1,010.
- Must fail: payout rounded up (extra case with a non-exact ratio).
- Test: `req_38_withdraw_pays_pro_rata_floor`

**REQ-39** Shares cancelled.
- Must succeed: S 1,000, withdraw 400 -> S 600, holder 600.
- Must fail: other supply.
- Test: `req_39_withdraw_burns_shares`

**REQ-40** Recorded idle < payout refused.
- Must succeed: V 1,000 with 500 lent, withdraw 500 shares.
- Must fail: withdraw 600 shares -> 6025 InsufficientLiquidity.
- Test: `req_40_withdraw_insufficient_liquidity_refused`

**REQ-41** More shares than held refused.
- Must succeed: holds 100, withdraws 100.
- Must fail: withdraws 101 -> 6028 InsufficientShares.
- Test: `req_41_withdraw_more_than_held_refused`

**REQ-42** Zero shares refused.
- Must succeed: withdraw 1 share (where it pays > 0).
- Must fail: withdraw 0 -> 6009 ZeroAmount.
- Test: `req_42_withdraw_zero_refused`

**REQ-71** Zero payout refused.
- Must succeed: S 1,000, V 400 (a 600 loan written off), withdraw 3 base units of shares -> pays 1 base unit.
- Must fail: withdraw 1 base unit of shares -> 6029 ZeroPayout; share not burned.
- Test: `req_71_zero_payout_refused`

## UC-09 Write off a loan (IX-09 write_off_loan)

**REQ-72** Only the admin.
- Must succeed: F writes off an overdue loan.
- Must fail: X writes off -> 6030 NotAdmin.
- Test: `req_72_non_admin_write_off_refused`

**REQ-73** Outstanding -= amount.
- Must succeed: V 1,000 with 500 outstanding -> outstanding 0, V 500.
- Must fail: other value.
- Test: `req_73_write_off_reduces_outstanding`

**REQ-74** Status WrittenOff.
- Must succeed: status WrittenOff (and `closed_at` = write-off time, extra check).
- Must fail: other status.
- Test: `req_74_write_off_sets_status`

**REQ-75** Not yet due refused.
- Must succeed: at d + 1 (F3).
- Must fail: at d - 1 -> 6031 NotYetDue; at d -> 6031 NotYetDue (F3).
- Test: `req_75_write_off_before_due_refused`

**REQ-76** Not currently drawn refused.
- Must succeed: Drawn loan past due.
- Must fail: Repaid loan past due -> 6027 LoanNotDrawn (also Requested, Attested, WrittenOff).
- Test: `req_76_write_off_not_drawn_refused`

## Rules (one fuzz test: `rules_fuzz_two_pools`, seeded, N steps, every rule checked after every step)

Harness tracks per pool: deposits D, fees received Fr, withdrawals W, written-off principal X.
Actions drawn at random over two pools (different attestors and committees): deposit, request, attest, approve,
draw, repay, withdraw, write-off, clock jumps, direct USDC donation to a vault, random signers, wrong-pool loans,
wrong mints.

| Rule | Must hold after every step | Must fail (refused) |
|---|---|---|
| REQ-43 | `idle + outstanding == D + Fr - W - X` | n/a |
| REQ-44 | after any step except a write-off: `V_new * S_old >= V_old * S_new` (u128, only when S_old > 0 and S_new > 0, flag F6) | n/a |
| REQ-45 | every decrease of a vault balance = one successful draw by that loan's borrower or one withdraw by that share holder | draw/withdraw by a random signer |
| REQ-46 | no loan reaches Drawn unless `attested_at != 0` and the attest tx was signed by that pool's attestor | attest by a random wallet |
| REQ-49 | every action passing another mint (as stablecoin, vault or user account) is refused, balances unchanged | yes |
| REQ-59 | a direct donation leaves V and V / S unchanged | n/a |
| REQ-77 | any action on pool P with a loan of the other pool is refused, both pools unchanged | 6016 WrongPool |
| REQ-78 | `idle <= vault.amount` | n/a |

Each rule also gets one deterministic case so a failure points at one line:
`req_43_...`, `req_44_...`, `req_45_...`, `req_46_...`, `req_49_wrong_mint_refused` (6011),
`req_59_donation_not_counted`, `req_77_loan_of_other_pool_refused` (6016), `req_78_idle_never_exceeds_vault`.

---

## Decisions (approved 1 Dec 2026)

- F1 approved: REQ-80, error 6033 PoolValueZero.
- F2 approved: loan term and max attestation age `<= 0` refused, `-1` is a must-fail case.
- F3 approved: REQ-67 refuses only `now - attested_at > max_age`; REQ-75 refuses `now <= due_at`.
- F4 approved: tests assert System `Custom(0)` (REQ-09, REQ-61) and Anchor 3007 (REQ-55).
- F5 approved with a condition: Day 7 adds, for every instruction that takes a pool-bound account, a test passing the
  other pool's pool / loan / attestation account; it must fail with 6016 WrongPool.
- F6, F7, F9 accepted as written. F8 goes into the README.
- F10 (2 Dec 2026, approved by the project owner): the fuzz **harness** changed, the rules did not. Only two parts of
  `rules_fuzz_two_pools` changed: (1) loan choice: 50% pure random (one of the 6 newest loans, any state, as before),
  50% steered to a loan where the action can succeed (attest a Requested loan; approve / draw a loan with a fresh
  attestation and LTV in range; repay an even-numbered loan; write off an odd-numbered overdue loan); (2) warp: up to
  5 days, or 91 days while an odd-numbered ("defaulting") loan is drawn. Every rule check and the coverage check are
  byte-for-byte unchanged. Reason: with the old choice, no seed tried reached a write-off in 400 steps (rules held).

## Flags (as raised)

**F1. Deposit when V = 0 and S > 0 (needs a new requirement).** After every loan of a pool is written off and
nothing is idle, REQ-11 divides by V = 0. The program will refuse anyway (checked math), but there is no
requirement or test for it, and a 1:1 fallback would hand the new deposit to the old holders.
Proposal, **REQ-80 Refusal**: "If a pool has shares outstanding and a pool value of zero, the program shall refuse a
deposit." Must fail: S = 1,000, V = 0, deposit 100 -> new error 6033 PoolValueZero. Must succeed: n/a (pool is dead
by design).

**F2. Negative loan term / attestation age (rewording).** Both are `i64`. REQ-56 and REQ-57 only refuse zero, so
`-1` would pass: a negative term makes every loan instantly overdue (admin can write it off at once), a negative age
blocks every draw. Proposal: read "zero" as "zero or negative" (`<= 0` refused) and add `-1` as a must-fail case.

**F3. Boundaries (interpretation).** REQ-67 "older than": refuse only when `now - attested_at > max_age` (exactly 30
days still draws). REQ-75 "has not passed": refuse when `now <= due_at` (the due second belongs to the borrower;
write-off from `due_at + 1`). The spec tests (31 days, d - 1) pass either way; these add the edge cases.
Side effect, consistent with the state table: a borrower may still repay late, until the loan is written off.

**F4. Errors that the framework raises (interpretation).** The cards name PoolAlreadyExists (REQ-09),
EvidenceAlreadyUsed (REQ-61) and UnsupportedTokenProgram (REQ-55), but the cards also say they come from `init`
and the `Account<Mint>` owner check, which raise System `Custom(0)` and Anchor 3007. Proposal: tests assert those
framework codes; the three names are not added to the error enum (they could never be emitted).

**F5. Design note (no spec change).** Anchor checks `seeds` before `has_one` (week 2 finding). To get the spec's own
errors (WrongPool, NotAdmin, NotBorrower) instead of 2006, seeds use the stored fields (`loan.pool`, `loan.borrower`,
`loan.nonce`, `pool.admin`, `pool.pool_id`) and `has_one` does the binding. Same security: owner + discriminator +
seeds + has_one.

**F6. REQ-44 when S = 0 (interpretation).** Share value is undefined with no shares. The fuzz compares only when
both before and after have S > 0, with cross-multiplication in u128 (no division).

**F7. REQ-49 wording (interpretation).** "Into or out of the pool" = the vault and every token account the program
moves USDC through. Minting and burning the pool's own share token is not covered by this rule.

**F8. Known limitations (no change proposed, will go in README).** (a) An attestation that expires, or a loan that
never reaches the threshold, stays Attested forever, and its evidence hash can never be used again in that pool
(REQ-61; no cancel, out of scope); the borrower must submit re-dated documents with a new hash. (b) USDC donated
straight to the vault is never counted and cannot be recovered (no sweep). (c) A holder who burns their own shares
through the Token program gifts value to the others; if all shares are burned, the next depositor gets the leftover
value (REQ-10 gives 1:1).

**F9. Test setup (no change).** REQ-11 needs V = 1,100 with S = 1,000. Donations do not count (REQ-59), so the test
uses a pool with fee 1,000 bps: deposit 1,000, loan 1,000 (collateral 2,000), draw, repay 1,100.

## Counts

80 requirements = 72 single-instruction requirements + 8 rules. Planned tests: 80 `req_NN_*` (8 of them the
deterministic rule cases) + 1 fuzz test. Adversarial tests (Day 7) come on top.
