// Note encryption to the pool's viewing key (docs/SPEC-v2.md 2.4): nacl.box with a fresh
// ephemeral x25519 key per note. Blob = ephemeralPub (32) || nonce (24) || box (plaintext + 16).
//   node zk/scripts/notecrypt.mjs encrypt <recipientPubHex>   (JSON plaintext on stdin) -> {blob}
//   node zk/scripts/notecrypt.mjs decrypt <secretHex>         (blob hex on stdin) -> plaintext JSON
//   node zk/scripts/notecrypt.mjs pubkey <secretHex>          -> {pubkey}
import nacl from "tweetnacl";
import { readFileSync } from "node:fs";

export const fromHex = (h) => Uint8Array.from(Buffer.from(h.replace(/^0x/, ""), "hex"));
export const toHex = (b) => "0x" + Buffer.from(b).toString("hex");

export function encrypt(recipientPub, plaintext, ephemeralSecret = nacl.randomBytes(32)) {
  const eph = nacl.box.keyPair.fromSecretKey(ephemeralSecret);
  const nonce = nacl.randomBytes(nacl.box.nonceLength);
  const msg = new TextEncoder().encode(JSON.stringify(plaintext));
  const boxed = nacl.box(msg, nonce, recipientPub, eph.secretKey);
  return Uint8Array.from([...eph.publicKey, ...nonce, ...boxed]);
}

/** Returns the parsed plaintext, or null if this key cannot open the blob. */
export function decrypt(secret, blob) {
  if (blob.length < 32 + 24 + 16) return null;
  const eph = blob.slice(0, 32);
  const nonce = blob.slice(32, 56);
  const opened = nacl.box.open(blob.slice(56), nonce, eph, secret);
  return opened ? JSON.parse(new TextDecoder().decode(opened)) : null;
}

export const pubkeyOf = (secret) => nacl.box.keyPair.fromSecretKey(secret).publicKey;

if (import.meta.url === `file://${process.argv[1]}`) {
  const [cmd, arg] = process.argv.slice(2);
  if (cmd === "encrypt") {
    const pt = JSON.parse(readFileSync(0, "utf8"));
    process.stdout.write(JSON.stringify({ blob: [...encrypt(fromHex(arg), pt)] }));
  } else if (cmd === "decrypt") {
    const pt = decrypt(fromHex(arg), fromHex(readFileSync(0, "utf8").trim()));
    if (!pt) throw new Error("cannot decrypt");
    process.stdout.write(JSON.stringify(pt));
  } else if (cmd === "pubkey") {
    process.stdout.write(JSON.stringify({ pubkey: [...pubkeyOf(fromHex(arg))] }));
  } else {
    throw new Error("usage: notecrypt.mjs encrypt|decrypt|pubkey <hex>");
  }
}
