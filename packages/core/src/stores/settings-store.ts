// Settings store: view preferences and recents mirrored from SettingsService.

import { createStore, type StoreApi } from "zustand/vanilla";
import type { RecentFile, ViewSettings } from "../domain/models.js";

/** Store state. */
export interface SettingsStoreState { readonly view: ViewSettings; readonly recents: readonly RecentFile[] }

/** Creates the settings store from the loaded settings (the service owns defaults and validation). */
export function createSettingsStore(initial: SettingsStoreState): StoreApi<SettingsStoreState> {
  return createStore<SettingsStoreState>(() => initial);
}
