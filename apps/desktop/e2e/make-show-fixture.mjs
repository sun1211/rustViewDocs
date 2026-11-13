// Run through vite-node: writes the deck for the slide-show probe (show-fps.mjs) into the folder given as argument 2:
// 12 slides with a 12 MP photo on the slide master and a one-second fade into every slide. Prints its path as JSON.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { photoDeck } from "../../../packages/engine-ts/test/fixtures/photos.js";

// 1. The deck: 12 slides is enough for several transitions; the photo is what makes each frame expensive
const dir = process.argv[2];
writeFileSync(join(dir, "show.pptx"), photoDeck({ count: 12, w: 4000, h: 3000, fadeMs: 1000 }));
// 2. The path goes to the caller as the last JSON line of the output
process.stdout.write(JSON.stringify({ deck: join(dir, "show.pptx") }));
