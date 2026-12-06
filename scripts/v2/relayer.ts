/**
 * The fund relayer (SPEC-v2 2.1, 2.6). It is the only signer of a draw and pays its fee, so a
 * borrower never needs a wallet; it also submits withdrawals for a fee, so the withdrawer's wallet
 * never appears. The proof is checked on-chain. Before it signs a draw, the relayer (the fund) opens
 * the encrypted loan note with the viewing key and checks it is the loan being proved and within the
 * fund's rate policy (SPEC-v2 section 1: the fund reviews the plaintext before the relayer submits).
 * A fresh payout token account is created inside the same transaction, so a request that fails costs
 * the relayer nothing.
 *
 *   npx tsx scripts/v2/relayer.ts serve [--port 8787]    HTTP for the web UI (POST /draw, /withdraw)
 *
 * Env: POOL_ID, MINT (else the demo state), RPC_URL, RELAYER_MIN_FEE (base units, default 0.1 USDC),
 * RELAYER_MIN_RATE_BPS (default 100), RELAYER_ORIGINS (CORS, default the local web page).
 * Keys: ~/.config/solana/acp-demo/v2/relayer.json; the viewing secret from the demo state.
 */
import { PublicKey, Ed25519Program, Keypair } from "@solana/web3.js";
import { createAssociatedTokenAccountIdempotentInstruction } from "@solana/spl-token";
import * as http from "http";
import { actor, ata, connect, cuIx, Ctx, decrypt, ixDraw, ixPostNote, ixWithdraw, loadState, pdas, Proof, send, WithdrawReq, fromHex, toHex, zk } from "./lib";

export const MIN_FEE = BigInt(process.env.RELAYER_MIN_FEE ?? "100000"); // 0.1 USDC
export const MIN_RATE_BPS = Number(process.env.RELAYER_MIN_RATE_BPS ?? "100");
const ORIGINS = (process.env.RELAYER_ORIGINS ?? "http://127.0.0.1:8080,http://localhost:8080").split(",");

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
        const out = await rel.draw(d);
        await rel.postNote(d.loanCommitment, note);
        return reply(200, out);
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
}

if (require.main === module) {
  const s = loadState();
  const poolId = BigInt(process.env.POOL_ID ?? s.poolId ?? "");
  const mint = new PublicKey(process.env.MINT ?? s.mint ?? "");
  const port = Number(process.argv.includes("--port") ? process.argv[process.argv.indexOf("--port") + 1] : 8787);
  serve(new Relayer(connect(actor("relayer")), actor("admin").publicKey, poolId, mint), port, fromHex(s.viewingSecret));
}
