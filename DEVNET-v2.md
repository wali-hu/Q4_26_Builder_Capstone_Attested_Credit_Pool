# v2 (private pool): devnet deployment and end-to-end run

Everything here is on Solana **devnet**. First deploy and run on 3 Dec 2026; the program was upgraded on 6 Dec 2026
(REQ-155, see "Upgrade" below) and run again on a second pool. All 21 signatures of the first deploy and run, and
the 12 of the upgrade and second run, were read back with `getSignatureStatuses`: all `finalized`, no error.

## Program

- Program ID: [`EXB4gXKedBYu7UKvYvifdq4K9fARbeZyALroQUdUftjJ`](https://explorer.solana.com/address/EXB4gXKedBYu7UKvYvifdq4K9fARbeZyALroQUdUftjJ?cluster=devnet)
- ProgramData: [`8vZ16tuoo8pxokLg5CCM7sacf8GGWF9tFkDZdPjSpjWR`](https://explorer.solana.com/address/8vZ16tuoo8pxokLg5CCM7sacf8GGWF9tFkDZdPjSpjWR?cluster=devnet)
- Upgrade authority: `C9bL9g4ktPxankL33SBP5viLFNgdDVSJMAM1G7dMb64y`, deployed in slot 529,105,040
- Deploy transaction: [`aSPNMpCnm4qMzfupYCYNhyq1VEb3tpSjNWqBywARvudA7MAyrUDy4nYkhxbzJCHUXKnN1eGmVEjPvLNRscdDr88`](https://explorer.solana.com/tx/aSPNMpCnm4qMzfupYCYNhyq1VEb3tpSjNWqBywARvudA7MAyrUDy4nYkhxbzJCHUXKnN1eGmVEjPvLNRscdDr88?cluster=devnet)
- First binary (3 Dec): **SBPF v3** (ELF e_flags 3), 373,040 bytes. sha256 of the on-chain program (`solana program dump`) equals
  the local build: `98173232b795a79e7e5f0c0b6cfd88905b6431480c79eec6b726fbc0577d17a0`.
- Cost: 0.963335775 SOL (0.961023475 rent of the program data account, the rest program account rent and
  the fees of the upload (355 writes of 1,000 bytes, plus the writes of a first
  attempt that the public RPC cut off with 429); the upload buffer's rent came back at deploy).

### Upgrade, 6 Dec 2026 (REQ-155 `expected_shares`)

After the independent review, `deposit` takes the shares the client predicted and refuses with 6034 `SharesMoved`
if the pool would give other shares (SPEC-v2 REQ-155). The program was upgraded in place, same program id:

- Upgrade transaction: [`6bmtQW...wTft2F7c`](https://explorer.solana.com/tx/6bmtQW29a23RW8QABmkdCDDi1RP6SubAT9gVc7XqDmK2PCcoXBLddkiuHh6SRRELWpeHGacPa39CeEVTwft2F7c?cluster=devnet), slot 529,973,064
- Binary: SBPF v3, 373,592 bytes. sha256 of the on-chain program data equals the local `target/deploy-v3` build:
  `697c9e9fa94f88ec53d97e5ab4380a148f6cadcb82ced551b898be72fee13c1c`.
- The new ELF is 552 bytes larger, yet the plain loader `Upgrade` instruction was enough: no `ExtendProgram` was
  needed, the program data account was sized to the new ELF by the upgrade itself. `deploy-loader.ts` simulates
  `Upgrade` first and only falls back to `ExtendProgramChecked` / `ExtendProgram` + `Upgrade` if that fails.
- Cost: 0.0033064 SOL (fees and the extra rent; the buffer's rent came back through the spill account).

### Why SBPF v3 and a custom deploy script

Devnet runs Agave 4.5.0-rc.1. Its feature `disable_sbpf_v0_v1_v2_deployment` (SIMD-0500,
`B8JJXCy5amZyWG9r7EnUYLwzXSXTxG7GZ1qZ1qggo83g`) is active since slot 528,768,000, so a **new** program must be
SBPF v3 (`enable_sbpf_v3_deployment_and_execution`, `5cC3foj77CWun58pC51ebHFUWavHWKarWyR5UUik7dnC`). The v1
program (`GUJq...`, see [DEVNET.md](DEVNET.md)) was deployed before that slot and keeps running. A v0 and a v2
build of this program were both refused by the loader ("Detected sbpf_version required by the executable which are
not enabled").

solana-cli 3.0.13 knows the v3 feature under its old id and cannot parse the new v3 ELF header, so
`solana program deploy` refuses before uploading. `scripts/v2/deploy-loader.ts` sends the loader-v3 instructions
itself (create + InitializeBuffer, Write in 1,000-byte chunks, compare the buffer byte for byte with the file,
DeployWithMaxDataLen); only the cluster checks the ELF.

```bash
npm run v2:build:devnet     # cargo build-sbf --tools-version v1.54 --arch v3 ... --sbf-out-dir target/deploy-v3
npm run v2:deploy:devnet    # deploy-loader.ts target/deploy-v3/private_credit_pool.so <program keypair>
# BUFFER=<pubkey> npm run v2:deploy:devnet   resumes an upload cut off by RPC rate limits (429)
```

Tests: LiteSVM 0.10 has the same old runtime, so it cannot load the new v3 file. The 63 LiteSVM tests run on the
SBPF v2 build of the same source (`npm run v2:build:test`, `target/deploy`); this devnet run is what exercises the
v3 binary.

## End-to-end run (`npx tsx scripts/v2/e2e.ts --pool 1`)

Actors are fresh keypairs kept outside the repo (`~/.config/solana/acp-demo/v2/`), funded from the wallet above.
Test USDC: mint [`ABc9zCunqMN6u4gz14UwjjUwUvM5t1to59FnK4PWD1pq`](https://explorer.solana.com/address/ABc9zCunqMN6u4gz14UwjjUwUvM5t1to59FnK4PWD1pq?cluster=devnet)
(6 decimals, the demo admin is mint authority).

Pool [`8hbUL2CVLAc5yQD1cwaCoe5bQshDXRZz56VDb92vUXNL`](https://explorer.solana.com/address/8hbUL2CVLAc5yQD1cwaCoe5bQshDXRZz56VDb92vUXNL?cluster=devnet),
vault `CCEezksKAyJ6NPPdWNWvz2rrkU77VnzR7Y581xHzVdT8`: max LTV 6,000 bps (60%), term 90 days, max attestation
age 30 days, KYC list of 2 borrowers. Loan sme-1: 600 USDC on 2,000 collateral at 9%, repaid 654. Loan sme-2:
100 USDC on 1,000 collateral at 8%, its encrypted note is **never posted** (the auditor must flag it).

| # | Step | Signer (fee payer) | Size | Signature |
|---|---|---|---|---|
| 1 | fund 5 actors (admin 0.08, relayer 0.08, investors and auditor 0.02 SOL) | funder | 215 B each | [`4pPDCM...`](https://explorer.solana.com/tx/4pPDCMdFReErrnPnxxQ457KpNXHJrCXeNGUG2tVGN2PRhv86jhPSb3FhCUqwrPGWoSa75T3PJfiZFbejZskYypwU?cluster=devnet), [`Ea9J8P...`](https://explorer.solana.com/tx/Ea9J8Pjew8vnQRHCs4dZG6PXVemGsYC8X2fhqT3Vgz3ynAjPKGbyMp55UaA7zDT9w6ewCQqDqhrEqtQCJYub9Q2?cluster=devnet), [`39usM7...`](https://explorer.solana.com/tx/39usM7NLDnAwWcJXaeP9UyffJJ5SUVswjFicmLYqUg3LwLYmwoV4wNgbca6YRzb4e3U7WSqYi12Swjbb1Gxz2mgr?cluster=devnet), [`27xHYq...`](https://explorer.solana.com/tx/27xHYq8g5fHiq9m2njTw6ncSjw3zcRzvDkUp5RQzGYvkiyYPhsTtEbbhWDLNEKDa5yUroYZqJY2EzyVtBz7VJfnR?cluster=devnet), [`3WvEU8...`](https://explorer.solana.com/tx/3WvEU843nXLo9eWoGZCzr8Myy1ss3MpR269YYxanPyBH3YyEr2e9DSg77KoXSLwdJwFHobJqP866LuBk5tMuUwfP?cluster=devnet) |
| 2 | create_pool | admin | 499 B | [`5brrdj...`](https://explorer.solana.com/tx/5brrdjKTnRfkuknTn1zsLg9KLmN9o6zddgiouesXZmk4JmayTESgvd3NXY22oMYaubg9efQa4XBQhec6WSbS8rBz?cluster=devnet) |
| 3 | set_kyc_root + set_attestor | admin | 288 B | [`4xzE9Y...`](https://explorer.solana.com/tx/4xzE9YGDWdnX3p6wb7ANE4Z8Hz7eTUyixeuxSEShPMm7hhobUDoq87AyDmX5mBMroL2n4D1iMW5wSdU5XJ6RHnZP?cluster=devnet) |
| 4 | deposit 1,000 USDC (encrypted note 167 B) | investor1 | 588 B | [`66B5ad...`](https://explorer.solana.com/tx/66B5adrGM8LsUaZFEY7GQt9dJBeS7JCoEPpsntKhnCbpCxDE48UjwKYvdduXfZ7ikUNYuywPEqaHG1YFcgV5DVUT?cluster=devnet) |
| 5 | deposit 500 USDC | investor2 | 588 B | [`2aFyx6...`](https://explorer.solana.com/tx/2aFyx6MQLZ4ARKBR8uBaG2jbMtxoaZcT4YnbPwexhapdutptR2fmL9p6P7mwW7TA6FCzArqFHZ7EysS5zfWPkFps?cluster=devnet) |
| 6 | relayer creates sme-1's fresh payout token account | relayer | 336 B | [`1281G7...`](https://explorer.solana.com/tx/1281G7xBbGtKNYbrZvEwLsRVAMxxG5sry1nnQFeZ9hwexbTnCdavdAUJ2NkwgDchK4nfPQ4a3Lpbm4a15wRP4pYH?cluster=devnet) |
| 7 | draw_loan sme-1, 600 USDC (Ed25519 attestation + Groth16 proof) | relayer | 1,072 B | [`3zDLxr...`](https://explorer.solana.com/tx/3zDLxrZoqyMJzQnCjVY7K7s6bN22ZKZXu4bU8YZrjMoLThJyspapMkggiiKJxgB6zqYgGTyoLzHsEqDHCQUQeLP9?cluster=devnet) |
| 8 | post_loan_note sme-1 (encrypted, 209 B) | relayer | 458 B | [`aRyWns...`](https://explorer.solana.com/tx/aRyWnsz5Mym6J9wofxNbNHq4JNaxx76cqQ5KHxtFXJnR5KavDapwn9w1BE4g1c3UcH119YxgW38dppgnmZQr2nP?cluster=devnet) |
| 9 | payout token account for sme-2 | relayer | 336 B | [`njZ6uM...`](https://explorer.solana.com/tx/njZ6uMTzDuzkKhpECK2oprUEuuR8r87R2RexYjHELeXeRCv2E8K4f3JaoXXMaNYoxWkxxUtHRtZCXUrBgemktRP?cluster=devnet) |
| 10 | draw_loan sme-2, 100 USDC (note not posted) | relayer | 1,072 B | [`4vnwAU...`](https://explorer.solana.com/tx/4vnwAUDKMPAbTAz9FJW7F8LUJjcu5QU6BUX9ERMLHYzp4bJT123MXGWZYVim3xZGSWxCfcHigZXKbwRHh7mR2zsA?cluster=devnet) |
| 11 | fund sends sme-1's payout address 0.003 SOL for one fee | funder | 215 B | [`5Ywe6Z...`](https://explorer.solana.com/tx/5Ywe6ZTF7PnCK6PZ2rzgSn7op1mAhnH7eK5hQW7KKaNW3aWvYEox78qET36WKM48h2Q6P5nF8ptmoUSpyviY8idp?cluster=devnet) |
| 12 | repay_loan sme-1, 654 USDC (600 + 9%), from the payout address | payout address | 384 B | [`2BCyCo...`](https://explorer.solana.com/tx/2BCyCotuX534ENEwuP7nB2uRa7eCBp3iZEuyoZ7wfTTFvHD8HSESMzWjuCa2VXXo69i74YZ4nRfnLpkWMXFESMFQ?cluster=devnet) |
| 13 | token account for the fresh withdraw recipient | relayer | 336 B | [`uFmpj5...`](https://explorer.solana.com/tx/uFmpj5AxNvZke9mYFGmhkKr4iRfAaWYvzwS113TL2E2YZRo9sg4s7UnQS5xnjjzxNJ1diKDnGBiJEH8hkHAo4qu?cluster=devnet) |
| 14 | withdraw 400 shares of investor1's note, relayer fee 0.1 USDC | relayer | 1,062 B | [`2zYpYM...`](https://explorer.solana.com/tx/2zYpYMVNnxarHDj1H4uMoLRrjHZF2DQAHQWeFZM1rNbdaED8pHU9iDYrzTTDAVuj2LNWevRo2dL6t5bgM86RHvjt?cluster=devnet) |
| 15 | same withdraw sent again | relayer | | refused: `AccountAlreadyInUse` (nullifier record exists), nothing paid |
| 16 | grant_auditor (encrypted viewing key, 107 B) | admin | 453 B | [`4CJwyM...`](https://explorer.solana.com/tx/4CJwyMKK1NkTXzV5BeEcHrWLokw4Mm1i5zimUaxcdWKkmX7AnJGTzKnFWuvTbRvWE6fL2aZPmUniPagzFofUtVKY?cluster=devnet) |
| 17 | record_audit #0 (report sha256 `ba45b5f3...5ad0a8`) | auditor | 375 B | [`4NB3Xn...`](https://explorer.solana.com/tx/4NB3XnnqPFBnQg41HPS7FuzM6egWk8JUQCZFdcJu6yo6F5FKt4QzzXsweiCwEEFsj9wA1uJ4DH8tdZUdjVzuQjjg?cluster=devnet) |

Final public state: idle 1,039.6 USDC, outstanding 100 USDC, shares 1,100, audits 1.
Check: 1,500 deposited - 700 drawn + 654 repaid - 414.4 paid out = 1,039.6. Share value after the repay is
1,554 / 1,500, so 400 shares paid 414.4 USDC (414.3 to the recipient, 0.1 to the relayer).

The auditor's report (step 17, from `scripts/v2/auditor.ts`): `ok: true`, no errors, unspent shares 1,100 =
pool shares, outstanding 100 = sum of open loans, sme-1 at 3,000 bps LTV and `Repaid`, and one flag:
loan `0x01de818d...` (sme-2) `note_posted=false`.

### Measured on devnet

| | draw_loan | withdraw | deposit |
|---|---|---|---|
| Compute units, whole transaction | 126,207 (both draws) | 141,763 | 32,290 |
| Transaction size (limit 1,232) | 1,072 B | 1,062 B | 588 B |
| Groth16 proving time (Node, snarkjs with worker threads, this laptop) | 1,326 ms and 711 ms | 1,107 ms | none |

The same transactions in LiteSVM on the SBPF v2 build used 135,477 (draw) and 152,536 (withdraw) CU, so the v3
build is about 7% cheaper.

Run cost from the wallet: 0.223789475 SOL (actor funding, pool and tree rent, token accounts, fees).

## Observer view (`npx tsx scripts/v2/observer.ts 8hbUL2CVLAc5yQD1cwaCoe5bQshDXRZz56VDb92vUXNL`)

This script reads only public chain data (no keys, no state file): every successful transaction that touched the
pool, who signed it, and the program events.

| time (UTC) | fee payer | instruction | public events |
|---|---|---|---|
| 17:53:21 | GLWpgg..d4uH (admin) | CreatePool | - |
| 17:53:22 | GLWpgg..d4uH (admin) | SetKycRoot | - |
| 17:53:23 | GZuuPJ..72rb (investor1) | Deposit | NoteCreated leaf 0, commitment 0cd2fbb567.., ciphertext 167 B |
| 17:53:25 | 6H6rRS..bTME (investor2) | Deposit | NoteCreated leaf 1, commitment 2825e3ebcd.., ciphertext 167 B |
| 17:53:30 | Gpngrf..AVZT (relayer) | DrawLoan | LoanDrawn 600 USDC, loan 1a73572794.., due 2027-03-03 |
| 17:53:31 | Gpngrf..AVZT (relayer) | PostLoanNote | LoanNotePosted loan 1a73572794.., ciphertext 209 B |
| 17:53:35 | Gpngrf..AVZT (relayer) | DrawLoan | LoanDrawn 100 USDC, loan 01de818d62.., due 2027-03-03 |
| 17:53:39 | 4Yvrkk..ZoZU (sme-1 payout) | RepayLoan | - |
| 17:53:48 | Gpngrf..AVZT (relayer) | Withdraw | NoteSpent nullifier 17063c88eb.., 400 shares, payout 414.4 USDC; NoteCreated leaf 2, commitment 14aebdf6dc.., ciphertext 174 B |
| 17:53:50 | GLWpgg..d4uH (admin) | GrantAuditor | AuditorGranted to Gx5Hi7..Qvdw |
| 17:54:09 | Gx5Hi7..Qvdw (auditor) | RecordAudit | - |

(No transaction had a second signer. The role names in brackets are added here; the chain shows only addresses.)

**What the observer learns:** who deposited and how much (deposits come from the investor's own wallet), the pool
totals, each loan's amount and due date, that a loan was repaid and by which address, each withdraw's share count
and payout, and who the auditor is.

**What the observer does not learn:**
- which KYC'd borrower took a loan: only the relayer signs `draw_loan`, the proof hides the borrower inside the
  KYC list, and the money goes to a fresh address (REQ-170);
- the collateral value and the LTV: only the attestation commitment is on-chain (REQ-171);
- which deposit a withdraw spends: the nullifier hash is not linkable to a leaf, the relayer signs, the recipient is
  fresh (REQ-172);
- who repaid: the repay comes from the loan's own payout address, not the borrower's wallet (REQ-175).

Limits of this run: with two deposits of different sizes and one withdraw, the anonymity set is tiny (an observer
can guess from amounts). Privacy grows with the number of notes in the tree. The trusted setup is a demo
(one contribution plus a beacon, see NOTES.md); a real pool needs a multi-party ceremony.

## Refusals checked on the deployed v3 binary (`npx tsx scripts/v2/devnet-negative.ts --pool <id>`)

LiteSVM cannot load the v3 file, so the main draw refusals were also checked against the devnet program with
`simulateTransaction` (nothing sent, no SOL spent). Each case uses a fresh, valid proof and changes one thing:

| Case | Program answer |
|---|---|
| valid draw (control) | ok, 127,707 CU |
| same proof, payout redirected to another existing token account | 6017 InvalidProof |
| same proof, larger amount | 6017 InvalidProof |
| attestation signed by another key | 6013 WrongAttestor |
| no Ed25519 instruction before the draw | 6023 MissingEd25519 |
| random bytes as the proof | 6017 InvalidProof |
| attestation commitment already used by loan sme-1 | AccountAlreadyInUse |
| deposit of 1 USDC with the right `expected_shares` (965,250) | ok (upgraded binary) |
| same deposit with `expected_shares` + 1 | 6034 SharesMoved (upgraded binary) |

On the upgraded binary all 9 cases pass on pool 1 and on pool 2 (valid draw 129,207 and 135,207 CU).

## Second run on the upgraded binary (`npx tsx scripts/v2/e2e.ts --pool 2`, 6 Dec 2026)

Same 17 steps as above on a new pool and a new test mint. Every step ok, the replayed withdraw was refused with
`AccountAlreadyInUse`, and the auditor's report was `ok: true` with the same single flag (`note_posted=false` for the
second loan, on purpose). Final state equals the first run: idle 1,039.6 USDC, outstanding 100, shares 1,100.

- Pool [`EBaYfh6hCCevyYJ38vp3Epgp8cDoJ2RR7nQ9y4vDWae6`](https://explorer.solana.com/address/EBaYfh6hCCevyYJ38vp3Epgp8cDoJ2RR7nQ9y4vDWae6?cluster=devnet), mint `GHbWYtHcxh6q2DYM6L8kvHC9b8h6txWknPSRJfxgPsc8`, vault `HFq5YtLy8f8qS75RUJu7qUTDVpZ8RPNstBDNwfWmZRTj`
- Deposit: [`4wzcXe...`](https://explorer.solana.com/tx/4wzcXeX7CbqHXj2YpwEkehWhNayuqFa7QDm7eJkbVALH6NXUNcC85ASwnUgQN6p13ajZJEmozgowrWDDbUWk8YX?cluster=devnet) (now carries `expected_shares`)
- Draw: [`4upDby...`](https://explorer.solana.com/tx/4upDbyYjdECHZ9cPgMZZpoC3GLeQXJiQYhHMnSBwaGPNEdwrfug6mjFZyz52nZZzkkPiqdCrNNJNRXHgWUUQpA4i?cluster=devnet)
- Withdraw: [`46sBYC...`](https://explorer.solana.com/tx/46sBYCzAm7tExVGyAnJeUcMH7BacowdMytdMRa6MU1FAPXY7sU5XDWukDD6suQjpo4WxKciUT8g9EYzDCjT5jpBQ?cluster=devnet)
- Audit #0: [`2xTXvm...`](https://explorer.solana.com/tx/2xTXvmdCkBHVaN9pe1T41sB6BQjTeYoZtboHnqH4Xn8EHUiGdiw1vTtZfVKMXbwVDMiiERY6n1dhuokMfoycHjc9?cluster=devnet) (report sha256 `669504de...8478eb`)

Measured (`getTransaction`, compute units of the whole transaction):

| | deposit | draw_loan | withdraw |
|---|---|---|---|
| Size | 596 B (8 more bytes: `expected_shares`) | 1,146 B | 1,062 B |
| Compute units | 41,298 and 41,474 | 150,225 and 154,725 | 146,261 |
| Of that, our program | 41,298 | 135,057 (first draw) | |

The draw transaction now also creates the payout token account (idempotent ATA instruction, 15,018 CU), which the
relayer added after the review. Our program's own share went up by about 9,000 CU against the 3 Dec run for both
deposit and draw, although the draw code did not change; simulated draws on the same binary also differ between
pools (129,207 on pool 1, 135,207 on pool 2). The cause is not measured yet; all values stay far below the
limits we set (400,000 CU requested for a draw).

Wallet cost of the second run: 0.003764475 SOL (the actors still had SOL from the first run).

## Manual run with Phantom (web page, pool 2, 8 Dec 2026)

The owner clicked through `web/v2/index.html` with a Phantom wallet (`BDRA3j...PjpG`) on devnet, RPC Helius devnet
(the public RPC answered 429 on load, see SPEC-v2 REQ-181). All three transactions are `finalized`, no error.

| Step | Signer | What moved | CU | Transaction |
|---|---|---|---|---|
| deposit 20 USDC (Phantom signs) | the investor's wallet | wallet -20, pool +20 USDC | 41,764 | [`5YzLCS9z...`](https://explorer.solana.com/tx/5YzLCS9zr2Vsq7qPkLZCJsgxEkdinjeNu4RCzSptoGnaGHaFXDPRANv2Dp73a32FocLchBTxn59KCJ8ZExNMxXaW?cluster=devnet) |
| withdraw 5 shares, proved in the browser | relayer `Gpngrfe3...` | pool -5.18, fresh `26K28FC4...` +5.08, relayer fee +0.1 | 159,791 | [`pqeShsi4...`](https://explorer.solana.com/tx/pqeShsi4M7y4bmJZc6AxL343V8W5jSGFxc7XNEZQK58z9CatEYpXxGPhenZntRskTHQm2vxiFZjr1YPf1LAu4A5?cluster=devnet) |
| draw 50 USDC, proved in the browser | relayer `Gpngrfe3...` | pool -50, fresh `2hAco8Q2...` +50 | 151,725 | [`538nQeXP...`](https://explorer.solana.com/tx/538nQeXPC4zbhaQsjtdYutnq9BArsJgbZDsA966yV3RPms6mznyEqWUMmPrmjhjfGX4iioiYeX25MYSvzMui43yG?cluster=devnet) |

Also seen: Cancel in the withdraw confirm dialog sent nothing (`withdraw: cancelled`). Two draw attempts failed
before the one above, both before anything was sent: an empty credential box gave the raw parser message
"Unexpected end of JSON input" (SPEC-v2 REQ-183), and once the relayer's `getLatestBlockhash` call failed with
"fetch failed" (no retry in the relayer, SPEC-v2 REQ-188). The same attestation then drew normally.

## Second manual run with Phantom (web page v2.1, pool 2, 8 Dec 2026)

The new page (SPEC-v2 section 10) with the same Phantom wallet, RPC Helius devnet, run by the owner: connect,
load pool 2, deposit, withdraw from that note, draw. All three transactions are `finalized`, no error; signers
and USDC moves read back with `getTransaction`.

| Step | Signer | What moved | CU (whole tx / program) | Transaction |
|---|---|---|---|---|
| deposit 20 USDC (Phantom signs) | the investor's wallet `BDRA3j...PjpG` | wallet -20, pool +20 USDC | 41,764 / 41,464 | [`912FunL2...`](https://explorer.solana.com/tx/912FunL2aSmUnWtt2UF7g6qDiLDug8fqcteA942z2Sheg6B3HKNDYgxFi9bNXkKwsNZNwYn4gLQ3oC7bTj19FTj?cluster=devnet) |
| withdraw 5 of 19.305019 shares, proved in the browser | relayer `Gpngrfe3...` | pool -5.18, fresh `EbKJRL...apP5` +5.08, relayer fee +0.1 | 164,292 / 150,624 | [`62BGUR7b...`](https://explorer.solana.com/tx/62BGUR7bdCZrGBNGrEsNXqM6Y61tSzAYozJfMMcNRUgsPLkqvA5Fa5hdkUe3bpAPRZ1RTCB4zDK6K9YGuS4uvzLA?cluster=devnet) |
| draw 50 USDC at 900 bps, collateral 100, proved in the browser | relayer `Gpngrfe3...` | pool -50, fresh `wHtNyx...HQ48` +50 | 153,225 / 136,557 | [`22e2mq8z...`](https://explorer.solana.com/tx/22e2mq8zsjnP6EdUfm4JedtSsMvPdYeRrmPyQvsTqqUiuwGzDyUDLZXjhUFN9mip3MLYK868ctsKvUG7aJvB22dG?cluster=devnet) |

The investor's wallet signs only the deposit; the withdraw and the draw are signed by the relayer alone. The
page's note cards showed the spent note and the 14.305019-share change note; the observer table shows the new
NoteCreated, NoteSpent, LoanDrawn and LoanNotePosted rows. No failed attempt this time.

## Reproduce

```bash
npm run v2:build:devnet && npm run v2:deploy:devnet     # only once per program id
npx tsx scripts/v2/e2e.ts --pool <new id>               # funder ~/.config/solana/turbin3.json
npx tsx scripts/v2/observer.ts <pool address>
```
