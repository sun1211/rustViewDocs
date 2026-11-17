#!/usr/bin/env node
// Checks the store listing texts against the limits of Google Play and the App Store, and that no text promises something the app
// does not do yet (run by `pnpm check:mobile`). Android files: store/android/metadata/en-US; iOS: store/ios/metadata/en-US.
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// 1. Where the listings are: this script is apps/mobile/scripts
const here = dirname(fileURLToPath(import.meta.url));
const storeDir = resolve(here, "../store");

// 2. Character limits per file (Play: title 30, short 80, full 4000, release notes 500; App Store: name 30, subtitle 30,
//    promotional text 170, keywords 100, description 4000, release notes 4000)
const LISTINGS = [
  { dir: "android/metadata/en-US", limits: { "title.txt": 30, "short_description.txt": 80, "full_description.txt": 4000, "changelogs/1.txt": 500 } },
  { dir: "ios/metadata/en-US", limits: { "name.txt": 30, "subtitle.txt": 30, "promotional_text.txt": 170, "keywords.txt": 100, "description.txt": 4000, "release_notes.txt": 4000 } },
];

// 3. Features the app does not have yet: a listing that names one is misleading (Play metadata policy, App Review 2.3).
//    Remove a phrase from this list when the feature ships. "Open with": no document-type or intent registration yet (plan MOB-30/31).
const NOT_YET = [/open with/i, /open in\b/i, /share sheet/i, /\bedit(s|ing)? (your )?(documents|files)\b(?! use an editor)/i];

const problems = [];
for (const { dir, limits } of LISTINGS) {
  for (const [file, limit] of Object.entries(limits)) {
    const path = join(storeDir, dir, file);
    // 4. A missing file is a problem: every field the store requires has a file
    if (!existsSync(path)) {
      problems.push(`${dir}/${file}: missing`);
      continue;
    }
    // 5. Length without the final newline, and no claim of a missing feature
    const text = readFileSync(path, "utf8").replace(/\n$/, "");
    if (text.length > limit) problems.push(`${dir}/${file}: ${text.length} characters, the limit is ${limit}`);
    for (const pattern of NOT_YET) if (pattern.test(text)) problems.push(`${dir}/${file}: mentions a feature the app does not have yet (${pattern})`);
  }
}

// 6. Report
for (const p of problems) process.stdout.write(`${p}\n`);
process.stdout.write(problems.length > 0 ? `\n${problems.length} store text problem(s).\n` : "check:store OK\n");
process.exit(problems.length > 0 ? 1 : 0);
