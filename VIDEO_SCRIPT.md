# Video script: Attested Credit Pool (3 minutes)

Aap apni awaaz mein record karenge. Har scene mein: **waqt**, **screen pe kya**, **Roman Urdu note**
(sirf aap ke liye) aur **English line** (yehi bolni hai). English lines kul taqreeban 400 alfaaz hain,
150 alfaaz per minute ki raftaar se 3 minute. Aahista bolein; agar waqt barhe to `[optional]` wali
lines chhod dein.

## Recording se pehle (camera band)

Naya pool 3 tayyar karein taake camera pe sirf dilchasp hissa aaye:

```bash
cd assignments/capstone-build
./acp setup --pool 3
./acp create-pool --term 60
./acp deposit --who investor1 --amount 3000
./acp deposit --who investor2 --amount 2000
./acp request --nonce 1 --amount 1000 && ./acp attest --nonce 1 --collateral 2000
./acp request --nonce 2 --amount 500  && ./acp attest --nonce 2 --collateral 1000
./acp approve --nonce 1 --who member1
./acp approve --nonce 2 --who member2 && ./acp approve --nonce 2 --who member3
clear
```

- Loan 1 ki **sirf ek** approval pehle se hai; doosri camera pe hogi.
- Terminal: light theme, font 18 ya bara, window full screen, `clear` karke shuru.
- Browser tabs pehle se khule hon: `docs/architecture.png`, DEVNET.md (GitHub pe), ek explorer link.
- Har command pehle se ek text file mein likh lein aur copy-paste karein; typing pe waqt zaya na ho.
- Recording ke baad: YouTube pe upload, captions **on**, upload deadline se kai ghante pehle (auto-captions
  mein waqt lagta hai).

---

## Scene 1: Hook (0:00 to 0:15)

- **Screen:** README ka title aur pehla paragraph, ya architecture diagram.
- **Note:** Seedha masla. Apna naam aur Turbin3 ek line mein.
- **English:**
  > "Hi, I'm Abdullah from the Turbin3 Builders Cohort. This is Attested Credit Pool: a USDC lending pool
  > on Solana where a loan cannot pay out until its collateral is attested, a credit committee has
  > approved it, and the program itself has checked the loan-to-value limit."

## Scene 2: The problem (0:15 to 0:35)

- **Screen:** README, section "The problem".
- **Note:** Kis ka dard: fund ka risk officer aur investor. Aaj sab spreadsheet aur PDF mein hai.
- **English:**
  > "In private credit, a fund pays out a loan after a valuer checks the collateral and a committee signs
  > off. Today that trail lives in spreadsheets, emails and PDFs. Investors and auditors see it months
  > later, in a report, and they simply have to trust that the fund followed its own rules."

## Scene 3: How it works (0:35 to 1:00)

- **Screen:** `docs/architecture.png`. Cursor se baayen se daayen: actors, program, accounts; phir neeche
  status chain.
- **Note:** Paanch actors, ek program, har loan ka apna PDA. Status chain pe ungli rakh ke chalein.
- **English:**
  > "Each actor signs with their own wallet. The borrower requests a loan with the hash of the collateral
  > documents. The attestor, a custodian or valuer, records the collateral value against that same hash.
  > Committee members approve until the threshold is met. Only then can the borrower draw, and the program
  > checks the approvals, the LTV, the age of the attestation and the pool's idle USDC. [optional: Every loan
  > and every evidence hash has its own PDA, so a document hash can be used only once per pool.]"

## Scene 4: Demo, part 1 (1:00 to 1:40)

- **Screen:** Terminal. Commands ek ek karke:
  ```bash
  ./acp status
  ./acp approve --nonce 1 --who member2
  ./acp draw --nonce 1
  ./acp draw --nonce 2
  ./acp write-off --nonce 2
  ```
- **Note:** `status` mein V 5,000 aur price 1 dikhayein. Draw ke baad V wahi rehta hai. Phir write-off
  foran: laal rang mein **6031 NotYetDue** aayega. Ye refusal demo ka sab se acha lamha hai, us pe ruk
  kar bolein.
- **English:**
  > "This is devnet. The pool holds five thousand USDC from two investors, share price one. The second
  > committee member approves loan one, two of two, and the borrower draws. The pool value stays the same:
  > the USDC moved from idle to lent out. Loan two is drawn too, with a sixty-second term for this demo.
  > If the admin tries to write it off now, the program refuses: not yet due."

## Scene 5: Demo, part 2 (1:40 to 2:15)

- **Screen:**
  ```bash
  ./acp repay --nonce 1
  ./acp withdraw --who investor2 --shares 1000
  ./acp write-off --nonce 2 --wait
  ./acp status
  ```
- **Note:** Repay ke baad price 1.004. Withdraw mein 1,004 USDC milte hain. `--wait` countdown dikhata
  hai; agar lamba ho to edit mein kaat dein. Aakhri `status` mein loan 1 hara (repaid), loan 2 laal
  (writtenOff), price 0.879.
- **English:**
  > "The borrower repays one thousand plus a twenty USDC fee. That fee is the investors' income: the share
  > price goes up. Investor two burns a thousand shares and receives one thousand and four USDC. Once the
  > due date passes on the cluster clock, the write-off goes through. No USDC moves; the pool value drops
  > by the lost principal, so the share price falls. [optional: Every one of these transactions is linked
  > in DEVNET.md.]"

## Scene 6: Tests and security (2:15 to 2:35)

- **Screen:** README, "Tests" table; ya terminal mein pehle se chala hua `cargo test` ka result.
- **Note:** Spec pehle, tests pehle, code baad mein. Numbers bilkul yehi bolein: 81 aur 29.
- **English:**
  > "I wrote the spec first: eighty requirements, each with must-succeed and must-fail cases, and the
  > tests before the code. Eighty-one spec tests and twenty-nine adversarial tests pass: accounts from
  > another pool, swapped vaults, forged accounts, overflow. A fresh reviewer checked the program against
  > the spec before devnet."

## Scene 7: Limitations and roadmap (2:35 to 2:52)

- **Screen:** README, "Known limitations" ka pehla point, phir "Roadmap".
- **Note:** Khud kamzori batana aitbaar banata hai. Sirf ek misaal, phir privacy wala roadmap.
- **English:**
  > "It has known limits, and I list them. For example, a deposit just before a repayment captures most
  > of the fee; a test proves it. Version two accrues the fee over time, and adds the privacy layer:
  > the attestation checked inside a zero-knowledge proof, so amounts and borrowers stay private."

## Scene 8: Close (2:52 to 3:00)

- **Screen:** GitHub repo ka page (README upar).
- **Note:** Muskurayein, link ki taraf ishara.
- **English:**
  > "The code, the tests and every devnet transaction are in the repo. Thanks for watching."

---

## Waqt ka hisaab

| Scene | Waqt | English alfaaz (taqreeban) |
|---|---|---|
| 1 Hook | 0:00 to 0:15 | 45 |
| 2 Problem | 0:15 to 0:35 | 52 |
| 3 How it works | 0:35 to 1:00 | 86 (66 without the optional line) |
| 4 Demo 1 | 1:00 to 1:40 | 70 |
| 5 Demo 2 | 1:40 to 2:15 | 72 (63 without the optional line) |
| 6 Tests | 2:15 to 2:35 | 47 |
| 7 Limits, roadmap | 2:35 to 2:52 | 50 |
| 8 Close | 2:52 to 3:00 | 15 |

Kul 437 alfaaz (dono optional lines ke baghair 408): 150 alfaaz per minute pe 2:55 se 2:45, aur demo
commands ke beech ke waqfe alag. Is liye pehli recording mein dono `[optional]` lines chhod dein; waqt
bache to doosri recording mein daal lein. Countdown (`--wait`) ka intezar edit mein kaatna hai.

## Sawal jo video ke baad pooche ja sakte hain

1. Write-off pe koi USDC kyun nahi hilta, phir bhi share price kyun girti hai?
2. Program vault ka balance kyun nahi, `idle_usdc` kyun ginta hai? (donation se price nahi hilni chahiye)
3. Attestor jhoot bole to kya hota hai? (trust assumption; v2 mein proof)
4. Ek hi document hash do loans pe kyun nahi lag sakta? (evidence PDA ka address)
