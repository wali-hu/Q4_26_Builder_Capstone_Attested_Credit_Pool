// Attested Credit Pool: browser client core (no bundler). Builds instructions straight from the IDL
// and decodes accounts by byte offset. The same file runs in Node (scripts/web-check.ts), which is
// how it is tested against devnet without a browser wallet.
//
//   const acp = makeClient(web3, idl, connection);
//   const s = await acp.loadPool(poolAddress, wallet);   // status + the wallet's balances
//   const tx = await acp.depositTx(wallet, s, 100_000_000n);

const TOKEN = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const ATA = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";
export const USDC = 1_000_000n;
// spl-token TokenError, enum order (the ones a user can hit here).
const TOKEN_ERRORS = { 1: "insufficient funds", 3: "mint mismatch", 4: "owner does not match", 14: "amount overflow", 17: "account is frozen" };
export const STATUS = ["requested", "attested", "drawn", "repaid", "writtenOff"];

const u64le = (x) => {
  const b = new Uint8Array(8);
  new DataView(b.buffer).setBigUint64(0, BigInt(x), true);
  return b;
};
const concat = (...parts) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of parts) out.set(p, o), (o += p.length);
  return out;
};

/** base units -> "1,000.5" */
export function fmt(x) {
  const v = BigInt(x);
  const int = (v / USDC).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const frac = (v % USDC).toString().padStart(6, "0").replace(/0+$/, "");
  return int + (frac ? "." + frac : "");
}
/** "12.5" -> 12_500_000n */
export function parseUsdc(s) {
  const m = /^(\d+)(?:\.(\d{1,6}))?$/.exec(String(s).trim());
  if (!m) throw new Error(`not an amount: ${s}`);
  return BigInt(m[1]) * USDC + BigInt((m[2] ?? "").padEnd(6, "0"));
}

/** Share price V/S in base units (floor), or null when there are no shares. */
export const price = (s) => (s.supply > 0n ? (s.value * USDC) / s.supply : null);

/** What deposit would mint, same rules and rounding as the program (IX-02: REQ-10, 11, 12, 58, 80). */
export function previewDeposit(s, amount) {
  if (amount <= 0n) return { error: "amount must be greater than zero" };
  if (s.me && amount > s.me.usdc) return { error: `you hold only ${fmt(s.me.usdc)} USDC` };
  if (s.supply === 0n) return { out: amount }; // first deposit 1:1
  if (s.value === 0n) return { error: "pool has shares and zero value: deposits are refused (6033)" };
  const out = (amount * s.supply) / s.value; // floor, against the depositor
  return out === 0n ? { error: "would issue zero shares (6010)" } : { out };
}

/** What withdraw would pay, same rules and rounding as the program (IX-08: REQ-38, 40, 41, 42, 71). */
export function previewWithdraw(s, shares) {
  if (shares <= 0n) return { error: "shares must be greater than zero" };
  if (s.me && shares > s.me.shares) return { error: `you hold only ${fmt(s.me.shares)} shares (6028)` };
  if (s.supply === 0n) return { error: "pool has no shares" };
  const out = (shares * s.value) / s.supply; // floor, against the withdrawer
  if (out === 0n) return { error: "would pay zero (6029)" };
  if (out > s.pool.idle) return { error: `pays ${fmt(out)} but only ${fmt(s.pool.idle)} USDC is idle (6025)` };
  return { out };
}

export function makeClient(web3, idl, connection) {
  const { PublicKey, TransactionInstruction, Transaction } = web3;
  const programId = new PublicKey(idl.address);
  const tokenProgram = new PublicKey(TOKEN);
  const ataProgram = new PublicKey(ATA);
  const disc = (kind, name) => Uint8Array.from(idl[kind].find((x) => x.name === name).discriminator);
  const errors = new Map(idl.errors.map((e) => [e.code, e]));

  const ata = (owner, mint) =>
    PublicKey.findProgramAddressSync([owner.toBytes(), tokenProgram.toBytes(), mint.toBytes()], ataProgram)[0];

  /** Instruction from the IDL: account order, writable and signer flags, fixed addresses. */
  function ix(name, accounts, args = new Uint8Array()) {
    const def = idl.instructions.find((i) => i.name === name);
    const keys = def.accounts.map((a) => ({
      pubkey: a.address ? new PublicKey(a.address) : accounts[a.name],
      isSigner: !!a.signer,
      isWritable: !!a.writable,
    }));
    const missing = keys.findIndex((k) => !k.pubkey);
    if (missing >= 0) throw new Error(`${name}: account ${def.accounts[missing].name} missing`);
    return new TransactionInstruction({ programId, keys, data: concat(Uint8Array.from(def.discriminator), args) });
  }

  // ---------- account decoding (layouts from state.rs, offsets include the 8-byte discriminator) ----------
  const pk = (d, o) => new PublicKey(d.slice(o, o + 32));
  function checkDisc(data, name) {
    const want = disc("accounts", name);
    if (!want.every((b, i) => data[i] === b)) throw new Error(`not a ${name} account`);
  }
  function decodePool(data) {
    checkDisc(data, "Pool");
    const v = new DataView(data.buffer, data.byteOffset, data.byteLength);
    const len = data[304];
    return {
      admin: pk(data, 8),
      poolId: v.getBigUint64(40, true),
      usdcMint: pk(data, 48),
      shareMint: pk(data, 80),
      attestor: pk(data, 112),
      committee: Array.from({ length: len }, (_, i) => pk(data, 144 + 32 * i)),
      threshold: data[305],
      maxLtvBps: v.getUint16(306, true),
      feeBps: v.getUint16(308, true),
      loanTermSecs: v.getBigInt64(310, true),
      maxAttestationAgeSecs: v.getBigInt64(318, true),
      idle: v.getBigUint64(326, true),
      outstanding: v.getBigUint64(334, true),
    };
  }
  function decodeLoan(data) {
    checkDisc(data, "Loan");
    const v = new DataView(data.buffer, data.byteOffset, data.byteLength);
    return {
      pool: pk(data, 8),
      borrower: pk(data, 40),
      nonce: v.getBigUint64(72, true),
      amount: v.getBigUint64(80, true),
      collateral: v.getBigUint64(120, true),
      approvals: data[128],
      approvalCount: data[129],
      fee: v.getBigUint64(130, true),
      status: STATUS[data[138]],
      dueAt: v.getBigInt64(163, true),
    };
  }
  const tokenAmount = async (addr) => {
    const info = await connection.getAccountInfo(addr, "confirmed");
    return info ? new DataView(info.data.buffer, info.data.byteOffset).getBigUint64(64, true) : 0n;
  };

  /** Pool status, its loans and (if a wallet is given) the wallet's role and balances. */
  async function loadPool(poolAddr, wallet) {
    const address = new PublicKey(poolAddr);
    const info = await connection.getAccountInfo(address, "confirmed");
    if (!info) throw new Error("pool account not found on this cluster");
    if (!info.owner.equals(programId)) throw new Error("account is not owned by the Attested Credit Pool program");
    const pool = decodePool(info.data);
    const mintInfo = await connection.getAccountInfo(pool.shareMint, "confirmed");
    const supply = new DataView(mintInfo.data.buffer, mintInfo.data.byteOffset).getBigUint64(36, true);
    const raw = await connection.getProgramAccounts(programId, {
      commitment: "confirmed",
      filters: [{ dataSize: 180 }, { memcmp: { offset: 8, bytes: address.toBase58() } }],
    });
    const loans = raw
      .map((r) => ({ address: r.pubkey, ...decodeLoan(r.account.data) }))
      .sort((a, b) => (a.nonce < b.nonce ? -1 : 1));
    const value = pool.idle + pool.outstanding;
    const s = { address, pool, supply, value, loans, vault: ata(address, pool.usdcMint) };
    if (wallet) {
      const member = pool.committee.findIndex((k) => k.equals(wallet));
      s.me = {
        member, // -1 if not on the committee
        usdc: await tokenAmount(ata(wallet, pool.usdcMint)),
        shares: await tokenAmount(ata(wallet, pool.shareMint)),
      };
    }
    return s;
  }

  async function tx(payer, instruction) {
    const t = new Transaction().add(instruction);
    t.feePayer = payer;
    t.recentBlockhash = (await connection.getLatestBlockhash("confirmed")).blockhash;
    return t;
  }

  /** IX-02 deposit: USDC from the wallet's own token account, shares to its share ATA. */
  const depositTx = (wallet, s, amount) =>
    tx(
      wallet,
      ix(
        "deposit",
        {
          investor: wallet,
          pool: s.address,
          usdc_mint: s.pool.usdcMint,
          share_mint: s.pool.shareMint,
          vault: s.vault,
          investor_usdc: ata(wallet, s.pool.usdcMint),
          investor_shares: ata(wallet, s.pool.shareMint),
        },
        u64le(amount),
      ),
    );
  /** IX-05 approve_loan by a committee member. */
  const approveTx = (wallet, s, loan) => tx(wallet, ix("approve_loan", { member: wallet, pool: s.address, loan }));
  /** IX-08 withdraw: burn shares, USDC to the wallet's own token account. */
  const withdrawTx = (wallet, s, shares) =>
    tx(
      wallet,
      ix(
        "withdraw",
        {
          investor: wallet,
          pool: s.address,
          usdc_mint: s.pool.usdcMint,
          share_mint: s.pool.shareMint,
          vault: s.vault,
          investor_usdc: ata(wallet, s.pool.usdcMint),
          investor_shares: ata(wallet, s.pool.shareMint),
        },
        u64le(shares),
      ),
    );

  /** "6018 AlreadyApproved: Member already approved this loan" from an error or its logs. */
  function explain(e, logs = []) {
    const text = [e?.message ?? String(e), ...(logs ?? [])].join("\n");
    const m = /custom program error: 0x([0-9a-f]+)/i.exec(text) ?? /"Custom":\s*(\d+)/.exec(text);
    if (m) {
      const code = m[0].includes("0x") ? parseInt(m[1], 16) : Number(m[1]);
      const ours = errors.get(code);
      if (ours && !/Tokenkeg\S* failed/.test(text)) return `${code} ${ours.name}: ${ours.msg}`;
      if (/Tokenkeg\S* failed/.test(text) || code < 20) return `Token program error ${code}: ${TOKEN_ERRORS[code] ?? "see logs"}`;
      return `custom error ${code}`;
    }
    return (e?.message ?? String(e)).split("\n")[0];
  }

  /** Sends a signed transaction, waits for confirmation, throws with a decoded program error. */
  async function sendSigned(signed) {
    // Rebuild from bytes: a wallet extension may hand back an object from its own web3 copy.
    const raw = signed.serialize();
    const sim = await connection.simulateTransaction(Transaction.from(raw));
    if (sim.value.err) throw new Error(explain({ message: JSON.stringify(sim.value.err) }, sim.value.logs));
    const sig = await connection.sendRawTransaction(raw, { skipPreflight: true });
    const bh = await connection.getLatestBlockhash("confirmed");
    const res = await connection.confirmTransaction({ signature: sig, ...bh }, "confirmed");
    if (res.value.err) throw new Error(explain({ message: JSON.stringify(res.value.err) }));
    return sig;
  }

  return { programId, ata, loadPool, depositTx, approveTx, withdrawTx, sendSigned, explain, decodePool, decodeLoan };
}
