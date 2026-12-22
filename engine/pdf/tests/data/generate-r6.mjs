// Records `r6-stop.json`: user passwords whose R6 hash (ISO 32000-2, Algorithm 2.B) meets the stop rule at its boundary.
// Written from the standard with Node's own crypto, so it shares no code with v1.0 or the port. Run: node <this file> <out.json>
import { createCipheriv, createHash } from "node:crypto";
import { writeFileSync } from "node:fs";

const sha = (bits, data) => createHash(`sha${bits}`).update(data).digest();
// The salts and the file key of v1.0's test writer: the rest of its R6 file in `crypt.json` stays valid
const validation = Buffer.from([1, 2, 3, 4, 5, 6, 7, 8]), key = Buffer.from([9, 10, 11, 12, 13, 14, 15, 16]);
const fileKey = Buffer.from(Array.from({ length: 32 }, (_, i) => (i * 11 + 5) & 255));

/** The hash of a user password; `last` lists the last byte of E for every round. */
function hash(password, salt) {
  let k = sha(256, Buffer.concat([password, salt]));
  const last = [];
  for (let round = 1; ; round++) {
    // 64 copies of password and K, encrypted under the first half of K with the second half as vector
    const block = Buffer.concat(Array.from({ length: 64 }, () => Buffer.concat([password, k])));
    const cipher = createCipheriv("aes-128-cbc", k.subarray(0, 16), k.subarray(16, 32)).setAutoPadding(false);
    const e = Buffer.concat([cipher.update(block), cipher.final()]);
    // The first 16 bytes as a big-endian number, modulo 3
    k = sha([256, 384, 512][Number(BigInt(`0x${e.subarray(0, 16).toString("hex")}`) % 3n)], e);
    last.push(e.at(-1));
    // "at least 64 rounds, and until the last byte of E is no more than the round number less 32"
    if (round >= 64 && e.at(-1) <= round - 32) return { k: k.subarray(0, 32), last };
  }
}

// One password that stops exactly at the bound, and one that passes it by one and must go on
const wanted = {
  "stops at the bound": (last) => last.length > 64 && last.at(-1) === last.length - 32,
  "goes on one above the bound": (last) => last.some((b, i) => i + 1 >= 64 && i + 1 < last.length && b === i + 1 - 31),
};
const records = [];
for (const [name, test] of Object.entries(wanted)) {
  for (let n = 0; ; n++) {
    const password = Buffer.from(`secret${n}`);
    const check = hash(password, validation);
    if (!test(check.last)) continue;
    const wrap = createCipheriv("aes-256-cbc", hash(password, key).k, Buffer.alloc(16)).setAutoPadding(false);
    const ue = Buffer.concat([wrap.update(fileKey), wrap.final()]);
    records.push({ name, password: `${password}`, rounds: check.last.length, u: Buffer.concat([check.k, validation, key]).toString("hex"), ue: ue.toString("hex") });
    break;
  }
}
writeFileSync(process.argv[2], `${JSON.stringify(records, null, 1)}\n`);
