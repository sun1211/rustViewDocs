import { describe, expect, it } from "vitest";
import { zipSync, strToU8 } from "fflate";
import { DocumentService, MAX_PASSWORD_ATTEMPTS } from "../../src/services/document-service.js";
import { CancelledError, LimitError, TimeoutError, UnsupportedFormatError, WrongPasswordError } from "../../src/errors/index.js";
import { FakeDocumentEngine, FakeClock, MemoryFileSource, ScriptedViewInteraction, TEST_LIMITS, fakeWord, passwordProtected } from "../../src/testing/fakes.js";
import { connectStores } from "../../src/wiring/connect-stores.js";
import { createDocumentsStore } from "../../src/stores/documents-store.js";
import type { OpenLimits } from "../../src/domain/models.js";

// A minimal Word package for routing
const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const setup = (o: { engine?: FakeDocumentEngine; interaction?: ScriptedViewInteraction; limits?: OpenLimits; bytes?: Uint8Array; name?: string } = {}) => {
  const files = new MemoryFileSource();
  // One in-memory file, a fake engine and a scripted UI unless the test overrides them
  const file = files.add("f1", o.name ?? "a.docx", o.bytes ?? docx);
  const engine = o.engine ?? new FakeDocumentEngine();
  const interaction = o.interaction ?? new ScriptedViewInteraction();
  // Ids are sequential so tests can assert d1, d2, ...
  let n = 0;
  const svc = new DocumentService({ files, engine, interaction, clock: new FakeClock(), limits: o.limits ?? TEST_LIMITS, newId: () => `d${++n}` });
  return { files, file, engine, interaction, svc };
};

describe("DocumentService", () => {
  it("[F-CORE-15] opens, registers and mirrors metadata into the store", async () => {
    // Wire the service to a documents store so open/close are mirrored
    const { svc, file } = setup();
    const store = createDocumentsStore();
    connectStores({ documents: svc }, { documents: store });
    // Opening registers the document and makes it active
    const d = await svc.open(file);
    expect(d.kind).toBe("word");
    expect(store.getState().docs.map((x) => x.id)).toEqual(["d1"]);
    expect(store.getState().activeId).toBe("d1");
    // Closing removes it and clears the active id
    svc.close(d.id);
    expect(store.getState().docs).toHaveLength(0);
    expect(store.getState().activeId).toBeUndefined();
  });

  it("[F-CORE-03] refuses files over the hard limit before reading them", async () => {
    const { svc, file, files } = setup({ limits: { ...TEST_LIMITS, maxFileBytes: 10 } });
    await expect(svc.open(file)).rejects.toBeInstanceOf(LimitError);
    expect(files.reads).toEqual([]);
  });

  it("[F-CORE-03] asks before opening files over the soft limit and stops when declined", async () => {
    const interaction = new ScriptedViewInteraction({ confirmLarge: false });
    const { svc, file } = setup({ interaction, limits: { ...TEST_LIMITS, softFileBytes: 10 } });
    // Declining the large-file prompt cancels the open
    await expect(svc.open(file)).rejects.toBeInstanceOf(CancelledError);
    expect(interaction.largeFiles).toHaveLength(1);
  });

  it("[F-CORE-01] refuses unsupported and legacy-only formats before the engine is asked", async () => {
    const { svc, file, engine } = setup({ bytes: new TextEncoder().encode("nonsense"), name: "a.bin" });
    await expect(svc.open(file)).rejects.toBeInstanceOf(UnsupportedFormatError);
    expect(engine.requests).toHaveLength(0);
  });

  it("[F-WORD-22] password loop: asks, retries after a wrong password, never stores it", async () => {
    const interaction = new ScriptedViewInteraction({ passwords: ["bad", "pw"] });
    const engine = new FakeDocumentEngine(passwordProtected("pw"));
    const { svc, file } = setup({ engine, interaction });
    // The first password is wrong, the second opens; the retry flag tells the UI to say so
    const d = await svc.open(file);
    expect(d.kind).toBe("word");
    expect(interaction.passwordRequests.map((r) => r.retry)).toEqual([false, true]);
    // The registered document holds no password anywhere
    expect(JSON.stringify({ ...d, handle: undefined })).not.toContain("pw");
  });

  it("[F-WORD-22] gives up after the bounded number of attempts", async () => {
    const interaction = new ScriptedViewInteraction({ passwords: Array(10).fill("bad") });
    // Every attempt fails: the loop stops at the bound with a typed error
    const { svc, file } = setup({ engine: new FakeDocumentEngine(passwordProtected("pw")), interaction });
    await expect(svc.open(file)).rejects.toBeInstanceOf(WrongPasswordError);
    expect(interaction.passwordRequests).toHaveLength(MAX_PASSWORD_ATTEMPTS - 1);
  });

  it("[F-CORE-17] a cancelled password dialog cancels the open", async () => {
    const { svc, file } = setup({ engine: new FakeDocumentEngine(passwordProtected("pw")), interaction: new ScriptedViewInteraction({ passwords: [undefined] }) });
    await expect(svc.open(file)).rejects.toBeInstanceOf(CancelledError);
  });

  it("[F-CORE-17] engine opens past the deadline time out", async () => {
    const engine = new FakeDocumentEngine(() => new Promise(() => undefined));
    const { svc, file } = setup({ engine, limits: { ...TEST_LIMITS, maxOpenMillis: 5 } });
    await expect(svc.open(file)).rejects.toBeInstanceOf(TimeoutError);
  });

  it("[F-CORE-11] shows reader warnings once per document", async () => {
    const engine = new FakeDocumentEngine(() => ({ ...fakeWord(), warnings: [{ code: "image-skipped", count: 2 }], missingFonts: ["Calibri"] }));
    const interaction = new ScriptedViewInteraction();
    const { svc, file } = setup({ engine, interaction });
    // Warnings and missing fonts are shown together, once
    await svc.open(file);
    expect(interaction.warnings).toHaveLength(1);
    expect(interaction.warnings[0]!.missingFonts).toEqual(["Calibri"]);
  });

  it("[F-CORE-15] reload opens the new version before disposing the old handle", async () => {
    const { svc, file, engine } = setup();
    const d = await svc.open(file);
    // The reload is a new document; the old handle is disposed after the new one opened
    const d2 = await svc.reload(d.id);
    expect(d2.id).not.toBe(d.id);
    expect(engine.disposed).toBe(1);
    expect(svc.list().map((x) => x.id)).toEqual([d2.id]);
  });
});
