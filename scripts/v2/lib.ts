/**
 * Shared client code for the v2 private pool (docs/SPEC-v2.md): connection, demo actors, PDAs,
 * instruction builders, event reading and proving. Secrets (note secrets, KYC secrets, viewing key)
 * live in ~/.config/solana/acp-demo/v2/, never in the repo.
 */
import { AnchorProvider, BN, EventParser, Program, Wallet, utils } from "@anchor-lang/core";
import { TOKEN_PROGRAM_ID, ASSOCIATED_TOKEN_PROGRAM_ID, getAssociatedTokenAddressSync } from "@solana/spl-token";
import {
  ComputeBudgetProgram,
  Connection,
  Ed25519Program,
  Keypair,
  PublicKey,
  SYSVAR_CLOCK_PUBKEY,
  SYSVAR_INSTRUCTIONS_PUBKEY,
  SystemProgram,
  Transaction,
  SendTransactionError,
  TransactionInstruction,
} from "@solana/web3.js";
import nacl from "tweetnacl";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import idl from "../../target/idl/private_credit_pool.json";
import type { PrivateCreditPool } from "../../target/types/private_credit_pool";
// @ts-ignore plain ESM shared with the browser
import * as zk from "../../zk/client/core.mjs";
// @ts-ignore
import { encrypt, decrypt, pubkeyOf, toHex, fromHex } from "../../zk/scripts/notecrypt.mjs";

export { BN, zk, encrypt, decrypt, pubkeyOf, toHex, fromHex };
export const RPC = process.env.RPC_URL ?? "https://api.devnet.solana.com";
export const FUNDER_PATH = process.env.FUNDER_KEYPAIR ?? path.join(os.homedir(), ".config/solana/turbin3.json");
export const DIR = process.env.ACP_V2_DIR ?? path.join(os.homedir(), ".config/solana/acp-demo/v2");
export const USDC = 1_000_000n;
export const ROOT = path.resolve(__dirname, "../..");
export const KEYS = { draw: [`${ROOT}/zk/keys/draw.wasm`, `${ROOT}/zk/keys/draw_final.zkey`], withdraw: [`${ROOT}/zk/keys/withdraw.wasm`, `${ROOT}/zk/keys/withdraw_final.zkey`] };

export const fmt = (x: bigint | number | string) => {
  const v = BigInt(x.toString());
  const frac = (v % USDC).toString().padStart(6, "0").replace(/0+$/, "");
  return (v / USDC).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (frac ? "." + frac : "");
};
export const explorerTx = (sig: string) => `https://explorer.solana.com/tx/${sig}?cluster=devnet`;
export const explorerAddr = (k: PublicKey) => `https://explorer.solana.com/address/${k.toBase58()}?cluster=devnet`;
const le64 = (x: bigint) => { const b = Buffer.alloc(8); b.writeBigUInt64LE(x); return b; };
const le32 = (x: number) => { const b = Buffer.alloc(4); b.writeUInt32LE(x); return b; };
export const arr = (b: Uint8Array) => Array.from(b);

// ---------- keys and state (outside the repo) ----------
export function loadKeypair(file: string): Keypair {
  return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(file, "utf8"))));
}
export const ACTORS = ["admin", "relayer", "attestor", "investor1", "investor2", "auditor"] as const;
export type ActorName = (typeof ACTORS)[number];
export function keyAt(name: string): Keypair {
  fs.mkdirSync(DIR, { recursive: true, mode: 0o700 });
  const file = path.join(DIR, `${name}.json`);
  if (!fs.existsSync(file)) fs.writeFileSync(file, JSON.stringify(Array.from(Keypair.generate().secretKey)), { mode: 0o600 });
  return loadKeypair(file);
}
export const actor = (n: ActorName) => keyAt(n);

export type NoteRec = { label: string; pool: string; shares: string; n: string; r: string; inner: string; commitment: string; spent?: boolean };
export type LoanRec = { label: string; pool: string; commitment: string; attCommitment: string; amount: string; collateral: string; rateBps: number; borrowerId: string; attSalt: string; loanSalt: string; payout: string; repaid?: boolean };
export type State = {
  poolId?: string; mint?: string; viewingSecret: string; auditorX25519Secret: string;
  kyc: string[]; notes: NoteRec[]; loans: LoanRec[]; payouts: number;
};
const STATE = path.join(DIR, "state.json");
export function loadState(): State {
  if (fs.existsSync(STATE)) return JSON.parse(fs.readFileSync(STATE, "utf8"));
  const rnd = () => toHex(nacl.randomBytes(32));
  return { viewingSecret: rnd(), auditorX25519Secret: rnd(), kyc: [zk.hex(zk.be32(zk.randomField())), zk.hex(zk.be32(zk.randomField()))], notes: [], loans: [], payouts: 0 };
}
export function saveState(s: State) {
  fs.mkdirSync(DIR, { recursive: true, mode: 0o700 });
  fs.writeFileSync(STATE, JSON.stringify(s, null, 1), { mode: 0o600 });
}
/** A fresh one-time payout owner (no SOL, no history). */
export function freshPayout(s: State): Keypair {
  s.payouts += 1;
  saveState(s);
  return keyAt(`payout-${s.payouts}`);
}

// ---------- program ----------
export function connect(payer?: Keypair) {
  const connection = new Connection(RPC, "confirmed");
  const funder = payer ?? loadKeypair(FUNDER_PATH);
  const provider = new AnchorProvider(connection, new Wallet(funder), { commitment: "confirmed" });
  const program = new Program<PrivateCreditPool>(idl as PrivateCreditPool, provider);
  return { connection, funder, program };
}
export type Ctx = ReturnType<typeof connect>;

export function pdas(programId: PublicKey, admin: PublicKey, id: bigint, mint: PublicKey) {
  const f = (seeds: Buffer[]) => PublicKey.findProgramAddressSync(seeds, programId)[0];
  const pool = f([Buffer.from("ppool"), admin.toBuffer(), le64(id)]);
  return {
    pool,
    tree: f([Buffer.from("tree"), pool.toBuffer()]),
    vault: getAssociatedTokenAddressSync(mint, pool, true),
    loan: (c: Uint8Array) => f([Buffer.from("loan"), pool.toBuffer(), Buffer.from(c)]),
    att: (c: Uint8Array) => f([Buffer.from("att"), pool.toBuffer(), Buffer.from(c)]),
    nullifier: (nh: Uint8Array) => f([Buffer.from("nullifier"), pool.toBuffer(), Buffer.from(nh)]),
    grant: (auditor: PublicKey) => f([Buffer.from("grant"), pool.toBuffer(), auditor.toBuffer()]),
    audit: (i: number) => f([Buffer.from("audit"), pool.toBuffer(), le32(i)]),
  };
}
export type Pdas = ReturnType<typeof pdas>;
export const ata = (mint: PublicKey, owner: PublicKey) => getAssociatedTokenAddressSync(mint, owner, true);

export async function clockNow(connection: Connection): Promise<bigint> {
  const info = await connection.getAccountInfo(SYSVAR_CLOCK_PUBKEY, "confirmed");
  return info!.data.readBigInt64LE(32);
}

// ---------- errors ----------
const ERRORS = new Map<number, string>((idl as any).errors.map((e: any) => [e.code, e.name]));
export function explain(e: any, logs: string[] = []): string {
  const text = [e?.message ?? String(e), ...(e?.logs ?? []), ...logs].join("\n");
  // The system program's "custom error 1" is not ours: say plainly that a paying account is out of SOL.
  const low = /insufficient lamports[^\n]*/i.exec(text) ?? /Attempt to debit an account but found no record of a prior credit/i.exec(text);
  if (low) return `an account that pays fees or rent has too little SOL (${low[0].slice(0, 120)})`;
  const m = /custom program error: 0x([0-9a-f]+)/i.exec(text) ?? /"Custom":\s*(\d+)/.exec(text);
  if (m) {
    const code = m[0].includes("0x") ? parseInt(m[1], 16) : Number(m[1]);
    return `${code} ${ERRORS.get(code) ?? (code === 0 ? "AccountAlreadyInUse" : "")}`.trim();
  }
  return (logs.find((l) => /Error|failed/.test(l)) ?? text.split("\n")[0]).slice(0, 300);
}

/** True for a failure to reach the RPC or a rate limit (worth one more try), not an answer from it. */
const isTransient = (e: any) => /fetch failed|ECONNRESET|ECONNREFUSED|socket hang up|other side closed|ETIMEDOUT|UND_ERR|429|Too many requests/i.test(String(e?.message ?? e) + String(e?.cause?.message ?? "") + String(e?.cause?.code ?? ""));

/**
 * Sends one legacy transaction; the first signer pays. Returns the signature or throws (REQ-188).
 * Reads (the blockhash) are retried on a network error or a 429. The transaction itself is sent ONCE:
 * its signature is known before sending, so if the answer is lost the error says "status unknown,
 * check <sig>" instead of sending again (a second send of a draw could land twice in a new blockhash).
 */
export async function send(ctx: Ctx, label: string, ixs: TransactionInstruction[], signers: Keypair[]): Promise<{ sig: string; size: number }> {
  const tx = new Transaction().add(...ixs);
  tx.feePayer = signers[0].publicKey;
  let bh: { blockhash: string; lastValidBlockHeight: number } | undefined;
  for (let i = 0; !bh; i++) {
    try { bh = await ctx.connection.getLatestBlockhash("confirmed"); }
    catch (e) { if (i >= 3 || !isTransient(e)) throw new Error(`${label}: could not read a blockhash: ${String((e as any)?.message ?? e)}`); await new Promise((r) => setTimeout(r, 500 * 2 ** i)); }
  }
  tx.recentBlockhash = bh.blockhash;
  tx.sign(...signers);
  const raw = tx.serialize();
  const size = raw.length;
  const sig = utils.bytes.bs58.encode(tx.signature!);
  const unknown = (e: any) => new Error(`${label}: status unknown, check ${sig} (${String(e?.message ?? e).slice(0, 120)}); not sent again`);
  try {
    await ctx.connection.sendRawTransaction(raw, { preflightCommitment: "confirmed" });
  } catch (e: any) {
    // An RPC answer (preflight refusal) is a SendTransactionError, also from another copy of web3.js.
    if (!(e instanceof SendTransactionError || e?.name === "SendTransactionError")) throw unknown(e); // no answer: it may have landed
    const logs: string[] = e.logs ?? (await e.getLogs?.(ctx.connection)?.catch(() => [])) ?? [];
    throw new Error(`${label} refused: ${explain(e, logs)}`);
  }
  let res;
  try {
    res = await ctx.connection.confirmTransaction({ signature: sig, ...bh }, "confirmed");
  } catch (e) {
    throw unknown(e);
  }
  if (res.value.err) {
    const t = await ctx.connection.getTransaction(sig, { commitment: "confirmed", maxSupportedTransactionVersion: 0 }).catch(() => null);
    throw new Error(`${label} refused: ${explain({ message: JSON.stringify(res.value.err) }, t?.meta?.logMessages ?? [])}`);
  }
  console.log(`  ok  ${label} (${size} bytes)  ${explorerTx(sig)}`);
  return { sig, size };
}

// ---------- instruction builders (every account named, nothing resolved implicitly) ----------
export type Proof = { a: Uint8Array; b: Uint8Array; c: Uint8Array };
const proofArg = (p: Proof) => ({ a: arr(p.a), b: arr(p.b), c: arr(p.c) });
export const cuIx = (units: number) => ComputeBudgetProgram.setComputeUnitLimit({ units });

/** `expectedShares`: the shares the note commits to (REQ-155); the program refuses the deposit if it computes others. */
export function ixDeposit(ctx: Ctx, P: Pdas, mint: PublicKey, investor: PublicKey, amount: bigint, inner: Uint8Array, note: Uint8Array, expectedShares: bigint) {
  return ctx.program.methods.deposit(new BN(amount.toString()), arr(inner), Buffer.from(note), new BN(expectedShares.toString())).accountsPartial({
    investor, pool: P.pool, tree: P.tree, usdcMint: mint, vault: P.vault, investorUsdc: ata(mint, investor), tokenProgram: TOKEN_PROGRAM_ID,
  }).instruction();
}

/** The attestor's off-chain signature over the 80-byte message (SPEC 2.3), as the precompile ix. */
export function attestationIx(attestor: Keypair, msg: Uint8Array) {
  const signature = nacl.sign.detached(msg, attestor.secretKey);
  return Ed25519Program.createInstructionWithPublicKey({ publicKey: attestor.publicKey.toBytes(), message: msg, signature });
}

export function ixDraw(ctx: Ctx, P: Pdas, mint: PublicKey, relayer: PublicKey, a: { proof: Proof; amount: bigint; loanCommitment: Uint8Array; attCommitment: Uint8Array; recipientUsdc: PublicKey }) {
  return ctx.program.methods.drawLoan(proofArg(a.proof), new BN(a.amount.toString()), arr(a.loanCommitment), arr(a.attCommitment)).accountsPartial({
    relayer, pool: P.pool, loan: P.loan(a.loanCommitment), attestation: P.att(a.attCommitment), usdcMint: mint, vault: P.vault,
    recipientUsdc: a.recipientUsdc, instructions: SYSVAR_INSTRUCTIONS_PUBKEY, tokenProgram: TOKEN_PROGRAM_ID, systemProgram: SystemProgram.programId,
  }).instruction();
}

export function ixPostNote(ctx: Ctx, P: Pdas, relayer: PublicKey, loanCommitment: Uint8Array, note: Uint8Array) {
  return ctx.program.methods.postLoanNote(Buffer.from(note)).accountsPartial({ relayer, pool: P.pool, loan: P.loan(loanCommitment) }).instruction();
}

export function ixRepay(ctx: Ctx, P: Pdas, mint: PublicKey, payer: PublicKey, loanCommitment: Uint8Array, amount: bigint) {
  return ctx.program.methods.repayLoan(new BN(amount.toString())).accountsPartial({
    payer, pool: P.pool, loan: P.loan(loanCommitment), usdcMint: mint, vault: P.vault, payerUsdc: ata(mint, payer), tokenProgram: TOKEN_PROGRAM_ID,
  }).instruction();
}

export type WithdrawReq = { proof: Proof; root: Uint8Array; nullifierHash: Uint8Array; w: bigint; changeCommitment: Uint8Array; fee: bigint; recipientUsdc: PublicKey; feeUsdc: PublicKey; note: Uint8Array };
export function ixWithdraw(ctx: Ctx, P: Pdas, mint: PublicKey, submitter: PublicKey, r: WithdrawReq) {
  return ctx.program.methods.withdraw(proofArg(r.proof), arr(r.root), arr(r.nullifierHash), new BN(r.w.toString()), arr(r.changeCommitment), new BN(r.fee.toString()), Buffer.from(r.note)).accountsPartial({
    submitter, pool: P.pool, tree: P.tree, nullifier: P.nullifier(r.nullifierHash), usdcMint: mint, vault: P.vault,
    recipientUsdc: r.recipientUsdc, feeUsdc: r.feeUsdc, tokenProgram: TOKEN_PROGRAM_ID, systemProgram: SystemProgram.programId,
  }).instruction();
}

export const ATA_PROGRAM = ASSOCIATED_TOKEN_PROGRAM_ID;

// ---------- reading the chain ----------
/** Every log line of every transaction that touched `addr`, oldest first. */
export async function logsOf(connection: Connection, addr: PublicKey): Promise<string[][]> {
  const sigs: string[] = [];
  let before: string | undefined;
  for (;;) {
    const page = await connection.getSignaturesForAddress(addr, { before, limit: 1000 }, "confirmed");
    sigs.push(...page.filter((s) => !s.err).map((s) => s.signature));
    if (page.length < 1000) break;
    before = page[page.length - 1].signature;
  }
  const out: string[][] = [];
  for (const sig of sigs.reverse()) {
    const tx = await connection.getTransaction(sig, { commitment: "confirmed", maxSupportedTransactionVersion: 0 });
    out.push(tx?.meta?.logMessages ?? []);
  }
  return out;
}

/** NoteCreated commitments of a pool in leaf order: the client's mirror of the on-chain tree. */
export function leavesFrom(ctx: Ctx, pool: PublicKey, logs: string[][]): bigint[] {
  const parser = new EventParser(ctx.program.programId, ctx.program.coder);
  const leaves: bigint[] = [];
  for (const l of logs) for (const ev of parser.parseLogs(l)) {
    if (ev.name === "noteCreated" && (ev.data.pool as PublicKey).equals(pool)) leaves[ev.data.leafIndex as number] = zk.fromBe(ev.data.commitment as number[]);
  }
  return leaves;
}
