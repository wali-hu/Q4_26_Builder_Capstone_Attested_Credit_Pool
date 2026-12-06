// Note encryption to the pool's viewing key (docs/SPEC-v2.md 2.4): nacl.box with a fresh
// ephemeral x25519 key per note. Blob = ephemeralPub (32) || nonce (24) || box (plaintext + 16).
// The plaintext is a flat JSON object packed into a compact binary form (packPlain) so a note fits
// the program's 256-byte cap: 72 bytes go to the envelope, a 32-byte hex value costs 34 bytes
// instead of ~80 as JSON text.
//   node zk/scripts/notecrypt.mjs encrypt <recipientPubHex>   (JSON plaintext on stdin) -> {blob}
//   node zk/scripts/notecrypt.mjs decrypt <secretHex>         (blob hex on stdin) -> plaintext JSON
//   node zk/scripts/notecrypt.mjs pubkey <secretHex>          -> {pubkey}
import nacl from "tweetnacl";

// Browser-safe: no Node globals and no node: imports at the top (web/v2 bundles this file).
export const fromHex = (h) => Uint8Array.from((h.replace(/^0x/, "").match(/../g) || []).map((x) => parseInt(x, 16)));
export const toHex = (b) => "0x" + [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
const utf8 = (s) => new TextEncoder().encode(s);
const unutf8 = (b) => new TextDecoder().decode(b);

// Known keys get a 1-byte code; any other key is written out (0xff, len, utf8).
const KEYS = ["kind", "shares", "inner", "nullifierHash", "label", "borrowerId", "collateralValue", "rateBps",
  "attSalt", "loanSalt", "amount", "viewingSecret"];
const T_HEX32 = 0, T_DEC = 1, T_INT = 2, T_STR = 3, T_BOOL = 4, T_JSON = 5;
const beBytes = (x) => (x === 0n ? [] : [...fromHex((x.toString(16).length % 2 ? "0" : "") + x.toString(16))]);

export function packPlain(obj) {
  const out = [1];
  const short = (n) => { if (n > 255) throw new Error("note field too long"); out.push(n); };
  for (const [k, v] of Object.entries(obj)) {
    const ki = KEYS.indexOf(k);
    if (ki >= 0) out.push(ki); else { const kb = utf8(k); out.push(0xff); short(kb.length); out.push(...kb); }
    if (typeof v === "string" && /^0x[0-9a-f]{64}$/.test(v)) { out.push(T_HEX32, ...fromHex(v)); }
    else if (typeof v === "string" && /^(0|[1-9][0-9]*)$/.test(v)) { const b = beBytes(BigInt(v)); out.push(T_DEC); short(b.length); out.push(...b); }
    else if (Number.isSafeInteger(v) && v >= 0) { const b = beBytes(BigInt(v)); out.push(T_INT); short(b.length); out.push(...b); }
    else if (typeof v === "string") { const b = utf8(v); out.push(T_STR); short(b.length); out.push(...b); }
    else if (typeof v === "boolean") { out.push(T_BOOL, v ? 1 : 0); }
    else { const b = utf8(JSON.stringify(v)); out.push(T_JSON); short(b.length); out.push(...b); }
  }
  return Uint8Array.from(out);
}

export function unpackPlain(bytes) {
  const b = Uint8Array.from(bytes);
  if (b[0] !== 1) throw new Error("unknown note format");
  const obj = {};
  let o = 1;
  const take = (n) => { const v = b.subarray(o, o + n); o += n; return v; };
  const big = (x) => (x.length ? BigInt(toHex(x)) : 0n);
  while (o < b.length) {
    const ki = b[o++];
    const k = ki === 0xff ? unutf8(take(b[o++])) : KEYS[ki];
    const t = b[o++];
    if (t === T_HEX32) obj[k] = toHex(take(32));
    else if (t === T_DEC) obj[k] = big(take(b[o++])).toString();
    else if (t === T_INT) obj[k] = Number(big(take(b[o++])));
    else if (t === T_STR) obj[k] = unutf8(take(b[o++]));
    else if (t === T_BOOL) obj[k] = b[o++] === 1;
    else obj[k] = JSON.parse(unutf8(take(b[o++])));
  }
  return obj;
}

export function encrypt(recipientPub, plaintext, ephemeralSecret = nacl.randomBytes(32)) {
  const eph = nacl.box.keyPair.fromSecretKey(ephemeralSecret);
  const nonce = nacl.randomBytes(nacl.box.nonceLength);
  const msg = packPlain(plaintext);
  const boxed = nacl.box(msg, nonce, recipientPub, eph.secretKey);
  return Uint8Array.from([...eph.publicKey, ...nonce, ...boxed]);
}

/** Returns the parsed plaintext, or null if this key cannot open the blob. */
export function decrypt(secret, blob) {
  if (blob.length < 32 + 24 + 16) return null;
  const eph = blob.slice(0, 32);
  const nonce = blob.slice(32, 56);
  const opened = nacl.box.open(blob.slice(56), nonce, eph, secret);
  return opened ? unpackPlain(opened) : null;
}

export const pubkeyOf = (secret) => nacl.box.keyPair.fromSecretKey(secret).publicKey;

if (typeof process !== "undefined" && process.argv && import.meta.url === `file://${process.argv[1]}`) {
  import("node:fs").then(({ readFileSync }) => {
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
  });
}
