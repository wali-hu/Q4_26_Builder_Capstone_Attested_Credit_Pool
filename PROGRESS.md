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

### 2 Dec 2026 (BUILD, card order)

Repo: https://github.com/wali-hu/Q4_26_Builder_Capstone_Attested_Credit_Pool (public). Program keypair backup:
`~/.config/solana/attested-credit-pool-program-keypair.json` (outside the repo, same id GUJqa...V2Dm).
Every remaining failure after an IX is checked to be a later IX's `todo!()` stub, nothing else.

#### IX-01 create_pool: green
- Tests: UC-01 15/15 pass (REQ-01 to 09, 52 to 57). Suite: 15 passed, 66 failed (49 at IX-02 stub, 16 at IX-03,
  1 at IX-08). `anchor build --no-idl` 10 s (incremental), `cargo test --test spec` 34 s.
- Class mein kaise samjhana hai:
  - Admin ek pool kholta hai. 3 accounts bante hain: `pool` PDA ["pool", admin, pool_id] (settings + hisaab),
    `share_mint` PDA ["shares", pool] (investor shares, authority = pool PDA), `vault` = ATA(pool, USDC).
  - Duplicate pool ka koi custom error nahi: same address pe dusra `init` System program mein
    `AccountAlreadyInUse` (Custom 0) deta hai. Isi liye pool_id seed mein hai.
  - Token-2022 mint `Account<Mint>` ke owner check pe hi ruk jata hai (Anchor 3007), handler tak nahi pohanchta.
  - Baqi har setting handler mein `require!` se check: committee <= 5, 1 <= threshold <= members, duplicate nahi,
    LTV 1..10,000, fee <= 2,000, attestor na admin na member, term aur age > 0 (minus bhi refuse).
  - Handler fail ho to accounts ban chuke hote hain, lekin poori transaction revert ho jati hai: test check karta
    hai ke pool account exist nahi karta.
  - Vault `init_if_needed` kyun: ATA address koi bhi pehle bana sakta hai; plain `init` se koi pool creation block
    kar deta.

#### IX-02 deposit: green (for what it can reach)
- Tests: REQ-10, REQ-12 pass; req_49's two deposit cases (fake mint -> 6011, fake source account -> refused) pass
  and the test then stops at the IX-03 stub. REQ-11, 58, 80 need a loan (repaid / written off): they wait for
  IX-03 to IX-09. Suite: 17 passed, 64 failed (59 at IX-03 stub, 5 at IX-08).
- New: `math.rs` (`mul_div_floor`, `mul_div_ceil` in u128), `Pool::value()` = idle + outstanding.
- Class mein kaise samjhana hai:
  - Pehla deposit 1:1 shares. Baad mein shares = floor(amount * S / V). V = `idle_usdc + total_outstanding`,
    vault ka balance nahi: koi vault mein seedha USDC bhej de (donation) to share price nahi hilti (REQ-59).
    Ye ERC-4626 wala "first depositor / inflation" attack band karta hai.
  - Floor hamesha pool ke haq mein: depositor ko kabhi zyada share nahi. 0 share bane to refuse (REQ-58),
    S > 0 aur V = 0 ho to refuse (REQ-80), warna naya paisa purane holders ko chala jata.
  - Do CPI: `transfer_checked` investor -> vault (investor sign karta hai), `mint_to` shares (pool PDA
    `invoke_signed` se sign karta hai: seeds ["pool", admin, pool_id, bump]).
  - Anchor 1.1.2 pehle SAARE typed accounts deserialize karta hai, phir constraints. Is liye vault
    `UncheckedAccount` + exact address `ATA(pool, pool.usdc_mint)`: fake mint aaye to `usdc_mint` ka
    `address = pool.usdc_mint @ WrongMint` pehle chalta hai aur 6011 milta hai (typed vault 3012 deta, kyunke fake
    mint ka vault exist hi nahi karta). Security same: address exact hai, Token program mint dobara check karta hai.

#### IX-03 request_loan: green
- Tests: UC-03 5/5 pass (REQ-13, 14, 60, 61, 62). Suite: 22 passed, 59 failed (52 at IX-04 stub, 1 each at
  IX-05, 06, 07, 4 at IX-08).
- Class mein kaise samjhana hai:
  - Koi bhi wallet loan maang sakta hai (REQ-60). Do accounts bante hain, dono ka rent borrower deta hai:
    `loan` PDA ["loan", pool, borrower, nonce] aur `evidence` PDA ["evidence", pool, evidence_hash].
  - Nonce borrower khud chunta hai, pool mein counter nahi: is liye pool read-only rehta hai, do requests ek hi
    slot mein takrate nahi, aur koi spam karke dusron ko block nahi kar sakta.
  - Evidence hash dobara use nahi ho sakta (REQ-61): uska PDA pehle se maujood hai, dusra `init` System program
    mein `AccountAlreadyInUse` (Custom 0) pe fail. Koi `if` likhna hi nahi pada; uniqueness address se aati hai.
    Dusre pool mein wahi hash chalega, kyunke seed mein pool hai.
  - `amount == 0` handler mein refuse; accounts ban chuke the lekin transaction revert, test check karta hai ke
    dono exist nahi karte.

#### IX-04 attest_collateral: green
- Tests: UC-04 6/7 pass (REQ-15, 16, 17, 19, 47, 51). REQ-18 passes its first part (second attestation -> 6014)
  and then needs approve + draw (IX-05, IX-06). Suite: 28 passed, 53 failed (46 at IX-05 stub, 2 at IX-06,
  1 at IX-07, 4 at IX-08).
- Class mein kaise samjhana hai:
  - Attestor (custodian / auditor) documents dekh kar collateral ki value likhta hai. Sirf is pool ka attestor:
    `pool` pe `has_one = attestor @ NotAttestor`.
  - Loan ko pool se bandhna (sab se important security lesson): `loan` ke seeds us ke APNE stored fields se
    (loan.pool, loan.borrower, loan.nonce) = "ye hamara asli loan PDA hai", phir `has_one = pool @ WrongPool` =
    "aur isi pool ka hai". Warna koi apna pool bana kar wahan fake loan approve karwa ke honest pool se paisa
    nikal sakta. Anchor seeds pehle check karta hai, has_one baad mein: agar seeds `pool.key()` se banate to
    galat pool pe generic 2006 aata, WrongPool nahi.
  - Handler: sirf Requested se (REQ-18), attestor apna loan attest nahi kar sakta (REQ-51), hash wahi jo borrower
    ne request mein diya (REQ-17), value > 0. Phir value, `attested_at` (Clock sysvar) aur status Attested.

#### IX-05 approve_loan: green
- Tests: UC-05 5/7 pass (REQ-20, 21, 22, 23, 50). REQ-24 and REQ-63 need a Drawn / Repaid loan (IX-06, IX-07).
  Suite: 33 passed, 48 failed (43 at IX-06 stub, 1 at IX-07, 4 at IX-08).
- Class mein kaise samjhana hai:
  - Committee max 5 log, pool mein `committee: [Pubkey; 5]`. Member ka index = `approvals` bitmap (u8) mein us
    ka bit. Bit pehle se set = dobara approve (REQ-22, AlreadyApproved). Set karo aur `approval_count + 1`.
  - Bitmap kyun, Vec kyun nahi: fixed size account (realloc nahi), aur ek AND se "already approved" pata chalta hai.
  - Sirf Attested loan approve hota hai: Requested -> NotAttested, Drawn/Repaid/WrittenOff -> InvalidLoanStatus.
    Har action ka sirf EK allowed "from" status: final status wapas flow mein nahi aa sakta.
  - Member apna loan approve nahi kar sakta (REQ-50). Lekin do wallets ek insaan ke hon to program nahi pakad
    sakta: ye trust assumption hai, spec mein likha hai.

#### IX-06 draw_loan: green
- Tests: UC-06 13/14 pass (REQ-25 to 32, 48, 64 to 67). REQ-68 needs a Repaid loan (IX-07). Now also green:
  REQ-18 (attest a Drawn loan -> 6014) and REQ-24 (approve a Drawn loan -> 6020). Suite: 49 passed, 32 failed
  (18 at IX-07 stub, 6 at IX-08, 8 at IX-09).
- Class mein kaise samjhana hai:
  - Loan ke paise tab hi nikalte hain jab 5 cheezein sach hon, is order mein: status Attested (Requested ->
    NotAttested, baqi -> InvalidLoanStatus), approvals >= threshold, LTV (amount * 10,000 <= collateral *
    max_ltv_bps, u128 mein taake overflow na ho), attestation 30 din se purani nahi (bilkul 30 din chalta hai, F3),
    aur recorded idle >= amount (vault balance nahi, donation count nahi hota, REQ-31).
  - Accounts: `loan` pe `has_one = pool @ WrongPool` aur `has_one = borrower @ NotBorrower`; `borrower_usdc` pe
    `token::authority = borrower`: paisa sirf borrower ke apne account mein ja sakta hai (REQ-45).
  - Fee draw pe fix: ceil(amount * fee_bps / 10,000), round up pool ke haq mein (500.000001 USDC -> 10.000001).
    `due_at = now + loan_term`.
  - Transfer vault -> borrower, pool PDA signer seeds se sign karta hai. Hisaab: idle - amount, outstanding +
    amount, to V (pool value) same rehti hai: share price nahi badalti (REQ-44).

#### IX-07 repay_loan: green
- Tests: UC-07 7/8 pass (REQ-33 to 37, 69, 70). REQ-79 needs a WrittenOff loan (IX-09). Now also green:
  REQ-11 and REQ-58 (deposit after a repaid loan), REQ-63 (approve a Repaid loan), REQ-68 (draw a Repaid loan).
  Suite: 60 passed, 21 failed (11 at IX-08 stub, 10 at IX-09).
- Class mein kaise samjhana hai:
  - Sirf Drawn loan repay hota hai. Requested/Attested -> LoanNotDrawn (abhi paisa liya hi nahi), Repaid/WrittenOff
    -> InvalidLoanStatus (kahani khatam).
  - Borrower amount + fee bhejta hai (fee draw pe fix hui thi, repay pe dobara calculate nahi hoti). Borrower khud
    sign karta hai, PDA ki zaroorat nahi.
  - Hisaab: idle + (amount + fee), outstanding - amount. To V fee jitna barhti hai: yahi investors ka munafa hai,
    har share ki value barh jati hai (REQ-44).
  - Due date guzar jaye to bhi repay ho sakta hai jab tak admin write-off na kare (F3 side effect, test REQ-79).

#### IX-08 withdraw: green
- Tests: UC-08 5/6 pass (REQ-38 to 42). REQ-71 needs a written-off loan (IX-09). Now also green: REQ-45 (pool USDC
  only to own borrower or investor), REQ-49 (wrong mint, all four money instructions), REQ-59 (donation not
  counted). Suite: 68 passed, 13 failed (all 13 at the IX-09 stub).
- Class mein kaise samjhana hai:
  - Payout = floor(shares * V / S), floor pool ke haq mein. Checks: shares > 0 (REQ-42), utne shares hain
    (REQ-41), payout > 0 (REQ-71: warna 1 share jala ke 0 milta), payout <= recorded idle (REQ-40: jo paisa loan
    pe gaya hai wo abhi nahi nikal sakta).
  - Pehle burn (investor sign karta hai), phir vault -> investor transfer (pool PDA sign karta hai). Dono ek hi
    transaction mein: ek fail to dono revert.
  - `investor_shares` bhi `UncheckedAccount`: jis wallet ka share account hi nahi, wo fake mint ke saath withdraw
    kare to bhi 6011 aana chahiye (fuzz ye karta hai). Is liye handler ki pehli 4 lines wohi check karti hain jo
    `token::mint` / `token::authority` karte: owner program = Token, mint = pool ki share mint, owner = signer.
    Token program burn mein ye dobara check karta hai.

#### IX-09 write_off_loan: green (fuzz coverage open, waiting for your decision)
- Tests: UC-09 5/5 pass (REQ-72 to 76). Now also green: REQ-71, REQ-79, REQ-80, REQ-43, 44, 77, 78.
  **All 80 `req_*` tests pass.** Suite: 80 passed, 1 failed: `rules_fuzz_two_pools`.
- Fuzz: on every seed tried (0xC0FFEE11, 1, 2, 3, 7, 42, 99; 400 and 2,000 steps) no rule broke (REQ-43, 44, 45,
  46, 49, 59, 77, 78 checked after every step). It fails only its own coverage check
  ("fuzz never succeeded at WriteOff", sometimes Draw / Repay). A throw-away copy that counted error codes showed
  every refusal is the right one for the loan's state (Draw: 6019 still Requested, 6023 too few approvals, 6022
  not the borrower); there is no wrong refusal. Cause: loan actions pick one of the 6 newest loans, which are
  mostly still Requested, and a write-off needs 90 days while a warp is at most 20 days and rare.
  The test is a spec test: not changed. Options are in the chat; your call.
- Class mein kaise samjhana hai:
  - Write-off mein koi USDC nahi hilta. Loan ka paisa borrower ke paas ja chuka; admin sirf maan leta hai ke wapas
    nahi aayega: `total_outstanding - amount`. V gir jati hai, to har share ki value girti hai: REQ-44 ka wahid
    exception.
  - Sirf pool ka admin (`has_one = admin @ NotAdmin`), sirf Drawn loan (warna LoanNotDrawn), aur sirf due date
    ke BAAD: `now > due_at` (due wala second borrower ka hai, F3).
  - Write-off ke baad borrower repay nahi kar sakta (REQ-79, InvalidLoanStatus): final status.

#### Fuzz harness steered (decision F10, your OK): all 81 spec tests pass
- Changed in `tests/spec/fuzz.rs`: only the loan choice (50% random kept, 50% steered) and the warp. Rule checks and
  coverage check byte-for-byte unchanged (diff = 2 hunks; checked by comparing the file outside those parts).
- Seeds, 400 steps each (`FUZZ_SEED=<n> cargo test --test spec rules_fuzz`), successful draws / repays / write-offs:

| Seed | Result | Draw | Repay | WriteOff |
|---|---|---|---|---|
| default (0xC0FFEE11) | pass | 7 | 5 | 1 |
| 1 | pass | 6 | 3 | 2 |
| 2 | pass | 9 | 6 | 3 |
| 7 | pass | 8 | 4 | 4 |
| 8 | pass | 6 | 4 | 2 |
| 42 | pass | 5 | 2 | 2 |
| 77 | pass | 7 | 4 | 2 |
| 99 | pass | 7 | 3 | 3 |
| 555 | pass | 10 | 7 | 2 |
| 2026 | pass | 4 | 2 | 2 |
| 2718 | pass | 8 | 5 | 3 |
| 4242 | pass | 6 | 2 | 4 |
| 31337 | pass | 5 | 2 | 2 |
| 1000001 | pass | 3 | 1 | 1 |
| 12345 | **fail** (coverage only: WriteOff 0; no rule broke) | 9 | 7 | 0 |

- Full suite after the change: `cargo test --test spec`: 81 passed, 0 failed.
- Class mein kaise samjhana hai: fuzz random actions bhejta hai aur har step ke baad saare rules check karta hai.
  Agar random choice kabhi flow ke aakhir tak (draw, repay, write-off) pohanchti hi nahi, to rules "pass" hone ka
  koi matlab nahi: wo code kabhi chala hi nahi. Is liye aadhi choices aise loan pe jati hain jahan action kamyab ho
  sakta hai; aadhi abhi bhi bilkul random. Rules ko haath nahi lagaya.

### VERIFY (Day 7), started 2 Dec 2026

Separate test binary `tests/verify/` (spec tests untouched; reuses `tests/spec/common.rs`). Run:
`anchor build --no-idl && cargo test --test verify -- --nocapture`. Result: **27 passed, 0 failed**; spec still 81/81.
Every refusal test also checks that no watched account (both pools, vaults, share mints, 8 loans, main wallets'
token accounts) changed, and ends with the real account succeeding so the refusal is not caused by something else.

| Area | Tests | Expected |
|---|---|---|
| Vault substitution, IX-02/06/07/08 | other pool's vault; attacker's USDC account; pool-owned USDC account at a non-ATA address (with 100 USDC); pool's ATA of the wrong mint | 2012 ConstraintAddress |
| Vault as the user account | withdraw / draw paying into the vault, deposit from the vault | refused |
| Withdraw `investor_shares` | copy of the real share account (balance u64::MAX) owned by Token-2022 / System / this program; missing account | 3007 |
| | signer's USDC account, fake-mint account, shares of the other pool | 2014 ConstraintTokenMint |
| | another investor's share account; a stranger with the investor's account | 2015 ConstraintTokenOwner |
| Other pool's accounts (F5) | IX-04, 05, 06, 07, 09: other pool's loan, both directions | 6016 WrongPool |
| | IX-02, IX-08: pool mixed with the other pool's share mint or vault (3 mixes each) | 2012 (no loan to bind) |
| | IX-03: P2 pool with P1 loan / evidence addresses | 2006 ConstraintSeeds |
| | IX-01: creates its own pool, nothing to mix | n/a |
| Forged accounts | approved loan copied to a non-PDA address (bigger amount; borrower rewritten to attacker) | 2006 |
| | loan / pool owned by System or Token-2022 | 3007 |
| | pool copied to a non-PDA address naming the attacker as attestor | 2006 |
| | loan passed as pool, pool passed as loan | 3002 |
| | Token-2022 or System in the token program slot (draw, withdraw, deposit, repay) | 3008 |
| | re-init: request over an existing loan, create P1 again | Custom(0) |
| Limits | deposit u64::MAX; loan and collateral u64::MAX (LTV in u128) | refused / 6024 / 6025 |
| | loan term i64::MAX: `now + term` overflows | 6032, nothing moves |
| | committee of 5, threshold 5: bits 0..4, 4 of 5 refused | 6023 then draw ok |

Mutation check (then restored with `git checkout`, rebuilt, both suites green again):
- Removed the vault address check in deposit: 2 tests fail, and the deposit into the OTHER pool's vault **succeeded**:
  the check carries real weight (P1 would count idle USDC that sits in P2's vault).
- Removed the owner-program check on `investor_shares`: the forged Token-2022 account is still refused, but by the
  Token program inside the burn CPI, not by us: the test fails on the code. Defense in depth, our check gives the
  clear error first.

Compute units (LiteSVM, happy path), all far below the 200,000 default, no compute-budget instruction needed:

| Instruction | CU |
|---|---|
| IX-01 create_pool (3 members) | 48,643 |
| IX-01 create_pool (5 members) | 59,339 |
| IX-02 deposit (first, creates share ATA) | 58,927 |
| IX-02 deposit (later) | 31,871 |
| IX-03 request_loan | 18,702 |
| IX-04 attest_collateral | 7,068 |
| IX-05 approve_loan | 6,858 to 6,874 |
| IX-06 draw_loan | 21,080 |
| IX-07 repay_loan | 20,640 |
| IX-08 withdraw | 25,705 |
| IX-09 write_off_loan | 8,462 |

Finding to note (not a bug, admin's own setting): a loan term so large that `now + term` overflows i64 makes every
draw fail with MathOverflow. Spec only refuses `<= 0`. Option for later: an upper bound on the term (needs a REQ).

- Class mein kaise samjhana hai: adversarial test = "attacker kya bhej sakta hai?" Har untyped account ke liye
  socho: dusre pool ka, attacker ka apna, galat mint ka, galat program ka, kisi aur ka. Har ek ko bhej ke dekho ke
  sahi error aaye aur KUCH na badle. Phir mutation: check hata ke dekho ke test fail hota hai; agar nahi hota, test
  kuch prove nahi kar raha.

#### Independent review (fresh subagent, inputs: docs/SPEC.md + program diff only, read-only)
- No critical or high finding. Every REQ in the diff matches its condition, boundary and code. Pool USDC leaves only
  by draw (to the loan's borrower) or withdraw (to the share holder). Scope items it could not see (error order,
  constants, seed strings, field types, arg order) checked by hand: all correct.
- Findings for your decision: B1 (medium) just-in-time fee capture: deposit big, repay, withdraw; with V 1,000,
  S 1,000 and a fee of 10, the depositor of 100,000 takes 9 of the 10 (checked by hand, no PoC test yet). B2 loss
  dodging before a write-off. B3 evidence hash not bound to the borrower. A1 F5: other pool's share mint / vault give
  2012, not 6016. Low / info: B4 deposit overflow after a near-total write-off, B6 mint freeze authority, B7 two
  wallets of one person, B8 rent of loans never returned.

#### JUDGE (2 Dec 2026): spec 81/81, verify 27/27. Open risks listed in the chat; ship / fix / escalate is your call.

### Decisions after JUDGE, 2 Dec 2026
- A1: `@ WrongPool` on the share_mint and vault address constraints (deposit, draw, repay, withdraw). Verify tests
  now expect 6016 (wrong_pool.rs, vault.rs); spec tests untouched. Commit 455a947.
- B1: README "Known limitations" (RT-17) + PoC `known_limitation_fee_sniping`: sniper +9.900990, funding
  investor +0.099010 of the 10 USDC fee (exact asserts). B4 also proven: `known_limitation_deposit_overflow_after_write_off`
  (V 1 unit, S 1,000.000001: our math refuses above 18,446.744055 USDC with 6032, the Token program's MintTo
  already at 18,446.744055 with error 14 because the supply must fit u64; 18,446.744054 works).
- B2, B3 (attestor procedure), B4, B8 (rent 0.0007931 + 0.000517575 SOL per request), i64::MAX term, USDC freeze
  authority (read on mainnet), seed 12345: README + v2 roadmap. Commit d454333.
- Full `anchor build` (with IDL) 49 s. `cargo test --test spec` 81/81, `cargo test --test verify` 29/29.

### Devnet (Day 8 work, done 2 Dec 2026)
- Deploy with the turbin3 wallet: balance 6.577561535 -> 5.63303176 SOL (0.944529775). On-chain binary sha256 equals
  the local build. Signature and accounts in DEVNET.md.
- `scripts/devnet-e2e.ts` (@anchor-lang/core 1.1.2, web3.js 1.98.4, spl-token 0.4.15, all pinned): 8 fresh actor
  keypairs in ~/.config/solana/acp-demo/ (outside the repo), 0.05 SOL each, own test USDC mint. 19 transactions,
  all finalized without error: create, 2 deposits, 2 requests, 2 attests, 4 approvals, 2 draws, repay, withdraw,
  write-off after the 60 s term on the cluster clock. Final V 3,516, S 4,000.
- Class mein kaise samjhana hai:
  - Har actor apni transaction ka fee payer bhi hai aur signer bhi: jaise asli duniya mein, admin pool ka rent deta
    hai, borrower loan ka, investor apne share account ka.
  - Write-off ke liye program `Clock` sysvar ka waqt dekhta hai, computer ka nahi. Is liye script cluster ka clock
    padhta hai (Clock account, byte 32 se i64 `unix_timestamp`) aur `now > due_at` hone tak rukta hai.
  - Draw pe V nahi badalta (idle se outstanding), repay pe fee jitna barhta hai, write-off pe outstanding jitna
    girta hai. Table mein har step ke baad V aur S likha hai.

### Days 9 to 11 work, done 2 Dec 2026 (demo surface + docs)
- RT-17 erratum in README (cap stays 2,000 bps, SPEC-final untouched). Commit 78be09d.
- `./acp` step commands (scripts/acp.ts + lib.ts), coloured, errors decoded from the IDL; tested on devnet
  pool 2 including a refused early write-off (6031). Commit ab5b71b.
- Web UI `web/` (no bundler; web3.js 1.98.4 from unpkg with SRI, same bytes as npm). `scripts/web-check.ts`
  runs web/acp.js in Node with the demo keypairs: 13/13 PASS (decoding = Anchor's decoder, deposit,
  approve, refused second approve 6018, withdraw). Not yet clicked through with a real browser wallet.
  `./acp faucet` funds a browser wallet. Commit ca40266.
- README final (problem, actors, Mermaid flow and status, accounts and seeds, instructions, devnet, tests,
  demo). Commit 6c4a9c6. Architecture diagram docs/architecture.excalidraw + png + generator with a
  no-crossing check. Commit 2ec664f. DECK.md (10 slides). Commit c007c8d. VIDEO_SCRIPT.md. Commit c6ff0e6.
- Devnet demo pools: 1 (scripted), 2 (commands + web check). Pool 3 is reserved for the video recording.

---

# v2: Private Credit Pool (branch `v2-privacy`)

Deadline unchanged (12 Dec 23:59 UTC). Hard checkpoint Thu 10 Dec 12:00 UTC: private flow green end to end on devnet,
else stop adding. v1 frozen at tag `v1.0-public`.

| Step | Status |
|---|---|
| 1. Tag v1, branch, LOI, verify early, SPEC-v2 | done, approved 3 Dec (REQ-175 added, erratum E1 approved 3 Dec) |
| 2. Failing tests (program + circuits) | done: 55 program + 13 circuit tests, all failing (3 Dec) |
| 3. Circuits + trusted setup + VKs in Rust | done: 13/13 circuit tests (3 Dec) |
| 4. Program, adversarial tests, CU | done: 55/55 spec + 8/8 adversarial; draw tx 135,678 CU / 1,072 B, withdraw 155,724 CU / 1,144 B |
| 5. Relayer, viewing key, auditor script | done: full flow green on a local validator |
| 6. Browser prover | bundle verified in Node (14/14); page in headless Chromium 6/6, 3 runs (6 Dec); Phantom click-through on devnet done 8 Dec; page v2.1 (section 10) 22/22 spec tests, 3 runs (8 Dec) |
| 7. Devnet + DEVNET-v2.md + observer view | done 3 Dec: SBPF v3 program EXB4g...UftjJ, full private flow green on devnet (17 steps, all finalized), observer view |
| 8. Fresh review, fix, merge to main | review done 3 Dec; off-chain findings fixed and verified; program-level findings wait for your decision; merge after |
| 9. README, diagram, DECK, VIDEO_SCRIPT | done 3 Dec (README v2 + v1, architecture-v2, deck, script); browser run done 6 Dec |

### 2 to 3 Dec 2026
- Tagged main as `v1.0-public` (pushed), created `v2-privacy` (pushed).
- Verify-early spike `programs/zk_probe` + `zk/probe/`: 4 LiteSVM tests pass. Numbers in SPEC-v2 section 0 and NOTES.
- Pinned snarkjs 0.7.6, circomlib 2.0.5, circomlibjs 0.1.7. ptau: PSE ppot_0080_14 (Hermez links are dead).
- Wrote docs/SPEC-v2.md: 64 requirements (REQ-101 to 154 program and rules, 160 to 169 circuits, 170 to 174 privacy).

**Class mein kaise samjhana hai (step 1):** "v1 mein har loan par borrower ka wallet aur collateral public tha. v2
mein borrower ek ZK proof banata hai: main KYC list mein hoon, aur mera loan collateral ke 60% se kam hai. Collateral
ki value attestor sign karta hai, lekin value nahi, uska Poseidon commitment. Program same transaction mein Ed25519
signature aur Groth16 proof dono check karta hai. Paisa ek fresh address par jata hai, transaction fund ka relayer
bhejta hai, is liye chain par SME ka naam ya wallet kahin nahi aata."

### 3 Dec 2026
- Failing run: `cargo test -p private-credit-pool --test spec` = 0 passed, 55 failed (every handler `todo!()`);
  `node --test zk/test/*.test.mjs` = 0 passed, 13 failed (no circuit yet). Committed and pushed.
- Erratum E1 in SPEC-v2 section 9: REQ-150 must count interest, not the whole repaid amount.
- Circuits `zk/circuits/draw.circom`, `withdraw.circom`, shared `lib.circom` (MerkleRoot, RangeCheck). Demo phase-2
  setup with `zk/scripts/setup.mjs`, VKs written to `src/vk/*.rs`. Hashes in NOTES.md.

**Class mein kaise samjhana hai (step 3):** "Draw circuit chaar cheezen prove karta hai: (1) `H(k)` KYC tree ka leaf hai,
(2) attestor ne jis commitment par sign kiya woh `H(collateral, borrowerId, salt)` hai, (3) `loan*10000 <=
collateral*maxLtv`, (4) loan commitment sahi bana hai. Range checks pehle lagte hain (64 aur 16 bit) taake
multiplication field modulus `r` ke paar wrap na ho; warna ek bohat bara collateral chhota number ban kar LTV pass
kar sakta tha. Har Merkle index bit par `b*(b-1)=0` lagta hai: bit 2 dene se prover left/right ko mix kar sakta tha."
- Program handlers done: 55/55 spec tests. Two fixes on the way: a fresh wallet that is its own fee account hit
  Anchor 1.x `ConstraintDuplicateMutableAccount` (2040), fixed with `dup` on `fee_usdc`; JSON note plaintexts were
  over 256 bytes once encrypted, so `notecrypt.mjs` now packs them in a small binary form (investor 174 B, loan 213 B).
- Adversarial (`adv_*`, on top of the spec): garbage proofs, a draw proof used as a withdraw proof, zero root, another
  pool's tree, forged loan accounts (wrong owner 3007, wrong address 2006), share-math overflow 6032, payout to the
  vault (self-harm only), a foreign grant. 8/8.
- Rules sequence green on seeds 1, 7, 42, 2026, 31337 (60 steps each).
- `scripts/v2/e2e.ts` on a local validator: 2 deposits, 2 relayed draws to fresh addresses, repay from the payout
  address, relayed withdraw with a 0.1 USDC fee, replay refused (System 0), grant, audit ok with the unposted loan
  flagged, audit recorded.
- Browser: `web/v2/index.html` + `client.bundle.js`. `web-check.ts` runs the bundle in Node: 8/8 PASS (withdraw proof
  3.8 s single-threaded).

**Class mein kaise samjhana hai (steps 4 to 6):** "Draw instruction ka order yeh hai: pehle pool setup, phir amount
aur liquidity, phir instructions sysvar se pichli instruction padhte hain. Woh Ed25519 precompile honi chahiye, ek hi
signature, aur saare offsets usi instruction ke andar fixed jagah par. Warna attacker precompile se X ka signature
verify karwa deta aur hum T ki key padh lete (offset spoofing). Phir message ka domain, pool, commitment aur age, phir
field checks (x aur x+r do alag PDA ban jaate, double spend), aur aakhir mein Groth16. Proof ke public inputs mein
ctxHash hai: sha256(pool, recipient), is liye koi relayer proof utha kar paisa apne account mein nahi bhej sakta."

### 3 Dec, step 7 (devnet)

- Devnet (Agave 4.5) refuses new SBPF v0/v1/v2 programs since slot 528,768,000 (SIMD-0500). Built SBPF v3 with
  `--tools-version v1.54 --arch v3`. solana-cli 3.0.13 cannot parse a new v3 ELF, so `scripts/v2/deploy-loader.ts`
  uploads and deploys with raw loader-v3 instructions. On-chain sha256 = local build. Cost 0.963 SOL.
- LiteSVM 0.10 cannot load the new v3 file either; the 63 LiteSVM tests stay on the v2 build of the same source,
  devnet exercises the v3 binary. Open item for step 8: try LiteSVM 0.18 to test the exact v3 binary.
- `e2e.ts --pool 1` on devnet: all green, final idle 1,039.6 / outstanding 100 / shares 1,100, auditor ok with sme-2
  flagged, replayed withdraw refused. Draw 126,207 CU, withdraw 141,763 CU (about 7% below the v2 build). Run cost
  0.224 SOL. Wallet now 3.985 SOL.
- `scripts/v2/observer.ts <pool>`: table of signers + events from public data only. In DEVNET-v2.md.

**Class mein kaise samjhana hai (step 7):** "Devnet par naya program sirf SBPF v3 mein deploy hota hai, kyunke
SIMD-0500 feature ne v0, v1, v2 ka naya deploy band kar diya. Purane programs chalte rehte hain. Hamara CLI purana
tha aur naye v3 ELF ko parse nahi kar sakta tha, is liye maine loader ki teen instructions khud bheji: buffer
banao, 1000-byte tukdon mein likho, phir deploy. Check sirf cluster karta hai. Observer table dikhati hai ke loan
aur withdraw par signer sirf relayer hai, aur paisa fresh address par jaata hai, is liye borrower ka wallet kahin
nazar nahi aata."

### 3 Dec, step 8 (independent review)

A fresh reviewer got only SPEC-v2 and the diff (no build, no other files). No on-chain way to take vault funds
found; the checked-and-correct list covers Ed25519 introspection, field checks, public input order, PDA seeds,
re-init and double spend, the Merkle tree, share math, ctxHash binding and the circuits.

Fixed off-chain (commit 1aef352), verified on a local validator (e2e green, web-check 14/14) and on devnet
(auditor report ok with the new checks):
- events only from our program's own invoke frame (`zk/client/logs.mjs`, 4 unit tests), pagination, duplicate
  leaves refused, tree rebuilt and compared with the on-chain root (client and auditor);
- auditor flags a repay below principal + flat-rate interest;
- web page: pool address from the user, relayer must serve that pool and program, fee cap + confirm, text only
  (no innerHTML from the relayer or files), secrets kept before sending;
- relayer: payout account created inside the same transaction, recipient owner checked, draw needs the loan
  note, which it opens and checks against the proof and a minimum rate; CORS only for the local page.

Waiting for a decision (program or spec changes): deposit `expected_shares`, withdraw `min_payout`, note hash in
the withdraw ctxHash, spec text corrections (root_index u32, privacy wording, event authenticity, interest model).
Documented, not changed: payout to the vault, overdue loans at face value, first-depositor dust.

**Class mein kaise samjhana hai (step 8):** "Reviewer ko sirf spec aur diff diya, taake woh meri soch se
mutasir na ho. Program mein paisa churane ka rasta nahi mila, lekin off-chain hisson mein asal masle the: koi bhi
program hamare event jaisi bytes log kar sakta tha, to auditor aur browser dhoka kha sakte the. Fix: log mein
invoke stack track karo, sirf woh 'Program data' line maano jo hamare program ne khud likhi. Aur page pool ka
address relayer se le raha tha; ab user deta hai, aur relayer ki fee ki hadd user set karta hai."

### 6 Dec 2026, step 8 decisions applied (REQ-155, erratum E2), upgrade, merge

Decisions (6 Dec): `expected_shares` yes; `min_payout` and the note hash in ctxHash no (stay documented); spec
erratum E2 approved (root_index u32, privacy linkages, REQ-174 event authenticity and root rebuild, flat interest
model, REQ-169's +1 wire test is a heuristic).

- SPECIFY: REQ-155 in SPEC-v2 (UC-04), error 6034 `SharesMoved`; 66 requirements in total.
- TESTS FIRST: `req_155_expected_shares_must_match` failed on the old code (commit 1c40f2a). The test harness
  only learned to pass the new argument (`ix_deposit_full`); no assertion of an existing test changed.
- BUILD: one `require!` after `ZeroShares` (commit c245ff2). Full suite 64/64 passed (248 s), v1 111/111.
- Clients pass the predicted shares: `scripts/v2/lib.ts`, `e2e.ts`, `web/v2/client.mjs`; the page shows "pool
  changed" on 6034 and drops the pending note.
- Devnet upgrade in place: tx `6bmtQW29...wTft2F7c`, slot 529,973,064, on-chain sha256 = local v3 build, 0.0033 SOL.
  The plain `Upgrade` instruction was enough although the ELF grew by 552 bytes.
- Devnet checks on the upgraded binary: refusals 9/9 on pool 1 and pool 2 (incl. 6034 for expected + 1), full
  e2e on pool 2 green, audit ok. Details in DEVNET-v2.md.
- web-check flaked with ECONNRESET in 2 of 3 runs: the browser-like client reused a keep-alive socket that Node's
  server had closed during the ~5 s proof. Fix: `keepAliveTimeout` 65 s on the relayer server; 3 runs 14/14.
- `programs/zk_probe` (the verify-early spike) removed before the merge; kept in commit 4f46177.

**Class mein kaise samjhana hai (REQ-155):** "Deposit ke waqt page pool ki halat dekh kar shares ka hisaab
lagata hai aur note usi number par commit hota hai. Agar beech mein kisi aur ka deposit ya repay aa jaye to
program alag shares deta aur note leaf se match na karta, yani investor apna paisa nikal na pata. Ab client woh
number `expected_shares` mein bhejta hai aur program kehta hai: mera hisaab tumhare se alag hai to kuch mat karo
(6034). Paisa kabhi phansta nahi, bas dobara sign karna padta hai. Test pehle likha, fail dekha, phir ek line ka
`require!` lagaya, phir devnet par upgrade aur dono cases simulate kiye."

### 6 Dec 2026 (browser run)
- Chromium for the page check needed `libnss3` (installed) and `libasound.so.2`. The second came from the Ubuntu
  noble package `libasound2t64` 1.2.11-1build2, extracted to a scratch folder and passed with `LD_LIBRARY_PATH`
  (no system change).
- `scripts/v2/browser-check.ts` brought up to date with the page: the pool address is typed into the page, the
  withdraw `confirm()` is accepted through the DevTools Protocol and its text printed, the payout key downloads
  are checked on disk, notes in localStorage are checked after deposit and withdraw.
- Two bugs in the check itself, not in the page, found and fixed:
  1. It clicked "Load pool" before the module script had set the handlers (the 2 MB bundle loads after
     `solanaWeb3`); now it waits for the handler.
  2. The draw wait matched "drew" inside "withdrew", so the old draw PASS did not prove the draw. Now it waits
     for a log line that starts with the word, fails on the page's error line, and waits for that transaction in
     the observer table (and for `LoanDrawn 50 USDC`).
- Local validator (Agave 3.0.13, SBPF v2 build): `e2e.ts --pool 1` green, then the page check 6/6 in 3 runs;
  auditor afterwards `ok: true`, no errors (outstanding 300 = 100 from e2e + 4 draws of 50 by the page).
- Seen on the way (page behaviour, not changed): the page logs "deposited" before its `refresh()` reloads the
  events. A withdraw clicked in that second is refused with "events show 5 notes, the tree holds 6: reload the
  pool". Safe (no proof, nothing sent), only a UX point.
- Not covered: a real wallet extension. The check injects `window.solana` with a local demo key.

### 8 Dec 2026 (manual Phantom run on devnet)
- Owner's click-through of the page with Phantom, pool 2, Helius devnet RPC: deposit, withdraw cancel, withdraw,
  draw. Three transactions finalized; signers and USDC moves checked with `getTransaction` (DEVNET-v2.md).
- Public devnet RPC: "Load pool" got HTTP 429 (11 `getTransaction` calls in a burst; a replay from WSL: 10 ok,
  the 11th 429). Draft rule REQ-181.
- Draw failures before the successful one: empty credential box (raw "Unexpected end of JSON input", REQ-183)
  and one relayer `getLatestBlockhash` "fetch failed" (REQ-188). Nothing was sent in either case.
- Owner's verdict on the page: works, but the look is poor and there is no dark theme. Draft section 10 in
  SPEC-v2 (REQ-180 to 188), waiting for approval.


### 8 Dec 2026 (web page v2.1, SPEC-v2 section 10)
- Section 10 (REQ-180 to REQ-188) approved with the style "purple dark, in the spirit of a wallet app"; mockup
  approved. Tests first: `scripts/v2/ui-spec.ts`, 22 tests, failing run 19 FAIL / 3 PASS (the 3 were guards).
- BUILD: new `web/v2/index.html` (themes, steps, tabs, wallet panel, per-action stages and messages, one
  action at a time), `client.mjs` (429 retry and pacing, complete event list or an error, `txEvents`),
  `lib.ts` `send` (blockhash read retried, the transaction sent once, "status unknown, check <sig>").
  ui-spec 22/22 on the first full run. The tests were not edited.
- VERIFY, local validator:
  - e2e `--pool 2` and `--pool 3` with the new `send`: exit 0, replay refused `0 AccountAlreadyInUse`.
  - devnet-negative `--pool 2` (simulation): 9/9.
  - Adversarial browser probe (scratch, not in the repo): 11/11 after fixes. Found and fixed: a deposit
    above u64 wrapped to 1 base unit; a half-typed or bad RPC URL threw; a double click queued two jobs.
  - Independent review (fresh subagent, spec + diff only): no high findings; 4 medium, 4 low, 2 nits, all
    fixed (RPC change during a job, withdraw picked its note by index, pending notes never settled, a bad
    import could break the notes view, raw 429 text, no pacing). Re-run after fixes: ui-spec 22/22.
- Open: devnet check of the new page with Phantom (owner); each load still reads the whole history (no
  cache), so a large pool on the public RPC loads slowly; an RPC without full history cannot be used.
- Owner's devnet run of the v2.1 page with Phantom (DEVNET-v2.md, second manual run): deposit `912FunL2`,
  withdraw `62BGUR7b`, draw `22e2mq8z`, all finalized, no failed attempt.

### 8 Dec 2026 (demo readiness, SPEC-v2 sections 11 and 12)
- Section 11 (REQ-189 to REQ-193) under the owner's blanket approval: `npm run demo` (page server for
  `web/v2/` and `zk/keys/` only, relayer, demo issuer with "Get demo KYC credential" and "Get demo attestation"
  on the Borrow tab), lighter reload after an action, 2-decimal note values, `npm run test:devnet`.
  Tests first: `scripts/v2/demo-spec.ts`, failing run 0/11. One harness bug in the new test (selector quotes in
  the click helper), fixed with the owner's approval; the assertions are unchanged.
- `devnet-check` found loans without a note. Cause: e2e's "sme-2" (on purpose, for the auditor). The owner
  approved changing the REQ-193 check to "note_posted matches the LoanNotePosted events" plus an INFO line.
- Section 12 (REQ-194): the relayer lost the loan note when a draw's answer was lost (REQ-188 b). Tests first:
  `scripts/v2/note-spec.ts`, failing run 1/5 (the pass was a guard). Fix: a journal of reviewed notes and a
  loop that posts them. 5/5, two runs.
- VERIFY (local validator, clean pool 4): demo-spec 11/11, ui-spec 22/22, note-spec 5/5, devnet-check 14/0.
  Adversarial: demo server and issuer checks all pass (added `nosniff` and a 10 s request timeout to the
  issuer); browser probe 14/14 after adding L5 and L8, which found the `?rpc` page crash (fixed).
  The relayer error for an empty SOL balance is now readable.
- Independent review (fresh subagent, spec sections 11 and 12 + diff only): 1 high, 1 medium, the rest low
  or nit. Fixed: a second /draw for the same loan could delete the pending note of a landed loan (high, now
  refused and the entry kept; test REQ-194 f added); notes over 256 bytes now refused before the draw (test g);
  a post whose answer was lost is not sent again while the cluster knows it; an unreadable journal is moved
  aside, not overwritten; the issuer checks the Host header (DNS rebinding), refuses a borrowerId above the
  field modulus; the page server survives a read error and gives a clear message for a port in use; a missing
  pool id stops the demo with a message; `/web/v2` redirects; `devnet-check` needs no wallet, creates no key and
  re-reads once on a racing mismatch; a failed reload no longer leaves "pool up to date" on screen.
- Final run after the fixes (local validator, pool 4): ui-spec 22/22, demo-spec 11/11, note-spec 7/7, browser
  probe 14/14, demo server checks 31/31, devnet-check 14 PASS 0 FAIL (1 of 23 loans without a note: sme-2).
- 9 Dec: the owner ran `npm run test:devnet -- --pool 2` on devnet: 14 passed, 0 failed (screenshot in the README). `npm run demo` on devnet: page, relayer and demo issuer started, pool 2 loaded (18 events), demo buttons shown.
