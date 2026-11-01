// Link policy (convention §11.4): only http(s) and mailto leave the app; everything else is blocked.

export type LinkClass =
  | { type: "internal"; anchor: string }
  | { type: "external"; url: string; scheme: "http" | "https" | "mailto" }
  | { type: "blocked"; reason: string };

export function classifyLink(raw: string): LinkClass {
  const s = raw.trim();
  if (s.startsWith("#")) return { type: "internal", anchor: s.slice(1) };
  // Control characters hide schemes ("java\tscript:"), so reject them outright.
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(s)) return { type: "blocked", reason: "control characters" };
  const m = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(s);
  if (!m) return { type: "blocked", reason: "no scheme" };
  const scheme = (m[1] ?? "").toLowerCase();
  if (scheme === "http" || scheme === "https" || scheme === "mailto") {
    try {
      if (scheme !== "mailto") new URL(s);
    } catch {
      return { type: "blocked", reason: "invalid URL" };
    }
    return { type: "external", url: s, scheme };
  }
  return { type: "blocked", reason: `scheme ${scheme}` };
}
