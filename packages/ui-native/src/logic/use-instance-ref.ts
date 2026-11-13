import { useCallback, useRef } from "react";

/** A ref to a native component instance that reads as `undefined` (never null) before it mounts and after it unmounts. */
export interface InstanceRef<T> {
  /** Pass as the component's `ref` prop. */
  readonly ref: (instance: T | null) => void;
  /** The instance, or `undefined` while the component is not mounted. */
  current(): T | undefined;
}

/** Creates an `InstanceRef` that keeps its identity across renders. */
export function useInstanceRef<T>(): InstanceRef<T> {
  const holder = useRef<T | undefined>(undefined);
  // The platform hands the instance (or null on unmount) to a callback; it is stored as undefined when absent
  const ref = useCallback((instance: T | null) => { holder.current = instance ?? undefined; }, []);
  const current = useCallback(() => holder.current, []);
  return { ref, current };
}
