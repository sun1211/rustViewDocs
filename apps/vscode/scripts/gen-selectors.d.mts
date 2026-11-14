// Types of scripts/gen-selectors.mjs for the tests that import it.

/** The shape of the manifest parts the generator touches. */
export interface GeneratedManifest {
  contributes: {
    customEditors: { viewType: string; priority: string; selector: { filenamePattern: string }[] }[];
    menus: Record<string, { command: string; when?: string; group?: string }[]>;
  };
}

/** Text-like formats: ViewDocs is an option for them. */
export const TEXT_EXTENSIONS: readonly string[];
/** Every extension the viewer opens. */
export function openableExtensions(): readonly string[];
/** The openable binary formats. */
export function binaryExtensions(): readonly string[];
/** A `when` clause matching a file by extension. */
export function extensionClause(extensions: readonly string[]): string;
/** Applies the generated parts to a parsed manifest. */
export function applyGenerated<T extends GeneratedManifest>(manifest: T): T;
