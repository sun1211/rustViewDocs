// [F-PERF-11] Decoded pictures, their reduced copies and the decoded images of PDF pages stay inside one byte budget, and a
// picture that was evicted and is needed again is made again with the very same pixels. Before the budget, a decoded 12 MP photo
// lived as long as its document and every zoom step left a reduced copy beside it.
import { describe, expect, it } from "vitest";
import type { PdfHandle, SlidesHandle, WordHandle } from "@viewdocs/core";
import { createTsEngine } from "../src/index.js";
import { FontDb } from "../src/fonts/font-db.js";
import { decodeImage } from "../src/image/decode.js";
import { PictureCache } from "../src/image/picture-cache.js";
import { OpcPackage } from "../src/package/opc.js";
import { ImageCache } from "../src/scene/render-scene.js";
import { openWordFormat } from "../src/word/open.js";
import { photoDeck, photoDocx, scanPdf } from "./fixtures/photos.js";
import { LIMITS, PACK } from "./helpers.js";

const MIB = 1024 * 1024;
/** A picture of `n` bytes of pixels. */
const picture = (n: number): { readonly width: number; readonly height: number; readonly rgba: Uint8Array } => ({ width: n / 4, height: 1, rgba: new Uint8Array(n) });
/** Byte equality at native speed (a deep `toEqual` over megabytes is far too slow). */
const sameBytes = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && Buffer.compare(Buffer.from(a.buffer, a.byteOffset, a.length), Buffer.from(b.buffer, b.byteOffset, b.length)) === 0;

describe("PictureCache", () => {
  it("[F-PERF-11] never holds more bytes than its budget, however many pictures of whatever size pass through", () => {
    // 2,000 pictures of random sizes (some bigger than the whole budget) from random owners; the budget is checked after every one
    const cache = new PictureCache(1000);
    const owners = Array.from({ length: 40 }, () => ({}));
    let seed = 12345;
    const next = (): number => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
    for (let i = 0; i < 2000; i++) {
      const owner = owners[Math.floor(next() * owners.length)]!;
      cache.keep(owner, `t${Math.floor(next() * 3)}`, () => picture(4 * (1 + Math.floor(next() * 400))));
      expect(cache.bytes).toBeLessThanOrEqual(1000);
    }
    // Whatever is held adds up: the byte count is the sum over the entries, not a drifting counter
    expect(cache.bytes).toBeGreaterThan(0);
    cache.clear();
    expect([cache.bytes, cache.size]).toEqual([0, 0]);
  });

  it("[F-PERF-11] evicts the least recently used picture, and a hit refreshes it", () => {
    // The budget holds three 100-byte pictures
    const cache = new PictureCache(300);
    const [a, b, c, d] = [{}, {}, {}, {}];
    const made: string[] = [];
    const keep = (o: object, name: string): void => { cache.keep(o, "x", () => { made.push(name); return picture(100); }); };
    keep(a, "a"); keep(b, "b"); keep(c, "c");
    // Using `a` again makes `b` the oldest; adding `d` evicts `b`
    keep(a, "a-again");
    keep(d, "d");
    keep(a, "a-hit"); keep(c, "c-hit"); keep(d, "d-hit");
    expect(made).toEqual(["a", "b", "c", "d"]);
    keep(b, "b-again");
    expect(made).toEqual(["a", "b", "c", "d", "b-again"]);
  });

  it("[F-PERF-11] a picture larger than the whole budget is made and used but not kept; a failed make is remembered", () => {
    const cache = new PictureCache(100);
    let made = 0, tried = 0;
    const big = {};
    // Above the budget: handed back every time, held never
    expect(cache.keep(big, "x", () => { made++; return picture(400); })?.rgba.length).toBe(400);
    cache.keep(big, "x", () => { made++; return picture(400); });
    expect([made, cache.bytes]).toEqual([2, 0]);
    // A make that gives nothing (an undecodable picture) is not run again for that owner and tag, but another tag is
    const bad = {};
    expect(cache.keep(bad, "decode", () => { tried++; return undefined; })).toBeUndefined();
    expect(cache.keep(bad, "decode", () => { tried++; return undefined; })).toBeUndefined();
    expect(tried).toBe(1);
    expect(cache.keep(bad, "other", () => { tried++; return picture(8); })).toBeDefined();
    expect(tried).toBe(2);
  });
});

describe("pictures in a document", () => {
  /** A Word document with `n` distinct 400 × 300 photos (480 KB decoded each), opened over the given picture cache. */
  function open(images: ImageCache, pages = 3): WordHandle {
    const bytes = photoDocx({ count: pages, w: 400, h: 300 });
    const fonts = new FontDb(); fonts.add(PACK);
    return openWordFormat("docx", bytes, { fonts, images, limits: LIMITS, encrypted: false }, undefined, new OpcPackage(bytes, LIMITS)) as WordHandle;
  }

  it("[F-PERF-11] a 1 MiB budget renders every page of a photo document at every scale with the bytes of an unlimited budget", async () => {
    // Three pages whose pictures are 480 KB each, drawn at scales that reduce them and scales that enlarge them
    const small = new ImageCache(undefined, new PictureCache(1 * MIB)), unlimited = new ImageCache(undefined, new PictureCache(1024 * MIB));
    const tight = open(small), roomy = open(unlimited);
    for (const scale of [1, 0.2, 2, 0.5, 1]) {
      for (let page = 0; page < 3; page++) {
        const a = await tight.render({ page, scale }), b = await roomy.render({ page, scale });
        expect(sameBytes(a.rgba, b.rgba), `page ${page} at ${scale}`).toBe(true);
        // The budget holds after every render
        expect(small.pictures.bytes).toBeLessThanOrEqual(1 * MIB);
      }
    }
    // The unlimited cache kept all three decoded photos (and some reductions); the small one could not
    expect(unlimited.pictures.bytes).toBeGreaterThan(small.pictures.bytes);
  });

  it("[F-PERF-11] a picture evicted and needed again is decoded again, and gives equal pixels", () => {
    // A budget for one decoded 400 × 300 picture (480 KB): the second picture evicts the first
    let decodes = 0;
    const images = new ImageCache((b) => { decodes++; return decodeImage(b); }, new PictureCache(600 * 1024));
    const bytes = photoDocx({ count: 2, w: 400, h: 300 });
    const pkg = new OpcPackage(bytes, LIMITS);
    const one = pkg.bytes("word/media/photo0.jpg")!, two = pkg.bytes("word/media/photo1.jpg")!;
    const first = images.get(one)!;
    const firstCopy = Uint8Array.from(first.rgba);
    images.get(two);
    expect(decodes).toBe(2);
    // `one` was pushed out: asking again decodes again, to the same pixels
    const again = images.get(one)!;
    expect(decodes).toBe(3);
    expect(again).not.toBe(first);
    expect(sameBytes(again.rgba, firstCopy)).toBe(true);
  });

  it("[F-PERF-11] releaseMemory empties the picture cache; the open documents still draw the same pixels", async () => {
    // The engine keeps pictures while a document is drawn; the host's release hook gives them all back
    const engine = createTsEngine();
    await engine.registerFonts(PACK);
    // 1. Draw two pages (a decoded picture each, and a reduced copy for the small scale): the cache holds pixels
    const doc = (await engine.open({ name: "p.docx", bytes: photoDocx({ count: 2, w: 400, h: 300 }), limits: LIMITS })) as WordHandle;
    const before = await doc.render({ page: 0, scale: 1 });
    await doc.render({ page: 1, scale: 0.3 });
    expect(engine.pictureBytes).toBeGreaterThan(0);
    // 2. Release: nothing is held; the first page is drawn again with the same bytes (its picture is decoded again)
    engine.releaseMemory();
    expect(engine.pictureBytes).toBe(0);
    const after = await doc.render({ page: 0, scale: 1 });
    expect(sameBytes(after.rgba, before.rgba)).toBe(true);
    expect(engine.pictureBytes).toBeGreaterThan(0);
  });

  it("[F-PERF-11] a scanned PDF renders every page at every scale with the bytes of an unlimited budget under a 1 MiB budget, and the engine stays within it", async () => {
    // Four scan pages of 320 × 416 pixels (520 KB decoded each); the page, its thumbnail and tiles all reduce the picture
    const bytes = scanPdf({ count: 4, w: 320, h: 416 });
    const make = async (decodedImageBytes: number): Promise<{ engine: ReturnType<typeof createTsEngine>; doc: PdfHandle }> => {
      // One engine per budget, so the two caches are separate; the same bytes open in both
      const engine = createTsEngine({ decodedImageBytes });
      await engine.registerFonts(PACK);
      return { engine, doc: (await engine.open({ name: "s.pdf", bytes, limits: LIMITS })) as PdfHandle };
    };
    const tight = await make(1 * MIB), roomy = await make(1024 * MIB);
    // Every page at three scales (two reduce the picture, one draws it as it is), compared page by page
    for (const scale of [0.25, 1, 0.5]) {
      for (let page = 0; page < 4; page++) {
        const a = await tight.doc.render({ page, scale }), b = await roomy.doc.render({ page, scale });
        expect(sameBytes(a.rgba, b.rgba), `page ${page} at ${scale}`).toBe(true);
        expect(tight.engine.pictureBytes).toBeLessThanOrEqual(1 * MIB);
      }
    }
    // A tile of a page reduces the same image again from the cache, or decodes it again: the pixels do not depend on which
    const tileA = await tight.doc.renderArea({ page: 2, scale: 0.5, area: { x: 0, y: 0, w: 306, h: 396 } });
    const tileB = await roomy.doc.renderArea({ page: 2, scale: 0.5, area: { x: 0, y: 0, w: 306, h: 396 } });
    expect(sameBytes(tileA.rgba, tileB.rgba)).toBe(true);
    expect(roomy.engine.pictureBytes).toBeGreaterThan(tight.engine.pictureBytes);
  });

  it("[F-PERF-11] closing a document gives back its pictures at once and leaves the other documents' pictures alone", async () => {
    // Two documents share the engine's budget; each has pictures kept for it
    const engine = createTsEngine();
    await engine.registerFonts(PACK);
    const a = (await engine.open({ name: "a.docx", bytes: photoDocx({ count: 2, w: 400, h: 300 }), limits: LIMITS })) as WordHandle;
    const b = (await engine.open({ name: "b.pdf", bytes: scanPdf({ count: 1, w: 320, h: 416 }), limits: LIMITS })) as PdfHandle;
    await a.render({ page: 0, scale: 1 }); await a.render({ page: 1, scale: 0.3 });
    const afterA = engine.pictureBytes;
    await b.render({ page: 0, scale: 0.5 });
    const both = engine.pictureBytes;
    expect(afterA).toBeGreaterThan(0);
    expect(both).toBeGreaterThan(afterA);
    // Closing the PDF removes exactly its share; closing the Word document removes the rest
    b.dispose();
    expect(engine.pictureBytes).toBe(afterA);
    a.dispose();
    expect(engine.pictureBytes).toBe(0);
    // Closing twice is harmless
    a.dispose();
    expect(engine.pictureBytes).toBe(0);
  });

  it("[F-PERF-14] releaseMemory also drops the media bytes the open packages kept, and a closed document's package is forgotten", async () => {
    // A deck reads its master photo from the ZIP once and keeps the bytes (one decode per picture); the release gives those back too
    const engine = createTsEngine();
    await engine.registerFonts(PACK);
    const open = async (name: string, w: number): Promise<SlidesHandle> => (await engine.open({ name, bytes: photoDeck({ count: 3, w, h: 240 }), limits: LIMITS })) as SlidesHandle;
    const deck = await open("d.pptx", 320), other = await open("e.pptx", 200);
    const before: Uint8Array[] = [];
    for (let i = 0; i < 3; i++) before.push((await deck.render({ slide: i, scale: 0.5 })).rgba);
    const deckOnly = engine.mediaBytes;
    await other.render({ slide: 0, scale: 0.5 });
    expect(deckOnly).toBeGreaterThan(0);
    expect(engine.mediaBytes).toBeGreaterThan(deckOnly);
    // 1. Closing a document forgets its package: only the other deck's bytes are counted
    other.dispose();
    expect(engine.mediaBytes).toBe(deckOnly);
    // 2. Release: no media bytes and no pictures are held; every slide is drawn again with the same bytes
    engine.releaseMemory();
    expect(engine.mediaBytes).toBe(0);
    expect(engine.pictureBytes).toBe(0);
    for (let i = 0; i < 3; i++) expect(sameBytes((await deck.render({ slide: i, scale: 0.5 })).rgba, before[i]!), `slide ${i}`).toBe(true);
    deck.dispose();
  }, 60_000);
});
