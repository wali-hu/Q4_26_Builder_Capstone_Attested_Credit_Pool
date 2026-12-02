/**
 * Devnet end-to-end demo of the Attested Credit Pool.
 *
 * Actors (keypairs kept OUTSIDE the repo, in ~/.config/solana/acp-demo/): admin, attestor, three
 * committee members, a borrower and two investors. Each one signs and pays for its own
 * transactions. The funder wallet (FUNDER_KEYPAIR, default ~/.config/solana/turbin3.json) gives
 * each actor 0.05 SOL and is the mint authority of a test USDC mint created here.
 *
 * Flow: create pool -> deposit x2 -> request x2 -> attest x2 -> approve x threshold -> draw x2 ->
 * repay loan 1 -> withdraw -> wait until loan 2 is past due -> write off loan 2.
 * The demo pool uses a 60 second loan term so the write-off can happen on devnet.
 *
 * Run: POOL_ID=1 npm run devnet:e2e
 * Output: every signature with its explorer link in logs/devnet-e2e-<poolId>.json and .md
 */
import { AnchorProvider, BN, Program, Wallet } from "@anchor-lang/core";
import {
  ASSOCIATED_TOKEN_PROGRAM_ID,
  MINT_SIZE,
  TOKEN_PROGRAM_ID,
  createAssociatedTokenAccountIdempotentInstruction,
  createInitializeMint2Instruction,
  createMintToInstruction,
  getAssociatedTokenAddressSync,
  getMint,
} from "@solana/spl-token";
import {
  Connection,
  Keypair,
  LAMPORTS_PER_SOL,
  PublicKey,
  SYSVAR_CLOCK_PUBKEY,
  SystemProgram,
  Transaction,
  TransactionInstruction,
  sendAndConfirmTransaction,
} from "@solana/web3.js";
import { createHash } from "crypto";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import idl from "../target/idl/attested_credit_pool.json";
import type { AttestedCreditPool } from "../target/types/attested_credit_pool";

const RPC = process.env.RPC_URL ?? "https://api.devnet.solana.com";
const FUNDER_PATH = process.env.FUNDER_KEYPAIR ?? path.join(os.homedir(), ".config/solana/turbin3.json");
const ACTOR_DIR = path.join(os.homedir(), ".config/solana/acp-demo");
const POOL_ID = BigInt(process.env.POOL_ID ?? "1");
const ACTOR_SOL = 0.05;
const USDC = 1_000_000n; // 6 decimals

// Demo pool settings: 2 of 3 committee, 60% LTV, 2% fee, 60 s loan term, 1 h attestation age.
const THRESHOLD = 2;
const MAX_LTV_BPS = 6_000;
const FEE_BPS = 200;
const LOAN_TERM_SECS = 60;
const MAX_ATTESTATION_AGE_SECS = 3_600;

type Step = { n: number; step: string; signer: string; sig: string; note: string };
const steps: Step[] = [];
const explorer = (sig: string) => `https://explorer.solana.com/tx/${sig}?cluster=devnet`;
const addr = (k: PublicKey) => `https://explorer.solana.com/address/${k.toBase58()}?cluster=devnet`;
const usdc = (x: bigint | BN | number) => {
  const v = BigInt(x.toString());
  return `${v / USDC}.${(v % USDC).toString().padStart(6, "0")}`;
};

function loadKeypair(file: string): Keypair {
  return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(file, "utf8"))));
}

function actor(name: string): Keypair {
  fs.mkdirSync(ACTOR_DIR, { recursive: true, mode: 0o700 });
  const file = path.join(ACTOR_DIR, `${name}.json`);
  if (!fs.existsSync(file)) {
    const kp = Keypair.generate();
    fs.writeFileSync(file, JSON.stringify(Array.from(kp.secretKey)), { mode: 0o600 });
  }
  return loadKeypair(file);
}

const le64 = (x: bigint) => {
  const b = Buffer.alloc(8);
  b.writeBigUInt64LE(x);
  return b;
};

async function main() {
  const connection = new Connection(RPC, "confirmed");
  const funder = loadKeypair(FUNDER_PATH);
  const provider = new AnchorProvider(connection, new Wallet(funder), { commitment: "confirmed" });
  const program = new Program<AttestedCreditPool>(idl as AttestedCreditPool, provider);
  const PROGRAM_ID = program.programId;

  const A = {
    admin: actor("admin"),
    attestor: actor("attestor"),
    member1: actor("member1"),
    member2: actor("member2"),
    member3: actor("member3"),
    borrower: actor("borrower"),
    investor1: actor("investor1"),
    investor2: actor("investor2"),
  };
  const nameOf = new Map<string, string>([["funder", funder.publicKey.toBase58()]]);
  for (const [k, v] of Object.entries(A)) nameOf.set(k, v.publicKey.toBase58());

  console.log(`Program ${PROGRAM_ID.toBase58()}  pool_id ${POOL_ID}`);
  console.log(`Funder ${funder.publicKey.toBase58()}: ${(await connection.getBalance(funder.publicKey)) / LAMPORTS_PER_SOL} SOL`);

  // Sends one transaction with the first signer as fee payer and records its signature.
  async function send(step: string, signer: string, ixs: TransactionInstruction[], signers: Keypair[], note = "") {
    const tx = new Transaction().add(...ixs);
    tx.feePayer = signers[0].publicKey;
    try {
      const sig = await sendAndConfirmTransaction(connection, tx, signers, { commitment: "confirmed" });
      steps.push({ n: steps.length + 1, step, signer, sig, note });
      console.log(`${String(steps.length).padStart(2)}. ${step} (${signer}) ${note}\n    ${explorer(sig)}`);
      return sig;
    } catch (e: any) {
      console.error(`FAILED at "${step}":`, e.message ?? e);
      if (typeof e.getLogs === "function") console.error((await e.getLogs(connection))?.join("\n"));
      writeOutputs("failed at " + step);
      process.exit(1);
    }
  }

  // ---- PDAs ----
  const [pool] = PublicKey.findProgramAddressSync(
    [Buffer.from("pool"), A.admin.publicKey.toBuffer(), le64(POOL_ID)],
    PROGRAM_ID,
  );
  const [shareMint] = PublicKey.findProgramAddressSync([Buffer.from("shares"), pool.toBuffer()], PROGRAM_ID);
  const loanPda = (nonce: bigint) =>
    PublicKey.findProgramAddressSync(
      [Buffer.from("loan"), pool.toBuffer(), A.borrower.publicKey.toBuffer(), le64(nonce)],
      PROGRAM_ID,
    )[0];
  const evidencePda = (hash: Buffer) =>
    PublicKey.findProgramAddressSync([Buffer.from("evidence"), pool.toBuffer(), hash], PROGRAM_ID)[0];

  async function poolLine(): Promise<string> {
    const p: any = await program.account.pool.fetch(pool);
    const s = (await getMint(connection, shareMint)).supply;
    const v = BigInt(p.idleUsdc.toString()) + BigInt(p.totalOutstanding.toString());
    return `idle ${usdc(p.idleUsdc)}, outstanding ${usdc(p.totalOutstanding)}, V ${usdc(v)}, S ${usdc(s)}`;
  }

  // ---- 0. setup: fund actors, test USDC mint, token accounts ----
  const fund: TransactionInstruction[] = [];
  for (const [name, kp] of Object.entries(A)) {
    const bal = await connection.getBalance(kp.publicKey);
    if (bal < 0.04 * LAMPORTS_PER_SOL) {
      fund.push(
        SystemProgram.transfer({ fromPubkey: funder.publicKey, toPubkey: kp.publicKey, lamports: ACTOR_SOL * LAMPORTS_PER_SOL }),
      );
    } else console.log(`${name} already has ${bal / LAMPORTS_PER_SOL} SOL, not funded again`);
  }
  if (fund.length) await send("fund actors", "funder", fund, [funder], `${fund.length} x ${ACTOR_SOL} SOL`);

  // One test USDC mint per demo run; the funder is the mint authority, no freeze authority.
  const mintFile = path.join(ACTOR_DIR, `usdc-mint-pool-${POOL_ID}.json`);
  let mint: PublicKey;
  if (fs.existsSync(mintFile)) {
    mint = loadKeypair(mintFile).publicKey;
    console.log(`reusing test USDC mint ${mint.toBase58()}`);
  } else {
    const mintKp = Keypair.generate();
    const rent = await connection.getMinimumBalanceForRentExemption(MINT_SIZE);
    await send(
      "create test USDC mint",
      "funder",
      [
        SystemProgram.createAccount({
          fromPubkey: funder.publicKey,
          newAccountPubkey: mintKp.publicKey,
          lamports: rent,
          space: MINT_SIZE,
          programId: TOKEN_PROGRAM_ID,
        }),
        createInitializeMint2Instruction(mintKp.publicKey, 6, funder.publicKey, null),
      ],
      [funder, mintKp],
      `6 decimals, mint authority funder, no freeze authority`,
    );
    fs.writeFileSync(mintFile, JSON.stringify(Array.from(mintKp.secretKey)), { mode: 0o600 });
    mint = mintKp.publicKey;
  }
  const ata = (owner: PublicKey) => getAssociatedTokenAddressSync(mint, owner);
  const vault = getAssociatedTokenAddressSync(mint, pool, true);
  const shareAta = (owner: PublicKey) => getAssociatedTokenAddressSync(shareMint, owner);

  const grants: [Keypair, bigint][] = [
    [A.investor1, 3_000n * USDC],
    [A.investor2, 2_000n * USDC],
    [A.borrower, 100n * USDC], // to pay the fees
  ];
  const mintIxs: TransactionInstruction[] = [];
  for (const [kp, amount] of grants) {
    mintIxs.push(createAssociatedTokenAccountIdempotentInstruction(funder.publicKey, ata(kp.publicKey), kp.publicKey, mint));
    mintIxs.push(createMintToInstruction(mint, ata(kp.publicKey), funder.publicKey, amount));
  }
  await send("mint test USDC", "funder", mintIxs, [funder], "investor1 3,000, investor2 2,000, borrower 100");

  // ---- IX-01 create_pool ----
  const committee = [A.member1.publicKey, A.member2.publicKey, A.member3.publicKey];
  await send(
    "IX-01 create_pool",
    "admin",
    [
      await program.methods
        .createPool(
          new BN(POOL_ID.toString()),
          A.attestor.publicKey,
          committee,
          THRESHOLD,
          MAX_LTV_BPS,
          FEE_BPS,
          new BN(LOAN_TERM_SECS),
          new BN(MAX_ATTESTATION_AGE_SECS),
        )
        .accountsStrict({
          admin: A.admin.publicKey,
          usdcMint: mint,
          pool,
          shareMint,
          vault,
          tokenProgram: TOKEN_PROGRAM_ID,
          associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
          systemProgram: SystemProgram.programId,
        })
        .instruction(),
    ],
    [A.admin],
    `committee 3, threshold ${THRESHOLD}, LTV ${MAX_LTV_BPS} bps, fee ${FEE_BPS} bps, term ${LOAN_TERM_SECS} s`,
  );

  // ---- IX-02 deposit ----
  const deposit = async (who: "investor1" | "investor2", amount: bigint) => {
    const kp = A[who];
    await send(
      "IX-02 deposit",
      who,
      [
        await program.methods
          .deposit(new BN(amount.toString()))
          .accountsStrict({
            investor: kp.publicKey,
            pool,
            usdcMint: mint,
            shareMint,
            vault,
            investorUsdc: ata(kp.publicKey),
            investorShares: shareAta(kp.publicKey),
            tokenProgram: TOKEN_PROGRAM_ID,
            associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
            systemProgram: SystemProgram.programId,
          })
          .instruction(),
      ],
      [kp],
      `${usdc(amount)} USDC -> `,
    );
  };
  await deposit("investor1", 3_000n * USDC);
  steps[steps.length - 1].note += await poolLine();
  await deposit("investor2", 2_000n * USDC);
  steps[steps.length - 1].note += await poolLine();

  // ---- IX-03 request_loan (two loans) ----
  // The evidence hash is the sha256 of the collateral documents; the documents name the borrower's
  // wallet (attestor procedure in README).
  const docs = (n: number) =>
    `Demo collateral documents #${n}: warehouse receipt, owner wallet ${A.borrower.publicKey.toBase58()}, pool ${POOL_ID}`;
  const loans = [
    { nonce: 1n, amount: 1_000n * USDC, collateral: 2_000n * USDC, hash: createHash("sha256").update(docs(1)).digest() },
    { nonce: 2n, amount: 500n * USDC, collateral: 1_000n * USDC, hash: createHash("sha256").update(docs(2)).digest() },
  ].map((l) => ({ ...l, pda: loanPda(l.nonce) }));

  for (const l of loans) {
    await send(
      "IX-03 request_loan",
      "borrower",
      [
        await program.methods
          .requestLoan(new BN(l.nonce.toString()), new BN(l.amount.toString()), Array.from(l.hash))
          .accountsStrict({
            borrower: A.borrower.publicKey,
            pool,
            loan: l.pda,
            evidence: evidencePda(l.hash),
            systemProgram: SystemProgram.programId,
          })
          .instruction(),
      ],
      [A.borrower],
      `loan ${l.nonce}: ${usdc(l.amount)} USDC, evidence ${l.hash.toString("hex").slice(0, 16)}...`,
    );
  }

  // ---- IX-04 attest_collateral ----
  for (const l of loans) {
    await send(
      "IX-04 attest_collateral",
      "attestor",
      [
        await program.methods
          .attestCollateral(new BN(l.collateral.toString()), Array.from(l.hash))
          .accountsStrict({ attestor: A.attestor.publicKey, pool, loan: l.pda })
          .instruction(),
      ],
      [A.attestor],
      `loan ${l.nonce}: collateral ${usdc(l.collateral)} USDC`,
    );
  }

  // ---- IX-05 approve_loan, threshold times per loan ----
  const approvers: [Keypair, string][][] = [
    [
      [A.member1, "member1"],
      [A.member2, "member2"],
    ],
    [
      [A.member2, "member2"],
      [A.member3, "member3"],
    ],
  ];
  for (const [i, l] of loans.entries()) {
    for (const [kp, name] of approvers[i]) {
      await send(
        "IX-05 approve_loan",
        name,
        [
          await program.methods
            .approveLoan()
            .accountsStrict({ member: kp.publicKey, pool, loan: l.pda })
            .instruction(),
        ],
        [kp],
        `loan ${l.nonce}`,
      );
      const st: any = await program.account.loan.fetch(l.pda);
      steps[steps.length - 1].note += `: ${st.approvalCount}/${THRESHOLD} approvals`;
    }
  }

  // ---- IX-06 draw_loan ----
  const loanAccounts = (l: (typeof loans)[number]) => ({
    borrower: A.borrower.publicKey,
    pool,
    loan: l.pda,
    usdcMint: mint,
    vault,
    borrowerUsdc: ata(A.borrower.publicKey),
    tokenProgram: TOKEN_PROGRAM_ID,
  });
  for (const l of loans) {
    await send(
      "IX-06 draw_loan",
      "borrower",
      [await program.methods.drawLoan().accountsStrict(loanAccounts(l)).instruction()],
      [A.borrower],
      `loan ${l.nonce}`,
    );
    const st: any = await program.account.loan.fetch(l.pda);
    steps[steps.length - 1].note += `: fee ${usdc(st.fee)}, due_at ${st.dueAt.toString()}; ${await poolLine()}`;
  }

  // ---- IX-07 repay_loan (loan 1) ----
  await send(
    "IX-07 repay_loan",
    "borrower",
    [await program.methods.repayLoan().accountsStrict(loanAccounts(loans[0])).instruction()],
    [A.borrower],
    "loan 1: amount + fee -> ",
  );
  steps[steps.length - 1].note += await poolLine();

  // ---- IX-08 withdraw (investor2, half its shares) ----
  const withdrawShares = 1_000n * USDC;
  const before = (await connection.getTokenAccountBalance(ata(A.investor2.publicKey))).value.amount;
  await send(
    "IX-08 withdraw",
    "investor2",
    [
      await program.methods
        .withdraw(new BN(withdrawShares.toString()))
        .accountsStrict({
          investor: A.investor2.publicKey,
          pool,
          usdcMint: mint,
          shareMint,
          vault,
          investorUsdc: ata(A.investor2.publicKey),
          investorShares: shareAta(A.investor2.publicKey),
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .instruction(),
    ],
    [A.investor2],
    `${usdc(withdrawShares)} shares`,
  );
  const after = (await connection.getTokenAccountBalance(ata(A.investor2.publicKey))).value.amount;
  steps[steps.length - 1].note += ` -> paid ${usdc(BigInt(after) - BigInt(before))} USDC; ${await poolLine()}`;

  // ---- IX-09 write_off_loan (loan 2, after its due date on the cluster clock) ----
  const due = BigInt((await program.account.loan.fetch(loans[1].pda) as any).dueAt.toString());
  for (;;) {
    const clock = await connection.getAccountInfo(SYSVAR_CLOCK_PUBKEY, "confirmed");
    const now = clock!.data.readBigInt64LE(32);
    if (now > due) {
      console.log(`cluster clock ${now} > due_at ${due}`);
      break;
    }
    console.log(`waiting: cluster clock ${now}, due_at ${due} (${due - now + 1n} s left)`);
    await new Promise((r) => setTimeout(r, 5_000));
  }
  await send(
    "IX-09 write_off_loan",
    "admin",
    [
      await program.methods
        .writeOffLoan()
        .accountsStrict({ admin: A.admin.publicKey, pool, loan: loans[1].pda })
        .instruction(),
    ],
    [A.admin],
    "loan 2 past due: ",
  );
  steps[steps.length - 1].note += await poolLine();

  // ---- final state ----
  const final: any = {};
  for (const l of loans) {
    const st: any = await program.account.loan.fetch(l.pda);
    final[`loan${l.nonce}`] = Object.keys(st.status)[0];
  }
  final.pool = await poolLine();
  console.log("final:", final);

  writeOutputs("complete", { mint, pool, shareMint, vault, loans: loans.map((l) => l.pda), final });

  function writeOutputs(status: string, extra?: any) {
    fs.mkdirSync("logs", { recursive: true });
    const base = `logs/devnet-e2e-${POOL_ID}`;
    fs.writeFileSync(
      `${base}.json`,
      JSON.stringify({ status, programId: PROGRAM_ID.toBase58(), poolId: POOL_ID.toString(), actors: Object.fromEntries(nameOf), steps, extra }, null, 2),
    );
    const md = [
      `| # | Step | Signer | Result | Transaction |`,
      `|---|---|---|---|---|`,
      ...steps.map((s) => `| ${s.n} | ${s.step} | ${s.signer} | ${s.note} | [${s.sig.slice(0, 8)}...](${explorer(s.sig)}) |`),
      ``,
      `Accounts:`,
      ...[...nameOf.entries()].map(([k, v]) => `- ${k}: [\`${v}\`](${addr(new PublicKey(v))})`),
      ...(extra
        ? [
            `- test USDC mint: [\`${extra.mint.toBase58()}\`](${addr(extra.mint)})`,
            `- pool: [\`${extra.pool.toBase58()}\`](${addr(extra.pool)})`,
            `- share mint: [\`${extra.shareMint.toBase58()}\`](${addr(extra.shareMint)})`,
            `- vault: [\`${extra.vault.toBase58()}\`](${addr(extra.vault)})`,
            ...extra.loans.map((k: PublicKey, i: number) => `- loan ${i + 1}: [\`${k.toBase58()}\`](${addr(k)})`),
            ``,
            `Final: loan 1 ${extra.final.loan1}, loan 2 ${extra.final.loan2}; ${extra.final.pool}`,
          ]
        : []),
    ].join("\n");
    fs.writeFileSync(`${base}.md`, md + "\n");
    console.log(`wrote ${base}.json and ${base}.md (${status})`);
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
