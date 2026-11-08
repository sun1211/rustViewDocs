// Hooks over the host state (architect §5.3 `useDocument`, `useCapabilities`, `useRecents`, `useViewSettings`).
import { useCallback, useSyncExternalStore } from "react";
import type { DocumentKind, ViewSettings, RecentFile } from "@viewdocs/core/domain";
import type { PlatformCapabilities, ViewerFeature } from "@viewdocs/core/features";
import type { ViewerDialog, ViewerDocument, ViewerShow, ViewerSnapshot } from "@viewdocs/core/services";
import type { DocumentUi } from "./document-ui-store.js";
import { initialDocumentUi } from "./document-ui-store.js";
import { useRuntime } from "./runtime.js";

/** The current snapshot, or `undefined` before the host answered. */
export function useSnapshot(): ViewerSnapshot | undefined {
  const { snapshots } = useRuntime();
  return useSyncExternalStore(snapshots.store.subscribe, () => snapshots.store.getState().snapshot);
}

/** The active document, if any. */
export function useActiveDocument(): ViewerDocument | undefined {
  const snapshot = useSnapshot();
  return snapshot?.documents.find((d) => d.id === snapshot.activeId);
}

/** View preferences (defaults until the first snapshot). */
export function useViewSettings(): ViewSettings | undefined {
  return useSnapshot()?.view;
}

/** Recent files, newest first. */
export function useRecents(): readonly RecentFile[] {
  return useSnapshot()?.recents ?? [];
}

/** What this platform and engine support. */
export function useCapabilities(): PlatformCapabilities | undefined {
  return useSnapshot()?.capabilities;
}

/** True when a feature is shown at all (anything but "none"); the UI hides unsupported features (architect §4.5). */
export function isFeatureAvailable(capabilities: PlatformCapabilities | undefined, feature: ViewerFeature): boolean {
  return capabilities !== undefined && capabilities[feature] !== "none";
}

/** The dialog to show now, and the function that answers it. */
export function useDialog(): { readonly dialog: ViewerDialog | undefined; readonly answer: (id: string, answer: string | boolean | undefined) => void } {
  const { viewer } = useRuntime();
  const dialog = useSnapshot()?.dialog;
  // Answering is fire-and-forget: the next snapshot removes the dialog
  const answer = useCallback((id: string, a: string | boolean | undefined) => { void viewer.answerDialog(id, a); }, [viewer]);
  return { dialog, answer };
}

/** The running slide show, if any. */
export function useShow(): ViewerShow | undefined {
  return useSnapshot()?.show;
}

/** Default UI state per kind, created once so a document without state gets a stable object (no re-render churn). */
const DEFAULT_UI: Readonly<Record<DocumentKind, DocumentUi>> = {
  word: initialDocumentUi("word"), sheet: initialDocumentUi("sheet"), slides: initialDocumentUi("slides"), pdf: initialDocumentUi("pdf"), vector: initialDocumentUi("vector"), design: initialDocumentUi("design"),
};

/** UI state of one document and a function that patches it. */
export function useDocumentUi(doc: ViewerDocument | undefined): { readonly ui: DocumentUi; readonly patch: (patch: Partial<DocumentUi>) => void } {
  // The state lives in the store; the default is shared when the document has none yet
  const { ui } = useRuntime();
  const state = useSyncExternalStore(ui.store.subscribe, () => ui.store.getState());
  const current = doc ? state.byDoc[doc.id] : undefined;
  const patch = useCallback((p: Partial<DocumentUi>) => { if (doc) ui.patch(doc.id, doc.kind, p); }, [ui, doc]);
  return { ui: current ?? DEFAULT_UI[doc?.kind ?? "word"], patch };
}
