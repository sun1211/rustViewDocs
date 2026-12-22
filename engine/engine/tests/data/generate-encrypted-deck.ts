// Wraps a corpus deck in the agile encryption `$SRC`'s own tests write, for the password case of P2-06.
// Run from the `$SRC` checkout:
//   DECK_IN=<deck.pptx> DECK_OUT=<encrypted.pptx> ELECTRON_RUN_AS_NODE=1 <electron> <vite-node.mjs> <this file>
import { readFileSync, writeFileSync } from "node:fs";

// Both files are named in the environment and the target must be a deck, so no program argument is written over
const from = process.env["DECK_IN"], to = process.env["DECK_OUT"];
if (!from || !to?.endsWith("-encrypted.pptx")) throw new Error("set DECK_IN and DECK_OUT=<name>-encrypted.pptx");
const { encryptAgile } = await import(`${process.cwd()}/packages/engine-ts/test/fixtures/binary.ts`);
writeFileSync(to, encryptAgile(new Uint8Array(readFileSync(from)), "s3cret", 500));
