/**
 * Drives web/v2/index.html in a real headless Chromium (DevTools Protocol, no extra library) against
 * a LOCAL validator: deposit (a test wallet object signs with the local demo investor key), a
 * withdraw proved in the page and sent through the relayer, and a draw proved in the page.
 * Local only: it injects a local demo key into the page. Needs: local validator with the e2e pool
 * (`--limit-ledger-size 50000000`: the page rebuilds the tree from every pool transaction),
 * `python3 -m http.server 8080` at the repo root, the relayer on :8787, Chromium at $CHROME.
 * The pool address is typed into the page (as a user would); the withdraw confirm dialog is accepted
 * through the DevTools Protocol, and the downloaded payout keys are checked on disk.
 *   CHROME=... RPC_URL=http://127.0.0.1:8899 ACP_V2_DIR=... npx tsx scripts/v2/browser-check.ts
 */
import { spawn } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { PublicKey } from "@solana/web3.js";
import nacl from "tweetnacl";
import { actor, clockNow, connect, loadState, pdas, toHex, zk } from "./lib";

const CHROME = process.env.CHROME ?? `${process.env.HOME}/.cache/ms-playwright/chromium-1140/chrome-linux/chrome`;
const PAGE = `http://127.0.0.1:8080/web/v2/?rpc=${encodeURIComponent(process.env.RPC_URL ?? "http://127.0.0.1:8899")}`;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function main() {
  if (!(process.env.RPC_URL ?? "").includes("127.0.0.1")) throw new Error("local validator only (this injects a demo key into a page)");
  const s = loadState();
  const ctx = connect();
  const pool = pdas(ctx.program.programId, actor("admin").publicKey, BigInt(s.poolId!), new PublicKey(s.mint!)).pool;
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "pcp-browser-"));
  const downloads = path.join(tmp, "downloads");
  fs.mkdirSync(downloads);
  const dialogs: string[] = [];
  // Never attach to a browser left over from an earlier run (its localStorage would leak into this one).
  if (await fetch("http://127.0.0.1:9333/json/version").then(() => true, () => false)) throw new Error("port 9333 is in use (an old Chromium?); stop it first");
  const chrome = spawn(CHROME, ["--headless=new", "--no-sandbox", "--disable-gpu", "--remote-debugging-port=9333", `--user-data-dir=${path.join(tmp, "profile")}`, "about:blank"], { stdio: "ignore" });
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
    const cdp = (method: string, params: any = {}) => new Promise<any>((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
    ws.onmessage = (m) => {
      const j = JSON.parse(String(m.data));
      if (j.id && pending.has(j.id)) { pending.get(j.id)!(j); pending.delete(j.id); }
      // The page's confirm() before a withdraw: record its text and press OK, as the user would.
      if (j.method === "Page.javascriptDialogOpening") { dialogs.push(j.params.message); void cdp("Page.handleJavaScriptDialog", { accept: true }); }
    };
    const evalJs = async (expr: string) => (await cdp("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true })).result?.result?.value;
    const waitFor = async (expr: string, what: string, ms = 180_000) => {
      for (const t0 = Date.now(); Date.now() - t0 < ms; await sleep(500)) if (await evalJs(expr)) return;
      throw new Error(`timeout: ${what}; log: ${await evalJs(`document.getElementById("log").innerText`)}`);
    };
    const logText = () => evalJs(`document.getElementById("log").innerText`);
    // Wait for a log line that STARTS with `done` (a substring match let "withdrew" pass for "drew").
    // A line "<label>: ..." is the page's error for that action: fail at once.
    // The page logs `done` before its refresh() reloads the pool and events, so then also wait until
    // that line's transaction shows in the observer table, as a user would before the next click.
    const waitLine = async (done: string, label: string) => {
      for (const t0 = Date.now(); Date.now() - t0 < 180_000; await sleep(500)) {
        const lines = String(await logText()).split("\n");
        const err = lines.find((l) => l.startsWith(`${label}: `));
        if (err) throw new Error(`page error: ${err}`);
        const line = lines.find((l) => l.startsWith(`${done} `));
        if (!line) continue;
        const sig = line.match(/(\S{12})\.\.\.$/)?.[1];
        if (!sig) throw new Error(`no transaction link in: ${line}`);
        await waitFor(`document.getElementById("events").innerText.includes(${JSON.stringify(sig)})`, `${label} ${sig} in the observer table`, 30_000);
        return;
      }
      throw new Error(`timeout: ${label}; log: ${await logText()}`);
    };

    await cdp("Page.enable");
    await cdp("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: downloads });
    await cdp("Page.navigate", { url: PAGE });
    // solanaWeb3 comes from a classic script; the handlers are set by the module that imports the
    // 2 MB bundle, which can finish later. Clicking before that does nothing.
    await waitFor(`!!window.solanaWeb3 && !!document.getElementById("load")?.onclick`, "page load");
    const inv = actor("investor2");
    await evalJs(`(() => { const kp = solanaWeb3.Keypair.fromSecretKey(Uint8Array.from(${JSON.stringify(Array.from(inv.secretKey))}));
      window.solana = { publicKey: kp.publicKey, connect: async () => {}, signTransaction: async (tx) => { tx.partialSign(kp); return tx; } }; })()`);
    await evalJs(`document.getElementById("poolAddr").value = ${JSON.stringify(pool.toBase58())}; document.getElementById("load").click()`);
    await waitFor(`document.getElementById("idle").innerText !== "-"`, "pool loaded");
    await evalJs(`document.getElementById("connect").click()`);
    await sleep(500);
    console.log("PASS  page loaded the pool:", await evalJs(`document.getElementById("poolMeta").innerText`));

    await evalJs(`document.getElementById("depAmt").value = "20"; document.getElementById("deposit").click()`);
    await waitLine("deposited", "deposit");
    const stored = JSON.parse(await evalJs(`localStorage.getItem("pcp-notes")`));
    if (stored.length !== 1 || stored[0].pending || stored[0].pool !== pool.toBase58()) throw new Error(`note in localStorage: ${JSON.stringify(stored.map((n: any) => ({ pool: n.pool, pending: n.pending })))}`);
    console.log("PASS  deposit signed by the wallet object; the note is in localStorage, not pending (its leaf matched)");

    await evalJs(`(() => { const s = document.getElementById("noteSel"); s.value = String(s.options.length - 1); document.getElementById("wdShares").value = "5"; document.getElementById("withdraw").click(); })()`);
    await waitLine("withdrew", "withdraw");
    if (dialogs.length !== 1 || !/relayer fee/.test(dialogs[0])) throw new Error(`confirm dialogs: ${JSON.stringify(dialogs)}`);
    console.log(`PASS  withdraw proved in the browser and relayed after the confirm dialog: "${dialogs[0]}"`);
    const notesAfter = JSON.parse(await evalJs(`localStorage.getItem("pcp-notes")`));
    if (!(notesAfter.length === 2 && notesAfter[0].spent && !notesAfter[1].pending)) throw new Error(`notes after withdraw: ${JSON.stringify(notesAfter.map((n: any) => ({ spent: n.spent, pending: n.pending })))}`);
    console.log("PASS  old note marked spent, change note kept and not pending");

    // Borrower inputs: the admin's credential and a fresh attestation (what kyc.ts / attest.ts print).
    await zk.initPoseidon();
    const ks = s.kyc.map((h) => BigInt(h));
    const cred = zk.kycCredential(ks.map((k) => zk.borrowerId(k)), ks[0]);
    const collateral = 100_000_000n, attSalt = zk.randomField();
    const attC = zk.attCommitment(collateral, zk.borrowerId(ks[0]), attSalt);
    const msg = zk.attMessage(pool.toBytes(), attC, await clockNow(ctx.connection));
    const att = { collateral: collateral.toString(), attSalt: attSalt.toString(), attCommitment: toHex(zk.be32(attC)), attestor: toHex(actor("attestor").publicKey.toBytes()), message: toHex(msg), signature: toHex(nacl.sign.detached(msg, actor("attestor").secretKey)) };
    await evalJs(`document.getElementById("cred").value = ${JSON.stringify(JSON.stringify(cred))}; document.getElementById("att").value = ${JSON.stringify(JSON.stringify(att))};
      document.getElementById("drawAmt").value = "50"; document.getElementById("rate").value = "900"; document.getElementById("draw").click()`);
    await waitLine("drew", "draw");
    await waitFor(`document.getElementById("events").innerText.includes("loan drawn\\t50 USDC")`, "LoanDrawn row for 50 USDC in the observer table", 30_000);
    console.log("PASS  draw proved in the browser and relayed; the page's chain read shows LoanDrawn 50 USDC");
    for (let i = 0; i < 20 && fs.readdirSync(downloads).filter((f) => f.endsWith(".json")).length < 2; i++) await sleep(250);
    const keyFiles = fs.readdirSync(downloads).filter((f) => f.endsWith(".json"));
    const keyOk = keyFiles.length === 2 && keyFiles.every((f) => JSON.parse(fs.readFileSync(path.join(downloads, f), "utf8")).length === 64);
    if (!keyOk) throw new Error(`downloaded payout keys: ${JSON.stringify(keyFiles)}`);
    console.log(`PASS  both payout keys were downloaded (64-byte secret keys): ${keyFiles.sort().join(", ")}`);
    console.log("--- page activity log ---\n" + (await logText()));
    console.log("--- observer table (first rows) ---\n" + String(await evalJs(`document.getElementById("events").innerText`)).split("\n").slice(0, 6).join("\n"));
    await zk.terminate();
  } finally {
    chrome.kill();
    await sleep(500);
    fs.rmSync(tmp, { recursive: true, force: true }); // local throwaway payout keys and the browser profile
  }
}

main().then(() => process.exit(0)).catch((e) => { console.error("FAIL ", e.message ?? e); process.exit(1); });
