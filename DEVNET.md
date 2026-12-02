# Devnet deployment and end-to-end run

Everything here is on Solana **devnet** (2 Dec 2026). Every signature below was read back with
`getSignatureStatuses`: all `finalized`, no error.

## Program

- Program ID: [`GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm`](https://explorer.solana.com/address/GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm?cluster=devnet)
- ProgramData: [`DRfT7sCr8di8d9FzSDSM9Cdn42JGix9zLppApeLbyX6w`](https://explorer.solana.com/address/DRfT7sCr8di8d9FzSDSM9Cdn42JGix9zLppApeLbyX6w?cluster=devnet)
- Upgrade authority: `C9bL9g4ktPxankL33SBP5viLFNgdDVSJMAM1G7dMb64y`, deployed in slot 528579256
- Deploy transaction: [`bZpKnEeE5QKZ1JaG98xKdR8MjEUXUwbndsMc3HGvmPP3kakD4FjN6zsoL4ojVkdxMJuk3w8wyEYTCtFAPLWLRqb`](https://explorer.solana.com/tx/bZpKnEeE5QKZ1JaG98xKdR8MjEUXUwbndsMc3HGvmPP3kakD4FjN6zsoL4ojVkdxMJuk3w8wyEYTCtFAPLWLRqb?cluster=devnet)
- Binary: 365,760 bytes. sha256 of the on-chain program (`solana program dump`) equals the local
  build: `ee90671afa80e8fd57dca718af2c449166c533f3f7ce3e2b60eb7f11403c24a6`.
- Cost: 0.944529775 SOL (0.942277475 rent of the program data account, the rest program account
  rent and write fees). Built with Anchor 1.1.2, solana-cli 3.0.13.

## End-to-end run (`scripts/devnet-e2e.ts`, pool id 1)

Each actor is its own fresh keypair, kept outside the repo, funded with 0.05 SOL, and signs and
pays for its own transactions. The test USDC mint is created by the script (6 decimals, the funder
wallet is the mint authority, no freeze authority).

Demo pool: committee of 3 with threshold 2, max LTV 6,000 bps (60%), fee 200 bps (2%), loan term
**60 seconds** (so the write-off can happen on devnet; a real pool would use e.g. 90 days), max
attestation age 1 hour. Loan 1: 1,000 USDC on 2,000 collateral, repaid. Loan 2: 500 USDC on 1,000
collateral, never repaid, written off after its due date on the cluster clock.

`V` = idle + outstanding (pool value), `S` = share supply, all in USDC / shares.

| # | Step | Signer | Result | Signature |
|---|---|---|---|---|
| 1 | fund actors | funder | 8 x 0.05 SOL | [`2PZrfU25RG3KHcjkV5k6EFLjqAcRfnu2MY4qGzvFmdif61UhfsX2iLDUfqe2ELUc1PSDhuKNk82R9witMoSxym3M`](https://explorer.solana.com/tx/2PZrfU25RG3KHcjkV5k6EFLjqAcRfnu2MY4qGzvFmdif61UhfsX2iLDUfqe2ELUc1PSDhuKNk82R9witMoSxym3M?cluster=devnet) |
| 2 | create test USDC mint | funder | 6 decimals, mint authority funder, no freeze authority | [`3KV5z63a2VvbWsfcxReZzixnrDrswdUcgnVaMZW5U2bzUubNdDq2jQyGh23wswjpKztD9QCm8XvmjT8knZaZxDjN`](https://explorer.solana.com/tx/3KV5z63a2VvbWsfcxReZzixnrDrswdUcgnVaMZW5U2bzUubNdDq2jQyGh23wswjpKztD9QCm8XvmjT8knZaZxDjN?cluster=devnet) |
| 3 | mint test USDC | funder | investor1 3,000, investor2 2,000, borrower 100 | [`5udc9q5cnaxyhvZ7FB3wEZRQw2ckmdiRB8YGp2GBnyet89visC4PNnR3NojF4cgk2u7d3RrH7gGn8GqnUukBpjtv`](https://explorer.solana.com/tx/5udc9q5cnaxyhvZ7FB3wEZRQw2ckmdiRB8YGp2GBnyet89visC4PNnR3NojF4cgk2u7d3RrH7gGn8GqnUukBpjtv?cluster=devnet) |
| 4 | IX-01 create_pool | admin | committee 3, threshold 2, LTV 6000 bps, fee 200 bps, term 60 s | [`Pj7jDMmxEHuVFrhruX4d263GaubDhd4U1cSmcHngzkLnb7L2gjzHvuTkcAWWp7tBCnAHMhNaGyyHctBcrAjtJWQ`](https://explorer.solana.com/tx/Pj7jDMmxEHuVFrhruX4d263GaubDhd4U1cSmcHngzkLnb7L2gjzHvuTkcAWWp7tBCnAHMhNaGyyHctBcrAjtJWQ?cluster=devnet) |
| 5 | IX-02 deposit | investor1 | 3000 USDC -> idle 3000, outstanding 0, V 3000, S 3000 | [`ag2dLJAhNDKL8gXGnWp2eDpA5afHCFrN2X2BYxg19w231xDx64ysxVx2Kv4aVvLx9DGxH9gWNkK3bYLt6iYdpx5`](https://explorer.solana.com/tx/ag2dLJAhNDKL8gXGnWp2eDpA5afHCFrN2X2BYxg19w231xDx64ysxVx2Kv4aVvLx9DGxH9gWNkK3bYLt6iYdpx5?cluster=devnet) |
| 6 | IX-02 deposit | investor2 | 2000 USDC -> idle 5000, outstanding 0, V 5000, S 5000 | [`4aWxEzkKaqXp8eQmh8wjL3KdraHPGyJRbKffEBW2HPrHjxWRoma7cLokKB1aRf1duwnoSQtiihtubLdwU9m5Lua1`](https://explorer.solana.com/tx/4aWxEzkKaqXp8eQmh8wjL3KdraHPGyJRbKffEBW2HPrHjxWRoma7cLokKB1aRf1duwnoSQtiihtubLdwU9m5Lua1?cluster=devnet) |
| 7 | IX-03 request_loan | borrower | loan 1: 1000 USDC, evidence 058d79317f1fbc51... | [`5wGY5eKY1BVbiAietdEaKKG96yQvqJaE1eaYyZky5KGvpVRXxbDgTFmstGSHXUbZnSgoT4aTJxu9ZHJyoURDCKhx`](https://explorer.solana.com/tx/5wGY5eKY1BVbiAietdEaKKG96yQvqJaE1eaYyZky5KGvpVRXxbDgTFmstGSHXUbZnSgoT4aTJxu9ZHJyoURDCKhx?cluster=devnet) |
| 8 | IX-03 request_loan | borrower | loan 2: 500 USDC, evidence 9d668402534d6f27... | [`2mVBZwJLAajWArFMDxVhxqWU52Ynk6zESJgUWwMdg4Zps1Y1GS5yT6bzepfofCKgzNFqqQCwA8ZSZnJyeG7qyVdj`](https://explorer.solana.com/tx/2mVBZwJLAajWArFMDxVhxqWU52Ynk6zESJgUWwMdg4Zps1Y1GS5yT6bzepfofCKgzNFqqQCwA8ZSZnJyeG7qyVdj?cluster=devnet) |
| 9 | IX-04 attest_collateral | attestor | loan 1: collateral 2000 USDC | [`22xb4joMys35tXFGp6oZdX3b43YYFQDxLd579afZhwSTcMz61QD8RM7HYxBQzpYWmYiae6mbyPeyKS3A8u6wuEA3`](https://explorer.solana.com/tx/22xb4joMys35tXFGp6oZdX3b43YYFQDxLd579afZhwSTcMz61QD8RM7HYxBQzpYWmYiae6mbyPeyKS3A8u6wuEA3?cluster=devnet) |
| 10 | IX-04 attest_collateral | attestor | loan 2: collateral 1000 USDC | [`37SSAcQAZG2o4uuS38KYnJBGmKCEYctehhDL9Hir1sa5TdrydPwXabL7DMXRxBLxPvFXQXRshNbt3sQHkFjMMpHd`](https://explorer.solana.com/tx/37SSAcQAZG2o4uuS38KYnJBGmKCEYctehhDL9Hir1sa5TdrydPwXabL7DMXRxBLxPvFXQXRshNbt3sQHkFjMMpHd?cluster=devnet) |
| 11 | IX-05 approve_loan | member1 | loan 1: 1/2 approvals | [`3DWADAvyS5g1b68JsB3xU78Y4cCAbDieZ53syVdDffGyoqvUy18wNDRu3Vwrdd75nfpVn56njbCkAtn5f6kB8wME`](https://explorer.solana.com/tx/3DWADAvyS5g1b68JsB3xU78Y4cCAbDieZ53syVdDffGyoqvUy18wNDRu3Vwrdd75nfpVn56njbCkAtn5f6kB8wME?cluster=devnet) |
| 12 | IX-05 approve_loan | member2 | loan 1: 2/2 approvals | [`2yaYWbxjAwCFnmWQnDiDiUjwubhnXT8DnnZiYSDGZGiUkRxY1M8JK5rDVPJrNuVTjztupqGuKuq5Au3sLZpc1Aau`](https://explorer.solana.com/tx/2yaYWbxjAwCFnmWQnDiDiUjwubhnXT8DnnZiYSDGZGiUkRxY1M8JK5rDVPJrNuVTjztupqGuKuq5Au3sLZpc1Aau?cluster=devnet) |
| 13 | IX-05 approve_loan | member2 | loan 2: 1/2 approvals | [`rDwcipT8HwFwRriSCQ3RA67Pr3Zv6CaFnXsbMDpJU3MLFty6vGwKEx7VX2SUR3oDYHPwiowY9CRs5vZWvNUMYzL`](https://explorer.solana.com/tx/rDwcipT8HwFwRriSCQ3RA67Pr3Zv6CaFnXsbMDpJU3MLFty6vGwKEx7VX2SUR3oDYHPwiowY9CRs5vZWvNUMYzL?cluster=devnet) |
| 14 | IX-05 approve_loan | member3 | loan 2: 2/2 approvals | [`gzwu5EwGhiC83XyA6JLcsehQFSpuooZDptAio1A4RCu7oQZiaVuZchJvzoqah9zrgCSmo2cK1CA4CRsnpqfexNc`](https://explorer.solana.com/tx/gzwu5EwGhiC83XyA6JLcsehQFSpuooZDptAio1A4RCu7oQZiaVuZchJvzoqah9zrgCSmo2cK1CA4CRsnpqfexNc?cluster=devnet) |
| 15 | IX-06 draw_loan | borrower | loan 1: fee 20, due_at 1796194293; idle 4000, outstanding 1000, V 5000, S 5000 | [`3aQJAo2iyNmR8FQjvS89wGwAmT9tkGHMBnQoghu6oEhCPSQXDda7yYGjqX2Zkkii38cLMyHcgAsHHWVadB8Rsv7G`](https://explorer.solana.com/tx/3aQJAo2iyNmR8FQjvS89wGwAmT9tkGHMBnQoghu6oEhCPSQXDda7yYGjqX2Zkkii38cLMyHcgAsHHWVadB8Rsv7G?cluster=devnet) |
| 16 | IX-06 draw_loan | borrower | loan 2: fee 10, due_at 1796194295; idle 3500, outstanding 1500, V 5000, S 5000 | [`5rzu3ctDmiMWV7AngHj9TTzwwVBZswv3aWtZGY3k4kZJgXtvegLQJXJLnHZ6Bi1MYcy3dVkDREaP7bUyWyXh3WgC`](https://explorer.solana.com/tx/5rzu3ctDmiMWV7AngHj9TTzwwVBZswv3aWtZGY3k4kZJgXtvegLQJXJLnHZ6Bi1MYcy3dVkDREaP7bUyWyXh3WgC?cluster=devnet) |
| 17 | IX-07 repay_loan | borrower | loan 1: amount + fee -> idle 4520, outstanding 500, V 5020, S 5000 | [`2bvDPj9m2HWaFfAUbQ5tP1XHK9T4e87RtxoMTrm2j2BY8hKDUPRcBbC3NNDECCFnqn1GxJQ481P1mY58zRhkpwT3`](https://explorer.solana.com/tx/2bvDPj9m2HWaFfAUbQ5tP1XHK9T4e87RtxoMTrm2j2BY8hKDUPRcBbC3NNDECCFnqn1GxJQ481P1mY58zRhkpwT3?cluster=devnet) |
| 18 | IX-08 withdraw | investor2 | 1000 shares -> paid 1004 USDC; idle 3516, outstanding 500, V 4016, S 4000 | [`55J3MTx852QJBYcFFFg6xKhgHzDFK6Hiw386hTwUVnTCNfc1kY5xAX5P74LYg4vCajy5knkdeTHeuD1arT4MSTQX`](https://explorer.solana.com/tx/55J3MTx852QJBYcFFFg6xKhgHzDFK6Hiw386hTwUVnTCNfc1kY5xAX5P74LYg4vCajy5knkdeTHeuD1arT4MSTQX?cluster=devnet) |
| 19 | IX-09 write_off_loan | admin | loan 2 past due: idle 3516, outstanding 0, V 3516, S 4000 | [`5kf8GqqZfKMyAK6QQ69SqEFhboPHfXJNb2LRDPFZNFLtJ6NgJrtJ7tS2B46qchUTW5by7JjPWCsyBVDpv57M6eaK`](https://explorer.solana.com/tx/5kf8GqqZfKMyAK6QQ69SqEFhboPHfXJNb2LRDPFZNFLtJ6NgJrtJ7tS2B46qchUTW5by7JjPWCsyBVDpv57M6eaK?cluster=devnet) |

What the numbers show:

- Steps 15 and 16: drawing moves USDC from idle to outstanding, V stays 5,000: the share price does
  not change on a draw.
- Step 17: the repayment brings back 1,000 + 20 fee, V goes 5,000 -> 5,020: the fee is the
  investors' income (1.004 USDC per share).
- Step 18: investor2 burns 1,000 shares and gets floor(1,000 * 5,020 / 5,000) = 1,004 USDC.
- Step 19: the write-off moves no USDC, it removes the 500 outstanding from V: 4,016 -> 3,516, so
  the share price drops to 0.879. investor2 left at 1.004 per share just before the write-off,
  which is known limitation 2 in the README (loss dodging before a write-off).

Final state: loan 1 `repaid`, loan 2 `writtenOff`; idle 3516, outstanding 0, V 3516, S 4000.

## Accounts

| Role | Address |
|---|---|
| funder | [`C9bL9g4ktPxankL33SBP5viLFNgdDVSJMAM1G7dMb64y`](https://explorer.solana.com/address/C9bL9g4ktPxankL33SBP5viLFNgdDVSJMAM1G7dMb64y?cluster=devnet) |
| admin | [`EEBCoSSrL5cdt4YR3KUStRUtcZ1wbQsPhYdiBGfH2PRN`](https://explorer.solana.com/address/EEBCoSSrL5cdt4YR3KUStRUtcZ1wbQsPhYdiBGfH2PRN?cluster=devnet) |
| attestor | [`CXoUGAMjHee8ub4bdGpU13VNZnRTrM4nxVp9AoCcY94K`](https://explorer.solana.com/address/CXoUGAMjHee8ub4bdGpU13VNZnRTrM4nxVp9AoCcY94K?cluster=devnet) |
| member1 | [`HNid4hLq7TYvx8GyNNSEeAFFUm6pxwMXKQj9KR9FdC6D`](https://explorer.solana.com/address/HNid4hLq7TYvx8GyNNSEeAFFUm6pxwMXKQj9KR9FdC6D?cluster=devnet) |
| member2 | [`HsaGbTdwCFzDxJbcswts2uodvA2Uv8SzV2gGhUzmrhFW`](https://explorer.solana.com/address/HsaGbTdwCFzDxJbcswts2uodvA2Uv8SzV2gGhUzmrhFW?cluster=devnet) |
| member3 | [`9iJEYWzhWUMCLEogAEZ26A2fwaUBtuFcTnx63tGrgPRq`](https://explorer.solana.com/address/9iJEYWzhWUMCLEogAEZ26A2fwaUBtuFcTnx63tGrgPRq?cluster=devnet) |
| borrower | [`EFGjrzwK1BZHoFs4muiA58eQgFxKvP8LVNyNXEUGjZ6D`](https://explorer.solana.com/address/EFGjrzwK1BZHoFs4muiA58eQgFxKvP8LVNyNXEUGjZ6D?cluster=devnet) |
| investor1 | [`3AV3Grj1hD4LiVu1vJoZ2D8up6uaGA3y9wSsgoCPtJbD`](https://explorer.solana.com/address/3AV3Grj1hD4LiVu1vJoZ2D8up6uaGA3y9wSsgoCPtJbD?cluster=devnet) |
| investor2 | [`6yyZZejr3LX1WJPuiMnSw8zWkYNZ8Yrv35nvDehg2P1F`](https://explorer.solana.com/address/6yyZZejr3LX1WJPuiMnSw8zWkYNZ8Yrv35nvDehg2P1F?cluster=devnet) |
| test USDC mint | [`45ivzAtCsRHxx8k6oZy1kSRtb96d1zGruuzGnZmZWdhb`](https://explorer.solana.com/address/45ivzAtCsRHxx8k6oZy1kSRtb96d1zGruuzGnZmZWdhb?cluster=devnet) |
| pool (PDA) | [`GbmvyMtRokhZuJEGFsF6E9LdDXzyZG55RXAqmZbCEcWc`](https://explorer.solana.com/address/GbmvyMtRokhZuJEGFsF6E9LdDXzyZG55RXAqmZbCEcWc?cluster=devnet) |
| share mint (PDA) | [`4RxiNeNQrhvtN4XTfe6WKra7DeZvoy8XQsnd6iCJq9HC`](https://explorer.solana.com/address/4RxiNeNQrhvtN4XTfe6WKra7DeZvoy8XQsnd6iCJq9HC?cluster=devnet) |
| vault (ATA of the pool) | [`9sbeD78N7fqbhENCtaYWbvekeXQRuHaosNXoMeDeryUi`](https://explorer.solana.com/address/9sbeD78N7fqbhENCtaYWbvekeXQRuHaosNXoMeDeryUi?cluster=devnet) |
| loan 1 (PDA) | [`Dz238vsJbpRHTEFiW9ENVYk4aCBVgmWvZdgRCtYyNh8C`](https://explorer.solana.com/address/Dz238vsJbpRHTEFiW9ENVYk4aCBVgmWvZdgRCtYyNh8C?cluster=devnet) |
| loan 2 (PDA) | [`EMsZLaSQdwdXVhdYqB7PpYWwy9jpZNjic8jEXXTA8ce3`](https://explorer.solana.com/address/EMsZLaSQdwdXVhdYqB7PpYWwy9jpZNjic8jEXXTA8ce3?cluster=devnet) |

## Step-by-step commands (`./acp`, pool id 2)

The same flow was run again one command at a time with `./acp` (scripts/acp.ts), the client used in
the video. Pool 2: [`4V8EcUueqecQ3NmtWkgHGNhqDSgDtLUWuMxXe8BVsvVn`](https://explorer.solana.com/address/4V8EcUueqecQ3NmtWkgHGNhqDSgDtLUWuMxXe8BVsvVn?cluster=devnet).
A write-off sent before the due date was refused by the program with `6031 NotYetDue`; after the
60 s term it went through. Final `./acp status`: loan 1 repaid, loan 2 writtenOff, V 3,516, S 4,000,
share price 0.879 USDC (same numbers as the scripted run).

## Run it again

```bash
anchor build                     # the script reads target/idl and target/types
npm install
POOL_ID=2 npm run devnet:e2e     # a new pool id for every run
```

Actor keypairs live in `~/.config/solana/acp-demo/` (created on the first run). The funder defaults to
`~/.config/solana/turbin3.json` (`FUNDER_KEYPAIR` overrides it). Actors that still hold 0.04 SOL or
more are not funded again.
