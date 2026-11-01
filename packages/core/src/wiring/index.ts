// connectStores: written once, reused by every app.

import { describeError } from "../errors/index.js";
import type { DocumentService } from "../services/document-service.js";
import type { Store } from "../stores/store.js";
import type { DocumentsState } from "../stores/index.js";

export function connectStores(services: { documents: DocumentService }, stores: { documents: Store<DocumentsState> }): () => void {
  return services.documents.onEvent((e) => {
    // Translate service events into store metadata (never the handles themselves)
    const s = stores.documents;
    // opened -> add to the list and make it active, clearing any old error
    if (e.type === "opened") {
      s.set((st) => ({ docs: [...st.docs, { id: e.doc.id, name: e.doc.name, kind: e.doc.kind, status: "open" }], activeId: e.doc.id, lastError: undefined }));
    // closed -> remove it; if it was active, activate the last remaining document
    } else if (e.type === "closed") {
      s.set((st) => {
        const docs = st.docs.filter((d) => d.id !== e.id);
        // Keep the current selection unless the closed document was the active one
        return { docs, activeId: st.activeId === e.id ? docs[docs.length - 1]?.id : st.activeId };
      });
    } else {
      // failed -> store only a safe, user-presentable message
      s.set({ lastError: describeError(e.error) });
    }
  });
}
