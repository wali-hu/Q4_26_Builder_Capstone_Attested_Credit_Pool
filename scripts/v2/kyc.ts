/**
 * Admin side, off-chain. Prints the KYC credential of demo borrower <i> (1 or 2): the secret k and
 * its Merkle path under the root stored in the pool. The admin gives it to that borrower only.
 *   npx tsx scripts/v2/kyc.ts credential 1 > ~/borrower1-kyc.json
 */
import { loadState, zk } from "./lib";

(async () => {
  await zk.initPoseidon();
  const s = loadState();
  const i = Number(process.argv[3] ?? "1");
  const ks = s.kyc.map((h) => BigInt(h));
  console.log(JSON.stringify(zk.kycCredential(ks.map((k) => zk.borrowerId(k)), ks[i - 1]), null, 1));
  process.exit(0);
})();
