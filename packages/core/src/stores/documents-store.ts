// Documents store: metadata of open documents only (never handles or pixels).

import { createStore, type StoreApi } from "zustand/vanilla";
import type { DocumentInfo, DocumentKind } from "../domain/models.js";
import type { ErrorDescription } from "../errors/index.js";

/** Status of a document entry as a discriminated union. */
export type DocumentStatus =
  | { readonly kind: "opening"; readonly fileName: string }
  | { readonly kind: "ready" }
  | { readonly kind: "failed"; readonly error: ErrorDescription };

/** Metadata about one open document. */
export interface DocumentMeta { readonly id: string; readonly name: string; readonly kind: DocumentKind; readonly info: DocumentInfo; readonly warningCount: number; readonly changedOnDisk: boolean }

/** Store state. */
export interface DocumentsState {
  readonly docs: readonly DocumentMeta[];
  readonly activeId: string | undefined;
  readonly pending: readonly string[];
  readonly lastError: ErrorDescription | undefined;
}

/** Creates the documents store. */
export function createDocumentsStore(): StoreApi<DocumentsState> {
  return createStore<DocumentsState>(() => ({ docs: [], pending: [], activeId: undefined, lastError: undefined }));
}

/** Selects the active document's metadata. */
export function selectActiveDocument(s: DocumentsState): DocumentMeta | undefined {
  return s.docs.find((d) => d.id === s.activeId);
}
