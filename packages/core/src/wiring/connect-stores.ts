// connectStores: service events → store metadata. Written once, reused by every app (architect §4.6).

import type { StoreApi } from "zustand/vanilla";
import { describeError, isCancelled } from "../errors/index.js";
import type { Unsubscribe } from "../interfaces/platform.js";
import type { DocumentService } from "../services/document-service.js";
import type { RenderService } from "../services/render-service.js";
import type { SearchService } from "../services/search-service.js";
import type { SlideShowService } from "../services/slide-show-service.js";
import type { ViewService } from "../services/view-service.js";
import type { DocumentsState } from "../stores/documents-store.js";
import { MAX_READY_KEYS, type RenderStoreState } from "../stores/render-store.js";
import type { SearchStoreState } from "../stores/search-store.js";
import type { ShowStoreState } from "../stores/show-store.js";
import type { ViewStoreState } from "../stores/view-store.js";

/** Services whose events feed stores. */
export interface ConnectableServices {
  readonly documents: DocumentService;
  readonly views?: ViewService;
  readonly render?: RenderService;
  readonly search?: SearchService;
  readonly show?: SlideShowService;
}
/** Stores fed by services. */
export interface ConnectableStores {
  readonly documents: StoreApi<DocumentsState>;
  readonly views?: StoreApi<ViewStoreState>;
  readonly render?: StoreApi<RenderStoreState>;
  readonly search?: StoreApi<SearchStoreState>;
  readonly show?: StoreApi<ShowStoreState>;
}

/** Subscribes stores to services; returns one function that disconnects everything. */
export function connectStores(services: ConnectableServices, stores: ConnectableStores): Unsubscribe {
  const subs: Unsubscribe[] = [];
  const docs = stores.documents;
  // Documents: opening → pending; opened → listed + active; failed → error description; closed → removed
  subs.push(services.documents.onEvent((e) => {
    // Mirror document lifecycle events into the documents store
    switch (e.type) {
      case "opening":
        docs.setState((s) => ({ pending: [...s.pending, e.fileName] }));
        break;
      case "opened":
        docs.setState((s) => ({
          docs: [...s.docs, { id: e.doc.id, name: e.doc.file.name, kind: e.doc.kind, info: e.doc.info, warningCount: e.doc.warnings.length, changedOnDisk: false }],
          activeId: e.doc.id, lastError: undefined, pending: removeOne(s.pending, e.doc.file.name),
        }));
        break;
      case "failed":
        // Cancellation is not an error for the UI (convention §10)
        docs.setState((s) => ({ pending: removeOne(s.pending, e.fileName), ...(isCancelled(e.error) ? {} : { lastError: describeError(e.error) }) }));
        break;
      case "closed":
        docs.setState((s) => {
          const left = s.docs.filter((d) => d.id !== e.id);
          // Keep the selection unless the active document closed; then activate the last remaining one
          const activeId = s.activeId === e.id ? left[left.length - 1]?.id : s.activeId;
          return { docs: left, activeId };
        });
        break;
      case "changed-on-disk":
        docs.setState((s) => ({ docs: s.docs.map((d) => (d.id === e.id ? { ...d, changedOnDisk: true } : d)) }));
        break;
      case "reloaded":
        // The new document replaces the old one as active ("opened"/"closed" already updated the list)
        docs.setState({ activeId: e.doc.id });
        break;
    }
  }));
  // Views: mirror per-document state
  const vs = stores.views;
  if (services.views && vs) subs.push(services.views.onChange((e) => vs.setState((s) => ({ byDoc: { ...s.byDoc, [e.docId]: e.state } }))));
  // Render index: ready keys only (bounded per document)
  const rs = stores.render;
  if (services.render && rs) subs.push(services.render.onPageReady((e) => rs.setState((s) => ({ ready: { ...s.ready, [e.docId]: [...(s.ready[e.docId] ?? []), e.key].slice(-MAX_READY_KEYS) } }))));
  // Search: count and position only
  const ss = stores.search;
  if (services.search && ss) subs.push(services.search.onResults((e) => ss.setState((s) => {
    // One entry per document while a search session is active
    const byDoc = { ...s.byDoc };
    if (e.session) byDoc[e.docId] = { query: e.session.query, count: e.session.hits.length, position: e.session.position };
    else delete byDoc[e.docId];
    return { byDoc };
  })));
  // Show: current step per document; ended removes it
  const sh = stores.show;
  if (services.show && sh) subs.push(services.show.onEvent((e) => sh.setState((s) => {
    // One entry per document while its slide show runs
    const byDoc = { ...s.byDoc };
    if (e.type === "step") byDoc[e.docId] = { step: e.step, startedAt: e.startedAt };
    else delete byDoc[e.docId];
    return { byDoc };
  })));
  return () => { for (const u of subs) u(); };
}

/** Removes one occurrence of a value. */
function removeOne(list: readonly string[], v: string): readonly string[] {
  const i = list.indexOf(v);
  return i < 0 ? list : [...list.slice(0, i), ...list.slice(i + 1)];
}
