# Video script: Private Credit Pool, v2 (3 minutes)

Aap apni awaaz mein record karenge. Har scene mein: **waqt**, **screen pe kya**, **Roman Urdu note**
(sirf aap ke liye) aur **English line** (yehi bolni hai). English lines kul taqreeban 410 alfaaz hain,
150 alfaaz per minute ki raftaar se takreeban 2:45. Aahista bolein; agar waqt barhe to `[optional]` wali
lines chhod dein. (v1 ka script git tag `v1.0-public` mein hai.)

## Recording se pehle (camera band)

```bash
cd assignments/capstone-build
npx tsx scripts/v2/e2e.ts --pool 3 > /tmp/e2e-pool3.log   # naya pool (1 aur 2 pehle chal chuke), takreeban 1 minute, ~0.02 SOL (actors pehle se funded)
npx tsx scripts/v2/observer.ts <pool 3 ka address>        # table pehle se ek baar dekh lein
clear
```

- Pool 2 ka address e2e ki output ki pehli `pool ...` line mein hai. Camera pe e2e dobara chalana ho to
  naya pool id dein (3), warna pehle se chala hua log scroll karein.
- Browser tabs pehle se khule hon: `docs/architecture-v2.png`, DEVNET-v2.md (GitHub pe), pool 3 ke
  `draw_loan` tx ka explorer link (e2e output mein `relayer submits draw_loan` wali line).
- Terminal: light theme, font 18 ya bara, full screen.
- Recording ke baad: YouTube pe upload, captions **on**, deadline se kai ghante pehle (auto-captions
  mein waqt lagta hai).

---

## Scene 1: Hook (0:00 to 0:15)

- **Screen:** README ka title, phir architecture-v2 diagram.
- **Note:** Seedha masla. Naam aur Turbin3 ek line mein.
- **English:**
  > "Hi, I'm Abdullah from the Turbin3 Builders Cohort. This is the Private Credit Pool: small business
  > loans on Solana where the program enforces every credit rule, but nobody watching the chain can tell
  > who borrowed or what their collateral is worth."

## Scene 2: The problem (0:15 to 0:35)

- **Screen:** README, "The problem v2 solves".
- **Note:** v1 ka zikr: woh sab public karta tha, isi liye v2.
- **English:**
  > "My first version put every loan on-chain: the borrower's wallet, the amount, the collateral value.
  > Great for auditors, but no real business would borrow like that, and no fund would show its book to
  > competitors. So the question became: can the chain check the rules without seeing the data?"

## Scene 3: How it works (0:35 to 1:10)

- **Screen:** `docs/architecture-v2.png`. Cursor: pehle baayen actors, phir program, phir daayen PDAs.
- **Note:** Teen cheezein: KYC proof, attestor ka Ed25519 signature, relayer. Diagram pe ungli rakh ke chalein.
- **English:**
  > "Investors deposit USDC and get a private note in an on-chain Merkle tree. A custodian checks the
  > borrower's collateral off-chain and signs only a commitment to its value. In the browser, the borrower
  > builds a Groth16 proof: I am on the fund's KYC list, and my loan is within the loan-to-value limit of
  > this signed collateral. The fund's relayer submits it. In that one transaction the program checks the
  > attestor's Ed25519 signature through the instructions sysvar, verifies the proof, and pays a fresh
  > address. [optional: The proof is bound to the pool and the recipient, so the relayer cannot redirect
  > the money.]"

## Scene 4: Demo, the flow (1:10 to 1:45)

- **Screen:** Terminal, pool 3 ka e2e log (ya live run). Scroll karte hue rukein: deposits, `draw_loan`,
  repay, withdraw, aur **`refused as expected: replay`** wali line.
- **Note:** Replay refusal pe ruk kar bolein: double spend nahi ho sakta.
- **English:**
  > "This is devnet. Two investors deposit. Two businesses draw loans; each proof takes about a second.
  > One repays from its payout address. An investor withdraws four hundred shares through the relayer to a
  > fresh address, and gets the share value including the interest. If the same withdrawal is sent again,
  > the program refuses it: the note's nullifier is already recorded."

## Scene 5: Demo, what the world sees (1:45 to 2:20)

- **Screen:** Explorer: `draw_loan` tx (teen instructions, ek signer). Phir terminal mein `observer.ts` ki
  table. Phir e2e log ka auditor report: `"ok": true` aur `note_posted=false` flag.
- **Note:** Explorer pe signer ki taraf ishara: sirf relayer. Phir table, phir auditor ka flag.
- **English:**
  > "Here is the draw on the explorer: a compute budget instruction, the Ed25519 check, and our program.
  > One signer, the relayer. No borrower wallet anywhere. This table is everything an outsider can read:
  > totals and amounts, but not who borrowed, not the collateral, not which deposit was withdrawn. The
  > auditor the fund grants can decrypt everything. Its report reconciles the totals and flags the one loan
  > whose encrypted note was never posted."

## Scene 6: Tests and security (2:20 to 2:40)

- **Screen:** README, "Tests (v2)" table.
- **Note:** Numbers bilkul yehi: 66 requirements, 64 program tests, 13 circuit tests.
- **English:**
  > "I wrote the spec first: sixty-six requirements, then the tests, then the code. Sixty-four program
  > tests and thirteen circuit tests pass, including garbage proofs, a draw proof replayed as a withdrawal,
  > another pool's tree and forged loan accounts."

## Scene 7: Limits (2:40 to 2:53)

- **Screen:** README, "Known limitations (v2)".
- **Note:** Khud kamzori batana aitbaar banata hai.
- **English:**
  > "The limits are listed: the trusted setup is a demo, the anonymity set is small until more people use
  > it, and repaying from your own wallet would reveal you."

## Scene 8: Close (2:53 to 3:00)

- **Screen:** GitHub repo ka page.
- **English:**
  > "Code, tests and every devnet transaction are in the repo. Thanks for watching."

---

## Waqt ka hisaab

| Scene | Waqt | English alfaaz (taqreeban) |
|---|---|---|
| 1 Hook | 0:00 to 0:15 | 40 |
| 2 Problem | 0:15 to 0:35 | 52 |
| 3 How it works | 0:35 to 1:10 | 95 (78 without the optional line) |
| 4 Demo, flow | 1:10 to 1:45 | 65 |
| 5 Demo, observer | 1:45 to 2:20 | 75 |
| 6 Tests | 2:20 to 2:40 | 42 |
| 7 Limits | 2:40 to 2:53 | 30 |
| 8 Close | 2:53 to 3:00 | 13 |

Pehli recording mein `[optional]` line chhod dein; waqt bache to doosri mein daal lein.

## Sawal jo video ke baad pooche ja sakte hain

1. Relayer proof utha kar paisa apne account mein kyun nahi bhej sakta? (ctxHash = sha256(pool, recipient)
   proof ka public input hai; recipient badla to proof fail.)
2. Attestor ka signature program kaise padhta hai? (instructions sysvar se pichli instruction; woh Ed25519
   precompile honi chahiye aur offsets fixed, warna offset spoofing.)
3. Same note do baar kyun nahi nikal sakta? (nullifier hash ka PDA; doosri baar `init` fail: account
   already in use.)
4. Field element check kyun? (x aur x + r proof ke liye ek hi number hain lekin PDA seeds mein alag; check
   na ho to ek note do nullifiers se do baar kharch ho sakta.)
5. Auditor ko sab kaise dikhta hai, baaqi duniya ko kyun nahi? (notes fund ki viewing key pe encrypted;
   grant mein woh key auditor ki x25519 key pe encrypted hai.)
