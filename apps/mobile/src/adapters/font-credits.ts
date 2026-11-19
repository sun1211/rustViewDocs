// The bundled fonts as the settings sheet's About page lists them: one credit per family, built from the font pack's own manifest
// so the list can never drift from what ships (the build already checks every file against it).
import manifest from "@viewdocs/fonts/manifest.json";
import type { FontCredit } from "@viewdocs/ui-native";

/** The fields of a manifest row this list reads. */
interface ManifestFont {
  readonly family: string;
  readonly licence: string;
  readonly substitutes?: readonly string[];
}

/** One credit per family, in the order the manifest first names them, with how many styles of it are bundled. */
export function fontCredits(fonts: readonly ManifestFont[] = manifest.fonts): readonly FontCredit[] {
  // 1. Group the rows by family (a family has up to four styles, each its own row); the first row names the licence and substitutes
  const byFamily = new Map<string, { family: string; styles: number; licence: string; substitutes: readonly string[] }>();
  for (const font of fonts) {
    const known = byFamily.get(font.family);
    // 2. A later row of a known family only adds a style
    if (known) {
      known.styles += 1;
      continue;
    }
    byFamily.set(font.family, { family: font.family, styles: 1, licence: font.licence, substitutes: font.substitutes ?? [] });
  }
  return [...byFamily.values()];
}
