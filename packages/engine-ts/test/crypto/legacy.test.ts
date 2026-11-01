// Password-protected Word 97-2003 and Excel 97-2003 files (RC4, RC4 CryptoAPI, Word XOR obfuscation).
import { describe, expect, it } from "vitest";
import { NeedsPasswordError, WrongPasswordError, type SheetHandle, type WordHandle } from "@viewdocs/core";
import { md5, xorArray, xorVerifier } from "../../src/crypto/rc4.js";
import { openBytes } from "../helpers.js";
import { docEncrypted, docObfuscated, xlsEncrypted } from "../fixtures/binary.js";

const hex = (b: Uint8Array): string => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");

describe("legacy encryption", () => {
  it("[F-WORD-22] MD5 matches the RFC 1321 test vectors", () => {
    // RFC 1321 appendix A.5 vectors
    const enc = (s: string): Uint8Array => new TextEncoder().encode(s);
    expect(hex(md5(enc("")))).toBe("d41d8cd98f00b204e9800998ecf8427e");
    expect(hex(md5(enc("abc")))).toBe("900150983cd24fb0d6963f7d28e17f72");
    expect(hex(md5(enc("message digest")))).toBe("f96b697d7cb7938d525a2f31aaf161d0");
    // Two-block input (80 bytes) exercises the padding into a second block
    expect(hex(md5(enc("12345678901234567890123456789012345678901234567890123456789012345678901234567890")))).toBe("57edf4a22be3c955ac49da2e2107b67a");
  });

  for (const scheme of ["rc4", "cryptoapi", "cryptoapi40"] as const) {
    it(`[F-WORD-22] opens a ${scheme} .doc only with the right password`, async () => {
      const bytes = docEncrypted("Secret legacy text", "pa55", scheme);
      // No password asks for one; a wrong one is rejected before anything is decrypted
      await expect(openBytes("a.doc", bytes)).rejects.toBeInstanceOf(NeedsPasswordError);
      await expect(openBytes("a.doc", bytes, "nope")).rejects.toBeInstanceOf(WrongPasswordError);
      const h = (await openBytes("a.doc", bytes, "pa55")) as WordHandle;
      expect(h.text()).toContain("Secret legacy text");
      expect(h.info.encrypted).toBe(true);
    });
  }

  it("[F-WORD-22] opens a .doc protected by XOR obfuscation", async () => {
    // Verifier and array from the password (only the plumbing is independent of the engine here)
    const pw = new TextEncoder().encode("abc");
    const bytes = docObfuscated("Obfuscated body", xorVerifier(pw), xorArray(pw));
    await expect(openBytes("a.doc", bytes, "wrong")).rejects.toBeInstanceOf(WrongPasswordError);
    expect(((await openBytes("a.doc", bytes, "abc")) as WordHandle).text()).toContain("Obfuscated body");
  });

  for (const scheme of ["rc4", "cryptoapi"] as const) {
    it(`[F-SHEET-12] opens a ${scheme} .xls only with the right password`, async () => {
      // Same workbook as the plain .xls fixture, with FILEPASS after the first BOF
      const bytes = xlsEncrypted("open sesame", scheme);
      await expect(openBytes("a.xls", bytes)).rejects.toBeInstanceOf(NeedsPasswordError);
      await expect(openBytes("a.xls", bytes, "x")).rejects.toBeInstanceOf(WrongPasswordError);
      const h = (await openBytes("a.xls", bytes, "open sesame")) as SheetHandle;
      // Shared strings and the sheet name decrypt; the cells resolve to them
      expect(h.sheets[0]?.name).toBe("Data");
      expect(h.window(0, { firstRow: 0, firstCol: 0, lastRow: 0, lastCol: 1 }).map((c) => c.text)).toEqual(["Hello", "World"]);
      expect(h.info.encrypted).toBe(true);
    });
  }
});
