import { createCipheriv, createHash, randomBytes } from "node:crypto";
import { describe, expect, it } from "vitest";
import { sha1, sha256, sha384, sha512 } from "../../src/crypto/hash.js";
import { aesCbcDecrypt, aesEcbDecrypt } from "../../src/crypto/aes.js";

// Node's crypto is the oracle for the pure-TS primitives
const hex = (b: Uint8Array): string => Buffer.from(b).toString("hex");

describe("crypto primitives", () => {
  it("[F-WORD-22] hashes match Node for several lengths", () => {
    // Lengths around the 55/56 and 111/112 padding boundaries
    for (const n of [0, 1, 55, 56, 63, 64, 111, 112, 127, 128, 1000]) {
      const d = randomBytes(n);
      // Every algorithm must match node:crypto byte for byte
      expect(hex(sha1(d))).toBe(createHash("sha1").update(d).digest("hex"));
      expect(hex(sha256(d))).toBe(createHash("sha256").update(d).digest("hex"));
      expect(hex(sha384(d))).toBe(createHash("sha384").update(d).digest("hex"));
      expect(hex(sha512(d))).toBe(createHash("sha512").update(d).digest("hex"));
    }
  });
  it("[F-WORD-22] AES-CBC and AES-ECB decrypt what Node encrypts (128/192/256)", () => {
    for (const bits of [128, 192, 256]) {
      // Random key, IV and four blocks per key size
      const key = randomBytes(bits / 8), iv = randomBytes(16), plain = randomBytes(64);
      // CBC without padding, as the package segments use
      const c1 = createCipheriv(`aes-${bits}-cbc`, key, iv).setAutoPadding(false);
      const enc = Buffer.concat([c1.update(plain), c1.final()]);
      expect(hex(aesCbcDecrypt(key, iv, enc))).toBe(hex(plain));
      // ECB without padding, as the Standard encryption verifier uses
      const c2 = createCipheriv(`aes-${bits}-ecb`, key, Buffer.alloc(0)).setAutoPadding(false);
      expect(hex(aesEcbDecrypt(key, Buffer.concat([c2.update(plain), c2.final()])))).toBe(hex(plain));
    }
  });
});
