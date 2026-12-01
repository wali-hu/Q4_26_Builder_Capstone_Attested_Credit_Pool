# Attested Credit Pool: progress

Deadline: shipped to devnet by Sat 12 Dec 2026, 23:59 UTC (13 Dec 04:59 PKT). Demo Days 15 to 16 Dec.

| Day | Date | Phase | Status |
|---|---|---|---|
| 1 | Tue 1 Dec | SPECIFY: docs/SPEC.md, then scaffold | done, SPEC approved (F1 to F9), REQ-80 added |
| 2 | Tue 1 Dec (early) | TESTS FIRST (LiteSVM, failing run) | done: 81 tests, 81 failing (expected) |
| 3 to 6 | 3 to 6 Dec | BUILD IX-01 to IX-09 | |
| 7 | Mon 7 Dec | VERIFY (adversarial, CU, fresh review) | |
| 8 | Tue 8 Dec | devnet deploy + scripted E2E (asks first) | |
| 9 to 10 | 9 to 10 Dec | demo client | |
| 11 | Fri 11 Dec | README, diagram, deck outline, video script | |
| 12 | Sat 12 Dec | buffer + submission | |

## Log

### 1 Dec 2026
- Read: SPEC-final.md Section 1 (79 requirements, IX-01 to IX-09), capstone-spec/NOTES.md, skill anchor.md, week 2/3/5 NOTES.
- Wrote `docs/SPEC.md`: every REQ with must-succeed / must-fail, expected error code, test name; 9 flags.
- Tests: 0 written. Scaffold: not yet (after approval).
- Next: your OK on F1 to F9, then `anchor init` (Anchor 1.1.2) in this folder.
- Approved: F1 (REQ-80, 6033 PoolValueZero), F2 (<= 0 refused), F3 boundaries, F4 framework codes,
  F5 with condition (Day 7: WrongPool test per instruction with the other pool's accounts), F8 to README.
- Scaffold (hand-written, mirrors week 3/5): Anchor.toml, workspace Cargo.toml, program `attested_credit_pool`
  (id GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm), deps pinned (anchor 1.1.2, litesvm 0.10.0), .gitignore
  (keypairs, target, logs, PROMPT.md).
- Program interface only: state.rs (Pool, Loan, LoanStatus, EvidenceRecord), error.rs (6000 to 6033 in SPEC order),
  9 instruction account structs (names and signer/mut flags), every handler `todo!()`.
- Tests: `programs/attested_credit_pool/tests/spec/` (one binary): common.rs harness, uc01 to uc09, rules.rs
  (8 deterministic rule cases), fuzz.rs (`rules_fuzz_two_pools`, seeded, 400 steps, every rule after every step).
- `anchor build`: OK, 6 min 25 s (first build). `cargo test --test spec`: 0 passed, 81 failed, 5 min 13 s
  (log: logs/day2-failing-run.log). All 81 fail at `not yet implemented: IX-01 create_pool`.
- Next: BUILD IX-01 to IX-09 in card order (Days 3 to 6), after your OK.
