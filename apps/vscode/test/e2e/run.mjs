// End-to-end entry (convention §15): prepares the fixtures, then runs every spec in specs/ against the real VS Code with the built extension.
// Flags: --spec=<name> runs one spec file, --grep=<text> runs tests whose name contains the text,
// --update-baselines rewrites the visual baselines (review the images before committing them).
import { readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { prepare, report } from "./lib/harness.mjs";

const specsDir = join(dirname(fileURLToPath(import.meta.url)), "specs");
const only = process.argv.find((a) => a.startsWith("--spec="))?.slice(7);

console.log("Doc Viewer VS Code end-to-end");
prepare();
// Specs register and run their tests when imported, in file-name order
for (const file of readdirSync(specsDir).filter((f) => f.endsWith(".spec.mjs")).sort()) {
  if (only && !file.includes(only)) continue;
  await import(join(specsDir, file));
}
process.exit(report());
