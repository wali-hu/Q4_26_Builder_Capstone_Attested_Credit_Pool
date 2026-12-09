# Demo Day: run of show (Private Credit Pool)

Under 5 minutes: 5 slides plus a live demo in the web page on devnet. Slides: the "Private Credit Pool: Demo
Day deck" artifact (speaker notes have the English lines). Har hissa: **waqt**, **screen**, **Roman Urdu
note** (sirf aap ke liye) aur **English line** (yehi bolni hai). Target 4:45, 15 seconds ki gunjaish.

| Waqt | Hissa |
|---|---|
| 0:00 to 0:20 | Slide 1, title |
| 0:20 to 0:55 | Slide 2, problem |
| 0:55 to 1:45 | Slide 3, how it works |
| 1:45 to 3:45 | Live demo in the browser |
| 3:45 to 4:10 | Slide 4, live on devnet (numbers and the devnet test screenshot) |
| 4:10 to 4:45 | Slide 5, limits, next, ask |

## Ek din pehle

1. Poora demo ek dafa record karein (OBS, screen + aap ki awaaz). Live demo toot jaye to yehi chalayen. Brief
   recording ki ijazat deta hai.
2. `npm run test:devnet -- --pool 2` ki terminal recording bhi bana lein (brief: "show devnet tests passing").
   Screenshot slide 4 par pehle se hai.
3. Relayer ka SOL: 0.05 se kam ho to faucet se 1 SOL daal dein (har draw takreeban 0.002 SOL rent leta hai).
4. Dedicated RPC (Helius devnet key) tayyar rakhein: public RPC 429 deta hai aur pool load dheema ho jata hai.

## Demo se 15 minute pehle

```bash
cd ~/turbin3-q4-2026/assignments/capstone-build
solana balance $(solana-keygen pubkey ~/.config/solana/acp-demo/v2/relayer.json) -u devnet   # 0.05 se upar
RPC_URL=<helius devnet url> npm run demo                                                        # relayer bhi dedicated RPC se
```

- Browser: `http://127.0.0.1:8080/web/v2/`. Advanced kholein, RPC field mein wahi Helius URL, Enter. (Link mein
  `?rpc=` na daalein: page phir ek warning dikhata hai, jo demo mein achhi nahi lagti.)
- "Demo pools" se **pool 2** chunein, Load pool. Pehle se load kar lein, kyunki pehla load poori history padhta hai.
- Phantom: unlocked, **devnet**, USDC aur SOL dono (aap ke paas 10 USDC, 5.58 SOL tha). Connect wallet.
- Dark theme, browser zoom 110 se 125%, sirf ek tab aur explorer ka ek tab.
- Draw aur withdraw par browser ek payout key ki JSON file download karta hai. Usay screen par mat kholiye.

## Live demo (2:00)

### 1. Invest (0:00 to 0:25)

- **Screen:** Invest tab. Amount 5, Deposit, Phantom par sign.
- **Note:** "waiting for wallet signature", phir "confirmed" aur link aata hai. Naya note card banta hai.
- **English:**
  > "I'm an investor. I deposit 5 USDC with my wallet. The chain sees my wallet and the amount, but the note I
  > get back, my claim on the pool, stays in this browser."

### 2. Private withdraw (0:25 to 0:55)

- **Screen:** "note-1-change" card chunein, shares 5, Prove and withdraw, dialog mein OK.
- **Note:** Proof browser mein banta hai (chand second). Dialog fresh address aur fee dikhata hai. Phir
  "withdrew" aur link.
- **English:**
  > "Now I withdraw part of an older note. The proof is made right here in the browser, the fund's relayer
  > sends it, and the USDC goes to a fresh address. The chain sees a nullifier, not which deposit this was."

### 3. Private loan (0:55 to 1:35)

- **Screen:** Borrow tab. "Get demo KYC credential", collateral 100, "Get demo attestation", Loan 50, Rate 900,
  Prove and draw.
- **Note:** Dono box bhar jate hain. Hint kehta hai "Up to 60% of the attested collateral", is liye 100 par 50
  theek hai. Har attestation ek hi dafa chalti hai: dobara draw ke liye "Get demo attestation" phir dabayen.
- **English:**
  > "Now a business borrows, with no wallet at all. In a real fund, the KYC credential comes from the fund and
  > the collateral attestation from a custodian; here a local demo issuer stands in for both. The browser
  > proves the business is on the KYC list and that 50 is within 60 percent of the attested 100, without
  > revealing which business it is. The relayer signs, and the loan lands at a fresh address."

### 4. What anyone sees (1:35 to 2:00)

- **Screen:** Observe tab, "loan drawn 50 USDC" wali row, phir uska tx link explorer mein.
- **Note:** Explorer mein dikhayen: ek hi signer, relayer `Gpngrfe3...`; 4 instructions (compute budget,
  payout token account, Ed25519, `draw_loan`). Borrower ka wallet kahin nahi.
- **English:**
  > "This is what anyone watching the chain sees: a loan of 50 USDC and an encrypted note for the auditor. The
  > borrower, the collateral and the rate are hidden. On the explorer there is one signer, the fund's relayer,
  > and the Ed25519 check of the attestation sits in the same transaction."

Phir slide 4 par wapas jayen.

## Agar kuch toot jaye

| Masla | Kya karein |
|---|---|
| Pool load bohot dheema, ya "rate limiting (HTTP 429)" | Advanced mein dedicated RPC; warna recording chalayen |
| Phantom popup nahi khula | Wallet extension icon par click; ya deposit chhod kar withdraw aur draw dikhayen (in mein wallet nahi chahiye) |
| "the relayer refused: ... too little SOL" | Relayer ka SOL khatam: recording chalayen, baad mein faucet |
| Draw par "AccountAlreadyInUse" (attestation pehle use ho chuki) | Nayi attestation: "Get demo attestation" phir dabayen |
| Koi bhi aur error | "Devnet is having a moment; here is the same flow recorded" aur recording |

## Sawal jo pooche ja sakte hain (chhote jawab, sach)

- **"Can the fund steal?"** "It can't redirect a loan: the proof binds the payout address and the fee. But the
  fund picks the KYC list and the attestor, so investors trust the fund the way they do today, and the auditor
  with the viewing key is the check."
- **"What if the attestor lies about the collateral?"** "Then the loan is over-collateralized only on paper. The
  program enforces the rule against the signed value; the attestor's honesty is off-chain, like a valuer today.
  The admin can rotate the attestor key, and each attestation is single use and expires."
- **"How private is it really?"** "Who borrowed, the collateral and the rate are hidden. Deposits are public,
  and with few notes, amounts and timing can link a withdrawal to its deposit. Privacy grows with use."
- **"Why Solana?"** "The Groth16 check runs on chain with the alt_bn128 syscalls, and the Ed25519 precompile
  checks the attestation in the same transaction. A whole private loan is one transaction of 1,146 bytes,
  about 150,000 compute units."
- **"Is the trusted setup safe?"** "Not for production: it is a demo setup with one contribution and a beacon. A
  real pool needs a multi-party ceremony; it is first on the roadmap."
- **"How do you know it works?"** "81 spec requirements, tests written first; 64 program and 13 circuit tests;
  14 checks against the deployed program on devnet, 7 of them attacks it must refuse."
- **"Is this Phantom?"** "No. I am the implementing engineer of Phantom Protocol, whose original idea is
  Hamza's. This project reuses no Phantom code."
