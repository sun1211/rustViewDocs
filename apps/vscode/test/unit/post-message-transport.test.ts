import { describe, expect, it } from "vitest";
import { createInProcessPair, createRemoteViewer, serveViewer, type Transport } from "@viewdocs/protocol";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { createPostMessageTransport, isControl, isFrame, isFromWebview, restoreUndefinedArguments, type PostMessageEndpoint } from "../../src/shared/post-message-transport.js";

/** Two endpoints wired to each other: what one posts, the other's listeners receive (in a later microtask, like a real channel). */
function connectedEndpoints(): readonly [PostMessageEndpoint, PostMessageEndpoint] {
  const listeners: [Set<(m: unknown) => void>, Set<(m: unknown) => void>] = [new Set(), new Set()];
  const side = (self: 0 | 1): PostMessageEndpoint => ({
    post: (message) => {
      // The message is cloned (a real channel serialises it) and delivered after the sender returns
      // A real channel serialises what it carries: a clone catches anything that could not travel
      const copy = structuredClone(message);
      queueMicrotask(() => { for (const l of [...listeners[self === 0 ? 1 : 0]]) l(copy); });
    },
    listen: (handler) => { listeners[self].add(handler); return () => { listeners[self].delete(handler); }; },
  });
  return [side(0), side(1)];
}

describe("post-message transport", () => {
  it("[F-VSC-01] guards tell protocol frames, control messages and foreign messages apart", () => {
    // Scenario: every envelope the channel can carry; a frame never has `control`, a control message never has `t`
    expect(isFrame({ t: "req", id: 1, method: "snapshot", args: [] })).toBe(true);
    expect(isFrame({ t: "cancel", id: 1 })).toBe(true);
    expect(isFrame({ t: "res", id: 1, ok: true, value: 1 })).toBe(true);
    expect(isFrame({ t: "evt", name: "snapshot", data: {} })).toBe(true);
    // Foreign values: no tag, an unknown tag, a control message, null, a string, an array
    for (const foreign of [{}, { t: "other" }, { t: 1 }, { control: "ready" }, { t: "req", control: "ready" }, undefined, "req", ["req"], 42]) expect(isFrame(foreign)).toBe(false);
    expect(isControl({ control: "ready" })).toBe(true);
    expect(isControl({ control: "command", command: "zoom-in" })).toBe(true);
    for (const foreign of [{}, { control: "nope" }, { control: "ready", t: "req" }, { t: "req" }, undefined, "ready"]) expect(isControl(foreign)).toBe(false);
  });

  it("[F-VSC-01] a message from the webview is accepted only with the fields its control needs", () => {
    // Scenario: the page is untrusted data; `fullscreen` needs a boolean, `opening` a boolean, `kind` a string or nothing
    expect(isFromWebview({ control: "ready" })).toBe(true);
    expect(isFromWebview({ control: "fullscreen", on: true })).toBe(true);
    expect(isFromWebview({ control: "fullscreen", on: "yes" })).toBe(false);
    expect(isFromWebview({ control: "opening", opening: false })).toBe(true);
    expect(isFromWebview({ control: "opening" })).toBe(false);
    expect(isFromWebview({ control: "kind", kind: "word" })).toBe(true);
    expect(isFromWebview({ control: "kind" })).toBe(true);
    expect(isFromWebview({ control: "kind", kind: 7 })).toBe(false);
    // A message meant for the webview is not one the webview may send
    expect(isFromWebview({ control: "command", command: "zoom-in" })).toBe(false);
    expect(isFromWebview({ control: "engine", status: "stopped" })).toBe(false);
  });

  it("[F-VSC-01] a protocol client and server talk over two connected endpoints, and foreign messages are ignored", async () => {
    // Scenario: serveViewer on one end, createRemoteViewer on the other, a stray control message in between
    const [a, b] = connectedEndpoints();
    const snapshot = { revision: 7, documents: [] } as unknown as ViewerSnapshot;
    const served: Partial<ViewerApi> = { snapshot: async () => snapshot, onChange: () => () => undefined };
    serveViewer(served as ViewerApi, createPostMessageTransport(a));
    const remote = createRemoteViewer(createPostMessageTransport(b));
    // A control message and a stranger reach the server's endpoint: neither is a frame, neither is answered or crashes it
    b.post({ control: "ready" });
    b.post({ hello: "world" });
    expect((await remote.snapshot()).revision).toBe(7);
  });

  it("[F-VSC-01] close drops later sends and stops listening", async () => {
    // Scenario: after close nothing goes out and nothing comes in
    const [a, b] = connectedEndpoints();
    const sent: unknown[] = [];
    b.listen((m) => sent.push(m));
    const transport: Transport = createPostMessageTransport(a);
    const received: unknown[] = [];
    transport.onMessage((f) => received.push(f));
    transport.send({ t: "cancel", id: 1 });
    await Promise.resolve();
    expect(sent).toHaveLength(1);
    transport.close();
    transport.send({ t: "cancel", id: 2 });
    b.post({ t: "cancel", id: 3 });
    await Promise.resolve();
    // The second send was dropped; the incoming frame found no listener
    expect(sent).toHaveLength(1);
    expect(received).toHaveLength(0);
    // The in-process pair of the protocol itself still works (sanity for the helper used elsewhere)
    expect(createInProcessPair()).toHaveLength(2);
  });

  it("[F-VSC-01] a request that went through VS Code's JSON message passing gets its undefined arguments back, and nothing else changes", () => {
    // Scenario: answerDialog(id, undefined) is how Cancel is spelled; JSON turns the undefined into null
    const sent = { t: "req", id: 4, method: "answerDialog", args: ["dlg-1", undefined] };
    const arrived = JSON.parse(JSON.stringify(sent)) as typeof sent;
    // (a real `null`, produced the way VS Code produces it: parsed from JSON)
    const jsonNull: unknown = JSON.parse("null");
    expect(arrived.args).toEqual(["dlg-1", jsonNull]);
    const restored = restoreUndefinedArguments(arrived) as typeof sent;
    // The null is undefined again, in place; the other fields are as they were
    expect(restored.args).toEqual(["dlg-1", undefined]);
    expect(restored.args).toHaveLength(2);
    expect(restored).toMatchObject({ t: "req", id: 4, method: "answerDialog" });
    // Frames without a null, other frame kinds, and foreign values come back as the same object
    const plain = { t: "req", id: 5, method: "close", args: ["d1"] };
    expect(restoreUndefinedArguments(plain)).toBe(plain);
    const response = { t: "res", id: 4, ok: true, value: jsonNull };
    expect(restoreUndefinedArguments(response)).toBe(response);
    expect(restoreUndefinedArguments("x")).toBe("x");
    // Typed arrays and objects inside the arguments are left alone
    const bytes = new Uint8Array([1]);
    expect((restoreUndefinedArguments({ t: "req", id: 1, method: "m", args: [bytes, { a: 1 }, jsonNull] }) as { args: unknown[] }).args).toEqual([bytes, { a: 1 }, undefined]);
  });
});
