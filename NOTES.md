# Capstone build: verified facts and surprises

For the tutor chat (`study/`, `skills/solana-builder/`). Only facts checked against crate source, a test run or a
live cluster go here, each with how it was checked.

## 1 Dec 2026 (scaffold and failing run)

- **litesvm-token 0.10.0 cannot create a Token-2022 mint by default.** `CreateMint::token_program_id(...)` exists,
  but without the crate feature `token-2022` the crate uses `spl_token_interface`, whose
  `initialize_mint2` calls `check_program_account` and returns `IncorrectProgramId` for any program id other than
  classic Token (source: `litesvm-token-0.10.0/src/lib.rs` lines 25 to 30, `create_mint.rs` send(),
  `spl-token-interface` `check_program_account`). Workaround used in the tests: write an 82-byte base mint
  (COption tag u32 + key, supply u64, decimals u8, is_initialized u8, COption freeze) owned by Token-2022 straight
  into the bank with `svm.set_account` (needs the `solana-account` dev-dependency, pinned 3.4.0).
- An Anchor 1.1.2 program with stub handlers (`todo!()`) still gives a full IDL and a client API
  (`instruction::*`, `accounts::*`); the panic shows in LiteSVM as `InstructionError(0, ProgramFailedToComplete)`
  with the log `not yet implemented: ...`.
- Every module exporting a function named `handler`, re-exported with `pub use instructions::*`, gives the
  warning "ambiguous glob re-exports" (anchor build log, 1 Dec).
- Build times on this WSL: first `anchor build` 6 min 25 s (includes compiling the tests for the IDL step);
  `cargo test --test spec` with 81 tests, 4 threads: 5 min 13 s (mostly compiling the test binary again in the
  test profile), tests themselves 31 s.

## 2 Dec 2026 (BUILD)

- **Anchor 1.1.2 deserializes every non-init account before running any constraint.** Generated
  `try_accounts` = (1) deserialize all non-init fields in order, (2) all `init` / `init_if_needed` fields,
  (3) duplicate-mutable-account checks, (4) the other constraints in field order (source:
  `anchor-syn-1.1.2/src/codegen/accounts/try_accounts.rs`, `generate` and `generate_constraints`).
  Consequence: an `address = pool.usdc_mint @ WrongMint` constraint cannot beat a missing typed account. With a
  typed vault, a fake mint (whose ATA(pool, fake) never exists) fails with 3012 AccountNotInitialized, not
  6011. Fix used: vault and the withdraw share account are `UncheckedAccount`, the vault pinned by
  `address = get_associated_token_address(&pool.key(), &pool.usdc_mint)`, the share account checked in the
  handler (owner program, mint, owner). Checked by the spec tests (req_49 and the fuzz's fake-mint cases).
- Inside one field the order is: seeds, associated_token, mut, dup, signer, has_one, raw constraint, owner,
  rent_exempt, executable, close, then address / token / mint (source: same crate, `constraints.rs`
  `linearize`). So seeds run before has_one (the F5 finding, now read in source).
- A second `init` on an existing PDA gives System `Custom(0)` (AccountAlreadyInUse): confirmed by req_09 and
  req_61 passing.
- `anchor build --no-idl` after a small change: 4 to 10 s; `cargo test --test spec` (81 tests): about 35 s
  incremental, tests themselves 17 to 30 s.

## 2 Dec 2026 (fuzz harness steering, approved)

- A random-sequence fuzz with a "must reach every action" check can fail for reasons that have nothing to do with the
  program: here loans need attest -> 2 approvals -> draw within 30 days and a write-off needs 90 days, while actions
  picked one of the 6 newest loans (mostly still Requested). Error-code histograms of the failing runs showed only
  correct refusals. Fix: steer half of the loan choices to loans where the action can succeed and make time jumps
  match the flow; keep half purely random and leave the rule checks untouched (decision F10 in docs/SPEC.md).
- Seed caveat: the harness uses `Rng(seed | 1)`, so seeds 2 and 3 (any even seed and the next odd one) run the same
  sequence.
- Coverage is still probabilistic: default seed + 13 of 14 other seeds pass at 400 steps; seed 12345 never reaches
  a write-off (a defaulting loan is repaid by the random half before a 91-day warp comes). No rule broke on any seed.

## 2 to 3 Dec 2026 (v2 private pool: verified before the spec)

Spike program `programs/zk_probe` (never deployed) + `zk/probe/probe.circom` (6 public inputs). Test:
`cargo test -p zk-probe --test probe -- --nocapture --test-threads=1` (4 passed). Removed before the merge; kept in commit `4f46177`.

- **groth16-solana 0.3.1** builds inside an Anchor 1.1.2 program. On-chain it calls the alt_bn128 syscalls through
  `pinocchio 0.10`; off-chain it uses `solana-bn254 3` (crate `Cargo.toml`). `Groth16Verifier::verify()` refuses a
  public input >= the BN254 scalar modulus; `verify_unchecked()` does not (`src/groth16.rs` 250 to 262).
  Proof A must be negated by the client (the pairing check is `e(-A,B) e(L,gamma) e(C,delta) e(alpha,beta) = 1`).
  G2 bytes are `x.c1 || x.c0 || y.c1 || y.c0`, big-endian (`src/vk/circom.rs`).
- **Measured in LiteSVM:** one verify with 6 public inputs = 101,269 CU for the whole tx. The crate's README claims
  91,448 (4 inputs) and 108,762 (8 inputs) measured with mollusk, so the number fits.
- **Devnet features** (`solana feature status -u devnet --display-all`): alt_bn128 syscalls epoch 546, alt_bn128
  compression 716, SIMD-0129 error codes 714, Poseidon syscall 719, SIMD-0222 bn128 mul fix 920, Ed25519 precompile
  253, SIMD-0152 strict Ed25519 791.
- **LiteSVM 0.10.0:** `LiteSVM::new()` uses `FeatureSet::all_enabled()`, so alt_bn128 and Poseidon work. The
  Ed25519 precompile is loaded only with the cargo feature `precompiles` (not default). With it, a bad signature
  fails the tx at the precompile instruction: `InstructionError(0, Custom(2))`.
- **Poseidon parity:** `solana-poseidon` off-chain uses `Poseidon::new_circom`; on-chain `sol_poseidon`
  (`Bn254X5`, big-endian) gives `H(1,2) = 0x115cc0f5e7d690413df64c6b9662e9cf2a3617f2743245519e19607a4417189a`,
  same as circomlibjs 0.1.7, and the same Merkle roots after 3 inserts. `PoseidonHash::to_bytes` is deprecated in
  3.1.14 (from 4.0 the `agave-unstable-api` feature is required).
- **Stack limit surprise:** an Anchor `Account<Tree>` holding 2.2 KB of arrays does not build: "Stack offset of 4560
  exceeded max offset of 4096" in `Account::try_from`. Fix: `#[account(zero_copy)]` + `AccountLoader`. Anchor 1.1.2
  zero-copy needs `bytemuck` as a direct dependency (`derive`, `min_const_generics`), else "could not find bytemuck".
- **Merkle insert:** depth 20, 30-root ring, zero-copy: 24,465 CU per insert (20 Poseidon syscalls). Init with 20
  zero hashes + create account: 27,206 CU.
- **Ed25519 introspection** (instructions sysvar, check the instruction right before): 1,877 CU for the whole tx.
  Anchor 1.1.2 does not re-export `load_instruction_at_checked`; use `solana-instructions-sysvar = "=3.0.1"`.
- **Tx size:** a legacy draw (compute budget + Ed25519 with 80-byte message + draw with 256-byte proof, 10 accounts)
  is 1,040 bytes; adding a 190-byte encrypted note makes it 1,234, 2 bytes over 1,232.
- **Powers of Tau:** the Hermez files linked in the snarkjs 0.7.6 README no longer download (Google bucket and
  `hermez.s3` return AccessDenied XML; a 263 to 395 byte "ptau" is an error page, so always hash before use).
  Used PSE Perpetual Powers of Tau `ppot_0080_14.ptau` (contribution 0080 + Ethereum randao beacon), sha256
  `3ca1149e...83db`. `snarkjs powersoftau verify` on it did not finish in 15 min here and was
  stopped (it competes with builds for the ~2 GB RAM). Phase-2 `groth16 setup` with it took 2 s for a
  247-constraint circuit.
- **ptau lineage (3 Dec):** PSE publishes Blake2b hashes only for the raw `challenge` / `response` files, not for the
  prepared `ppot_0080_NN.ptau` files (searched README, `pot28_0080/index.html`, `0080_carter_response/README.md`).
  The S3 ETag is `cdebbf9f...-3` (multipart, so not an MD5); `Content-Length` 18,967,698 = local size.
  Cheap check instead: `node zk/scripts/ptau-lineage.mjs zk/ptau/ppot_0080_14.ptau` reads the contribution section
  (62 records) with snarkjs' own reader. Record #60 `nextChallenge` = `d9ec6fad...d0afa2e8` (published challenge
  0080), #61 `carter-feldman` `responseHash` = `28af03a3...8d04edb1` (published response 0080), its `nextChallenge`
  = `4bf672f3...d3954174` (published new_challenge), #62 is a beacon (type 1) with hash `af941599...feeded` (the
  announced randao_reveal of slot 7,325,000) and iterationsExp 31 (README: 31 iterations). Limit: these records
  are what the file claims; only the full verify checks that the points match them.
- snarkjs 0.7.6 `package.json` "exports" blocks `snarkjs/src/...` imports; a relative path into node_modules works.
- **npm on this WSL:** one `npm install` failed with `ERR_SSL_CIPHER_OPERATION_FAILED` and one cargo download with
  "Could not resolve host"; both worked on retry (network flakes, not config).

## 3 Dec 2026 (v2 circuits and demo trusted setup)

- circom 2.2.3 default build (no `--O2`): draw = 3,474 non-linear + 3,735 linear constraints, 6 public, 25 private
  inputs, 7,222 wires; withdraw = 6,282 + 6,802, 5 public, 45 private, 13,108 wires. Both fit ptau 2^14 (16,384).
- Phase 2 (`node zk/scripts/setup.mjs <c>`): `zKey.newZKey` from ppot_0080_14, one contribution with 64 bytes of
  `crypto.randomBytes` (not stored), then `zKey.beacon` with `sha256("ACPV2 beacon <c> 2026-12-03")`, 2^10
  iterations. `zKey.verifyFromR1cs` returned true for both final zkeys.
  - draw: contribution hash `f2c44f65...f06ec19d`, beacon hash `2f2e93b9...fc66b188`, zkey sha256 `7be001d3...5234f127`.
  - withdraw: contribution `5342979d...a6a1419a`, beacon `768366b3...5290f90a`, zkey sha256 `a24fa905...76463585`.
  - Intermediate zkeys are deleted by the script; only `zk/keys/<c>_final.zkey`, `<c>.wasm`, `<c>_vk.json` are kept.
- Program zero values `src/zeros.rs` (from `zk/scripts/zeros.mjs`) are byte-equal to the probe fixture's zeros,
  which the probe had already matched against the on-chain Poseidon syscall.
- Harness fix (stricter, not weaker): `fails()` in `zk/test/helpers.mjs` counted a missing `.wasm` (ENOENT) as "the
  circuit rejected the input", so 3 circuit tests passed before any circuit existed. It now rethrows I/O errors.

## 3 Dec 2026 (devnet deploy: SBPF versions)

- Devnet runs Agave **4.5.0-rc.1** (`getVersion`); local solana-cli is 3.0.13.
- Feature accounts read on devnet (ids from `agave-feature-set` 4.5.0-rc.1 source):
  - `disable_sbpf_v0_v1_v2_deployment` (SIMD-0500) `B8JJXCy5amZyWG9r7EnUYLwzXSXTxG7GZ1qZ1qggo83g`: active since
    slot 528,768,000. New deploys of SBPF v0, v1 and v2 are refused; programs already deployed keep running
    (v1 `GUJq...` was deployed at slot 528,579,256, before it).
  - `enable_sbpf_v3_deployment_and_execution` `5cC3foj77CWun58pC51ebHFUWavHWKarWyR5UUik7dnC`: active since slot
    461,808,000.
- The loader log for a v0 and for a v2 build was the same: "Detected sbpf_version required by the executable which
  are not enabled". So devnet takes only SBPF v3 now.
- `cargo build-sbf --tools-version v1.54 --arch v3` builds e_flags 3 (373,040 bytes; the v2 build is 402,120, v0
  434,872).
- The v3 feature was re-keyed: in `agave-feature-set` 3.1.14 (used by solana-cli 3.0.x and LiteSVM 0.10) it is
  `BUwGLeF3Lxyfv1J1wY8biFHBB2hrk2QhbNftQf3VV3cC`, on devnet 4.5 it is `5cC3...`. Effects seen:
  - `solana program deploy` (3.0.13) refuses the v3 file ("sbpf_version ... not enabled"; with
    `--skip-feature-verify`: "Failed to parse ELF file: invalid file header"), before uploading anything.
  - LiteSVM 0.10 (`solana-sbpf` 0.13.1) refuses to load it: `add_program` -> `InvalidAccountData`.
  - Workaround for deploy: `scripts/v2/deploy-loader.ts` sends the loader-v3 instructions itself, so only the cluster
    checks the ELF. The public devnet RPC answers 429 on bursts; the script writes in batches of 8 and resumes
    (`BUFFER=<pubkey>`), writing only chunks that differ.
  - Tests: the LiteSVM suite runs on the SBPF v2 build of the same source (`target/deploy`); the v3 build for devnet
    goes to `target/deploy-v3`. The devnet e2e run is what exercises the v3 binary.
- Devnet rent (`solana -u d rent`): 373,085 bytes (program data: 45 + ELF) = 0.961023475 SOL, 373,077 bytes
  (buffer: 37 + ELF) = 0.961002875 SOL, i.e. about 2,575 lamports per byte. The buffer's
  lamports go back to the payer at DeployWithMaxDataLen, so the deploy costs about 0.96 SOL plus fees.

## 6 Dec 2026 (devnet upgrade, compute units, relayer keep-alive)

- Loader-v3 `Upgrade` (tag 3) to a 552-byte larger ELF succeeded on devnet without `ExtendProgram`: tx
  `6bmtQW29a23RW8QABmkdCDDi1RP6SubAT9gVc7XqDmK2PCcoXBLddkiuHh6SRRELWpeHGacPa39CeEVTwft2F7c`, slot 529,973,064.
  Afterwards the program data held the new 373,592-byte ELF and its sha256 equals the local build
  (`697c9e9f...ee13c1c`). Cost 0.0033064 SOL. Seen on devnet (Agave 4.5.0-rc.1) only; not checked elsewhere.
- Measured CU on devnet (`getTransaction`), upgraded binary, pool 2: deposit 41,298 (whole tx = our program);
  draw 150,225 whole tx, of which our program 135,057 and the idempotent ATA instruction 15,018. On 3 Dec the
  first binary used 32,290 (deposit) and 126,207 (whole draw tx, without the ATA instruction). The draw code did
  not change between the two binaries; the cause of the difference is NOT established.
- Simulated valid draw on the same binary: 129,207 CU (pool 1) and 135,207 CU (pool 2).
- Node `http` server: default `keepAliveTimeout` is 5 s. A client that reuses a keep-alive socket after a longer
  pause (here a ~5 s Groth16 proof between `/info` and `/withdraw`) can hit ECONNRESET. Seen in 2 of 3 web-check
  runs; with `keepAliveTimeout = 65_000` and `headersTimeout = 66_000`, 3 of 3 runs passed.
- Playwright's Chromium 1140 on this WSL (Ubuntu noble) needs `libnss3`, `libnspr4` and `libasound.so.2`.
  Without sudo, `apt-get download libasound2t64=1.2.11-1build2` + `dpkg-deb -x` + `LD_LIBRARY_PATH` is enough
  for `--headless=new`. (The noble-updates build 1.2.11-1ubuntu0.5 gave 404 from a stale apt index.)
- web/v2/index.html: `run()` awaits the action, whose last step logs the success line, and only then
  `refresh()`. So the success line shows before `evs` and `pool` are fresh; a script (or a fast user) must wait
  for the new transaction in the events table before the next action.

## 8 Dec 2026 (web page v2.1, SPEC-v2 section 10)

- `solana-test-validator` keeps 10,000 shreds by default (`--limit-ledger-size`) and drops old transactions. The
  page rebuilds the note tree from every pool transaction, so on a long local run it refused a withdraw ("events
  show 63 notes, the tree holds 63" with early leaves missing). Local runs use `--limit-ledger-size 50000000`.
  The same holds for any RPC without full history: the page then refuses (safe), it does not prove wrong.
- web3.js 1.98.4 `Connection`: derives the websocket from the RPC port + 1; retries HTTP 429 itself unless
  `disableRetryOnRateLimit: true`, which makes the call throw "429 Too Many Requests: <body>". The page sets it
  and retries in `rpcRetry` (1 s doubling to 8 s, 45 s per call), then one readable error.
- `new Connection("h")` throws ("Endpoint URL must start with `http:` or `https:`"). The page applies the RPC
  field only on `change` and only for a complete http(s) URL; a bad `?rpc=` or saved value falls back to devnet.
- `zk.le64` (zk/client/core.mjs) keeps the low 64 bits silently: `le64(2^64 + 1)` gives `1`. `parseUsdc` now
  refuses anything above u64 before it reaches an instruction.
- `innerText` of a `display:none` element is its `textContent` (table cells are not separated by tabs). The
  observer panel is hidden by clipping plus `inert`, so it stays rendered and reads as a table.
- ui-spec REQ-180 e regex quirk: two theme blocks directly after each other are not both seen (the first match
  consumes the `}` the second needs). The page puts `html { color-scheme }` between them. The test is unchanged.
- Relayer `send` (scripts/v2/lib.ts): the signature is known before sending, so a lost answer gives "status
  unknown, check <sig>" and nothing is sent again; only the blockhash read is retried (REQ-188).

## 8 Dec 2026 (demo readiness and loan notes, SPEC-v2 sections 11 and 12)

- A top-level `const` used before its line throws (temporal dead zone): the page called `msg(...)` for the
  `?rpc` warning above `const msg = ...`, so any link with a non-local, non-devnet `?rpc` stopped the whole page
  script (no pool load, no buttons). Found by the adversarial probe (L8); the warning block now sits after the
  helpers. The probe also clears its exception list per case, which hid it before.
- e2e draws loan "sme-2" without posting its note on purpose (`scripts/v2/e2e.ts:129`), so that the auditor
  flags it. A check "every LoanDrawn has a note" therefore fails on every e2e pool, devnet pool 2 included.
  `devnet-check` instead compares each loan's `note_posted` with its LoanNotePosted events and lists loans
  without a note on an INFO line.
- `post_loan_note` refuses a second note (`NotePosted`, REQ-133) and only the pool's relayer may call it, so a
  relayer can safely retry it. The relayer journals the reviewed note before the draw (REQ-194).
- A relayer that runs out of SOL fails with the system program's custom error 1 ("Transfer: insufficient
  lamports ..."), which `explain()` printed as "refused: 1". It now says "an account that pays fees or rent has too little SOL".
  Each draw creates a payout token account (about 0.002 SOL of rent), so many local test draws drain the
  relayer key; `solana airdrop` on the local validator refills it.
- Node `http.Server.close()` emits "close" only after kept-alive sockets end (the relayer keeps them 65 s), so
  the relayer stops its journal loop when `close()` is called, not on the event.
- Chrome sends no Origin header for a no-cors `<script src>` load; the demo issuer therefore also sends
  `x-content-type-options: nosniff`, so its JSON cannot be run as a script by another site.
