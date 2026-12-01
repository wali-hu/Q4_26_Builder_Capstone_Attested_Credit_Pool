# Capstone build: verified facts and surprises

For the tutor chat (`study/`, `skills/solana-builder/`). Only facts checked against crate source, a test run or a
live cluster go here, each with how it was checked.

## 1 Dec 2026 (scaffold and failing run)

- **litesvm-token 0.10.0 cannot create a Token-2022 mint by default.** `CreateMint::token_program_id(...)` exists,
  but without the crate feature `token-2022` the crate uses `spl_token_interface`, whose
  `initialize_mint2` calls `check_program_account` and returns `IncorrectProgramId` for any program id other than
  classic Token (source: `litesvm-token-0.10.0/src/lib.rs` lines 25 to 30, `create_mint.rs` send(),
  `spl-token-interface` `check_program_account`). Workaround used in the tests: write an 82-byte base mint
  (COption tag u32 + key, supply u64, decimals u8, is_initialized u8, COption freeze) owned by Token-2022 straight
  into the bank with `svm.set_account` (needs the `solana-account` dev-dependency, pinned 3.4.0).
- An Anchor 1.1.2 program with stub handlers (`todo!()`) still gives a full IDL and a client API
  (`instruction::*`, `accounts::*`); the panic shows in LiteSVM as `InstructionError(0, ProgramFailedToComplete)`
  with the log `not yet implemented: ...`.
- Every module exporting a function named `handler`, re-exported with `pub use instructions::*`, gives the
  warning "ambiguous glob re-exports" (anchor build log, 1 Dec).
- Build times on this WSL: first `anchor build` 6 min 25 s (includes compiling the tests for the IDL step);
  `cargo test --test spec` with 81 tests, 4 threads: 5 min 13 s (mostly compiling the test binary again in the
  test profile), tests themselves 31 s.

## 2 Dec 2026 (BUILD)

- **Anchor 1.1.2 deserializes every non-init account before running any constraint.** Generated
  `try_accounts` = (1) deserialize all non-init fields in order, (2) all `init` / `init_if_needed` fields,
  (3) duplicate-mutable-account checks, (4) the other constraints in field order (source:
  `anchor-syn-1.1.2/src/codegen/accounts/try_accounts.rs`, `generate` and `generate_constraints`).
  Consequence: an `address = pool.usdc_mint @ WrongMint` constraint cannot beat a missing typed account. With a
  typed vault, a fake mint (whose ATA(pool, fake) never exists) fails with 3012 AccountNotInitialized, not
  6011. Fix used: vault and the withdraw share account are `UncheckedAccount`, the vault pinned by
  `address = get_associated_token_address(&pool.key(), &pool.usdc_mint)`, the share account checked in the
  handler (owner program, mint, owner). Checked by the spec tests (req_49 and the fuzz's fake-mint cases).
- Inside one field the order is: seeds, associated_token, mut, dup, signer, has_one, raw constraint, owner,
  rent_exempt, executable, close, then address / token / mint (source: same crate, `constraints.rs`
  `linearize`). So seeds run before has_one (the F5 finding, now read in source).
- A second `init` on an existing PDA gives System `Custom(0)` (AccountAlreadyInUse): confirmed by req_09 and
  req_61 passing.
- `anchor build --no-idl` after a small change: 4 to 10 s; `cargo test --test spec` (81 tests): about 35 s
  incremental, tests themselves 17 to 30 s.

## 2 Dec 2026 (fuzz harness steering, approved)

- A random-sequence fuzz with a "must reach every action" check can fail for reasons that have nothing to do with the
  program: here loans need attest -> 2 approvals -> draw within 30 days and a write-off needs 90 days, while actions
  picked one of the 6 newest loans (mostly still Requested). Error-code histograms of the failing runs showed only
  correct refusals. Fix: steer half of the loan choices to loans where the action can succeed and make time jumps
  match the flow; keep half purely random and leave the rule checks untouched (decision F10 in docs/SPEC.md).
- Seed caveat: the harness uses `Rng(seed | 1)`, so seeds 2 and 3 (any even seed and the next odd one) run the same
  sequence.
- Coverage is still probabilistic: default seed + 13 of 14 other seeds pass at 400 steps; seed 12345 never reaches
  a write-off (a defaulting loan is repaid by the random half before a 91-day warp comes). No rule broke on any seed.
