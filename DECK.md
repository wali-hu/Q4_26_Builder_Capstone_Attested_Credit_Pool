# Attested Credit Pool v2 (Private Credit Pool): Demo Day deck outline

10 slides, about 5 minutes. Each slide: what is on it, what to say, what to show. Slides marked
**(your words)** reuse your own LOI / spec text; read them again and change anything you would not
defend live. No number on a slide that is not in the repo, DEVNET.md or DEVNET-v2.md.

---

## 1. Title

- **Private Credit Pool**: SME lending on Solana where the program enforces the credit rules, but nobody
  watching the chain learns who borrowed or what their collateral is worth.
- Muhammad Abdullah (`wali-hu`), Team World Labs · Turbin3 Builders Cohort Q4 2026 · live on Solana devnet.
- Visual: the v2 architecture diagram (`docs/architecture-v2.png`), small.
- Say: "One sentence: no USDC leaves the pool without a KYC proof, an attested collateral value and an LTV
  check, and the chain still cannot tell which business borrowed."

## 2. The problem

- A private credit fund pays out a loan after a valuer checks the collateral and a credit committee signs
  off. That trail lives in spreadsheets, emails and PDFs; investors and auditors have to trust it.
- Putting the trail on a public chain fixes trust, but publishes every borrower, every loan and every
  collateral value forever. No SME or fund accepts that. (v1 of this project did exactly that, on purpose,
  to show the gap.)
- Visual: left, a spreadsheet with a question mark; right, a block explorer page with a borrower's wallet
  and collateral value circled in red.

## 3. Whose pain (your words)

- **Chief Risk Officer / compliance head of a private credit fund**: deal review, risk models,
  regulatory reporting; today a core system plus Excel loan books and quarterly or annual audits.
- **Investor (LP, family office)**: keeps asking for balance certificates; the position lives in the
  manager's spreadsheet.
- **SME borrower**: needs the loan; does not care about the chain, sees a normal loan form.
- Beachhead from the LOI: private credit funds in the UAE and Saudi Arabia (VARA, ADGM).
- Say which of these you have actually talked to. If none yet, say so: it is the first ask (slide 10).

## 4. The solution

- Investors deposit USDC and get a private note in an on-chain Merkle tree.
- The borrower proves with Groth16, in its browser, that it is on the fund's KYC list and that
  `amount x 10000 <= collateral x max LTV`, without revealing who it is or the collateral.
- The attestor signs the collateral commitment with Ed25519; the program checks that signature in the same
  transaction (instructions sysvar) and records it as used.
- The fund relayer submits the draw, the money goes to a fresh address. Withdrawals reveal only a nullifier.
- The fund's viewing key opens every note; an auditor it grants checks the books and records the audit
  on-chain.
- Visual: the six steps of "How it works" in the README, one line each.

## 5. Demo (recorded, devnet)

- `npx tsx scripts/v2/e2e.ts --pool <id>`: two deposits, two private draws (proof made in about 1 s),
  repay from the payout address, a relayed withdraw, the same withdraw replayed and **refused**, auditor
  grant, audit.
- Explorer, a draw transaction: three instructions (compute budget, Ed25519, `draw_loan`), one signer: the
  relayer. No borrower wallet anywhere.
- `scripts/v2/observer.ts`: the table of everything an outsider can see (DEVNET-v2.md).
- Auditor report: `ok: true`, and the loan whose note was never posted is **flagged**.
- Backup: the recorded run of pool 1 in DEVNET-v2.md if devnet is slow.

## 6. Why Solana

- On-chain Groth16 verification with the alt_bn128 syscalls and Poseidon as a syscall: a full private draw
  is one transaction of 1,146 bytes and about 150,000 compute units (including creating the payout token
  account); a withdraw 1,062 bytes and about 146,000 CU (measured on devnet).
- The Ed25519 precompile lets the program check the attestor's signature in the same transaction, so an
  attestation cannot be used without the proof, or twice.
- PDAs make "once" an address: one nullifier record per spent note, one attestation record per collateral
  commitment.
- USDC already settles here; the pool holds real SPL USDC in a vault only its PDA can sign for.

## 7. Security and tests

- Spec first: 66 requirements (program, circuits, privacy claims), each with must-succeed / must-fail
  cases, tests written before the code and never edited to pass.
- **64 program tests** (56 spec incl. privacy claims, 8 adversarial) and **13 circuit tests**, all passing.
  Adversarial: garbage proofs, a draw proof used as a withdraw proof, another pool's tree, forged loan
  accounts, share-math overflow, a foreign auditor grant.
- The full flow ran on devnet against the deployed binary, and again after the REQ-155 upgrade; the
  on-chain program matches the build byte for byte.
- Independent review by a fresh reviewer who saw only the spec and the diff: [fill after step 8].

## 8. Known limitations (be first to say them)

- Demo trusted setup: one contribution plus a beacon; a real pool needs a multi-party ceremony.
- Small anonymity set: with few notes, amounts and timing can link a withdraw to a deposit.
- Repaying from the borrower's own wallet would reveal it; the demo repays from the payout address.
- The fund (relayer, viewing key) is trusted not to censor and not to leak; it cannot steal, the proof
  binds the recipient.
- Interest is checked by the auditor, not on-chain.
- Repay amounts are public, so a repaid loan's rate can be read; the attestor can follow the loan its
  attestation was used for; the fund chooses the attestor and KYC list, so investors trust the fund and its auditor.
- Say: "I would rather show you the list than have you find it."

## 9. Roadmap

- A multi-party trusted setup ceremony.
- Committee approvals bound to the loan commitment (members sign the commitment, the program counts them).
- Repay through the relayer by default; interest accrual over time (fixes fee sniping, carried over from v1).
- A Squads-held relayer, so no single fund key submits draws.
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
