// Prints the contribution records stored inside a .ptau file (no point checks, so it is cheap):
// name, response hash, next challenge hash, beacon. Used to match the file against the hashes PSE
// published for contribution 0080 and the announced beacon. Usage: node zk/scripts/ptau-lineage.mjs <file>
import { readBinFile } from "@iden3/binfileutils";
import { readPTauHeader, readContributions } from "../../node_modules/snarkjs/src/powersoftau_utils.js";

const hex = (b) => Buffer.from(b).toString("hex");
const { fd, sections } = await readBinFile(process.argv[2], "ptau", 1);
const { curve, power, ceremonyPower } = await readPTauHeader(fd, sections);
console.log(`power ${power}, ceremonyPower ${ceremonyPower}`);
const cs = await readContributions(fd, curve, sections);
for (const c of cs) {
  console.log(`#${c.id} type=${c.type} name=${c.name ?? "-"}`);
  console.log(`  responseHash  ${hex(c.responseHash)}`);
  console.log(`  nextChallenge ${hex(c.nextChallenge)}`);
  if (c.beaconHash) console.log(`  beaconHash    ${hex(c.beaconHash)} iterationsExp=${c.numIterationsExp}`);
}
await fd.close();
await curve.terminate();
