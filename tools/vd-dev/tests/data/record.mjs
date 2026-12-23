// Records what `$SRC`'s `viewdocs-dev` prints and draws (`cases.json`, `*.png`), read by `tests/vd_dev.rs`.
// Run in a checkout of v1.0 with its packages built:
//   node <this file> <v1.0 checkout> <repo>/fixtures/corpus
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const [v1, corpus] = process.argv.slice(2);
const out = dirname(fileURLToPath(import.meta.url));
const { run } = await import(pathToFileURL(join(v1, "tools/viewdocs-dev/cli.mjs")).href);

const files = ["word/a-ab5c44b9.docx", "slides/a-af2757ae.pptx", "sheet/a-2efae2b8.xlsx", "pdf/a-ee2748ae.pdf", "design/a-3b60b701.figcraft"];
const cases = [];
/** One command; `password` goes through the environment, as the tool takes it. */
async function record(args, password) {
  if (password) process.env.VIEWDOCS_PASSWORD = password;
  else delete process.env.VIEWDOCS_PASSWORD;
  const lines = [];
  const code = await run([args[0], ...(args[1] ? [join(corpus, args[1])] : []), ...args.slice(2)], (s) => lines.push(s));
  cases.push({ args, ...(password ? { password } : {}), code, out: lines.map((l) => `${l}\n`).join("") });
}
for (const file of files) {
  await record(["info", file]);
  await record(["text", file]);
  if (!file.startsWith("sheet/")) await record(["png", file, "0", join(out, `${file.split("/")[0]}.png`)]);
}
await record(["png", files[1], "1", join(out, "slide-1@0.5.png"), "0.5"]);
await record(["png", files[2]]);
await record(["sheet", files[2]]);
await record(["sheet", files[2], "1", "2"]);
await record(["sheet", files[0]]);
await record(["sheet", files[2], "9"]);
await record(["find", files[0], "report"]);
await record(["find", files[2], "Alpha"]);
await record(["find", files[1], "no such words"]);
// What goes wrong
await record(["info"]);
await record(["nothing", files[0]]);
await record(["info", "word/x-9722d87e.docx"]);
await record(["info", "word/there is no such file.docx"]);
await record(["png", files[0], "99", join(out, "none.png")]);
await record(["info", "word/secret-311b3942.docx"], "pw");
await record(["info", "word/secret-311b3942.docx"], "wrong");
await record(["info", "word/secret-311b3942.docx"]);
// The place the pictures were written to belongs to this run only
for (const c of cases) if (c.args[0] === "png" && c.args[3]) c.args[3] = c.args[3].split(/[\\/]/).at(-1);
writeFileSync(join(out, "cases.json"), JSON.stringify(cases, null, 1) + "\n");
console.log(cases.length, "cases", readFileSync(join(out, "cases.json")).length, "bytes");
// A document that failed to open leaves its file watcher behind
process.exit(0);
