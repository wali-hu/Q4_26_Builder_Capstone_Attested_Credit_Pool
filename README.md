# Attested Credit Pool

A USDC lending pool on Solana for a private credit fund, where a loan pays out only after its evidence
has been checked by named wallets and by the program itself. A borrower requests a loan with the hash of
its collateral documents, the pool's attestor records the collateral value against that same hash,
credit committee members approve up to a threshold, and the program checks the loan-to-value limit and
the age of the attestation before any USDC leaves the vault. Investors deposit USDC for pool shares and
earn the fee borrowers pay; a loan that is not repaid can be written off after its due date.

Turbin3 Builders Cohort Q4 2026 capstone (Team World Labs: Muhammad Abdullah, `wali-hu`).
Anchor 1.1.2, devnet only, no mainnet deployment.

## The problem

A private credit fund pays out a loan after a valuer checks the collateral and a credit committee signs
off. Today that trail lives in the fund's own spreadsheets, emails and PDF files. Investors and auditors
see it only in periodic reports and have to trust that the fund followed its own rules: that the
collateral was really valued, that enough committee members approved, that the loan stayed within the
LTV limit.

This program turns each of those steps into a wallet-signed, timestamped on-chain record, and lets the
program, not the fund, refuse a payout that breaks a rule. An auditor can check every loan on-chain
without trusting the fund's records.

## Actors

| Actor | Signs | Role |
|---|---|---|
| Fund admin | `create_pool`, `write_off_loan` | Creates the pool and fixes its rules; writes off loans past their due date |
| Attestor (custodian or licensed valuer) | `attest_collateral` | Checks the documents behind the evidence hash and records the collateral value |
| Credit committee member (up to 5) | `approve_loan` | Approves attested loans; the pool needs `threshold` approvals |
| Borrower (SME) | `request_loan`, `draw_loan`, `repay_loan` | Requests with an evidence hash, draws the USDC, repays amount + fee |
| Investor (LP) | `deposit`, `withdraw` | Deposits USDC for shares, withdraws at the current share price |
| Auditor | nothing | Reads every pool and loan account on-chain |

The program refuses self-dealing by one wallet: the attestor cannot be the admin or a committee member,
cannot attest their own loan, and a member cannot approve their own loan.

## Architecture

![Architecture](docs/architecture.png)

Source: [docs/architecture.excalidraw](docs/architecture.excalidraw) (open it at excalidraw.com), generated
by `python3 docs/architecture.py`, which also checks that no arrow crosses another arrow or a box.

## Flow

```mermaid
flowchart LR
    A[Fund admin] -->|create_pool| P[(Pool + vault)]
    I[Investor] -->|deposit USDC, get shares| P
    B[Borrower] -->|request_loan + evidence hash| L[Loan: Requested]
    T[Attestor] -->|attest_collateral| L2[Loan: Attested]
    L --> L2
    C[Committee x threshold] -->|approve_loan| L2
    L2 -->|draw_loan: LTV, age, approvals, liquidity checked| D[Loan: Drawn]
    P -->|USDC to borrower| D
    D -->|repay_loan: amount + fee| R[Loan: Repaid]
    D -->|write_off_loan after due date| W[Loan: WrittenOff]
    R -->|fee raises share price| P
    W -->|loss lowers share price| P
    P -->|withdraw: burn shares| I
```

Loan status, with the one allowed "from" status per action:

```mermaid
stateDiagram-v2
    [*] --> Requested: request_loan
    Requested --> Attested: attest_collateral
    Attested --> Attested: approve_loan (one bit per member)
    Attested --> Drawn: draw_loan (approvals >= threshold)
    Drawn --> Repaid: repay_loan
    Drawn --> WrittenOff: write_off_loan (now > due_at)
    Repaid --> [*]
    WrittenOff --> [*]
```

`V` (pool value) = recorded idle USDC + outstanding principal, never the vault balance, so USDC sent
straight to the vault does not move the share price. `S` = share supply. A draw moves USDC from idle to
outstanding (V unchanged), a repayment adds the fee to V, a write-off removes the principal from V.

## Accounts and seeds

| Account | Address | Size | Rent paid by | Holds |
|---|---|---|---|---|
| `Pool` | PDA `["pool", admin, pool_id (u64 LE)]` | 344 bytes | admin | settings, committee, `idle_usdc`, `total_outstanding` |
| Share mint | PDA `["shares", pool]`, mint authority = pool PDA | 82 bytes | admin | the pool's share token (same decimals as the stablecoin) |
| Vault | ATA(pool PDA, USDC mint) | 165 bytes | admin | the pool's USDC; only the pool PDA can sign transfers out |
| `Loan` | PDA `["loan", pool, borrower, nonce (u64 LE)]` | 180 bytes | borrower | amount, evidence hash, collateral value, approval bitmap, fee, status, timestamps |
| `EvidenceRecord` | PDA `["evidence", pool, evidence_hash]` | 73 bytes | borrower | proof that a hash was used once in this pool |
| Investor shares | ATA(investor, share mint) | 165 bytes | investor | the investor's shares (created on first deposit) |

Every loan instruction binds the loan to the pool twice: the loan's own stored fields re-derive its PDA
(seeds), and `has_one = pool` refuses a loan of another pool with `6016 WrongPool`. The share mint and the
vault are pinned with `address = ... @ WrongPool` the same way.

## Instructions

| # | Instruction | Signer | Checks (error) | Effect |
|---|---|---|---|---|
| IX-01 | `create_pool` | fund admin | committee 1..5, no duplicates, 1 <= threshold <= members, LTV 1..10,000 bps, fee <= 2,000 bps, attestor not admin or member, term and age > 0, classic SPL mint | Pool, share mint, vault |
| IX-02 | `deposit` | investor | amount > 0, right mint (6011), shares > 0 (6010), not V = 0 with S > 0 (6033) | USDC in; shares out: 1:1 first, then `floor(amount * S / V)` |
| IX-03 | `request_loan` | borrower | amount > 0, evidence hash unused in this pool | Loan (Requested) + evidence record |
| IX-04 | `attest_collateral` | attestor | pool's attestor (6012), same hash (6013), Requested only (6014), not own loan (6015), value > 0 | collateral value, `attested_at`; Attested |
| IX-05 | `approve_loan` | committee member | member (6017), Attested only (6019 / 6020), once per member (6018), not own loan (6021) | approval bit + count |
| IX-06 | `draw_loan` | borrower | Attested, approvals >= threshold (6023), `amount * 10,000 <= collateral * max_ltv` (6024), recorded idle >= amount (6025), attestation not older than max age (6026) | USDC to the borrower's own account; fee `ceil(amount * fee_bps / 10,000)`; `due_at = now + term`; Drawn |
| IX-07 | `repay_loan` | borrower | Drawn only (6027 / 6020) | amount + fee into the vault; Repaid |
| IX-08 | `withdraw` | investor | shares > 0, holds them (6028), payout > 0 (6029), payout <= recorded idle (6025) | burns shares, pays `floor(shares * V / S)` |
| IX-09 | `write_off_loan` | fund admin | pool's admin (6030), Drawn only (6027), `now > due_at` (6031) | outstanding minus principal, no USDC moves; WrittenOff |

All math is checked, in u128 where it multiplies, and every rounding favours the pool. The full list of
80 requirements with must-succeed / must-fail cases is [docs/SPEC.md](docs/SPEC.md).

## Devnet

- Program: [`GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm`](https://explorer.solana.com/address/GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm?cluster=devnet)
  (on-chain binary checked byte for byte against this build)
- Demo pool 1, scripted run: [`GbmvyMtRokhZuJEGFsF6E9LdDXzyZG55RXAqmZbCEcWc`](https://explorer.solana.com/address/GbmvyMtRokhZuJEGFsF6E9LdDXzyZG55RXAqmZbCEcWc?cluster=devnet)
- Demo pool 2, step-by-step commands and web UI: [`4V8EcUueqecQ3NmtWkgHGNhqDSgDtLUWuMxXe8BVsvVn`](https://explorer.solana.com/address/4V8EcUueqecQ3NmtWkgHGNhqDSgDtLUWuMxXe8BVsvVn?cluster=devnet)
- Every transaction with its explorer link: [DEVNET.md](DEVNET.md)

## Tests

```bash
anchor build                                   # program + IDL (about 1 min incremental)
cargo test --test spec                         # 81 spec tests: 80 requirements + two-pool rules fuzz
cargo test --test verify -- --nocapture        # 29 tests: adversarial, limits, compute units, known limitations
```

Tests run in LiteSVM against the real `.so`. The spec tests were written before the code, from
[docs/SPEC.md](docs/SPEC.md), and are never edited to make code pass. The verify suite adds attacks on top:
the other pool's accounts (6016), substituted vaults, forged and re-initialised accounts, wrong token
programs, u64::MAX inputs, a 5-of-5 committee, and the compute units of every instruction (all under
60,000 CU). Each refusal test also checks that no watched account changed. A fresh reviewer that saw only
the spec and the diff reviewed the program before devnet.

| Suite | Result |
|---|---|
| `cargo test --test spec` | 81 passed, 0 failed |
| `cargo test --test verify` | 29 passed, 0 failed |

## Demo on devnet

Needs `anchor build` (the clients read `target/idl`) and `npm install`. The demo actors are fresh keypairs
in `~/.config/solana/acp-demo/`, outside the repo; the funder wallet (default
`~/.config/solana/turbin3.json`, override with `FUNDER_KEYPAIR`) gives each 0.05 SOL and is the mint
authority of a test USDC mint.

**Step by step** (one instruction per command, coloured output):

```bash
./acp setup --pool 3                              # fund actors, test USDC mint, give USDC
./acp create-pool --term 60                       # committee 3, threshold 2, LTV 60%, fee 2%
./acp deposit --who investor1 --amount 3000
./acp request --nonce 1 --amount 1000
./acp attest  --nonce 1 --collateral 2000
./acp approve --nonce 1 --who member1
./acp approve --nonce 1 --who member2
./acp draw    --nonce 1
./acp repay   --nonce 1
./acp withdraw --who investor1 --shares 1000
./acp write-off --nonce 2 --wait                  # for a drawn loan, after its due date
./acp status                                      # V, S, share price, every loan, every investor
```

**In one go:** `POOL_ID=<new id> npm run devnet:e2e` runs the whole flow and writes every signature to
`logs/`.

**Web UI** (wallet connect, pool status, deposit, approve, withdraw):

```bash
./acp faucet --pool 2 --to <your wallet address>  # test USDC + 0.05 SOL for a browser wallet
npm run web                                       # http://localhost:8080 (wallet set to devnet)
```

To approve from the browser, the connected wallet must be a committee member, for example the demo
`member1` keypair imported into the wallet. `npm run web:check -- --pool 2 --nonce <attested loan>`
runs the UI's client code against devnet with the demo keypairs.

## Repository

| Path | What |
|---|---|
| `programs/attested_credit_pool/src/` | the Anchor program (9 instructions, `state.rs`, `error.rs`, `math.rs`) |
| `programs/attested_credit_pool/tests/spec/` | spec tests, one per requirement, and the rules fuzz |
| `programs/attested_credit_pool/tests/verify/` | adversarial, limits, compute units, known limitations |
| `docs/SPEC.md` | requirements, decisions F1 to F10 |
| `scripts/` | `acp.ts` (step commands), `devnet-e2e.ts` (one-go run), `web-check.ts` |
| `web/` | single-page UI (`index.html`, `acp.js`, `idl.json`) |
| `docs/architecture.excalidraw` | architecture diagram (PNG and SVG previews next to it) |
| `DEVNET.md`, `DECK.md`, `VIDEO_SCRIPT.md` | devnet record, pitch deck outline, video script |

## Known limitations (v1)

These are accepted for v1, written down so nobody mistakes them for guarantees. Fixes are in the
roadmap below.

1. **Fee sniping just before a repayment (B1).** A loan's fee enters the pool value only when the loan
   is repaid, so whoever holds shares at that moment shares the fee, no matter how long they carried
   the loan's risk. Red-team entry RT-17 in the design spec ("Deposit just before a repayment to capture
   the fee"), accepted as a limitation of the flat-fee model. Example, proven by the test
   `known_limitation_fee_sniping` (`tests/verify/known_limits.rs`): pool value 1,000 USDC, 1,000 shares,
   one drawn loan of 1,000 with a fee of 10. A sniper deposits 100,000 right before the repayment and
   withdraws right after: the sniper gains 9.900990 USDC, the investor who funded the loan for its whole
   term gains 0.099010 USDC. Limits today: the fee is at most 20% per loan (`fee_bps <= 2,000`) and
   withdrawals are capped by idle USDC. The devnet demo pool uses a fee of 200 bps (2%).
   **Erratum:** RT-17 says 2%, the tested cap (REQ-08) is 2,000 bps = 20%; fee sniping grows with the fee.
2. **Loss dodging before a write-off (B2).** Once a loan is past its due date, anyone can see it may be
   written off. An investor can withdraw first and leave the loss to the investors who stay. Only idle
   USDC can be withdrawn, which limits it, but does not stop it.
3. **Evidence hash not bound to the borrower (B3).** The program only checks that the hash given to the
   attestor equals the hash in the loan request. Anyone holding a copy of the documents (or their hash)
   can request a loan with it, and whoever uses a hash first in a pool takes it: a second request with
   the same hash fails (`AccountAlreadyInUse`). v1 relies on the attestor procedure below.
4. **Deposits overflow after a near-total write-off (B4).** When most of the pool is written off, V gets
   tiny while S stays large, and `amount * S / V` no longer fits in u64. Proven by
   `known_limitation_deposit_overflow_after_write_off`: with V = 1 unit and S = 1,000.000001 shares, a
   deposit above 18,446.744054 USDC is refused (our math: 6032 MathOverflow; one unit lower, the Token
   program's MintTo: error 14, supply overflow). Nothing moves; small deposits still work at a fair price.
5. **Rent of loan records is never returned (B8).** Each loan request creates a `Loan` account (180
   bytes, 0.0007931 SOL rent) and an `EvidenceRecord` (73 bytes, 0.000517575 SOL), both paid by the
   borrower. v1 has no close instruction, so this rent stays locked. (Rent read with `solana rent` on
   devnet, 2 Dec 2026.)
6. **A huge loan term blocks every draw.** `create_pool` refuses only a term `<= 0`. With a term so large
   that `now + term` overflows i64 (for example `i64::MAX`), every draw fails with 6032 MathOverflow and
   nothing moves (test `loan_term_i64_max_draw_refused`). Investors can still withdraw; the admin must
   create a new pool.
7. **The stablecoin's freeze authority.** The pool accepts the classic SPL Token mint the admin chooses.
   Mainnet USDC has a freeze authority (Circle; read on mainnet on 2 Dec 2026). If it freezes the vault,
   every deposit, draw, repay and withdraw fails until it is unfrozen. No program can prevent this. The
   devnet demo uses its own test mint.
8. **Fuzz coverage is probabilistic.** `rules_fuzz_two_pools` checks every rule after every random step
   and also requires that each action succeeded at least once. With `FUZZ_SEED=12345` (400 steps) no
   loan reaches a write-off, so that seed fails the coverage check; no rule broke. The default seed and
   13 other seeds tried pass (table in `PROGRESS.md`).
9. **Stuck requests and unrecoverable donations (spec flag F8).** A loan that never gets enough
   approvals, or whose attestation expires, stays in its status forever (no cancel), and its evidence
   hash cannot be used again in that pool: the borrower submits re-dated documents with a new hash. USDC
   sent straight to the vault is never counted and cannot be recovered (no sweep). A holder who burns
   their own shares through the Token program gifts their value to the other holders.

### Trust assumptions

- The attestor is honest about the collateral value. The committee members are distinct people: the
  program refuses a member approving their own loan, but cannot tell that two wallets belong to one
  person.
- The fund admin chooses the stablecoin mint, the committee and the attestor at pool creation; none of
  them can be changed later.

### Attestor procedure (v1, covers limitation 3)

Before calling `attest_collateral` on a loan, the attestor:

1. Reads the loan account: `borrower`, `amount`, `evidence_hash`.
2. Gets the document bundle from the borrower and computes its sha256. It must equal
   `loan.evidence_hash`; otherwise stop.
3. Checks that the documents name the borrower: the legal owner of the collateral named in the documents
   must be the person or company behind `loan.borrower`, and the bundle must state the wallet address
   `loan.borrower` (for example in the signed loan application). If the name or the wallet does not
   match, the attestor does not attest; the loan stays Requested.
4. Only then values the collateral and calls `attest_collateral` with the value and the same hash.

## Roadmap (v2)

- **Fee accrual over time (fixes 1).** Count each drawn loan's fee into V linearly from `drawn_at` to
  `due_at` instead of all at once on repay, so a late depositor buys in at a price that already includes
  the fee earned so far. Alternative: deposits enter at the next epoch.
- **Mark overdue loans down (fixes 2).** Once `now > due_at`, count the loan at zero in V for
  withdrawals, or add a withdrawal notice period, so leaving early no longer dodges the loss.
- **Bind evidence to the borrower (fixes 3).** Evidence hash = sha256(documents || borrower) checked by
  the attestor, and the evidence PDA seeds include the borrower, so a copied hash can neither be used by
  someone else nor block the real borrower's request.
- **Recapitalize or close a broken pool (fixes 4).** A minimum pool value below which deposits are
  refused with a clear error, and an admin path to wind the pool down.
- **Close finished loans (fixes 5).** Close the `Loan` account after Repaid / WrittenOff and return the
  rent to the borrower; keep only the small evidence record for uniqueness.
- **Upper bounds on loan term and attestation age (fixes 6).** Needs a new requirement in the spec.
- **Show the mint's freeze authority (7).** Read and display it at pool creation; cannot be removed by
  the program.
- **Deterministic coverage phase in the fuzz (8).** Walk every loan through every action once before the
  random phase, so coverage no longer depends on the seed.
- **Cancel a request (9).** Let the borrower cancel a Requested / Attested loan and free the evidence hash.
- **Privacy layer.** Verify the attestor's signature inside a zero-knowledge circuit so the collateral
  value and the attestor stay private (see the design spec, "Path to the private version").
