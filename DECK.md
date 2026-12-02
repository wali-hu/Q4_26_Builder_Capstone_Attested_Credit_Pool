# Attested Credit Pool: Demo Day deck outline

10 slides, about 5 minutes. Each slide: what is on it, what to say, what to show. Slides marked
**(your words)** reuse your own LOI / spec text; read them again and change anything you would not
defend live. No number on a slide that is not in the repo or DEVNET.md.

---

## 1. Title

- **Attested Credit Pool**: a lending pool where a loan pays out only after its evidence is checked by
  named wallets and by the program.
- Muhammad Abdullah (`wali-hu`), Team World Labs · Turbin3 Builders Cohort Q4 2026 · live on Solana devnet.
- Visual: the architecture diagram (`docs/architecture.png`), small.
- Say: "One sentence: no USDC leaves the pool until the collateral is attested, the committee has
  approved, and the program has checked the LTV."

## 2. The problem

- A private credit fund pays out a loan after a valuer checks the collateral and a credit committee
  signs off.
- That trail lives in spreadsheets, emails and PDFs. Investors and auditors see it in periodic reports.
- They have to trust that the fund followed its own rules: valued collateral, enough approvals, LTV
  within the limit.
- Visual: three icons (spreadsheet, email, PDF) with a question mark between them and "investor".

## 3. Whose pain (your words)

- **Chief Risk Officer / compliance head of a private credit fund**: deal review, risk models,
  regulatory reporting; today a core system plus Excel loan books and quarterly or annual audits.
- **Investor (LP, family office)**: keeps asking for balance certificates; the position lives in the
  manager's spreadsheet.
- **SME borrower**: needs the loan; does not care about the chain, sees a normal loan form.
- Beachhead from the LOI: private credit funds in the UAE and Saudi Arabia (VARA, ADGM).
- Say which of these you have actually talked to. If none yet, say so: it is the first ask (slide 10).

## 4. The solution

- Every step is a wallet-signed, timestamped record on Solana:
  request (with the sha256 of the collateral documents) -> attest -> committee approvals -> draw ->
  repay or write-off.
- The **program** refuses the payout unless: attested, approvals >= threshold,
  `amount <= collateral x max LTV`, attestation fresh, enough idle USDC.
- Investors hold pool shares; repaid fees raise the share price, write-offs lower it.
- An auditor checks every loan on-chain without trusting the fund's records.
- Visual: the loan status chain (Requested -> Attested -> Drawn -> Repaid / WrittenOff).

## 5. Demo (live or recorded)

- Terminal with `./acp`, one command per step, pool on devnet:
  1. `./acp status`: V 5,000, S 5,000, price 1
  2. two approvals -> `./acp draw`: V stays 5,000 (idle -> lent out)
  3. `./acp repay`: V 5,020, price 1.004 (the fee is the investors' income)
  4. `./acp withdraw` 1,000 shares: investor2 receives 1,004 USDC
  5. `./acp write-off` before the due date: **refused, 6031 NotYetDue**; after the 60 s term it goes
     through: V 4,016 -> 3,516 (the 500 principal), price 0.879
- Web UI (`web/index.html`): connect a wallet, see the pool, deposit / approve / withdraw.
- Every transaction is in DEVNET.md with its explorer link.
- Backup: the recorded run (pool 2) if devnet is slow.

## 6. Why Solana

- USDC settles on a public chain where the liquidity already is (Circle USDC on Solana), not on a
  separate permissioned network.
- Each approval or attestation is its own cheap transaction (a 5,000-lamport fee), so a per-step audit
  trail costs almost nothing; the biggest instruction uses under 60,000 compute units.
- PDAs give every loan and every evidence hash its own address: "one use of a document hash per pool"
  is enforced by the address itself, not by an `if`.
- For the private version (slide 9): Solana verifies Groth16 proofs on-chain (alt_bn128 syscalls),
  which you have already shipped in another program.

## 7. Security and tests

- Spec first: 80 requirements with must-succeed / must-fail cases, tests written before the code.
- **81 spec tests** (80 requirements + a two-pool rules fuzz) and **29 adversarial tests**, all passing:
  other pool's accounts (6016 WrongPool), substituted vaults, forged and re-initialised accounts, wrong
  token programs, u64::MAX inputs, compute units.
- Each refusal test checks that no watched account changed.
- Mutation check: removing a vault check made an attack test succeed, so the check carries weight.
- Independent review by a fresh reviewer who saw only the spec and the diff: no critical or high finding.
- On-chain binary checked byte for byte against the build.

## 8. Known limitations (be first to say them)

- Fee sniping: a deposit right before a repayment takes most of the fee (proven by a test: 9.90 of
  10 USDC). Fix: fee accrues over time.
- Loss dodging: investors can withdraw before an overdue loan is written off. Fix: mark overdue
  loans down.
- Evidence hash not bound to the borrower: covered today by the attestor procedure. Fix: hash includes
  the borrower.
- v1 is public: borrower, amounts and collateral values are visible on-chain.
- Say: "I would rather show you the list than have you find it."

## 9. Roadmap

- v2 economics: fee accrual over time, overdue mark-down, close finished loans and return rent, cancel a
  request, upper bound on loan term.
- v2 privacy (the LOI's goal): the attestor's signature and the LTV check inside a zero-knowledge proof;
  KYC allowlist as a hidden Merkle set; auditor viewing key. The attestation is already its own step, so
  it can be replaced by a proof without touching deposit, draw, repay, withdraw or write-off.
- Then: a real fund pilot on devnet with its own committee and attestor.

## 10. Founder fit and the ask (your words)

- Founder fit: implementing engineer of Phantom Protocol, a privacy protocol live on testnets across
  BSC, Ethereum, Base, Solana and Midnight (the original idea is Hamza's). Built its Groth16 circuits, a
  Solana Anchor program that verifies Groth16 proofs on-chain, viewing keys and audit grants, a relayer
  network, and led its internal security audit. This project reuses no Phantom code.
- Honest gap: an engineer, not a credit professional; no fund contacts yet.
- **The ask**:
  1. An introduction to one private credit fund, CRO or compliance lead willing to look at the devnet
     demo.
  2. A teammate or advisor with credit or fund experience.
  3. Feedback from anyone who has sold to a regulated fund: what evidence would their auditor accept?
- Close: repo link, DEVNET.md, X `@rustacean_sol`.
