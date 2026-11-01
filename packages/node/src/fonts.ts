// Font loading for Node: the bundled OFL pack (from @viewdocs/fonts) and system fonts (FontProvider).

import { readFileSync, readdirSync, statSync } from "node:fs";
import { createHash } from "node:crypto";
import { join } from "node:path";
import type { FontFile, FontProvider } from "@viewdocs/core";

/** One manifest row of @viewdocs/fonts. */
interface ManifestFont { readonly file: string; readonly family: string; readonly style: FontFile["style"]; readonly sha256: string }

/** Reads the pack from its directory, verifying each file's SHA-256 against the manifest (tampered files are skipped). */
export function readFontPack(packDir: string): readonly FontFile[] {
  // The manifest lists each file with its family, style and SHA-256
  const manifest = JSON.parse(readFileSync(join(packDir, "manifest.json"), "utf8")) as { fonts: ManifestFont[] };
  const out: FontFile[] = [];
  for (const f of manifest.fonts) {
    const bytes = new Uint8Array(readFileSync(join(packDir, f.file)));
    // Integrity: the manifest hash must match the bytes we register with the engine
    if (createHash("sha256").update(bytes).digest("hex") !== f.sha256) continue;
    out.push({ id: `pack:${f.file}`, family: f.family, style: f.style, bytes });
  }
  return out;
}

/** Per-OS font folders; the platform is passed in as data (convention §11.5). */
export const SYSTEM_FONT_DIRS: Readonly<Record<string, readonly string[]>> = {
  darwin: ["/System/Library/Fonts", "/Library/Fonts", "~/Library/Fonts"],
  win32: ["C:\\Windows\\Fonts"],
  linux: ["/usr/share/fonts", "/usr/local/share/fonts", "~/.fonts", "~/.local/share/fonts"],
};

/** System fonts by file name (TrueType only; families are guessed from names like "Arial Bold.ttf"). */
export class NodeFontProvider implements FontProvider {
  private index: Map<string, Map<string, string>> | undefined;
  constructor(private readonly dirs: readonly string[], private readonly home = process.env.HOME ?? "") {}

  /** Lazily scans the folders (bounded depth and count). */
  private scan(): Map<string, Map<string, string>> {
    // The folder index is built once per provider
    if (this.index) return this.index;
    const idx = new Map<string, Map<string, string>>();
    const walk = (dir: string, depth: number): void => {
      // Depth- and size-limited walk so a huge font folder cannot stall start-up
      if (depth > 4 || idx.size > 5000) return;
      let names: string[];
      try { names = readdirSync(dir); } catch { return; }
      for (const n of names) {
        const p = join(dir, n);
        try { if (statSync(p).isDirectory()) { walk(p, depth + 1); continue; } } catch { continue; }
        if (!/\.ttf$/i.test(n)) continue;
        // "Arial Bold Italic.ttf" / "Arial-BoldItalic.ttf" → family "arial", style "bold-italic"
        const base = n.replace(/\.ttf$/i, "").replace(/[-_]/g, " ");
        const bold = /bold/i.test(base), italic = /italic|oblique/i.test(base);
        const family = base.replace(/\b(bold|italic|oblique|regular|book|roman)\b/gi, "").trim().toLowerCase();
        const style = bold && italic ? "bold-italic" : bold ? "bold" : italic ? "italic" : "regular";
        let styles = idx.get(family);
        if (!styles) { styles = new Map(); idx.set(family, styles); }
        if (!styles.has(style)) styles.set(style, p);
      }
    };
    for (const d of this.dirs) walk(d.replace(/^~/, this.home), 0);
    return (this.index = idx);
  }

  async systemFamilies(): Promise<readonly string[]> { return [...this.scan().keys()]; }
  async fontBytes(family: string, style: string): Promise<Uint8Array | undefined> {
    const p = this.scan().get(family.toLowerCase())?.get(style);
    if (!p) return undefined;
    try { return new Uint8Array(readFileSync(p)); } catch { return undefined; }
  }
}
