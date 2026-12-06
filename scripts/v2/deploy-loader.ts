/**
 * Deploys an SBPF v3 program through the upgradeable loader (loader v3) with raw instructions.
 * Why: devnet (Agave 4.5) only accepts new SBPF v3 programs (SIMD-0500), and solana-cli 3.0.x cannot
 * parse the new v3 ELF header, so `solana program deploy` refuses before uploading. Here the ELF is
 * checked only by the cluster, in the final DeployWithMaxDataLen instruction.
 *   npx tsx scripts/v2/deploy-loader.ts <program.so> <program-keypair.json> [payer.json] [rpc]
 *   BUFFER=<pubkey> ... resumes an upload into an existing buffer whose authority is the payer.
 * If the program already exists, the same upload is followed by an Upgrade (the payer must be the
 * upgrade authority); when the new ELF is larger, the program data is extended in the same transaction.
 * Every variant is simulated first and only one that simulates cleanly is sent.
 * Steps: create + InitializeBuffer, Write in 1000-byte chunks (only the chunks that differ, so a
 * rate-limited run can be resumed), read the buffer back and compare byte for byte, then
 * DeployWithMaxDataLen (the buffer's lamports return to the payer).
 */
import {
  ComputeBudgetProgram, Connection, Keypair, PublicKey, SystemProgram, SYSVAR_CLOCK_PUBKEY,
  SYSVAR_RENT_PUBKEY, Transaction, TransactionInstruction,
} from "@solana/web3.js";
import * as fs from "fs";

const LOADER = new PublicKey("BPFLoaderUpgradeab1e11111111111111111111111");
const BUFFER_META = 37; // enum tag u32 + Option<authority> (1 + 32)
const CHUNK = 1000;
const PROGRAMDATA_META = 45; // enum tag u32 + slot u64 + Option<authority> (1 + 32)
const load = (f: string) => Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(f, "utf8"))));
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function sendAll(c: Connection, txs: Transaction[], what: string) {
  const sigs: string[] = [];
  const BATCH = 8;
  for (let i = 0; i < txs.length; i += BATCH) {
    const batch = txs.slice(i, i + BATCH);
    let pending = batch.map((t) => t);
    for (let attempt = 0; pending.length && attempt < 5; attempt++) {
      const { blockhash } = await c.getLatestBlockhash("confirmed");
      const sent: { t: Transaction; sig: string }[] = [];
      for (const t of pending) {
        t.recentBlockhash = blockhash;
        sent.push({ t, sig: await c.sendRawTransaction(sign(t), { skipPreflight: true }) });
        await sleep(150);
      }
      for (let k = 0; k < 40; k++) {
        await sleep(750);
        const st = await c.getSignatureStatuses(sent.map((s) => s.sig));
        if (st.value.every((v) => v && (v.err || v.confirmationStatus !== "processed"))) break;
      }
      const st = await c.getSignatureStatuses(sent.map((s) => s.sig));
      st.value.forEach((v, j) => { if (v?.err) throw new Error(`${what}: ${sent[j].sig} ${JSON.stringify(v.err)}`); });
      sigs.push(...sent.filter((_, j) => st.value[j]).map((s) => s.sig));
      pending = sent.filter((_, j) => !st.value[j]).map((s) => s.t);
    }
    if (pending.length) throw new Error(`${what}: ${pending.length} txs not landed`);
    process.stdout.write(`\r${what}: ${Math.min(i + BATCH, txs.length)}/${txs.length}`);
  }
  process.stdout.write("\n");
  return sigs;
}

const signers = new Map<Transaction, Keypair[]>();
function sign(t: Transaction) { t.sign(...signers.get(t)!); return t.serialize(); }

async function main() {
  const [so, progKp, payerKp = `${process.env.HOME}/.config/solana/turbin3.json`, rpc = "https://api.devnet.solana.com"] = process.argv.slice(2);
  if (!so || !progKp) throw new Error("usage: deploy-loader.ts <program.so> <program-keypair.json> [payer.json] [rpc]");
  const c = new Connection(rpc, "confirmed");
  const payer = load(payerKp), prog = load(progKp);
  const resume = process.env.BUFFER ? new PublicKey(process.env.BUFFER) : null;
  const bufferKp = Keypair.generate();
  const buffer = { publicKey: resume ?? bufferKp.publicKey };
  const elf = fs.readFileSync(so);
  const upgrade = !!(await c.getAccountInfo(prog.publicKey));
  const [programData] = PublicKey.findProgramAddressSync([prog.publicKey.toBuffer()], LOADER);
  if (upgrade) {
    const pd = await c.getAccountInfo(programData);
    const auth = pd!.data[12] === 1 ? new PublicKey(pd!.data.subarray(13, 45)) : null;
    if (!auth || !auth.equals(payer.publicKey)) throw new Error(`upgrade authority is ${auth?.toBase58() ?? "none"}, not the payer`);
    console.log(`upgrade: program data holds ${pd!.data.length - PROGRAMDATA_META} bytes`);
  }
  console.log(`program ${prog.publicKey}\nbuffer  ${buffer.publicKey}\nelf     ${elf.length} bytes, e_flags ${elf.readUInt32LE(48)}`);
  console.log(`payer balance before: ${(await c.getBalance(payer.publicKey)) / 1e9} SOL`);

  const init = new Transaction({ feePayer: payer.publicKey }).add(
    SystemProgram.createAccount({ fromPubkey: payer.publicKey, newAccountPubkey: buffer.publicKey, programId: LOADER,
      space: BUFFER_META + elf.length, lamports: await c.getMinimumBalanceForRentExemption(BUFFER_META + elf.length) }),
    new TransactionInstruction({ programId: LOADER, data: Buffer.from([0, 0, 0, 0]), keys: [
      { pubkey: buffer.publicKey, isSigner: false, isWritable: true },
      { pubkey: payer.publicKey, isSigner: false, isWritable: false }] }));
  signers.set(init, [payer, bufferKp]);
  if (!resume) console.log("init buffer:", (await sendAll(c, [init], "init"))[0]);

  const have = resume ? (await c.getAccountInfo(resume))!.data.subarray(BUFFER_META) : Buffer.alloc(0);
  if (resume && have.length !== elf.length) throw new Error(`buffer holds ${have.length} bytes, the .so is ${elf.length}`);
  const writes: Transaction[] = [];
  for (let off = 0; off < elf.length; off += CHUNK) {
    const bytes = elf.subarray(off, off + CHUNK);
    if (resume && Buffer.from(have.subarray(off, off + CHUNK)).equals(bytes)) continue;
    const data = Buffer.alloc(4 + 4 + 8 + bytes.length);
    data.writeUInt32LE(1, 0); data.writeUInt32LE(off, 4); data.writeBigUInt64LE(BigInt(bytes.length), 8); bytes.copy(data, 16);
    const t = new Transaction({ feePayer: payer.publicKey }).add(new TransactionInstruction({ programId: LOADER, data, keys: [
      { pubkey: buffer.publicKey, isSigner: false, isWritable: true },
      { pubkey: payer.publicKey, isSigner: true, isWritable: false }] }));
    signers.set(t, [payer]);
    writes.push(t);
  }
  console.log(`chunks to write: ${writes.length}`);
  await sendAll(c, writes, "write");

  const onChain = (await c.getAccountInfo(buffer.publicKey))!.data.subarray(BUFFER_META);
  if (!Buffer.from(onChain).equals(elf)) throw new Error("buffer content differs from the .so; not deploying");
  console.log("buffer matches the .so byte for byte");

  if (upgrade) return doUpgrade(c, payer, prog.publicKey, programData, buffer.publicKey, elf.length);

  const data = Buffer.alloc(12); data.writeUInt32LE(2, 0); data.writeBigUInt64LE(BigInt(elf.length), 4);
  const deploy = new Transaction({ feePayer: payer.publicKey }).add(
    ComputeBudgetProgram.setComputeUnitLimit({ units: 1_400_000 }),
    SystemProgram.createAccount({ fromPubkey: payer.publicKey, newAccountPubkey: prog.publicKey, programId: LOADER,
      space: 36, lamports: await c.getMinimumBalanceForRentExemption(36) }),
    new TransactionInstruction({ programId: LOADER, data, keys: [
      { pubkey: payer.publicKey, isSigner: true, isWritable: true }, { pubkey: programData, isSigner: false, isWritable: true },
      { pubkey: prog.publicKey, isSigner: false, isWritable: true }, { pubkey: buffer.publicKey, isSigner: false, isWritable: true },
      { pubkey: SYSVAR_RENT_PUBKEY, isSigner: false, isWritable: false }, { pubkey: SYSVAR_CLOCK_PUBKEY, isSigner: false, isWritable: false },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false }, { pubkey: payer.publicKey, isSigner: true, isWritable: false }] }));
  deploy.recentBlockhash = (await c.getLatestBlockhash()).blockhash;
  deploy.sign(payer, prog);
  const sim = await c.simulateTransaction(deploy);
  if (sim.value.err) {
    console.log("deploy simulation failed:", JSON.stringify(sim.value.err), "\n" + (sim.value.logs ?? []).join("\n"));
    console.log(`buffer ${buffer.publicKey} left open; close it with: solana -u d program close ${buffer.publicKey} --keypair <payer.json> --bypass-warning`);
    process.exit(1);
  }
  signers.set(deploy, [payer, prog]);
  console.log("deploy:", (await sendAll(c, [deploy], "deploy"))[0]);
  console.log(`payer balance after: ${(await c.getBalance(payer.publicKey)) / 1e9} SOL`);
}

/** Upgrade (loader ix 3), with an extension first if the ELF outgrew the program data. */
async function doUpgrade(c: Connection, payer: Keypair, program: PublicKey, programData: PublicKey, buffer: PublicKey, elfLen: number) {
  const have = (await c.getAccountInfo(programData))!.data.length - PROGRAMDATA_META;
  const grow = Math.max(0, elfLen - have);
  const w = (pubkey: PublicKey, isSigner = false) => ({ pubkey, isSigner, isWritable: true });
  const r = (pubkey: PublicKey, isSigner = false) => ({ pubkey, isSigner, isWritable: false });
  const ext = (tag: number, keys: any[]) => { const d = Buffer.alloc(8); d.writeUInt32LE(tag, 0); d.writeUInt32LE(grow, 4); return new TransactionInstruction({ programId: LOADER, data: d, keys }); };
  const up = new TransactionInstruction({ programId: LOADER, data: Buffer.from([3, 0, 0, 0]), keys: [
    w(programData), w(program), w(buffer), w(payer.publicKey), r(SYSVAR_RENT_PUBKEY), r(SYSVAR_CLOCK_PUBKEY), r(payer.publicKey, true)] });
  const variants: [string, TransactionInstruction[]][] = [["upgrade", [up]]];
  if (grow > 0) {
    variants.push([`ExtendProgramChecked +${grow} B, upgrade`, [ext(9, [w(programData), w(program), r(payer.publicKey, true), r(SystemProgram.programId), w(payer.publicKey, true)]), up]]);
    variants.push([`ExtendProgram +${grow} B, upgrade`, [ext(6, [w(programData), w(program), r(SystemProgram.programId), w(payer.publicKey, true)]), up]]);
  }
  for (const [name, ixs] of variants) {
    const t = new Transaction({ feePayer: payer.publicKey }).add(ComputeBudgetProgram.setComputeUnitLimit({ units: 1_400_000 }), ...ixs);
    t.recentBlockhash = (await c.getLatestBlockhash()).blockhash;
    t.sign(payer);
    const sim = await c.simulateTransaction(t);
    if (sim.value.err) { console.log(`simulated "${name}": ${JSON.stringify(sim.value.err)} ${(sim.value.logs ?? []).filter((l) => /rror|fail|too small|invalid/i.test(l)).slice(-2).join(" | ")}`); continue; }
    signers.set(t, [payer]);
    console.log(`${name}:`, (await sendAll(c, [t], name))[0]);
    console.log(`payer balance after: ${(await c.getBalance(payer.publicKey)) / 1e9} SOL`);
    return;
  }
  console.log(`no upgrade variant simulated cleanly; buffer ${buffer} left open (close it with solana program close)`);
  process.exit(1);
}

main().catch((e) => { console.error("FAIL", e.message ?? e); process.exit(1); });
