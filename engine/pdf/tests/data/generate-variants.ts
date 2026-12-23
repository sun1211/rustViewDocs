// Records `variants.json`: the files of v1.0's `simplePdf` for every structure and encryption the text cases open.
// Run under v1.0: cd <v1.0 worktree> && VIEWDOCS_SRC=$PWD npx vite-node <this file> <out.json>
import { writeFileSync } from "node:fs";
import { join } from "node:path";

const SRC = process.env.VIEWDOCS_SRC!;
const out = process.argv.find((a) => a.endsWith(".json"))!;
const { simplePdf } = await import(/* @vite-ignore */ join(SRC, "packages/engine-ts/test/fixtures/pdf.ts"));

const files: Record<string, Uint8Array> = {
  table: simplePdf({ xref: "table" }),
  stream: simplePdf({ xref: "stream" }),
  objstm: simplePdf({ xref: "objstm" }),
  junk: simplePdf({ junk: 300 }),
  badoffsets: simplePdf({ xref: "badoffsets" }),
  none: simplePdf({ xref: "none" }),
  notrailer: simplePdf({ xref: "notrailer" }),
};
const schemes = [
  ["rc4-40", { kind: "rc4", bits: 40 }],
  ["rc4-128", { kind: "rc4", bits: 128 }],
  ["aes-128", { kind: "aesv2" }],
  ["aes-256-r5", { kind: "aesv3", rev: 5 }],
  ["aes-256-r6", { kind: "aesv3", rev: 6 }],
] as const;
for (const [name, scheme] of schemes) {
  // An empty user password opens by itself; "secret" must be asked for
  files[`${name}-open`] = simplePdf({ encrypt: { ...scheme, user: "", owner: "owner" } });
  files[`${name}-locked`] = simplePdf({ encrypt: { ...scheme, user: "secret", owner: "owner" } });
}
files["aes-128-stream"] = simplePdf({ encrypt: { kind: "aesv2", user: "", owner: "o" }, xref: "stream" });
files["aes-128-owner-o"] = simplePdf({ encrypt: { kind: "aesv2", user: "", owner: "o" } });
files["rc4-128-owner-o"] = simplePdf({ encrypt: { kind: "rc4", bits: 128, user: "", owner: "o" } });
const hex = Object.fromEntries(Object.entries(files).map(([k, v]) => [k, Buffer.from(v).toString("hex")]));
writeFileSync(out, `${JSON.stringify(hex, null, 1)}\n`);
