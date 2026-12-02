# Attested Credit Pool

A USDC lending pool on Solana where a loan pays out only after three independent checks: an attestor
records the value of the borrower's collateral, a committee approves the loan up to a threshold, and
the program checks the loan against the pool's max loan-to-value. Investors deposit USDC for pool shares;
repaid fees raise the share value, written-off loans lower it.

Turbin3 Builders Cohort Q4 2026 capstone. Anchor 1.1.2. Testnet only (devnet), no mainnet deployment.

Program ID (devnet): `GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm`. Deployment and a full end-to-end
run with every transaction signature: [DEVNET.md](DEVNET.md).

## Instructions

| # | Instruction | Signer | What it does |
|---|---|---|---|
| IX-01 | `create_pool` | fund admin | Pool PDA, share mint PDA, USDC vault (ATA of the pool), committee, threshold, LTV, fee, loan term, max attestation age |
| IX-02 | `deposit` | investor | USDC into the vault, shares out: 1:1 first, then `floor(amount * S / V)` |
| IX-03 | `request_loan` | borrower | Loan PDA plus an evidence record for the sha256 of the collateral documents |
| IX-04 | `attest_collateral` | attestor | Records the collateral value for a requested loan |
| IX-05 | `approve_loan` | committee member | One approval bit per member |
| IX-06 | `draw_loan` | borrower | Pays out if attested, approved, within LTV, attestation fresh, enough idle USDC; fixes the fee and due date |
| IX-07 | `repay_loan` | borrower | Amount + fee back into the vault; the fee raises the pool value |
| IX-08 | `withdraw` | investor | Burns shares, pays `floor(shares * V / S)` from idle USDC |
| IX-09 | `write_off_loan` | fund admin | After the due date, removes the loan from the pool value (no USDC moves) |

`V` (pool value) = recorded idle USDC + outstanding principal, never the vault balance, so USDC sent
straight to the vault does not move the share price. `S` = share supply.

## Build and test

```bash
anchor build                                   # program + IDL
cargo test --test spec                         # 81 spec tests (80 requirements + rules fuzz)
cargo test --test verify -- --nocapture        # adversarial, limits, compute units, known limitations
```

Devnet demo (needs `anchor build` first): `npm install && POOL_ID=<new id> npm run devnet:e2e`
(details in [DEVNET.md](DEVNET.md)).

The spec is `docs/SPEC.md`: every requirement with its must-succeed / must-fail cases and the test that
checks it. The spec tests are never edited to make code pass.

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
