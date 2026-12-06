/**
 * Drives web/v2/index.html in a real headless Chromium (DevTools Protocol, no extra library) against
 * a LOCAL validator: deposit (a test wallet object signs with the local demo investor key), a
 * withdraw proved in the page and sent through the relayer, and a draw proved in the page.
 * Local only: it injects a local demo key into the page. Needs: local validator with the e2e pool,
 * `python3 -m http.server 8080` at the repo root, the relayer on :8787, Chromium at $CHROME.
 *   CHROME=... RPC_URL=http://127.0.0.1:8899 ACP_V2_DIR=... npx tsx scripts/v2/browser-check.ts
 */
import { spawn } from "child_process";
import { PublicKey } from "@solana/web3.js";
import nacl from "tweetnacl";
import { actor, clockNow, connect, loadState, pdas, toHex, zk } from "./lib";

const CHROME = process.env.CHROME ?? `${process.env.HOME}/.cache/ms-playwright/chromium-1140/chrome-linux/chrome`;
const PAGE = `http://127.0.0.1:8080/web/v2/?rpc=${encodeURIComponent(process.env.RPC_URL ?? "http://127.0.0.1:8899")}`;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function main() {
  if (!(process.env.RPC_URL ?? "").includes("127.0.0.1")) throw new Error("local validator only (this injects a demo key into a page)");
  const chrome = spawn(CHROME, ["--headless=new", "--no-sandbox", "--remote-debugging-port=9333", "--user-data-dir=/tmp/claude-1000/s/207944981691/scratchpad/chrome", "about:blank"], { stdio: "ignore" });
  try {
    let targets: any[] = [];
    for (let i = 0; i < 50 && !targets.length; i++) {
      await sleep(300);
      targets = await fetch("http://127.0.0.1:9333/json").then((r) => r.json()).catch(() => []);
    }
    const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
    await new Promise((r) => (ws.onopen = r));
    let id = 0;
    const pending = new Map<number, (v: any) => void>();
    ws.onmessage = (m) => { const j = JSON.parse(String(m.data)); if (j.id && pending.has(j.id)) { pending.get(j.id)!(j); pending.delete(j.id); } };
    const cdp = (method: string, params: any = {}) => new Promise<any>((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
    const evalJs = async (expr: string) => (await cdp("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true })).result?.result?.value;
    const waitFor = async (expr: string, what: string, ms = 180_000) => {
      for (const t0 = Date.now(); Date.now() - t0 < ms; await sleep(500)) if (await evalJs(expr)) return;
      throw new Error(`timeout: ${what}; log: ${await evalJs(`document.getElementById("log").innerText`)}`);
    };
    const logText = () => evalJs(`document.getElementById("log").innerText`);

    await cdp("Page.enable");
    await cdp("Page.navigate", { url: PAGE });
    await waitFor(`!!window.solanaWeb3 && !!document.getElementById("load")`, "page load");
    const inv = actor("investor2");
    await evalJs(`(() => { const kp = solanaWeb3.Keypair.fromSecretKey(Uint8Array.from(${JSON.stringify(Array.from(inv.secretKey))}));
      window.solana = { publicKey: kp.publicKey, connect: async () => {}, signTransaction: async (tx) => { tx.partialSign(kp); return tx; } }; })()`);
    await evalJs(`document.getElementById("load").click()`);
    await waitFor(`document.getElementById("idle").innerText !== "-"`, "pool loaded");
    await evalJs(`document.getElementById("connect").click()`);
    await sleep(500);
    console.log("PASS  page loaded the pool:", await evalJs(`document.getElementById("poolMeta").innerText`));

    await evalJs(`document.getElementById("depAmt").value = "20"; document.getElementById("deposit").click()`);
    await waitFor(`document.getElementById("log").innerText.includes("deposited")`, "deposit");
    console.log("PASS  deposit signed by the wallet object, note kept in localStorage");

    await evalJs(`(() => { const s = document.getElementById("noteSel"); s.value = String(s.options.length - 1); document.getElementById("wdShares").value = "5"; document.getElementById("withdraw").click(); })()`);
    await waitFor(`document.getElementById("log").innerText.includes("withdrew")`, "withdraw");
    console.log("PASS  withdraw proved in the browser and relayed");

    // Borrower inputs: the admin's credential and a fresh attestation (what kyc.ts / attest.ts print).
    await zk.initPoseidon();
    const s = loadState();
    const ks = s.kyc.map((h) => BigInt(h));
    const cred = zk.kycCredential(ks.map((k) => zk.borrowerId(k)), ks[0]);
    const ctx = connect();
    const pool = pdas(ctx.program.programId, actor("admin").publicKey, BigInt(s.poolId!), new PublicKey(s.mint!)).pool;
    const collateral = 100_000_000n, attSalt = zk.randomField();
    const attC = zk.attCommitment(collateral, zk.borrowerId(ks[0]), attSalt);
    const msg = zk.attMessage(pool.toBytes(), attC, await clockNow(ctx.connection));
    const att = { collateral: collateral.toString(), attSalt: attSalt.toString(), attCommitment: toHex(zk.be32(attC)), attestor: toHex(actor("attestor").publicKey.toBytes()), message: toHex(msg), signature: toHex(nacl.sign.detached(msg, actor("attestor").secretKey)) };
    await evalJs(`document.getElementById("cred").value = ${JSON.stringify(JSON.stringify(cred))}; document.getElementById("att").value = ${JSON.stringify(JSON.stringify(att))};
      document.getElementById("drawAmt").value = "50"; document.getElementById("rate").value = "900"; document.getElementById("draw").click()`);
    await waitFor(`document.getElementById("log").innerText.includes("drew")`, "draw");
    console.log("PASS  draw proved in the browser and relayed");
    console.log("--- page activity log ---\n" + (await logText()));
    console.log("--- observer table (first rows) ---\n" + String(await evalJs(`document.getElementById("events").innerText`)).split("\n").slice(0, 6).join("\n"));
    await zk.terminate();
  } finally {
    chrome.kill();
  }
}

main().then(() => process.exit(0)).catch((e) => { console.error("FAIL ", e.message ?? e); process.exit(1); });
