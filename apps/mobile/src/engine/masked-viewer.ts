// The UI must never see a file path (convention §0.3 spirit, protocol §5.2: "never exposes paths").
// Core keeps real ids (sandbox paths) in recents and failures; this wrapper swaps them for opaque tokens on the way out and
// back on the way in. Tokens are per session, so a recent file is opened through a token minted for this session.
import { ValidationError } from "@viewdocs/core/errors";
import type { OpenedFile } from "@viewdocs/core/interfaces";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { METHODS } from "@viewdocs/protocol";

/** A viewer whose file ids are tokens, plus the function that mints tokens for paths the host knows. */
export interface MaskedViewer {
  readonly viewer: ViewerApi;
  /** Makes a file descriptor safe for the UI (a token instead of the path). */
  mask(file: OpenedFile): OpenedFile;
}

/** Characters of a token; Hermes has no `crypto`, and the token only has to be unguessable-by-accident, membership is the guard. */
const TOKEN_CHARS = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/** Wraps `inner` so snapshots carry tokens and incoming file ids are resolved back to real ones. */
export function maskViewer(inner: ViewerApi): MaskedViewer {
  const toReal = new Map<string, string>();
  const toToken = new Map<string, string>();
  /** A fresh random token (16 characters). */
  const mint = (): string => {
    let out = "";
    for (let i = 0; i < 16; i++) out += TOKEN_CHARS.charAt(Math.floor(Math.random() * TOKEN_CHARS.length));
    return out;
  };
  /** The token for a real id; the same id always gets the same token within the session. */
  const tokenFor = (real: string): string => {
    // 1. The same path always maps to the same token within a session
    const known = toToken.get(real);
    if (known) return known;
    // 2. Tokens are random, so they say nothing about the file they stand for
    let token = mint();
    while (toReal.has(token)) token = mint();
    toToken.set(real, token);
    toReal.set(token, real);
    return token;
  };
  /** The real id behind a token; unknown tokens are refused (a compromised UI cannot name a path). */
  const realFor = (token: string): string => {
    const real = toReal.get(token);
    if (real === undefined) throw new ValidationError("file");
    return real;
  };
  /** Replaces the file ids in a snapshot (recents and the failed open) with tokens. */
  const maskSnapshot = (s: ViewerSnapshot): ViewerSnapshot => ({
    ...s,
    recents: s.recents.map((r) => ({ ...r, sourceId: tokenFor(r.sourceId) })),
    failure: s.failure?.file ? { ...s.failure, file: { ...s.failure.file, id: tokenFor(s.failure.file.id) } } : s.failure,
  });

  // Every method passes straight through, except the ones that carry file ids
  const wrapped: Record<string, unknown> = {};
  const target = inner as unknown as Record<string, (...a: unknown[]) => unknown>;
  for (const name of Object.keys(METHODS)) {
    wrapped[name] = (...args: unknown[]): unknown => target[name]?.(...args);
  }
  wrapped.snapshot = async (): Promise<ViewerSnapshot> => maskSnapshot(await inner.snapshot());
  wrapped.onChange = (listener: (s: ViewerSnapshot) => void) => inner.onChange((s) => { listener(maskSnapshot(s)); });
  // Async so an unknown token rejects (a promise), not throws, like every other viewer call
  wrapped.openFiles = async (files: readonly OpenedFile[], signal?: AbortSignal) => inner.openFiles(files.map((f) => ({ ...f, id: realFor(f.id) })), signal);
  wrapped.openRecent = async (token: string, signal?: AbortSignal) => inner.openRecent(realFor(token), signal);
  // Boundary cast: the table above has one function per ViewerApi method (the method table is `satisfies`-checked)
  return { viewer: wrapped as unknown as ViewerApi, mask: (file) => ({ ...file, id: tokenFor(file.id) }) };
}
