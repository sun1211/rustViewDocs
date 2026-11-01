import { mkdtemp, writeFile, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { NodeFileSource, runCli } from "../src/index.js";
import { docx, pptx, xlsx } from "../../engine-ts/test/fixtures.js";

async function setup() {
  const dir = await mkdtemp(join(tmpdir(), "viewdocs-"));
  const p = (n: string) => join(dir, n);
  await writeFile(p("a.docx"), docx({ paragraphs: 5 }));
  await writeFile(p("a.xlsx"), xlsx());
  await writeFile(p("a.pptx"), pptx());
  await writeFile(p("bad.docx"), "nope");
  return { dir, p };
}
const run = async (...args: string[]) => {
  const out: string[] = [];
  const code = await runCli(args, (s) => out.push(s));
  return { code, text: out.join("\n") };
};

describe("cli", () => {
  it("prints info, text, svg and sheets", async () => {
    const { p } = await setup();
    expect(JSON.parse((await run("info", p("a.docx"))).text)).toMatchObject({ kind: "word", pages: 1, title: "Q Report" });
    expect((await run("text", p("a.pptx"))).text).toContain("Welcome to ViewDocs");
    expect((await run("sheet", p("a.xlsx"))).text).toContain("Alpha\t$1,234.50\t3/15/2023");
    const svgOut = p("o.svg");
    expect((await run("svg", p("a.pptx"), "0", svgOut)).code).toBe(0);
    expect(await readFile(svgOut, "utf8")).toMatch(/^<svg/);
  });
  it("reports errors without stack traces", async () => {
    const { p } = await setup();
    const r = await run("info", p("bad.docx"));
    expect(r.code).toBe(1);
    expect(r.text).toContain("not supported");
    expect((await run("info", p("missing.docx"))).text).toContain("could not be found");
    expect((await run()).code).toBe(2);
  });
  it("file source exposes no write API", () => {
    expect(Object.getOwnPropertyNames(NodeFileSource.prototype).sort()).toEqual(["constructor", "name", "read", "size"]);
  });
});
