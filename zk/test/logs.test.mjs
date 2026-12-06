// Event authenticity (added after the independent review): only "Program data:" lines that our
// program wrote itself may count as its events.
import { test } from "node:test";
import assert from "node:assert/strict";
import { programDataLines } from "../client/logs.mjs";

const OURS = "EXB4gXKedBYu7UKvYvifdq4K9fARbeZyALroQUdUftjJ";
const EVIL = "Evi1111111111111111111111111111111111111111";
const TOKEN = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";

test("a look-alike event logged by another program is ignored", () => {
  const logs = [
    `Program ${EVIL} invoke [1]`, "Program data: Rk9SR0VE", `Program ${EVIL} success`,
    `Program ${OURS} invoke [1]`, "Program data: UkVBTA==", `Program ${OURS} success`,
  ];
  assert.deepEqual(programDataLines(logs, OURS), ["UkVBTA=="]);
});

test("lines inside a CPI from our program to another program are not ours; lines after it are", () => {
  const logs = [
    `Program ${OURS} invoke [1]`,
    `Program ${TOKEN} invoke [2]`, "Program data: VE9LRU4=", `Program ${TOKEN} success`,
    "Program data: QUZURVI=", `Program ${OURS} consumed 1000 of 200000 compute units`, `Program ${OURS} success`,
  ];
  assert.deepEqual(programDataLines(logs, OURS), ["QUZURVI="]);
});

test("another program calling ours by CPI: the lines our program writes count", () => {
  const logs = [
    `Program ${EVIL} invoke [1]`, "Program data: RVZJTA==",
    `Program ${OURS} invoke [2]`, "Program data: T1VSUw==", `Program ${OURS} success`,
    "Program data: RVZJTDI=", `Program ${EVIL} success`,
  ];
  assert.deepEqual(programDataLines(logs, OURS), ["T1VSUw=="]);
});

test("logs of several transactions in a row are tracked independently", () => {
  const logs = [
    `Program ${OURS} invoke [1]`, "Program data: QQ==", `Program ${OURS} success`,
    `Program ${EVIL} invoke [1]`, "Program data: Qg==", `Program ${EVIL} success`,
    `Program ${OURS} invoke [1]`, "Program data: Qw==", `Program ${OURS} success`,
  ];
  assert.deepEqual(programDataLines(logs, OURS), ["QQ==", "Qw=="]);
});
