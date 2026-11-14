// Writes the fixture documents into a folder. Run through vite-node, because the engine fixtures are TypeScript:
//   npx vite-node apps/vscode/test/support/make-fixtures.mjs <folder> [--big]
//   <folder>  where the files go (the committed set lives in test/fixtures/workspace)
//   --big     also writes the large documents used by the performance run (a long Word file and a 200,000-row sheet)
// The last line printed is the name → path map as JSON, for the caller to read.
import { writeFixtures, writeHostileFixtures } from "./fixtures.mjs";

// The folder is created by the writer; the paths are printed for the caller
const folder = process.argv[2];
if (!folder) throw new Error("usage: make-fixtures.mjs <folder> [--big]");
// --hostile writes the crafted documents instead
const written = process.argv.includes("--hostile") ? writeHostileFixtures(folder) : writeFixtures(folder, { big: process.argv.includes("--big") });
process.stdout.write(`${JSON.stringify(written)}\n`);
