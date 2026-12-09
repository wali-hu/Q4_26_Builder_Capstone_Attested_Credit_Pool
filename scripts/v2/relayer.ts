/**
 * The fund relayer (SPEC-v2 2.1, 2.6). It is the only signer of a draw and pays its fee, so a
 * borrower never needs a wallet; it also submits withdrawals for a fee, so the withdrawer's wallet
 * never appears. The proof is checked on-chain. Before it signs a draw, the relayer (the fund) opens
 * the encrypted loan note with the viewing key and checks it is the loan being proved and within the
 * fund's rate policy (SPEC-v2 section 1: the fund reviews the plaintext before the relayer submits).
 * A fresh payout token account is created inside the same transaction, so a request that fails costs
 * the relayer nothing.
 *
 * Draw and loan note are two transactions. So that no loan stays without its note (SPEC-v2 REQ-194), the
 * reviewed note is written to a journal file before the draw is sent, and a loop posts the note of any loan
 * that exists without one (at start and every 5 s).
 *
 *   npx tsx scripts/v2/relayer.ts serve [--port 8787]    HTTP for the web UI (POST /draw, /withdraw)
 *
 * Env: POOL_ID, MINT (else the demo state), RPC_URL, RELAYER_MIN_FEE (base units, default 0.1 USDC),
 * RELAYER_MIN_RATE_BPS (default 100), RELAYER_ORIGINS (CORS, default the local web page).
 * Keys: ~/.config/solana/acp-demo/v2/relayer.json; the viewing secret from the demo state.
 */
import { PublicKey, Ed25519Program, Keypair } from "@solana/web3.js";
import { createAssociatedTokenAccountIdempotentInstruction } from "@solana/spl-token";
import * as fs from "fs";
import * as http from "http";
import * as path from "path";
import { actor, ata, connect, cuIx, Ctx, decrypt, DIR, ixDraw, ixPostNote, ixWithdraw, loadState, pdas, Proof, send, WithdrawReq, fromHex, toHex, zk } from "./lib";

export const MIN_FEE = BigInt(process.env.RELAYER_MIN_FEE ?? "100000"); // 0.1 USDC
export const MIN_RATE_BPS = Number(process.env.RELAYER_MIN_RATE_BPS ?? "100");
const ORIGINS = (process.env.RELAYER_ORIGINS ?? "http://127.0.0.1:8080,http://localhost:8080").split(",");

const NOTE_TTL_MS = 2 * 60_000; // a draw whose blockhash is this old can no longer land
const NOTE_LOOP_MS = 5_000;
const BUSY = new Set<string>(); // journal entries a request or a loop round is working on (this process)

const MAX_NOTE_LEN = 256; // the program's limit for post_loan_note (constants.rs MAX_NOTE_LEN)
type JournalEntry = { note: string; at: number; postSig?: string };
const unknownSig = (e: any) => /status unknown, check ([1-9A-HJ-NP-Za-km-z]{80,90})/.exec(String(e?.message ?? e))?.[1];

/** REQ-194: reviewed loan notes waiting to be posted, `{ "<0x loan commitment>": { note, at, postSig? } }`, one
 *  file per pool. `postSig` is a note post whose answer was lost. */
export class NoteJournal {
  constructor(readonly file: string) {}
  read(): Record<string, JournalEntry> {
    let text: string;
    try { text = fs.readFileSync(this.file, "utf8"); } catch { return {}; }
    try { const j = JSON.parse(text); if (j && typeof j === "object" && !Array.isArray(j)) return j; } catch {}
    // Never overwrite a journal we cannot read: keep it aside for a person to look at.
    const aside = `${this.file}.bad-${Date.now()}`;
    try { fs.renameSync(this.file, aside); } catch {}
    console.log(`  journal: ${this.file} could not be read; moved to ${aside}`);
    return {};
  }
  private write(j: object) {
    const tmp = `${this.file}.${process.pid}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(j, null, 1), { mode: 0o600 });
    fs.renameSync(tmp, this.file);
  }
  add(loanCommitment: Uint8Array, note: Uint8Array) { const j = this.read(); j[toHex(loanCommitment)] = { note: toHex(note), at: Date.now() }; this.write(j); }
  remove(key: string) { const j = this.read(); if (key in j) { delete j[key]; this.write(j); } }
  markPost(key: string, sig: string) { const j = this.read(); if (j[key]) { j[key].postSig = sig; this.write(j); } }
}

export type DrawRequest = {
  proof: Proof; amount: bigint; loanCommitment: Uint8Array; attCommitment: Uint8Array;
  attestor: Uint8Array; message: Uint8Array; signature: Uint8Array; recipientOwner: PublicKey;
};

export class Relayer {
  readonly key: Keypair;
  constructor(readonly ctx: Ctx, readonly admin: PublicKey, readonly poolId: bigint, readonly mint: PublicKey) {
    this.key = actor("relayer");
  }
  get P() { return pdas(this.ctx.program.programId, this.admin, this.poolId, this.mint); }
  get feeAccount() { return ata(this.mint, this.key.publicKey); }
  get journal() { return new NoteJournal(path.join(DIR, `relayer-notes-${this.P.pool.toBase58()}.json`)); }

  /**
   * One journal round (REQ-194): post the note of each loan that exists without one; drop an entry when its
   * loan's note is posted, when no loan exists 2 minutes after it was written, or when it is malformed.
   * `live` is checked right before a post, so a stopped server sends nothing more.
   */
  async flushNotes(live: () => boolean = () => true) {
    const j = this.journal;
    for (const [key, e] of Object.entries(j.read())) {
      const busy = `${j.file}|${key}`;
      if (BUSY.has(busy)) continue;
      if (!/^0x[0-9a-f]{64}$/.test(key) || typeof e?.note !== "string" || !/^0x([0-9a-f]{2}){1,256}$/.test(e.note) || !Number.isFinite(e?.at)) {
        console.log(`  journal: dropped a malformed entry ${String(key).slice(0, 12)}.. (it cannot be posted)`);
        j.remove(key); continue;
      }
      BUSY.add(busy);
      try {
        const loan = await (this.ctx.program.account as any).loanRecord.fetchNullable(this.P.loan(fromHex(key)), "confirmed");
        if (loan?.notePosted) { j.remove(key); continue; }
        if (!loan) { if (Date.now() - e.at > NOTE_TTL_MS) j.remove(key); continue; }
        // An earlier post whose answer was lost: if the cluster knows it, wait for it instead of sending again.
        if (e.postSig) {
          const st = (await this.ctx.connection.getSignatureStatuses([e.postSig], { searchTransactionHistory: true })).value[0];
          if (st && !st.err) continue;
        }
        if (!live()) return;
        try { await this.postNote(fromHex(key), fromHex(e.note)); }
        catch (err) { const sig = unknownSig(err); if (sig) j.markPost(key, sig); throw err; }
        j.remove(key);
      } catch (err: any) {
        console.log(`  journal: the note of loan ${key.slice(0, 12)}.. is not posted yet (${String(err?.message ?? err).split("\n")[0].slice(0, 160)})`);
      } finally { BUSY.delete(busy); }
    }
  }

  /** Creates the token account of a fresh owner (paid by the relayer), if it does not exist. */
  async ensureAta(owner: PublicKey): Promise<PublicKey> {
    const a = ata(this.mint, owner);
    if (!(await this.ctx.connection.getAccountInfo(a))) {
      await send(this.ctx, "relayer creates the payout token account", [
        createAssociatedTokenAccountIdempotentInstruction(this.key.publicKey, a, owner, this.mint)], [this.key]);
    }
    return a;
  }

  /** Idempotent creation of `owner`'s token account, to put in front of the draw or withdraw itself. */
  ataIx(owner: PublicKey) {
    return createAssociatedTokenAccountIdempotentInstruction(this.key.publicKey, ata(this.mint, owner), owner, this.mint);
  }

  async draw(r: DrawRequest) {
    const recipientUsdc = ata(this.mint, r.recipientOwner);
    const ed = Ed25519Program.createInstructionWithPublicKey({ publicKey: r.attestor, message: r.message, signature: r.signature });
    const ix = await ixDraw(this.ctx, this.P, this.mint, this.key.publicKey, { ...r, recipientUsdc });
    // The Ed25519 instruction must stay directly before draw_loan (the program reads index cur - 1).
    return send(this.ctx, `relayer submits draw_loan (${r.amount} base units)`, [cuIx(400_000), this.ataIx(r.recipientOwner), ed, ix], [this.key]);
  }

  /**
   * The fund's review of a draw before it signs: the encrypted loan note must open with the viewing
   * key, be the loan in the proof (same loan commitment and amount), use the attested collateral (same
   * attestation commitment) and meet the rate policy. Throws on any mismatch.
   */
  async checkLoanNote(r: DrawRequest, note: Uint8Array, viewingSecret: Uint8Array) {
    if (note.length > MAX_NOTE_LEN) throw new Error(`the encrypted loan note is ${note.length} bytes; the program takes at most ${MAX_NOTE_LEN}`);
    await zk.initPoseidon();
    const pt: any = decrypt(viewingSecret, note);
    if (!pt || pt.kind !== "loan") throw new Error("the loan note does not open with the pool's viewing key");
    const id = BigInt(pt.borrowerId), amount = BigInt(pt.amount), rate = Number(pt.rateBps);
    if (amount !== r.amount) throw new Error("the loan note's amount differs from the draw");
    if (zk.loanCommitment(amount, id, BigInt(rate), BigInt(pt.loanSalt)) !== zk.fromBe(r.loanCommitment)) throw new Error("the loan note is not the loan in the proof");
    if (zk.attCommitment(BigInt(pt.collateralValue), id, BigInt(pt.attSalt)) !== zk.fromBe(r.attCommitment)) throw new Error("the loan note's collateral is not the attested one");
    if (!(rate >= MIN_RATE_BPS)) throw new Error(`rate ${rate} bps is below the fund's minimum ${MIN_RATE_BPS}`);
  }

  async postNote(loanCommitment: Uint8Array, note: Uint8Array) {
    const ix = await ixPostNote(this.ctx, this.P, this.key.publicKey, loanCommitment, note);
    return send(this.ctx, "relayer posts the encrypted loan note", [ix], [this.key]);
  }

  /** `recipientOwner`: create the recipient's token account in the same transaction (HTTP path). */
  async withdraw(r: WithdrawReq, recipientOwner?: PublicKey) {
    if (!r.feeUsdc.equals(this.feeAccount)) throw new Error("fee must go to the relayer's USDC account");
    if (r.fee < MIN_FEE) throw new Error(`fee below the relayer minimum ${MIN_FEE}`);
    if (recipientOwner && !ata(this.mint, recipientOwner).equals(r.recipientUsdc)) throw new Error("recipientUsdc is not recipientOwner's USDC account");
    const ix = await ixWithdraw(this.ctx, this.P, this.mint, this.key.publicKey, r);
    const pre = recipientOwner ? [this.ataIx(recipientOwner)] : [];
    return send(this.ctx, `relayer submits withdraw (${r.w} shares, fee ${r.fee})`, [cuIx(400_000), ...pre, ix], [this.key]);
  }
}

// ---------- HTTP (JSON with hex strings) ----------
const b = (h: string) => fromHex(h);
function parseDraw(j: any): DrawRequest {
  return {
    proof: { a: b(j.proof.a), b: b(j.proof.b), c: b(j.proof.c) }, amount: BigInt(j.amount),
    loanCommitment: b(j.loanCommitment), attCommitment: b(j.attCommitment), attestor: b(j.attestor),
    message: b(j.message), signature: b(j.signature), recipientOwner: new PublicKey(j.recipientOwner),
  };
}
function parseWithdraw(j: any): WithdrawReq {
  return {
    proof: { a: b(j.proof.a), b: b(j.proof.b), c: b(j.proof.c) }, root: b(j.root), nullifierHash: b(j.nullifierHash),
    w: BigInt(j.w), changeCommitment: b(j.changeCommitment), fee: BigInt(j.fee), recipientUsdc: new PublicKey(j.recipientUsdc),
    feeUsdc: new PublicKey(j.feeUsdc), note: b(j.note),
  };
}

export function serve(rel: Relayer, port: number, viewingSecret: Uint8Array) {
  const server = http.createServer(async (req, res) => {
    const origin = String(req.headers.origin ?? "");
    if (ORIGINS.includes(origin)) { res.setHeader("Access-Control-Allow-Origin", origin); res.setHeader("Vary", "Origin"); }
    res.setHeader("Access-Control-Allow-Headers", "content-type");
    if (req.method === "OPTIONS") return res.end();
    const reply = (code: number, body: unknown) => { res.statusCode = code; res.setHeader("content-type", "application/json"); res.end(JSON.stringify(body)); };
    try {
      if (req.method === "GET" && req.url === "/info") {
        return reply(200, { relayer: rel.key.publicKey.toBase58(), feeUsdc: rel.feeAccount.toBase58(), minFee: MIN_FEE.toString(), pool: rel.P.pool.toBase58(), mint: rel.mint.toBase58(), programId: rel.ctx.program.programId.toBase58() });
      }
      let raw = "";
      for await (const chunk of req) raw += chunk;
      const j = JSON.parse(raw || "{}");
      if (req.method === "POST" && req.url === "/withdraw") {
        return reply(200, await rel.withdraw(parseWithdraw(j), new PublicKey(j.recipientOwner)));
      }
      if (req.method === "POST" && req.url === "/draw") {
        if (!j.encryptedNote) throw new Error("a draw needs its encrypted loan note (the fund reviews it before signing)");
        const d = parseDraw(j), note = b(j.encryptedNote);
        await rel.checkLoanNote(d, note, viewingSecret);
        // REQ-194: journal the reviewed note before the draw can land; the loop posts it if this request cannot.
        const journal = rel.journal, key = toHex(d.loanCommitment), busy = `${journal.file}|${key}`;
        // A second request for the same loan must not touch the entry of the first (it may hold the only copy
        // of a landed loan's note).
        if (BUSY.has(busy) || journal.read()[key]) throw new Error("this loan was already sent: it is being drawn, or it landed and its note is pending; check the earlier answer before sending it again");
        BUSY.add(busy);
        try {
          journal.add(d.loanCommitment, note);
          let out;
          try { out = await rel.draw(d); }
          catch (e: any) { if (!/status unknown/.test(String(e?.message))) journal.remove(key); throw e; }
          try { await rel.postNote(d.loanCommitment, note); }
          catch (e: any) {
            const sig = unknownSig(e);
            if (sig) journal.markPost(key, sig);
            console.log(`  the draw landed; its loan note will be posted by the journal loop (${String(e?.message ?? e).slice(0, 160)})`);
            return reply(200, { ...out, notePending: true });
          }
          try { journal.remove(key); } catch (e: any) { console.log(`  journal: posted, but the entry could not be removed (${e?.message}); the loop will drop it`); }
          return reply(200, out);
        } finally {
          // Leave the entry to the loop a little later, so a client sees its answer before any retry is sent.
          setTimeout(() => BUSY.delete(busy), 2_000).unref();
        }
      }
      reply(404, { error: "not found" });
    } catch (e: any) {
      reply(400, { error: String(e.message ?? e) });
    }
  });
  // A client keeps the socket of its /info call while it proves (about 5 s); Node's default 5 s keep-alive
  // closed it under the next request (ECONNRESET). Keep idle sockets longer than any proof takes.
  server.keepAliveTimeout = 65_000;
  server.headersTimeout = 66_000;
  server.listen(port, "127.0.0.1", () => console.log(`relayer ${rel.key.publicKey.toBase58()} on http://127.0.0.1:${port}`));
  // REQ-194: the journal loop, at start and every 5 s; closing the server stops it.
  let stopped = false, round: Promise<void> | null = null;
  const tick = () => { if (!stopped && !round) round = rel.flushNotes(() => !stopped).catch(() => {}).finally(() => { round = null; }); };
  const timer = setInterval(tick, NOTE_LOOP_MS);
  timer.unref();
  tick();
  // Stop at close() itself: the "close" event waits for kept-alive sockets (up to 65 s).
  const close = server.close.bind(server);
  server.close = ((cb?: (err?: Error) => void) => { stopped = true; clearInterval(timer); return close(cb); }) as typeof server.close;
  return server;
}

if (require.main === module) {
  const s = loadState();
  const poolId = BigInt(process.env.POOL_ID ?? s.poolId ?? "");
  const mint = new PublicKey(process.env.MINT ?? s.mint ?? "");
  const port = Number(process.argv.includes("--port") ? process.argv[process.argv.indexOf("--port") + 1] : 8787);
  serve(new Relayer(connect(actor("relayer")), actor("admin").publicKey, poolId, mint), port, fromHex(s.viewingSecret));
}
