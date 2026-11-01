// Link activation (architect §7.5): classify with the core policy, confirm external links, navigate internal ones.

import type { LinkTarget } from "../domain/models.js";
import { resolveNavigation, type NavigationTarget } from "../features/links/navigation.js";
import { classifyLink } from "../formats/links.js";
import type { LinkLauncher, ViewInteraction } from "../interfaces/platform.js";

/** What happened when a link was activated. */
export type LinkOutcome =
  | { readonly result: "navigate"; readonly to: NavigationTarget }
  | { readonly result: "opened" }
  | { readonly result: "declined" }
  | { readonly result: "blocked" }
  | { readonly result: "dead" };

/** Applies the link policy; the UI only reacts to the outcome. */
export class LinkService {
  private readonly trusted = new Set<string>();

  constructor(private readonly launcher: LinkLauncher, private readonly interaction: ViewInteraction) {}

  /** "Don't ask again for this document": skips the confirmation for the rest of the session. */
  trustDocument(docId: string): void { this.trusted.add(docId); }
  /** Forgets the per-document choice (on close). */
  forget(docId: string): void { this.trusted.delete(docId); }

  /** Activates a link from a document. */
  async activate(docId: string, target: LinkTarget, bookmarkPage: (name: string) => number | undefined = () => undefined): Promise<LinkOutcome> {
    // Internal targets navigate in-app
    if (target.kind !== "url") {
      const to = resolveNavigation(target, bookmarkPage);
      return to ? { result: "navigate", to } : { result: "dead" };
    }
    const c = classifyLink(target.url);
    // "#anchor" URLs are bookmarks
    if (c.type === "internal") {
      const to = resolveNavigation({ kind: "bookmark", name: c.anchor }, bookmarkPage);
      return to ? { result: "navigate", to } : { result: "dead" };
    }
    // Blocked schemes never reach the dialog or the OS
    if (c.type === "blocked") return { result: "blocked" };
    // External: confirm unless the user trusted this document
    if (!this.trusted.has(docId) && !(await this.interaction.confirmExternalLink({ url: c.url }))) return { result: "declined" };
    await this.launcher.open(c.url);
    return { result: "opened" };
  }
}
