/**
 * Checks web/acp.js (the browser client core) against devnet without a browser wallet: the demo
 * keypairs sign instead. Decoding is compared with Anchor's own decoder, then deposit, approve, a
 * second approve (must be refused with 6018) and withdraw are sent for real.
 * Needs an attested loan in the pool: ./acp request --nonce N ... && ./acp attest --nonce N ...
 * Run: ./node_modules/.bin/tsx scripts/web-check.ts --pool 2 --nonce 3
 */
import * as web3 from "@solana/web3.js";
import idl from "../web/idl.json";
// @ts-ignore: plain browser JS, no type declarations
import { fmt, makeClient, previewDeposit, previewWithdraw } from "../web/acp.js";
import { actor, connect, pdas } from "./lib";

const arg = (k: string) => process.argv[process.argv.indexOf(`--${k}`) + 1];
const id = BigInt(arg("pool"));
const nonce = BigInt(arg("nonce"));

function check(ok: boolean, what: string) {
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}`);
  if (!ok) process.exitCode = 1;
}

async function main() {
  const ctx = connect();
  const acp = makeClient(web3, idl, ctx.connection);
  const P = pdas(ctx.program.programId, id);
  const inv = actor("investor1");
  const m1 = actor("member1");
  const signSend = async (t: web3.Transaction, kp: web3.Keypair) => {
    t.sign(kp);
    return acp.sendSigned(t);
  };

  // 1. decoding equals Anchor's decoder
  const s = await acp.loadPool(P.pool.toBase58(), inv.publicKey);
  const a = await ctx.program.account.pool.fetch(P.pool);
  check(s.pool.idle.toString() === a.idleUsdc.toString() && s.pool.outstanding.toString() === a.totalOutstanding.toString(), "pool idle / outstanding");
  check(s.pool.shareMint.equals(a.shareMint) && s.pool.usdcMint.equals(a.usdcMint) && s.pool.attestor.equals(a.attestor), "pool keys");
  check(s.pool.threshold === a.threshold && s.pool.feeBps === a.feeBps && s.pool.maxLtvBps === a.maxLtvBps, "pool settings");
  check(s.pool.loanTermSecs.toString() === a.loanTermSecs.toString() && s.pool.committee.length === a.committeeLen, "term and committee");
  const anchorLoans = await ctx.program.account.loan.all([{ memcmp: { offset: 8, bytes: P.pool.toBase58() } }]);
  check(s.loans.length === anchorLoans.length, `loan count ${s.loans.length}`);
  for (const l of s.loans) {
    const b = anchorLoans.find((x) => x.publicKey.equals(l.address))!.account;
    check(
      l.amount.toString() === b.amount.toString() && l.collateral.toString() === b.collateralValue.toString() &&
        l.fee.toString() === b.fee.toString() && l.status === Object.keys(b.status)[0] &&
        l.approvalCount === b.approvalCount && l.dueAt.toString() === b.dueAt.toString(),
      `loan #${l.nonce} decoded (${l.status})`,
    );
  }
  console.log(`V ${fmt(s.value)}  S ${fmt(s.supply)}  investor1 usdc ${fmt(s.me.usdc)} shares ${fmt(s.me.shares)}`);

  // 2. deposit 10 USDC; the UI preview must equal the shares actually minted
  const depPrev = previewDeposit(s, 10_000_000n);
  const sig1 = await signSend(await acp.depositTx(inv.publicKey, s, 10_000_000n), inv);
  const s2 = await acp.loadPool(P.pool.toBase58(), inv.publicKey);
  check(String(s.me.usdc - s2.me.usdc) === "10000000" && String(s2.pool.idle - s.pool.idle) === "10000000", `deposit 10 USDC ${sig1}`);
  check(String(s2.me.shares - s.me.shares) === String(depPrev.out), `deposit preview ${fmt(depPrev.out)} shares = minted ${fmt(s2.me.shares - s.me.shares)}`);

  // 3. approve the attested loan as member1, then again (must be refused)
  const loan = P.loan(nonce);
  const sig2 = await signSend(await acp.approveTx(m1.publicKey, s2, loan), m1);
  const s3 = await acp.loadPool(P.pool.toBase58(), m1.publicKey);
  const l3 = s3.loans.find((l: any) => l.address.equals(loan));
  check(s3.me.member === 0 && (l3.approvals & 1) === 1, `approve loan #${nonce} as member1 ${sig2}`);
  try {
    await signSend(await acp.approveTx(m1.publicKey, s3, loan), m1);
    check(false, "second approve refused");
  } catch (e: any) {
    check(e.message.startsWith("6018 AlreadyApproved"), `second approve refused: ${e.message}`);
  }

  // 4. withdraw 5 shares; the UI preview must equal the USDC actually paid
  const s3i = await acp.loadPool(P.pool.toBase58(), inv.publicKey);
  const wdPrev = previewWithdraw(s3i, 5_000_000n);
  const sig3 = await signSend(await acp.withdrawTx(inv.publicKey, s3, 5_000_000n), inv);
  const s4 = await acp.loadPool(P.pool.toBase58(), inv.publicKey);
  check(String(s2.me.shares - s4.me.shares) === "5000000" && s4.me.usdc > s2.me.usdc, `withdraw 5 shares -> ${fmt(s4.me.usdc - s2.me.usdc)} USDC ${sig3}`);
  check(String(s4.me.usdc - s3i.me.usdc) === String(wdPrev.out), `withdraw preview ${fmt(wdPrev.out)} USDC = paid ${fmt(s4.me.usdc - s3i.me.usdc)}`);
  // previews refuse what the program refuses
  check(!!previewWithdraw(s4, s4.me.shares + 1n).error && !!previewDeposit(s4, 0n).error, "previews refuse too many shares and zero amount");
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
