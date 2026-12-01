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
