// REQ-149: the program's verifying keys equal the exported verification_key.json of the final zkeys.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { vkToRust } from "../scripts/lib.mjs";

for (const [c, name] of [["draw", "DRAW_VK"], ["withdraw", "WITHDRAW_VK"]]) {
  test(`req_149 ${c} verifying key in the program equals ${c}_vk.json`, () => {
    const vk = JSON.parse(readFileSync(`zk/keys/${c}_vk.json`, "utf8"));
    const rust = readFileSync(`programs/private_credit_pool/src/vk/${c}.rs`, "utf8");
    assert.equal(rust, vkToRust(vk, name));
  });
}
