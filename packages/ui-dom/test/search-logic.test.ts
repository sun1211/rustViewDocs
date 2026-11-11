import { describe, expect, it } from "vitest";
import type { RecentFile, SearchHit } from "@viewdocs/core/domain";
import type { ViewerDocument } from "@viewdocs/core/services";
import { hasMessage, t } from "../src/i18n.js";
import { commandForKey, type KeyContext, type KeyPress } from "../src/logic/keys.js";
import {
  buildSections, commandEntries, commandIds, filterRecents, findQueryFor, flattenSections, hitRow, locationLabel, moveActive, pendingFindFor, statusLines, textParts, type CommandContext,
} from "../src/logic/palette.js";

/** A minimal open document. */
function doc(id: string, name: string, kind: ViewerDocument["kind"] = "word"): ViewerDocument {
  return { id, name, sizeBytes: 100, kind, info: { kind, sourceFormat: "docx", encrypted: false }, warnings: [], missingFonts: [], changedOnDisk: false, count: 3, revision: 0 };
}

/** A content hit with the given place and one marked word. */
function hit(over: Partial<SearchHit> = {}): SearchHit {
  // Defaults describe a lease passage on page 2 with the word "invoice" marked
  return {
    id: "d1#0", docId: "d1", docName: "Lease.docx", docKind: "word", location: { kind: "page", index: 1 }, part: "body", title: undefined, score: 0.03, ranks: { lexical: 1 }, matchedBy: ["lexical"],
    snippet: { text: "Late invoice fee applies", marks: [{ start: 5, end: 12 }], cutBefore: false, cutAfter: false }, ...over,
  };
}

const ctx = (over: Partial<CommandContext> = {}): CommandContext => ({ kind: "word", documentCount: 1, capabilities: undefined, canFullscreen: true, ...over });
const ids = (c: CommandContext): string[] => commandEntries(c).map((e) => e.value.specId);
const key = (k: string, mods: Partial<KeyPress> = {}): KeyPress => ({ key: k, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...mods });
const keyCtx = (o: Partial<KeyContext> = {}): KeyContext => ({ kind: "word", searchOpen: false, typing: false, modal: false, ...o });

describe("command palette logic", () => {
  it("[F-SEARCH-17] offers only the commands that apply: with no document, per kind, per tab count and per platform", () => {
    // Nothing open: opening, the shortcut reference and the themes
    expect(ids(ctx({ kind: undefined, documentCount: 0 }))).toEqual(["open", "shortcuts", "theme-light", "theme-dark", "theme-system"]);
    // A Word document: find, go to, zoom and fit, but no slide commands and no tab switching with one tab
    const word = ids(ctx());
    expect(word).toEqual(expect.arrayContaining(["search", "search-all", "goto", "zoom-in", "fit-width", "fit-page", "properties", "fullscreen"]));
    expect(word).not.toEqual(expect.arrayContaining(["present"]));
    expect(word).not.toContain("next-tab");
    // Slides add the show, notes and the grid; sheets have no fit modes
    expect(ids(ctx({ kind: "slides" }))).toEqual(expect.arrayContaining(["present", "toggle-notes", "toggle-grid"]));
    expect(ids(ctx({ kind: "sheet" }))).not.toContain("fit-width");
    // Several tabs add tab switching; no full screen where the window cannot have it
    expect(ids(ctx({ documentCount: 3 }))).toEqual(expect.arrayContaining(["next-tab", "previous-tab"]));
    expect(ids(ctx({ canFullscreen: false }))).not.toContain("fullscreen");
    // The slide show is offered only where the platform has it
    // Scenario: a platform without the slide show does not offer it
    const none = { "slides.show": "none" } as unknown as CommandContext["capabilities"];
    expect(ids(ctx({ kind: "slides", capabilities: none }))).not.toContain("present");
  });

  it("[F-SEARCH-17] gives every command a unique id, a title and keywords in the catalog", () => {
    // Scenario: the catalog has a title and a keyword line for every command id
    const all = commandIds();
    expect(new Set(all).size).toBe(all.length);
    for (const id of all) {
      expect(hasMessage(`ui.command.${id}`), id).toBe(true);
      expect(hasMessage(`ui.command.${id}-keywords`), id).toBe(true);
    }
    // Every dynamic key of the palette exists, in particular the signal badges and the location labels
    for (const k of ["ui.palette.signal-exact", "ui.palette.signal-lexical", "ui.palette.signal-approximate", "ui.palette.slide-notes", "ui.palette.slide-comment", "ui.palette.page", "ui.palette.cell"]) expect(hasMessage(k), k).toBe(true);
  });

  const docs = [doc("d1", "Lease.docx"), doc("d2", "Budget.xlsx", "sheet")];
  const recents: RecentFile[] = [
    { name: "Old lease.docx", sourceId: "r1", kind: "word", openedAt: 3 },
    { name: "Roadmap.pptx", sourceId: "r2", kind: "slides", openedAt: 2 },
  ];
  const input = { mode: "all" as const, query: "", documents: docs, activeId: "d2", recents, commands: ctx({ documentCount: 2 }), hits: [] as SearchHit[] };

  it("[F-SEARCH-17] shows a short default list before anything is typed: useful commands, the shown document first, recent files", () => {
    const sections = buildSections(input);
    expect(sections.map((s) => s.group)).toEqual(["commands", "documents", "recent"]);
    // The default commands are a short fixed set, not all of them
    const commands = sections[0]?.rows.map((r) => r.title) ?? [];
    expect(commands).toContain(t("ui.command.open"));
    expect(commands.length).toBeLessThanOrEqual(5);
    // The shown document is listed first
    expect(sections[1]?.rows.map((r) => r.title)).toEqual(["Budget.xlsx", "Lease.docx"]);
    expect(sections[2]?.rows.map((r) => r.title)).toEqual(["Old lease.docx", "Roadmap.pptx"]);
    // Rows carry what the component needs: an icon, a shortcut for commands, an action
    expect(sections[0]?.rows[0]).toMatchObject({ group: "commands", action: { kind: "command", command: "open" }, shortcut: "Ctrl/⌘ O" });
    expect(sections[1]?.rows[0]).toMatchObject({ icon: "sheet", action: { kind: "activate", docId: "d2" } });
  });

  it("[F-SEARCH-17] ranks every list with the search engine: typos, word starts and titles, per group", () => {
    // "leas" (the word being typed) finds the open lease and the recent "Old lease"; no command matches it
    const typed = buildSections({ ...input, query: "leas" });
    expect(typed.map((s) => s.group)).toEqual(["documents", "recent"]);
    expect(typed[0]?.rows[0]).toMatchObject({ title: "Lease.docx", titleMarks: [{ start: 0, end: 5 }] });
    // A typo of a command word
    const zoom = buildSections({ ...input, query: "zoon" });
    expect(zoom[0]?.rows.map((r) => r.action)).toEqual(expect.arrayContaining([{ kind: "command", command: "zoom-in" }]));
    // Nothing matches: no sections at all
    expect(buildSections({ ...input, query: "qqqqq" })).toEqual([]);
  });

  it("[F-SEARCH-17] adds content hits after the other groups, and shows only hits in the content palette", () => {
    const hits = [hit(), hit({ id: "d2#4", docId: "d2", docName: "Budget.xlsx", docKind: "sheet", location: { kind: "cell", sheet: 0, row: 6, col: 1 }, title: "Totals" })];
    const all = buildSections({ ...input, query: "invoice", hits });
    expect(all.at(-1)?.group).toBe("content");
    expect(all.at(-1)?.rows.map((r) => r.detail)).toEqual(["Page 2", "Totals, B7"]);
    // Before anything is typed the hits of an older query are not shown
    expect(buildSections({ ...input, query: "", hits }).map((s) => s.group)).not.toContain("content");
    // The content palette is hits only
    const content = buildSections({ ...input, mode: "content", query: "invoice", hits });
    expect(content.map((s) => s.group)).toEqual(["content"]);
    expect(buildSections({ ...input, mode: "content", query: "", hits: [] })).toEqual([]);
    // Arrow keys walk all rows as one list
    expect(flattenSections(all).length).toBe(all.reduce((n, s) => n + s.rows.length, 0));
  });

  it("[F-SEARCH-17] says where a hit is, in words, and what choosing it asks for", () => {
    expect(locationLabel(hit())).toBe("Page 2");
    expect(locationLabel(hit({ docKind: "slides", location: { kind: "slide", index: 4 } }))).toBe("Slide 5");
    expect(locationLabel(hit({ docKind: "slides", location: { kind: "slide", index: 4 }, part: "notes" }))).toBe("Slide 5, notes");
    expect(locationLabel(hit({ docKind: "slides", location: { kind: "slide", index: 0 }, part: "comment" }))).toBe("Slide 1, comment");
    // The sheet name is document content: it is a parameter, so even a name that looks like a key is shown as text
    expect(locationLabel(hit({ docKind: "sheet", location: { kind: "cell", sheet: 0, row: 2, col: 27 }, title: "ui.palette.page" }))).toBe("ui.palette.page, AB3");
    // Choosing a hit opens the find bar on the first matched word, at the hit's place
    expect(findQueryFor(hit())).toBe("invoice");
    expect(pendingFindFor(hit())).toEqual({ query: "invoice", location: { kind: "page", index: 1 } });
    expect(findQueryFor(hit({ snippet: { text: "no marks", marks: [], cutBefore: false, cutAfter: false } }))).toBe("");
    expect(hitRow(hit())).toMatchObject({ group: "content", icon: "file", title: "Lease.docx", signals: ["lexical"], action: { kind: "hit" } });
  });

  it("[F-SEARCH-17] cuts text into marked and plain pieces without ever producing markup, and moves the highlight with wrap-around", () => {
    expect(textParts("Late invoice fee", [{ start: 5, end: 12 }])).toEqual([{ text: "Late ", marked: false }, { text: "invoice", marked: true }, { text: " fee", marked: false }]);
    // Bad ranges (out of order, past the end) are clamped, never thrown on
    expect(textParts("abc", [{ start: 2, end: 99 }, { start: 0, end: 1 }]).map((p) => p.text).join("")).toBe("abc");
    expect(textParts("<b>x</b>", [])).toEqual([{ text: "<b>x</b>", marked: false }]);
    expect(textParts("", [])).toEqual([]);
    // Down from the last row wraps to the first; up from the first wraps to the last; an empty list stays at 0
    expect(moveActive(2, 1, 3)).toBe(0);
    expect(moveActive(0, -1, 3)).toBe(2);
    expect(moveActive(1, 1, 3)).toBe(2);
    expect(moveActive(5, 1, 0)).toBe(0);
  });

  it("[F-SEARCH-17] lists the notes under the palette: a failure, progress, limits, a cut query and parts not understood", () => {
    // Scenario: each note on its own, then several together
    const base = { pending: 0, failed: false, truncatedQuery: false, ignored: [] as string[], coverage: [] };
    // Nothing to report gives no lines; one pending document is singular, three are plural
    expect(statusLines(base)).toEqual([]);
    expect(statusLines({ ...base, pending: 1 })).toEqual(["Reading 1 document…"]);
    expect(statusLines({ ...base, pending: 3 })).toEqual(["Reading 3 documents…"]);
    expect(statusLines({ ...base, failed: true, truncatedQuery: true, ignored: ["kind:nope"] })).toEqual([t("ui.palette.failed"), t("ui.palette.truncated-query"), "Not understood: kind:nope"]);
    const cut = [{ docId: "d1", name: "a.docx", state: "ready" as const, done: 3, total: 3, chunks: 2, truncated: true }];
    expect(statusLines({ ...base, coverage: cut })).toEqual([t("ui.palette.partial")]);
  });

  it("[F-SEARCH-17] filters the recent files with the same engine and keeps two files of one name apart", () => {
    // Scenario: three recent files, two of them with the same name
    const list: RecentFile[] = [
      { name: "Budget 2026.xlsx", sourceId: "a", kind: "sheet", openedAt: 3 },
      { name: "Lease.docx", sourceId: "b", kind: "word", openedAt: 2 },
      { name: "Lease.docx", sourceId: "c", kind: "word", openedAt: 1 },
    ];
    // A blank query is the list itself; ranking keys on the source id, so same-named files stay apart
    expect(filterRecents(list, "")).toBe(list);
    expect(filterRecents(list, "budgt").map((r) => r.sourceId)).toEqual(["a"]);
    expect(filterRecents(list, "lease").map((r) => r.sourceId)).toEqual(["b", "c"]);
    expect(filterRecents(list, "zzzz")).toEqual([]);
  });
});

describe("search keys", () => {
  it("[F-SEARCH-18] Ctrl/Cmd+K is the palette, Ctrl/Cmd+Shift+F searches all documents, plain Ctrl/Cmd+F still finds in this one", () => {
    for (const mod of [{ ctrlKey: true }, { metaKey: true }]) {
      expect(commandForKey(key("k", mod), keyCtx())).toBe("palette");
      expect(commandForKey(key("K", { ...mod, shiftKey: true }), keyCtx())).toBe("palette");
      expect(commandForKey(key("f", mod), keyCtx())).toBe("search");
      expect(commandForKey(key("F", { ...mod, shiftKey: true }), keyCtx())).toBe("search-all");
    }
    // They work from a text field and with no document, like the other Ctrl/Cmd keys
    expect(commandForKey(key("k", { ctrlKey: true }), keyCtx({ typing: true, kind: undefined }))).toBe("palette");
    // A modal owns the keyboard: only Escape gets through (the palette handles its own keys)
    expect(commandForKey(key("k", { ctrlKey: true }), keyCtx({ modal: true }))).toBeUndefined();
    // A plain k is not a command
    expect(commandForKey(key("k"), keyCtx())).toBeUndefined();
  });
});
