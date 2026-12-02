/**
 * Shared client code for the devnet demo commands (scripts/acp.ts).
 * Everything comes from the IDL built by `anchor build` (target/idl, target/types).
 */
import { AnchorProvider, BN, Program, Wallet } from "@anchor-lang/core";
import { TOKEN_PROGRAM_ID, getAssociatedTokenAddressSync } from "@solana/spl-token";
import {
  Connection,
  Keypair,
  PublicKey,
  SYSVAR_CLOCK_PUBKEY,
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

export { BN, TOKEN_PROGRAM_ID };

export const RPC = process.env.RPC_URL ?? "https://api.devnet.solana.com";
export const FUNDER_PATH = process.env.FUNDER_KEYPAIR ?? path.join(os.homedir(), ".config/solana/turbin3.json");
export const ACTOR_DIR = path.join(os.homedir(), ".config/solana/acp-demo");
export const USDC = 1_000_000n; // 6 decimals

// ---------- colours (plain ANSI, no dependency) ----------
const on = process.stdout.isTTY && !process.env.NO_COLOR;
const paint = (code: string) => (s: string | number) => (on ? `\x1b[${code}m${s}\x1b[0m` : String(s));
export const c = {
  bold: paint("1"),
  dim: paint("2"),
  red: paint("31"),
  green: paint("32"),
  yellow: paint("33"),
  blue: paint("34"),
  magenta: paint("35"),
  cyan: paint("36"),
};

// ---------- amounts ----------
/** "1000" or "12.5" USDC -> base units. */
export function parseUsdc(s: string): bigint {
  const m = /^(\d+)(?:\.(\d{1,6}))?$/.exec(s.trim());
  if (!m) throw new Error(`not an amount: ${s}`);
  return BigInt(m[1]) * USDC + BigInt((m[2] ?? "").padEnd(6, "0"));
}
/** base units -> "1,000.5" (trailing zeros dropped). */
export function fmt(x: bigint | BN | number): string {
  const v = BigInt(x.toString());
  const neg = v < 0n;
  const a = neg ? -v : v;
  const int = (a / USDC).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const frac = (a % USDC).toString().padStart(6, "0").replace(/0+$/, "");
  return (neg ? "-" : "") + int + (frac ? "." + frac : "");
}
export const le64 = (x: bigint) => {
  const b = Buffer.alloc(8);
  b.writeBigUInt64LE(x);
  return b;
};

// ---------- keys ----------
export function loadKeypair(file: string): Keypair {
  return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(file, "utf8"))));
}
export const ACTORS = ["admin", "attestor", "member1", "member2", "member3", "borrower", "investor1", "investor2"] as const;
export type ActorName = (typeof ACTORS)[number];

/** Actor keypair from ~/.config/solana/acp-demo/<name>.json (created on first use, never in the repo). */
export function actor(name: ActorName): Keypair {
  fs.mkdirSync(ACTOR_DIR, { recursive: true, mode: 0o700 });
  const file = path.join(ACTOR_DIR, `${name}.json`);
  if (!fs.existsSync(file)) {
    fs.writeFileSync(file, JSON.stringify(Array.from(Keypair.generate().secretKey)), { mode: 0o600 });
  }
  return loadKeypair(file);
}
export function actors(): Record<ActorName, Keypair> {
  return Object.fromEntries(ACTORS.map((n) => [n, actor(n)])) as Record<ActorName, Keypair>;
}
export function nameOf(key: PublicKey): string {
  for (const n of ACTORS) if (actor(n).publicKey.equals(key)) return n;
  if (fs.existsSync(FUNDER_PATH) && loadKeypair(FUNDER_PATH).publicKey.equals(key)) return "funder";
  return key.toBase58().slice(0, 4) + ".." + key.toBase58().slice(-4);
}

// ---------- program ----------
export function connect() {
  const connection = new Connection(RPC, "confirmed");
  const funder = loadKeypair(FUNDER_PATH);
  const provider = new AnchorProvider(connection, new Wallet(funder), { commitment: "confirmed" });
  const program = new Program<AttestedCreditPool>(idl as AttestedCreditPool, provider);
  return { connection, funder, program };
}
export type Ctx = ReturnType<typeof connect>;

/** Current demo pool id: --pool, else POOL_ID, else the last one created with `create-pool`. */
const CURRENT = path.join(ACTOR_DIR, "current-pool");
export function poolId(flag?: string): bigint {
  const v = flag ?? process.env.POOL_ID ?? (fs.existsSync(CURRENT) ? fs.readFileSync(CURRENT, "utf8").trim() : "");
  if (!v) throw new Error("no pool id: pass --pool <id> (or run `setup --pool <id>` first)");
  return BigInt(v);
}
export function setCurrentPool(id: bigint) {
  fs.writeFileSync(CURRENT, id.toString());
}
export const mintFile = (id: bigint) => path.join(ACTOR_DIR, `usdc-mint-pool-${id}.json`);
export function testMint(id: bigint): PublicKey {
  if (!fs.existsSync(mintFile(id))) throw new Error(`no test USDC mint for pool ${id}: run \`setup --pool ${id}\``);
  return loadKeypair(mintFile(id)).publicKey;
}

export function pdas(programId: PublicKey, id: bigint) {
  const admin = actor("admin").publicKey;
  const borrower = actor("borrower").publicKey;
  const [pool] = PublicKey.findProgramAddressSync([Buffer.from("pool"), admin.toBuffer(), le64(id)], programId);
  const [shareMint] = PublicKey.findProgramAddressSync([Buffer.from("shares"), pool.toBuffer()], programId);
  return {
    pool,
    shareMint,
    vault: (mint: PublicKey) => getAssociatedTokenAddressSync(mint, pool, true),
    loan: (nonce: bigint, who: PublicKey = borrower) =>
      PublicKey.findProgramAddressSync([Buffer.from("loan"), pool.toBuffer(), who.toBuffer(), le64(nonce)], programId)[0],
    evidence: (hash: Buffer) =>
      PublicKey.findProgramAddressSync([Buffer.from("evidence"), pool.toBuffer(), hash], programId)[0],
  };
}

/** Demo collateral documents for a loan; they name the borrower's wallet (README, attestor procedure). */
export function evidence(id: bigint, nonce: bigint): Buffer {
  const doc = `Demo collateral documents #${nonce}: warehouse receipt, owner wallet ${actor("borrower").publicKey.toBase58()}, pool ${id}`;
  return createHash("sha256").update(doc).digest();
}

export async function clockNow(connection: Connection): Promise<bigint> {
  const info = await connection.getAccountInfo(SYSVAR_CLOCK_PUBKEY, "confirmed");
  return info!.data.readBigInt64LE(32); // Clock: slot, epoch_start_timestamp, epoch, leader_schedule_epoch, unix_timestamp
}

export const explorerTx = (sig: string) => `https://explorer.solana.com/tx/${sig}?cluster=devnet`;
export const explorerAddr = (k: PublicKey) => `https://explorer.solana.com/address/${k.toBase58()}?cluster=devnet`;

// ---------- errors ----------
const ERRORS = new Map<number, { name: string; msg: string }>(
  (idl as any).errors.map((e: any) => [e.code, { name: e.name, msg: e.msg }]),
);
const ANCHOR: Record<number, string> = {
  2006: "ConstraintSeeds",
  2012: "ConstraintAddress",
  2014: "ConstraintTokenMint",
  2015: "ConstraintTokenOwner",
  3002: "AccountDiscriminatorMismatch",
  3007: "AccountOwnedByWrongProgram",
  3012: "AccountNotInitialized",
};
/** Turns a failed send into "6031 NotYetDue: Loan is not yet past its due date". */
export function explain(e: any, logs: string[] = []): string {
  const text = [e?.message ?? String(e), ...logs].join("\n");
  const m = /custom program error: 0x([0-9a-f]+)/i.exec(text) ?? /"Custom":\s*(\d+)/.exec(text);
  if (m) {
    const code = m[0].includes("0x") ? parseInt(m[1], 16) : Number(m[1]);
    const ours = ERRORS.get(code);
    if (ours) return `${code} ${ours.name}: ${ours.msg}`;
    if (ANCHOR[code]) return `${code} ${ANCHOR[code]} (Anchor)`;
    if (code === 0) return "0 AccountAlreadyInUse (System program: this account exists already)";
    return `custom error ${code}`;
  }
  const line = logs.find((l) => /Error|failed/.test(l));
  return line ?? (e?.message ?? String(e)).split("\n")[0];
}

/** Sends one transaction, the first signer pays the fee. Prints a green line or a red refusal. */
export async function send(
  ctx: Ctx,
  label: string,
  ixs: TransactionInstruction[],
  signers: Keypair[],
): Promise<string | null> {
  const tx = new Transaction().add(...ixs);
  tx.feePayer = signers[0].publicKey;
  process.stdout.write(`${c.cyan("->")} ${c.bold(label)} ${c.dim("signed by " + nameOf(signers[0].publicKey))}\n`);
  try {
    const sig = await sendAndConfirmTransaction(ctx.connection, tx, signers, { commitment: "confirmed" });
    console.log(`   ${c.green("ok")}  ${c.dim(explorerTx(sig))}`);
    return sig;
  } catch (e: any) {
    let logs: string[] = [];
    if (typeof e.getLogs === "function") logs = (await e.getLogs(ctx.connection).catch(() => [])) ?? [];
    console.log(`   ${c.red("refused")}  ${c.red(explain(e, logs))}`);
    process.exitCode = 1;
    return null;
  }
}
