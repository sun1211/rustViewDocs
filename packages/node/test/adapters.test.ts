// Node adapters run the core contract suites (convention §12) plus their own behaviour.
import { mkdtempSync, writeFileSync, readFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { NotFoundError } from "@viewdocs/core";
import { fileSourceContract, keyValueStoreContract } from "@viewdocs/core/testing";
import { NodeFileSource, NodeFontProvider, NodeKeyValueStore, readFontPack } from "../src/index.js";

// Each test gets its own temp directory (real I/O only in adapter tests, convention §15)
const dir = (): string => mkdtempSync(join(tmpdir(), "viewdocs-"));

fileSourceContract({ describe, it, expect: expect as never }, async () => {
  // A real file in a fresh temp folder, described through the adapter
  const p = join(dir(), "a.bin");
  const bytes = new Uint8Array([1, 2, 3, 4]);
  writeFileSync(p, bytes);
  const source = new NodeFileSource();
  return { source, file: await source.describe(p), bytes };
});
keyValueStoreContract({ describe, it, expect: expect as never }, () => new NodeKeyValueStore(join(dir(), "settings.json")));

describe("[F-CORE-11] node adapters", () => {
  it("reports missing files with a typed error and no path", async () => {
    // The error is typed and its message never leaks the path
    const err = await new NodeFileSource().describe(join(dir(), "missing.docx")).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(NotFoundError);
    expect(String((err as Error).message)).not.toContain("missing.docx");
  });

  it("persists key-value data atomically and survives a corrupt file", () => {
    const f = join(dir(), "s.json");
    // A write lands as JSON and leaves no temp file behind
    new NodeKeyValueStore(f).set("k", "v");
    expect(JSON.parse(readFileSync(f, "utf8"))).toEqual({ k: "v" });
    expect(existsSync(`${f}.${process.pid}.tmp`)).toBe(false);
    // A corrupt file reads as empty instead of throwing
    writeFileSync(f, "{not json");
    expect(new NodeKeyValueStore(f).get("k")).toBeUndefined();
  });

  it("[F-CORE-10] loads the OFL pack with hash verification", () => {
    // The bundled pack resolves from the repo's fonts package and passes its hash check
    const pack = readFontPack(join(dirname(fileURLToPath(import.meta.url)), "../../fonts"));
    // Four styles of each of the five text families, plus the two symbol fallback faces
    expect(pack.map((f) => f.family)).toEqual(expect.arrayContaining(["Carlito", "Caladea", "Liberation Sans", "Liberation Serif", "Liberation Mono", "Noto Sans Symbols 2", "Noto Sans Math"]));
    expect(pack).toHaveLength(22);
  });

  it("[F-CORE-10] scans font folders by file name", async () => {
    const d = dir();
    // A fake font file named by family and style is found by the provider
    writeFileSync(join(d, "Demo Sans Bold.ttf"), new Uint8Array([1]));
    const p = new NodeFontProvider([d]);
    expect(await p.systemFamilies()).toContain("demo sans");
    expect(await p.fontBytes("Demo Sans", "bold")).toEqual(new Uint8Array([1]));
    expect(await p.fontBytes("Demo Sans", "italic")).toBeUndefined();
  });
});
