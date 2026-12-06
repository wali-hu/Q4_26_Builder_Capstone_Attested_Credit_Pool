/**
 * What an outside observer sees for one private pool: only public chain data (no state file, no
 * keys). For every successful transaction that touched the pool: time, the signer that paid the fee,
 * the other signers, and the program events with their public fields. Prints a markdown table.
 *   npx tsx scripts/v2/observer.ts <pool address> [rpc]
 */
import * as web3 from "@solana/web3.js";
import * as fs from "fs";
import * as path from "path";
// @ts-ignore plain ESM, the same client the web page uses
import { makeClient } from "../../web/v2/client.mjs";

const short = (s: string) => `${s.slice(0, 6)}..${s.slice(-4)}`;
const hex = (b: Uint8Array) => Buffer.from(b).toString("hex");
const usdc = (v: bigint) => (Number(v) / 1e6).toLocaleString("en-US");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function describe(e: any): string {
  switch (e.name) {
    case "NoteCreated": return `NoteCreated leaf ${e.leafIndex}, commitment ${hex(e.commitment).slice(0, 10)}.., ciphertext ${e.note.length} B`;
    case "NoteSpent": return `NoteSpent nullifier ${hex(e.nullifierHash).slice(0, 10)}.., ${usdc(e.withdrawShares)} shares, payout ${usdc(e.payout)} USDC`;
    case "LoanDrawn": return `LoanDrawn ${usdc(e.amount)} USDC, loan ${hex(e.loanCommitment).slice(0, 10)}.., due ${new Date(Number(e.dueAt) * 1000).toISOString().slice(0, 10)}`;
    case "LoanNotePosted": return `LoanNotePosted loan ${hex(e.loanCommitment).slice(0, 10)}.., ciphertext ${e.note.length} B`;
    case "AuditorGranted": return `AuditorGranted to ${short(e.auditor.toBase58())}`;
    default: return e.name;
  }
}

async function main() {
  const [poolArg, rpc = process.env.RPC_URL ?? "https://api.devnet.solana.com"] = process.argv.slice(2);
  if (!poolArg) throw new Error("usage: observer.ts <pool address> [rpc]");
  const connection = new web3.Connection(rpc, "confirmed");
  const idl = JSON.parse(fs.readFileSync(path.join(__dirname, "../../web/v2/idl.json"), "utf8"));
  const client = makeClient(web3, idl, connection);
  const pool = new web3.PublicKey(poolArg);
  const s = await client.loadPool(pool);
  console.log(`pool ${pool.toBase58()} (program ${idl.address})`);
  console.log(`public state: idle ${usdc(s.idle)} USDC, outstanding ${usdc(s.outstanding)} USDC, shares ${usdc(s.shares)}, max LTV ${s.maxLtvBps} bps, audits ${s.auditCount}\n`);

  const events = await client.events(pool);
  const bySig = new Map<string, any[]>();
  for (const e of events) bySig.set(e.signature, [...(bySig.get(e.signature) ?? []), e]);
  const sigs = (await connection.getSignaturesForAddress(pool, { limit: 1000 }, "confirmed")).filter((x) => !x.err).reverse();

  console.log("| time (UTC) | fee payer | other signers | instruction | public events |");
  console.log("|---|---|---|---|---|");
  for (const { signature, blockTime } of sigs) {
    await sleep(200);
    const tx = await connection.getTransaction(signature, { commitment: "confirmed", maxSupportedTransactionVersion: 0 });
    const msg: any = tx!.transaction.message;
    const keys: web3.PublicKey[] = msg.staticAccountKeys ?? msg.accountKeys;
    const nSign = msg.header.numRequiredSignatures;
    const signers = keys.slice(0, nSign).map((k) => short(k.toBase58()));
    const ixName = (tx!.meta?.logMessages ?? []).find((l) => l.startsWith("Program log: Instruction: "))?.slice(26) ?? "-";
    const evs = (bySig.get(signature) ?? []).map(describe).join("; ") || "-";
    const t = blockTime ? new Date(blockTime * 1000).toISOString().slice(11, 19) : "-";
    console.log(`| ${t} | ${signers[0]} | ${signers.slice(1).join(", ") || "-"} | ${ixName} | ${evs} |`);
  }
}

main().catch((e) => { console.error("FAIL", e.message ?? e); process.exit(1); });
