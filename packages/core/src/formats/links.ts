// Link policy (convention §11.4): only http, https and mailto leave the app; everything else is blocked.

import type { SafeUrl } from "../interfaces/platform.js";

/** Classification of a raw link string. */
export type LinkClass =
  | { readonly type: "internal"; readonly anchor: string }
  | { readonly type: "external"; readonly url: SafeUrl; readonly scheme: "http" | "https" | "mailto" }
  | { readonly type: "blocked"; readonly reason: "control-characters" | "no-scheme" | "invalid-url" | "scheme" };

/** Classifies a link. The only producer of `SafeUrl`. */
export function classifyLink(raw: string): LinkClass {
  const s = raw.trim();
  // "#name" is an in-document anchor
  if (s.startsWith("#")) return { type: "internal", anchor: s.slice(1) };
  // Control characters can hide a scheme ("java\tscript:"): reject outright
  if ([...s].some((ch) => ch.charCodeAt(0) < 32 || ch.charCodeAt(0) === 127)) return { type: "blocked", reason: "control-characters" };
  // A scheme is letters/digits/+.- followed by ":"
  const m = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(s);
  if (!m) return { type: "blocked", reason: "no-scheme" };
  const scheme = (m[1] ?? "").toLowerCase();
  if (scheme === "http" || scheme === "https" || scheme === "mailto") {
    // http(s) must also parse as a URL with a host
    if (scheme !== "mailto" && !/^https?:\/\/[^/\s?#]+/i.test(s)) return { type: "blocked", reason: "invalid-url" };
    return { type: "external", url: s as SafeUrl, scheme };
  }
  // file:, javascript:, data:, custom app schemes… never leave the app
  return { type: "blocked", reason: "scheme" };
}
