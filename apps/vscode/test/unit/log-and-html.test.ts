import { describe, expect, it } from "vitest";
import { Uri } from "vscode";
import { createHostLogging, formatEntry, guardContext, type LogChannelLike } from "../../src/host/workbench/log-channel.js";
import { buildContentSecurityPolicy, buildWebviewHtml, escapeAttribute, jsonForHtml } from "../../src/host/editor/webview-html.js";

/** An output channel that keeps every line with its level. */
function channel() {
  const lines: { level: string; text: string }[] = [];
  let shown = 0;
  // Each level writes its line to the same list, tagged with the level
  const at = (level: string) => (text: string): void => { lines.push({ level, text }); };
  const impl: LogChannelLike = { trace: at("trace"), debug: at("debug"), info: at("info"), warn: at("warn"), error: at("error"), show: () => { shown++; }, dispose: () => undefined };
  return { impl, lines, shown: () => shown };
}

describe("host logging", () => {
  it("[F-VSC-08] writes the worker's redacted entries and the host's own to the channel at their level, and 'Show Logs' reveals it", () => {
    // Scenario: one entry from the worker (already redacted by core), one from the host
    const c = channel();
    const logging = createHostLogging(c.impl, () => 5);
    logging.sink.write({ level: "warn", scope: "engine", message: "document opened", context: { kind: "word", bytes: 10 }, time: 1 });
    logging.log.info("editor opened", { step: "resolve", bytes: 4543 });
    // Expect: writes the worker's redacted entries
    expect(c.lines.map((l) => l.level)).toEqual(["warn", "info"]);
    expect(c.lines[0]?.text).toBe('[engine] document opened {"kind":"word","bytes":10}');
    expect(c.lines[1]?.text).toContain("[host] editor opened");
    logging.show();
    expect(c.shown()).toBe(1);
    expect(logging.recent()).toHaveLength(2);
  });

  it("[F-VSC-08] a host log call with a URI, a path, a URL or an object in its context is rejected by the guard, and the value never reaches the channel", () => {
    // Scenario: every way a file name or location could be logged by mistake
    const c = channel();
    const { log } = createHostLogging(c.impl);
    log.warn("opening", { step: Uri.file("/Users/someone/secret plans.docx") as unknown as string });
    log.warn("opening", { step: "/Users/someone/secret plans.docx" });
    log.warn("opening", { step: "file:///Users/someone/secret.docx" });
    log.warn("opening", { step: "https://example.com/private?token=abc" });
    log.warn("opening", { step: "someone@example.com" });
    const all = c.lines.map((l) => l.text).join("\n");
    for (const leaked of ["someone", "secret", "example.com", "token=abc"]) expect(all, leaked).not.toContain(leaked);
    // The refusal is reported by key name only, so the mistake can be found
    expect(all).toContain("log context refused");
    // Plain primitives pass
    expect(guardContext({ count: 2, step: "restart", ok: true })).toEqual({ context: { count: 2, step: "restart", ok: true }, rejected: [] });
    expect(guardContext({ step: { nested: 1 } }).rejected).toEqual(["step"]);
  });

  it("[F-VSC-08] messages are redacted and keys outside core's allow-list are dropped, so no file name or document text can be logged", () => {
    // Scenario: a message with a path in it, and a context with a field core does not allow
    const c = channel();
    const { log } = createHostLogging(c.impl);
    log.info("opened /Users/someone/report.docx now", { count: 1, docText: "confidential" } as never);
    const text = c.lines.map((l) => l.text).join("\n");
    // Expect: messages are redacted
    expect(text).toContain("<path>");
    expect(text).not.toContain("report");
    expect(text).not.toContain("confidential");
    expect(formatEntry({ level: "info", scope: "x", message: "m", context: {}, time: 0 })).toBe("[x] m");
  });
});

describe("webview html", () => {
  const input = { cspSource: "vscode-webview://abc", nonce: "n0nce", scriptUri: "vscode-webview://abc/dist/webview/main.js", styleUri: "vscode-webview://abc/dist/webview/main.css", initialState: { restarted: false, language: "en", pin: undefined, e2e: undefined } };

  it("[F-VSC-03] the policy forbids everything but the nonce'd script, the extension's styles and fonts, and bitmap images", () => {
    // Scenario: the exact policy string, directive by directive
    // Expect: the policy forbids everything but the nonce'd script
    expect(buildContentSecurityPolicy("vscode-webview://abc", "n0nce")).toBe(
      "default-src 'none'; script-src 'nonce-n0nce'; style-src vscode-webview://abc; img-src vscode-webview://abc data: blob:; media-src blob:; font-src vscode-webview://abc; connect-src 'none'; base-uri 'none'; form-action 'none'",
    );
    const html = buildWebviewHtml(input);
    expect(html).toContain('http-equiv="Content-Security-Policy"');
    expect(html).not.toContain("unsafe-inline");
    expect(html).not.toContain("unsafe-eval");
  });

  it("[F-VSC-03] the only executable script carries the nonce, the state is an inert JSON block, and no handler or inline style is written", () => {
    // Scenario: scan the generated page
    const html = buildWebviewHtml(input);
    const scripts = [...html.matchAll(/<script\b([^>]*)>/g)].map((m) => m[1] ?? "");
    expect(scripts).toHaveLength(2);
    // One is data (application/json), the other loads the bundle with the nonce
    expect(scripts.filter((s) => s.includes('type="application/json"'))).toHaveLength(1);
    expect(scripts.filter((s) => s.includes('nonce="n0nce"') && s.includes("main.js"))).toHaveLength(1);
    expect(html).not.toMatch(/\son[a-z]+\s*=/);
    expect(html).not.toMatch(/\sstyle\s*=/);
    expect(html).toContain('<link rel="stylesheet" href="vscode-webview://abc/dist/webview/main.css"');
  });

  it("[F-VSC-03] the state block escapes '<' so data can never close the block or open a tag, and attributes are escaped", () => {
    // Scenario: hostile values in the language and the state
    const hostile = buildWebviewHtml({ ...input, initialState: { ...input.initialState, language: '"><script>alert(1)</script>' } });
    expect(hostile).not.toContain("<script>alert(1)");
    expect(hostile).not.toContain('lang=""><script');
    expect(jsonForHtml({ a: "</script><img src=x>" })).not.toContain("<");
    expect(JSON.parse(jsonForHtml({ a: "</script>" }))).toEqual({ a: "</script>" });
    // The line and paragraph separators are escaped as well
    expect(jsonForHtml({ a: `x${String.fromCharCode(0x2028)}y` })).toContain("\\u2028");
    expect(escapeAttribute('a"b<c>&')).toBe("a&quot;b&lt;c&gt;&amp;");
  });
});
