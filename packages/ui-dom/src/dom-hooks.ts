// Small DOM hooks shared by the components: element refs as state, size observers, breakpoints, key handling.
import { useCallback, useEffect, useState } from "react";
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

/** Calls `handler` for key presses on the window until unmounted (the handler decides what to do). */
export function useWindowKeys(handler: (event: KeyboardEvent) => void): void {
  // The listener is replaced when the handler changes
  useEffect(() => {
    window.addEventListener("keydown", handler);
    return () => { window.removeEventListener("keydown", handler); };
  }, [handler]);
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
