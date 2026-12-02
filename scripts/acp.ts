/**
 * Attested Credit Pool demo commands (devnet). One command per step:
 *
 *   ./acp setup      --pool 2                 fund actors, test USDC mint, give investors/borrower USDC
 *   ./acp create-pool [--term 60 --fee 200 --ltv 6000 --threshold 2 --age 3600]
 *   ./acp deposit    --who investor1 --amount 3000
 *   ./acp request    --nonce 1 --amount 1000
 *   ./acp attest     --nonce 1 --collateral 2000
 *   ./acp approve    --nonce 1 --who member1
 *   ./acp draw       --nonce 1
 *   ./acp repay      --nonce 1
 *   ./acp withdraw   --who investor2 --shares 1000
 *   ./acp write-off  --nonce 2 [--wait]
 *   ./acp status
 *   ./acp faucet     --to <wallet address> [--usdc 500] [--sol 0.05]   test USDC + SOL for a browser wallet
 *
 * Every command takes --pool <id>; without it the pool from the last `setup` is used.
 */
import {
  ASSOCIATED_TOKEN_PROGRAM_ID,
  MINT_SIZE,
  createAssociatedTokenAccountIdempotentInstruction,
  createInitializeMint2Instruction,
  createMintToInstruction,
  getAccount,
  getAssociatedTokenAddressSync,
  getMint,
} from "@solana/spl-token";
import { Keypair, LAMPORTS_PER_SOL, PublicKey, SystemProgram } from "@solana/web3.js";
import * as fs from "fs";
import {
  ActorName,
  BN,
  Ctx,
  TOKEN_PROGRAM_ID,
  USDC,
  actor,
  actors,
  c,
  clockNow,
  connect,
  evidence,
  explorerAddr,
  fmt,
  mintFile,
  nameOf,
  parseUsdc,
  pdas,
  poolId,
  send,
  setCurrentPool,
  testMint,
} from "./lib";

// ---------- args ----------
const [cmd, ...rest] = process.argv.slice(2);
const args: Record<string, string> = {};
for (let i = 0; i < rest.length; i++) {
  if (!rest[i].startsWith("--")) continue;
  const k = rest[i].slice(2);
  const next = rest[i + 1];
  if (next === undefined || next.startsWith("--")) args[k] = "true";
  else args[k] = rest[++i];
}
function need(k: string): string {
  if (args[k] === undefined) throw new Error(`missing --${k}`);
  return args[k];
}
const big = (k: string, d?: string) => BigInt(args[k] ?? (d ?? need(k)));
function who(allowed: ActorName[], d?: ActorName): ActorName {
  const w = (args.who ?? d) as ActorName;
  if (!w || !allowed.includes(w)) throw new Error(`--who must be one of: ${allowed.join(", ")}`);
  return w;
}

// ---------- commands ----------
async function setup(ctx: Ctx, id: bigint) {
  const { connection, funder } = ctx;
  const A = actors();
  console.log(c.bold(`Setup for demo pool ${id}`));
  const fund = [];
  for (const [n, kp] of Object.entries(A)) {
    const bal = await connection.getBalance(kp.publicKey);
    if (bal < 0.04 * LAMPORTS_PER_SOL)
      fund.push(SystemProgram.transfer({ fromPubkey: funder.publicKey, toPubkey: kp.publicKey, lamports: 0.05 * LAMPORTS_PER_SOL }));
    else console.log(`   ${c.dim(`${n.padEnd(9)} has ${(bal / LAMPORTS_PER_SOL).toFixed(4)} SOL`)}`);
  }
  if (fund.length) await send(ctx, `fund ${fund.length} actors with 0.05 SOL`, fund, [funder]);

  let mint: PublicKey;
  if (fs.existsSync(mintFile(id))) {
    mint = testMint(id);
    console.log(`   ${c.dim("test USDC mint exists: " + mint.toBase58())}`);
  } else {
    const kp = Keypair.generate();
    const rent = await connection.getMinimumBalanceForRentExemption(MINT_SIZE);
    const ok = await send(
      ctx,
      "create test USDC mint (6 decimals, no freeze authority)",
      [
        SystemProgram.createAccount({ fromPubkey: funder.publicKey, newAccountPubkey: kp.publicKey, lamports: rent, space: MINT_SIZE, programId: TOKEN_PROGRAM_ID }),
        createInitializeMint2Instruction(kp.publicKey, 6, funder.publicKey, null),
      ],
      [funder, kp],
    );
    if (!ok) return;
    fs.writeFileSync(mintFile(id), JSON.stringify(Array.from(kp.secretKey)), { mode: 0o600 });
    mint = kp.publicKey;
  }
  const grants: [ActorName, bigint][] = [
    ["investor1", parseUsdc(args.investor1 ?? "3000")],
    ["investor2", parseUsdc(args.investor2 ?? "2000")],
    ["borrower", parseUsdc(args.borrower ?? "100")],
  ];
  const ixs = grants.flatMap(([n, amt]) => {
    const owner = A[n].publicKey;
    const ata = getAssociatedTokenAddressSync(mint, owner);
    return [
      createAssociatedTokenAccountIdempotentInstruction(funder.publicKey, ata, owner, mint),
      createMintToInstruction(mint, ata, funder.publicKey, amt),
    ];
  });
  await send(ctx, `mint test USDC: ${grants.map(([n, a]) => `${n} ${fmt(a)}`).join(", ")}`, ixs, [funder]);
  setCurrentPool(id);
}

async function createPool(ctx: Ctx, id: bigint) {
  const A = actors();
  const P = pdas(ctx.program.programId, id);
  const mint = testMint(id);
  const term = big("term", "60");
  const fee = Number(args.fee ?? 200);
  const ltv = Number(args.ltv ?? 6000);
  const threshold = Number(args.threshold ?? 2);
  const age = big("age", "3600");
  const ix = await ctx.program.methods
    .createPool(
      new BN(id.toString()),
      A.attestor.publicKey,
      [A.member1.publicKey, A.member2.publicKey, A.member3.publicKey],
      threshold,
      ltv,
      fee,
      new BN(term.toString()),
      new BN(age.toString()),
    )
    .accountsStrict({
      admin: A.admin.publicKey,
      usdcMint: mint,
      pool: P.pool,
      shareMint: P.shareMint,
      vault: P.vault(mint),
      tokenProgram: TOKEN_PROGRAM_ID,
      associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
      systemProgram: SystemProgram.programId,
    })
    .instruction();
  const label = `create pool ${id}: committee 3, threshold ${threshold}, max LTV ${ltv / 100}%, fee ${fee / 100}%, term ${term} s`;
  if (await send(ctx, label, [ix], [A.admin])) setCurrentPool(id);
}

async function deposit(ctx: Ctx, id: bigint) {
  const w = who(["investor1", "investor2"]);
  const kp = actor(w);
  const amount = parseUsdc(need("amount"));
  const P = pdas(ctx.program.programId, id);
  const mint = testMint(id);
  const ix = await ctx.program.methods
    .deposit(new BN(amount.toString()))
    .accountsStrict({
      investor: kp.publicKey,
      pool: P.pool,
      usdcMint: mint,
      shareMint: P.shareMint,
      vault: P.vault(mint),
      investorUsdc: getAssociatedTokenAddressSync(mint, kp.publicKey),
      investorShares: getAssociatedTokenAddressSync(P.shareMint, kp.publicKey),
      tokenProgram: TOKEN_PROGRAM_ID,
      associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
      systemProgram: SystemProgram.programId,
    })
    .instruction();
  await send(ctx, `${w} deposits ${fmt(amount)} USDC`, [ix], [kp]);
}

async function request(ctx: Ctx, id: bigint) {
  const nonce = big("nonce");
  const amount = parseUsdc(need("amount"));
  const P = pdas(ctx.program.programId, id);
  const hash = evidence(id, nonce);
  const kp = actor("borrower");
  const ix = await ctx.program.methods
    .requestLoan(new BN(nonce.toString()), new BN(amount.toString()), Array.from(hash))
    .accountsStrict({
      borrower: kp.publicKey,
      pool: P.pool,
      loan: P.loan(nonce),
      evidence: P.evidence(hash),
      systemProgram: SystemProgram.programId,
    })
    .instruction();
  await send(ctx, `borrower requests loan #${nonce}: ${fmt(amount)} USDC, evidence ${hash.toString("hex").slice(0, 12)}..`, [ix], [kp]);
}

async function attest(ctx: Ctx, id: bigint) {
  const nonce = big("nonce");
  const value = parseUsdc(need("collateral"));
  const P = pdas(ctx.program.programId, id);
  const kp = actor("attestor");
  const ix = await ctx.program.methods
    .attestCollateral(new BN(value.toString()), Array.from(evidence(id, nonce)))
    .accountsStrict({ attestor: kp.publicKey, pool: P.pool, loan: P.loan(nonce) })
    .instruction();
  await send(ctx, `attestor values the collateral of loan #${nonce} at ${fmt(value)} USDC`, [ix], [kp]);
}

async function approve(ctx: Ctx, id: bigint) {
  const nonce = big("nonce");
  const w = who(["member1", "member2", "member3"]);
  const kp = actor(w);
  const P = pdas(ctx.program.programId, id);
  const ix = await ctx.program.methods
    .approveLoan()
    .accountsStrict({ member: kp.publicKey, pool: P.pool, loan: P.loan(nonce) })
    .instruction();
  if (await send(ctx, `${w} approves loan #${nonce}`, [ix], [kp])) {
    const [l, p] = await Promise.all([ctx.program.account.loan.fetch(P.loan(nonce)), ctx.program.account.pool.fetch(P.pool)]);
    console.log(`   approvals ${c.yellow(`${l.approvalCount} of ${p.threshold}`)}`);
  }
}

function loanAccounts(ctx: Ctx, id: bigint, nonce: bigint) {
  const P = pdas(ctx.program.programId, id);
  const mint = testMint(id);
  const borrower = actor("borrower").publicKey;
  return {
    borrower,
    pool: P.pool,
    loan: P.loan(nonce),
    usdcMint: mint,
    vault: P.vault(mint),
    borrowerUsdc: getAssociatedTokenAddressSync(mint, borrower),
    tokenProgram: TOKEN_PROGRAM_ID,
  };
}

async function draw(ctx: Ctx, id: bigint) {
  const nonce = big("nonce");
  const acc = loanAccounts(ctx, id, nonce);
  const ix = await ctx.program.methods.drawLoan().accountsStrict(acc).instruction();
  if (await send(ctx, `borrower draws loan #${nonce}`, [ix], [actor("borrower")])) {
    const l = await ctx.program.account.loan.fetch(acc.loan);
    console.log(`   paid out ${c.yellow(fmt(l.amount))} USDC, fee ${c.yellow(fmt(l.fee))}, due in ${c.yellow(String(Number(l.dueAt) - Number(l.drawnAt)))} s`);
  }
}

async function repay(ctx: Ctx, id: bigint) {
  const nonce = big("nonce");
  const acc = loanAccounts(ctx, id, nonce);
  const l = await ctx.program.account.loan.fetch(acc.loan).catch(() => null);
  const ix = await ctx.program.methods.repayLoan().accountsStrict(acc).instruction();
  const what = l ? `${fmt(BigInt(l.amount.toString()) + BigInt(l.fee.toString()))} USDC (amount + fee)` : "";
  await send(ctx, `borrower repays loan #${nonce} ${what}`, [ix], [actor("borrower")]);
}

async function withdraw(ctx: Ctx, id: bigint) {
  const w = who(["investor1", "investor2"]);
  const kp = actor(w);
  const shares = parseUsdc(need("shares"));
  const P = pdas(ctx.program.programId, id);
  const mint = testMint(id);
  const usdcAta = getAssociatedTokenAddressSync(mint, kp.publicKey);
  const before = (await getAccount(ctx.connection, usdcAta)).amount;
  const ix = await ctx.program.methods
    .withdraw(new BN(shares.toString()))
    .accountsStrict({
      investor: kp.publicKey,
      pool: P.pool,
      usdcMint: mint,
      shareMint: P.shareMint,
      vault: P.vault(mint),
      investorUsdc: usdcAta,
      investorShares: getAssociatedTokenAddressSync(P.shareMint, kp.publicKey),
      tokenProgram: TOKEN_PROGRAM_ID,
    })
    .instruction();
  if (await send(ctx, `${w} burns ${fmt(shares)} shares`, [ix], [kp])) {
    const after = (await getAccount(ctx.connection, usdcAta)).amount;
    console.log(`   received ${c.green(fmt(after - before))} USDC`);
  }
}

async function writeOff(ctx: Ctx, id: bigint) {
  const nonce = big("nonce");
  const P = pdas(ctx.program.programId, id);
  const l = await ctx.program.account.loan.fetch(P.loan(nonce)).catch(() => null);
  if (l && args.wait && Object.keys(l.status)[0] === "drawn") {
    const due = BigInt(l.dueAt.toString());
    for (;;) {
      const now = await clockNow(ctx.connection);
      if (now > due) break;
      const msg = `   ${c.dim(`waiting for the cluster clock: loan #${nonce} due in ${due - now + 1n} s   `)}`;
      if (process.stdout.isTTY) process.stdout.write("\r" + msg);
      else console.log(msg);
      await new Promise((r) => setTimeout(r, 3_000));
    }
    if (process.stdout.isTTY) process.stdout.write("\r" + " ".repeat(70) + "\r");
  }
  const kp = actor("admin");
  const ix = await ctx.program.methods
    .writeOffLoan()
    .accountsStrict({ admin: kp.publicKey, pool: P.pool, loan: P.loan(nonce) })
    .instruction();
  await send(ctx, `admin writes off loan #${nonce}`, [ix], [kp]);
}

async function faucet(ctx: Ctx, id: bigint) {
  const to = new PublicKey(need("to"));
  const mint = testMint(id);
  const amount = parseUsdc(args.usdc ?? "500");
  const sol = Number(args.sol ?? "0.05");
  const ata = getAssociatedTokenAddressSync(mint, to);
  await send(
    ctx,
    `faucet: ${fmt(amount)} test USDC and ${sol} SOL to ${to.toBase58()}`,
    [
      SystemProgram.transfer({ fromPubkey: ctx.funder.publicKey, toPubkey: to, lamports: Math.round(sol * LAMPORTS_PER_SOL) }),
      createAssociatedTokenAccountIdempotentInstruction(ctx.funder.publicKey, ata, to, mint),
      createMintToInstruction(mint, ata, ctx.funder.publicKey, amount),
    ],
    [ctx.funder],
  );
}

const STATUS_COLOR: Record<string, (s: string) => string> = {
  requested: c.yellow,
  attested: c.blue,
  drawn: c.magenta,
  repaid: c.green,
  writtenOff: c.red,
};

async function status(ctx: Ctx, id: bigint) {
  const P = pdas(ctx.program.programId, id);
  const pool = await ctx.program.account.pool.fetchNullable(P.pool);
  if (!pool) {
    console.log(c.red(`pool ${id} does not exist yet (run create-pool)`));
    return;
  }
  const [mint, vaultAcc, now, loans] = await Promise.all([
    getMint(ctx.connection, P.shareMint),
    getAccount(ctx.connection, P.vault(pool.usdcMint)),
    clockNow(ctx.connection),
    ctx.program.account.loan.all([{ memcmp: { offset: 8, bytes: P.pool.toBase58() } }]),
  ]);
  const idle = BigInt(pool.idleUsdc.toString());
  const out = BigInt(pool.totalOutstanding.toString());
  const V = idle + out;
  const S = mint.supply;
  const price = S > 0n ? fmt((V * USDC) / S) : "n/a";

  const line = "-".repeat(78);
  console.log(c.bold(c.cyan(`Attested Credit Pool  #${id}`)) + "  " + c.dim(explorerAddr(P.pool)));
  console.log(line);
  const members = pool.committee.slice(0, pool.committeeLen).map((k: PublicKey) => nameOf(k)).join(", ");
  console.log(`admin ${c.bold(nameOf(pool.admin))}   attestor ${c.bold(nameOf(pool.attestor))}   committee ${c.bold(members)} (${pool.threshold} needed)`);
  console.log(
    `max LTV ${pool.maxLtvBps / 100}%   fee ${pool.feeBps / 100}%   loan term ${pool.loanTermSecs} s   max attestation age ${pool.maxAttestationAgeSecs} s`,
  );
  console.log(line);
  const kv = (k: string, v: string) => `${c.dim(k)} ${c.yellow(v)}`;
  console.log(`${kv("idle", fmt(idle))}   ${kv("outstanding", fmt(out))}   ${kv("pool value V", fmt(V))}   ${kv("shares S", fmt(S))}`);
  console.log(`${c.bold("share price V/S")} ${c.green(price)} USDC   ${c.dim(`(vault holds ${fmt(vaultAcc.amount)} USDC)`)}`);
  console.log(line);

  console.log(c.bold("Loans"));
  if (loans.length === 0) console.log(c.dim("  none"));
  else {
    console.log(c.dim("  #   amount      collateral  approvals  fee       status       due"));
    loans.sort((a, b) => Number(a.account.nonce) - Number(b.account.nonce));
    for (const { account: l } of loans) {
      const st = Object.keys(l.status)[0];
      let due = "";
      if (st === "drawn") {
        const d = BigInt(l.dueAt.toString()) - now;
        due = d >= 0n ? `in ${d} s` : c.red(`overdue ${-d} s`);
      }
      console.log(
        `  ${String(l.nonce).padEnd(3)} ${fmt(l.amount).padEnd(11)} ${fmt(l.collateralValue).padEnd(11)} ${`${l.approvalCount}/${pool.threshold}`.padEnd(10)} ${fmt(l.fee).padEnd(9)} ${STATUS_COLOR[st](st.padEnd(12))} ${due}`,
      );
    }
  }
  console.log(line);
  console.log(c.bold("Investors"));
  for (const n of ["investor1", "investor2"] as ActorName[]) {
    const ata = getAssociatedTokenAddressSync(P.shareMint, actor(n).publicKey);
    const bal = await getAccount(ctx.connection, ata).then((a) => a.amount).catch(() => 0n);
    const worth = S > 0n ? (bal * V) / S : 0n;
    console.log(`  ${n.padEnd(10)} ${fmt(bal).padStart(10)} shares  = ${c.green(fmt(worth).padStart(10))} USDC`);
  }
}

// ---------- main ----------
const COMMANDS: Record<string, (ctx: Ctx, id: bigint) => Promise<void>> = {
  setup,
  "create-pool": createPool,
  deposit,
  request,
  attest,
  approve,
  draw,
  repay,
  withdraw,
  "write-off": writeOff,
  status,
  faucet,
};

async function main() {
  if (!cmd || !COMMANDS[cmd]) {
    console.log(`usage: ./acp <${Object.keys(COMMANDS).join(" | ")}> [--pool <id>] [options]  (see scripts/acp.ts)`);
    process.exit(cmd ? 1 : 0);
  }
  const ctx = connect();
  await COMMANDS[cmd](ctx, poolId(args.pool));
}

main().catch((e) => {
  console.error(c.red(e.message ?? String(e)));
  process.exit(1);
});
