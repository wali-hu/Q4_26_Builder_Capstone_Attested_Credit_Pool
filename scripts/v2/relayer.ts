/**
 * The fund relayer (SPEC-v2 2.1, 2.6). It is the only signer of a draw and pays its fee, so a
 * borrower never needs a wallet; it also submits withdrawals for a fee, so the withdrawer's wallet
 * never appears. It checks nothing secret: the proof does that on-chain. It only refuses requests
 * that would cost it money for nothing (bad fee, failed simulation).
 *
 *   npx tsx scripts/v2/relayer.ts serve [--port 8787]    HTTP for the web UI (POST /draw, /withdraw)
 *
 * Env: POOL_ID, MINT (else the demo state), RPC_URL. Keys: ~/.config/solana/acp-demo/v2/relayer.json.
 */
import { PublicKey, Ed25519Program, Keypair } from "@solana/web3.js";
import { createAssociatedTokenAccountIdempotentInstruction } from "@solana/spl-token";
import * as http from "http";
import { actor, ata, connect, cuIx, Ctx, ixDraw, ixPostNote, ixWithdraw, loadState, pdas, Proof, send, WithdrawReq, fromHex } from "./lib";

export const MIN_FEE = BigInt(process.env.RELAYER_MIN_FEE ?? "100000"); // 0.1 USDC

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

  async draw(r: DrawRequest) {
    const recipientUsdc = await this.ensureAta(r.recipientOwner);
    const ed = Ed25519Program.createInstructionWithPublicKey({ publicKey: r.attestor, message: r.message, signature: r.signature });
    const ix = await ixDraw(this.ctx, this.P, this.mint, this.key.publicKey, { ...r, recipientUsdc });
    return send(this.ctx, `relayer submits draw_loan (${r.amount} base units)`, [cuIx(400_000), ed, ix], [this.key]);
  }

  async postNote(loanCommitment: Uint8Array, note: Uint8Array) {
    const ix = await ixPostNote(this.ctx, this.P, this.key.publicKey, loanCommitment, note);
    return send(this.ctx, "relayer posts the encrypted loan note", [ix], [this.key]);
  }

  async withdraw(r: WithdrawReq) {
    if (!r.feeUsdc.equals(this.feeAccount)) throw new Error("fee must go to the relayer's USDC account");
    if (r.fee < MIN_FEE) throw new Error(`fee below the relayer minimum ${MIN_FEE}`);
    const ix = await ixWithdraw(this.ctx, this.P, this.mint, this.key.publicKey, r);
    return send(this.ctx, `relayer submits withdraw (${r.w} shares, fee ${r.fee})`, [cuIx(400_000), ix], [this.key]);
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

export function serve(rel: Relayer, port: number) {
  const server = http.createServer(async (req, res) => {
    res.setHeader("Access-Control-Allow-Origin", "*");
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
        await rel.ensureAta(new PublicKey(j.recipientOwner));
        return reply(200, await rel.withdraw(parseWithdraw(j)));
      }
      if (req.method === "POST" && req.url === "/draw") {
        const out = await rel.draw(parseDraw(j));
        if (j.encryptedNote) await rel.postNote(b(j.loanCommitment), b(j.encryptedNote));
        return reply(200, out);
      }
      reply(404, { error: "not found" });
    } catch (e: any) {
      reply(400, { error: String(e.message ?? e) });
    }
  });
  server.listen(port, "127.0.0.1", () => console.log(`relayer ${rel.key.publicKey.toBase58()} on http://127.0.0.1:${port}`));
}

if (require.main === module) {
  const s = loadState();
  const poolId = BigInt(process.env.POOL_ID ?? s.poolId ?? "");
  const mint = new PublicKey(process.env.MINT ?? s.mint ?? "");
  const port = Number(process.argv.includes("--port") ? process.argv[process.argv.indexOf("--port") + 1] : 8787);
  serve(new Relayer(connect(actor("relayer")), actor("admin").publicKey, poolId, mint), port);
}
