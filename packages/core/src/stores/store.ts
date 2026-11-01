// Minimal vanilla store (metadata only; bitmaps and scenes never live in stores).

export interface Store<T> {
  get(): T;
  set(patch: Partial<T> | ((s: T) => Partial<T>)): void;
  subscribe(l: (s: T) => void): () => void;
}

export function createStore<T extends object>(initial: T): Store<T> {
  // Single immutable snapshot; set() always replaces it, never mutates it
  let state = initial;
  const listeners = new Set<(s: T) => void>();
  return {
    get: () => state,
    set(patch) {
      // A patch can be an object or a function of the current state
      const p = typeof patch === "function" ? patch(state) : patch;
      state = { ...state, ...p };
      // Iterate over a copy so a listener may unsubscribe while being notified
      for (const l of [...listeners]) l(state);
    },
    subscribe(l) { listeners.add(l); return () => { listeners.delete(l); }; },
  };
}
