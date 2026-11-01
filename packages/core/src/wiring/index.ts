// connectStores: written once, reused by every app.

import { describeError } from "../errors/index.js";
import type { DocumentService } from "../services/document-service.js";
import type { Store } from "../stores/store.js";
import type { DocumentsState } from "../stores/index.js";

export function connectStores(services: { documents: DocumentService }, stores: { documents: Store<DocumentsState> }): () => void {
  return services.documents.onEvent((e) => {
    const s = stores.documents;
    if (e.type === "opened") {
      s.set((st) => ({ docs: [...st.docs, { id: e.doc.id, name: e.doc.name, kind: e.doc.kind, status: "open" }], activeId: e.doc.id, lastError: undefined }));
    } else if (e.type === "closed") {
      s.set((st) => {
        const docs = st.docs.filter((d) => d.id !== e.id);
        return { docs, activeId: st.activeId === e.id ? docs[docs.length - 1]?.id : st.activeId };
      });
    } else {
      s.set({ lastError: describeError(e.error) });
    }
  });
}
