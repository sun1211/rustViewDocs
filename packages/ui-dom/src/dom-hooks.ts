// Small DOM hooks shared by the components: element refs as state, size observers, breakpoints, key handling.
import { useCallback, useEffect, useRef, useState } from "react";
import { BREAKPOINT } from "@viewdocs/tokens";

/** The element behind a ref, as state, so effects run once it exists. Returns `[element, ref callback]`. */
export function useElement<T extends HTMLElement>(): readonly [T | undefined, (node: T | null) => void] {
  const [element, setElement] = useState<T | undefined>(undefined);
  // `null` is React's "unmounted" signal; the rest of the code only sees undefined (convention §7)
  const ref = useCallback((node: T | null) => { setElement(node ?? undefined); }, []);
  return [element, ref];
}

/** A size in CSS pixels. */
export interface ElementSize { readonly width: number; readonly height: number }

/** Tracks an element's content box (ResizeObserver); `{0,0}` until it is measured. */
export function useElementSize(element: HTMLElement | undefined): ElementSize {
  // Compare before updating so equal sizes cause no render
  const [size, setSize] = useState<ElementSize>({ width: 0, height: 0 });
  useEffect(() => {
    if (!element) return undefined;
    // Measure now, then follow changes
    const measure = (): void => { setSize((old) => (old.width === element.clientWidth && old.height === element.clientHeight ? old : { width: element.clientWidth, height: element.clientHeight })); };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => { observer.disconnect(); };
  }, [element]);
  return size;
}

/** The layout class from the design system: full, drawer sidebar, or phone. */
export type Breakpoint = "desktop" | "tablet" | "phone";

/** Maps a window width to a breakpoint (design "Layout": 1200 and 768). */
export function breakpointFor(widthCss: number): Breakpoint {
  if (widthCss >= BREAKPOINT.desktop) return "desktop";
  if (widthCss >= BREAKPOINT.tablet) return "tablet";
  return "phone";
}

/** The current breakpoint, following window resizes. */
export function useBreakpoint(): Breakpoint {
  // Starts from the current window width
  // Breakpoints come from the design tokens (1200 and 768)
  const [bp, setBp] = useState<Breakpoint>(() => breakpointFor(window.innerWidth));
  useEffect(() => {
    const onResize = (): void => { setBp(breakpointFor(window.innerWidth)); };
    window.addEventListener("resize", onResize);
    return () => { window.removeEventListener("resize", onResize); };
  }, []);
  return bp;
}

/** Device pixels per CSS pixel (changes when the window moves between displays). */
export function useDevicePixelRatio(): number {
  // The ratio changes when the window moves to another display
  const [dpr, setDpr] = useState(() => window.devicePixelRatio);
  useEffect(() => {
    // A media query on the resolution fires when the ratio changes (monitor change, browser zoom)
    const query = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    const onChange = (): void => { setDpr(window.devicePixelRatio); };
    query.addEventListener("change", onChange);
    return () => { query.removeEventListener("change", onChange); };
  }, [dpr]);
  return dpr;
}

/** The value, once it has stopped changing for `delayMs` (the first value is immediate): what costs work to follow, such as new bitmaps for a zoom. */
export function useSettled<T>(value: T, delayMs: number): T {
  // The first render takes the value at once; later changes wait for quiet
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    // Nothing to wait for while the settled value is the current one
    if (Object.is(settled, value)) return undefined;
    const timer = setTimeout(() => { setSettled(value); }, delayMs);
    return () => { clearTimeout(timer); };
  }, [value, settled, delayMs]);
  return settled;
}

/** True when the OS asks for dark colours. */
export function useSystemDark(): boolean {
  // Follows the OS setting live
  const [dark, setDark] = useState(() => window.matchMedia("(prefers-color-scheme: dark)").matches);
  useEffect(() => {
    // The matches flag is the new state
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (event: MediaQueryListEvent): void => { setDark(event.matches); };
    query.addEventListener("change", onChange);
    return () => { query.removeEventListener("change", onChange); };
  }, []);
  return dark;
}

/** True while the page is hidden (the window is minimised or hidden, or another tab is in front). */
export function useDocumentHidden(): boolean {
  // The visibility state is read once, then follows the browser's `visibilitychange` event
  const [hidden, setHidden] = useState(() => document.visibilityState === "hidden");
  useEffect(() => {
    // The state is read again on every change event, so a quick hide and show leaves it visible
    const onChange = (): void => { setHidden(document.visibilityState === "hidden"); };
    document.addEventListener("visibilitychange", onChange);
    return () => { document.removeEventListener("visibilitychange", onChange); };
  }, []);
  return hidden;
}

/**
 * Calls `handler` for key presses on the window until unmounted (the handler decides what to do). With `capture` the handler runs before
 * every other listener of the page and can stop them (an embedding shell claims keys that it would otherwise also act on).
 */
export function useWindowKeys(handler: (event: KeyboardEvent) => void, capture = false): void {
  // The listener is replaced when the handler or the phase changes
  useEffect(() => {
    window.addEventListener("keydown", handler, capture);
    return () => { window.removeEventListener("keydown", handler, capture); };
  }, [handler, capture]);
}

/** Runs `onOutside` when a pointer goes down outside `element` or Escape is pressed (popovers and menus). */
export function useDismiss(element: HTMLElement | undefined, onOutside: () => void): void {
  // Capture phase, so a press is seen even if a child stops propagation
  useEffect(() => {
    // Escape closes without needing focus inside the popover
    if (!element) return undefined;
    const onDown = (event: PointerEvent): void => {
      // A press inside the popover is not "outside"
      if (event.target instanceof Node && element.contains(event.target)) return;
      onOutside();
    };
    const onKey = (event: KeyboardEvent): void => { if (event.key === "Escape") onOutside(); };
    document.addEventListener("pointerdown", onDown, true);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onDown, true);
      document.removeEventListener("keydown", onKey);
    };
  }, [element, onOutside]);
}

/**
 * Calls `onExpire` after `durationMs` of visible time. While `paused` the clock stops and resumes with what was left;
 * a new `restartKey` (a repeated notification) starts the full time again.
 */
export function useCountdown(durationMs: number, paused: boolean, restartKey: number, onExpire: () => void): void {
  const remaining = useRef(durationMs);
  const startedAt = useRef(0);
  const lastKey = useRef(restartKey);
  // The newest callback is called, without restarting the clock when the caller re-renders
  const latest = useRef(onExpire);
  useEffect(() => { latest.current = onExpire; }, [onExpire]);
  useEffect(() => {
    // 1. A paused card keeps its remaining time and runs no timer
    if (paused) return undefined;
    // 2. A repeat gives the card its full time again
    if (lastKey.current !== restartKey) { lastKey.current = restartKey; remaining.current = durationMs; }
    // 3. Run the timer for what is left; on pause or unmount subtract what has passed
    startedAt.current = Date.now();
    const timer = setTimeout(() => { latest.current(); }, Math.max(0, remaining.current));
    return () => {
      clearTimeout(timer);
      remaining.current -= Date.now() - startedAt.current;
    };
  }, [paused, restartKey, durationMs]);
}
