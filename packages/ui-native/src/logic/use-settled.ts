import { useEffect, useState } from "react";

/** The value once it has stood still for `delayMs`: a pinch changes the zoom every frame, and each value would cost a render. */
export function useSettled<T>(value: T, delayMs: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    // 1. Wait for quiet; a newer value cancels the timer and starts the wait again
    const timer = setTimeout(() => { setSettled(value); }, delayMs);
    return () => { clearTimeout(timer); };
  }, [value, delayMs]);
  return settled;
}
