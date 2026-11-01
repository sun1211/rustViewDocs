import type { DocumentKind, ViewSettings } from "../domain/models.js";
import { DEFAULT_VIEW_SETTINGS } from "../domain/models.js";
import { createStore } from "./store.js";

export * from "./store.js";

export interface DocumentMeta { id: string; name: string; kind: DocumentKind; status: "open" | "failed" }
export interface DocumentsState { docs: DocumentMeta[]; activeId?: string; lastError?: string }
export interface ViewState { settings: ViewSettings; position: Record<string, number> }

export const createDocumentsStore = () => createStore<DocumentsState>({ docs: [] });
export const createViewStore = () => createStore<ViewState>({ settings: { ...DEFAULT_VIEW_SETTINGS }, position: {} });
