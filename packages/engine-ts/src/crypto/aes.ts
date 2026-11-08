// AES (128/192/256) with ECB and CBC chaining: decryption for ECMA-376 packages and PDF streams, and CBC encryption
// (no padding) which only the PDF R6 password hash needs. The engine never writes files; nothing here encrypts user data.

/** S-box and inverse S-box, generated once per call site import (pure data, no state mutated later). */
const { SBOX, INV } = (() => {
  // Build the S-box and its inverse from the GF(2^8) generator (no table literal)
  const sbox = new Uint8Array(256), inv = new Uint8Array(256);
  // Generate via multiplicative inverse in GF(2^8) and the affine transform
  let p = 1, q = 1;
  do {
    p = p ^ ((p << 1) & 0xff) ^ (p & 0x80 ? 0x1b : 0);
    q ^= q << 1; q ^= q << 2; q ^= q << 4; q &= 0xff; if (q & 0x80) q ^= 0x09;
    const x = q ^ ((q << 1) | (q >> 7)) ^ ((q << 2) | (q >> 6)) ^ ((q << 3) | (q >> 5)) ^ ((q << 4) | (q >> 4));
    const s = (x ^ 0x63) & 0xff;
    sbox[p] = s; inv[s] = p;
  } while (p !== 1);
  sbox[0] = 0x63; inv[0x63] = 0;
  return { SBOX: sbox, INV: inv };
})();

/** Multiplication in GF(2^8). */
function gmul(a: number, b: number): number {
  let r = 0;
  while (b) { if (b & 1) r ^= a; a = (a << 1) ^ (a & 0x80 ? 0x11b : 0); b >>= 1; }
  return r & 0xff;
}

/** Expands a key into round keys (4·(rounds+1) words as bytes). */
function expandKey(key: Uint8Array): { readonly rk: Uint8Array; readonly rounds: number } {
  // AES-128/192/256: 4, 6 or 8 key words; 10, 12 or 14 rounds
  const nk = key.length / 4;
  if (![4, 6, 8].includes(nk)) throw new Error("AES key length");
  const rounds = nk + 6, total = 4 * (rounds + 1);
  const w = new Uint8Array(total * 4);
  w.set(key);
  let rcon = 1;
  for (let i = nk; i < total; i++) {
    let t = [w[(i - 1) * 4]!, w[(i - 1) * 4 + 1]!, w[(i - 1) * 4 + 2]!, w[(i - 1) * 4 + 3]!];
    // RotWord + SubWord + Rcon every nk words; SubWord only at i % nk == 4 for 256-bit keys
    if (i % nk === 0) { t = [SBOX[t[1]!]! ^ rcon, SBOX[t[2]!]!, SBOX[t[3]!]!, SBOX[t[0]!]!]; rcon = gmul(rcon, 2); }
    else if (nk > 6 && i % nk === 4) t = t.map((b) => SBOX[b]!);
    for (let k = 0; k < 4; k++) w[i * 4 + k] = w[(i - nk) * 4 + k]! ^ t[k]!;
  }
  return { rk: w, rounds };
}

/** Decrypts one 16-byte block in place. */
function decryptBlock(s: Uint8Array, rk: Uint8Array, rounds: number): void {
  // Inverse cipher: undo the last round key, then inverse rounds down to round 0
  const add = (r: number): void => { for (let i = 0; i < 16; i++) s[i] = s[i]! ^ rk[r * 16 + i]!; };
  add(rounds);
  for (let r = rounds - 1; r >= 0; r--) {
    // InvShiftRows (column-major state) then InvSubBytes
    const t = Uint8Array.from(s);
    for (let c = 0; c < 4; c++) for (let row = 0; row < 4; row++) s[((c + row) % 4) * 4 + row] = t[c * 4 + row]!;
    for (let i = 0; i < 16; i++) s[i] = INV[s[i]!]!;
    add(r);
    if (r === 0) break;
    // InvMixColumns
    for (let c = 0; c < 4; c++) {
      const a0 = s[c * 4]!, a1 = s[c * 4 + 1]!, a2 = s[c * 4 + 2]!, a3 = s[c * 4 + 3]!;
      s[c * 4] = gmul(a0, 14) ^ gmul(a1, 11) ^ gmul(a2, 13) ^ gmul(a3, 9);
      s[c * 4 + 1] = gmul(a0, 9) ^ gmul(a1, 14) ^ gmul(a2, 11) ^ gmul(a3, 13);
      s[c * 4 + 2] = gmul(a0, 13) ^ gmul(a1, 9) ^ gmul(a2, 14) ^ gmul(a3, 11);
      s[c * 4 + 3] = gmul(a0, 11) ^ gmul(a1, 13) ^ gmul(a2, 9) ^ gmul(a3, 14);
    }
  }
}

/** Encrypts one 16-byte block in place. */
function encryptBlock(s: Uint8Array, rk: Uint8Array, rounds: number): void {
  // Forward cipher: initial round key, then SubBytes, ShiftRows, MixColumns (not in the last round), round key
  const add = (r: number): void => { for (let i = 0; i < 16; i++) s[i] = s[i]! ^ rk[r * 16 + i]!; };
  add(0);
  for (let r = 1; r <= rounds; r++) {
    for (let i = 0; i < 16; i++) s[i] = SBOX[s[i]!]!;
    // ShiftRows (column-major state): row `row` moves left by `row` columns
    const t = Uint8Array.from(s);
    for (let c = 0; c < 4; c++) for (let row = 0; row < 4; row++) s[c * 4 + row] = t[((c + row) % 4) * 4 + row]!;
    if (r !== rounds) {
      // MixColumns
      for (let c = 0; c < 4; c++) {
        const a0 = s[c * 4]!, a1 = s[c * 4 + 1]!, a2 = s[c * 4 + 2]!, a3 = s[c * 4 + 3]!;
        s[c * 4] = gmul(a0, 2) ^ gmul(a1, 3) ^ a2 ^ a3;
        s[c * 4 + 1] = a0 ^ gmul(a1, 2) ^ gmul(a2, 3) ^ a3;
        s[c * 4 + 2] = a0 ^ a1 ^ gmul(a2, 2) ^ gmul(a3, 3);
        s[c * 4 + 3] = gmul(a0, 3) ^ a1 ^ a2 ^ gmul(a3, 2);
      }
    }
    add(r);
  }
}

/** AES-CBC encryption without padding (the data length is rounded down to whole blocks). */
export function aesCbcEncrypt(key: Uint8Array, iv: Uint8Array, data: Uint8Array): Uint8Array {
  const { rk, rounds } = expandKey(key);
  const out = new Uint8Array(data.length - (data.length % 16));
  let prev = Uint8Array.from(iv.subarray(0, 16));
  // Each block is XORed with the previous ciphertext (the IV first), then encrypted
  for (let o = 0; o + 16 <= data.length; o += 16) {
    const s = new Uint8Array(16);
    for (let i = 0; i < 16; i++) s[i] = data[o + i]! ^ prev[i]!;
    encryptBlock(s, rk, rounds);
    out.set(s, o);
    // The ciphertext block chains into the next block's XOR
    prev = s;
  }
  return out;
}

/** AES-CBC decryption (no padding removal; ECMA-376 data is block aligned). */
export function aesCbcDecrypt(key: Uint8Array, iv: Uint8Array, data: Uint8Array): Uint8Array {
  const { rk, rounds } = expandKey(key);
  const out = new Uint8Array(data.length - (data.length % 16));
  // Copies (Uint8Array.from), never views: Node Buffers return shared views from slice()
  let prev = Uint8Array.from(iv.subarray(0, 16));
  for (let o = 0; o + 16 <= data.length; o += 16) {
    const block = Uint8Array.from(data.subarray(o, o + 16));
    const s = Uint8Array.from(block);
    decryptBlock(s, rk, rounds);
    // XOR with the previous ciphertext block (the IV for the first)
    for (let i = 0; i < 16; i++) out[o + i] = s[i]! ^ prev[i]!;
    prev = block;
  }
  return out;
}

/** AES-ECB decryption. */
export function aesEcbDecrypt(key: Uint8Array, data: Uint8Array): Uint8Array {
  // Decrypt each 16-byte block independently (ECB is what the Standard encryption verifier uses)
  const { rk, rounds } = expandKey(key);
  const out = new Uint8Array(data.length - (data.length % 16));
  // A trailing partial block is dropped
  for (let o = 0; o + 16 <= data.length; o += 16) {
    const s = Uint8Array.from(data.subarray(o, o + 16));
    decryptBlock(s, rk, rounds);
    out.set(s, o);
  }
  return out;
}
