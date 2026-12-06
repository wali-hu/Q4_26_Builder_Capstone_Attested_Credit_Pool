/**
 * Attestor side, off-chain (UC-05). After checking the collateral, the attestor commits to its value
 * for this borrower with a fresh salt and signs the 80-byte message (SPEC 2.3). No transaction.
 *   npx tsx scripts/v2/attest.ts --borrower-id <0x..> --collateral <USDC> [--pool <address>]
 * Prints the attestation JSON the borrower pastes into the web UI.
 */
import { PublicKey } from "@solana/web3.js";
import nacl from "tweetnacl";
import { actor, clockNow, connect, loadState, pdas, toHex, zk } from "./lib";

const arg = (k: string) => (process.argv.includes(`--${k}`) ? process.argv[process.argv.indexOf(`--${k}`) + 1] : undefined);

(async () => {
  await zk.initPoseidon();
  const s = loadState();
  const ctx = connect(actor("attestor"));
  const pool = arg("pool") ? new PublicKey(arg("pool")!) : pdas(ctx.program.programId, actor("admin").publicKey, BigInt(s.poolId!), new PublicKey(s.mint!)).pool;
  const id = BigInt(arg("borrower-id")!);
  const collateral = BigInt(Math.round(Number(arg("collateral")) * 1e6));
  const attSalt = zk.randomField();
  const attC = zk.attCommitment(collateral, id, attSalt);
  const issuedAt = await clockNow(ctx.connection);
  const message = zk.attMessage(pool.toBytes(), attC, issuedAt);
  const att = actor("attestor");
  console.log(JSON.stringify({
    pool: pool.toBase58(), attestor: toHex(att.publicKey.toBytes()), collateral: collateral.toString(), attSalt: attSalt.toString(),
    attCommitment: toHex(zk.be32(attC)), issuedAt: issuedAt.toString(), message: toHex(message), signature: toHex(nacl.sign.detached(message, att.secretKey)),
  }, null, 1));
  process.exit(0);
})();
