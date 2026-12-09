/**
 * Devnet tests without spending SOL (SPEC-v2 REQ-193): read-only checks of the deployed program and a pool,
 * then the refusal checks by simulation (devnet-negative.ts). Prints PASS or FAIL lines and a summary; exit 1
 * on any FAIL. Nothing is signed for sending.
 *
 *   npm run test:devnet -- --pool 2                       devnet (RPC_URL=<dedicated RPC> avoids the public limit)
 *   RPC_URL=http://127.0.0.1:8899 ACP_V2_DIR=... npx tsx scripts/v2/devnet-check.ts --pool 1      local validator
 */
import { spawn } from "child_process";
import * as fs from "fs";
import * as path from "path";
import * as web3 from "@solana/web3.js";
import { actor, connect, DIR, loadState, pdas, toHex, RPC } from "./lib";

const ROOT = path.resolve(__dirname, "../..");
const LOADER = "BPFLoaderUpgradeab1e11111111111111111111111";
let failed = 0, passed = 0;
function check(ok: boolean, what: string, got: string) {
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}  (${got})`);
  if (ok) passed++; else failed++;
}

async function main() {
  const poolId = BigInt(process.argv.includes("--pool") ? process.argv[process.argv.indexOf("--pool") + 1] : loadState().poolId ?? "1");
  const s = loadState();
  // Read-only: no wallet is needed (a throwaway key stands in), and no key file is created.
  if (!fs.existsSync(path.join(DIR, "admin.json")) || !s.mint) {
    check(false, "the demo state names the pool's admin and mint", `no admin.json or mint in ${DIR}: set ACP_V2_DIR to the demo state folder`);
    return;
  }
  const ctx = connect(web3.Keypair.generate());
  const programId = ctx.program.programId;
  const P = pdas(programId, actor("admin").publicKey, poolId, new web3.PublicKey(s.mint!));
  console.log(`RPC ${RPC}\nprogram ${programId.toBase58()}, pool id ${poolId}: ${P.pool.toBase58()}\n`);
  (globalThis as any).Worker ??= class { constructor() { throw new Error("no Web Workers in Node"); } };
  (globalThis as any).self ??= globalThis;
  // @ts-ignore plain ESM, the same client the web page uses
  const B = await import("../../web/v2/client.bundle.js");
  const idl = (await import("../../web/v2/idl.json")).default;
  const client = B.makeClient(web3, idl, ctx.connection);

  const prog = await ctx.connection.getAccountInfo(programId, "confirmed");
  check(!!prog && prog.executable && prog.owner.toBase58() === LOADER, "program account is executable and owned by the upgradeable loader", prog ? `executable ${prog.executable}, owner ${prog.owner.toBase58().slice(0, 12)}..` : "no account");

  let pool: any = null;
  try { pool = await client.loadPool(P.pool); } catch (e: any) { /* reported below */ }
  check(!!pool, "the pool account exists and belongs to the program", pool ? `idle ${B.fmt(pool.idle)} USDC, lent ${B.fmt(pool.outstanding)} USDC, shares ${B.fmt(pool.shares)}` : "no pool at this address");
  if (!pool) {
    check(false, "read-only pool checks and refusal checks", "skipped: there is no pool");
    return;
  }

  const vault = BigInt((await ctx.connection.getTokenAccountBalance(pool.vault, "confirmed")).value.amount);
  check(vault >= pool.idle, "the vault holds at least the pool's idle USDC", `vault ${B.fmt(vault)}, idle ${B.fmt(pool.idle)}`);

  // A deposit landing between the two reads would look like a mismatch: read both once more before failing.
  let evs: any[] = [], tree: any, notes = -1;
  for (let i = 0; i < 2 && notes !== tree?.nextIndex; i++) {
    evs = await client.events(P.pool);
    tree = await client.loadTree(pool);
    notes = evs.filter((e: any) => e.name === "NoteCreated").length;
  }
  check(notes === tree.nextIndex, "the tree's next leaf index equals the NoteCreated events", `${notes} events, next index ${tree.nextIndex}`);

  // Each loan's note_posted flag must match its LoanNotePosted events (at most one per loan, REQ-133). A loan
  // without a note is not a failure: the auditor flags it (e2e's "sme-2" has none on purpose).
  const postedCount = new Map<string, number>();
  for (const e of evs.filter((e: any) => e.name === "LoanNotePosted")) postedCount.set(toHex(e.loanCommitment), (postedCount.get(toHex(e.loanCommitment)) ?? 0) + 1);
  const drawn = evs.filter((e: any) => e.name === "LoanDrawn").length;
  const records = await (ctx.program.account as any).loanRecord.all([{ memcmp: { offset: 8, bytes: P.pool.toBase58() } }]);
  const byKey = new Map<string, any>(records.map((r: any) => [toHex(Uint8Array.from(r.account.commitment)), r.account]));
  const bad = records.filter((r: any) => (postedCount.get(toHex(Uint8Array.from(r.account.commitment))) ?? 0) !== (r.account.notePosted ? 1 : 0)).length
    + [...postedCount.keys()].filter((k) => !byKey.has(k)).length;
  check(bad === 0 && records.length === drawn, "each loan's note_posted flag matches its LoanNotePosted events (at most one per loan)", `${records.length} loan accounts, ${drawn} LoanDrawn, ${bad} mismatched`);
  const noNote = records.filter((r: any) => !r.account.notePosted).map((r: any) => toHex(Uint8Array.from(r.account.commitment)).slice(0, 12) + "..");
  console.log(`INFO  ${noNote.length} of ${records.length} loans have no posted note; the auditor flags them${noNote.length ? `: ${noNote.join(", ")}` : ""}`);

  // Refusal checks by simulation, in a child process; only its PASS and FAIL lines are shown.
  const neg = await new Promise<{ status: number | null; out: string }>((resolve) => {
    const c = spawn(process.execPath, ["--import", "tsx", "scripts/v2/devnet-negative.ts", "--pool", poolId.toString()], { cwd: ROOT, env: process.env });
    let out = "";
    c.stdout.on("data", (d) => (out += d)); c.stderr.on("data", (d) => (out += d));
    c.on("close", (status) => resolve({ status, out }));
  });
  const lines = neg.out.split("\n").filter((l) => /^(PASS|FAIL)/.test(l));
  for (const l of lines) { console.log(l); if (l.startsWith("PASS")) passed++; else failed++; }
  if (neg.status !== 0 && !lines.some((l) => l.startsWith("FAIL"))) check(false, "refusal checks by simulation", `stopped: ${neg.out.split("\n").find((l) => l.trim())?.slice(0, 160) ?? "no output"}`);
  await B.zk.terminate?.();
}

main()
  .catch((e) => check(false, "devnet checks ran to the end", String(e?.message ?? e).split("\n")[0].slice(0, 200)))
  .finally(() => {
    console.log(`\n${passed} passed, ${failed} failed`);
    process.exit(failed ? 1 : 0);
  });
