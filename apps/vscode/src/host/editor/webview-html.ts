// The HTML of a ViewDocs webview and its content security policy (plan VS2-02). Pure: no `vscode`, so the policy is unit-testable.
// Nothing is fetched, nothing inline runs without the nonce, and the page's own data is an inert JSON block with `<` escaped.
import type { InitialState } from "../../shared/messages.js";

/** Inputs of the page. */
export interface WebviewHtmlInput {
  /** `webview.cspSource`: the origin the webview's resources are served from. */
  readonly cspSource: string;
  /** A fresh random value for this page's script. */
  readonly nonce: string;
  /** `asWebviewUri` of `dist/webview/main.js`. */
  readonly scriptUri: string;
  /** `asWebviewUri` of `dist/webview/main.css`. */
  readonly styleUri: string;
  readonly initialState: InitialState;
}

/** The content security policy: scripts only with the nonce, styles and fonts from the extension, images as bitmaps and blobs, no network. */
export function buildContentSecurityPolicy(cspSource: string, nonce: string): string {
  // Each directive is as strict as the desktop renderer's (desktop convention rule 1), with the webview's origin where the desktop has 'self'
  return [
    "default-src 'none'",
    // Scripts run only with this page's nonce, so no inline handler or injected script can run
    `script-src 'nonce-${nonce}'`,
    `style-src ${cspSource}`,
    `img-src ${cspSource} data: blob:`,
    "media-src blob:",
    `font-src ${cspSource}`,
    "connect-src 'none'",
    "base-uri 'none'",
    "form-action 'none'",
  ].join("; ");
}

/** Escapes a value for an HTML attribute (double-quoted). */
export function escapeAttribute(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** JSON for an inert `<script type="application/json">` block: `<` is escaped so the data can never close the block or start a tag. */
export function jsonForHtml(value: unknown): string {
  // `\u003c` is valid JSON for `<`; the line and paragraph separators (U+2028, U+2029) are escaped too (they end a line in older script parsers)
  const lineSeparator = String.fromCharCode(0x2028);
  const paragraphSeparator = String.fromCharCode(0x2029);
  return JSON.stringify(value).replace(/</g, "\\u003c").split(lineSeparator).join("\\u2028").split(paragraphSeparator).join("\\u2029");
}

/** The page of a ViewDocs editor. */
export function buildWebviewHtml(input: WebviewHtmlInput): string {
  const { cspSource, nonce, scriptUri, styleUri, initialState } = input;
  // 1. The policy of this page, escaped for the attribute it goes into
  const policy = escapeAttribute(buildContentSecurityPolicy(cspSource, nonce));
  // 2. The state is JSON with `<` escaped: it can neither close its block nor start a tag
  const state = jsonForHtml(initialState);
  // 3. The data block is not executed (its type is not JavaScript), so it needs no nonce; the one script does
  return `<!doctype html>
<html lang="${escapeAttribute(initialState.language)}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <meta http-equiv="Content-Security-Policy" content="${policy}" />
  <link rel="stylesheet" href="${escapeAttribute(styleUri)}" />
  <title>Doc Viewer</title>
</head>
<body>
  <div id="root"></div>
  <script id="docviewer-state" type="application/json">${state}</script>
  <script nonce="${escapeAttribute(nonce)}" src="${escapeAttribute(scriptUri)}"></script>
</body>
</html>
`;
}
