import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { SUPPORTED_FORMATS } from "@viewdocs/core/formats";
import { CONTEXT_KEYS, HOST_COMMANDS, PREFIX, SESSION_COMMANDS, SETTINGS, VIEW_TYPES, commandId } from "../../src/shared/ids.js";
import { ENGINE_DEFAULTS } from "../../src/host/workbench/configuration.js";
import { TEXT_FORMAT_EXTENSIONS } from "../../src/host/workbench/commands.js";
import { TEXT_EXTENSIONS, applyGenerated, binaryExtensions, extensionClause, openableExtensions } from "../../scripts/gen-selectors.mjs";

const root = join(import.meta.dirname, "../..");
const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8")) as {
  name: string; displayName: string; publisher: string; main: string; icon: string; extensionKind: string[]; engines: { vscode: string };
  capabilities: { untrustedWorkspaces: { supported: boolean }; virtualWorkspaces: boolean }; activationEvents?: unknown;
  contributes: {
    customEditors: { viewType: string; priority: string; selector: { filenamePattern: string }[] }[];
    commands: { command: string; title: string; category: string }[];
    menus: Record<string, { command: string; when?: string; group?: string }[]>;
    keybindings: { command: string; key: string; mac?: string; when?: string }[];
    configuration: { properties: Record<string, { default: unknown; minimum?: number; maximum?: number; enum?: string[] }> };
  };
};
const nls = JSON.parse(readFileSync(join(root, "package.nls.json"), "utf8")) as Record<string, string>;
const declared = new Set(manifest.contributes.commands.map((c) => c.command));

describe("manifest: file types", () => {
  it("[F-VSC-13] the file types of the two editors are exactly the formats core opens, and the generator has nothing to change", () => {
    // Scenario: compare the manifest with core's table, then run the generator on a copy
    const patterns = manifest.contributes.customEditors.flatMap((e) => e.selector.map((s) => s.filenamePattern.replace(/^\*\./, "")));
    const openable = SUPPORTED_FORMATS.filter((f) => f.openable).map((f) => f.ext);
    expect([...patterns].sort()).toEqual([...openable].sort());
    // Formats core refuses (.ppt, .odp) are not registered, so VS Code keeps its own handling for them
    for (const refused of SUPPORTED_FORMATS.filter((f) => !f.openable)) expect(patterns).not.toContain(refused.ext);
    // No extension is claimed by both editors
    expect(new Set(patterns).size).toBe(patterns.length);
    // Running the generator over the manifest changes nothing: it was run after the last format change
    expect(applyGenerated(structuredClone(manifest))).toEqual(manifest);
    expect(openableExtensions().length).toBe(openable.length);
  });

  it("[F-VSC-12] binary formats are the default editor and text formats an option, with the text list the same in the host and the generator", () => {
    // Scenario: priorities and the two lists of text-like extensions
    const byType = (viewType: string) => manifest.contributes.customEditors.find((e) => e.viewType === viewType);
    expect(byType(VIEW_TYPES.document)?.priority).toBe("default");
    expect(byType(VIEW_TYPES.preview)?.priority).toBe("option");
    const defaults = byType(VIEW_TYPES.document)?.selector.map((s) => s.filenamePattern.slice(2)) ?? [];
    const options = byType(VIEW_TYPES.preview)?.selector.map((s) => s.filenamePattern.slice(2)) ?? [];
    expect(defaults.sort()).toEqual([...binaryExtensions()].sort());
    expect(options.sort()).toEqual([...TEXT_EXTENSIONS].sort());
    for (const text of ["txt", "md", "html", "csv", "rtf", "vectorcraft", "figcraft"]) expect(options).toContain(text);
    for (const binary of ["docx", "xlsx", "pptx", "pdf", "fig"]) expect(defaults).toContain(binary);
    expect([...TEXT_FORMAT_EXTENSIONS].sort()).toEqual([...TEXT_EXTENSIONS].sort());
    // VS Code activates the extension from `customEditors` and `commands` by itself
    expect(manifest.activationEvents).toBeUndefined();
  });
});

describe("manifest: commands, menus and keys", () => {
  it("[F-VSC-15] declares every command the host registers, with a title and the shared category, and nothing else", () => {
    // Scenario: ids.ts is the source of truth; the manifest must list exactly its commands
    const expected = [...SESSION_COMMANDS, ...HOST_COMMANDS].map(commandId).sort();
    // Expect: declares every command the host registers
    expect([...declared].sort()).toEqual(expected);
    for (const command of manifest.contributes.commands) {
      expect(command.command.startsWith(`${PREFIX}.`)).toBe(true);
      expect(command.category).toBe("%category%");
      expect(nls[command.title.replace(/%/g, "")], command.command).toBeTruthy();
    }
  });

  it("[F-VSC-15] session commands are hidden in the palette outside a ViewDocs editor, and the slide show only for slides", () => {
    // Scenario: the palette entries' `when` clauses
    const palette = manifest.contributes.menus.commandPalette ?? [];
    for (const name of SESSION_COMMANDS) {
      const entry = palette.find((e) => e.command === commandId(name));
      // The built-in key `activeCustomEditorId` follows the front editor whatever has the focus (our own `docViewer.active` follows focus too closely for a palette)
      expect(entry?.when, name).toContain("activeCustomEditorId =~ /^docViewer\\./");
    }
    expect(palette.find((e) => e.command === commandId("startSlideShow"))?.when).toContain("docViewer.kind == 'slides'");
    // The explorer command is for menus only, and Restart Engine is offered when the engine stopped
    expect(palette.find((e) => e.command === commandId("openInViewer"))?.when).toBe("false");
    expect(palette.find((e) => e.command === commandId("restartEngine"))?.when).toContain(CONTEXT_KEYS.engineStopped);
  });

  it("[F-VSC-17] every menu entry and keybinding names a declared command, and `when` clauses use only known context keys", () => {
    // Scenario: walk every menu and every keybinding
    const contextKeys = new Set<string>(Object.values(CONTEXT_KEYS));
    const clauses: string[] = [];
    for (const [menu, items] of Object.entries(manifest.contributes.menus)) {
      for (const item of items) {
        expect(declared.has(item.command), `${menu}: ${item.command}`).toBe(true);
        if (item.when) clauses.push(item.when);
      }
    }
    for (const binding of manifest.contributes.keybindings) {
      expect(declared.has(binding.command), binding.command).toBe(true);
      if (binding.when) clauses.push(binding.when);
    }
    // Any `docViewer.` key in a clause is one the host sets (kind comparisons carry a value, so only the key is compared)
    for (const clause of clauses) for (const match of clause.matchAll(/docViewer\.[A-Za-z]+/g)) expect(contextKeys.has(match[0]) || declared.has(match[0]) || Object.values(VIEW_TYPES).includes(match[0] as never), match[0]).toBe(true);
    // The explorer entries list the formats core opens, and the editor-title entries only show in a ViewDocs editor
    const explorer = manifest.contributes.menus["explorer/context"] ?? [];
    expect(explorer.find((e) => e.command === commandId("openInViewer"))?.when).toBe(extensionClause(openableExtensions()));
    for (const item of manifest.contributes.menus["editor/title"] ?? []) expect(item.when).toContain("activeCustomEditorId");
  });

  it("[F-VSC-16] the keys VS Code takes first are bound to the viewer's commands while a ViewDocs editor is active (the webview claims them when it has focus)", () => {
    // Scenario: the shortcuts of the design system that VS Code also binds by default
    const keys = new Map(manifest.contributes.keybindings.map((k) => [k.command, k]));
    const expectations: [string, string][] = [["find", "ctrl+f"], ["goToPage", "ctrl+g"], ["palette", "ctrl+k"], ["zoomIn", "ctrl+="], ["zoomOut", "ctrl+-"], ["zoomReset", "ctrl+0"], ["fitWidth", "ctrl+1"], ["fitPage", "ctrl+2"], ["toggleSidebar", "f4"], ["searchOpenDocuments", "ctrl+shift+f"], ["startSlideShow", "f5"]];
    for (const [name, key] of expectations) expect(keys.get(commandId(name as never))?.key, name).toBe(key);
    // macOS uses Cmd where the design system says Ctrl/⌘, except Go to Page (Ctrl+G on every platform in VS Code)
    expect(keys.get(commandId("find"))?.mac).toBe("cmd+f");
    expect(keys.get(commandId("palette"))?.mac).toBe("cmd+k");
    for (const binding of manifest.contributes.keybindings) expect(binding.when).toContain("activeCustomEditorId");
    expect(keys.get(commandId("startSlideShow"))?.when).toContain("docViewer.kind == 'slides'");
  });
});

describe("manifest: settings, identity and packaging", () => {
  it("[F-VSC-19] declares the four settings with the defaults and bounds the host uses", () => {
    // Scenario: the configuration section against configuration.ts
    const props = manifest.contributes.configuration.properties;
    // Expect: declares the four settings with the defaults
    expect(Object.keys(props).sort()).toEqual(Object.values(SETTINGS).map((s) => `${PREFIX}.${s}`).sort());
    expect(props[`${PREFIX}.${SETTINGS.theme}`]?.default).toBe("followVSCode");
    expect(props[`${PREFIX}.${SETTINGS.theme}`]?.enum).toEqual(["followVSCode", "light", "dark"]);
    for (const [key, spec] of [[SETTINGS.memoryLimitMb, ENGINE_DEFAULTS.memoryLimitMb], [SETTINGS.idleStopSeconds, ENGINE_DEFAULTS.idleStopSeconds], [SETTINGS.hangTimeoutSeconds, ENGINE_DEFAULTS.hangTimeoutSeconds]] as const) {
      const declaredSetting = props[`${PREFIX}.${key}`];
      expect(declaredSetting?.default, key).toBe(spec.value);
      expect(declaredSetting?.minimum, key).toBe(spec.min);
      expect(declaredSetting?.maximum, key).toBe(spec.max);
    }
  });

  it("[F-VSC-24] declares support for untrusted and virtual workspaces, and prefers the local UI side (plan D7, D12)", () => {
    // Scenario: the manifest fields that decide where the extension runs and what it may do
    expect(manifest.capabilities.untrustedWorkspaces.supported).toBe(true);
    expect(manifest.capabilities.virtualWorkspaces).toBe(true);
    expect(manifest.extensionKind).toEqual(["ui", "workspace"]);
  });

  it("the extension is named Doc View with the id DocView under the publisher DocViewer, uses the icon of the design folder, and loads the host bundle", () => {
    // Scenario: identity fields, the PNG icon, and the files the manifest points at
    expect(manifest.name).toBe("DocView");
    // The Marketplace refuses a VSIX whose publisher is not the publisher id it is published under; ours is DocViewer
    expect(manifest.publisher).toBe("DocViewer");
    expect(nls["extension.displayName"]).toBe("Doc View");
    expect(manifest.displayName).toBe("%extension.displayName%");
    expect(manifest.main).toBe("./dist/host/extension.cjs");
    expect(manifest.engines.vscode).toBe("^1.101.0");
    const icon = readFileSync(join(root, manifest.icon));
    // A PNG signature, at least 128 px wide (the Marketplace refuses anything smaller or an SVG)
    expect([...icon.subarray(0, 8)]).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    expect(icon.readUInt32BE(16)).toBeGreaterThanOrEqual(128);
    // The icon is the design folder's own artwork, kept next to it as an SVG
    expect(readFileSync(join(root, "media/icon.svg"), "utf8")).toBe(readFileSync(join(root, "../../docs/design/icon.svg"), "utf8"));
  });

  it("every %key% in the manifest exists in package.nls.json, and every nls string is used", () => {
    // Scenario: localisation of the manifest (plan VS5-05)
    const text = readFileSync(join(root, "package.json"), "utf8");
    const used = new Set([...text.matchAll(/"%([^%"]+)%"/g)].map((m) => m[1] ?? ""));
    for (const key of used) expect(Object.prototype.hasOwnProperty.call(nls, key), key).toBe(true);
    for (const key of Object.keys(nls)) expect(used.has(key), `unused: ${key}`).toBe(true);
    expect(used.size).toBeGreaterThan(30);
  });

  it("the package ignore file ships only the bundles, the fonts with their licences, the media and the docs, and no sources, tests or maps", () => {
    // Scenario: .vscodeignore (plan VS5-06 step 1)
    const ignore = readFileSync(join(root, ".vscodeignore"), "utf8").split("\n").filter((l) => l && !l.startsWith("#"));
    expect(ignore[0]).toBe("**");
    const kept = ignore.filter((l) => l.startsWith("!")).map((l) => l.slice(1));
    for (const needed of ["dist/host/extension.cjs", "dist/engine/worker.cjs", "dist/webview/main.js", "dist/webview/main.css", "dist/fonts/licenses/**", "dist/fonts/ATTRIBUTION.md", "media/icon.png", "package.json", "package.nls.json", "README.md", "CHANGELOG.md", "LICENSE"]) expect(kept, needed).toContain(needed);
    for (const kept1 of kept) { expect(kept1.includes("src/") || kept1.includes("test/") || kept1.endsWith(".map")).toBe(false); }
    for (const file of ["README.md", "CHANGELOG.md", "LICENSE", "package.nls.json"]) expect(existsSync(join(root, file)), file).toBe(true);
  });
});
