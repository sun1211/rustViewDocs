#!/usr/bin/env node
// Enforces convention §7.1: every function body must explain its steps with inline `//` comments.
// Rule: a function whose body spans >= 6 lines needs at least floor(lines / 10) + 1 comment lines inside it.
// Usage: node tools/check-comments.mjs [files...]   (no args = every .ts/.tsx under packages/*/src, packages/*/test and apps/*, plus tools/**/*.mjs)
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";

// Collect files: explicit arguments win, otherwise walk the package source and test folders.
function walk(dir, out) {
  // Recurse into folders, skipping dependencies and build output; keep TypeScript and tool scripts
  for (const name of readdirSync(dir)) {
    if (name === "node_modules" || name === "dist") continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else if (((p.endsWith(".ts") || p.endsWith(".tsx")) && !p.endsWith(".d.ts")) || p.endsWith(".mjs")) out.push(p);
  }
}
let files = process.argv.slice(2);
if (files.length === 0) {
  for (const pkg of readdirSync("packages")) for (const sub of ["src", "test"]) {
    try { walk(join("packages", pkg, sub), files); } catch { /* package without that folder */ }
  }
  // Apps follow the same rule: source, scripts and end-to-end tests (convention §7.1 covers all code)
  for (const app of readdirSync("apps")) for (const sub of ["src", "scripts", "e2e", "test"]) {
    try { walk(join("apps", app, sub), files); } catch { /* app without that folder */ }
  }
  // Tool scripts follow the same rule (convention §7.1 covers all code)
  walk("tools", files);
}

const MIN_LINES = 6;
const violations = [];

for (const file of files) {
  const text = readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.ES2022, true);
  const lineOf = (pos) => sf.getLineAndCharacterOfPosition(pos).line;

  // Visit every function-like node that has a block body (arrow expressions without braces are skipped).
  const visit = (node) => {
    // Only block bodies are measured; expression-bodied arrows have nothing to annotate
    const body = node.body;
    if (body && ts.isBlock(body) && (ts.isFunctionLike(node))) {
      const start = lineOf(body.getStart()), end = lineOf(body.getEnd());
      const lines = end - start + 1;
      if (lines >= MIN_LINES) {
        // Count comment-only lines and trailing comments inside the body text.
        const inner = text.split("\n").slice(start + 1, end).filter((l) => /^\s*\/\//.test(l) || /\S.*\s\/\/\s/.test(l) || /^\s*\/\*/.test(l)).length;
        const need = Math.floor(lines / 10) + 1;
        if (inner < need) {
          const name = node.name?.getText(sf) ?? (ts.isArrowFunction(node) || ts.isFunctionExpression(node) ? "<anonymous>" : "<fn>");
          violations.push(`${file}:${start + 1} ${name}() has ${inner}/${need} comment lines (${lines} lines)`);
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
}

for (const v of violations) console.log(v);
console.log(violations.length ? `\n${violations.length} function(s) need more inline comments (convention §7.1).` : "check:comments OK");
process.exit(violations.length ? 1 : 0);
