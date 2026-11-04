// Run through vite-node (it resolves the engine fixtures' `.js` imports to their `.ts` sources): writes the fixtures
// into the folder given as the first argument and prints name → path as JSON on the last line.
import { writeFixtures } from "./lib/fixtures.mjs";

// The folder is created by the caller; the paths are printed for it to read
process.stdout.write(JSON.stringify(writeFixtures(process.argv[2])));
