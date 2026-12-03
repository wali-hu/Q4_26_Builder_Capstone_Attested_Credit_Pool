/**
 * Viewing key (UC-07). The fund's viewing key is an x25519 key pair; its public half is in
 * pool.viewing_pubkey and every note is encrypted to it. Granting an auditor = encrypting the
 * viewing SECRET to the auditor's own x25519 key and recording that on-chain with the time.
 *
 *   npx tsx scripts/v2/viewing-key.ts pubkey             the pool's viewing public key (hex)
 *   npx tsx scripts/v2/viewing-key.ts grant              admin grants the demo auditor
 */
import { PublicKey, SystemProgram } from "@solana/web3.js";
import { actor, arr, connect, Ctx, encrypt, fromHex, loadState, pdas, Pdas, pubkeyOf, send, toHex } from "./lib";

export const viewingPub = (viewingSecretHex: string) => pubkeyOf(fromHex(viewingSecretHex)) as Uint8Array;

export async function grantAuditor(ctx: Ctx, P: Pdas, auditor: PublicKey, auditorX25519: Uint8Array, viewingSecretHex: string) {
  const blob: Uint8Array = encrypt(auditorX25519, { viewingSecret: viewingSecretHex });
  const admin = actor("admin");
  const ix = await ctx.program.methods.grantAuditor(auditor, arr(auditorX25519), Buffer.from(blob))
    .accountsPartial({ admin: admin.publicKey, pool: P.pool, grant: P.grant(auditor), systemProgram: SystemProgram.programId })
    .instruction();
  return send(ctx, `admin grants auditor ${auditor.toBase58().slice(0, 6)}.. (encrypted viewing key, ${blob.length} bytes)`, [ix], [admin]);
}

if (require.main === module) {
  (async () => {
    const s = loadState();
    const cmd = process.argv[2];
    if (cmd === "pubkey") return console.log(toHex(viewingPub(s.viewingSecret)));
    if (cmd === "grant") {
      const ctx = connect(actor("admin"));
      const P = pdas(ctx.program.programId, actor("admin").publicKey, BigInt(s.poolId!), new PublicKey(s.mint!));
      await grantAuditor(ctx, P, actor("auditor").publicKey, pubkeyOf(fromHex(s.auditorX25519Secret)), s.viewingSecret);
      return;
    }
    console.log("usage: viewing-key.ts pubkey | grant");
  })().catch((e) => { console.error(String(e.message ?? e)); process.exit(1); });
}
