// SHA-1, SHA-256, SHA-384 and SHA-512 in pure TypeScript (no WebCrypto: core and engines must also run on Hermes).
// Used only for ECMA-376 password key derivation and verification.

/** Hash function signature. */
export type HashFn = (data: Uint8Array) => Uint8Array;

/** Concatenates byte arrays. */
export function concat(...parts: readonly Uint8Array[]): Uint8Array {
  // Allocate once, then copy each part in order
  const out = new Uint8Array(parts.reduce((a, p) => a + p.length, 0));
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}

/** Pads a message per MD-strengthening: 0x80, zeros, then the bit length (8 or 16 bytes, big-endian). */
function pad(data: Uint8Array, block: number, lenBytes: number): Uint8Array {
  // Message, 0x80 terminator, zeros, then the big-endian bit length (MD padding)
  const n = data.length;
  const total = Math.ceil((n + 1 + lenBytes) / block) * block;
  const out = new Uint8Array(total);
  out.set(data);
  out[n] = 0x80;
  // Bit length as a 53-bit safe integer in the last bytes
  const bits = n * 8;
  for (let i = 0; i < 8; i++) out[total - 1 - i] = Math.floor(bits / 2 ** (8 * i)) & 0xff;
  return out;
}

/** SHA-1 (FIPS 180-4). */
export function sha1(data: Uint8Array): Uint8Array {
  const m = pad(data, 64, 8);
  // Initial hash values (FIPS 180-4)
  let h0 = 0x67452301, h1 = 0xefcdab89, h2 = 0x98badcfe, h3 = 0x10325476, h4 = 0xc3d2e1f0;
  const w = new Int32Array(80);
  for (let o = 0; o < m.length; o += 64) {
    // Message schedule: 16 words, expanded to 80 with a 1-bit rotation
    for (let i = 0; i < 16; i++) w[i] = (m[o + i * 4]! << 24) | (m[o + i * 4 + 1]! << 16) | (m[o + i * 4 + 2]! << 8) | m[o + i * 4 + 3]!;
    for (let i = 16; i < 80; i++) { const x = w[i - 3]! ^ w[i - 8]! ^ w[i - 14]! ^ w[i - 16]!; w[i] = (x << 1) | (x >>> 31); }
    let a = h0, b = h1, c = h2, d = h3, e = h4;
    // 80 rounds with the four SHA-1 round functions and constants
    for (let i = 0; i < 80; i++) {
      const f = i < 20 ? (b & c) | (~b & d) : i < 40 ? b ^ c ^ d : i < 60 ? (b & c) | (b & d) | (c & d) : b ^ c ^ d;
      const k = i < 20 ? 0x5a827999 : i < 40 ? 0x6ed9eba1 : i < 60 ? 0x8f1bbcdc : 0xca62c1d6;
      const t = (((a << 5) | (a >>> 27)) + f + e + k + w[i]!) | 0;
      e = d; d = c; c = (b << 30) | (b >>> 2); b = a; a = t;
    }
    h0 = (h0 + a) | 0; h1 = (h1 + b) | 0; h2 = (h2 + c) | 0; h3 = (h3 + d) | 0; h4 = (h4 + e) | 0;
  }
  return words32([h0, h1, h2, h3, h4]);
}

/** Big-endian bytes of 32-bit words. */
function words32(ws: readonly number[]): Uint8Array {
  const out = new Uint8Array(ws.length * 4);
  ws.forEach((x, i) => { out[i * 4] = x >>> 24; out[i * 4 + 1] = (x >>> 16) & 255; out[i * 4 + 2] = (x >>> 8) & 255; out[i * 4 + 3] = x & 255; });
  return out;
}

const K256 = new Int32Array([0x428a2f98, 0x71374491, -0x4a3f0431, -0x164a245b, 0x3956c25b, 0x59f111f1, -0x6dc07d5c, -0x54e3a12b, -0x27f85568, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, -0x7f214e02, -0x6423f959, -0x3e640e8c, -0x1b64963f, -0x1041b87a, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, -0x67c1aeae, -0x57ce3993, -0x4ffcd838, -0x40a68039, -0x391ff40d, -0x2a586eb9, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, -0x7e3d36d2, -0x6d8dd37b, -0x5d40175f, -0x57e599b5, -0x3db47490, -0x3893ae5d, -0x2e6d17e7, -0x2966f9dc, -0xbf1ca7b, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, -0x7b3787ec, -0x7338fdf8, -0x6f410006, -0x5baf9315, -0x41065c09, -0x398e870e]);

/** SHA-256 (FIPS 180-4). */
export function sha256(data: Uint8Array): Uint8Array {
  const m = pad(data, 64, 8);
  // Initial hash values, stored as signed 32-bit words
  const h = new Int32Array([0x6a09e667, -0x4498517b, 0x3c6ef372, -0x5ab00ac6, 0x510e527f, -0x64fa9774, 0x1f83d9ab, 0x5be0cd19]);
  const w = new Int32Array(64);
  const rotr = (x: number, n: number): number => (x >>> n) | (x << (32 - n));
  for (let o = 0; o < m.length; o += 64) {
    for (let i = 0; i < 16; i++) w[i] = (m[o + i * 4]! << 24) | (m[o + i * 4 + 1]! << 16) | (m[o + i * 4 + 2]! << 8) | m[o + i * 4 + 3]!;
    // Message schedule expansion
    for (let i = 16; i < 64; i++) {
      const s0 = rotr(w[i - 15]!, 7) ^ rotr(w[i - 15]!, 18) ^ (w[i - 15]! >>> 3), s1 = rotr(w[i - 2]!, 17) ^ rotr(w[i - 2]!, 19) ^ (w[i - 2]! >>> 10);
      w[i] = (w[i - 16]! + s0 + w[i - 7]! + s1) | 0;
    }
    let [a, b, c, d, e, f, g, hh] = [h[0]!, h[1]!, h[2]!, h[3]!, h[4]!, h[5]!, h[6]!, h[7]!];
    for (let i = 0; i < 64; i++) {
      // Compression round
      const t1 = (hh + (rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25)) + ((e & f) ^ (~e & g)) + K256[i]! + w[i]!) | 0;
      const t2 = ((rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) | 0;
      hh = g; g = f; f = e; e = (d + t1) | 0; d = c; c = b; b = a; a = (t1 + t2) | 0;
    }
    h[0] = (h[0]! + a) | 0; h[1] = (h[1]! + b) | 0; h[2] = (h[2]! + c) | 0; h[3] = (h[3]! + d) | 0; h[4] = (h[4]! + e) | 0; h[5] = (h[5]! + f) | 0; h[6] = (h[6]! + g) | 0; h[7] = (h[7]! + hh) | 0;
  }
  return words32(Array.from(h));
}

/** SHA-512 round constants as hi/lo 32-bit pairs. */
const K512 = (() => {
  // SHA-512 round constants as hex, split into high and low 32-bit words
  const hex = "428a2f98d728ae22 7137449123ef65cd b5c0fbcfec4d3b2f e9b5dba58189dbbc 3956c25bf348b538 59f111f1b605d019 923f82a4af194f9b ab1c5ed5da6d8118 d807aa98a3030242 12835b0145706fbe 243185be4ee4b28c 550c7dc3d5ffb4e2 72be5d74f27b896f 80deb1fe3b1696b1 9bdc06a725c71235 c19bf174cf692694 e49b69c19ef14ad2 efbe4786384f25e3 0fc19dc68b8cd5b5 240ca1cc77ac9c65 2de92c6f592b0275 4a7484aa6ea6e483 5cb0a9dcbd41fbd4 76f988da831153b5 983e5152ee66dfab a831c66d2db43210 b00327c898fb213f bf597fc7beef0ee4 c6e00bf33da88fc2 d5a79147930aa725 06ca6351e003826f 142929670a0e6e70 27b70a8546d22ffc 2e1b21385c26c926 4d2c6dfc5ac42aed 53380d139d95b3df 650a73548baf63de 766a0abb3c77b2a8 81c2c92e47edaee6 92722c851482353b a2bfe8a14cf10364 a81a664bbc423001 c24b8b70d0f89791 c76c51a30654be30 d192e819d6ef5218 d69906245565a910 f40e35855771202a 106aa07032bbd1b8 19a4c116b8d2d0c8 1e376c085141ab53 2748774cdf8eeb99 34b0bcb5e19b48a8 391c0cb3c5c95a63 4ed8aa4ae3418acb 5b9cca4f7763e373 682e6ff3d6b2b8a3 748f82ee5defb2fc 78a5636f43172f60 84c87814a1f0ab72 8cc702081a6439ec 90befffa23631e28 a4506cebde82bde9 bef9a3f7b2c67915 c67178f2e372532b ca273eceea26619c d186b8c721c0c207 eada7dd6cde0eb1e f57d4f7fee6ed178 06f067aa72176fba 0a637dc5a2c898a6 113f9804bef90dae 1b710b35131c471b 28db77f523047d84 32caab7b40c72493 3c9ebe0a15c9bebc 431d67c49c100d4c 4cc5d4becb3e42b6 597f299cfc657e2a 5fcb6fab3ad6faec 6c44198c4a475817".split(" ");
  const out = new Int32Array(160);
  hex.forEach((x, i) => { out[i * 2] = parseInt(x.slice(0, 8), 16) | 0; out[i * 2 + 1] = parseInt(x.slice(8), 16) | 0; });
  return out;
})();

/** SHA-512 family core; `iv` selects SHA-512 or SHA-384, `outWords` the output length in 32-bit words. */
function sha512core(data: Uint8Array, iv: readonly number[], outWords: number): Uint8Array {
  const m = pad(data, 128, 16);
  const h = Int32Array.from(iv);
  const w = new Int32Array(160);
  // 64-bit helpers on (hi, lo) pairs
  const add = (ah: number, al: number, bh: number, bl: number): [number, number] => { const lo = (al >>> 0) + (bl >>> 0); return [(ah + bh + Math.floor(lo / 0x100000000)) | 0, lo | 0]; };
  const rotr = (hi: number, lo: number, n: number): [number, number] => n < 32 ? [(hi >>> n) | (lo << (32 - n)), (lo >>> n) | (hi << (32 - n))] : [(lo >>> (n - 32)) | (hi << (64 - n)), (hi >>> (n - 32)) | (lo << (64 - n))];
  const shr = (hi: number, lo: number, n: number): [number, number] => [hi >>> n, (lo >>> n) | (hi << (32 - n))];
  // Each 128-byte block: 16 big-endian 64-bit words held as 32 halves
  for (let o = 0; o < m.length; o += 128) {
    for (let i = 0; i < 32; i++) w[i] = (m[o + i * 4]! << 24) | (m[o + i * 4 + 1]! << 16) | (m[o + i * 4 + 2]! << 8) | m[o + i * 4 + 3]!;
    for (let i = 16; i < 80; i++) {
      // σ0 and σ1 of the schedule, then the sum of four words
      const [ah, al] = [w[(i - 15) * 2]!, w[(i - 15) * 2 + 1]!], [bh, bl] = [w[(i - 2) * 2]!, w[(i - 2) * 2 + 1]!];
      const r1 = rotr(ah, al, 1), r8 = rotr(ah, al, 8), s7 = shr(ah, al, 7);
      const s0: [number, number] = [r1[0] ^ r8[0] ^ s7[0], r1[1] ^ r8[1] ^ s7[1]];
      const r19 = rotr(bh, bl, 19), r61 = rotr(bh, bl, 61), s6 = shr(bh, bl, 6);
      const s1: [number, number] = [r19[0] ^ r61[0] ^ s6[0], r19[1] ^ r61[1] ^ s6[1]];
      let t = add(w[(i - 16) * 2]!, w[(i - 16) * 2 + 1]!, s0[0], s0[1]);
      t = add(t[0], t[1], w[(i - 7) * 2]!, w[(i - 7) * 2 + 1]!);
      t = add(t[0], t[1], s1[0], s1[1]);
      w[i * 2] = t[0]; w[i * 2 + 1] = t[1];
    }
    // Compression rounds run on a copy of the state
    const v = Int32Array.from(h);
    for (let i = 0; i < 80; i++) {
      const [ah, al, bh, bl, ch, cl, dh, dl, eh, el, fh, fl, gh, gl, hh, hl] = Array.from(v) as [number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number];
      // Σ1(e), Ch(e,f,g), Σ0(a), Maj(a,b,c)
      const e14 = rotr(eh, el, 14), e18 = rotr(eh, el, 18), e41 = rotr(eh, el, 41);
      const S1: [number, number] = [e14[0] ^ e18[0] ^ e41[0], e14[1] ^ e18[1] ^ e41[1]];
      const chh = (eh & fh) ^ (~eh & gh), chl = (el & fl) ^ (~el & gl);
      let t1 = add(hh, hl, S1[0], S1[1]);
      t1 = add(t1[0], t1[1], chh, chl);
      t1 = add(t1[0], t1[1], K512[i * 2]!, K512[i * 2 + 1]!);
      t1 = add(t1[0], t1[1], w[i * 2]!, w[i * 2 + 1]!);
      const a28 = rotr(ah, al, 28), a34 = rotr(ah, al, 34), a39 = rotr(ah, al, 39);
      const S0: [number, number] = [a28[0] ^ a34[0] ^ a39[0], a28[1] ^ a34[1] ^ a39[1]];
      const mjh = (ah & bh) ^ (ah & ch) ^ (bh & ch), mjl = (al & bl) ^ (al & cl) ^ (bl & cl);
      const t2 = add(S0[0], S0[1], mjh, mjl);
      const ne = add(dh, dl, t1[0], t1[1]), na = add(t1[0], t1[1], t2[0], t2[1]);
      v.set([na[0], na[1], ah, al, bh, bl, ch, cl, ne[0], ne[1], eh, el, fh, fl, gh, gl]);
    }
    // Add the compressed chunk into the hash state
    for (let i = 0; i < 8; i++) { const s = add(h[i * 2]!, h[i * 2 + 1]!, v[i * 2]!, v[i * 2 + 1]!); h[i * 2] = s[0]; h[i * 2 + 1] = s[1]; }
  }
  return words32(Array.from(h).slice(0, outWords));
}

/** SHA-512. */
export function sha512(data: Uint8Array): Uint8Array {
  return sha512core(data, [0x6a09e667, 0xf3bcc908, 0xbb67ae85, 0x84caa73b, 0x3c6ef372, 0xfe94f82b, 0xa54ff53a, 0x5f1d36f1, 0x510e527f, 0xade682d1, 0x9b05688c, 0x2b3e6c1f, 0x1f83d9ab, 0xfb41bd6b, 0x5be0cd19, 0x137e2179].map((x) => x | 0), 16);
}
/** SHA-384. */
export function sha384(data: Uint8Array): Uint8Array {
  return sha512core(data, [0xcbbb9d5d, 0xc1059ed8, 0x629a292a, 0x367cd507, 0x9159015a, 0x3070dd17, 0x152fecd8, 0xf70e5939, 0x67332667, 0xffc00b31, 0x8eb44a87, 0x68581511, 0xdb0c2e0d, 0x64f98fa7, 0x47b5481d, 0xbefa4fa4].map((x) => x | 0), 12);
}

/** Hash function by ECMA-376 algorithm name. */
export function hashByName(name: string): HashFn | undefined {
  // Accept SHA-1 / SHA1 / sha256 spellings from the encryption XML
  switch (name.toUpperCase().replace("-", "")) {
    case "SHA1": return sha1;
    case "SHA256": return sha256;
    case "SHA384": return sha384;
    case "SHA512": return sha512;
    // Unknown algorithm names are reported by the caller as unsupported encryption
    default: return undefined;
  }
}
